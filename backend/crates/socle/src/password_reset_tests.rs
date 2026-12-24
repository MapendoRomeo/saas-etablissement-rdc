//! Tests d'intégration HTTP de la réinitialisation de mot de passe oublié
//! (US-02-07, FR-AUTH-004, UX-AUTH-05).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre : demande sans énumération de comptes (202 identique e-mail inconnu /
//! désactivé / actif), jeton à usage unique haché SHA-256 et expirant en
//! 60 minutes, invalidation du jeton précédent, expiration (410), rejeu et
//! jeton invalide (404 génériques), politique de mot de passe (422
//! `PASSWORD_POLICY_VIOLATION`), révocation de toutes les sessions actives du
//! compte (raison `password_reset`, tous établissements), audit
//! `iam.password_reset_requested`, `iam.password_reset_completed` et
//! `iam.session_revoked` par tenant concerné sans jeton ni e-mail complet, et
//! zéro privilège direct de `app_rw` sur `password_reset_tokens`.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{PASSWORD_RESET_EXPIRATION_MINUTES, hash_password, hash_token, verify_password};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::mail::{TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::state::{AppState, ReadinessConfig};

const CHEMIN_DEMANDE: &str = "/api/v1/auth/request-password-reset";
const CHEMIN_REINITIALISATION: &str = "/api/v1/auth/reset-password";

const MESSAGE_DEMANDE_GENERIQUE: &str =
    "Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé.";

fn requete_json(uri: &str, corps: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(corps.to_string()))
        .expect("requête de test valide")
}

async fn lire_json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, json)
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

/// Extrait le jeton du lien `/reinitialiser-mot-de-passe?token=…` présent dans
/// un e-mail.
fn extraire_jeton(corps: &str) -> String {
    let marqueur = "/reinitialiser-mot-de-passe?token=";
    let debut = corps
        .find(marqueur)
        .map(|position| position + marqueur.len())
        .expect("lien /reinitialiser-mot-de-passe dans le corps de l'e-mail");
    let jeton: String = corps[debut..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    assert_eq!(jeton.len(), 64, "jeton de 64 caractères hexadécimaux");
    jeton
}

async fn preparer_contexte() -> anyhow::Result<(
    sqlx::PgPool,
    sqlx::PgPool,
    Arc<TransportCapture>,
    axum::Router,
)> {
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
        .username("app_rw")
        .password("app_rw_test_password");
    let app_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .expect("connexion PostgreSQL avec le rôle applicatif app_rw");
    drop(garde_provisionnement);

    let capture = Arc::new(TransportCapture::default());
    let mailer: Arc<dyn TransportEmail> = capture.clone();
    let state = AppState {
        tenant_db: TenantDb::new(app_pool.clone()),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer,
        auth: crate::state::AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    Ok((admin, app_pool, capture, crate::build_app(state)))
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
    password: &str,
    statut: &str,
) -> anyhow::Result<Uuid> {
    let user_id = Uuid::now_v7();
    let hash = hash_password(password).expect("hachage Argon2id");
    sqlx::query("INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(email)
        .bind(hash)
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

/// Insère directement une session active pour l'utilisateur (sans passer par
/// la connexion) afin de vérifier sa révocation par la réinitialisation.
async fn creer_session(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    user_id: Uuid,
    membership_id: Uuid,
) -> anyhow::Result<Uuid> {
    let session_id = Uuid::now_v7();
    let refresh_hash = hash_token(&format!(
        "{}{}",
        Uuid::now_v7().simple(),
        Uuid::now_v7().simple()
    ));
    sqlx::query(
        "INSERT INTO sessions
             (id, user_id, tenant_id, membership_id, refresh_token_hash,
              refresh_expires_at, expires_at)
         VALUES ($1, $2, $3, $4, $5, now() + interval '7 days', now() + interval '7 days')",
    )
    .bind(session_id)
    .bind(user_id)
    .bind(tenant.as_uuid())
    .bind(membership_id)
    .bind(&refresh_hash)
    .execute(admin)
    .await?;
    Ok(session_id)
}

async fn demander(app: &axum::Router, email: &str) -> (StatusCode, Value) {
    let reponse = app
        .clone()
        .oneshot(requete_json(CHEMIN_DEMANDE, json!({ "email": email })))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn reinitialiser(app: &axum::Router, jeton: &str, mot_de_passe: &str) -> (StatusCode, Value) {
    let reponse = app
        .clone()
        .oneshot(requete_json(
            CHEMIN_REINITIALISATION,
            json!({ "token": jeton, "password": mot_de_passe }),
        ))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee()
-> anyhow::Result<()> {
    let (admin, app_pool, capture, app) = preparer_contexte().await?;

    // `app_rw` n'a aucun accès direct à la table de plateforme.
    let acces = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM password_reset_tokens")
        .fetch_one(&app_pool)
        .await
        .expect_err("app_rw ne doit pas lire directement password_reset_tokens");
    assert_eq!(code_sqlstate(&acces).as_deref(), Some("42501"));

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("reset-{suffixe}"),
        "Tenant Réinitialisation",
        "active",
    )
    .await?;
    let email = format!("reset-{suffixe}@example.rdc");
    let ancien_mot_de_passe = "MotDePasseAncien2026";
    let user_id = creer_utilisateur(&admin, &email, ancien_mot_de_passe, "active").await?;
    let membership_id = creer_appartenance(&admin, tenant, user_id).await?;
    let session_id = creer_session(&admin, tenant, user_id, membership_id).await?;

    // 1. Demande pour un compte actif : 202 générique, e-mail envoyé.
    let (status, corps) = demander(&app, &format!("  RESET-{suffixe}@Example.Rdc ")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(corps, json!({ "message": MESSAGE_DEMANDE_GENERIQUE }));
    assert!(!corps.to_string().contains(&email));

    let messages = capture.messages();
    assert_eq!(messages.len(), 1, "un e-mail de réinitialisation");
    let message = &messages[0];
    assert_eq!(message.destinataire, email);
    assert_eq!(message.sujet, "Réinitialisez votre mot de passe");
    let jeton = extraire_jeton(&message.corps_texte);

    // 2. Seul le hachage SHA-256 est stocké, avec expiration ~60 minutes.
    let (hache_stocke, non_consomme, expiration_ok): (String, bool, bool) = sqlx::query_as(
        "SELECT token_hash,
                consumed_at IS NULL,
                expires_at BETWEEN now() + interval '55 minutes' AND now() + interval '65 minutes'
         FROM password_reset_tokens
         WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(&admin)
    .await?;
    assert_eq!(hache_stocke, hash_token(&jeton));
    assert_ne!(hache_stocke, jeton);
    assert_eq!(hache_stocke.len(), 64);
    assert!(non_consomme);
    assert!(
        expiration_ok,
        "expiration attendue à ~{PASSWORD_RESET_EXPIRATION_MINUTES} minutes"
    );
    assert!(!message.corps_texte.contains(&hache_stocke));

    // Audit de la demande : par tenant actif, sans jeton ni e-mail en clair.
    let evenements = evenements_audit(&admin, tenant.as_uuid(), user_id).await?;
    let demande_event = evenements
        .iter()
        .find(|(action, _)| action == "iam.password_reset_requested")
        .expect("audit iam.password_reset_requested");
    assert_eq!(demande_event.1["reason"], "forgot_password");
    assert_eq!(demande_event.1["email_masked"], "r***@example.rdc");
    assert!(!demande_event.1.to_string().contains(&jeton));
    assert!(!demande_event.1.to_string().contains(&email));

    // 3. Validation des entrées : 422 avant toute consommation.
    for invalide in ["pas-un-email", ""] {
        let (status, corps) = demander(&app, invalide).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(corps["code"], "VALIDATION_ERROR");
    }
    let mot_de_passe_valide = "MotDePasseValide2026";
    let reponse = app
        .clone()
        .oneshot(requete_json(
            CHEMIN_REINITIALISATION,
            json!({ "token": "  ", "password": mot_de_passe_valide }),
        ))
        .await
        .expect("réponse");
    let (status, corps) = lire_json(reponse).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    let reponse = app
        .clone()
        .oneshot(requete_json(
            CHEMIN_REINITIALISATION,
            json!({ "token": jeton, "password": "" }),
        ))
        .await
        .expect("réponse");
    let (status, corps) = lire_json(reponse).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");

    // 4. Jeton inconnu → 404 générique ; mot de passe faible → 422 sans
    //    consommer le jeton valide.
    let (status, corps) = reinitialiser(&app, &"a".repeat(64), "MotDePasseValide2026").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "PASSWORD_RESET_TOKEN_INVALID");

    let (status, corps) = reinitialiser(&app, &jeton, "court").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "PASSWORD_POLICY_VIOLATION");
    assert!(
        corps["details"]
            .as_array()
            .is_some_and(|details| !details.is_empty()),
        "détails de politique attendus : {corps}"
    );
    let toujours_valide: bool = sqlx::query_scalar(
        "SELECT consumed_at IS NULL FROM password_reset_tokens WHERE token_hash = $1",
    )
    .bind(hash_token(&jeton))
    .fetch_one(&admin)
    .await?;
    assert!(toujours_valide, "le jeton reste valide après un refus 422");

    // 5. Jeton valide + nouveau mot de passe conforme → 200, mot de passe
    //    changé (Argon2id), jeton consommé, session révoquée, audité.
    let nouveau_mot_de_passe = "MotDePasseNouveau2026";
    let (status, corps) = reinitialiser(&app, &jeton, nouveau_mot_de_passe).await;
    assert_eq!(status, StatusCode::OK, "réinitialisation : {corps}");
    assert_eq!(corps, json!({ "reset": true }));
    assert!(!corps.to_string().contains(&email));

    let (hache, consomme): (String, bool) = sqlx::query_as(
        "SELECT u.password_hash,
                (SELECT consumed_at IS NOT NULL FROM password_reset_tokens WHERE token_hash = $2)
         FROM users u WHERE u.id = $1",
    )
    .bind(user_id)
    .bind(hash_token(&jeton))
    .fetch_one(&admin)
    .await?;
    assert!(verify_password(nouveau_mot_de_passe, &hache));
    assert!(!verify_password(ancien_mot_de_passe, &hache));
    assert!(consomme);

    let (statut_session, raison, revoquee): (String, Option<String>, bool) = sqlx::query_as(
        "SELECT status, revoked_reason, revoked_at IS NOT NULL FROM sessions WHERE id = $1",
    )
    .bind(session_id)
    .fetch_one(&admin)
    .await?;
    assert_eq!(statut_session, "revoked");
    assert_eq!(raison.as_deref(), Some("password_reset"));
    assert!(revoquee);

    let evenements = evenements_audit(&admin, tenant.as_uuid(), user_id).await?;
    let complete_event = evenements
        .iter()
        .find(|(action, _)| action == "iam.password_reset_completed")
        .expect("audit iam.password_reset_completed");
    assert_eq!(complete_event.1["method"], "token");
    assert_eq!(complete_event.1["email_masked"], "r***@example.rdc");
    assert_eq!(complete_event.1["sessions_revoked"], 1);
    assert!(!complete_event.1.to_string().contains(&jeton));
    assert!(!complete_event.1.to_string().contains(&email));

    let session_event = evenements
        .iter()
        .find(|(action, metadata)| {
            action == "iam.session_revoked" && metadata["session_id"] == session_id.to_string()
        })
        .expect("audit iam.session_revoked");
    assert_eq!(session_event.1["reason"], "password_reset");
    assert_eq!(session_event.1["via"], "password_reset");
    assert_eq!(session_event.1["membership_id"], membership_id.to_string());

    // 6. Usage unique : rejeu du même jeton → 404 générique.
    let (status, corps) = reinitialiser(&app, &jeton, "MotDePasseAutre2026").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "PASSWORD_RESET_TOKEN_INVALID");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn non_enumeration_invalidation_du_jeton_precedent_et_expiration() -> anyhow::Result<()> {
    let (admin, _app_pool, capture, app) = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("reset-ne-{suffixe}"),
        "Tenant Non Énumération",
        "active",
    )
    .await?;
    let email = format!("ne-reset-{suffixe}@example.rdc");
    let user_id = creer_utilisateur(&admin, &email, "MotDePasseAncien2026", "active").await?;
    creer_appartenance(&admin, tenant, user_id).await?;

    // 1. Non-énumération : e-mail inconnu ou compte désactivé → même réponse
    //    202 générique, aucun e-mail émis.
    let nombre_avant = capture.messages().len();
    for adresse in [
        format!("inconnu-{suffixe}@example.rdc"),
        format!("desactive-{suffixe}@example.rdc"),
    ] {
        if adresse.starts_with("desactive") {
            creer_utilisateur(&admin, &adresse, "MotDePasseDesactive2026", "disabled").await?;
        }
        let (status, corps) = demander(&app, &adresse).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(corps, json!({ "message": MESSAGE_DEMANDE_GENERIQUE }));
    }
    assert_eq!(
        capture.messages().len(),
        nombre_avant,
        "aucun e-mail émis pour un compte inconnu ou désactivé"
    );

    // 2. Deux demandes successives : la seconde invalide le premier jeton.
    let (status, _) = demander(&app, &email).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = demander(&app, &email).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let messages = capture.messages();
    assert_eq!(messages.len(), nombre_avant + 2);
    let premier_jeton = extraire_jeton(&messages[messages.len() - 2].corps_texte);
    let dernier_jeton = extraire_jeton(&messages[messages.len() - 1].corps_texte);
    assert_ne!(premier_jeton, dernier_jeton);

    let (status, corps) = reinitialiser(&app, &premier_jeton, "MotDePasseNouveau2026").await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "jeton précédent invalidé : {corps}"
    );
    assert_eq!(corps["code"], "PASSWORD_RESET_TOKEN_INVALID");

    // 3. Jeton expiré → 410, mot de passe inchangé, jeton non rejouable.
    sqlx::query(
        "UPDATE password_reset_tokens
         SET created_at = now() - interval '2 hours', expires_at = now() - interval '1 hour'
         WHERE token_hash = $1",
    )
    .bind(hash_token(&dernier_jeton))
    .execute(&admin)
    .await?;
    let hache_avant: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&admin)
        .await?;
    let (status, corps) = reinitialiser(&app, &dernier_jeton, "MotDePasseNouveau2026").await;
    assert_eq!(status, StatusCode::GONE);
    assert_eq!(corps["code"], "PASSWORD_RESET_TOKEN_EXPIRED");
    let hache_apres: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&admin)
        .await?;
    assert_eq!(
        hache_avant, hache_apres,
        "le mot de passe ne change pas avec un jeton expiré"
    );
    let (status, corps) = reinitialiser(&app, &dernier_jeton, "MotDePasseNouveau2026").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "PASSWORD_RESET_TOKEN_INVALID");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_reinitialisation_revoque_toutes_les_sessions_et_audite_par_tenant() -> anyhow::Result<()>
{
    let (admin, _app_pool, capture, app) = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant_a = creer_tenant(
        &admin,
        format!("reset-a-{suffixe}"),
        "Tenant Reset A",
        "active",
    )
    .await?;
    let tenant_b = creer_tenant(
        &admin,
        format!("reset-b-{suffixe}"),
        "Tenant Reset B",
        "active",
    )
    .await?;
    let tenant_suspendu = creer_tenant(
        &admin,
        format!("reset-s-{suffixe}"),
        "Tenant Reset Suspendu",
        "suspended",
    )
    .await?;

    let email = format!("multi-reset-{suffixe}@example.rdc");
    let user_id = creer_utilisateur(&admin, &email, "MotDePasseAncien2026", "active").await?;
    let membership_a = creer_appartenance(&admin, tenant_a, user_id).await?;
    let membership_b = creer_appartenance(&admin, tenant_b, user_id).await?;
    creer_appartenance(&admin, tenant_suspendu, user_id).await?;
    let session_a = creer_session(&admin, tenant_a, user_id, membership_a).await?;
    let session_b = creer_session(&admin, tenant_b, user_id, membership_b).await?;

    // Session déjà révoquée avant la réinitialisation : ni modifiée ni
    // réauditée par la réinitialisation.
    let session_ancienne = creer_session(&admin, tenant_a, user_id, membership_a).await?;
    sqlx::query(
        "UPDATE sessions
         SET status = 'revoked', revoked_at = now() - interval '1 hour',
             revoked_reason = 'user_revoked', version = version + 1
         WHERE id = $1",
    )
    .bind(session_ancienne)
    .execute(&admin)
    .await?;

    let (status, _) = demander(&app, &email).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let messages = capture.messages();
    let jeton = extraire_jeton(&messages[messages.len() - 1].corps_texte);

    let (status, corps) = reinitialiser(&app, &jeton, "MotDePasseNouveau2026").await;
    assert_eq!(status, StatusCode::OK, "réinitialisation : {corps}");
    assert_eq!(corps, json!({ "reset": true }));

    // Toutes les sessions actives sont révoquées avec la raison dédiée.
    for session_id in [session_a, session_b] {
        let (statut, raison): (String, Option<String>) =
            sqlx::query_as("SELECT status, revoked_reason FROM sessions WHERE id = $1")
                .bind(session_id)
                .fetch_one(&admin)
                .await?;
        assert_eq!(statut, "revoked");
        assert_eq!(raison.as_deref(), Some("password_reset"));
    }
    let (statut_ancienne, raison_ancienne): (String, Option<String>) =
        sqlx::query_as("SELECT status, revoked_reason FROM sessions WHERE id = $1")
            .bind(session_ancienne)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_ancienne, "revoked");
    assert_eq!(
        raison_ancienne.as_deref(),
        Some("user_revoked"),
        "une session déjà révoquée conserve sa raison d'origine"
    );

    // Audit par établissement actif uniquement : la demande et la
    // réinitialisation sont auditées dans A et B, pas dans le tenant suspendu.
    for (tenant, membership, session_attendue) in [
        (tenant_a, membership_a, session_a),
        (tenant_b, membership_b, session_b),
    ] {
        let evenements = evenements_audit(&admin, tenant.as_uuid(), user_id).await?;
        assert!(
            evenements
                .iter()
                .any(|(action, _)| action == "iam.password_reset_requested"),
            "audit demande dans {tenant} : {evenements:?}"
        );
        let complete = evenements
            .iter()
            .find(|(action, _)| action == "iam.password_reset_completed")
            .expect("audit iam.password_reset_completed par tenant");
        assert_eq!(complete.1["sessions_revoked"], 2);
        let session_event = evenements
            .iter()
            .find(|(action, metadata)| {
                action == "iam.session_revoked"
                    && metadata["session_id"] == session_attendue.to_string()
            })
            .expect("audit iam.session_revoked du tenant");
        assert_eq!(session_event.1["reason"], "password_reset");
        assert_eq!(session_event.1["via"], "password_reset");
        assert_eq!(session_event.1["membership_id"], membership.to_string());
    }
    let evenements_suspendu = evenements_audit(&admin, tenant_suspendu.as_uuid(), user_id).await?;
    assert!(
        evenements_suspendu.is_empty(),
        "aucun audit dans un établissement suspendu : {evenements_suspendu:?}"
    );

    Ok(())
}
