//! Tests d'intégration du cycle de vie des utilisateurs (US-03-05,
//! FR-IAM-001, FR-IAM-011, FR-IAM-015, UX-IAM-01/02/03).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre :
//! - liste et fiche des membres (`user.read`) : 401 sans session, 403 sans
//!   permission, 404 pour un membre inconnu ou d'un autre établissement ;
//! - sessions d'un membre (liste, session courante, appareil, IP) et
//!   révocation immédiate (`user.session.revoke`) auditée ;
//! - désactivation (`user.disable`) : appartenance `suspended`, sessions
//!   révoquées immédiatement (jeton refusé en `401 SESSION_INVALID`, aucune
//!   nouvelle session), audit `iam.user_deactivated` sans jeton ni e-mail
//!   complet ; ré-désactivation refusée (`409 USER_STATE_INVALID`) ;
//! - archivage logique : appartenance `revoked`, ligne, compte et historique
//!   conservés (FR-IAM-015), audit `iam.user_archived`, archivage d'un compte
//!   archivé refusé ;
//! - garde « dernier administrateur actif » : auto-désactivation et
//!   auto-archivage refusés (`409 LAST_ACTIVE_ADMIN`) tant qu'un seul
//!   propriétaire est actif ; autorisés dès qu'un second propriétaire existe ;
//! - isolation multi-tenant : un membre d'un autre établissement est
//!   introuvable (404) sur toutes les routes ;
//! - `app_rw` conserve zéro privilège direct sur les tables de plateforme
//!   (`users`, `tenants`, `sessions`).

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::hash_password;
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::mail::{TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::session::{ErreurSession, JetonsSession};
use crate::state::{AppState, ReadinessConfig};

const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";
const CHEMIN_UTILISATEURS: &str = "/api/v1/users";

struct Contexte {
    admin: sqlx::PgPool,
    app_rw: sqlx::PgPool,
    state: AppState,
    app: axum::Router,
    capture: Arc<TransportCapture>,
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
    Ok(Contexte {
        admin,
        app_rw: app_pool,
        app: crate::build_app(state.clone()),
        state,
        capture,
    })
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

async fn lire_json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, json)
}

async fn get_json(app: &axum::Router, uri: &str, bearer: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(bearer) = bearer {
        builder = builder.header(header::AUTHORIZATION, bearer);
    }
    let reponse = app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("requête de test valide"))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn post_json(app: &axum::Router, uri: &str, bearer: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(bearer) = bearer {
        builder = builder.header(header::AUTHORIZATION, bearer);
    }
    let reponse = app
        .clone()
        .oneshot(
            builder
                .body(Body::from("{}"))
                .expect("requête de test valide"),
        )
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn creer_tenant(
    admin: &sqlx::PgPool,
    prefixe: &str,
    suffixe: &str,
) -> anyhow::Result<TenantId> {
    let tenant = TenantId::new();
    sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
        .bind(tenant.as_uuid())
        .bind(format!("{prefixe}-{suffixe}"))
        .bind(format!("École {prefixe}"))
        .execute(admin)
        .await?;
    Ok(tenant)
}

async fn creer_utilisateur(
    admin: &sqlx::PgPool,
    email: &str,
    mot_de_passe: &str,
) -> anyhow::Result<Uuid> {
    let user_id = Uuid::now_v7();
    let hash = hash_password(mot_de_passe).map_err(anyhow::Error::msg)?;
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, 'active')",
    )
    .bind(user_id)
    .bind(email)
    .bind(hash)
    .execute(admin)
    .await?;
    Ok(user_id)
}

async fn creer_appartenance(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    user_id: Uuid,
    proprietaire: bool,
) -> anyhow::Result<Uuid> {
    let membership_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships
             (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', $4, now())",
    )
    .bind(membership_id)
    .bind(tenant.as_uuid())
    .bind(user_id)
    .bind(proprietaire)
    .execute(admin)
    .await?;
    Ok(membership_id)
}

/// Ouvre une session directement en base (`session::creer_session`) : les
/// propriétaires sont soumis à l'enrôlement MFA au login (US-02-08).
async fn ouvrir_session(
    state: &AppState,
    user_id: Uuid,
    tenant_id: TenantId,
    membership_id: Uuid,
    agent: Option<&str>,
) -> anyhow::Result<JetonsSession> {
    crate::session::creer_session(
        state,
        user_id,
        tenant_id.as_uuid(),
        membership_id,
        Some("203.0.113.10"),
        agent,
    )
    .await
    .map_err(|erreur| match erreur {
        ErreurSession::Interne(message) => anyhow::anyhow!(message),
        _ => anyhow::anyhow!("session refusée"),
    })
}

fn porteur(jetons: &JetonsSession) -> String {
    format!("Bearer {}", jetons.access_token)
}

async fn compte_audit(
    admin: &sqlx::PgPool,
    tenant_id: TenantId,
    action: &str,
    resource_id: Uuid,
) -> anyhow::Result<i64> {
    let compte: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events
         WHERE tenant_id = $1 AND action = $2 AND resource_id = $3",
    )
    .bind(tenant_id.as_uuid())
    .bind(action)
    .bind(resource_id)
    .fetch_one(admin)
    .await?;
    Ok(compte)
}

async fn dernier_audit(
    admin: &sqlx::PgPool,
    tenant_id: TenantId,
    action: &str,
    resource_id: Uuid,
) -> anyhow::Result<(Option<Uuid>, String, String, Option<String>)> {
    let ligne: (Option<Uuid>, String, String, Option<String>) = sqlx::query_as(
        "SELECT actor_user_id, resource_type, metadata::text, request_id
         FROM audit_events
         WHERE tenant_id = $1 AND action = $2 AND resource_id = $3
         ORDER BY created_at DESC, id DESC
         LIMIT 1",
    )
    .bind(tenant_id.as_uuid())
    .bind(action)
    .bind(resource_id)
    .fetch_one(admin)
    .await?;
    Ok(ligne)
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn cycle_de_vie_utilisateur_desactive_archive_et_audite() -> anyhow::Result<()> {
    let Contexte {
        admin,
        app_rw: _,
        state,
        app,
        capture: _,
    } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();

    let tenant = creer_tenant(&admin, "cycle", &suffixe).await?;
    let email_owner = format!("owner-cycle-{suffixe}@example.rdc");
    let owner = creer_utilisateur(&admin, &email_owner, "MotDePasseOwnerCycle2026").await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    let email_membre = format!("membre-cycle-{suffixe}@example.rdc");
    let membre = creer_utilisateur(&admin, &email_membre, "MotDePasseMembreCycle2026").await?;
    let membership_membre = creer_appartenance(&admin, tenant, membre, false).await?;

    let session_owner =
        ouvrir_session(&state, owner, tenant, membership_owner, Some("Test")).await?;
    let bearer_owner = porteur(&session_owner);
    let session_membre_1 = ouvrir_session(
        &state,
        membre,
        tenant,
        membership_membre,
        Some("Mozilla/5.0 (Test cycle de vie)"),
    )
    .await?;
    let bearer_membre_1 = porteur(&session_membre_1);
    let _session_membre_2 = ouvrir_session(
        &state,
        membre,
        tenant,
        membership_membre,
        Some("Second appareil"),
    )
    .await?;

    // 1. Liste des membres et invitations en attente (propriétaire, user.read).
    let (status, corps) = get_json(&app, CHEMIN_UTILISATEURS, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK, "liste : {corps}");
    let utilisateurs = corps["items"].as_array().expect("tableau items");
    assert_eq!(utilisateurs.len(), 2, "deux membres dans l'établissement");
    let fiche_owner = utilisateurs
        .iter()
        .find(|u| u["id"] == owner.to_string())
        .expect("propriétaire listé");
    assert_eq!(fiche_owner["email"], email_owner);
    assert_eq!(fiche_owner["status"], "active");
    assert_eq!(fiche_owner["is_owner"], true);
    assert!(fiche_owner["last_login_at"].is_null());
    let fiche_membre = utilisateurs
        .iter()
        .find(|u| u["id"] == membre.to_string())
        .expect("membre listé");
    assert_eq!(fiche_membre["status"], "active");
    assert_eq!(fiche_membre["is_owner"], false);
    assert_eq!(fiche_membre["membership_id"], membership_membre.to_string());
    assert_eq!(corps["total"], 2);
    let (status, attente) = get_json(&app, "/api/v1/invitations", Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK, "{attente}");
    assert_eq!(
        (&attente["items"], &attente["total"]),
        (&json!([]), &json!(0))
    );
    // Aucun jeton ni hachage dans la réponse.
    assert!(!corps.to_string().contains(&session_owner.access_token));
    assert!(!corps.to_string().contains(&session_owner.refresh_token));

    // Un membre actif sans permission ne lit ni ne gère les utilisateurs.
    let (status, corps) = get_json(&app, CHEMIN_UTILISATEURS, Some(&bearer_membre_1)).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "membre sans permission : {corps}"
    );
    assert_eq!(corps["code"], "FORBIDDEN");

    // 2. Fiche d'un membre (`user.read`), 404 générique sinon.
    let uri_membre = format!("{CHEMIN_UTILISATEURS}/{membre}");
    let (status, corps) = get_json(&app, &uri_membre, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK, "fiche : {corps}");
    assert_eq!(corps["user"]["id"], membre.to_string());
    assert_eq!(corps["user"]["email"], email_membre);
    assert_eq!(corps["user"]["status"], "active");
    assert_eq!(corps["user"]["is_owner"], false);
    assert_eq!(
        corps["user"]["membership_id"],
        membership_membre.to_string()
    );

    let (status, corps) = get_json(&app, &uri_membre, Some(&bearer_membre_1)).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "fiche par un membre : {corps}"
    );
    assert_eq!(corps["code"], "FORBIDDEN");

    for inconnu in [Uuid::now_v7().to_string(), "pas-un-uuid".to_string()] {
        let (status, corps) = get_json(
            &app,
            &format!("{CHEMIN_UTILISATEURS}/{inconnu}"),
            Some(&bearer_owner),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{inconnu} → {corps}");
        assert_eq!(corps["code"], "USER_NOT_FOUND");
    }

    // 3. Sessions du membre (2 sessions actives, appareils et IP exposés).
    let uri_sessions = format!("{CHEMIN_UTILISATEURS}/{membre}/sessions");
    let (status, corps) = get_json(&app, &uri_sessions, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK, "sessions : {corps}");
    let sessions = corps["sessions"].as_array().expect("tableau sessions");
    assert_eq!(sessions.len(), 2, "deux sessions actives du membre");
    for session in sessions {
        assert_eq!(session["current"], false, "session d'un autre utilisateur");
        assert_eq!(session["ip_address"], "203.0.113.10");
        assert!(session["device"].as_str().is_some_and(|d| !d.is_empty()));
        assert!(
            session["created_at"]
                .as_str()
                .is_some_and(|d| d.ends_with('Z'))
        );
        assert!(
            session["last_activity_at"]
                .as_str()
                .is_some_and(|d| d.ends_with('Z'))
        );
        assert!(
            session["expires_at"]
                .as_str()
                .is_some_and(|d| d.ends_with('Z'))
        );
    }
    assert!(
        sessions
            .iter()
            .any(|s| s["agent"] == "Mozilla/5.0 (Test cycle de vie)"),
        "agent exposé : {corps}"
    );

    // Révocation des sessions par un membre sans permission : 403.
    let uri_revoke = format!("{CHEMIN_UTILISATEURS}/{membre}/sessions/revoke");
    let (status, corps) = post_json(&app, &uri_revoke, Some(&bearer_membre_1)).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "révocation par membre : {corps}"
    );
    assert_eq!(corps["code"], "FORBIDDEN");

    // Révocation par le propriétaire (`user.session.revoke`) : 200 + audit.
    let (status, corps) = post_json(&app, &uri_revoke, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK, "révocation : {corps}");
    assert_eq!(corps["sessions_revoked"], 2);
    let (acteur, resource_type, metadata_texte, request_id) = dernier_audit(
        &admin,
        tenant,
        "iam.user_sessions_revoked",
        membership_membre,
    )
    .await?;
    assert_eq!(acteur, Some(owner));
    assert_eq!(resource_type, "tenant_membership");
    assert!(request_id.is_some());
    let metadata: Value = serde_json::from_str(&metadata_texte)?;
    assert_eq!(metadata["user_id"], membre.to_string());
    assert_eq!(metadata["sessions_revoked"], 2);
    assert_eq!(metadata["email_masked"], "m***@example.rdc");
    assert_eq!(metadata["self"], false);
    assert!(!metadata_texte.contains(&email_membre));
    assert!(!metadata_texte.contains(&session_membre_1.access_token));

    // Prise d'effet immédiate : le jeton révoqué est refusé.
    let (status, corps) = get_json(&app, &uri_membre, Some(&bearer_membre_1)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "jeton révoqué : {corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");
    let (status, corps) = get_json(&app, &uri_sessions, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(corps["sessions"], json!([]), "plus aucune session active");

    // 4. Désactivation (`user.disable`) : appartenance suspendue et sessions
    //    révoquées immédiatement.
    let session_membre_3 =
        ouvrir_session(&state, membre, tenant, membership_membre, Some("Test")).await?;
    let bearer_membre_3 = porteur(&session_membre_3);
    let uri_desactiver = format!("{CHEMIN_UTILISATEURS}/{membre}/deactivate");
    let (status, corps) = post_json(&app, &uri_desactiver, Some(&bearer_membre_1)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "jeton révoqué : {corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");

    let (status, corps) = post_json(&app, &uri_desactiver, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK, "désactivation : {corps}");
    assert_eq!(corps["user"]["status"], "suspended");
    assert_eq!(corps["user"]["id"], membre.to_string());
    assert_eq!(corps["sessions_revoked"], 1);

    let (statut_membership, version): (String, i64) =
        sqlx::query_as("SELECT status, version FROM tenant_memberships WHERE id = $1")
            .bind(membership_membre)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_membership, "suspended");
    assert_eq!(version, 2, "version incrémentée à la désactivation");
    let statut_compte: (String,) = sqlx::query_as("SELECT status FROM users WHERE id = $1")
        .bind(membre)
        .fetch_one(&admin)
        .await?;
    assert_eq!(
        statut_compte.0, "active",
        "la désactivation est scopée à l'appartenance (compte global conservé)"
    );
    let sessions_actives: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions
         WHERE user_id = $1 AND membership_id = $2 AND status = 'active'",
    )
    .bind(membre)
    .bind(membership_membre)
    .fetch_one(&admin)
    .await?;
    assert_eq!(sessions_actives, 0, "toutes les sessions sont révoquées");
    let raisons: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT revoked_reason FROM sessions
         WHERE user_id = $1 AND membership_id = $2",
    )
    .bind(membre)
    .bind(membership_membre)
    .fetch_all(&admin)
    .await?;
    assert!(
        raisons.contains(&"member_deactivated".to_string()),
        "{raisons:?}"
    );
    assert!(
        raisons.contains(&"admin_revoked".to_string()),
        "{raisons:?}"
    );

    // Effet immédiat : le jeton est refusé et aucune nouvelle session n'est
    // possible pour cette appartenance.
    let (status, corps) = get_json(&app, &uri_membre, Some(&bearer_membre_3)).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "jeton après désactivation : {corps}"
    );
    assert_eq!(corps["code"], "SESSION_INVALID");
    let nouvelle_session = crate::session::creer_session(
        &state,
        membre,
        tenant.as_uuid(),
        membership_membre,
        None,
        None,
    )
    .await;
    assert!(
        matches!(nouvelle_session, Err(ErreurSession::NonAutorise)),
        "aucune session ne doit pouvoir être créée pour un membre suspendu"
    );

    let (acteur, resource_type, metadata_texte, _) =
        dernier_audit(&admin, tenant, "iam.user_deactivated", membership_membre).await?;
    assert_eq!(acteur, Some(owner));
    assert_eq!(resource_type, "tenant_membership");
    let metadata: Value = serde_json::from_str(&metadata_texte)?;
    assert_eq!(metadata["user_id"], membre.to_string());
    assert_eq!(metadata["sessions_revoked"], 1);
    assert_eq!(metadata["self"], false);
    assert_eq!(metadata["previous_status"], "active");
    assert_eq!(metadata["email_masked"], "m***@example.rdc");
    assert!(!metadata_texte.contains(&email_membre));
    assert!(!metadata_texte.contains(&session_membre_3.access_token));

    // Ré-désactivation : 409 USER_STATE_INVALID.
    let (status, corps) = post_json(&app, &uri_desactiver, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "USER_STATE_INVALID");

    // La liste reflète le statut désactivé.
    let (_, corps) = get_json(&app, CHEMIN_UTILISATEURS, Some(&bearer_owner)).await;
    let fiche = corps["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|u| u["id"] == membre.to_string())
        .expect("membre listé");
    assert_eq!(fiche["status"], "suspended");

    // 5. Archivage logique (FR-IAM-015) : aucune suppression physique.
    let uri_archiver = format!("{CHEMIN_UTILISATEURS}/{membre}/archive");
    let (status, corps) = post_json(&app, &uri_archiver, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::OK, "archivage : {corps}");
    assert_eq!(corps["user"]["status"], "archived");
    assert_eq!(corps["sessions_revoked"], 0);

    let (statut_membership, version): (String, i64) =
        sqlx::query_as("SELECT status, version FROM tenant_memberships WHERE id = $1")
            .bind(membership_membre)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_membership, "revoked");
    assert_eq!(version, 3);
    let appartenances_membre: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_memberships WHERE user_id = $1")
            .bind(membre)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        appartenances_membre, 1,
        "l'archivage conserve la ligne d'appartenance (aucune suppression)"
    );
    let (_, resource_type, metadata_texte, _) =
        dernier_audit(&admin, tenant, "iam.user_archived", membership_membre).await?;
    assert_eq!(resource_type, "tenant_membership");
    let metadata: Value = serde_json::from_str(&metadata_texte)?;
    assert_eq!(metadata["user_id"], membre.to_string());
    assert_eq!(metadata["previous_status"], "suspended");
    assert_eq!(metadata["email_masked"], "m***@example.rdc");

    // L'historique d'audit est conservé intégralement (FR-AUD-002).
    let historique: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE tenant_id = $1 AND resource_id = $2",
    )
    .bind(tenant.as_uuid())
    .bind(membership_membre)
    .fetch_one(&admin)
    .await?;
    assert_eq!(
        historique, 3,
        "trois événements conservés : révocation des sessions, désactivation, archivage"
    );

    // États terminaux : ni désactivation ni second archivage.
    let (status, corps) = post_json(&app, &uri_desactiver, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "USER_STATE_INVALID");
    let (status, corps) = post_json(&app, &uri_archiver, Some(&bearer_owner)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "USER_STATE_INVALID");

    // Le membre archivé reste visible dans la liste historique.
    let (_, corps) = get_json(&app, CHEMIN_UTILISATEURS, Some(&bearer_owner)).await;
    let fiche = corps["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|u| u["id"] == membre.to_string())
        .expect("membre archivé toujours listé");
    assert_eq!(fiche["status"], "archived");
    let (_, corps) = get_json(&app, &uri_membre, Some(&bearer_owner)).await;
    assert_eq!(corps["user"]["status"], "archived");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn dernier_administrateur_actif_est_protege() -> anyhow::Result<()> {
    let Contexte {
        admin,
        app_rw: _,
        state,
        app,
        capture: _,
    } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();

    let tenant = creer_tenant(&admin, "admin", &suffixe).await?;
    let owner_1 = creer_utilisateur(
        &admin,
        &format!("owner1-admin-{suffixe}@example.rdc"),
        "MotDePasseOwnerUn2026",
    )
    .await?;
    let membership_owner_1 = creer_appartenance(&admin, tenant, owner_1, true).await?;
    let owner_2 = creer_utilisateur(
        &admin,
        &format!("owner2-admin-{suffixe}@example.rdc"),
        "MotDePasseOwnerDeux2026",
    )
    .await?;
    let membership_owner_2 = creer_appartenance(&admin, tenant, owner_2, true).await?;

    let session_owner_1 =
        ouvrir_session(&state, owner_1, tenant, membership_owner_1, Some("Test")).await?;
    let bearer_owner_1 = porteur(&session_owner_1);
    let session_owner_2 =
        ouvrir_session(&state, owner_2, tenant, membership_owner_2, Some("Test")).await?;
    let bearer_owner_2 = porteur(&session_owner_2);

    // 1. Avec deux propriétaires actifs, owner_1 peut désactiver owner_2.
    let uri_desactiver_2 = format!("{CHEMIN_UTILISATEURS}/{owner_2}/deactivate");
    let (status, corps) = post_json(&app, &uri_desactiver_2, Some(&bearer_owner_1)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "désactivation d'un second administrateur : {corps}"
    );
    assert_eq!(corps["user"]["status"], "suspended");
    assert_eq!(corps["sessions_revoked"], 1);
    let (status, corps) = get_json(
        &app,
        &format!("{CHEMIN_UTILISATEURS}/{owner_1}"),
        Some(&bearer_owner_2),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");

    // 2. owner_1 est désormais le dernier administrateur actif : ni
    //    auto-désactivation ni auto-archivage ne sont possibles.
    let uri_desactiver_1 = format!("{CHEMIN_UTILISATEURS}/{owner_1}/deactivate");
    let uri_archiver_1 = format!("{CHEMIN_UTILISATEURS}/{owner_1}/archive");
    for uri in [&uri_desactiver_1, &uri_archiver_1] {
        let (status, corps) = post_json(&app, uri, Some(&bearer_owner_1)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri} → {corps}");
        assert_eq!(corps["code"], "LAST_ACTIVE_ADMIN");
        assert!(
            corps["message"]
                .as_str()
                .is_some_and(|message| message.contains("dernier administrateur actif")),
            "message : {corps}"
        );
    }
    let (statut_owner_1,): (String,) =
        sqlx::query_as("SELECT status FROM tenant_memberships WHERE id = $1")
            .bind(membership_owner_1)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_owner_1, "active", "l'administrateur reste actif");
    assert_eq!(
        compte_audit(&admin, tenant, "iam.user_deactivated", membership_owner_1).await?,
        0,
        "aucun audit pour un refus"
    );
    assert_eq!(
        compte_audit(&admin, tenant, "iam.user_archived", membership_owner_1).await?,
        0
    );
    // La session de owner_1 reste valide après le refus.
    let (status, _) = get_json(
        &app,
        &format!("{CHEMIN_UTILISATEURS}/{owner_1}"),
        Some(&bearer_owner_1),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 3. Un troisième propriétaire actif lève la garde : owner_1 peut alors se
    //    désactiver lui-même.
    let owner_3 = creer_utilisateur(
        &admin,
        &format!("owner3-admin-{suffixe}@example.rdc"),
        "MotDePasseOwnerTrois2026",
    )
    .await?;
    let membership_owner_3 = creer_appartenance(&admin, tenant, owner_3, true).await?;
    let session_owner_3 =
        ouvrir_session(&state, owner_3, tenant, membership_owner_3, Some("Test")).await?;
    let bearer_owner_3 = porteur(&session_owner_3);

    let (status, corps) = post_json(&app, &uri_desactiver_1, Some(&bearer_owner_1)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "auto-désactivation avec secours : {corps}"
    );
    assert_eq!(corps["user"]["status"], "suspended");
    assert_eq!(corps["sessions_revoked"], 1);
    let (acteur, _, metadata_texte, _) =
        dernier_audit(&admin, tenant, "iam.user_deactivated", membership_owner_1).await?;
    assert_eq!(acteur, Some(owner_1));
    let metadata: Value = serde_json::from_str(&metadata_texte)?;
    assert_eq!(metadata["self"], true);
    let (status, corps) = get_json(
        &app,
        &format!("{CHEMIN_UTILISATEURS}/{owner_3}"),
        Some(&bearer_owner_1),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");

    // 4. owner_3 est désormais le dernier actif : archivage refusé ; un
    //    propriétaire suspendu (owner_1) peut en revanche être archivé.
    let uri_desactiver_3 = format!("{CHEMIN_UTILISATEURS}/{owner_3}/deactivate");
    let uri_archiver_3 = format!("{CHEMIN_UTILISATEURS}/{owner_3}/archive");
    for uri in [&uri_desactiver_3, &uri_archiver_3] {
        let (status, corps) = post_json(&app, uri, Some(&bearer_owner_3)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri} → {corps}");
        assert_eq!(corps["code"], "LAST_ACTIVE_ADMIN");
    }
    let uri_archiver_1 = format!("{CHEMIN_UTILISATEURS}/{owner_1}/archive");
    let (status, corps) = post_json(&app, &uri_archiver_1, Some(&bearer_owner_3)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "archivage d'un propriétaire suspendu : {corps}"
    );
    assert_eq!(corps["user"]["status"], "archived");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn isolation_multi_tenant_et_privileges_app_rw() -> anyhow::Result<()> {
    let Contexte {
        admin,
        app_rw,
        state,
        app,
        capture,
    } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();

    // `app_rw` n'a aucun privilège direct sur les tables de plateforme : les
    // seuls chemins sont les fonctions `iam_*`. Le caractère append-only du
    // journal d'audit (FR-AUD-002) est vérifié dans le contexte tenant par
    // `tenant-db/tests/cross_tenant_isolation.rs`.
    for table in ["users", "tenants", "sessions"] {
        let acces = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table}"
        )))
        .fetch_one(&app_rw)
        .await
        .expect_err("app_rw ne doit pas lire directement une table de plateforme");
        assert_eq!(
            code_sqlstate(&acces).as_deref(),
            Some("42501"),
            "privilège direct inattendu sur {table} : {acces:?}"
        );
    }

    // Sans jeton ou avec un jeton invalide : 401 SESSION_INVALID partout.
    let membre_inconnu = Uuid::now_v7();
    for (methode, uri) in [
        ("GET", CHEMIN_UTILISATEURS.to_string()),
        ("GET", format!("{CHEMIN_UTILISATEURS}/{membre_inconnu}")),
        (
            "POST",
            format!("{CHEMIN_UTILISATEURS}/{membre_inconnu}/deactivate"),
        ),
        (
            "POST",
            format!("{CHEMIN_UTILISATEURS}/{membre_inconnu}/archive"),
        ),
        (
            "GET",
            format!("{CHEMIN_UTILISATEURS}/{membre_inconnu}/sessions"),
        ),
        (
            "POST",
            format!("{CHEMIN_UTILISATEURS}/{membre_inconnu}/sessions/revoke"),
        ),
    ] {
        for bearer in [None, Some("Bearer jeton.invalide.xyz")] {
            let (status, corps) = if methode == "GET" {
                get_json(&app, &uri, bearer).await
            } else {
                post_json(&app, &uri, bearer).await
            };
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{methode} {uri} → {corps}"
            );
            assert_eq!(corps["code"], "SESSION_INVALID");
        }
    }

    // Deux établissements : le propriétaire de B ne voit ni ne gère les
    // membres de A (404 générique sur toutes les routes).
    let tenant_a = creer_tenant(&admin, "iso-a", &suffixe).await?;
    let tenant_b = creer_tenant(&admin, "iso-b", &suffixe).await?;
    let owner_a = creer_utilisateur(
        &admin,
        &format!("owner-a-iso-{suffixe}@example.rdc"),
        "MotDePasseOwnerIsoA2026",
    )
    .await?;
    let _membership_owner_a = creer_appartenance(&admin, tenant_a, owner_a, true).await?;
    let membre_a = creer_utilisateur(
        &admin,
        &format!("membre-a-iso-{suffixe}@example.rdc"),
        "MotDePasseMembreIsoA2026",
    )
    .await?;
    let membership_membre_a = creer_appartenance(&admin, tenant_a, membre_a, false).await?;
    let _session_membre_a = ouvrir_session(
        &state,
        membre_a,
        tenant_a,
        membership_membre_a,
        Some("Test"),
    )
    .await?;
    let owner_b = creer_utilisateur(
        &admin,
        &format!("owner-b-iso-{suffixe}@example.rdc"),
        "MotDePasseOwnerIsoB2026",
    )
    .await?;
    let membership_owner_b = creer_appartenance(&admin, tenant_b, owner_b, true).await?;
    let session_owner_b =
        ouvrir_session(&state, owner_b, tenant_b, membership_owner_b, Some("Test")).await?;
    let bearer_owner_b = porteur(&session_owner_b);

    let (status, corps) = get_json(&app, CHEMIN_UTILISATEURS, Some(&bearer_owner_b)).await;
    assert_eq!(status, StatusCode::OK, "{corps}");
    assert_eq!(
        corps["items"].as_array().map(Vec::len),
        Some(1),
        "seul le propriétaire de B est listé"
    );
    assert_eq!(corps["items"][0]["id"], owner_b.to_string());

    for (methode, uri) in [
        ("GET", format!("{CHEMIN_UTILISATEURS}/{membre_a}")),
        (
            "POST",
            format!("{CHEMIN_UTILISATEURS}/{membre_a}/deactivate"),
        ),
        ("POST", format!("{CHEMIN_UTILISATEURS}/{membre_a}/archive")),
        ("GET", format!("{CHEMIN_UTILISATEURS}/{membre_a}/sessions")),
        (
            "POST",
            format!("{CHEMIN_UTILISATEURS}/{membre_a}/sessions/revoke"),
        ),
    ] {
        let (status, corps) = if methode == "GET" {
            get_json(&app, &uri, Some(&bearer_owner_b)).await
        } else {
            post_json(&app, &uri, Some(&bearer_owner_b)).await
        };
        assert_eq!(status, StatusCode::NOT_FOUND, "{methode} {uri} → {corps}");
        assert_eq!(corps["code"], "USER_NOT_FOUND");
    }
    // Le membre de A reste actif et inchangé.
    let (statut_membre_a,): (String,) =
        sqlx::query_as("SELECT status FROM tenant_memberships WHERE id = $1")
            .bind(membership_membre_a)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_membre_a, "active");
    assert_eq!(
        compte_audit(
            &admin,
            tenant_b,
            "iam.user_deactivated",
            membership_membre_a
        )
        .await?,
        0
    );

    // Invitation par un propriétaire de B (session Bearer + `user.create`) :
    // l'e-mail d'invitation est émis, le jeton brut n'est jamais dans l'audit.
    let email_invite = format!("invite-iso-{suffixe}@example.rdc");
    let requete = Request::builder()
        .method("POST")
        .uri("/api/v1/invitations")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, &bearer_owner_b)
        .body(Body::from(
            json!({ "email": email_invite, "role_code": "ENSEIGNANT" }).to_string(),
        ))
        .expect("requête valide");
    let (status, corps) = lire_json(app.clone().oneshot(requete).await.expect("réponse")).await;
    assert_eq!(status, StatusCode::CREATED, "invitation : {corps}");
    assert_eq!(corps["invitation_email_sent"], true);
    let jeton_invitation = corps["invitation_token"]
        .as_str()
        .expect("jeton présent")
        .to_string();
    let message_invitation = capture
        .messages()
        .into_iter()
        .find(|message| message.destinataire == email_invite)
        .expect("e-mail d'invitation émis");
    assert!(
        message_invitation
            .corps_texte
            .contains(&format!("/activation?token={jeton_invitation}"))
    );
    let audit_invitation: Vec<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.invitation_created'",
    )
    .bind(tenant_b.as_uuid())
    .fetch_all(&admin)
    .await?;
    assert_eq!(audit_invitation.len(), 1);
    assert!(!audit_invitation[0].contains(&jeton_invitation));
    assert!(!audit_invitation[0].contains(&email_invite));

    Ok(())
}

/// Cent membres de plus, arrivés au même instant après le directeur : leur
/// ordre ne tient qu'à l'identifiant.
async fn ajouter_cent_membres(banc: &crate::banc::Banc) {
    sqlx::query(
        "WITH comptes AS (
             INSERT INTO users (id, email, password_hash, status)
             SELECT gen_random_uuid(), 'm' || $2 || '.no' || n || '@example.rdc', '!', 'active'
               FROM generate_series(1, 100) n RETURNING id)
         INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, created_at)
         SELECT gen_random_uuid(), $1, id, 'active', false, now() + interval '1 minute'
           FROM comptes",
    )
    .bind(banc.tenant)
    .bind(banc.tenant.simple().to_string())
    .execute(&banc.admin)
    .await
    .expect("cent membres");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_utilisateurs_se_lisent_page_par_page_et_se_cherchent_par_nom() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    ajouter_cent_membres(&banc).await;
    let (directeur, chemin) = (&banc.directeur, CHEMIN_UTILISATEURS);
    let membres = banc.parcourir(chemin, directeur, 101).await;
    assert_eq!(
        membres[0]["id"],
        json!(directeur.user_id),
        "le premier arrivé"
    );

    // Par nom de personne, sans accents, dans n'importe quel ordre, ou par adresse.
    let cible: Uuid = membres[100]["id"].as_str().unwrap().parse().unwrap();
    banc.personne("Ngandu", "Élodie", Some(cible)).await;
    for recherche in ["%C3%89lodie%20ngandu", "NGANDU", "elo"] {
        let trouves = banc
            .parcourir(&format!("{chemin}?q={recherche}"), directeur, 1)
            .await;
        assert_eq!(trouves[0]["id"], json!(cible), "{recherche}");
        assert_eq!(trouves[0]["display_name"], "Ngandu Élodie");
    }
    let adresse = membres[50]["email"].as_str().unwrap();
    let trouves = banc
        .parcourir(&format!("{chemin}?q={adresse}"), directeur, 1)
        .await;
    assert_eq!(trouves[0]["id"], membres[50]["id"]);

    // Filtres et tris portent sur toute la liste, pas sur une page.
    let proprietaires = banc
        .parcourir(&format!("{chemin}?role=owner&status=active"), directeur, 1)
        .await;
    assert_eq!(proprietaires[0]["is_owner"], true);
    banc.parcourir(&format!("{chemin}?role=member"), directeur, 100)
        .await;
    banc.parcourir(&format!("{chemin}?status=archived"), directeur, 0)
        .await;
    let croissants = banc
        .parcourir(&format!("{chemin}?sort=name"), directeur, 101)
        .await;
    let mut decroissants = banc
        .parcourir(&format!("{chemin}?sort=-name"), directeur, 101)
        .await;
    assert_eq!(decroissants[0]["display_name"], "Ngandu Élodie");
    decroissants.reverse();
    assert_eq!(croissants, decroissants);
    let connexions = banc
        .parcourir(&format!("{chemin}?sort=-last_login_at"), directeur, 101)
        .await;
    assert_eq!(connexions.len(), 101);
    for refus in ["status=inconnu", "role=chef"] {
        let (statut, corps) = banc
            .appeler("GET", &format!("{chemin}?{refus}"), directeur, None)
            .await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!("VALIDATION_ERROR"))
        );
    }

    let (_, etranger) = banc.autre_etablissement().await;
    banc.parcourir(chemin, &etranger, 1).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_invitations_en_attente_se_lisent_page_par_page_sans_jeton() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let chemin = "/api/v1/invitations";
    // Cent une en attente et une expirée sans réponse, qu'on vient renvoyer ; une acceptée
    // ne compte pas.
    sqlx::query(
        "INSERT INTO tenant_invitations (id, tenant_id, email, role_code, token_hash, status,
                                         invited_by, created_at, expires_at, accepted_at)
         SELECT gen_random_uuid(), $1, 'invite.' || n || '@example.rdc', 'PARENT',
                encode(sha256(convert_to($1::text || n, 'UTF8')), 'hex'),
                CASE n WHEN 103 THEN 'accepted' ELSE 'pending' END, $2,
                now() - interval '2 days',
                now() + CASE n WHEN 102 THEN interval '-1 day' ELSE interval '1 day' END,
                CASE n WHEN 103 THEN now() END
           FROM generate_series(1, 103) n",
    )
    .bind(banc.tenant)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("invitations");
    let attente = banc.parcourir(chemin, &banc.directeur, 102).await;
    assert_eq!(attente[0]["role_code"], "PARENT");
    let mut champs: Vec<&str> = attente[0]
        .as_object()
        .expect("objet")
        .keys()
        .map(String::as_str)
        .collect();
    champs.sort_unstable();
    assert_eq!(
        champs,
        [
            "created_at",
            "email",
            "expired",
            "expires_at",
            "id",
            "manageable",
            "person_name",
            "role_code",
            "role_name",
            "roles",
            "version"
        ],
        "jamais de jeton"
    );
    let expirees: Vec<&serde_json::Value> = attente
        .iter()
        .filter(|invitation| invitation["expired"] == true)
        .collect();
    assert_eq!(expirees.len(), 1);
    assert_eq!(expirees[0]["email"], "invite.102@example.rdc");
    let trouvees = banc
        .parcourir(&format!("{chemin}?q=invite.42"), &banc.directeur, 1)
        .await;
    assert_eq!(trouvees[0]["email"], "invite.42@example.rdc");

    let (_, etranger) = banc.autre_etablissement().await;
    banc.parcourir(chemin, &etranger, 0).await;
    let (statut, _) = banc
        .appeler("GET", chemin, &banc.compte("ENSEIGNANT").await, None)
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_membre_qui_part_emporte_les_invitations_qu_il_a_envoyees() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let (partant, restant) = (banc.compte("DIRECTEUR").await, &banc.directeur);
    let (autre_ecole, _) = banc.autre_etablissement().await;
    // Du partant : deux en attente ici, une expirée, une acceptée, une ailleurs.
    sqlx::query(
        "INSERT INTO tenant_invitations (id, tenant_id, email, role_code, token_hash, status,
                                         invited_by, created_at, expires_at, accepted_at)
         SELECT gen_random_uuid(), CASE n WHEN 5 THEN $4 ELSE $1 END,
                'depart.' || n || '@example.rdc', 'PARENT',
                encode(sha256(convert_to($1::text || 'depart' || n, 'UTF8')), 'hex'),
                CASE n WHEN 4 THEN 'accepted' ELSE 'pending' END,
                CASE n WHEN 6 THEN $3 ELSE $2 END, now() - interval '2 days',
                now() + CASE n WHEN 3 THEN interval '-1 day' ELSE interval '1 day' END,
                CASE n WHEN 4 THEN now() END
           FROM generate_series(1, 6) n",
    )
    .bind(banc.tenant)
    .bind(partant.user_id)
    .bind(restant.user_id)
    .bind(autre_ecole)
    .execute(&banc.admin)
    .await
    .expect("invitations");

    // L'écran de confirmation le dit avant.
    let fiche = format!("{CHEMIN_UTILISATEURS}/{}", partant.user_id);
    let (statut, corps) = banc.appeler("GET", &fiche, restant, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["user"]["pending_invitations_sent"], 2);

    let (statut, corps) = banc
        .appeler("POST", &format!("{fiche}/deactivate"), restant, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["invitations_revoked"], 2);
    assert_eq!(corps["user"]["pending_invitations_sent"], 0);
    let revoquees: Vec<String> = sqlx::query_scalar(
        "SELECT email FROM tenant_invitations
         WHERE tenant_id = ANY($1) AND status = 'revoked' ORDER BY email",
    )
    .bind(vec![banc.tenant, autre_ecole])
    .fetch_all(&banc.admin)
    .await
    .expect("invitations révoquées");
    assert_eq!(revoquees, ["depart.1@example.rdc", "depart.2@example.rdc"]);
    let trace: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE tenant_id = $1 AND action = 'iam.user_deactivated'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("trace");
    assert_eq!(trace["invitations_revoked"], 2);

    // Archiver aussi, même un membre déjà désactivé : rien ne reste derrière lui.
    let archiver = format!("{CHEMIN_UTILISATEURS}/{}/archive", partant.user_id);
    let (statut, corps) = banc.appeler("POST", &archiver, restant, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["invitations_revoked"], 0);
}
