//! Tests d'intégration HTTP des sessions, de la sélection et de la bascule
//! d'établissement (US-02-04, FR-IAM-002, FR-AUTH-008, UX-AUTH-02).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre les critères d'acceptation :
//! - une seule appartenance active ouvre directement le tenant et émet des
//!   jetons d'accès/rafraîchissement (hachage seul en base) ;
//! - plusieurs appartenances affichent le flux de sélection : aucun jeton de
//!   session n'est émis avant le choix d'établissement ;
//! - les jetons sont vérifiés côté serveur à chaque requête (signature, type,
//!   expiration, session, version, compte, tenant, appartenance) ;
//! - la bascule révoque l'ancienne session, purge l'état et émet de nouveaux
//!   jetons pour le tenant cible ;
//! - un tenant non autorisé est refusé (`403 TENANT_NOT_AUTHORIZED`) même avec
//!   un identifiant UUID valide, un ticket ou un jeton authentique ;
//! - toute révocation (appartenance, compte, tenant, session) est prise en
//!   compte immédiatement sans attendre l'expiration du jeton ;
//! - zéro privilège direct de `app_rw` sur la table `sessions`.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{
    AccessClaims, SelectionClaims, hash_password, hash_token, sign_access_token,
    sign_selection_ticket,
};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_SELECTION: &str = "/api/v1/auth/select-tenant";
const CHEMIN_BASCULE: &str = "/api/v1/auth/switch-tenant";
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

fn requete_json(uri: &str, jeton: Option<&str>, corps: Option<Value>) -> Request<Body> {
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
        .oneshot(requete_json(uri, jeton, corps))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn post_statut(app: &axum::Router, uri: &str, jeton: Option<&str>) -> StatusCode {
    app.clone()
        .oneshot(requete_json(uri, jeton, None))
        .await
        .expect("réponse")
        .status()
}

async fn get_session(app: &axum::Router, jeton: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method("GET").uri(CHEMIN_SESSION);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    let reponse = app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("requête de test valide"))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn tenter_connexion(
    app: &axum::Router,
    email: &str,
    mot_de_passe: &str,
) -> (StatusCode, Value) {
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

fn alterer_signature(jeton: &str) -> String {
    let mut parties: Vec<String> = jeton.split('.').map(str::to_string).collect();
    let signature = &mut parties[2];
    let premier = signature.remove(0);
    let remplacement = if premier == 'A' { 'B' } else { 'A' };
    signature.insert(0, remplacement);
    parties.join(".")
}

fn jeton_pour(
    secret: &[u8],
    user_id: Uuid,
    session_id: Uuid,
    tenant: TenantId,
    ver: i64,
) -> String {
    let maintenant = crate::session::maintenant_unix();
    sign_access_token(
        secret,
        &AccessClaims {
            sub: user_id,
            sid: session_id,
            tenant_id: tenant,
            ver,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 900,
        },
    )
}

async fn session_refusee(app: &axum::Router, jeton: &str) -> anyhow::Result<()> {
    let (status, corps) = get_session(app, Some(jeton)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "corps : {corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");
    assert_eq!(
        corps["message"],
        "Votre session n'est pas valide. Connectez-vous à nouveau."
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn une_seule_appartenance_ouvre_le_tenant_et_emet_des_jetons_verifies() -> anyhow::Result<()>
{
    let Contexte {
        admin,
        app_pool,
        app,
    } = preparer_contexte().await?;

    // `app_rw` n'a aucun accès direct à la table de plateforme sessions.
    let acces = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM sessions")
        .fetch_one(&app_pool)
        .await
        .expect_err("app_rw ne doit pas lire directement sessions");
    assert_eq!(code_sqlstate(&acces).as_deref(), Some("42501"));

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant_a = creer_tenant(
        &admin,
        format!("session-a-{suffixe}"),
        "Alpha Session",
        "active",
    )
    .await?;
    let email = format!("unique-{suffixe}@example.rdc");
    let user = creer_utilisateur(
        &admin,
        &email,
        &hash_password("MotDePasseUnique2026").expect("hachage"),
        "active",
    )
    .await?;
    let membership = creer_appartenance(&admin, tenant_a, user).await?;

    // Connexion avec une seule appartenance : session ouverte directement.
    let (status, corps) = tenter_connexion(&app, &email, "MotDePasseUnique2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {corps}");
    assert_eq!(corps["selection_required"], false);
    assert_eq!(corps["token_type"], "Bearer");
    assert_eq!(corps["expires_in"], 900);
    assert_eq!(corps["refresh_expires_in"], 30 * 24 * 3600);
    assert_eq!(corps["user_id"], user.to_string());
    assert_eq!(corps["email"], email);
    assert_eq!(corps["tenant"]["membership_id"], membership.to_string());
    assert_eq!(corps["tenant"]["tenant_id"], tenant_a.to_string());
    assert_eq!(corps["tenant"]["tenant_name"], "Alpha Session");
    assert_eq!(corps["memberships"].as_array().map(Vec::len), Some(1));
    assert!(corps.get("selection_ticket").is_none());
    let access_token = corps["access_token"]
        .as_str()
        .expect("access_token")
        .to_string();
    let refresh_token = corps["refresh_token"]
        .as_str()
        .expect("refresh_token")
        .to_string();
    assert_eq!(refresh_token.len(), 64);
    assert!(!corps.to_string().contains("$argon2id$"));

    // Session en base : seul le hachage SHA-256 du refresh est stocké.
    let sessions: Vec<(Uuid, Uuid, Uuid, Uuid, String, String, i64)> = sqlx::query_as(
        "SELECT id, user_id, tenant_id, membership_id, refresh_token_hash, status, version
         FROM sessions WHERE user_id = $1",
    )
    .bind(user)
    .fetch_all(&admin)
    .await?;
    assert_eq!(sessions.len(), 1, "une seule session créée");
    let (session_id, user_row, tenant_row, membership_row, hash, statut, version) = &sessions[0];
    assert_eq!(*user_row, user);
    assert_eq!(*tenant_row, tenant_a.as_uuid());
    assert_eq!(*membership_row, membership);
    assert_eq!(hash, &hash_token(&refresh_token));
    assert_ne!(hash, &refresh_token);
    assert_eq!(statut, "active");
    assert_eq!(*version, 1);

    // Audit : plus aucun jeton ni PII, création de session tracée.
    let evenements = evenements_audit(&admin, tenant_a.as_uuid(), user).await?;
    assert!(
        evenements
            .iter()
            .any(|(action, _)| action == "iam.login_succeeded"),
        "audit connexion : {evenements:?}"
    );
    let creation = evenements
        .iter()
        .find(|(action, _)| action == "iam.session_created")
        .unwrap_or_else(|| panic!("audit session_created : {evenements:?}"));
    assert_eq!(creation.1["session_id"], session_id.to_string());
    assert_eq!(creation.1["membership_id"], membership.to_string());
    assert_eq!(creation.1["method"], "password");
    let audit_brut = evenements
        .iter()
        .map(|(_, metadata)| metadata.to_string())
        .collect::<String>();
    assert!(!audit_brut.contains(&access_token));
    assert!(!audit_brut.contains(&refresh_token));
    assert!(!audit_brut.contains(&email));

    // GET /session avec le jeton émis : contexte et appartenances actives.
    let (status, session_json) = get_session(&app, Some(&access_token)).await;
    assert_eq!(status, StatusCode::OK, "corps : {session_json}");
    assert_eq!(session_json["user_id"], user.to_string());
    assert_eq!(session_json["email"], email);
    assert_eq!(
        session_json["tenant"]["membership_id"],
        membership.to_string()
    );
    assert_eq!(session_json["tenant"]["tenant_id"], tenant_a.to_string());
    assert_eq!(session_json["tenant"]["tenant_name"], "Alpha Session");
    assert_eq!(
        session_json["memberships"].as_array().map(Vec::len),
        Some(1)
    );
    assert!(session_json.get("access_token").is_none());

    // Vérifications serveur : jeton altéré, forgé avec un autre secret,
    // mauvaise version, expiré → 401 SESSION_INVALID.
    let secret = AuthConfig::pour_tests().secret().to_vec();
    let altere = alterer_signature(&access_token);
    session_refusee(&app, &altere).await?;
    let forge = jeton_pour(
        b"secret-hostile-de-32-octets-minimum-0000000000",
        user,
        *session_id,
        TenantId::from_uuid(tenant_a.as_uuid()),
        1,
    );
    session_refusee(&app, &forge).await?;
    let mauvaise_version = jeton_pour(
        &secret,
        user,
        *session_id,
        TenantId::from_uuid(tenant_a.as_uuid()),
        99,
    );
    session_refusee(&app, &mauvaise_version).await?;
    let maintenant = crate::session::maintenant_unix();
    let expire = sign_access_token(
        &secret,
        &AccessClaims {
            sub: user,
            sid: *session_id,
            tenant_id: TenantId::from_uuid(tenant_a.as_uuid()),
            ver: 1,
            jti: Uuid::now_v7(),
            iat: maintenant - 3600,
            exp: maintenant - 1,
        },
    );
    session_refusee(&app, &expire).await?;

    // Révocation d'appartenance, désactivation du compte, suspension du tenant :
    // refus immédiat sans attendre l'expiration du jeton.
    sqlx::query("UPDATE tenant_memberships SET status = 'revoked' WHERE id = $1")
        .bind(membership)
        .execute(&admin)
        .await?;
    session_refusee(&app, &access_token).await?;
    sqlx::query("UPDATE tenant_memberships SET status = 'active' WHERE id = $1")
        .bind(membership)
        .execute(&admin)
        .await?;
    let (status, _) = get_session(&app, Some(&access_token)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "appartenance rétablie : session valide"
    );

    sqlx::query("UPDATE users SET status = 'disabled' WHERE id = $1")
        .bind(user)
        .execute(&admin)
        .await?;
    session_refusee(&app, &access_token).await?;
    sqlx::query("UPDATE users SET status = 'active' WHERE id = $1")
        .bind(user)
        .execute(&admin)
        .await?;

    sqlx::query("UPDATE tenants SET status = 'suspended' WHERE id = $1")
        .bind(tenant_a.as_uuid())
        .execute(&admin)
        .await?;
    session_refusee(&app, &access_token).await?;
    sqlx::query("UPDATE tenants SET status = 'active' WHERE id = $1")
        .bind(tenant_a.as_uuid())
        .execute(&admin)
        .await?;

    // Déconnexion : session révoquée, version incrémentée, audit sans PII,
    // ancien jeton refusé, second appel idempotent.
    let status = post_statut(&app, CHEMIN_DECONNEXION, Some(&access_token)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (statut, raison, version): (String, Option<String>, i64) =
        sqlx::query_as("SELECT status, revoked_reason, version FROM sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut, "revoked");
    assert_eq!(raison.as_deref(), Some("logout"));
    assert_eq!(version, 2);
    let evenements = evenements_audit(&admin, tenant_a.as_uuid(), user).await?;
    let revocation = evenements
        .iter()
        .find(|(action, _)| action == "iam.session_revoked")
        .unwrap_or_else(|| panic!("audit session_revoked : {evenements:?}"));
    assert_eq!(revocation.1["session_id"], session_id.to_string());
    assert_eq!(revocation.1["reason"], "logout");
    session_refusee(&app, &access_token).await?;
    let status = post_statut(&app, CHEMIN_DECONNEXION, Some(&access_token)).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "déconnexion idempotente");
    let revocations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.session_revoked'
           AND metadata->>'user_id' = $2 AND metadata->>'reason' = 'logout'",
    )
    .bind(tenant_a.as_uuid())
    .bind(user.to_string())
    .fetch_one(&admin)
    .await?;
    assert_eq!(revocations, 1, "aucun doublon d'audit de déconnexion");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn plusieurs_appartenances_exigent_le_choix_puis_reverifient_l_autorisation()
-> anyhow::Result<()> {
    let Contexte {
        admin,
        app_pool: _,
        app,
    } = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant_a = creer_tenant(
        &admin,
        format!("select-a-{suffixe}"),
        "Sélection Alpha",
        "active",
    )
    .await?;
    let tenant_b = creer_tenant(
        &admin,
        format!("select-b-{suffixe}"),
        "Sélection Beta",
        "active",
    )
    .await?;
    let tenant_s = creer_tenant(
        &admin,
        format!("select-s-{suffixe}"),
        "Sélection Suspendu",
        "suspended",
    )
    .await?;
    let tenant_c = creer_tenant(
        &admin,
        format!("select-c-{suffixe}"),
        "Sélection Sans Appartenance",
        "active",
    )
    .await?;
    let email = format!("multi-select-{suffixe}@example.rdc");
    let user = creer_utilisateur(
        &admin,
        &email,
        &hash_password("MotDePasseSelection2026").expect("hachage"),
        "active",
    )
    .await?;
    let membership_a = creer_appartenance(&admin, tenant_a, user).await?;
    creer_appartenance(&admin, tenant_b, user).await?;
    creer_appartenance(&admin, tenant_s, user).await?;

    // Connexion multi-appartenance : aucun jeton de session, ticket court.
    let (status, corps) = tenter_connexion(&app, &email, "MotDePasseSelection2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {corps}");
    assert_eq!(corps["selection_required"], true);
    assert_eq!(corps["selection_expires_in"], 300);
    assert_eq!(corps["user_id"], user.to_string());
    assert_eq!(corps["email"], email);
    let appartenances = corps["memberships"].as_array().expect("memberships");
    assert_eq!(appartenances.len(), 2, "seuls les tenants actifs : {corps}");
    assert!(!corps.to_string().contains(&tenant_s.to_string()));
    assert!(!corps.to_string().contains("Sélection Suspendu"));
    assert!(corps.get("access_token").is_none());
    assert!(corps.get("refresh_token").is_none());
    let ticket = corps["selection_ticket"]
        .as_str()
        .expect("selection_ticket")
        .to_string();
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1")
        .bind(user)
        .fetch_one(&admin)
        .await?;
    assert_eq!(sessions, 0, "aucune session avant le choix d'établissement");
    let evenements_a = evenements_audit(&admin, tenant_a.as_uuid(), user).await?;
    assert!(
        evenements_a
            .iter()
            .all(|(action, _)| action != "iam.session_created"),
        "aucune session auditée avant le choix : {evenements_a:?}"
    );

    // Tenant actif sans appartenance → 403 générique, aucune session.
    let (status, refus) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({ "selection_ticket": ticket, "tenant_id": tenant_c.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refus["code"], "TENANT_NOT_AUTHORIZED");
    assert_eq!(
        refus["message"],
        "Vous n'êtes pas autorisé à accéder à cet établissement."
    );
    assert!(!refus.to_string().contains("Sélection Sans Appartenance"));
    let (status, refus) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({ "selection_ticket": ticket, "tenant_id": tenant_s.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "tenant suspendu : {refus}");
    assert_eq!(refus["code"], "TENANT_NOT_AUTHORIZED");
    let (status, refus) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({
            "selection_ticket": ticket,
            "tenant_id": Uuid::now_v7().to_string(),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "tenant inexistant : {refus}");
    assert_eq!(refus["code"], "TENANT_NOT_AUTHORIZED");
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1")
        .bind(user)
        .fetch_one(&admin)
        .await?;
    assert_eq!(sessions, 0, "aucune session créée sur refus");

    // Ticket valide + tenant autorisé → session scopée et jetons émis.
    let (status, session_a) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({ "selection_ticket": ticket, "tenant_id": tenant_a.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {session_a}");
    assert_eq!(session_a["selection_required"], false);
    assert_eq!(session_a["tenant"]["tenant_id"], tenant_a.to_string());
    assert_eq!(session_a["tenant"]["tenant_name"], "Sélection Alpha");
    assert_eq!(
        session_a["tenant"]["membership_id"],
        membership_a.to_string()
    );
    assert_eq!(session_a["memberships"].as_array().map(Vec::len), Some(2));
    let access_a = session_a["access_token"]
        .as_str()
        .expect("access_token")
        .to_string();
    let refresh_a = session_a["refresh_token"]
        .as_str()
        .expect("refresh_token")
        .to_string();
    let sessions: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT id, tenant_id, membership_id::text, refresh_token_hash
         FROM sessions WHERE user_id = $1",
    )
    .bind(user)
    .fetch_all(&admin)
    .await?;
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].1, tenant_a.as_uuid());
    assert_eq!(sessions[0].2, membership_a.to_string());
    assert_eq!(sessions[0].3, hash_token(&refresh_a));
    let session_id_a = sessions[0].0;
    let evenements_a = evenements_audit(&admin, tenant_a.as_uuid(), user).await?;
    let creation = evenements_a
        .iter()
        .find(|(action, _)| action == "iam.session_created")
        .unwrap_or_else(|| panic!("audit session_created A : {evenements_a:?}"));
    assert_eq!(creation.1["session_id"], session_id_a.to_string());
    assert_eq!(creation.1["membership_id"], membership_a.to_string());
    assert_eq!(creation.1["method"], "tenant_selection");
    assert!(creation.1["selection_ticket_jti"].is_string());
    let evenements_b = evenements_audit(&admin, tenant_b.as_uuid(), user).await?;
    assert!(
        evenements_b
            .iter()
            .all(|(action, _)| action != "iam.session_created"),
        "aucune session créée dans le tenant non choisi : {evenements_b:?}"
    );

    let (status, session_json) = get_session(&app, Some(&access_a)).await;
    assert_eq!(status, StatusCode::OK, "corps : {session_json}");
    assert_eq!(session_json["tenant"]["tenant_id"], tenant_a.to_string());
    assert_eq!(
        session_json["memberships"].as_array().map(Vec::len),
        Some(2)
    );

    // Révocation de l'appartenance A : le jeton émis devient inutilisable et
    // une nouvelle sélection vers A est refusée (re-vérification serveur).
    sqlx::query("UPDATE tenant_memberships SET status = 'revoked' WHERE id = $1")
        .bind(membership_a)
        .execute(&admin)
        .await?;
    session_refusee(&app, &access_a).await?;
    let (status, refus) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({ "selection_ticket": ticket, "tenant_id": tenant_a.to_string() })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "re-sélection refusée : {refus}"
    );
    assert_eq!(refus["code"], "TENANT_NOT_AUTHORIZED");

    // L'autre établissement encore autorisé reste sélectionnable (le ticket
    // est court et re-vérifié à chaque emploi — limite documentée).
    let (status, session_b) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({ "selection_ticket": ticket, "tenant_id": tenant_b.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {session_b}");
    assert_eq!(session_b["tenant"]["tenant_id"], tenant_b.to_string());
    assert_eq!(session_b["tenant"]["tenant_name"], "Sélection Beta");
    assert_eq!(session_b["memberships"].as_array().map(Vec::len), Some(1));
    let access_b = session_b["access_token"].as_str().expect("access_token");
    let (status, session_json) = get_session(&app, Some(access_b)).await;
    assert_eq!(status, StatusCode::OK, "corps : {session_json}");
    assert_eq!(session_json["tenant"]["tenant_id"], tenant_b.to_string());

    // Ticket correctement signé mais expiré → 401 SELECTION_TICKET_INVALID.
    let secret = AuthConfig::pour_tests().secret().to_vec();
    let maintenant = crate::session::maintenant_unix();
    let ticket_expire = sign_selection_ticket(
        &secret,
        &SelectionClaims {
            sub: user,
            empreinte: "0123456789abcdef".to_string(),
            jti: Uuid::now_v7(),
            iat: maintenant - 600,
            exp: maintenant - 300,
        },
    );
    let (status, corps) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({ "selection_ticket": ticket_expire, "tenant_id": tenant_b.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "SELECTION_TICKET_INVALID");
    assert_eq!(
        corps["message"],
        "Votre sélection a expiré. Reconnectez-vous."
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn bascule_d_etablissement_revoque_l_ancienne_session_et_refuse_les_tenants_non_autorises()
-> anyhow::Result<()> {
    let Contexte {
        admin,
        app_pool: _,
        app,
    } = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant_a = creer_tenant(
        &admin,
        format!("switch-a-{suffixe}"),
        "Bascule Alpha",
        "active",
    )
    .await?;
    let tenant_b = creer_tenant(
        &admin,
        format!("switch-b-{suffixe}"),
        "Bascule Beta",
        "active",
    )
    .await?;
    let tenant_c = creer_tenant(
        &admin,
        format!("switch-c-{suffixe}"),
        "Bascule Sans Appartenance",
        "active",
    )
    .await?;
    let email = format!("switch-{suffixe}@example.rdc");
    let user = creer_utilisateur(
        &admin,
        &email,
        &hash_password("MotDePasseBascule2026").expect("hachage"),
        "active",
    )
    .await?;
    let membership_a = creer_appartenance(&admin, tenant_a, user).await?;
    let membership_b = creer_appartenance(&admin, tenant_b, user).await?;

    // Connexion multi → sélection de A pour ouvrir la session courante.
    let (status, connexion) = tenter_connexion(&app, &email, "MotDePasseBascule2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {connexion}");
    let ticket = connexion["selection_ticket"].as_str().expect("ticket");
    let (status, session_a) = post_json(
        &app,
        CHEMIN_SELECTION,
        None,
        Some(json!({ "selection_ticket": ticket, "tenant_id": tenant_a.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {session_a}");
    assert_eq!(session_a["tenant"]["tenant_id"], tenant_a.to_string());
    assert_eq!(
        session_a["tenant"]["membership_id"],
        membership_a.to_string()
    );
    let access_a = session_a["access_token"]
        .as_str()
        .expect("access_token")
        .to_string();
    let refresh_a = session_a["refresh_token"].as_str().expect("refresh");
    let session_id_a: Uuid = sqlx::query_scalar(
        "SELECT id FROM sessions WHERE user_id = $1 AND tenant_id = $2 AND status = 'active'",
    )
    .bind(user)
    .bind(tenant_a.as_uuid())
    .fetch_one(&admin)
    .await?;

    // Bascule vers le tenant courant → 422 VALIDATION_ERROR.
    let (status, corps) = post_json(
        &app,
        CHEMIN_BASCULE,
        Some(&access_a),
        Some(json!({ "tenant_id": tenant_a.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");

    // Bascule vers un tenant non autorisé → 403, session courante conservée,
    // refus audité dans le tenant courant.
    let (status, refus) = post_json(
        &app,
        CHEMIN_BASCULE,
        Some(&access_a),
        Some(json!({ "tenant_id": tenant_c.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refus["code"], "TENANT_NOT_AUTHORIZED");
    assert_eq!(
        refus["message"],
        "Vous n'êtes pas autorisé à accéder à cet établissement."
    );
    assert!(!refus.to_string().contains("Bascule Sans Appartenance"));
    let (status, _) = get_session(&app, Some(&access_a)).await;
    assert_eq!(status, StatusCode::OK, "session courante toujours valide");
    let evenements_a = evenements_audit(&admin, tenant_a.as_uuid(), user).await?;
    let refus_audit = evenements_a
        .iter()
        .find(|(action, _)| action == "iam.tenant_switch_refused")
        .unwrap_or_else(|| panic!("audit tenant_switch_refused : {evenements_a:?}"));
    assert_eq!(refus_audit.1["session_id"], session_id_a.to_string());
    let nomme = |evenements: &[(String, Value)], ecole: TenantId| {
        format!("{evenements:?}").contains(&ecole.to_string())
    };
    assert!(
        !nomme(&evenements_a, tenant_c),
        "le journal d'une école ne nomme pas l'autre : {evenements_a:?}"
    );

    // Bascule valide A → B : 200 avec nouveaux jetons scopés B.
    let (status, session_b) = post_json(
        &app,
        CHEMIN_BASCULE,
        Some(&access_a),
        Some(json!({ "tenant_id": tenant_b.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {session_b}");
    assert_eq!(session_b["selection_required"], false);
    assert_eq!(session_b["tenant"]["tenant_id"], tenant_b.to_string());
    assert_eq!(session_b["tenant"]["tenant_name"], "Bascule Beta");
    assert_eq!(
        session_b["tenant"]["membership_id"],
        membership_b.to_string()
    );
    assert_eq!(session_b["memberships"].as_array().map(Vec::len), Some(2));
    let access_b = session_b["access_token"]
        .as_str()
        .expect("access_token")
        .to_string();
    let refresh_b = session_b["refresh_token"]
        .as_str()
        .expect("refresh_token")
        .to_string();
    assert_ne!(access_b, access_a);
    assert_ne!(refresh_b, refresh_a);

    // Ancienne session révoquée (version incrémentée) et auditée.
    let (statut_a, raison_a, version_a): (String, Option<String>, i64) =
        sqlx::query_as("SELECT status, revoked_reason, version FROM sessions WHERE id = $1")
            .bind(session_id_a)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_a, "revoked");
    assert_eq!(raison_a.as_deref(), Some("tenant_switch"));
    assert_eq!(version_a, 2);
    let evenements_a = evenements_audit(&admin, tenant_a.as_uuid(), user).await?;
    let revocation = evenements_a
        .iter()
        .find(|(action, _)| action == "iam.session_revoked")
        .unwrap_or_else(|| panic!("audit session_revoked A : {evenements_a:?}"));
    assert_eq!(revocation.1["session_id"], session_id_a.to_string());
    assert_eq!(revocation.1["reason"], "tenant_switch");
    assert!(!nomme(&evenements_a, tenant_b), "{evenements_a:?}");

    // Nouvelle session active dans B, liée à l'appartenance B, auditée sans dire
    // d'où la personne vient.
    let sessions_b: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT id, membership_id, refresh_token_hash, status
         FROM sessions WHERE user_id = $1 AND tenant_id = $2",
    )
    .bind(user)
    .bind(tenant_b.as_uuid())
    .fetch_all(&admin)
    .await?;
    assert_eq!(sessions_b.len(), 1);
    let (session_id_b, membership_row, hash_b, statut_b) = &sessions_b[0];
    assert_eq!(*membership_row, membership_b);
    assert_eq!(hash_b, &hash_token(&refresh_b));
    assert_eq!(statut_b, "active");
    let evenements_b = evenements_audit(&admin, tenant_b.as_uuid(), user).await?;
    let creation_b = evenements_b
        .iter()
        .find(|(action, _)| action == "iam.session_created")
        .unwrap_or_else(|| panic!("audit session_created B : {evenements_b:?}"));
    assert_eq!(creation_b.1["session_id"], session_id_b.to_string());
    assert_eq!(creation_b.1["membership_id"], membership_b.to_string());
    assert_eq!(creation_b.1["method"], "tenant_switch");
    assert!(!nomme(&evenements_b, tenant_a), "{evenements_b:?}");
    assert!(
        !format!("{evenements_b:?}").contains(&session_id_a.to_string()),
        "{evenements_b:?}"
    );

    // L'ancien jeton est refusé immédiatement ; le nouveau ouvre B.
    session_refusee(&app, &access_a).await?;
    let (status, session_json) = get_session(&app, Some(&access_b)).await;
    assert_eq!(status, StatusCode::OK, "corps : {session_json}");
    assert_eq!(session_json["tenant"]["tenant_id"], tenant_b.to_string());
    assert_eq!(session_json["tenant"]["tenant_name"], "Bascule Beta");

    // Déconnexion de la nouvelle session.
    let status = post_statut(&app, CHEMIN_DECONNEXION, Some(&access_b)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    session_refusee(&app, &access_b).await?;
    let total_sessions: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1")
            .bind(user)
            .fetch_one(&admin)
            .await?;
    assert_eq!(total_sessions, 2, "une session par établissement successif");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn une_bascule_ne_dispense_pas_du_second_facteur_impose() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    let (autre, _) = banc.autre_etablissement().await;
    let appartenance = creer_appartenance(&banc.admin, TenantId::from_uuid(autre), compte.user_id)
        .await
        .expect("seconde école");
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         VALUES ($1, $2, $3, 'system', 'COMPTABLE', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(autre)
    .bind(appartenance)
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("comptable de la seconde école");

    let cible = json!({ "tenant_id": autre });
    let (statut, corps) = banc
        .appeler("POST", CHEMIN_BASCULE, &compte, Some(cible.clone()))
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");
    // La session ouverte dans la première école n'est pas coupée.
    let (statut, _) = banc.appeler("GET", "/api/v1/me", &compte, None).await;
    assert_eq!(statut, StatusCode::OK);

    for sql in [
        "INSERT INTO mfa_credentials (user_id, secret_encrypted, enabled_at)
         VALUES ($1, repeat('a', 64), now())",
        "UPDATE users SET mfa_enabled = true WHERE id = $1",
    ] {
        sqlx::query(sql)
            .bind(compte.user_id)
            .execute(&banc.admin)
            .await
            .expect("second facteur");
    }
    let (statut, corps) = banc
        .appeler("POST", CHEMIN_BASCULE, &compte, Some(cible))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

/// UX-AUTH-02 : chaque école dit ce que la personne y est et quand elle l'a ouverte ; la
/// dernière ouverte vient d'abord, quel que soit l'appareil.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_choix_d_ecole_dit_le_role_et_propose_la_derniere_ouverte() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let compte = banc.compte("COMPTABLE").await;
    let (autre, _) = banc.autre_etablissement().await;
    let membership = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', true, now())",
    )
    .bind(membership)
    .bind(autre)
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("seconde école");
    let ecoles = async || {
        let (statut, corps) = banc
            .appeler("GET", "/api/v1/auth/session", &compte, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["memberships"].as_array().expect("écoles").clone()
    };

    let avant = ecoles().await;
    assert_eq!(avant.len(), 2);
    assert_eq!(avant[0]["tenant_id"], banc.tenant.to_string());
    assert_eq!(avant[0]["roles"], json!(["Comptable"]));
    assert_eq!(avant[0]["is_owner"], false);
    assert!(avant[0]["last_opened_at"].is_string());
    assert_eq!(avant[1]["roles"], json!([]));
    assert_eq!(avant[1]["is_owner"], true);
    assert_eq!(avant[1]["last_opened_at"], Value::Null);

    // L'autre école, ouverte plus récemment sur n'importe quel appareil, passe devant.
    sqlx::query(
        "INSERT INTO sessions (id, user_id, tenant_id, membership_id, refresh_token_hash,
                               refresh_expires_at, expires_at, last_activity_at)
         SELECT $1, user_id, $2, $3, encode(sha256($1::text::bytea), 'hex'),
                refresh_expires_at, expires_at, now() + interval '1 minute'
         FROM sessions WHERE user_id = $4",
    )
    .bind(Uuid::now_v7())
    .bind(autre)
    .bind(membership)
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("session ailleurs");
    let apres = ecoles().await;
    assert_eq!(apres[0]["tenant_id"], autre.to_string());
}

/// Ce que `/me` dit pour protéger un compte : l'adresse à prouver, l'écran à couvrir.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn moi_dit_si_l_adresse_est_verifiee_et_si_l_ecran_se_verrouille() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let moi = async |compte: &crate::banc::Compte| {
        banc.appeler("GET", "/api/v1/me", compte, None).await.1
    };
    let comptable = banc.compte("COMPTABLE").await;
    let enseignant = banc.compte("ENSEIGNANT").await;
    assert_eq!(moi(&comptable).await["idle_lock"], true);
    assert_eq!(moi(&banc.directeur).await["idle_lock"], true);
    assert_eq!(moi(&enseignant).await["idle_lock"], false);

    for verifiee in [false, true] {
        sqlx::query(
            "UPDATE users SET email_verified_at = CASE WHEN $2 THEN now() END WHERE id = $1",
        )
        .bind(enseignant.user_id)
        .bind(verifiee)
        .execute(&banc.admin)
        .await
        .expect("adresse");
        assert_eq!(moi(&enseignant).await["user"]["email_verified"], verifiee);
    }
}
