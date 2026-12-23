//! Tests d'intégration HTTP du rafraîchissement rotatif, de la détection de
//! réutilisation, de la révocation de famille et du refus immédiat des
//! sessions révoquées ou comptes désactivés (US-02-05, FR-AUTH-002,
//! FR-AUTH-009, architecture § 7.2).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre les critères d'acceptation :
//! - le jeton d'accès reste court (15 minutes) et le jeton de rafraîchissement
//!   est opaque (64 hexadécimaux) et stocké uniquement haché (SHA-256) ;
//! - chaque rafraîchissement fait tourner le jeton : l'ancien hachage passe
//!   dans `session_refresh_history` et seul le nouveau est courant ;
//! - la réutilisation d'un ancien jeton révoque la famille (la session et tous
//!   ses jetons), sans toucher aux autres sessions du compte ;
//! - une session révoquée, un compte désactivé, une appartenance révoquée ou
//!   un établissement suspendu sont refusés immédiatement au rafraîchissement
//!   comme à la vérification du jeton d'accès ;
//! - la révocation par réutilisation est auditée (`iam.session_revoked`,
//!   raison `refresh_token_reuse`) sans jeton ni PII, sans doublon ;
//! - zéro privilège direct de `app_rw` sur `session_refresh_history`.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{hash_password, hash_token};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_RAFRAICHISSEMENT: &str = "/api/v1/auth/refresh";
const CHEMIN_SESSION: &str = "/api/v1/auth/session";
const CHEMIN_DECONNEXION: &str = "/api/v1/auth/logout";
const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

struct Contexte {
    admin: sqlx::PgPool,
    app_pool: sqlx::PgPool,
    app: axum::Router,
}

async fn preparer_contexte() -> anyhow::Result<Contexte> {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL");
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connexion PostgreSQL (rôle admin)");
    // Sérialise migrations et `ALTER ROLE app_rw` avec les autres tests
    // PostgreSQL du binaire (voir `crate::test_support`).
    let garde_provisionnement = crate::test_support::verrouiller_provisionnement().await;
    sqlx::migrate!("../../migrations")
        .run(&admin)
        .await
        .expect("application des migrations");
    sqlx::query("ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_test_password'")
        .execute(&admin)
        .await
        .expect("provisionnement du mot de passe de test de app_rw");
    let options = PgConnectOptions::from_str(&database_url)
        .expect("DATABASE_URL invalide")
        .username(APP_ROLE)
        .password(APP_ROLE_TEST_PASSWORD);
    let app_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .expect("connexion PostgreSQL avec le rôle applicatif app_rw");
    drop(garde_provisionnement);
    let state = AppState {
        tenant_db: TenantDb::new(app_pool.clone()),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer: Arc::new(crate::mail::TransportJournal),
        auth: AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    Ok(Contexte {
        admin,
        app_pool,
        app: crate::build_app(state),
    })
}

async fn lire_json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, json)
}

fn requete_post(uri: &str, jeton: Option<&str>, corps: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method("POST").uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    let body = match corps {
        Some(corps) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(corps.to_string())
        }
        None => Body::empty(),
    };
    builder.body(body).expect("requête de test valide")
}

async fn post_json(
    app: &axum::Router,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value) {
    let reponse = app
        .clone()
        .oneshot(requete_post(uri, jeton, corps))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn get_session(app: &axum::Router, jeton: &str) -> (StatusCode, Value) {
    let reponse = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(CHEMIN_SESSION)
                .header(header::AUTHORIZATION, format!("Bearer {jeton}"))
                .body(Body::empty())
                .expect("requête de test valide"),
        )
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn rafraichir(app: &axum::Router, refresh_token: &str) -> (StatusCode, Value) {
    post_json(
        app,
        CHEMIN_RAFRAICHISSEMENT,
        None,
        Some(json!({ "refresh_token": refresh_token })),
    )
    .await
}

async fn connecter(app: &axum::Router, email: &str, mot_de_passe: &str) -> (StatusCode, Value) {
    post_json(
        app,
        CHEMIN_CONNEXION,
        None,
        Some(json!({ "email": email, "password": mot_de_passe })),
    )
    .await
}

async fn evenements_audit(
    admin: &sqlx::PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
) -> anyhow::Result<Vec<(String, Value)>> {
    let lignes: Vec<(String, String)> = sqlx::query_as(
        "SELECT action, metadata::text
         FROM audit_events
         WHERE tenant_id = $1 AND metadata->>'user_id' = $2
         ORDER BY created_at, id",
    )
    .bind(tenant_id)
    .bind(user_id.to_string())
    .fetch_all(admin)
    .await?;
    Ok(lignes
        .into_iter()
        .map(|(action, metadata)| {
            let json = serde_json::from_str(&metadata).expect("métadonnées JSON valides");
            (action, json)
        })
        .collect())
}

async fn creer_tenant(
    admin: &sqlx::PgPool,
    code: String,
    nom: &str,
    statut: &str,
) -> anyhow::Result<TenantId> {
    let tenant = TenantId::new();
    sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, $4)")
        .bind(tenant.as_uuid())
        .bind(code)
        .bind(nom)
        .bind(statut)
        .execute(admin)
        .await?;
    Ok(tenant)
}

async fn creer_utilisateur(
    admin: &sqlx::PgPool,
    email: &str,
    password_hash: &str,
    statut: &str,
) -> anyhow::Result<Uuid> {
    let user_id = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(email)
        .bind(password_hash)
        .bind(statut)
        .execute(admin)
        .await?;
    Ok(user_id)
}

async fn creer_appartenance(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    user_id: Uuid,
) -> anyhow::Result<Uuid> {
    let membership_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships
             (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', false, now())",
    )
    .bind(membership_id)
    .bind(tenant.as_uuid())
    .bind(user_id)
    .execute(admin)
    .await?;
    Ok(membership_id)
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

fn session_refusee(corps: &Value) {
    assert_eq!(corps["code"], "SESSION_INVALID");
    assert_eq!(
        corps["message"],
        "Votre session n'est pas valide. Connectez-vous à nouveau."
    );
    assert_eq!(corps["details"], json!([]));
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_rafraichissement_fait_tourner_le_jeton_et_emet_un_acces_court() -> anyhow::Result<()> {
    let Contexte {
        admin,
        app_pool,
        app,
    } = preparer_contexte().await?;

    // `app_rw` n'a aucun accès direct à l'historique des jetons consommés.
    let acces = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM session_refresh_history")
        .fetch_one(&app_pool)
        .await
        .expect_err("app_rw ne doit pas lire directement session_refresh_history");
    assert_eq!(code_sqlstate(&acces).as_deref(), Some("42501"));

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("refresh-a-{suffixe}"),
        "Rafraîchissement Alpha",
        "active",
    )
    .await?;
    let email = format!("refresh-{suffixe}@example.rdc");
    let user = creer_utilisateur(
        &admin,
        &email,
        &hash_password("MotDePasseRefresh2026").expect("hachage"),
        "active",
    )
    .await?;
    let membership = creer_appartenance(&admin, tenant, user).await?;

    let (status, session1) = connecter(&app, &email, "MotDePasseRefresh2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {session1}");
    let access1 = session1["access_token"]
        .as_str()
        .expect("access1")
        .to_string();
    let refresh1 = session1["refresh_token"]
        .as_str()
        .expect("refresh1")
        .to_string();
    assert_eq!(refresh1.len(), 64);
    assert_eq!(session1["expires_in"], 900);

    let session_id: (Uuid,) =
        sqlx::query_as("SELECT id FROM sessions WHERE refresh_token_hash = $1")
            .bind(hash_token(&refresh1))
            .fetch_one(&admin)
            .await?;
    let session_id = session_id.0;

    // Premier rafraîchissement : nouveau jeton de rafraîchissement et nouvel
    // accès court, rotation tracée dans l'historique par hachage seulement.
    let (status, rotation1) = rafraichir(&app, &refresh1).await;
    assert_eq!(status, StatusCode::OK, "corps : {rotation1}");
    assert_eq!(rotation1["selection_required"], false);
    assert_eq!(rotation1["token_type"], "Bearer");
    assert_eq!(rotation1["expires_in"], 900);
    let refresh_expires_in = rotation1["refresh_expires_in"]
        .as_i64()
        .expect("refresh_expires_in");
    assert!(
        refresh_expires_in > 0 && refresh_expires_in <= 30 * 24 * 3600,
        "expiration restante : {refresh_expires_in}"
    );
    assert_eq!(rotation1["user_id"], user.to_string());
    assert_eq!(rotation1["email"], email);
    assert_eq!(rotation1["tenant"]["tenant_id"], tenant.to_string());
    assert_eq!(rotation1["tenant"]["membership_id"], membership.to_string());
    assert_eq!(rotation1["tenant"]["tenant_name"], "Rafraîchissement Alpha");
    assert_eq!(rotation1["memberships"].as_array().map(Vec::len), Some(1));
    let access2 = rotation1["access_token"]
        .as_str()
        .expect("access2")
        .to_string();
    let refresh2 = rotation1["refresh_token"]
        .as_str()
        .expect("refresh2")
        .to_string();
    assert_ne!(access2, access1, "nouveau jeton d'accès émis");
    assert_ne!(refresh2, refresh1, "nouveau jeton de rafraîchissement émis");
    assert_eq!(refresh2.len(), 64);
    assert_eq!(
        refresh2,
        refresh2.to_ascii_lowercase(),
        "jeton opaque hexadécimal minuscule"
    );
    let corps_rotation = rotation1.to_string();
    assert!(!corps_rotation.contains(&hash_token(&refresh1)));
    assert!(!corps_rotation.contains(&hash_token(&refresh2)));

    // Base : seul le nouveau hachage est courant ; l'ancien est dans
    // l'historique ; version inchangée (rotation sans invalider les accès).
    let (hash_courant, statut, version, raison): (String, String, i64, Option<String>) =
        sqlx::query_as(
            "SELECT refresh_token_hash, status, version, revoked_reason FROM sessions WHERE id = $1",
        )
        .bind(session_id)
        .fetch_one(&admin)
        .await?;
    assert_eq!(hash_courant, hash_token(&refresh2));
    assert_ne!(hash_courant, refresh2);
    assert_eq!(statut, "active");
    assert_eq!(version, 1);
    assert_eq!(raison, None);

    let historique: Vec<(String, Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT token_hash, session_id, user_id, tenant_id
         FROM session_refresh_history WHERE session_id = $1",
    )
    .bind(session_id)
    .fetch_all(&admin)
    .await?;
    assert_eq!(historique.len(), 1, "un jeton consommé par rotation");
    assert_eq!(historique[0].0, hash_token(&refresh1));
    assert_ne!(historique[0].0, refresh1);
    assert_eq!(historique[0].1, session_id);
    assert_eq!(historique[0].2, user);
    assert_eq!(historique[0].3, tenant.as_uuid());

    // Le nouvel accès ouvre la session ; l'ancien accès (15 min, même
    // version) reste valide jusqu'à son expiration naturelle.
    let (status, session_json) = get_session(&app, &access2).await;
    assert_eq!(status, StatusCode::OK, "corps : {session_json}");
    assert_eq!(session_json["tenant"]["tenant_id"], tenant.to_string());
    let (status, _) = get_session(&app, &access1).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "accès court antérieur encore valide jusqu'à expiration"
    );

    // Deuxième rotation : l'historique conserve les deux anciens hachages.
    let (status, rotation2) = rafraichir(&app, &refresh2).await;
    assert_eq!(status, StatusCode::OK, "corps : {rotation2}");
    let refresh3 = rotation2["refresh_token"]
        .as_str()
        .expect("refresh3")
        .to_string();
    assert_ne!(refresh3, refresh2);
    let historique: Vec<String> = sqlx::query_scalar(
        "SELECT token_hash FROM session_refresh_history
         WHERE session_id = $1 ORDER BY consumed_at",
    )
    .bind(session_id)
    .fetch_all(&admin)
    .await?;
    assert_eq!(
        historique,
        vec![hash_token(&refresh1), hash_token(&refresh2)]
    );
    let hash_courant: String =
        sqlx::query_scalar("SELECT refresh_token_hash FROM sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(&admin)
            .await?;
    assert_eq!(hash_courant, hash_token(&refresh3));

    // Audit : aucune trace de jeton brut ni de PII dans les métadonnées.
    let evenements = evenements_audit(&admin, tenant.as_uuid(), user).await?;
    assert!(
        evenements
            .iter()
            .any(|(action, _)| action == "iam.session_created"),
        "audit création : {evenements:?}"
    );
    let audit_brut = evenements
        .iter()
        .map(|(_, metadata)| metadata.to_string())
        .collect::<String>();
    for secret in [&access1, &access2, &refresh1, &refresh2, &refresh3] {
        assert!(!audit_brut.contains(secret.as_str()));
    }
    assert!(!audit_brut.contains(&email));

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_reutilisation_d_un_ancien_jeton_revoque_la_famille_et_est_auditee() -> anyhow::Result<()>
{
    let Contexte {
        admin,
        app_pool: _,
        app,
    } = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("reuse-a-{suffixe}"),
        "Réutilisation Alpha",
        "active",
    )
    .await?;
    let email = format!("reuse-{suffixe}@example.rdc");
    let user = creer_utilisateur(
        &admin,
        &email,
        &hash_password("MotDePasseReuse2026").expect("hachage"),
        "active",
    )
    .await?;
    let membership = creer_appartenance(&admin, tenant, user).await?;

    // Deux sessions distinctes (deux familles) pour le même compte.
    let (status, famille_a) = connecter(&app, &email, "MotDePasseReuse2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {famille_a}");
    let refresh_a1 = famille_a["refresh_token"]
        .as_str()
        .expect("refresh_a1")
        .to_string();

    let (status, famille_b) = connecter(&app, &email, "MotDePasseReuse2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {famille_b}");
    let access_b = famille_b["access_token"]
        .as_str()
        .expect("access_b")
        .to_string();
    let refresh_b = famille_b["refresh_token"]
        .as_str()
        .expect("refresh_b")
        .to_string();

    let session_id_a: Uuid =
        sqlx::query_scalar("SELECT id FROM sessions WHERE refresh_token_hash = $1")
            .bind(hash_token(&refresh_a1))
            .fetch_one(&admin)
            .await?;

    // Rotation normale de la famille A : T1 → T2.
    let (status, rotation_a) = rafraichir(&app, &refresh_a1).await;
    assert_eq!(status, StatusCode::OK, "corps : {rotation_a}");
    let access_a2 = rotation_a["access_token"]
        .as_str()
        .expect("access_a2")
        .to_string();
    let refresh_a2 = rotation_a["refresh_token"]
        .as_str()
        .expect("refresh_a2")
        .to_string();

    // Réutilisation de l'ancien jeton T1 : refus générique + révocation de
    // toute la famille A (session, jetons d'accès et de rafraîchissement).
    let (status, refus) = rafraichir(&app, &refresh_a1).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "corps : {refus}");
    session_refusee(&refus);

    let (statut, raison, revoque_le, version, hash_courant): (
        String,
        Option<String>,
        Option<String>,
        i64,
        String,
    ) = sqlx::query_as(
        "SELECT status, revoked_reason, revoked_at::text, version, refresh_token_hash
         FROM sessions WHERE id = $1",
    )
    .bind(session_id_a)
    .fetch_one(&admin)
    .await?;
    assert_eq!(statut, "revoked");
    assert_eq!(raison.as_deref(), Some("refresh_token_reuse"));
    assert!(revoque_le.is_some(), "revoked_at renseigné");
    assert_eq!(version, 2, "version incrémentée pour invalider les accès");
    assert_eq!(
        hash_courant,
        hash_token(&refresh_a2),
        "aucune rotation sur un jeton réutilisé"
    );

    // Le jeton d'accès issu de la rotation et le jeton courant T2 sont refusés
    // immédiatement (famille révoquée).
    let (status, corps) = get_session(&app, &access_a2).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    session_refusee(&corps);
    let (status, refus) = rafraichir(&app, &refresh_a2).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    session_refusee(&refus);

    // L'autre session (famille B) n'est pas affectée.
    let (status, session_json) = get_session(&app, &access_b).await;
    assert_eq!(status, StatusCode::OK, "corps : {session_json}");
    let (status, rotation_b) = rafraichir(&app, &refresh_b).await;
    assert_eq!(status, StatusCode::OK, "corps : {rotation_b}");
    assert_ne!(
        rotation_b["refresh_token"].as_str().expect("refresh B2"),
        refresh_b
    );

    // Audit : un seul événement de révocation pour la famille A, sans jeton ni
    // PII, et aucun doublon lors d'une nouvelle présentation du même jeton.
    let evenements = evenements_audit(&admin, tenant.as_uuid(), user).await?;
    let revocations: Vec<&Value> = evenements
        .iter()
        .filter(|(action, metadata)| {
            action == "iam.session_revoked" && metadata["reason"] == "refresh_token_reuse"
        })
        .map(|(_, metadata)| metadata)
        .collect();
    assert_eq!(revocations.len(), 1, "audit réutilisation : {evenements:?}");
    let revocation = revocations[0];
    assert_eq!(revocation["session_id"], session_id_a.to_string());
    assert_eq!(revocation["user_id"], user.to_string());
    assert_eq!(revocation["membership_id"], membership.to_string());

    let (status, refus) = rafraichir(&app, &refresh_a1).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    session_refusee(&refus);
    let revocations_apres: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.session_revoked'
           AND metadata->>'user_id' = $2
           AND metadata->>'reason' = 'refresh_token_reuse'",
    )
    .bind(tenant.as_uuid())
    .bind(user.to_string())
    .fetch_one(&admin)
    .await?;
    assert_eq!(revocations_apres, 1, "aucun doublon d'audit");

    // Jeton inconnu (format valide mais jamais émis) : refus générique, aucun
    // événement ni changement d'état.
    let inconnu = "a".repeat(64);
    let (status, refus) = rafraichir(&app, &inconnu).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    session_refusee(&refus);
    let revocations_finales: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.session_revoked'
           AND metadata->>'reason' = 'refresh_token_reuse'",
    )
    .bind(tenant.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(revocations_finales, 1);

    let audit_brut = evenements
        .iter()
        .map(|(_, metadata)| metadata.to_string())
        .collect::<String>();
    assert!(!audit_brut.contains(&refresh_a1));
    assert!(!audit_brut.contains(&refresh_a2));
    assert!(!audit_brut.contains(&refresh_b));
    assert!(!audit_brut.contains(&email));

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn une_session_revoquee_ou_un_compte_desactive_refuse_immediatement_le_rafraichissement()
-> anyhow::Result<()> {
    let Contexte {
        admin,
        app_pool: _,
        app,
    } = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("refus-a-{suffixe}"),
        "Refus Alpha",
        "active",
    )
    .await?;
    let email = format!("refus-{suffixe}@example.rdc");
    let user = creer_utilisateur(
        &admin,
        &email,
        &hash_password("MotDePasseRefus2026").expect("hachage"),
        "active",
    )
    .await?;
    let membership = creer_appartenance(&admin, tenant, user).await?;

    // Session révoquée par déconnexion : le jeton de rafraîchissement est
    // refusé immédiatement, sans rotation.
    let (status, session1) = connecter(&app, &email, "MotDePasseRefus2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {session1}");
    let access1 = session1["access_token"].as_str().expect("access1");
    let refresh1 = session1["refresh_token"].as_str().expect("refresh1");
    let reponse = app
        .clone()
        .oneshot(requete_post(CHEMIN_DECONNEXION, Some(access1), None))
        .await
        .expect("réponse");
    assert_eq!(reponse.status(), StatusCode::NO_CONTENT);
    let (status, refus) = rafraichir(&app, refresh1).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    session_refusee(&refus);
    let (statut, raison, hash): (String, Option<String>, String) =
        sqlx::query_as("SELECT status, revoked_reason, refresh_token_hash FROM sessions WHERE refresh_token_hash = $1")
            .bind(hash_token(refresh1))
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut, "revoked");
    assert_eq!(raison.as_deref(), Some("logout"));
    assert_eq!(hash, hash_token(refresh1), "pas de rotation sur refus");

    // Nouvelle session active : désactivation du compte, révocation de
    // l'appartenance, suspension de l'établissement → refus immédiat ; aucun
    // de ces refus ne révoque ni ne fait tourner la session.
    let (status, session2) = connecter(&app, &email, "MotDePasseRefus2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {session2}");
    let access2 = session2["access_token"].as_str().expect("access2");
    let refresh2 = session2["refresh_token"].as_str().expect("refresh2");
    let session_id2: Uuid =
        sqlx::query_scalar("SELECT id FROM sessions WHERE refresh_token_hash = $1")
            .bind(hash_token(refresh2))
            .fetch_one(&admin)
            .await?;

    sqlx::query("UPDATE users SET status = 'disabled' WHERE id = $1")
        .bind(user)
        .execute(&admin)
        .await?;
    let (status, refus) = rafraichir(&app, refresh2).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "compte désactivé : {refus}"
    );
    session_refusee(&refus);
    let (status, corps) = get_session(&app, access2).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    session_refusee(&corps);
    sqlx::query("UPDATE users SET status = 'active' WHERE id = $1")
        .bind(user)
        .execute(&admin)
        .await?;

    sqlx::query("UPDATE tenant_memberships SET status = 'revoked' WHERE id = $1")
        .bind(membership)
        .execute(&admin)
        .await?;
    let (status, refus) = rafraichir(&app, refresh2).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "appartenance révoquée : {refus}"
    );
    session_refusee(&refus);
    sqlx::query("UPDATE tenant_memberships SET status = 'active' WHERE id = $1")
        .bind(membership)
        .execute(&admin)
        .await?;

    sqlx::query("UPDATE tenants SET status = 'suspended' WHERE id = $1")
        .bind(tenant.as_uuid())
        .execute(&admin)
        .await?;
    let (status, refus) = rafraichir(&app, refresh2).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "établissement suspendu : {refus}"
    );
    session_refusee(&refus);
    sqlx::query("UPDATE tenants SET status = 'active' WHERE id = $1")
        .bind(tenant.as_uuid())
        .execute(&admin)
        .await?;

    let (statut, version, hash_courant): (String, i64, String) =
        sqlx::query_as("SELECT status, version, refresh_token_hash FROM sessions WHERE id = $1")
            .bind(session_id2)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut, "active", "aucun refus n'a révoqué la session");
    assert_eq!(version, 1);
    assert_eq!(hash_courant, hash_token(refresh2));
    let historique: i64 =
        sqlx::query_scalar("SELECT count(*) FROM session_refresh_history WHERE session_id = $1")
            .bind(session_id2)
            .fetch_one(&admin)
            .await?;
    assert_eq!(historique, 0, "aucune rotation sur refus");

    // Une fois le compte et le tenant rétablis, le rafraîchissement aboutit
    // et fait tourner le jeton.
    let (status, rotation) = rafraichir(&app, refresh2).await;
    assert_eq!(status, StatusCode::OK, "corps : {rotation}");
    let refresh3 = rotation["refresh_token"].as_str().expect("refresh3");
    assert_ne!(refresh3, refresh2);
    let historique: i64 =
        sqlx::query_scalar("SELECT count(*) FROM session_refresh_history WHERE session_id = $1")
            .bind(session_id2)
            .fetch_one(&admin)
            .await?;
    assert_eq!(historique, 1);

    // Aucune révocation pour réutilisation n'a été auditée dans ce scénario.
    let reutilisations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.session_revoked'
           AND metadata->>'reason' = 'refresh_token_reuse'",
    )
    .bind(tenant.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(reutilisations, 0);

    Ok(())
}
