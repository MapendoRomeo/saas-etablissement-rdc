//! Tests d'intégration de l'attribution et du retrait des rôles (US-03-06,
//! FR-IAM-003, FR-IAM-007, FR-IAM-009, BR-IAM-04, BR-IAM-06, BR-IAM-07,
//! UX-IAM-06).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre :
//! - gating des endpoints de rôles et de niveaux d'enseignement : session
//!   exigée (401), `role.read` / `role.create` / `role.update` /
//!   `role.delete` / `role.assign` / `user.read` / `tenant.settings.*`
//!   vérifiés (403 FORBIDDEN pour un membre sans droit) ;
//! - attribution d'un rôle système ou d'un rôle personnalisé actif dans un
//!   périmètre, avec auteur (`assigned_by`) et date (`assigned_at`) enregistrés
//!   et audit `iam.role_assigned` (`resource_type = tenant_membership`) ;
//! - retrait effectif immédiatement : le même jeton de session perd l'accès
//!   dès le retrait (droits relus en base à chaque requête), audit
//!   `iam.role_removed` ; retrait d'une attribution inconnue ou d'un autre
//!   tenant → 404 générique ;
//! - règles d'attribution : rôle inconnu, inactif, réservé SaaS, cible inactive
//!   ou d'un autre établissement, doublon (`409 ROLE_ALREADY_ASSIGNED`), portée
//!   d'attribution couverte par la portée du rôle personnalisé ;
//! - rôle système secondaire-only refusé `422 ROLE_NOT_APPLICABLE` sans niveau
//!   `secondaire` activé, accepté après `PUT /api/v1/tenant/education-levels`,
//!   et retrait du niveau `secondaire` bloqué (`409 EDUCATION_LEVEL_IN_USE`)
//!   tant qu'un tel rôle est attribué ;
//! - niveaux d'enseignement : liste triée, validation, idempotence sans audit,
//!   audit `tenant.education_levels_updated` ;
//! - anti-escalade à l'attribution (permissions manquantes ou portée dépassée)
//!   et à l'invitation (`403 PRIVILEGE_ESCALATION` générique, audité
//!   `iam.privilege_escalation_refused`), attribution autorisée dans les droits
//!   détenus ;
//! - identité confirmée pour donner un rôle sensible, et pour lui seul ;
//! - droits accordés et retirés rôle par rôle, chacun dans sa portée ;
//! - invitation : rôle validé à la création (inconnu, désactivé, secondaire) et
//!   attribution créée à l'acceptation (`role_assigned: true`, auteur =
//!   inviteur ; ignorée si le rôle n'est plus applicable ou attribué).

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

use crate::banc::{Banc, Compte};
use crate::mail::{TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::session::JetonsSession;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";
const CHEMIN_UTILISATEURS: &str = "/api/v1/users";
const CHEMIN_ROLES_SYSTEME: &str = "/api/v1/roles";
const CHEMIN_PERMISSIONS: &str = "/api/v1/permissions";
const CHEMIN_ROLES_PERSONNALISES: &str = "/api/v1/roles/custom";
const CHEMIN_NIVEAUX: &str = "/api/v1/tenant/education-levels";
const CHEMIN_INVITATIONS: &str = "/api/v1/invitations";
const CHEMIN_ACTIVATION: &str = "/api/v1/invitations/accept";

const MESSAGE_ROLES_REFUSES: &str =
    "Vous n'avez pas la permission requise pour gérer les rôles de cet établissement.";
const MESSAGE_UTILISATEURS_REFUSES: &str =
    "Vous n'avez pas la permission requise pour gérer les utilisateurs de cet établissement.";
const MESSAGE_PARAMETRES_REFUSES: &str =
    "Vous n'avez pas la permission requise pour gérer les paramètres de cet établissement.";
const MESSAGE_ESCALADE: &str =
    "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.";

struct Contexte {
    admin: sqlx::PgPool,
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
    let mailer: Arc<dyn TransportEmail> = capture.clone();
    let state = AppState {
        tenant_db: TenantDb::new(app_pool),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer,
        auth: AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    let app = crate::build_app(state.clone());
    Ok(Contexte { admin, state, app })
}

async fn lire_reponse(reponse: Response) -> (StatusCode, Option<Value>) {
    let status = reponse.status();
    let bytes = axum::body::to_bytes(reponse.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    if bytes.is_empty() {
        return (status, None);
    }
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, Some(json))
}

/// Jeton d'une identité que le porteur de ce jeton d'accès vient de confirmer ;
/// `None` si le jeton d'accès n'est pas valide.
pub(crate) fn confirmation(jeton: &str) -> Option<String> {
    let auth = AuthConfig::pour_tests();
    let maintenant = crate::session::maintenant_unix();
    let acces = jeton.strip_prefix("Bearer ").unwrap_or(jeton);
    let session = iam::verify_access_token(auth.secret(), acces, maintenant).ok()?;
    Some(iam::sign_step_up_token(
        auth.secret(),
        &iam::StepUpClaims {
            sub: session.sub,
            sid: session.sid,
            tenant_id: session.tenant_id,
            par_code: false,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 300,
        },
    ))
}

/// Envoie la requête avec une identité confirmée ; le refus sans confirmation a
/// ses propres tests.
async fn envoyer(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Option<Value>) {
    let corps = crate::test_support::avec_version_lue(app, methode, uri, jeton, corps).await;
    let mut builder = Request::builder().method(methode).uri(uri);
    if let Some(jeton) = jeton {
        // Le porteur est déjà préfixé `Bearer ` (voir `porteur`).
        builder = builder.header(header::AUTHORIZATION, jeton);
        if let Some(confirmation) = confirmation(jeton) {
            builder = builder.header("X-Step-Up-Token", confirmation);
        }
    }
    let body = match corps {
        Some(valeur) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(valeur.to_string())
        }
        None => Body::empty(),
    };
    let requete = builder.body(body).expect("requête de test valide");
    let reponse = app.clone().oneshot(requete).await.expect("réponse");
    lire_reponse(reponse).await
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

/// Ouvre une session directement en base (`session::creer_session`) : les
/// propriétaires sont soumis à l'enrôlement MFA au login (US-02-08).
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
        None,
        Some("test"),
    )
    .await
    .map_err(|_| anyhow::anyhow!("création de session refusée pour {user_id}"))
}

fn porteur(jetons: &JetonsSession) -> String {
    format!("Bearer {}", jetons.access_token)
}

async fn creer_role(
    app: &axum::Router,
    jeton: &str,
    code: &str,
    permissions: &[&str],
    scopes: Value,
) -> anyhow::Result<Uuid> {
    let (status, corps) = envoyer(
        app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(jeton),
        Some(json!({
            "code": code,
            "name": format!("Rôle {code}"),
            "description": "Rôle de test US-03-06.",
            "permissions": permissions,
            "scopes": scopes,
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "création du rôle {code} : {corps:?}"
    );
    let id = corps.expect("corps création rôle")["role"]["id"]
        .as_str()
        .expect("id rôle")
        .to_string();
    Ok(Uuid::parse_str(&id)?)
}

async fn attribuer(
    app: &axum::Router,
    jeton: &str,
    user_id: Uuid,
    corps: Value,
) -> (StatusCode, Option<Value>) {
    envoyer(
        app,
        "POST",
        &format!("{CHEMIN_UTILISATEURS}/{user_id}/roles"),
        Some(jeton),
        Some(corps),
    )
    .await
}

/// Lignes d'audit `(actor_user_id, resource_type, metadata)` pour une action
/// et une ressource (`None` = `resource_id IS NULL`).
async fn audits(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    action: &str,
    resource_id: Option<Uuid>,
) -> anyhow::Result<Vec<(Option<Uuid>, String, String)>> {
    let lignes = match resource_id {
        Some(id) => {
            sqlx::query_as(
                "SELECT actor_user_id, resource_type, metadata::text
                 FROM audit_events
                 WHERE tenant_id = $1 AND action = $2 AND resource_id = $3
                 ORDER BY created_at, id",
            )
            .bind(tenant.as_uuid())
            .bind(action)
            .bind(id)
            .fetch_all(admin)
            .await?
        }
        None => {
            sqlx::query_as(
                "SELECT actor_user_id, resource_type, metadata::text
                 FROM audit_events
                 WHERE tenant_id = $1 AND action = $2 AND resource_id IS NULL
                 ORDER BY created_at, id",
            )
            .bind(tenant.as_uuid())
            .bind(action)
            .fetch_all(admin)
            .await?
        }
    };
    Ok(lignes)
}

fn metadata_json(texte: &str) -> Value {
    serde_json::from_str(texte).expect("métadonnées JSON valides")
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn attribution_et_retrait_de_role_effectifs_immediatement_et_audites() -> anyhow::Result<()> {
    let Contexte {
        admin, state, app, ..
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseAttribution2026";
    let tenant = creer_tenant(&admin, "attrib").await?;
    let (owner, _email_owner) = creer_utilisateur(&admin, "owner-attrib", mot_de_passe).await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    let (membre, _email_membre) = creer_utilisateur(&admin, "membre-attrib", mot_de_passe).await?;
    let membership_membre = creer_appartenance(&admin, tenant, membre, false).await?;
    let session_owner = ouvrir_session(&state, owner, tenant, membership_owner).await?;
    let session_membre = ouvrir_session(&state, membre, tenant, membership_membre).await?;
    let bearer_owner = porteur(&session_owner);
    let bearer_membre = porteur(&session_membre);

    // 1. Sans session : 401 générique.
    let chemin_roles_membre = format!("{CHEMIN_UTILISATEURS}/{membre}/roles");
    let chemin_retrait = format!("{CHEMIN_UTILISATEURS}/{membre}/roles/{}", Uuid::now_v7());
    for (methode, uri, corps) in [
        ("GET", chemin_roles_membre.as_str(), None),
        (
            "POST",
            chemin_roles_membre.as_str(),
            Some(json!({ "role_code": "ENSEIGNANT" })),
        ),
        ("DELETE", chemin_retrait.as_str(), None),
        ("GET", CHEMIN_NIVEAUX, None),
    ] {
        let (status, reponse) = envoyer(&app, methode, uri, None, corps).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{methode} {uri} → {reponse:?}"
        );
        assert_eq!(
            reponse.expect("corps")["code"],
            "SESSION_INVALID",
            "{methode} {uri}"
        );
    }

    // 2. Fiche des rôles du membre : vide avant toute attribution.
    let (status, corps) =
        envoyer(&app, "GET", &chemin_roles_membre, Some(&bearer_owner), None).await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let corps = corps.expect("corps");
    assert_eq!(corps["user_id"], membre.to_string());
    assert_eq!(corps["membership_id"], membership_membre.to_string());
    assert_eq!(corps["is_owner"], false);
    assert_eq!(corps["roles"], json!([]));

    // 3. Avant attribution, le membre n'a aucun droit (user.read refusé).
    let (status, corps) =
        envoyer(&app, "GET", CHEMIN_UTILISATEURS, Some(&bearer_membre), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{corps:?}");
    assert_eq!(corps.expect("corps")["code"], "FORBIDDEN");

    // 4. Attribution d'un rôle système : rôle, portée, auteur et date.
    let (status, corps) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({ "role_code": "ENSEIGNANT" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "attribution ENSEIGNANT : {corps:?}"
    );
    let creation = corps.expect("corps attribution");
    let attribution = &creation["assignment"];
    let assignment_enseignant =
        Uuid::parse_str(attribution["id"].as_str().expect("id attribution"))?;
    assert_eq!(attribution["kind"], "system");
    assert_eq!(attribution["role_code"], "ENSEIGNANT");
    assert_eq!(attribution["role_name"], "Enseignant");
    assert!(attribution["custom_role_id"].is_null());
    assert_eq!(attribution["secondary_only"], false);
    assert_eq!(attribution["active"], true);
    assert_eq!(attribution["scope"], "tenant");
    assert_eq!(attribution["scopes"], json!([]));
    assert_eq!(attribution["assigned_by"], owner.to_string());
    let assigned_at = attribution["assigned_at"].as_str().expect("assigned_at");
    assert!(
        assigned_at.ends_with('Z'),
        "date ISO-8601 UTC : {assigned_at}"
    );
    let permissions = attribution["permissions"]
        .as_array()
        .expect("permissions de l'attribution");
    assert_eq!(permissions.len(), 16, "16 permissions pour ENSEIGNANT");
    assert!(permissions.contains(&json!("student.read")));
    assert!(permissions.contains(&json!("grade.create")));

    let lignes = audits(&admin, tenant, "iam.role_assigned", Some(membership_membre)).await?;
    assert_eq!(lignes.len(), 1, "une entrée d'audit d'attribution");
    let (acteur, resource_type, texte) = &lignes[0];
    assert_eq!(*acteur, Some(owner));
    assert_eq!(resource_type, "tenant_membership");
    let metadata = metadata_json(texte);
    assert_eq!(metadata["assignment_id"], assignment_enseignant.to_string());
    assert_eq!(metadata["user_id"], membre.to_string());
    assert_eq!(metadata["role_kind"], "system");
    assert_eq!(metadata["role_code"], "ENSEIGNANT");
    assert_eq!(metadata["role_name"], "Enseignant");
    assert!(metadata["custom_role_id"].is_null());
    assert_eq!(metadata["scope"], "tenant");
    assert_eq!(metadata["scopes"], json!([]));
    assert_eq!(metadata["assigned_by"], owner.to_string());
    assert_eq!(metadata["self"], false);
    assert!(
        metadata["email_masked"]
            .as_str()
            .is_some_and(|email| email.contains("***@")),
        "e-mail masqué attendu : {metadata}"
    );

    // 5. Même rôle à nouveau : 409 ROLE_ALREADY_ASSIGNED.
    let (status, corps) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({ "role_code": "ENSEIGNANT" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{corps:?}");
    assert_eq!(corps.expect("corps")["code"], "ROLE_ALREADY_ASSIGNED");

    // 6. Rôle personnalisé avec `user.read` : droit effectif immédiat.
    let role_lecteur =
        creer_role(&app, &bearer_owner, "LECTEUR", &["user.read"], json!([])).await?;
    let (status, corps) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({ "custom_role_id": role_lecteur.to_string() }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "attribution LECTEUR : {corps:?}"
    );
    let creation = corps.expect("corps attribution");
    let attribution = &creation["assignment"];
    let assignment_lecteur = Uuid::parse_str(attribution["id"].as_str().expect("id attribution"))?;
    assert_eq!(attribution["kind"], "custom");
    assert_eq!(attribution["role_code"], "LECTEUR");
    assert_eq!(attribution["custom_role_id"], role_lecteur.to_string());
    assert_eq!(attribution["scope"], "tenant");
    assert_eq!(attribution["scopes"], json!([]));
    assert_eq!(attribution["permissions"], json!(["user.read"]));
    assert_eq!(attribution["assigned_by"], owner.to_string());

    let (status, corps) =
        envoyer(&app, "GET", CHEMIN_UTILISATEURS, Some(&bearer_membre), None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "le membre détient user.read après attribution : {corps:?}"
    );

    let (status, corps) =
        envoyer(&app, "GET", &chemin_roles_membre, Some(&bearer_owner), None).await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let corps = corps.expect("corps");
    let roles = &corps["roles"];
    let roles = roles.as_array().expect("tableau roles");
    assert_eq!(roles.len(), 2, "deux rôles attribués : {roles:?}");
    let systeme = roles
        .iter()
        .find(|role| role["id"] == assignment_enseignant.to_string())
        .expect("attribution système listée");
    assert_eq!(systeme["kind"], "system");
    assert_eq!(systeme["role_code"], "ENSEIGNANT");
    assert_eq!(systeme["assigned_by"], owner.to_string());
    let personnalise = roles
        .iter()
        .find(|role| role["id"] == assignment_lecteur.to_string())
        .expect("attribution personnalisée listée");
    assert_eq!(personnalise["kind"], "custom");
    assert_eq!(personnalise["role_code"], "LECTEUR");
    assert_eq!(personnalise["custom_role_id"], role_lecteur.to_string());
    assert_eq!(personnalise["scope"], "tenant");

    // 7. Retrait : effectif immédiatement, sans attendre l'expiration du jeton.
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_UTILISATEURS}/{membre}/roles/{assignment_lecteur}"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "retrait : {corps:?}");
    assert!(corps.is_none(), "204 sans corps");

    let (status, corps) =
        envoyer(&app, "GET", CHEMIN_UTILISATEURS, Some(&bearer_membre), None).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "le même jeton perd user.read dès le retrait : {corps:?}"
    );
    assert_eq!(corps.expect("corps")["code"], "FORBIDDEN");

    let lignes = audits(&admin, tenant, "iam.role_removed", Some(membership_membre)).await?;
    assert_eq!(lignes.len(), 1, "une entrée d'audit de retrait");
    let (acteur, resource_type, texte) = &lignes[0];
    assert_eq!(*acteur, Some(owner));
    assert_eq!(resource_type, "tenant_membership");
    let metadata = metadata_json(texte);
    assert_eq!(metadata["assignment_id"], assignment_lecteur.to_string());
    assert_eq!(metadata["user_id"], membre.to_string());
    assert_eq!(metadata["role_kind"], "custom");
    assert_eq!(metadata["role_code"], "LECTEUR");
    assert_eq!(metadata["custom_role_id"], role_lecteur.to_string());
    assert_eq!(metadata["scope"], "tenant");
    assert_eq!(metadata["scopes"], json!([]));
    assert_eq!(metadata["assigned_by"], owner.to_string());
    assert_eq!(metadata["removed_by"], owner.to_string());
    assert_eq!(metadata["self"], false);

    // Retrait rejoué : 404 générique.
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_UTILISATEURS}/{membre}/roles/{assignment_lecteur}"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{corps:?}");
    assert_eq!(corps.expect("corps")["code"], "ASSIGNMENT_NOT_FOUND");

    let (status, corps) =
        envoyer(&app, "GET", &chemin_roles_membre, Some(&bearer_owner), None).await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let corps = corps.expect("corps");
    let roles = &corps["roles"];
    assert_eq!(
        roles.as_array().map(Vec::len),
        Some(1),
        "seul ENSEIGNANT reste attribué : {roles:?}"
    );

    // 8. Auto-attribution et auto-retrait : `self = true` dans l'audit.
    let (status, corps) = attribuer(
        &app,
        &bearer_owner,
        owner,
        json!({ "role_code": "PERSONNEL" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "auto-attribution : {corps:?}");
    let assignment_personnel = Uuid::parse_str(
        corps.expect("corps")["assignment"]["id"]
            .as_str()
            .expect("id attribution"),
    )?;
    let lignes = audits(&admin, tenant, "iam.role_assigned", Some(membership_owner)).await?;
    assert_eq!(lignes.len(), 1);
    let metadata = metadata_json(&lignes[0].2);
    assert_eq!(metadata["role_code"], "PERSONNEL");
    assert_eq!(metadata["self"], true);
    assert_eq!(metadata["assigned_by"], owner.to_string());

    let (status, _) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_UTILISATEURS}/{owner}/roles/{assignment_personnel}"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let lignes = audits(&admin, tenant, "iam.role_removed", Some(membership_owner)).await?;
    assert_eq!(lignes.len(), 1);
    let metadata = metadata_json(&lignes[0].2);
    assert_eq!(metadata["role_code"], "PERSONNEL");
    assert_eq!(metadata["self"], true);
    assert_eq!(metadata["removed_by"], owner.to_string());

    // 9. Isolation : un autre tenant ne voit ni ne modifie ces données.
    let tenant_b = creer_tenant(&admin, "attrib-b").await?;
    let (owner_b, _) = creer_utilisateur(&admin, "owner-attrib-b", mot_de_passe).await?;
    let membership_owner_b = creer_appartenance(&admin, tenant_b, owner_b, true).await?;
    let (membre_b, _) = creer_utilisateur(&admin, "membre-attrib-b", mot_de_passe).await?;
    let _membership_membre_b = creer_appartenance(&admin, tenant_b, membre_b, false).await?;
    let session_owner_b = ouvrir_session(&state, owner_b, tenant_b, membership_owner_b).await?;
    let bearer_owner_b = porteur(&session_owner_b);
    let chemin_retrait_croise =
        format!("{CHEMIN_UTILISATEURS}/{membre}/roles/{assignment_enseignant}");

    for (methode, uri, corps) in [
        ("GET", chemin_roles_membre.as_str(), None),
        (
            "POST",
            chemin_roles_membre.as_str(),
            Some(json!({ "role_code": "ENSEIGNANT" })),
        ),
        ("DELETE", chemin_retrait_croise.as_str(), None),
    ] {
        let (status, reponse) = envoyer(&app, methode, uri, Some(&bearer_owner_b), corps).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "membre d'un autre tenant — {methode} {uri} → {reponse:?}"
        );
        assert_eq!(
            reponse.expect("corps")["code"],
            "USER_NOT_FOUND",
            "{methode} {uri}"
        );
    }
    let chemin_croise = format!("{CHEMIN_UTILISATEURS}/{membre_b}/roles/{assignment_enseignant}");
    let (status, reponse) =
        envoyer(&app, "DELETE", &chemin_croise, Some(&bearer_owner_b), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "ASSIGNMENT_NOT_FOUND");
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_UTILISATEURS}/{membre_b}/roles"),
        Some(&bearer_owner_b),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["roles"], json!([]));

    // Chemin invalide : 404 générique.
    let (status, reponse) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_UTILISATEURS}/pas-un-identifiant/roles"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(reponse.expect("corps")["code"], "USER_NOT_FOUND");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn gating_des_permissions_des_endpoints_de_roles() -> anyhow::Result<()> {
    let Contexte {
        admin, state, app, ..
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseGating2026";
    let tenant = creer_tenant(&admin, "gating").await?;
    let (owner, _) = creer_utilisateur(&admin, "owner-gating", mot_de_passe).await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    let (membre, _) = creer_utilisateur(&admin, "membre-gating", mot_de_passe).await?;
    let membership_membre = creer_appartenance(&admin, tenant, membre, false).await?;
    let session_owner = ouvrir_session(&state, owner, tenant, membership_owner).await?;
    let bearer_owner = porteur(&session_owner);
    let session_membre = ouvrir_session(&state, membre, tenant, membership_membre).await?;
    let bearer_membre = porteur(&session_membre);

    let role_cible = creer_role(&app, &bearer_owner, "CIBLE", &["student.read"], json!([])).await?;
    let chemin_role = format!("{CHEMIN_ROLES_PERSONNALISES}/{role_cible}");
    let chemin_activation = format!("{CHEMIN_ROLES_PERSONNALISES}/{role_cible}/activate");
    let chemin_desactivation = format!("{CHEMIN_ROLES_PERSONNALISES}/{role_cible}/deactivate");
    let chemin_roles_membre = format!("{CHEMIN_UTILISATEURS}/{membre}/roles");
    let chemin_retrait = format!("{CHEMIN_UTILISATEURS}/{membre}/roles/{}", Uuid::now_v7());

    // 1. Membre non propriétaire sans rôle : 403 FORBIDDEN sur tous les
    //    endpoints protégés.
    for (methode, uri, corps, message) in [
        ("GET", CHEMIN_ROLES_SYSTEME, None, MESSAGE_ROLES_REFUSES),
        ("GET", CHEMIN_PERMISSIONS, None, MESSAGE_ROLES_REFUSES),
        (
            "GET",
            CHEMIN_ROLES_PERSONNALISES,
            None,
            MESSAGE_ROLES_REFUSES,
        ),
        (
            "POST",
            CHEMIN_ROLES_PERSONNALISES,
            Some(json!({
                "code": "INTERDIT",
                "name": "Interdit",
                "description": "Ne doit pas être créé.",
                "permissions": ["student.read"],
            })),
            MESSAGE_ROLES_REFUSES,
        ),
        ("GET", chemin_role.as_str(), None, MESSAGE_ROLES_REFUSES),
        (
            "PUT",
            chemin_role.as_str(),
            Some(json!({
                "name": "Modifié",
                "description": "Ne doit pas être modifié.",
                "permissions": ["student.read"],
            })),
            MESSAGE_ROLES_REFUSES,
        ),
        ("DELETE", chemin_role.as_str(), None, MESSAGE_ROLES_REFUSES),
        (
            "POST",
            chemin_activation.as_str(),
            None,
            MESSAGE_ROLES_REFUSES,
        ),
        (
            "POST",
            chemin_desactivation.as_str(),
            None,
            MESSAGE_ROLES_REFUSES,
        ),
        (
            "GET",
            chemin_roles_membre.as_str(),
            None,
            MESSAGE_UTILISATEURS_REFUSES,
        ),
        (
            "POST",
            chemin_roles_membre.as_str(),
            Some(json!({ "role_code": "ENSEIGNANT" })),
            MESSAGE_ROLES_REFUSES,
        ),
        (
            "DELETE",
            chemin_retrait.as_str(),
            None,
            MESSAGE_ROLES_REFUSES,
        ),
        ("GET", CHEMIN_NIVEAUX, None, MESSAGE_PARAMETRES_REFUSES),
        (
            "PUT",
            CHEMIN_NIVEAUX,
            Some(json!({ "levels": ["primaire"] })),
            MESSAGE_PARAMETRES_REFUSES,
        ),
    ] {
        let (status, reponse) = envoyer(&app, methode, uri, Some(&bearer_membre), corps).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "{methode} {uri} → {reponse:?}"
        );
        let reponse = reponse.expect("corps");
        assert_eq!(reponse["code"], "FORBIDDEN", "{methode} {uri}");
        assert_eq!(reponse["message"], message, "{methode} {uri}");
    }

    // 2. Aucune écriture n'a eu lieu.
    let niveaux: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_education_levels WHERE tenant_id = $1")
            .bind(tenant.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(niveaux, 0);
    let roles_interdits: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_roles WHERE code = 'INTERDIT'")
            .fetch_one(&admin)
            .await?;
    assert_eq!(roles_interdits, 0);

    // 3. Un membre porteur de DIRECTEUR : lecture, création, modification et
    //    attribution autorisées ; suppression refusée (pas de `role.delete`).
    let (direction, _) = creer_utilisateur(&admin, "direction-gating", mot_de_passe).await?;
    let membership_direction = creer_appartenance(&admin, tenant, direction, false).await?;
    let (status, corps) = attribuer(
        &app,
        &bearer_owner,
        direction,
        json!({ "role_code": "DIRECTEUR" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let session_direction = ouvrir_session(&state, direction, tenant, membership_direction).await?;
    let bearer_direction = porteur(&session_direction);

    let (status, corps) = envoyer(
        &app,
        "GET",
        CHEMIN_ROLES_SYSTEME,
        Some(&bearer_direction),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(
        corps.expect("corps")["roles"].as_array().map(Vec::len),
        Some(12)
    );
    let (status, _) = envoyer(
        &app,
        "GET",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&bearer_direction),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let role_direction = creer_role(
        &app,
        &bearer_direction,
        "AIDE_DIRECTION",
        &["student.read"],
        json!([]),
    )
    .await?;
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_direction}"),
        Some(&bearer_direction),
        Some(json!({
            "name": "Aide direction modifiée",
            "description": "Suivi des élèves.",
            "permissions": ["student.read"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let (status, _) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_direction}/deactivate"),
        Some(&bearer_direction),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_direction}/activate"),
        Some(&bearer_direction),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_direction}"),
        Some(&bearer_direction),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "role.delete manquant : {corps:?}"
    );
    assert_eq!(corps.expect("corps")["code"], "FORBIDDEN");

    let (status, corps) = envoyer(
        &app,
        "GET",
        &chemin_roles_membre,
        Some(&bearer_direction),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let (status, corps) = attribuer(
        &app,
        &bearer_direction,
        membre,
        json!({ "role_code": "ENSEIGNANT" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "DIRECTEUR détient role.assign : {corps:?}"
    );
    assert_eq!(
        corps.expect("corps")["assignment"]["assigned_by"],
        direction.to_string()
    );

    let (status, corps) = envoyer(&app, "GET", CHEMIN_NIVEAUX, Some(&bearer_direction), None).await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["levels"], json!([]));
    let (status, corps) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_direction),
        Some(json!({ "levels": ["primaire"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["levels"], json!(["primaire"]));

    // 4. Le propriétaire peut supprimer le rôle créé par la direction.
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_direction}"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{corps:?}");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn regles_d_attribution_et_anti_escalade() -> anyhow::Result<()> {
    let Contexte {
        admin, state, app, ..
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseRegles2026";
    let tenant = creer_tenant(&admin, "regles").await?;
    let (owner, _) = creer_utilisateur(&admin, "owner-regles", mot_de_passe).await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    let (membre, _) = creer_utilisateur(&admin, "membre-regles", mot_de_passe).await?;
    let membership_membre = creer_appartenance(&admin, tenant, membre, false).await?;
    let session_owner = ouvrir_session(&state, owner, tenant, membership_owner).await?;
    let bearer_owner = porteur(&session_owner);

    // 1. Validation de la saisie.
    for (corps, statut, code) in [
        (
            json!({}),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        ),
        (
            json!({
                "role_code": "ENSEIGNANT",
                "custom_role_id": Uuid::now_v7().to_string(),
            }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        ),
        (
            json!({ "role_code": "SUPER_ADMIN" }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        ),
        (
            json!({ "custom_role_id": "pas-un-identifiant" }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        ),
        (
            json!({ "role_code": "ENSEIGNANT", "scopes": [{ "type": "tenant" }] }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        ),
        (
            json!({ "role_code": "INCONNU_ROLE" }),
            StatusCode::NOT_FOUND,
            "ROLE_NOT_FOUND",
        ),
        (
            json!({ "custom_role_id": Uuid::now_v7().to_string() }),
            StatusCode::NOT_FOUND,
            "ROLE_NOT_FOUND",
        ),
    ] {
        let (status, reponse) = attribuer(&app, &bearer_owner, membre, corps.clone()).await;
        assert_eq!(status, statut, "{corps} → {reponse:?}");
        let reponse = reponse.expect("corps");
        assert_eq!(reponse["code"], code, "{corps}");
        if corps == json!({ "role_code": "SUPER_ADMIN" }) {
            assert!(
                reponse["details"]
                    .to_string()
                    .contains("réservé à la plateforme SaaS"),
                "détail SaaS attendu : {reponse}"
            );
        }
    }

    // Cible inconnue, cible inactive.
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        Uuid::now_v7(),
        json!({ "role_code": "ENSEIGNANT" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "USER_NOT_FOUND");

    let (inactif, _) = creer_utilisateur(&admin, "inactif-regles", mot_de_passe).await?;
    let membership_inactif = creer_appartenance(&admin, tenant, inactif, false).await?;
    sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
        .bind(membership_inactif)
        .execute(&admin)
        .await?;
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        inactif,
        json!({ "role_code": "ENSEIGNANT" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "USER_STATE_INVALID");

    // 2. Rôle secondaire-only sans niveau `secondaire` : 422 ROLE_NOT_APPLICABLE.
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({ "role_code": "PREFET_ETUDES" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "ROLE_NOT_APPLICABLE");

    // 3. Rôle personnalisé désactivé : 409 ROLE_INACTIVE.
    let role_veille =
        creer_role(&app, &bearer_owner, "VEILLE", &["student.read"], json!([])).await?;
    let (status, reponse) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_veille}/deactivate"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({ "custom_role_id": role_veille.to_string() }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "ROLE_INACTIVE");

    // 4. Portée de l'attribution couverte par la portée du rôle personnalisé.
    let grade = Uuid::now_v7();
    let autre_grade = Uuid::now_v7();
    let classe = Uuid::now_v7();
    let role_encadreur = creer_role(
        &app,
        &bearer_owner,
        "ENCADREUR",
        &["student.read"],
        json!([{ "type": "grade", "id": null }]),
    )
    .await?;

    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({
            "custom_role_id": role_encadreur.to_string(),
            "scopes": [{ "type": "class", "id": classe.to_string() }],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "VALIDATION_ERROR");
    assert!(
        reponse["details"]
            .to_string()
            .contains("dépasse celle du rôle personnalisé"),
        "détail de portée attendu : {reponse}"
    );

    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({
            "custom_role_id": role_encadreur.to_string(),
            "scopes": [{ "type": "grade", "id": grade.to_string() }],
        }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "attribution restreinte : {reponse:?}"
    );
    let reponse = reponse.expect("corps");
    let attribution = &reponse["assignment"];
    assert_eq!(attribution["scope"], "restricted");
    assert_eq!(
        attribution["scopes"],
        json!([{ "type": "grade", "id": grade.to_string() }])
    );
    let lignes = audits(&admin, tenant, "iam.role_assigned", Some(membership_membre)).await?;
    let metadata = metadata_json(&lignes.last().expect("audit d'attribution").2);
    assert_eq!(metadata["scope"], "restricted");
    assert_eq!(
        metadata["scopes"],
        json!([{ "type": "grade", "id": grade.to_string() }])
    );

    // Un rôle restreint ne s'attribue pas en portée Établissement.
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({ "custom_role_id": role_encadreur.to_string() }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "VALIDATION_ERROR");
    assert!(
        reponse["details"]
            .to_string()
            .contains("dépasse celle du rôle personnalisé"),
        "détail de portée attendu : {reponse}"
    );

    // Doublon (même rôle, même périmètre) : 409 ROLE_ALREADY_ASSIGNED.
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({
            "custom_role_id": role_encadreur.to_string(),
            "scopes": [{ "type": "grade", "id": grade.to_string() }],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "ROLE_ALREADY_ASSIGNED");

    // Rôle restreint à une entité précise : une autre entité est refusée.
    let role_tuteur = creer_role(
        &app,
        &bearer_owner,
        "TUTEUR",
        &["student.read"],
        json!([{ "type": "grade", "id": grade.to_string() }]),
    )
    .await?;
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({
            "custom_role_id": role_tuteur.to_string(),
            "scopes": [{ "type": "grade", "id": autre_grade.to_string() }],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "VALIDATION_ERROR");
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({
            "custom_role_id": role_tuteur.to_string(),
            "scopes": [{ "type": "grade", "id": grade.to_string() }],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");

    // 5. Anti-escalade : un membre porteur de DIRECTEUR (portée Établissement)
    //    ne peut attribuer que des rôles dont il détient toutes les permissions.
    let (direction, _) = creer_utilisateur(&admin, "direction-regles", mot_de_passe).await?;
    let membership_direction = creer_appartenance(&admin, tenant, direction, false).await?;
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        direction,
        json!({ "role_code": "DIRECTEUR" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");
    let session_direction = ouvrir_session(&state, direction, tenant, membership_direction).await?;
    let bearer_direction = porteur(&session_direction);

    let (cible, _) = creer_utilisateur(&admin, "cible-regles", mot_de_passe).await?;
    let membership_cible = creer_appartenance(&admin, tenant, cible, false).await?;

    let (status, reponse) = attribuer(
        &app,
        &bearer_direction,
        cible,
        json!({ "role_code": "PROMOTEUR" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "PROMOTEUR dépasse les droits de DIRECTEUR : {reponse:?}"
    );
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "PRIVILEGE_ESCALATION");
    assert_eq!(reponse["message"], MESSAGE_ESCALADE);
    assert_eq!(
        reponse["details"],
        json!(["permissions : Un rôle ne peut contenir que des permissions que vous détenez."])
    );
    let lignes = audits(
        &admin,
        tenant,
        "iam.privilege_escalation_refused",
        Some(membership_cible),
    )
    .await?;
    assert_eq!(lignes.len(), 1);
    assert_eq!(lignes[0].0, Some(direction));
    assert_eq!(lignes[0].1, "tenant_membership");
    let metadata = metadata_json(&lignes[0].2);
    assert_eq!(metadata["role_code"], "PROMOTEUR");
    assert_eq!(metadata["scope_exceeded"], false);
    assert!(
        metadata["permissions_not_held"]
            .as_array()
            .is_some_and(|liste| !liste.is_empty()),
        "permissions manquantes attendues : {metadata}"
    );
    let nombre_attributions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM membership_role_assignments WHERE membership_id = $1",
    )
    .bind(membership_cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(
        nombre_attributions, 0,
        "aucune attribution créée lors d'un refus"
    );

    // Dans ses droits : DIRECTEUR peut attribuer ENSEIGNANT et PERSONNEL.
    let (status, reponse) = attribuer(
        &app,
        &bearer_direction,
        cible,
        json!({ "role_code": "ENSEIGNANT" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["assignment"]["assigned_by"], direction.to_string());
    let assignment_cible = Uuid::parse_str(
        reponse["assignment"]["id"]
            .as_str()
            .expect("id attribution"),
    )?;
    let (status, _) = attribuer(
        &app,
        &bearer_direction,
        cible,
        json!({ "role_code": "PERSONNEL" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_UTILISATEURS}/{cible}/roles/{assignment_cible}"),
        Some(&bearer_direction),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let lignes = audits(&admin, tenant, "iam.role_removed", Some(membership_cible)).await?;
    assert_eq!(lignes.len(), 1);
    assert_eq!(lignes[0].0, Some(direction));
    let metadata = metadata_json(&lignes[0].2);
    assert_eq!(metadata["removed_by"], direction.to_string());

    // 6. Anti-escalade de portée : un acteur restreint à un grade ne peut
    //    attribuer ni une autre entité, ni la portée Établissement.
    let role_chef = creer_role(
        &app,
        &bearer_owner,
        "CHEF_GRADE",
        &["role.assign", "student.read"],
        json!([{ "type": "grade", "id": grade.to_string() }]),
    )
    .await?;
    let role_large = creer_role(
        &app,
        &bearer_owner,
        "SCOPE_LARGE",
        &["student.read"],
        json!([{ "type": "grade", "id": null }]),
    )
    .await?;
    let role_lecture = creer_role(
        &app,
        &bearer_owner,
        "LECTURE_SEULE",
        &["user.read"],
        json!([]),
    )
    .await?;
    let (encadrant, _) = creer_utilisateur(&admin, "encadrant-regles", mot_de_passe).await?;
    let membership_encadrant = creer_appartenance(&admin, tenant, encadrant, false).await?;
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        encadrant,
        json!({
            "custom_role_id": role_chef.to_string(),
            "scopes": [{ "type": "grade", "id": grade.to_string() }],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");
    let session_encadrant = ouvrir_session(&state, encadrant, tenant, membership_encadrant).await?;
    let bearer_encadrant = porteur(&session_encadrant);

    let (status, reponse) = attribuer(
        &app,
        &bearer_encadrant,
        cible,
        json!({
            "custom_role_id": role_large.to_string(),
            "scopes": [{ "type": "grade", "id": autre_grade.to_string() }],
        }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "autre grade hors portée de l'encadrant : {reponse:?}"
    );
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "PRIVILEGE_ESCALATION");
    assert_eq!(reponse["message"], MESSAGE_ESCALADE);
    assert_eq!(
        reponse["details"],
        json!([
            "scopes : La portée demandée ne peut pas dépasser la portée qui vous est attribuée."
        ])
    );

    let (status, reponse) = attribuer(
        &app,
        &bearer_encadrant,
        cible,
        json!({ "role_code": "PERSONNEL" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "portée Établissement interdite à un acteur restreint : {reponse:?}"
    );
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "PRIVILEGE_ESCALATION");
    assert_eq!(
        reponse["details"],
        json!([
            "scopes : La portée demandée ne peut pas dépasser la portée qui vous est attribuée."
        ])
    );

    let (status, reponse) = attribuer(
        &app,
        &bearer_encadrant,
        cible,
        json!({ "custom_role_id": role_lecture.to_string() }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "permission et portée hors des droits de l'encadrant : {reponse:?}"
    );
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "PRIVILEGE_ESCALATION");
    assert_eq!(
        reponse["details"],
        json!([
            "permissions : Un rôle ne peut contenir que des permissions que vous détenez.",
            "scopes : La portée demandée ne peut pas dépasser la portée qui vous est attribuée."
        ])
    );

    let lignes = audits(
        &admin,
        tenant,
        "iam.privilege_escalation_refused",
        Some(membership_cible),
    )
    .await?;
    assert_eq!(
        lignes.len(),
        4,
        "refus de DIRECTEUR + trois refus de l'encadrant"
    );
    let refus_encadrant: Vec<Value> = lignes
        .iter()
        .filter(|(acteur, _, _)| *acteur == Some(encadrant))
        .map(|(_, _, texte)| metadata_json(texte))
        .collect();
    assert_eq!(refus_encadrant.len(), 3);
    for metadata in &refus_encadrant {
        assert_eq!(metadata["scope_exceeded"], true);
    }
    let large = refus_encadrant
        .iter()
        .find(|metadata| metadata["role_code"] == "SCOPE_LARGE")
        .expect("refus SCOPE_LARGE audité");
    assert_eq!(
        large["scopes"],
        json!([{ "type": "grade", "id": autre_grade.to_string() }])
    );
    assert_eq!(large["permissions_not_held"], json!([]));
    let lecture = refus_encadrant
        .iter()
        .find(|metadata| metadata["role_code"] == "LECTURE_SEULE")
        .expect("refus LECTURE_SEULE audité");
    assert_eq!(lecture["permissions_not_held"], json!(["user.read"]));

    // Dans sa portée (même grade) : l'encadrant attribue SCOPE_LARGE.
    let (status, reponse) = attribuer(
        &app,
        &bearer_encadrant,
        cible,
        json!({
            "custom_role_id": role_large.to_string(),
            "scopes": [{ "type": "grade", "id": grade.to_string() }],
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");
    let reponse = reponse.expect("corps");
    let attribution = &reponse["assignment"];
    assert_eq!(attribution["scope"], "restricted");
    assert_eq!(
        attribution["scopes"],
        json!([{ "type": "grade", "id": grade.to_string() }])
    );
    assert_eq!(attribution["assigned_by"], encadrant.to_string());

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn niveaux_d_enseignement_et_acceptation_d_invitation() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let mot_de_passe = "MotDePasseNiveaux2026";
    let tenant = creer_tenant(&admin, "niveaux").await?;
    let (owner, _) = creer_utilisateur(&admin, "owner-niveaux", mot_de_passe).await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    let session_owner = ouvrir_session(&state, owner, tenant, membership_owner).await?;
    let bearer_owner = porteur(&session_owner);

    // 1. Par défaut, aucun niveau activé (échec fermé).
    let (status, corps) = envoyer(&app, "GET", CHEMIN_NIVEAUX, Some(&bearer_owner), None).await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["levels"], json!([]));

    // 2. Validation de la liste.
    for (payload, attendu) in [
        (
            json!({}),
            "La liste des niveaux d'enseignement est obligatoire.",
        ),
        (json!({ "levels": [] }), "au moins un niveau d'enseignement"),
        (
            json!({ "levels": ["inconnu"] }),
            "est invalide (maternelle, primaire ou secondaire)",
        ),
        (
            json!({ "levels": ["primaire", "primaire"] }),
            "figure plusieurs fois",
        ),
        (
            json!({ "levels": ["primaire", 3] }),
            "Chaque niveau doit être une chaîne",
        ),
        (json!({ "levels": "primaire" }), "doivent être une liste"),
    ] {
        let (status, reponse) = envoyer(
            &app,
            "PUT",
            CHEMIN_NIVEAUX,
            Some(&bearer_owner),
            Some(payload.clone()),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{payload} → {reponse:?}"
        );
        let reponse = reponse.expect("corps");
        assert_eq!(reponse["code"], "VALIDATION_ERROR", "{payload}");
        assert_eq!(
            reponse["message"], "Les niveaux d'enseignement sont invalides.",
            "{payload}"
        );
        assert!(
            reponse["details"].to_string().contains(attendu),
            "{payload} : détail « {attendu} » attendu dans {reponse}"
        );
    }
    let lignes = audits(
        &admin,
        tenant,
        "tenant.education_levels_updated",
        Some(tenant.as_uuid()),
    )
    .await?;
    assert!(lignes.is_empty(), "aucune écriture invalide auditée");

    // 3. Remplacement : liste triée dans l'ordre canonique, auditée.
    let (status, corps) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_owner),
        Some(json!({ "levels": ["secondaire", "maternelle", "primaire"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(
        corps.expect("corps")["levels"],
        json!(["maternelle", "primaire", "secondaire"])
    );
    let lignes = audits(
        &admin,
        tenant,
        "tenant.education_levels_updated",
        Some(tenant.as_uuid()),
    )
    .await?;
    assert_eq!(lignes.len(), 1);
    assert_eq!(lignes[0].0, Some(owner));
    assert_eq!(lignes[0].1, "tenant");
    let metadata = metadata_json(&lignes[0].2);
    assert_eq!(metadata["previous_levels"], json!([]));
    assert_eq!(
        metadata["levels"],
        json!(["maternelle", "primaire", "secondaire"])
    );

    // Même ensemble dans un autre ordre : idempotent, aucun nouvel audit.
    let (status, corps) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_owner),
        Some(json!({ "levels": ["primaire", "secondaire", "maternelle"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(
        corps.expect("corps")["levels"],
        json!(["maternelle", "primaire", "secondaire"])
    );
    let lignes = audits(
        &admin,
        tenant,
        "tenant.education_levels_updated",
        Some(tenant.as_uuid()),
    )
    .await?;
    assert_eq!(
        lignes.len(),
        1,
        "aucun audit pour un remplacement idempotent"
    );

    // 4. Avec le niveau `secondaire`, un rôle secondaire-only est attribuable.
    let (membre, _) = creer_utilisateur(&admin, "membre-niveaux", mot_de_passe).await?;
    let _membership_membre = creer_appartenance(&admin, tenant, membre, false).await?;
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        membre,
        json!({ "role_code": "PREFET_ETUDES" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");
    let reponse = reponse.expect("corps");
    let assignment_id = Uuid::parse_str(
        reponse["assignment"]["id"]
            .as_str()
            .expect("id attribution"),
    )?;
    assert_eq!(reponse["assignment"]["secondary_only"], true);
    assert_eq!(reponse["assignment"]["role_code"], "PREFET_ETUDES");

    // 5. Retirer `secondaire` tant qu'un rôle secondaire-only est attribué :
    //    409 EDUCATION_LEVEL_IN_USE, niveaux inchangés.
    let (status, reponse) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_owner),
        Some(json!({ "levels": ["maternelle", "primaire"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{reponse:?}");
    assert_eq!(reponse.expect("corps")["code"], "EDUCATION_LEVEL_IN_USE");
    let (status, corps) = envoyer(&app, "GET", CHEMIN_NIVEAUX, Some(&bearer_owner), None).await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(
        corps.expect("corps")["levels"],
        json!(["maternelle", "primaire", "secondaire"])
    );
    let lignes = audits(
        &admin,
        tenant,
        "tenant.education_levels_updated",
        Some(tenant.as_uuid()),
    )
    .await?;
    assert_eq!(lignes.len(), 1, "le refus n'écrit pas de nouvel audit");

    // Après retrait de l'attribution, le niveau `secondaire` peut être retiré.
    let (status, _) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_UTILISATEURS}/{membre}/roles/{assignment_id}"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, corps) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_owner),
        Some(json!({ "levels": ["maternelle", "primaire"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(
        corps.expect("corps")["levels"],
        json!(["maternelle", "primaire"])
    );
    let lignes = audits(
        &admin,
        tenant,
        "tenant.education_levels_updated",
        Some(tenant.as_uuid()),
    )
    .await?;
    assert_eq!(lignes.len(), 2);
    let metadata = metadata_json(&lignes[1].2);
    assert_eq!(
        metadata["previous_levels"],
        json!(["maternelle", "primaire", "secondaire"])
    );
    assert_eq!(metadata["levels"], json!(["maternelle", "primaire"]));

    // 6. Invitations : validation du rôle à la création.
    let email_invite = format!("invite-niveaux-{}@example.rdc", Uuid::now_v7().simple());
    for (corps_invitation, attendu) in [
        (
            json!({ "email": email_invite, "role_code": "INCONNU_ROLE" }),
            "aucun rôle système ni à un rôle personnalisé",
        ),
        (
            json!({ "email": email_invite, "role_code": "PREFET_ETUDES" }),
            "réservé au secondaire",
        ),
    ] {
        let (status, reponse) = envoyer(
            &app,
            "POST",
            CHEMIN_INVITATIONS,
            Some(&bearer_owner),
            Some(corps_invitation.clone()),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{corps_invitation} → {reponse:?}"
        );
        let reponse = reponse.expect("corps");
        assert_eq!(reponse["code"], "VALIDATION_ERROR");
        assert!(
            reponse["details"].to_string().contains(attendu),
            "{corps_invitation} : détail « {attendu} » attendu dans {reponse}"
        );
    }
    let role_sommeil =
        creer_role(&app, &bearer_owner, "SOMMEIL", &["user.read"], json!([])).await?;
    let (status, _) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_sommeil}/deactivate"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, reponse) = envoyer(
        &app,
        "POST",
        CHEMIN_INVITATIONS,
        Some(&bearer_owner),
        Some(json!({ "email": email_invite, "role_code": "SOMMEIL" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reponse:?}");
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "VALIDATION_ERROR");
    assert!(
        reponse["details"].to_string().contains("désactivé"),
        "détail rôle désactivé attendu : {reponse}"
    );
    let invitations_creees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_invitations WHERE email = $1")
            .bind(&email_invite)
            .fetch_one(&admin)
            .await?;
    assert_eq!(invitations_creees, 0, "aucune invitation invalide créée");

    // 7. Rôle secondaire-only activé : invitation acceptée → attribution créée
    //    avec l'inviteur comme auteur.
    let (status, corps) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_owner),
        Some(json!({ "levels": ["primaire", "secondaire"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_INVITATIONS,
        Some(&bearer_owner),
        Some(json!({ "email": email_invite, "role_code": "PREFET_ETUDES" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let corps = corps.expect("corps invitation");
    let invitation_id =
        Uuid::parse_str(corps["invitation"]["id"].as_str().expect("id invitation"))?;
    let jeton = corps["invitation_token"]
        .as_str()
        .expect("jeton d'invitation")
        .to_string();
    let (status, acceptation) = envoyer(
        &app,
        "POST",
        CHEMIN_ACTIVATION,
        None,
        Some(json!({ "token": jeton, "password": "MotDePasseInvitePrefet2026!" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{acceptation:?}");
    let acceptation = acceptation.expect("corps acceptation");
    assert_eq!(acceptation["role_assigned"], true);
    assert_eq!(acceptation["role_code"], "PREFET_ETUDES");
    let user_invite = Uuid::parse_str(acceptation["user_id"].as_str().expect("user_id"))?;
    let membership_invite = Uuid::parse_str(
        acceptation["membership_id"]
            .as_str()
            .expect("membership_id"),
    )?;
    let attribution: (String, Option<String>, Option<Uuid>, Uuid) = sqlx::query_as(
        "SELECT role_kind, role_code, custom_role_id, assigned_by
         FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2",
    )
    .bind(tenant.as_uuid())
    .bind(membership_invite)
    .fetch_one(&admin)
    .await?;
    assert_eq!(attribution.0, "system");
    assert_eq!(attribution.1.as_deref(), Some("PREFET_ETUDES"));
    assert!(attribution.2.is_none());
    assert_eq!(attribution.3, owner, "auteur = inviteur");
    let audit_accepte = audits(
        &admin,
        tenant,
        "iam.invitation_accepted",
        Some(invitation_id),
    )
    .await?;
    assert_eq!(audit_accepte.len(), 1);
    let metadata = metadata_json(&audit_accepte[0].2);
    assert_eq!(metadata["role_assigned"], true);
    assert_eq!(metadata["role_code"], "PREFET_ETUDES");
    assert_eq!(metadata["user_id"], user_invite.to_string());
    let assignment_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2",
    )
    .bind(tenant.as_uuid())
    .bind(membership_invite)
    .fetch_one(&admin)
    .await?;
    assert_eq!(metadata["role_assignment_id"], assignment_id.to_string());

    // 8. Invitation avec rôle personnalisé actif : attribution personnalisée.
    let role_biblio = creer_role(
        &app,
        &bearer_owner,
        "BIBLIO_PLUS",
        &["library.read"],
        json!([]),
    )
    .await?;
    let email_biblio = format!("invite-biblio-{}@example.rdc", Uuid::now_v7().simple());
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_INVITATIONS,
        Some(&bearer_owner),
        Some(json!({ "email": email_biblio, "role_code": "BIBLIO_PLUS" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let jeton_biblio = corps.expect("corps invitation")["invitation_token"]
        .as_str()
        .expect("jeton")
        .to_string();
    let (status, acceptation) = envoyer(
        &app,
        "POST",
        CHEMIN_ACTIVATION,
        None,
        Some(json!({
            "token": jeton_biblio,
            "password": "MotDePasseInviteBiblio2026!",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{acceptation:?}");
    let acceptation = acceptation.expect("corps acceptation");
    assert_eq!(acceptation["role_assigned"], true);
    let membership_biblio = Uuid::parse_str(
        acceptation["membership_id"]
            .as_str()
            .expect("membership_id"),
    )?;
    let attribution_biblio: (String, Option<String>, Option<Uuid>, Uuid) = sqlx::query_as(
        "SELECT role_kind, role_code, custom_role_id, assigned_by
         FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2",
    )
    .bind(tenant.as_uuid())
    .bind(membership_biblio)
    .fetch_one(&admin)
    .await?;
    assert_eq!(attribution_biblio.0, "custom");
    assert!(attribution_biblio.1.is_none());
    assert_eq!(attribution_biblio.2, Some(role_biblio));
    assert_eq!(attribution_biblio.3, owner);

    // 9. Rôle supprimé avant l'acceptation : l'activation reste valide, aucune
    //    attribution n'est créée (`role_assigned: false`).
    let role_ephemere =
        creer_role(&app, &bearer_owner, "EPHEMERE", &["user.read"], json!([])).await?;
    let email_ephemere = format!("invite-ephemere-{}@example.rdc", Uuid::now_v7().simple());
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_INVITATIONS,
        Some(&bearer_owner),
        Some(json!({ "email": email_ephemere, "role_code": "EPHEMERE" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let corps_ephemere = corps.expect("corps invitation");
    let invitation_ephemere = Uuid::parse_str(
        corps_ephemere["invitation"]["id"]
            .as_str()
            .expect("id invitation"),
    )?;
    let jeton_ephemere = corps_ephemere["invitation_token"]
        .as_str()
        .expect("jeton")
        .to_string();
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_ephemere}?confirmer=EPHEMERE"),
        Some(&bearer_owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{corps:?}");
    let (status, acceptation) = envoyer(
        &app,
        "POST",
        CHEMIN_ACTIVATION,
        None,
        Some(json!({
            "token": jeton_ephemere,
            "password": "MotDePasseInviteEphemere2026!",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{acceptation:?}");
    let acceptation = acceptation.expect("corps acceptation");
    assert_eq!(acceptation["role_assigned"], false);
    let membership_ephemere = Uuid::parse_str(
        acceptation["membership_id"]
            .as_str()
            .expect("membership_id"),
    )?;
    let attributions_ephemere: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM membership_role_assignments WHERE membership_id = $1",
    )
    .bind(membership_ephemere)
    .fetch_one(&admin)
    .await?;
    assert_eq!(attributions_ephemere, 0);
    let audit_ephemere = audits(
        &admin,
        tenant,
        "iam.invitation_accepted",
        Some(invitation_ephemere),
    )
    .await?;
    assert_eq!(audit_ephemere.len(), 1);
    let metadata = metadata_json(&audit_ephemere[0].2);
    assert_eq!(metadata["role_assigned"], false);
    assert!(metadata["role_assignment_id"].is_null());

    // 10. Anti-escalade à l'invitation : DIRECTEUR ne peut inviter un
    //     PROMOTEUR ; refus audité, aucune invitation créée.
    let (direction, _) = creer_utilisateur(&admin, "direction-niveaux", mot_de_passe).await?;
    let membership_direction = creer_appartenance(&admin, tenant, direction, false).await?;
    let (status, reponse) = attribuer(
        &app,
        &bearer_owner,
        direction,
        json!({ "role_code": "DIRECTEUR" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");
    let session_direction = ouvrir_session(&state, direction, tenant, membership_direction).await?;
    let bearer_direction = porteur(&session_direction);

    let email_escalade = format!("invite-escalade-{}@example.rdc", Uuid::now_v7().simple());
    let (status, reponse) = envoyer(
        &app,
        "POST",
        CHEMIN_INVITATIONS,
        Some(&bearer_direction),
        Some(json!({ "email": email_escalade, "role_code": "PROMOTEUR" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "invitation PROMOTEUR par DIRECTEUR : {reponse:?}"
    );
    let reponse = reponse.expect("corps");
    assert_eq!(reponse["code"], "PRIVILEGE_ESCALATION");
    assert_eq!(reponse["message"], MESSAGE_ESCALADE);
    assert_eq!(
        reponse["details"],
        json!(["role_code : Ce rôle contient des permissions que vous ne détenez pas."])
    );
    let invitations_escalade: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_invitations WHERE email = $1")
            .bind(&email_escalade)
            .fetch_one(&admin)
            .await?;
    assert_eq!(invitations_escalade, 0);
    let lignes = audits(&admin, tenant, "iam.privilege_escalation_refused", None).await?;
    assert_eq!(lignes.len(), 1);
    assert_eq!(lignes[0].0, Some(direction));
    assert_eq!(lignes[0].1, "tenant_invitation");
    let metadata = metadata_json(&lignes[0].2);
    assert_eq!(metadata["role_code"], "PROMOTEUR");
    assert!(
        metadata["permissions_not_held"]
            .as_array()
            .is_some_and(|liste| !liste.is_empty()),
        "permissions manquantes attendues : {metadata}"
    );

    // Dans ses droits : DIRECTEUR peut inviter un ENSEIGNANT.
    let email_autorise = format!("invite-autorise-{}@example.rdc", Uuid::now_v7().simple());
    let (status, reponse) = envoyer(
        &app,
        "POST",
        CHEMIN_INVITATIONS,
        Some(&bearer_direction),
        Some(json!({ "email": email_autorise, "role_code": "ENSEIGNANT" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{reponse:?}");

    Ok(())
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn donner_un_role_sensible_demande_de_confirmer_son_identite() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let membre = banc.compte_sans_role().await;
    let chemin = format!("{CHEMIN_UTILISATEURS}/{}/roles", membre.user_id);
    let attribuer = async |role: &str, entetes: &[(&str, &str)]| {
        let corps = Some(json!({ "role_code": role }));
        banc.appeler_avec("POST", &chemin, &banc.directeur, corps, entetes)
            .await
    };

    // Ni sans confirmation, ni avec celle d'un autre : rien n'est écrit.
    let collegue = banc.compte("DIRECTEUR").await;
    let d_un_autre = banc.confirmation(&collegue);
    for entetes in [&[][..], &[("X-Step-Up-Token", d_un_autre.as_str())]] {
        let (statut, corps) = attribuer("COMPTABLE", entetes).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
        assert_eq!(corps["code"], "STEP_UP_REQUIRED");
    }
    let roles = async || {
        sqlx::query_scalar::<_, String>(
            "SELECT role_code FROM membership_role_assignments
             WHERE tenant_id = $1 AND membership_id = $2 ORDER BY role_code",
        )
        .bind(banc.tenant)
        .bind(membre.membership_id)
        .fetch_all(&banc.admin)
        .await
        .expect("rôles du membre")
    };
    assert!(roles().await.is_empty());
    assert_eq!(banc.audits("iam.role_assigned").await, 0);

    // L'anti-escalade passe avant : confirmer son identité ne donne aucun droit.
    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin,
            &collegue,
            Some(json!({ "role_code": "PROMOTEUR" })),
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
    assert_eq!(corps["code"], "PRIVILEGE_ESCALATION");

    let confirmee = banc.confirmation(&banc.directeur);
    let (statut, corps) = attribuer("COMPTABLE", &[("X-Step-Up-Token", &confirmee)]).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    // Un rôle ordinaire s'attribue sans rien demander.
    let (statut, corps) = attribuer("ENSEIGNANT", &[]).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(roles().await, ["COMPTABLE", "ENSEIGNANT"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn inviter_avec_un_role_sensible_demande_de_confirmer_son_identite() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let inviter = async |role: &str, entetes: &[(&str, &str)]| {
        let email = format!("invite-{}@example.rdc", Uuid::now_v7().simple());
        let corps = Some(json!({ "email": email, "role_code": role }));
        banc.appeler_avec("POST", CHEMIN_INVITATIONS, &banc.directeur, corps, entetes)
            .await
    };

    let collegue = banc.compte("DIRECTEUR").await;
    let d_un_autre = banc.confirmation(&collegue);
    for entetes in [&[][..], &[("X-Step-Up-Token", d_un_autre.as_str())]] {
        let (statut, corps) = inviter("DIRECTEUR", entetes).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
        assert_eq!(corps["code"], "STEP_UP_REQUIRED");
    }
    let invitations = async || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tenant_invitations WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_one(&banc.admin)
            .await
            .expect("invitations")
    };
    assert_eq!(invitations().await, 0);
    assert!(banc.emails.messages().is_empty(), "aucun lien n'est parti");

    let confirmee = banc.confirmation(&banc.directeur);
    let (statut, corps) = inviter("DIRECTEUR", &[("X-Step-Up-Token", &confirmee)]).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let (statut, corps) = inviter("PARENT", &[]).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(invitations().await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn parmi_les_roles_fournis_seuls_trois_sont_sensibles() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let roles: Vec<(String, Vec<String>)> = sqlx::query_as(
        "SELECT r.code, coalesce(array_agg(p.permission_code) FILTER
                    (WHERE p.permission_code IS NOT NULL), '{}')
         FROM system_roles r LEFT JOIN system_role_permissions p ON p.role_code = r.code
         GROUP BY r.code ORDER BY r.code",
    )
    .fetch_all(&banc.admin)
    .await
    .expect("catalogue des rôles");
    assert_eq!(roles.len(), iam::ROLES_SYSTEME.len());
    let sensibles: Vec<&str> = roles
        .iter()
        .filter(|(_, permissions)| iam::octroi_sensible(permissions))
        .map(|(code, _)| code.as_str())
        .collect();
    // Le promoteur détient toutes les permissions de l'établissement.
    assert_eq!(sensibles, ["COMPTABLE", "DIRECTEUR", "PROMOTEUR"]);
}

/// Rôle personnalisé créé par le propriétaire ; rend son identifiant.
async fn role_du_banc(banc: &Banc, code: &str, permissions: &[&str], scopes: Value) -> String {
    let (statut, corps) = banc
        .appeler(
            "POST",
            CHEMIN_ROLES_PERSONNALISES,
            &banc.directeur,
            Some(json!({
                "code": code,
                "name": format!("Rôle {code}"),
                "description": "Rôle de test.",
                "permissions": permissions,
                "scopes": scopes,
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    corps["role"]["id"].as_str().expect("rôle").to_string()
}

/// Attribue un rôle, identité confirmée.
async fn donner(banc: &Banc, acteur: &Compte, cible: &Compte, corps: Value) -> (StatusCode, Value) {
    let confirmee = banc.confirmation(acteur);
    banc.appeler_avec(
        "POST",
        &format!("{CHEMIN_UTILISATEURS}/{}/roles", cible.user_id),
        acteur,
        Some(corps),
        &[("X-Step-Up-Token", &confirmee)],
    )
    .await
}

fn hors_droits((statut, corps): &(StatusCode, Value)) {
    assert_eq!(*statut, StatusCode::FORBIDDEN, "{corps}");
    assert_eq!(corps["code"], "PRIVILEGE_ESCALATION");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_portee_d_un_role_reste_la_sienne_quand_un_second_role_s_y_ajoute() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let ecole = banc.ecole().await;
    let classe = |id: Uuid| json!([{ "type": "class", "id": id }]);
    let suivi = role_du_banc(
        &banc,
        "SUIVI_CLASSE",
        &["student.read", "user.create", "role.assign"],
        classe(ecole.classe_a),
    )
    .await;
    let lecture = role_du_banc(&banc, "LECTURE", &["student.read"], json!([])).await;

    // Un rôle sans portée accompagne le rôle limité à une classe.
    let responsable = banc.compte("PERSONNEL").await;
    let (statut, corps) = donner(
        &banc,
        &banc.directeur,
        &responsable,
        json!({ "custom_role_id": suivi, "scopes": classe(ecole.classe_a) }),
    )
    .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");

    let membre = banc.compte_sans_role().await;
    let lire = |scopes: Value| json!({ "custom_role_id": lecture, "scopes": scopes });
    for scopes in [json!([]), classe(ecole.classe_b)] {
        hors_droits(&donner(&banc, &responsable, &membre, lire(scopes)).await);
    }
    let invitation = json!({ "email": "accueil@example.rdc", "role_code": "LECTURE" });
    hors_droits(
        &banc
            .appeler("POST", CHEMIN_INVITATIONS, &responsable, Some(invitation))
            .await,
    );
    assert_eq!(banc.audits("iam.privilege_escalation_refused").await, 3);

    let accorde = donner(&banc, &responsable, &membre, lire(classe(ecole.classe_a))).await;
    assert_eq!(accorde.0, StatusCode::CREATED, "{}", accorde.1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_qui_gere_des_comptes_n_accorde_les_notes_qu_a_un_enseignant() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let gestion = role_du_banc(
        &banc,
        "GESTION_COMPTES",
        &["role.read", "role.create", "role.assign", "user.read"],
        json!([]),
    )
    .await;
    let notes = role_du_banc(&banc, "NOTES", &["grade.read"], json!([])).await;
    let enseignant = banc.compte("ENSEIGNANT").await;
    let (statut, corps) = donner(
        &banc,
        &banc.directeur,
        &enseignant,
        json!({ "custom_role_id": gestion }),
    )
    .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");

    let saisie = json!({
        "code": "NOTES_BIS", "name": "Notes bis", "description": "Notes.",
        "permissions": ["grade.read", "grade.update"], "scopes": [],
    });
    hors_droits(
        &banc
            .appeler(
                "POST",
                CHEMIN_ROLES_PERSONNALISES,
                &enseignant,
                Some(saisie),
            )
            .await,
    );
    let collegue = banc.compte_sans_role().await;
    for cible in [&enseignant, &collegue] {
        let corps = json!({ "custom_role_id": notes });
        hors_droits(&donner(&banc, &enseignant, cible, corps).await);
    }
    // Le même rôle, borné aux cours de chacun, reste à sa portée.
    let corps = json!({ "role_code": "ENSEIGNANT" });
    let accorde = donner(&banc, &enseignant, &collegue, corps).await;
    assert_eq!(accorde.0, StatusCode::CREATED, "{}", accorde.1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn retirer_un_role_demande_de_pouvoir_l_accorder() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let ecole = banc.ecole().await;
    let classe_a = json!([{ "type": "class", "id": ecole.classe_a }]);
    let suivi = role_du_banc(
        &banc,
        "SUIVI_CLASSE",
        &["student.read", "role.assign"],
        classe_a.clone(),
    )
    .await;
    let lecture = role_du_banc(&banc, "LECTURE", &["student.read"], json!([])).await;
    let responsable = banc.compte_sans_role().await;
    let direction = banc.compte("DIRECTEUR").await;
    let membre = banc.compte_sans_role().await;
    let identifiant = |(statut, corps): (StatusCode, Value)| {
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps["assignment"]["id"]
            .as_str()
            .expect("attribution")
            .to_string()
    };
    let par = &banc.directeur;
    identifiant(
        donner(
            &banc,
            par,
            &responsable,
            json!({ "custom_role_id": suivi, "scopes": classe_a }),
        )
        .await,
    );
    let partout =
        identifiant(donner(&banc, par, &membre, json!({ "custom_role_id": lecture })).await);
    let du_directeur: Uuid =
        sqlx::query_scalar("SELECT id FROM membership_role_assignments WHERE membership_id = $1")
            .bind(direction.membership_id)
            .fetch_one(&banc.admin)
            .await
            .expect("rôle du directeur");

    let retirer = async |acteur: &Compte, cible: &Compte, attribution: &str| {
        let chemin = format!(
            "{CHEMIN_UTILISATEURS}/{}/roles/{attribution}",
            cible.user_id
        );
        banc.appeler("DELETE", &chemin, acteur, None).await
    };
    // Plus de droits que lui, puis une portée plus large que la sienne.
    hors_droits(&retirer(&responsable, &direction, &du_directeur.to_string()).await);
    hors_droits(&retirer(&responsable, &membre, &partout).await);
    assert_eq!(banc.audits("iam.privilege_escalation_refused").await, 2);
    assert_eq!(banc.audits("iam.role_removed").await, 0);

    // Le propriétaire retire tout ; le responsable, ce qu'il a pu donner.
    for (cible, attribution) in [(&membre, partout), (&direction, du_directeur.to_string())] {
        let (statut, corps) = retirer(par, cible, &attribution).await;
        assert_eq!(statut, StatusCode::NO_CONTENT, "{corps}");
    }
    let limite = json!({ "custom_role_id": lecture, "scopes": classe_a });
    let donne = identifiant(donner(&banc, &responsable, &membre, limite).await);
    let (statut, corps) = retirer(&responsable, &membre, &donne).await;
    assert_eq!(statut, StatusCode::NO_CONTENT, "{corps}");
}
