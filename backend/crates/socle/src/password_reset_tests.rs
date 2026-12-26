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
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{
    MFA_TOTP_PERIOD_SECONDS, PASSWORD_RESET_EXPIRATION_MINUTES, generer_code_totp, hash_password,
    hash_token, verify_password,
};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::banc::{Banc, Compte};
use crate::mail::{ErreurTransportEmail, MessageEmail, TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::state::{AppState, ReadinessConfig};
use crate::test_support::{attendre, attendre_un_verrou};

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

/// Recule de deux minutes l'émission des liens déjà envoyés à ce compte.
async fn vieillir_les_liens(admin: &sqlx::PgPool, user_id: Uuid) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE password_reset_tokens SET created_at = created_at - interval '2 minutes'
         WHERE user_id = $1",
    )
    .bind(user_id)
    .execute(admin)
    .await?;
    Ok(())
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

    let messages = capture.attendre(1).await;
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
    let demande_event = attendre(async || {
        evenements_audit(&admin, tenant.as_uuid(), user_id)
            .await
            .expect("journal")
            .into_iter()
            .find(|(action, _)| action == "iam.password_reset_requested")
    })
    .await;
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

    // 2. Passé deux minutes, une nouvelle demande invalide le premier jeton.
    let (status, _) = demander(&app, &email).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    capture.attendre(nombre_avant + 1).await;
    vieillir_les_liens(&admin, user_id).await?;
    let (status, _) = demander(&app, &email).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let messages = capture.attendre(nombre_avant + 2).await;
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
    let jeton = extraire_jeton(&capture.attendre(1).await[0].corps_texte);
    for tenant in [tenant_a, tenant_b] {
        attendre(async || {
            evenements_audit(&admin, tenant.as_uuid(), user_id)
                .await
                .expect("journal")
                .pop()
        })
        .await;
    }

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

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn des_demandes_rapprochees_n_envoient_qu_un_message_et_gardent_le_premier_lien()
-> anyhow::Result<()> {
    let (admin, _app_pool, capture, app) = preparer_contexte().await?;
    let email = format!("rapproche-{}@example.rdc", Uuid::now_v7().simple());
    let user_id = creer_utilisateur(&admin, &email, "MotDePasseAncien2026", "active").await?;

    let (premiere, simultanee) = tokio::join!(demander(&app, &email), demander(&app, &email));
    assert_eq!(premiere.0, StatusCode::ACCEPTED);
    let jeton = extraire_jeton(&capture.attendre(1).await[0].corps_texte);
    assert_eq!(simultanee, premiere);
    assert_eq!(demander(&app, &email).await, premiere);
    assert_eq!(capture.messages().len(), 1, "un seul message");
    let liens: i64 =
        sqlx::query_scalar("SELECT count(*) FROM password_reset_tokens WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&admin)
            .await?;
    assert_eq!(liens, 1, "aucun autre lien n'a été préparé");

    let (status, corps) = reinitialiser(&app, &jeton, "MotDePasseNouveau2026").await;
    assert_eq!(status, StatusCode::OK, "premier lien valable : {corps}");
    Ok(())
}

/// Temps que met [`MessagerieLente`] à accepter un message.
const LENTEUR: Duration = Duration::from_secs(2);

#[derive(Default)]
struct MessagerieLente(TransportCapture);

impl TransportEmail for MessagerieLente {
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail> {
        std::thread::sleep(LENTEUR);
        self.0.envoyer(message)
    }
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_reponse_ne_depend_ni_du_compte_ni_de_la_messagerie() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    let messagerie = Arc::new(MessagerieLente::default());
    let app = crate::build_app(AppState {
        mailer: messagerie.clone(),
        ..banc.etat.clone()
    });

    for (rang, chemin) in [CHEMIN_DEMANDE, "/api/v1/auth/resend-verification"]
        .into_iter()
        .enumerate()
    {
        let mut reponses = Vec::new();
        for email in [compte.email.as_str(), "jamais-inscrit@example.rdc"] {
            let debut = Instant::now();
            let reponse = app
                .clone()
                .oneshot(requete_json(chemin, json!({ "email": email })))
                .await
                .expect("réponse");
            let duree = debut.elapsed();
            assert!(
                (Duration::from_millis(300)..LENTEUR).contains(&duree),
                "{chemin} : {duree:?}"
            );
            reponses.push(lire_json(reponse).await);
        }
        assert_eq!(reponses[0].0, StatusCode::ACCEPTED);
        assert_eq!(reponses[0], reponses[1]);
        let messages = messagerie.0.attendre(rang + 1).await;
        assert_eq!(messages.len(), rang + 1, "un message, après la réponse");
        assert_eq!(messages[rang].destinataire, compte.email);
    }
}

/// Donne à ce compte du banc un mot de passe connu.
async fn poser_mot_de_passe(banc: &Banc, compte: &Compte, mot_de_passe: &str) {
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(compte.user_id)
        .bind(hash_password(mot_de_passe).expect("hachage Argon2id"))
        .execute(&banc.admin)
        .await
        .expect("mot de passe");
}

/// Change le mot de passe de ce compte par le lien reçu.
async fn changer_par_le_lien(banc: &Banc, compte: &Compte, mot_de_passe: &str) {
    let deja = banc.emails.messages().len();
    demander(&banc.app, &compte.email).await;
    let recus = banc.emails.attendre(deja + 1).await;
    let jeton = extraire_jeton(&recus[deja].corps_texte);
    let (statut, corps) = reinitialiser(&banc.app, &jeton, mot_de_passe).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

async fn poster(banc: &Banc, chemin: &str, corps: Value) -> (StatusCode, Value) {
    let requete = requete_json(chemin, corps);
    lire_json(banc.app.clone().oneshot(requete).await.expect("réponse")).await
}

/// Réponse d'une connexion par mot de passe, avec le ticket de l'étape suivante.
async fn entrer(banc: &Banc, compte: &Compte, mot_de_passe: &str) -> Value {
    let identifiants = json!({ "email": compte.email, "password": mot_de_passe });
    let (statut, corps) = poster(banc, "/api/v1/auth/login", identifiants).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

/// Prépare un second facteur avec le ticket de la connexion.
async fn preparer(banc: &Banc, ticket: &Value) -> (StatusCode, Value) {
    let corps = json!({ "enrollment_ticket": ticket });
    poster(banc, "/api/v1/auth/mfa/enroll", corps).await
}

/// Active le second facteur préparé avec ce ticket.
async fn activer(banc: &Banc, ticket: &Value, prepare: &Value) -> (StatusCode, Value) {
    let pas = crate::session::maintenant_unix().div_euclid(MFA_TOTP_PERIOD_SECONDS);
    let cle = prepare["manual_key"].as_str().expect("clé");
    let code = generer_code_totp(cle, pas).expect("code TOTP");
    let corps = json!({ "enrollment_ticket": ticket, "code": code });
    poster(banc, "/api/v1/auth/mfa/confirm", corps).await
}

fn refuse(reponse: (StatusCode, Value), code: &str) {
    let (statut, corps) = reponse;
    assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
    assert_eq!(corps["code"], code);
}

const PREMIER: &str = "PremierFleuve2026";
const SECOND: &str = "SecondFleuve2026";

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_choix_d_ecole_ne_vaut_que_pour_le_mot_de_passe_qui_l_a_ouvert() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;
    let (autre, _) = banc.autre_etablissement().await;
    creer_appartenance(&banc.admin, TenantId::from_uuid(autre), compte.user_id)
        .await
        .expect("seconde école");

    let entree = entrer(&banc, &compte, PREMIER).await;
    let choix = json!({ "selection_ticket": entree["selection_ticket"], "tenant_id": autre });
    let (statut, corps) = poster(&banc, "/api/v1/auth/select-tenant", choix.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    changer_par_le_lien(&banc, &compte, SECOND).await;
    refuse(
        poster(&banc, "/api/v1/auth/select-tenant", choix).await,
        "SELECTION_TICKET_INVALID",
    );
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn l_activation_a_la_connexion_ne_vaut_que_pour_le_mot_de_passe_qui_l_a_ouverte() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("COMPTABLE").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;

    let ancien = entrer(&banc, &compte, PREMIER).await["mfa_enrollment_ticket"].clone();
    let (statut, prepare) = preparer(&banc, &ancien).await;
    assert_eq!(statut, StatusCode::OK, "{prepare}");
    changer_par_le_lien(&banc, &compte, SECOND).await;
    let invalide = "MFA_ENROLLMENT_TICKET_INVALID";
    refuse(activer(&banc, &ancien, &prepare).await, invalide);
    refuse(preparer(&banc, &ancien).await, invalide);

    let nouveau = entrer(&banc, &compte, SECOND).await["mfa_enrollment_ticket"].clone();
    let (_, prepare) = preparer(&banc, &nouveau).await;
    let (statut, corps) = activer(&banc, &nouveau, &prepare).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_second_facteur_ne_se_presente_que_pour_le_mot_de_passe_qui_l_a_demande() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("COMPTABLE").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;
    let ticket = entrer(&banc, &compte, PREMIER).await["mfa_enrollment_ticket"].clone();
    let (_, prepare) = preparer(&banc, &ticket).await;
    let (statut, active) = activer(&banc, &ticket, &prepare).await;
    assert_eq!(statut, StatusCode::OK, "{active}");
    let verifier = async |ticket: &Value| {
        let secours = &active["recovery_codes"][0];
        let corps = json!({ "mfa_ticket": ticket, "recovery_code": secours });
        poster(&banc, "/api/v1/auth/mfa/verify", corps).await
    };

    let ancien = entrer(&banc, &compte, PREMIER).await["mfa_ticket"].clone();
    changer_par_le_lien(&banc, &compte, SECOND).await;
    refuse(verifier(&ancien).await, "MFA_TICKET_INVALID");

    // Le refus n'a pas consommé le code de secours.
    let nouveau = entrer(&banc, &compte, SECOND).await["mfa_ticket"].clone();
    let (statut, corps) = verifier(&nouveau).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_ticket_de_connexion_ne_survit_pas_a_la_premiere_preuve_de_l_adresse() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("COMPTABLE").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;
    let ancien = entrer(&banc, &compte, PREMIER).await["mfa_enrollment_ticket"].clone();

    let (_, corps) = crate::iam_tests::rejoindre_une_autre_ecole(&banc, &compte, SECOND).await;
    assert_eq!(corps["password_set"], true);
    refuse(
        preparer(&banc, &ancien).await,
        "MFA_ENROLLMENT_TICKET_INVALID",
    );
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn une_connexion_en_cours_ne_survit_pas_a_un_changement_de_mot_de_passe() {
    let banc = Banc::nouveau(Router::new()).await;
    let seule = banc.compte("ENSEIGNANT").await;
    let double = banc.compte("ENSEIGNANT").await;
    let (autre, _) = banc.autre_etablissement().await;
    creer_appartenance(&banc.admin, TenantId::from_uuid(autre), double.user_id)
        .await
        .expect("seconde école");
    for compte in [&seule, &double] {
        poser_mot_de_passe(&banc, compte, PREMIER).await;
    }
    let entree = entrer(&banc, &double, PREMIER).await;

    for (compte, chemin, corps, code, attente) in [
        (
            &seule,
            "/api/v1/auth/login",
            json!({ "email": seule.email, "password": PREMIER }),
            "INVALID_CREDENTIALS",
            "iam_marquer_connexion_utilisateur",
        ),
        (
            &double,
            "/api/v1/auth/select-tenant",
            json!({ "selection_ticket": entree["selection_ticket"], "tenant_id": autre }),
            "SELECTION_TICKET_INVALID",
            "iam_creer_session",
        ),
    ] {
        let deja = banc.emails.messages().len();
        demander(&banc.app, &compte.email).await;
        let recus = banc.emails.attendre(deja + 1).await;
        let jeton = extraire_jeton(&recus[deja].corps_texte);
        // Le changement est écrit, pas encore validé : l'ancien mot de passe se
        // lit toujours, et les sessions à fermer sont déjà choisies.
        let mut changement = banc.admin.begin().await.expect("transaction");
        sqlx::query("SELECT iam_consommer_reinitialisation_mot_de_passe($1, $2)")
            .bind(hash_token(&jeton))
            .bind(hash_password(SECOND).expect("hachage Argon2id"))
            .execute(&mut *changement)
            .await
            .expect("changement");
        let (app, requete) = (banc.app.clone(), requete_json(chemin, corps));
        let connexion =
            tokio::spawn(
                async move { lire_json(app.oneshot(requete).await.expect("réponse")).await },
            );
        attendre_un_verrou(&banc.admin, attente).await;
        changement.commit().await.expect("validation");

        refuse(connexion.await.expect("connexion"), code);
        let ouvertes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM sessions WHERE user_id = $1 AND status = 'active'",
        )
        .bind(compte.user_id)
        .fetch_one(&banc.admin)
        .await
        .expect("sessions");
        assert_eq!(ouvertes, 0, "{chemin}");
    }
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_nouveau_mot_de_passe_sert_aussitot_malgre_les_essais_manques() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    sqlx::query(
        "INSERT INTO login_throttles (key_hash, failed_attempts, locked_until)
         VALUES ($1, 9, now() + interval '80 seconds')",
    )
    .bind(iam::login_throttle_key(&compte.email))
    .execute(&banc.admin)
    .await
    .expect("essais manqués");
    changer_par_le_lien(&banc, &compte, SECOND).await;
    let entree = entrer(&banc, &compte, SECOND).await;
    assert_eq!(entree["selection_required"], false);
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn des_codes_envoyes_ensemble_suivent_la_limite_du_compte() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("COMPTABLE").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;
    let ticket = entrer(&banc, &compte, PREMIER).await["mfa_enrollment_ticket"].clone();
    let (_, prepare) = preparer(&banc, &ticket).await;
    let (statut, active) = activer(&banc, &ticket, &prepare).await;
    assert_eq!(statut, StatusCode::OK, "{active}");
    let ticket = entrer(&banc, &compte, PREMIER).await["mfa_ticket"].clone();

    let essais: Vec<_> = (0..12)
        .map(|rang| {
            let corps = json!({ "mfa_ticket": ticket, "recovery_code": format!("AAAAA-AAA{rang:02}")
                .replace('0', "A")
                .replace('1', "B") });
            let requete = requete_json("/api/v1/auth/mfa/verify", corps);
            let app = banc.app.clone();
            tokio::spawn(async move { app.oneshot(requete).await.expect("réponse").status() })
        })
        .collect();
    for essai in essais {
        let statut = essai.await.expect("essai");
        assert!(
            [StatusCode::UNAUTHORIZED, StatusCode::TOO_MANY_REQUESTS].contains(&statut),
            "{statut}"
        );
    }
    let juges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.mfa_failed'
           AND metadata->>'reason' = 'invalid_code'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("codes jugés");
    assert!((1..=5).contains(&juges), "codes jugés : {juges}");
}

/// Lien reçu par ce compte pour changer son mot de passe.
async fn lien_de_changement(banc: &Banc, compte: &Compte) -> String {
    let deja = banc.emails.messages().len();
    demander(&banc.app, &compte.email).await;
    let recus = banc.emails.attendre(deja + 1).await;
    extraire_jeton(&recus[deja].corps_texte)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_bascule_d_ecole_ne_survit_pas_a_un_changement_de_mot_de_passe() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    let (autre, _) = banc.autre_etablissement().await;
    creer_appartenance(&banc.admin, TenantId::from_uuid(autre), compte.user_id)
        .await
        .expect("seconde école");
    let jeton = lien_de_changement(&banc, &compte).await;

    // Le changement est écrit, pas encore validé : la session en cours se lit
    // toujours ouverte.
    let mut changement = banc.admin.begin().await.expect("transaction");
    sqlx::query("SELECT iam_consommer_reinitialisation_mot_de_passe($1, $2)")
        .bind(hash_token(&jeton))
        .bind(hash_password(SECOND).expect("hachage Argon2id"))
        .execute(&mut *changement)
        .await
        .expect("changement");
    let requete = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/switch-tenant")
        .header(header::AUTHORIZATION, &compte.jeton)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "tenant_id": autre }).to_string()))
        .expect("requête");
    let app = banc.app.clone();
    let bascule =
        tokio::spawn(async move { lire_json(app.oneshot(requete).await.expect("réponse")).await });
    attendre_un_verrou(&banc.admin, "iam_creer_session").await;
    changement.commit().await.expect("validation");

    refuse(bascule.await.expect("bascule"), "SESSION_INVALID");
    let ouvertes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE user_id = $1 AND status = 'active'",
    )
    .bind(compte.user_id)
    .fetch_one(&banc.admin)
    .await
    .expect("sessions");
    assert_eq!(ouvertes, 0);
}

/// Accepte une invitation pendant qu'un lien du même compte est consommé : chacun
/// verrouille le compte d'abord, donc l'un suit l'autre. Dans l'autre ordre, chacun
/// attendrait ce que l'autre tient et PostgreSQL en annulerait un.
async fn croiser_une_invitation(banc: &Banc, compte: &Compte, chemin: &str, saisie: Value) {
    let (ecole, proprietaire) = banc.autre_etablissement().await;
    let invitation = json!({ "email": compte.email, "role_code": "PARENT" });
    let (statut, corps) = banc
        .appeler(
            "POST",
            "/api/v1/invitations",
            &proprietaire,
            Some(invitation),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let invitation = corps["invitation_token"].as_str().expect("invitation");

    let mut acceptation = banc.admin.begin().await.expect("transaction");
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(ecole.to_string())
        .execute(&mut *acceptation)
        .await
        .expect("contexte de l'école");
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE")
        .bind(compte.user_id)
        .execute(&mut *acceptation)
        .await
        .expect("compte verrouillé");
    let (app, requete) = (banc.app.clone(), requete_json(chemin, saisie));
    let consommation =
        tokio::spawn(async move { lire_json(app.oneshot(requete).await.expect("réponse")).await });
    attendre_un_verrou(&banc.admin, "iam_consommer_").await;
    let premiere: bool = sqlx::query_scalar(
        "SELECT premiere_preuve FROM iam_prouver_adresse_par_invitation($1, $2)",
    )
    .bind(hash_token(invitation))
    .bind(hash_password(SECOND).expect("hachage Argon2id"))
    .fetch_one(&mut *acceptation)
    .await
    .expect("aucun des deux ne bloque l'autre");
    assert!(premiere);
    acceptation.commit().await.expect("validation");

    // L'invitation est passée la première : elle a annulé ce lien.
    let (statut, corps) = consommation.await.expect("consommation");
    assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin} : {corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_reinitialisation_et_une_invitation_au_meme_instant_se_suivent() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    let jeton = lien_de_changement(&banc, &compte).await;
    let saisie = json!({ "token": jeton, "password": PREMIER });
    croiser_une_invitation(&banc, &compte, CHEMIN_REINITIALISATION, saisie).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_verification_d_adresse_et_une_invitation_au_meme_instant_se_suivent() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    let jeton = "c".repeat(64);
    let prepare: bool = sqlx::query_scalar("SELECT iam_preparer_verification_email($1, $2, 24)")
        .bind(compte.user_id)
        .bind(hash_token(&jeton))
        .fetch_one(&banc.admin)
        .await
        .expect("lien de vérification");
    assert!(prepare);
    let saisie = json!({ "token": jeton });
    croiser_une_invitation(&banc, &compte, "/api/v1/auth/verify-email", saisie).await;
}

async fn session_ouverte(banc: &Banc, compte: &Compte) -> bool {
    let (statut, _) = banc.appeler("GET", "/api/v1/me", compte, None).await;
    statut == StatusCode::OK
}

fn demande_de_changement(compte: &Compte, actuel: &str, nouveau: &str) -> Request<Body> {
    let saisie = json!({ "current_password": actuel, "new_password": nouveau });
    let mut requete = requete_json("/api/v1/auth/change-password", saisie);
    let jeton = compte.jeton.parse().expect("en-tête");
    requete.headers_mut().insert(header::AUTHORIZATION, jeton);
    requete
}

async fn changer(banc: &Banc, compte: &Compte, actuel: &str, nouveau: &str) -> (StatusCode, Value) {
    let requete = demande_de_changement(compte, actuel, nouveau);
    lire_json(banc.app.clone().oneshot(requete).await.expect("réponse")).await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn changer_son_mot_de_passe_ferme_les_autres_sessions_et_garde_celle_ci() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;
    let ouverte = entrer(&banc, &compte, PREMIER).await;
    let acces = ouverte["access_token"].as_str().expect("jeton d'accès");
    let ailleurs = Compte {
        jeton: format!("Bearer {acces}"),
        ..compte.clone()
    };
    let lien = lien_de_changement(&banc, &compte).await;

    // Les règles d'abord : aucun mot de passe n'est encore essayé.
    for (nouveau, code) in [
        ("court1", "PASSWORD_POLICY_VIOLATION"),
        (PREMIER, "PASSWORD_UNCHANGED"),
    ] {
        let (statut, corps) = changer(&banc, &compte, PREMIER, nouveau).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        assert_eq!(corps["code"], code);
    }

    let (statut, corps) = changer(&banc, &compte, PREMIER, SECOND).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps, json!({ "changed": true, "sessions_revoked": 1 }));
    assert!(session_ouverte(&banc, &compte).await);
    assert!(!session_ouverte(&banc, &ailleurs).await);

    // L'ancien ne sert plus, ni un lien parti avant le changement ; le nouveau, si.
    let identifiants = json!({ "email": compte.email, "password": PREMIER });
    refuse(
        poster(&banc, "/api/v1/auth/login", identifiants).await,
        "INVALID_CREDENTIALS",
    );
    let (statut, corps) = reinitialiser(&banc.app, &lien, "TroisiemeFleuve2026").await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");
    entrer(&banc, &compte, SECOND).await;

    let traces = evenements_audit(&banc.admin, banc.tenant, compte.user_id)
        .await
        .expect("journal");
    let lire = |action: &str| -> Vec<&Value> {
        traces
            .iter()
            .filter(|(code, _)| code == action)
            .map(|(_, trace)| trace)
            .collect()
    };
    let changements = lire("iam.password_changed");
    assert_eq!(changements.len(), 1, "{traces:?}");
    assert_eq!(changements[0]["sessions_revoked"], 1);
    let fermees = lire("iam.session_revoked");
    assert_eq!(fermees.len(), 1, "{traces:?}");
    assert_eq!(fermees[0]["reason"], "password_changed");
    assert!(!format!("{traces:?}").contains(&compte.email));
    // Ce type de message part toujours aussi par e-mail (module notifications).
    let recues = banc.notifications(&compte, "account.security").await;
    assert!(
        recues
            .iter()
            .any(|(_, _, donnees)| donnees["event"] == "password_changed"),
        "{recues:?}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_mot_de_passe_actuel_faux_compte_comme_un_essai_manque_de_connexion() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;

    let mut essais = 0;
    loop {
        let (statut, corps) = changer(&banc, &compte, "PasLeBonMotDePasse2026", SECOND).await;
        if statut == StatusCode::TOO_MANY_REQUESTS {
            assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
            break;
        }
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        assert_eq!(corps["code"], "CURRENT_PASSWORD_INVALID");
        essais += 1;
        assert!(essais <= 10, "aucune limite après {essais} essais");
    }
    // Un seul compteur : la connexion attend aussi. La session, elle, reste ouverte.
    let identifiants = json!({ "email": compte.email, "password": PREMIER });
    let (statut, corps) = poster(&banc, "/api/v1/auth/login", identifiants).await;
    assert_eq!(statut, StatusCode::TOO_MANY_REQUESTS, "{corps}");
    assert!(session_ouverte(&banc, &compte).await);
    assert!(banc.audits("iam.login_failed").await > essais);
    assert_eq!(banc.audits("iam.password_changed").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_mots_de_passe_actuels_essayes_ensemble_suivent_la_limite_du_compte() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;

    let essais: Vec<_> = (0..12)
        .map(|rang| {
            let requete = demande_de_changement(&compte, &format!("Devine{rang}Fleuve"), SECOND);
            let app = banc.app.clone();
            tokio::spawn(async move { app.oneshot(requete).await.expect("réponse").status() })
        })
        .collect();
    for essai in essais {
        let statut = essai.await.expect("essai");
        assert!(
            [
                StatusCode::UNPROCESSABLE_ENTITY,
                StatusCode::TOO_MANY_REQUESTS
            ]
            .contains(&statut),
            "{statut}"
        );
    }
    let juges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.login_failed'
           AND metadata->>'reason' = 'invalid_credentials'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("mots de passe jugés");
    assert!((1..=5).contains(&juges), "mots de passe jugés : {juges}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_changements_au_meme_instant_ne_s_ecrasent_pas() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    poser_mot_de_passe(&banc, &compte, PREMIER).await;
    let lien = lien_de_changement(&banc, &compte).await;

    // Une réinitialisation est écrite, pas encore validée : l'ancien mot de passe se
    // lit toujours juste.
    let mut reinitialisation = banc.admin.begin().await.expect("transaction");
    sqlx::query("SELECT iam_consommer_reinitialisation_mot_de_passe($1, $2)")
        .bind(hash_token(&lien))
        .bind(hash_password(SECOND).expect("hachage Argon2id"))
        .execute(&mut *reinitialisation)
        .await
        .expect("réinitialisation");
    let requete = demande_de_changement(&compte, PREMIER, "TroisiemeFleuve2026");
    let app = banc.app.clone();
    let changement =
        tokio::spawn(async move { lire_json(app.oneshot(requete).await.expect("réponse")).await });
    attendre_un_verrou(&banc.admin, "iam_changer_mot_de_passe").await;
    reinitialisation.commit().await.expect("validation");

    let (statut, corps) = changement.await.expect("changement");
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    assert_eq!(corps["code"], "CURRENT_PASSWORD_INVALID");
    entrer(&banc, &compte, SECOND).await;
}

/// Demande, au nom d'un administrateur dont l'identité est confirmée, l'envoi d'un
/// lien de réinitialisation à ce membre.
async fn envoyer_a(banc: &Banc, auteur: &Compte, membre: &Compte) -> (StatusCode, Value) {
    let chemin = format!("/api/v1/users/{}/password-reset", membre.user_id);
    let preuve = banc.confirmation(auteur);
    let entetes = [("X-Step-Up-Token", preuve.as_str())];
    banc.appeler_avec("POST", &chemin, auteur, None, &entetes)
        .await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_administrateur_envoie_a_un_membre_un_lien_qu_il_ne_voit_pas() {
    let banc = Banc::nouveau(Router::new()).await;
    let administrateur = banc.compte("DIRECTEUR").await;
    let membre = banc.compte("ENSEIGNANT").await;

    let (statut, corps) = envoyer_a(&banc, &administrateur, &membre).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps, json!({ "email_sent": true }), "ni lien ni jeton");
    let messages = banc.emails.messages();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].destinataire, membre.email);
    let envoi = "Un administrateur de votre établissement (";
    assert!(messages[0].corps_texte.contains(envoi));
    let jeton = extraire_jeton(&messages[0].corps_texte);

    // Les règles du lien que la personne demanderait : haché, une heure, un seul message
    // en deux minutes, d'où qu'il vienne.
    let (hache, minutes): (bool, i32) = sqlx::query_as(
        "SELECT token_hash = $2, (extract(epoch FROM expires_at - created_at) / 60)::int
         FROM password_reset_tokens WHERE user_id = $1",
    )
    .bind(membre.user_id)
    .bind(hash_token(&jeton))
    .fetch_one(&banc.admin)
    .await
    .expect("un seul lien");
    assert!(hache);
    assert_eq!(i64::from(minutes), PASSWORD_RESET_EXPIRATION_MINUTES);
    let (statut, corps) = envoyer_a(&banc, &administrateur, &membre).await;
    assert_eq!(statut, StatusCode::CONFLICT, "{corps}");
    assert_eq!(corps["code"], "PASSWORD_RESET_RECENT");
    demander(&banc.app, &membre.email).await;
    assert_eq!(banc.emails.messages().len(), 1);

    // Rien ne change tant que la personne n'a pas choisi son mot de passe.
    assert!(session_ouverte(&banc, &membre).await);
    let (statut, corps) = reinitialiser(&banc.app, &jeton, SECOND).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert!(!session_ouverte(&banc, &membre).await);
    entrer(&banc, &membre, SECOND).await;
    let (statut, _) = reinitialiser(&banc.app, &jeton, PREMIER).await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "une seule fois");

    let traces: Vec<(Option<Uuid>, Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT actor_user_id, resource_id, metadata FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.password_reset_requested'",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("traces");
    assert_eq!(traces.len(), 1, "{traces:?}");
    let (auteur, ressource, trace) = &traces[0];
    assert_eq!(*auteur, Some(administrateur.user_id));
    assert_eq!(*ressource, Some(membre.membership_id));
    assert_eq!(trace["user_id"], membre.user_id.to_string());
    let trace = trace.to_string();
    assert!(!trace.contains(&membre.email) && !trace.contains(&jeton));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_administrateur_n_envoie_pas_de_lien_a_plus_puissant_que_lui_ni_a_lui_meme() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let administrateur = banc.compte("DIRECTEUR").await;
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let comptable = banc.compte("COMPTABLE").await;
    let membre = banc.compte("ENSEIGNANT").await;
    let (_, d_ailleurs) = banc.autre_etablissement().await;
    let parti = banc.compte("ENSEIGNANT").await;
    let desactiver = format!("/api/v1/users/{}/deactivate", parti.user_id);
    let (statut, corps) = banc
        .appeler("POST", &desactiver, &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    let chemin = format!("/api/v1/users/{}/password-reset", membre.user_id);
    refuse(
        banc.appeler("POST", &chemin, &administrateur, None).await,
        "STEP_UP_REQUIRED",
    );
    for (auteur, cible, statut, code) in [
        (&membre, &parti, StatusCode::FORBIDDEN, "FORBIDDEN"),
        (&limite, &membre, StatusCode::FORBIDDEN, "FORBIDDEN"),
        (
            &administrateur,
            &administrateur,
            StatusCode::CONFLICT,
            "OWN_ACCOUNT",
        ),
        (
            &administrateur,
            &comptable,
            StatusCode::FORBIDDEN,
            "PRIVILEGE_ESCALATION",
        ),
        (
            &administrateur,
            &banc.directeur,
            StatusCode::FORBIDDEN,
            "PRIVILEGE_ESCALATION",
        ),
        (
            &administrateur,
            &d_ailleurs,
            StatusCode::NOT_FOUND,
            "USER_NOT_FOUND",
        ),
        (
            &administrateur,
            &parti,
            StatusCode::CONFLICT,
            "USER_STATE_INVALID",
        ),
    ] {
        let (recu, corps) = envoyer_a(&banc, auteur, cible).await;
        assert_eq!((recu, &corps["code"]), (statut, &json!(code)), "{corps}");
    }
    assert!(banc.emails.messages().is_empty());
    assert_eq!(banc.audits("iam.password_reset_requested").await, 0);

    // Le propriétaire a tous les droits du comptable : il peut l'aider.
    let (statut, corps) = envoyer_a(&banc, &banc.directeur, &comptable).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(banc.emails.messages()[0].destinataire, comptable.email);
}
