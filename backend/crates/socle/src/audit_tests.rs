//! Tests du journal d'audit des changements d'accès (US-03-07,
//! FR-AUD-001..004, UC-AUD-001, UX-IAM-07).
//!
//! Couvre :
//! - session exigée (401 SESSION_INVALID sans jeton ou jeton invalide) et
//!   absence de toute méthode d'écriture HTTP sur les routes d'audit (405/404,
//!   AC3 « lecture seule ») — test unitaire sans base ;
//! - permission `audit.read` : `403 FORBIDDEN` pour un membre sans droit,
//!   `200` pour le propriétaire et pour un membre portant le rôle DIRECTEUR ;
//! - AC1 : chaque attribution/retrait expose acteur (identifiant et e-mail),
//!   cible, rôle, portée et date ;
//! - AC2 : isolation multi-tenant (RLS + filtre `tenant_id`) — un événement
//!   d'un autre établissement n'apparaît jamais, y compris via les filtres ;
//!   filtres action, acteur, ressource, cible et période, pagination,
//!   validation `422 VALIDATION_ERROR` des paramètres invalides ;
//! - AC4 : l'export CSV exige `audit.read`, respecte tenant et filtres
//!   (BOM UTF-8, en-tête, échappement RFC 4180), est audité
//!   (`audit.exported`) et refusé (`403`) sans permission ; plafond de 5 000
//!   entrées (`422 EXPORT_TOO_LARGE`) ;
//! - AC3 au niveau base : `app_rw` ne peut ni `UPDATE` ni `DELETE`
//!   `audit_events` (SQLSTATE 42501), seuls `SELECT` et `INSERT` sont
//!   accordés (migration 0004).

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::Response;
use iam::hash_password;
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::mail::{TransportCapture, TransportEmail, TransportJournal};
use crate::metrics::Metrics;
use crate::observability::RequestContext;
use crate::session::JetonsSession;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";
const CHEMIN_AUDIT: &str = "/api/v1/audit/events";
const CHEMIN_EXPORT: &str = "/api/v1/audit/events/export";
const CHEMIN_UTILISATEURS: &str = "/api/v1/users";

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission requise pour consulter le journal d'audit de cet établissement.";
const MESSAGE_VALIDATION: &str = "Les filtres du journal d'audit sont invalides.";
const MESSAGE_EXPORT_TROP_VOLUMINEUX: &str =
    "L'export est limité à 5 000 entrées ; affinez les filtres.";

struct Contexte {
    admin: sqlx::PgPool,
    app_rw: sqlx::PgPool,
    state: AppState,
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

    let capture = Arc::new(TransportCapture::default());
    let mailer: Arc<dyn TransportEmail> = capture;
    let state = AppState {
        tenant_db: TenantDb::new(app_pool.clone()),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer,
        auth: AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    let app = crate::build_app(state.clone());
    Ok(Contexte {
        admin,
        app_rw: app_pool,
        state,
        app,
    })
}

fn etat_sans_base() -> AppState {
    AppState {
        tenant_db: TenantDb::new(
            PgPoolOptions::new()
                .max_connections(1)
                .connect_lazy("postgres://saas:saas@127.0.0.1:1/saas")
                .expect("pool paresseux"),
        ),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer: Arc::new(TransportJournal),
        auth: AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    }
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

async fn lire_texte(reponse: Response) -> (StatusCode, HeaderMap, String) {
    let status = reponse.status();
    let headers = reponse.headers().clone();
    let bytes = axum::body::to_bytes(reponse.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    (
        status,
        headers,
        String::from_utf8(bytes.to_vec()).expect("corps UTF-8"),
    )
}

async fn lire_json(reponse: Response) -> (StatusCode, Option<Value>) {
    let (status, _headers, texte) = lire_texte(reponse).await;
    if texte.is_empty() {
        return (status, None);
    }
    let json: Value = serde_json::from_str(&texte).expect("corps JSON valide");
    (status, Some(json))
}

async fn envoyer(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Option<Value>) {
    let mut builder = Request::builder().method(methode).uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, jeton);
    }
    let body = match corps {
        Some(valeur) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(valeur.to_string())
        }
        None => Body::empty(),
    };
    let reponse = app
        .clone()
        .oneshot(builder.body(body).expect("requête de test valide"))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn get_texte(
    app: &axum::Router,
    uri: &str,
    jeton: Option<&str>,
) -> (StatusCode, HeaderMap, String) {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, jeton);
    }
    let reponse = app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("requête de test valide"))
        .await
        .expect("réponse");
    lire_texte(reponse).await
}

async fn creer_tenant(admin: &sqlx::PgPool, prefixe: &str) -> anyhow::Result<TenantId> {
    let tenant = TenantId::new();
    let suffixe = tenant.as_uuid().simple().to_string();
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
    prefixe: &str,
    mot_de_passe: &str,
) -> anyhow::Result<(Uuid, String)> {
    let user_id = Uuid::now_v7();
    let email = format!("{prefixe}-{}@example.rdc", user_id.simple());
    let hash = hash_password(mot_de_passe).map_err(anyhow::Error::msg)?;
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, 'active')",
    )
    .bind(user_id)
    .bind(&email)
    .bind(hash)
    .execute(admin)
    .await?;
    Ok((user_id, email))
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
         VALUES ($1, $2, $3, 'active', $4,
                 CASE WHEN $4 THEN now() ELSE NULL END)",
    )
    .bind(membership_id)
    .bind(tenant.as_uuid())
    .bind(user_id)
    .bind(proprietaire)
    .execute(admin)
    .await?;
    Ok(membership_id)
}

/// Attribue directement un rôle système en base (sans passer par l'API, donc
/// sans créer d'entrée d'audit) pour donner `audit.read` via DIRECTEUR.
async fn attribuer_role_systeme(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    membership_id: Uuid,
    role_code: &str,
    assigned_by: Uuid,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         VALUES ($1, $2, $3, 'system', $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(membership_id)
    .bind(role_code)
    .bind(assigned_by)
    .execute(admin)
    .await?;
    Ok(())
}

async fn ouvrir_session(
    state: &AppState,
    user_id: Uuid,
    tenant_id: TenantId,
    membership_id: Uuid,
) -> anyhow::Result<JetonsSession> {
    crate::session::creer_session(
        state,
        user_id,
        tenant_id.as_uuid(),
        membership_id,
        Some("203.0.113.10"),
        Some("test"),
    )
    .await
    .map_err(|_| anyhow::anyhow!("création de session refusée pour {user_id}"))
}

fn porteur(jetons: &JetonsSession) -> String {
    format!("Bearer {}", jetons.access_token)
}

async fn compter_audit(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    action: &str,
) -> anyhow::Result<i64> {
    let compte: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE tenant_id = $1 AND action = $2",
    )
    .bind(tenant.as_uuid())
    .bind(action)
    .fetch_one(admin)
    .await?;
    Ok(compte)
}

#[tokio::test]
async fn les_routes_d_audit_exigent_une_session_et_sont_en_lecture_seule() {
    let app = crate::build_app(etat_sans_base());

    // 1. Sans session ou avec un jeton invalide : 401 générique, sans accès base.
    for uri in [CHEMIN_AUDIT, CHEMIN_EXPORT] {
        let (status, corps) = envoyer(&app, "GET", uri, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri} → {corps:?}");
        assert_eq!(corps.expect("corps")["code"], "SESSION_INVALID");

        let (status, corps) = envoyer(
            &app,
            "GET",
            uri,
            Some("Bearer jeton.invalide.signature"),
            None,
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{uri} jeton invalide → {corps:?}"
        );
        assert_eq!(corps.expect("corps")["code"], "SESSION_INVALID");
    }

    // 2. Aucune méthode d'écriture HTTP : le journal est en lecture seule (AC3).
    for (methode, uri) in [
        ("POST", CHEMIN_AUDIT),
        ("PUT", CHEMIN_AUDIT),
        ("PATCH", CHEMIN_AUDIT),
        ("DELETE", CHEMIN_AUDIT),
        ("POST", CHEMIN_EXPORT),
        ("PUT", CHEMIN_EXPORT),
        ("DELETE", CHEMIN_EXPORT),
    ] {
        let (status, _) = envoyer(&app, methode, uri, None, None).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{methode} {uri}");
    }

    // 3. Aucune route de modification ou suppression d'une entrée.
    let (status, _) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_AUDIT}/{}", Uuid::now_v7()),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn journal_d_audit_filtre_par_tenant_et_permission_et_export_audite() -> anyhow::Result<()> {
    let Contexte {
        admin, state, app, ..
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseJournalAudit2026";

    let tenant_a = creer_tenant(&admin, "audit-a").await?;
    let tenant_b = creer_tenant(&admin, "audit-b").await?;

    let (owner_a, email_owner_a) = creer_utilisateur(&admin, "owner-a", mot_de_passe).await?;
    let membership_owner_a = creer_appartenance(&admin, tenant_a, owner_a, true).await?;
    let (directeur_a, _email_directeur_a) =
        creer_utilisateur(&admin, "directeur-a", mot_de_passe).await?;
    let membership_directeur_a = creer_appartenance(&admin, tenant_a, directeur_a, false).await?;
    attribuer_role_systeme(
        &admin,
        tenant_a,
        membership_directeur_a,
        "DIRECTEUR",
        owner_a,
    )
    .await?;
    let (membre_a, _email_membre_a) = creer_utilisateur(&admin, "membre-a", mot_de_passe).await?;
    let membership_membre_a = creer_appartenance(&admin, tenant_a, membre_a, false).await?;

    let (owner_b, email_owner_b) = creer_utilisateur(&admin, "owner-b", mot_de_passe).await?;
    let membership_owner_b = creer_appartenance(&admin, tenant_b, owner_b, true).await?;

    let bearer_owner_a =
        porteur(&ouvrir_session(&state, owner_a, tenant_a, membership_owner_a).await?);
    let bearer_directeur_a =
        porteur(&ouvrir_session(&state, directeur_a, tenant_a, membership_directeur_a).await?);
    let bearer_membre_a =
        porteur(&ouvrir_session(&state, membre_a, tenant_a, membership_membre_a).await?);
    let bearer_owner_b =
        porteur(&ouvrir_session(&state, owner_b, tenant_b, membership_owner_b).await?);

    // Événement isolé du tenant B (marqueur unique `req_tenant_b_audit`).
    sqlx::query(
        "INSERT INTO audit_events
             (id, tenant_id, actor_user_id, action, resource_type, resource_id, metadata, request_id)
         VALUES ($1, $2, $3, 'iam.role_assigned', 'tenant_membership', $4, $5::jsonb,
                 'req_tenant_b_audit')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(owner_b)
    .bind(membership_owner_b)
    .bind(
        json!({
            "user_id": owner_b,
            "email_masked": "o***@example.rdc",
            "role_code": "DIRECTEUR",
            "role_name": "Directeur",
            "scope": "tenant",
        })
        .to_string(),
    )
    .execute(&admin)
    .await?;

    // Changements d'accès réels dans le tenant A : attribution puis retrait.
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_UTILISATEURS}/{membre_a}/roles"),
        Some(&bearer_owner_a),
        Some(json!({ "role_code": "ENSEIGNANT" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "attribution : {corps:?}");
    let assignment_id = Uuid::parse_str(
        corps.expect("corps attribution")["assignment"]["id"]
            .as_str()
            .expect("id attribution"),
    )?;
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_UTILISATEURS}/{membre_a}/roles/{assignment_id}"),
        Some(&bearer_owner_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "retrait : {corps:?}");

    // 1. Gating de session et de permission (AC2).
    for (uri, jeton, attendu) in [
        (CHEMIN_AUDIT, None, StatusCode::UNAUTHORIZED),
        (CHEMIN_EXPORT, None, StatusCode::UNAUTHORIZED),
        (
            CHEMIN_AUDIT,
            Some(bearer_membre_a.as_str()),
            StatusCode::FORBIDDEN,
        ),
        (
            CHEMIN_EXPORT,
            Some(bearer_membre_a.as_str()),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let (status, corps) = envoyer(&app, "GET", uri, jeton, None).await;
        assert_eq!(status, attendu, "{uri} → {corps:?}");
        if attendu == StatusCode::FORBIDDEN {
            let corps = corps.expect("corps");
            assert_eq!(corps["code"], "FORBIDDEN");
            assert_eq!(corps["message"], MESSAGE_PERMISSION_REFUSEE);
        } else {
            assert_eq!(corps.expect("corps")["code"], "SESSION_INVALID");
        }
    }
    assert_eq!(
        compter_audit(&admin, tenant_a, "audit.exported").await?,
        0,
        "aucun export audité après un refus"
    );

    // 2. Liste complète (propriétaire, `audit.read`) : deux événements, du plus
    // récent au plus ancien, sans fuite du tenant B (AC1, AC2).
    let (status, reponse) = envoyer(&app, "GET", CHEMIN_AUDIT, Some(&bearer_owner_a), None).await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps liste");
    assert_eq!(reponse["pagination"]["page"], 1);
    assert_eq!(reponse["pagination"]["page_size"], 20);
    assert_eq!(reponse["pagination"]["total"], 2);
    assert_eq!(reponse["pagination"]["total_pages"], 1);
    let evenements = reponse["events"].as_array().expect("tableau events");
    assert_eq!(evenements.len(), 2);
    assert!(
        !reponse.to_string().contains("req_tenant_b_audit"),
        "aucun événement d'un autre établissement : {reponse}"
    );

    let retrait = &evenements[0];
    let attribution = &evenements[1];
    assert_eq!(retrait["action"], "iam.role_removed");
    assert_eq!(attribution["action"], "iam.role_assigned");
    for evenement in [attribution, retrait] {
        assert_eq!(evenement["actor_user_id"], owner_a.to_string());
        assert_eq!(evenement["actor_email"], email_owner_a);
        assert_eq!(evenement["resource_type"], "tenant_membership");
        assert_eq!(evenement["resource_id"], membership_membre_a.to_string());
        assert!(
            evenement["request_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty())
        );
        assert!(
            evenement["created_at"]
                .as_str()
                .is_some_and(|date| date.ends_with('Z')),
            "date UTC ISO : {evenement}"
        );
        let metadata = &evenement["metadata"];
        assert_eq!(metadata["user_id"], membre_a.to_string(), "cible");
        assert!(
            metadata["email_masked"]
                .as_str()
                .is_some_and(|email| email.contains("***@example.rdc")),
            "e-mail de la cible masqué : {metadata}"
        );
        assert_eq!(metadata["role_code"], "ENSEIGNANT");
        assert_eq!(metadata["role_name"], "Enseignant", "rôle");
        assert_eq!(metadata["scope"], "tenant", "portée");
        assert_eq!(metadata["scopes"], json!([]));
        assert_eq!(evenement["result"], "success");
    }
    assert_eq!(retrait["metadata"]["removed_by"], owner_a.to_string());

    // Un membre portant DIRECTEUR (permission `audit.read`) peut consulter.
    let (status, reponse) =
        envoyer(&app, "GET", CHEMIN_AUDIT, Some(&bearer_directeur_a), None).await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    assert_eq!(
        reponse.expect("corps")["pagination"]["total"],
        2,
        "DIRECTEUR dispose de audit.read"
    );

    // 3. Isolation multi-tenant dans les deux sens, y compris par filtres.
    let (status, reponse) = envoyer(&app, "GET", CHEMIN_AUDIT, Some(&bearer_owner_b), None).await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps liste B");
    assert_eq!(reponse["pagination"]["total"], 1);
    let evenements_b = reponse["events"].as_array().expect("events B");
    assert_eq!(evenements_b.len(), 1);
    assert_eq!(evenements_b[0]["request_id"], "req_tenant_b_audit");
    assert_eq!(evenements_b[0]["actor_email"], email_owner_b);
    assert!(
        !reponse
            .to_string()
            .contains(&membership_membre_a.to_string())
    );

    for uri in [
        format!("{CHEMIN_AUDIT}?resource_id={membership_owner_b}"),
        format!("{CHEMIN_AUDIT}?actor_user_id={owner_b}"),
        format!("{CHEMIN_AUDIT}?target_user_id={owner_b}"),
    ] {
        let (status, reponse) = envoyer(&app, "GET", &uri, Some(&bearer_owner_a), None).await;
        assert_eq!(status, StatusCode::OK, "{uri} → {reponse:?}");
        let reponse = reponse.expect("corps");
        assert_eq!(reponse["pagination"]["total"], 0, "{uri} : {reponse}");
        assert_eq!(reponse["events"], json!([]), "{uri}");
    }

    // 4. Filtres du tenant A : action, acteur, ressource, cible, période.
    let aujourd_hui: String =
        sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD')")
            .fetch_one(&admin)
            .await?;
    let hier: String = sqlx::query_scalar(
        "SELECT to_char((now() AT TIME ZONE 'UTC') - interval '1 day', 'YYYY-MM-DD')",
    )
    .fetch_one(&admin)
    .await?;
    let cas_filtres: Vec<(String, usize)> = vec![
        (format!("{CHEMIN_AUDIT}?action=iam.role_assigned"), 1),
        (format!("{CHEMIN_AUDIT}?action=iam.role_removed"), 1),
        (
            format!(
                "{CHEMIN_AUDIT}?resource_type=tenant_membership&resource_id={membership_membre_a}"
            ),
            2,
        ),
        (format!("{CHEMIN_AUDIT}?actor_user_id={owner_a}"), 2),
        (format!("{CHEMIN_AUDIT}?target_user_id={membre_a}"), 2),
        (format!("{CHEMIN_AUDIT}?target_user_id={directeur_a}"), 0),
        (
            format!("{CHEMIN_AUDIT}?from={aujourd_hui}&to={aujourd_hui}"),
            2,
        ),
        (format!("{CHEMIN_AUDIT}?to={hier}"), 0),
        (format!("{CHEMIN_AUDIT}?result=success"), 2),
        (format!("{CHEMIN_AUDIT}?result=failure"), 0),
        (format!("{CHEMIN_AUDIT}?result=refused"), 0),
        // 2024 est bissextile : la borne `from` est acceptée sans erreur et
        // inclut les événements créés après cette date.
        (format!("{CHEMIN_AUDIT}?from=2024-02-29"), 2),
        (format!("{CHEMIN_AUDIT}?from=2100-01-01"), 0),
    ];
    for (uri, attendu) in cas_filtres {
        let (status, reponse) = envoyer(&app, "GET", &uri, Some(&bearer_owner_a), None).await;
        assert_eq!(status, StatusCode::OK, "{uri} → {reponse:?}");
        let reponse = reponse.expect("corps");
        assert_eq!(
            reponse["events"].as_array().map(Vec::len),
            Some(attendu),
            "{uri} : {reponse}"
        );
        assert_eq!(reponse["pagination"]["total"], attendu, "{uri}");
    }

    // 5. Validation des paramètres : 422 VALIDATION_ERROR en français.
    let cas_invalides: Vec<(String, &str)> = vec![
        (format!("{CHEMIN_AUDIT}?action=IAM.Role"), "action"),
        (format!("{CHEMIN_AUDIT}?action=iam"), "action"),
        (
            format!("{CHEMIN_AUDIT}?resource_type=tenant-membership"),
            "resource_type",
        ),
        (
            format!("{CHEMIN_AUDIT}?actor_user_id=pas-un-uuid"),
            "actor_user_id",
        ),
        (format!("{CHEMIN_AUDIT}?resource_id=123"), "resource_id"),
        (format!("{CHEMIN_AUDIT}?target_user_id=x"), "target_user_id"),
        (format!("{CHEMIN_AUDIT}?from=2026-02-30"), "from"),
        (format!("{CHEMIN_AUDIT}?to=2025-02-29"), "to"),
        (format!("{CHEMIN_AUDIT}?from=2026-02-31"), "from"),
        (
            format!("{CHEMIN_AUDIT}?from=2100-01-02&to=2100-01-01"),
            "to",
        ),
        (format!("{CHEMIN_AUDIT}?page=0"), "page"),
        (format!("{CHEMIN_AUDIT}?result=ok"), "result"),
        (format!("{CHEMIN_AUDIT}?result=SUCCESS"), "result"),
        (format!("{CHEMIN_AUDIT}?page=abc"), "page"),
        (format!("{CHEMIN_AUDIT}?page_size=0"), "page_size"),
        (format!("{CHEMIN_AUDIT}?page_size=101"), "page_size"),
    ];
    for (uri, cle) in cas_invalides {
        let (status, reponse) = envoyer(&app, "GET", &uri, Some(&bearer_owner_a), None).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{uri} → {reponse:?}"
        );
        let reponse = reponse.expect("corps");
        assert_eq!(reponse["code"], "VALIDATION_ERROR", "{uri}");
        assert_eq!(reponse["message"], MESSAGE_VALIDATION, "{uri}");
        let details = reponse["details"].as_array().expect("details");
        assert!(
            details
                .iter()
                .any(|detail| detail.as_str().is_some_and(|d| d.starts_with(cle))),
            "{uri} : détail attendu pour {cle} : {details:?}"
        );
    }

    // 6. Pagination côté serveur.
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?page=1&page_size=1"),
        Some(&bearer_owner_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["pagination"]["total"], 2);
    assert_eq!(reponse["pagination"]["total_pages"], 2);
    let page_1 = reponse["events"].as_array().expect("events page 1");
    assert_eq!(page_1.len(), 1);
    assert_eq!(page_1[0]["action"], "iam.role_removed");

    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?page=2&page_size=1"),
        Some(&bearer_owner_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["pagination"]["page"], 2);
    let page_2 = reponse["events"].as_array().expect("events page 2");
    assert_eq!(page_2.len(), 1);
    assert_eq!(page_2[0]["action"], "iam.role_assigned");
    assert_ne!(page_1[0]["id"], page_2[0]["id"]);

    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?page=3&page_size=1"),
        Some(&bearer_owner_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["events"], json!([]));
    assert_eq!(reponse["pagination"]["page"], 3);
    assert_eq!(reponse["pagination"]["total"], 2);

    // 7. Export CSV : permissions, filtres, isolation et audit de l'export.
    let (status, _headers, corps) = get_texte(&app, CHEMIN_EXPORT, Some(&bearer_membre_a)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "export sans droit : {corps}");
    let corps: Value = serde_json::from_str(&corps)?;
    assert_eq!(corps["code"], "FORBIDDEN");
    assert_eq!(
        compter_audit(&admin, tenant_a, "audit.exported").await?,
        0,
        "un export refusé n'est pas réalisé"
    );

    let (status, headers, csv) = get_texte(
        &app,
        &format!("{CHEMIN_EXPORT}?action=iam.role_assigned"),
        Some(&bearer_owner_a),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "export : {csv}");
    assert!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|valeur| valeur.to_str().ok())
            .is_some_and(|valeur| valeur.starts_with("text/csv")),
        "content-type CSV : {headers:?}"
    );
    assert!(
        headers
            .get(header::CONTENT_DISPOSITION)
            .and_then(|valeur| valeur.to_str().ok())
            .is_some_and(|valeur| valeur.contains("journal-audit.csv")),
        "content-disposition : {headers:?}"
    );
    assert_eq!(
        headers
            .get(header::CACHE_CONTROL)
            .and_then(|valeur| valeur.to_str().ok()),
        Some("no-store")
    );
    assert!(
        csv.starts_with("\u{FEFF}date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees\n"),
        "en-tête CSV avec BOM : {csv}"
    );
    assert_eq!(
        csv.lines().count(),
        2,
        "en-tête + une ligne filtrée : {csv}"
    );
    assert!(csv.contains("iam.role_assigned"));
    assert!(
        !csv.contains("iam.role_removed"),
        "filtre action respecté : {csv}"
    );
    assert!(csv.contains(&email_owner_a), "acteur dans l'export : {csv}");
    assert!(csv.contains("Enseignant"), "rôle dans l'export : {csv}");
    assert!(csv.contains(&membership_membre_a.to_string()));
    assert!(csv.contains("***@example.rdc"));
    assert!(
        !csv.contains("req_tenant_b_audit"),
        "aucune fuite tenant : {csv}"
    );
    assert!(
        !csv.contains(&email_owner_b),
        "aucune fuite d'un membre d'un autre établissement : {csv}"
    );

    // L'export est audité dans le même tenant : acteur, format, lignes, filtres.
    let ligne_export: (Option<Uuid>, String, String, Option<String>) = sqlx::query_as(
        "SELECT actor_user_id, resource_type, metadata::text, request_id
         FROM audit_events
         WHERE tenant_id = $1 AND action = 'audit.exported'",
    )
    .bind(tenant_a.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(ligne_export.0, Some(owner_a));
    assert_eq!(ligne_export.1, "audit_journal");
    assert!(ligne_export.3.is_some());
    let metadata_export: Value = serde_json::from_str(&ligne_export.2)?;
    assert_eq!(metadata_export["format"], "csv");
    assert_eq!(metadata_export["rows"], 1);
    assert_eq!(metadata_export["filters"]["action"], "iam.role_assigned");

    // L'événement d'export est consultable dans le journal.
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?action=audit.exported"),
        Some(&bearer_owner_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    let exports = reponse["events"].as_array().expect("events export");
    assert_eq!(exports.len(), 1);
    assert_eq!(exports[0]["actor_email"], email_owner_a);
    assert_eq!(exports[0]["resource_type"], "audit_journal");
    assert!(exports[0]["resource_id"].is_null());
    assert_eq!(exports[0]["metadata"]["rows"], 1);

    // Filtre invalide sur l'export : 422, sans nouvelle entrée d'audit.
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_EXPORT}?from=2026-02-30"),
        Some(&bearer_owner_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "VALIDATION_ERROR");
    assert_eq!(compter_audit(&admin, tenant_a, "audit.exported").await?, 1);

    // Export du tenant B : ses seules données, audité dans son tenant.
    let (status, _headers, csv_b) = get_texte(&app, CHEMIN_EXPORT, Some(&bearer_owner_b)).await;
    assert_eq!(status, StatusCode::OK, "export B : {csv_b}");
    assert!(csv_b.contains("req_tenant_b_audit"));
    assert!(!csv_b.contains(&membership_membre_a.to_string()));
    assert_eq!(compter_audit(&admin, tenant_b, "audit.exported").await?, 1);
    assert_eq!(compter_audit(&admin, tenant_a, "audit.exported").await?, 1);

    let (status, reponse) = envoyer(&app, "GET", CHEMIN_AUDIT, Some(&bearer_owner_a), None).await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(
        reponse["pagination"]["total"], 3,
        "deux changements d'accès + un export audité : {reponse}"
    );
    assert!(!reponse.to_string().contains(&email_owner_b));
    assert!(!reponse.to_string().contains("req_tenant_b_audit"));

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn export_plafonne_et_journal_d_audit_append_only_en_base() -> anyhow::Result<()> {
    let Contexte {
        admin,
        app_rw,
        state,
        app,
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseJournalAuditPlafond2026";

    let tenant = creer_tenant(&admin, "audit-plafond").await?;
    let (owner, email_owner) = creer_utilisateur(&admin, "owner-plafond", mot_de_passe).await?;
    let membership = creer_appartenance(&admin, tenant, owner, true).await?;
    let bearer = porteur(&ouvrir_session(&state, owner, tenant, membership).await?);

    // 5 001 événements : au-delà du plafond d'export de 5 000 entrées.
    sqlx::query(
        "INSERT INTO audit_events
             (id, tenant_id, actor_user_id, action, resource_type, resource_id, metadata)
         SELECT gen_random_uuid(), $1, $2, 'iam.role_assigned', 'tenant_membership', NULL,
                '{}'::jsonb
         FROM generate_series(1, 5001)",
    )
    .bind(tenant.as_uuid())
    .bind(owner)
    .execute(&admin)
    .await?;

    // 1. Export refusé proprement : 422 EXPORT_TOO_LARGE, sans export audité.
    let (status, corps) = envoyer(&app, "GET", CHEMIN_EXPORT, Some(&bearer), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
    let corps = corps.expect("corps");
    assert_eq!(corps["code"], "EXPORT_TOO_LARGE");
    assert_eq!(corps["message"], MESSAGE_EXPORT_TROP_VOLUMINEUX);
    assert_eq!(compter_audit(&admin, tenant, "audit.exported").await?, 0);

    // 2. La consultation paginée reste disponible (100 entrées par page).
    let (status, reponse) = envoyer(&app, "GET", CHEMIN_AUDIT, Some(&bearer), None).await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["pagination"]["total"], 5001);
    assert_eq!(reponse["pagination"]["page_size"], 20);
    assert_eq!(reponse["pagination"]["total_pages"], 251);
    assert_eq!(reponse["events"].as_array().map(Vec::len), Some(20));
    assert_eq!(reponse["events"][0]["actor_email"], email_owner);

    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?page_size=100"),
        Some(&bearer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["events"].as_array().map(Vec::len), Some(100));
    assert_eq!(reponse["pagination"]["total_pages"], 51);

    // 3. Append-only en base (FR-AUD-002, AC3) : app_rw ne peut ni modifier ni
    // supprimer une entrée d'audit (SQLSTATE 42501, privilège refusé). Le
    // contexte tenant est posé dans une transaction par requête : PostgreSQL
    // évalue la politique RLS avant le contrôle de privilège et exigerait
    // sinon `app.tenant_id` (42704) au lieu de refuser l'écriture.
    let cible: Uuid = sqlx::query_scalar(
        "SELECT id FROM audit_events WHERE tenant_id = $1 ORDER BY created_at, id LIMIT 1",
    )
    .bind(tenant.as_uuid())
    .fetch_one(&admin)
    .await?;

    let tenant_db = TenantDb::new(app_rw.clone());
    for (libelle, requete) in [
        (
            "UPDATE refusé",
            "UPDATE audit_events SET action = 'iam.role_removed' WHERE id = $1",
        ),
        ("DELETE refusé", "DELETE FROM audit_events WHERE id = $1"),
    ] {
        let mut tx = tenant_db.begin(tenant, None).await?;
        let erreur = sqlx::query(requete)
            .bind(cible)
            .execute(&mut *tx)
            .await
            .expect_err("app_rw ne doit pas pouvoir modifier audit_events");
        assert_eq!(
            code_sqlstate(&erreur).as_deref(),
            Some("42501"),
            "{libelle} : {erreur}"
        );
        tx.rollback().await?;
    }

    // L'entrée est intacte.
    let action_restante: String =
        sqlx::query_scalar("SELECT action FROM audit_events WHERE id = $1")
            .bind(cible)
            .fetch_one(&admin)
            .await?;
    assert_eq!(action_restante, "iam.role_assigned");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn journal_d_audit_complet_masque_indexe_et_append_only_renforce() -> anyhow::Result<()> {
    let Contexte {
        admin,
        app_rw: _,
        state,
        app,
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseJournalAuditComplet2026";

    let tenant = creer_tenant(&admin, "audit-complet").await?;
    let (owner, email_owner) = creer_utilisateur(&admin, "owner-complet", mot_de_passe).await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    let bearer = porteur(&ouvrir_session(&state, owner, tenant, membership_owner).await?);
    let (cible, _email_cible) = creer_utilisateur(&admin, "cible-complet", mot_de_passe).await?;
    creer_appartenance(&admin, tenant, cible, false).await?;

    // 1. Requête HTTP réelle portant IP cliente, agent utilisateur et
    // request_id : l'entrée d'audit doit porter la traçabilité complète et les
    // valeurs avant/après de la transition.
    let requete_id = "req-us-18-01-audit-complet";
    let uri = format!("{CHEMIN_UTILISATEURS}/{cible}/deactivate");
    let builder = Request::builder()
        .method("POST")
        .uri(&uri)
        .header(header::AUTHORIZATION, &bearer)
        .header("x-forwarded-for", "203.0.113.25")
        .header(
            header::USER_AGENT,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like \
             Gecko) Chrome/120.0.0.0 Safari/537.36",
        )
        .header("x-request-id", requete_id)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("requête de test valide");
    let reponse = app
        .clone()
        .oneshot(builder)
        .await
        .expect("réponse à la désactivation");
    let (status, _headers, texte) = lire_texte(reponse).await;
    assert_eq!(status, StatusCode::OK, "{texte}");

    // 2. L'API de lecture expose acteur, tenant implicite (borné), action,
    // ressource, avant/après, horodatage, IP, appareil et request_id.
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?action=iam.user_deactivated"),
        Some(&bearer),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    let evenements = reponse["events"].as_array().expect("tableau events");
    assert_eq!(evenements.len(), 1, "{reponse}");
    let evenement = &evenements[0];
    assert_eq!(evenement["result"], "success");
    assert_eq!(evenement["actor_user_id"], owner.to_string());
    assert_eq!(evenement["actor_email"], email_owner);
    assert_eq!(evenement["action"], "iam.user_deactivated");
    assert_eq!(evenement["resource_type"], "tenant_membership");
    assert_eq!(evenement["request_id"], requete_id);
    assert_eq!(evenement["ip_address"], "203.0.113.25");
    assert_eq!(evenement["device"], "Chrome · Windows");
    assert_eq!(evenement["before_data"]["status"], "active");
    assert_eq!(evenement["after_data"]["status"], "suspended");
    assert!(
        evenement["created_at"]
            .as_str()
            .is_some_and(|date| date.ends_with('Z') && date.len() == 20),
        "{evenement}"
    );
    assert!(
        evenement["metadata"]["email_masked"]
            .as_str()
            .is_some_and(|email| email.contains("***@")),
        "{evenement}"
    );

    // 3. Masquage à l'écriture : secrets, jeton, e-mail et téléphone sont
    // masqués dans metadata, avant et après ; les champs utiles restent lisibles.
    let mut tx = state
        .tenant_db
        .begin(tenant, Some(UserId::from_uuid(owner)))
        .await?;
    // Jeton assemblé à l'exécution pour que la détection de secrets du dépôt
    // ne prenne pas cette valeur de test pour un vrai jeton.
    let jeton_jwt = [
        "eyJhbGciOiJIUzI1NiJ9",
        "eyJzdWIiOiIxMjM0NTY3ODkwIn0",
        "signature",
    ]
    .join(".");
    let metadata_brute = json!({
        "password": "Secret!2026",
        "refresh_token": jeton_jwt,
        "email": "cible@ecole.rdc",
        "telephone": "+243 810 123 456",
        "note": "lisible",
    });
    let avant_brut = json!({
        "password": "Ancien!2026",
        "status": "active",
    });
    let apres_brut = json!({
        "mot_de_passe": "Nouveau!2026",
        "token": "abc",
        "status": "suspended",
    });
    let contexte_masquage = RequestContext {
        request_id: "req-masquage-us-18-01".to_string(),
        trace_id: "b".repeat(32),
        ip: Some("198.51.100.9".to_string()),
        appareil: Some("Chrome · Windows".to_string()),
    };
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        tenant.as_uuid(),
        Some(owner),
        &contexte_masquage,
    );
    crate::journal_audit::ecrire_evenement(
        &mut tx,
        &contexte_audit,
        crate::journal_audit::EntreeAudit {
            action: crate::audit_matrice::ACTION_USER_DEACTIVATED,
            ressource_type: "user",
            ressource_id: Some(cible),
            avant: Some(&avant_brut),
            apres: Some(&apres_brut),
            metadata: &metadata_brute,
        },
    )
    .await?;
    tx.commit().await?;

    let (metadata_texte, avant_texte, apres_texte, ip, device): (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT metadata::text, before_data::text, after_data::text,
                host(ip_address), device
         FROM audit_events
         WHERE tenant_id = $1 AND request_id = 'req-masquage-us-18-01'",
    )
    .bind(tenant.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert!(!metadata_texte.contains("Secret!2026"), "{metadata_texte}");
    assert!(
        !metadata_texte.contains("cible@ecole.rdc"),
        "{metadata_texte}"
    );
    assert!(!metadata_texte.contains("810 123 456"), "{metadata_texte}");
    assert!(!metadata_texte.contains("eyJhbGci"), "{metadata_texte}");
    assert!(metadata_texte.contains("[masqué]"), "{metadata_texte}");
    assert!(
        metadata_texte.contains("c***@ecole.rdc"),
        "{metadata_texte}"
    );
    assert!(metadata_texte.contains("lisible"), "{metadata_texte}");
    let avant_texte = avant_texte.expect("before_data");
    assert!(!avant_texte.contains("Ancien!2026"), "{avant_texte}");
    assert!(avant_texte.contains("active"), "{avant_texte}");
    let apres_texte = apres_texte.expect("after_data");
    assert!(!apres_texte.contains("Nouveau!2026"), "{apres_texte}");
    assert!(apres_texte.contains("[masqué]"), "{apres_texte}");
    assert_eq!(ip.as_deref(), Some("198.51.100.9"));
    assert_eq!(device.as_deref(), Some("Chrome · Windows"));

    // 4. Indexation par tenant/date, acteur, ressource, action et request_id.
    for index in [
        "audit_events_tenant_created_idx",
        "audit_events_tenant_action_created_idx",
        "audit_events_actor_idx",
        "audit_events_resource_idx",
        "audit_events_tenant_request_idx",
    ] {
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM pg_indexes
                 WHERE schemaname = 'public'
                   AND tablename = 'audit_events'
                   AND indexname = $1
             )",
        )
        .bind(index)
        .fetch_one(&admin)
        .await?;
        assert!(existe, "index manquant : {index}");
    }

    // 5. Append-only renforcé : même le propriétaire de la table (rôle admin)
    // ne peut ni modifier, ni supprimer, ni tronquer le journal (déclencheurs
    // de la migration 0017, SQLSTATE 42501).
    let cible_entree: Uuid = sqlx::query_scalar(
        "SELECT id FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.user_deactivated'
         ORDER BY created_at, id
         LIMIT 1",
    )
    .bind(tenant.as_uuid())
    .fetch_one(&admin)
    .await?;
    for (libelle, requete) in [
        (
            "UPDATE admin refusé",
            "UPDATE audit_events SET action = 'iam.role_removed' WHERE id = $1",
        ),
        (
            "DELETE admin refusé",
            "DELETE FROM audit_events WHERE id = $1",
        ),
    ] {
        let erreur = sqlx::query(requete)
            .bind(cible_entree)
            .execute(&admin)
            .await
            .expect_err("le journal d'audit ne doit jamais pouvoir être altéré");
        assert_eq!(
            code_sqlstate(&erreur).as_deref(),
            Some("42501"),
            "{libelle} : {erreur}"
        );
    }
    let erreur_truncate = sqlx::query("TRUNCATE audit_events")
        .execute(&admin)
        .await
        .expect_err("TRUNCATE sur audit_events doit être refusé");
    assert_eq!(
        code_sqlstate(&erreur_truncate).as_deref(),
        Some("42501"),
        "TRUNCATE admin refusé : {erreur_truncate}"
    );

    let (action_restante, avant_restant, apres_restant): (String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT action, before_data::text, after_data::text
             FROM audit_events WHERE id = $1",
        )
        .bind(cible_entree)
        .fetch_one(&admin)
        .await?;
    assert_eq!(action_restante, "iam.user_deactivated");
    assert!(avant_restant.is_some_and(|texte| texte.contains("active")));
    assert!(apres_restant.is_some_and(|texte| texte.contains("suspended")));

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn filtres_resultat_detail_avant_apres_et_export_enrichi() -> anyhow::Result<()> {
    let Contexte {
        admin, state, app, ..
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseJournalAuditResultat2026";

    let tenant_a = creer_tenant(&admin, "audit-resultat-a").await?;
    let tenant_b = creer_tenant(&admin, "audit-resultat-b").await?;
    let (owner_a, email_owner_a) =
        creer_utilisateur(&admin, "owner-resultat-a", mot_de_passe).await?;
    let membership_a = creer_appartenance(&admin, tenant_a, owner_a, true).await?;
    let (owner_b, _email_owner_b) =
        creer_utilisateur(&admin, "owner-resultat-b", mot_de_passe).await?;
    let membership_b = creer_appartenance(&admin, tenant_b, owner_b, true).await?;
    let bearer_a = porteur(&ouvrir_session(&state, owner_a, tenant_a, membership_a).await?);
    let bearer_b = porteur(&ouvrir_session(&state, owner_b, tenant_b, membership_b).await?);

    // Événements du tenant A : un succès avec avant/après, IP et appareil, un
    // échec et un refus ; plus un échec isolé dans le tenant B.
    let evenements_a = [
        (
            "iam.role_assigned",
            "tenant_membership",
            Some(json!({ "status": "active" }).to_string()),
            Some(json!({ "status": "assigned" }).to_string()),
            "req_resultat_succes",
            Some("203.0.113.10"),
            Some("Chrome · Windows"),
        ),
        (
            "iam.login_failed",
            "user",
            None,
            None,
            "req_resultat_echec",
            Some("203.0.113.11"),
            Some("Firefox · Linux"),
        ),
        (
            "iam.privilege_escalation_refused",
            "tenant_membership",
            None,
            None,
            "req_resultat_refus",
            Some("203.0.113.12"),
            Some("Safari · macOS"),
        ),
    ];
    for (action, resource_type, avant, apres, requete_id, ip, device) in evenements_a {
        sqlx::query(
            "INSERT INTO audit_events
                 (id, tenant_id, actor_user_id, action, resource_type, resource_id,
                  before_data, after_data, metadata, request_id, ip_address, device)
             VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb, $8::jsonb, '{}'::jsonb, $9, $10::inet, $11)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_a.as_uuid())
        .bind(owner_a)
        .bind(action)
        .bind(resource_type)
        .bind(membership_a)
        .bind(avant)
        .bind(apres)
        .bind(requete_id)
        .bind(ip)
        .bind(device)
        .execute(&admin)
        .await?;
    }
    sqlx::query(
        "INSERT INTO audit_events
             (id, tenant_id, actor_user_id, action, resource_type, metadata, request_id)
         VALUES ($1, $2, $3, 'iam.login_failed', 'user', '{}'::jsonb, 'req_resultat_tenant_b')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(owner_b)
    .execute(&admin)
    .await?;

    // 1. Liste filtrée par résultat : chaque résultat ne renvoie que ses
    // événements du tenant courant, avec le champ `result` calculé.
    for (resultat, action_attendue, requete_attendue) in [
        ("success", "iam.role_assigned", "req_resultat_succes"),
        ("failure", "iam.login_failed", "req_resultat_echec"),
        (
            "refused",
            "iam.privilege_escalation_refused",
            "req_resultat_refus",
        ),
    ] {
        let (status, reponse) = envoyer(
            &app,
            "GET",
            &format!("{CHEMIN_AUDIT}?result={resultat}"),
            Some(&bearer_a),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{resultat} → {reponse:?}");
        let reponse = reponse.expect("corps");
        let evenements = reponse["events"].as_array().expect("events");
        assert_eq!(evenements.len(), 1, "{resultat} : {reponse}");
        assert_eq!(reponse["pagination"]["total"], 1, "{resultat}");
        assert_eq!(evenements[0]["result"], resultat);
        assert_eq!(evenements[0]["action"], action_attendue);
        assert_eq!(evenements[0]["request_id"], requete_attendue);
        assert!(
            !reponse.to_string().contains("req_resultat_tenant_b"),
            "aucun échec d'un autre établissement : {reponse}"
        );
    }

    // Le tenant B ne voit que son propre échec.
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?result=failure"),
        Some(&bearer_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["pagination"]["total"], 1);
    assert_eq!(reponse["events"][0]["request_id"], "req_resultat_tenant_b");

    // 2. Le détail expose les valeurs avant/après et la traçabilité complète.
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!(
            "{CHEMIN_AUDIT}?result=success&actor_user_id={owner_a}&resource_type=tenant_membership"
        ),
        Some(&bearer_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["pagination"]["total"], 1);
    let detail = &reponse["events"][0];
    assert_eq!(detail["before_data"], json!({ "status": "active" }));
    assert_eq!(detail["after_data"], json!({ "status": "assigned" }));
    assert_eq!(detail["ip_address"], "203.0.113.10");
    assert_eq!(detail["device"], "Chrome · Windows");
    assert_eq!(detail["actor_email"], email_owner_a);
    assert_eq!(detail["result"], "success");

    // Filtre résultat combiné à la période.
    let aujourd_hui: String =
        sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD')")
            .fetch_one(&admin)
            .await?;
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_AUDIT}?result=failure&from={aujourd_hui}&to={aujourd_hui}"),
        Some(&bearer_a),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["pagination"]["total"], 1);

    // 3. Validation : résultat inconnu refusé en 422 sans export audité.
    for uri in [
        format!("{CHEMIN_AUDIT}?result=ok"),
        format!("{CHEMIN_EXPORT}?result=SUCCESS"),
    ] {
        let (status, reponse) = envoyer(&app, "GET", &uri, Some(&bearer_a), None).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{uri} → {reponse:?}"
        );
        let details = reponse.expect("corps")["details"].clone();
        assert!(
            details.as_array().is_some_and(|details| details
                .iter()
                .any(|d| d.as_str().is_some_and(|d| d.starts_with("result")))),
            "{uri} : {details:?}"
        );
    }
    assert_eq!(compter_audit(&admin, tenant_a, "audit.exported").await?, 0);

    // 4. Export CSV enrichi : résultat, IP, appareil, avant/après, filtres,
    // isolation et audit de l'export.
    let (status, headers, csv) = get_texte(
        &app,
        &format!("{CHEMIN_EXPORT}?result=success"),
        Some(&bearer_a),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "export : {csv}");
    assert!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|valeur| valeur.to_str().ok())
            .is_some_and(|valeur| valeur.starts_with("text/csv")),
        "content-type CSV : {headers:?}"
    );
    assert!(
        csv.starts_with("\u{FEFF}date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees\n"),
        "en-tête CSV enrichi : {csv}"
    );
    assert_eq!(
        csv.lines().count(),
        2,
        "en-tête + une ligne filtrée : {csv}"
    );
    assert!(csv.contains("iam.role_assigned"), "{csv}");
    assert!(csv.contains(",success,"), "{csv}");
    assert!(csv.contains("203.0.113.10"), "{csv}");
    assert!(csv.contains("Chrome · Windows"), "{csv}");
    assert!(csv.contains("\"\"status\"\":\"\"active\"\""), "{csv}");
    assert!(csv.contains("\"\"status\"\":\"\"assigned\"\""), "{csv}");
    assert_eq!(compter_audit(&admin, tenant_a, "audit.exported").await?, 1);

    let ligne_export: String = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events
         WHERE tenant_id = $1 AND action = 'audit.exported'",
    )
    .bind(tenant_a.as_uuid())
    .fetch_one(&admin)
    .await?;
    let metadata_export: Value = serde_json::from_str(&ligne_export)?;
    assert_eq!(metadata_export["filters"]["result"], "success");
    assert_eq!(metadata_export["rows"], 1);

    // Le même export en classeur : mêmes lignes, mêmes filtres, vraie date.
    let classeur = |uri: String| {
        let requete = Request::builder()
            .uri(uri)
            .header(header::AUTHORIZATION, &bearer_a)
            .body(Body::empty())
            .expect("requête de test valide");
        async { app.clone().oneshot(requete).await.expect("réponse") }
    };
    let reponse = classeur(format!(
        "{CHEMIN_EXPORT}?result=success&format=xlsx&action=iam.role_assigned&from=2026-01-31"
    ))
    .await;
    assert_eq!(reponse.status(), StatusCode::OK);
    assert_eq!(
        reponse.headers()[header::CONTENT_TYPE],
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert_eq!(
        reponse.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=\"journal-audit.xlsx\""
    );
    let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX).await?;
    let feuilles = crate::banc::feuilles_du_classeur(&octets);
    let (nom, lignes) = &feuilles[0];
    assert_eq!(nom, "Journal d'audit");
    assert!(lignes[0][0].ends_with("· Journal d'audit"), "{lignes:?}");
    // Des mots et des dates d'ici : le classeur se lit sans connaître les codes.
    assert!(
        lignes[1][0].ends_with(
            " · Du : 31/01/2026 · Action : Rôle attribué à un membre · Résultat : Succès"
        ),
        "{lignes:?}"
    );
    assert_eq!(
        lignes[2][..4],
        ["Date et heure", "Acteur", "Action", "Résultat"]
    );
    assert_eq!(lignes.len(), 4, "une seule entrée : {lignes:?}");
    assert_eq!(lignes[3][2..4], ["Rôle attribué à un membre", "Succès"]);
    assert_eq!(lignes[3][9..11], ["203.0.113.10", "Chrome · Windows"]);
    assert!(
        lignes[3][0]
            .parse::<f64>()
            .is_ok_and(|jour| jour > 46_000.0),
        "une vraie date : {lignes:?}"
    );
    let formats: Vec<String> = sqlx::query_scalar(
        "SELECT metadata ->> 'format' FROM audit_events
         WHERE tenant_id = $1 AND action = 'audit.exported' ORDER BY created_at",
    )
    .bind(tenant_a.as_uuid())
    .fetch_all(&admin)
    .await?;
    assert_eq!(formats, ["csv", "xlsx"]);
    let reponse = classeur(format!("{CHEMIN_EXPORT}?format=ods")).await;
    assert_eq!(reponse.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // L'export filtré sur un autre résultat ne fuit pas l'échec du tenant B.
    let (status, _headers, csv_echec) = get_texte(
        &app,
        &format!("{CHEMIN_EXPORT}?result=failure"),
        Some(&bearer_a),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{csv_echec}");
    assert!(csv_echec.contains("req_resultat_echec"), "{csv_echec}");
    assert!(
        !csv_echec.contains("req_resultat_tenant_b"),
        "aucune fuite inter-tenant : {csv_echec}"
    );

    Ok(())
}

/// Minuit et demie à Kinshasa, c'est encore la veille à Greenwich : le filtre suit la date
/// que l'écran affiche, pas celle de la base.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_filtres_de_date_du_journal_suivent_le_fuseau_de_l_ecole() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    sqlx::query("UPDATE tenants SET timezone = 'Africa/Kinshasa' WHERE id = $1")
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("fuseau");
    for (requete, instant) in [
        ("req_minuit_passe", "2026-03-09T23:30:00Z"),
        ("req_dernier_soir", "2026-03-10T22:30:00Z"),
        ("req_lendemain", "2026-03-10T23:30:00Z"),
    ] {
        sqlx::query(
            "INSERT INTO audit_events
                 (id, tenant_id, action, resource_type, request_id, created_at)
             VALUES ($1, $2, 'iam.role_assigned', 'tenant_membership', $3, $4::timestamptz)",
        )
        .bind(Uuid::now_v7())
        .bind(banc.tenant)
        .bind(requete)
        .bind(instant)
        .execute(&banc.admin)
        .await
        .expect("événement");
    }
    let (statut, corps) = banc
        .appeler(
            "GET",
            &format!("{CHEMIN_AUDIT}?from=2026-03-10&to=2026-03-10"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let vus: Vec<&str> = corps["events"]
        .as_array()
        .expect("événements")
        .iter()
        .filter_map(|evenement| evenement["request_id"].as_str())
        .collect();
    assert_eq!(vus, ["req_dernier_soir", "req_minuit_passe"]);
    assert_eq!(corps["pagination"]["total"], 2);
}
