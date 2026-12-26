//! Tests d'intégration des rôles personnalisés d'établissement (US-03-02,
//! US-03-03, US-03-04, FR-IAM-005, FR-IAM-006, FR-IAM-008, FR-IAM-014,
//! BR-IAM-02, BR-IAM-03, EC-23, UX-IAM-04/05/06, architecture § 7.3).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre les critères d'acceptation :
//! - un rôle personnalisé combine uniquement des permissions de tenant
//!   (`saas.*`, permissions inconnues, doublons, vides refusés ; contraintes
//!   de clé étrangère composite et de CHECK vérifiées en base) ;
//! - l'écran dispose des permissions sélectionnées et de leur portée
//!   (`scope = "tenant"` ou `"restricted"`, liste `scopes` puisée dans
//!   `custom_role_scopes`) via `GET /api/v1/roles/custom` ;
//! - une portée cible école, campus, niveau, grade, section ou classe
//!   (identifiant facultatif), la liste des rôles est filtrée côté serveur
//!   (`?scope_type=&scope_id=`) et les modifications de portée sont auditées
//!   (`iam.role_scope_updated`, `resource_type = custom_role`) ;
//! - un rôle utilisé peut être désactivé mais sa suppression exige une
//!   confirmation explicite (`409 ROLE_IN_USE` sans `?confirmer=<code>`) ;
//! - la création, la modification, l'activation, la désactivation et la
//!   suppression sont auditées (`iam.role_*`, `resource_type = custom_role`) ;
//! - anti-escalade (US-03-04) : le propriétaire détient les 91 permissions
//!   de tenant (`attributable` de `GET /api/v1/permissions`) et peut créer ou
//!   modifier un rôle dans sa portée ; un membre non propriétaire qui détient
//!   `role.read`, `role.create` et `role.update` (via un rôle personnalisé
//!   attribué, US-03-06) mais pas les permissions qu'il tente d'attribuer est
//!   refusé `403 PRIVILEGE_ESCALATION` sans exposer les droits en cause et
//!   audité (`iam.privilege_escalation_refused`, `resource_type =
//!   custom_role`) ; sans ces permissions, la tentative est refusée
//!   `403 FORBIDDEN` (gating `role.*`) ;
//! - identité confirmée pour modifier ou réactiver un rôle sensible ;
//! - les rôles personnalisés sont isolés par tenant (RLS) et les codes
//!   système / SaaS sont réservés.

use std::str::FromStr;
use std::sync::Arc;

use anyhow::Context;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{est_permission_saas, hash_password};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::banc::Banc;
use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const CHEMIN_ROLES_PERSONNALISES: &str = "/api/v1/roles/custom";
const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_INVITATIONS: &str = "/api/v1/invitations";
const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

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
        tenant_db: TenantDb::new(app_pool),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer: Arc::new(crate::mail::TransportJournal),
        auth: AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    let app = crate::build_app(state.clone());
    Ok(Contexte { admin, state, app })
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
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

/// Envoie la requête avec une identité confirmée ; le refus sans confirmation a
/// ses propres tests.
async fn envoyer(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Option<Value>) {
    let autorisation = jeton.map(|jeton| format!("Bearer {jeton}"));
    let corps =
        crate::test_support::avec_version_lue(app, methode, uri, autorisation.as_deref(), corps)
            .await;
    let mut builder = Request::builder().method(methode).uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
        if let Some(confirmation) = crate::attributions_roles_tests::confirmation(jeton) {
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

async fn creer_tenant(admin: &sqlx::PgPool, code: String, nom: &str) -> anyhow::Result<TenantId> {
    let tenant = TenantId::new();
    sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
        .bind(tenant.as_uuid())
        .bind(code)
        .bind(nom)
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

/// Crée une appartenance active à `tenant`. `proprietaire = true` marque
/// l'appartenance propriétaire (`is_owner = true`, équivalent PROMOTEUR) :
/// elle détient les 91 permissions de tenant en portée Établissement et peut
/// attribuer des rôles ; un membre non propriétaire ne détient aucune
/// permission à ce stade (US-03-04, attribution des rôles à US-03-06).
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

async fn connecter(app: &axum::Router, email: &str, mot_de_passe: &str) -> String {
    let (status, corps) = envoyer(
        app,
        "POST",
        CHEMIN_CONNEXION,
        None,
        Some(json!({ "email": email, "password": mot_de_passe })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "connexion : {corps:?}");
    corps.expect("corps de connexion")["access_token"]
        .as_str()
        .expect("jeton d'accès")
        .to_string()
}

/// Crée un tenant, un utilisateur membre propriétaire actif et retourne
/// `(tenant, user_id, email, jeton)`. La session est créée directement en base
/// (`session::creer_session`) : un propriétaire étant un rôle sensible, la
/// connexion par mot de passe impose l'enrôlement MFA (US-02-08) et n'émet pas
/// de jeton d'accès.
async fn preparer_tenant_et_session(
    admin: &sqlx::PgPool,
    state: &AppState,
    prefixe: &str,
) -> anyhow::Result<(TenantId, Uuid, String, String)> {
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(admin, format!("{prefixe}-{suffixe}"), "École Rôles").await?;
    let mot_de_passe = "MotDePasseRolesPerso2026";
    let email = format!("{prefixe}-{suffixe}@example.rdc");
    let user = creer_utilisateur(admin, &email, mot_de_passe).await?;
    let membership = creer_appartenance(admin, tenant, user, true).await?;
    let jetons =
        crate::session::creer_session(state, user, tenant.as_uuid(), membership, None, None)
            .await
            .map_err(|err| match err {
                crate::session::ErreurSession::Interne(message) => anyhow::anyhow!(message),
                _ => anyhow::anyhow!("création de session refusée"),
            })?;
    Ok((tenant, user, email, jetons.access_token))
}

fn corps_role(code: &str, name: &str, description: &str, permissions: &[&str]) -> Value {
    json!({
        "code": code,
        "name": name,
        "description": description,
        "permissions": permissions,
    })
}

fn corps_role_avec_portees(
    code: &str,
    name: &str,
    description: &str,
    permissions: &[&str],
    scopes: Value,
) -> Value {
    json!({
        "code": code,
        "name": name,
        "description": description,
        "permissions": permissions,
        "scopes": scopes,
    })
}

async fn ids_roles(app: &axum::Router, jeton: &str, uri: &str) -> Vec<String> {
    let (status, corps) = envoyer(app, "GET", uri, Some(jeton), None).await;
    assert_eq!(status, StatusCode::OK, "liste {uri} : {corps:?}");
    corps.expect("corps de liste")["roles"]
        .as_array()
        .expect("tableau roles")
        .iter()
        .map(|role| role["id"].as_str().expect("id").to_string())
        .collect()
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_endpoints_des_roles_personnalises_exigent_une_session_valide() -> anyhow::Result<()> {
    let Contexte { app, .. } = preparer_contexte().await?;
    let role_id = Uuid::now_v7();

    for (methode, uri, corps) in [
        ("GET", CHEMIN_ROLES_PERSONNALISES.to_string(), None),
        (
            "POST",
            CHEMIN_ROLES_PERSONNALISES.to_string(),
            Some(corps_role(
                "ADJOINT",
                "Adjoint",
                "Adjoint",
                &["student.read"],
            )),
        ),
        (
            "GET",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
            None,
        ),
        (
            "PUT",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
            Some(json!({
                "name": "Adjoint",
                "description": "Adjoint",
                "permissions": ["student.read"],
            })),
        ),
        (
            "DELETE",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
            None,
        ),
        (
            "POST",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}/activate"),
            None,
        ),
        (
            "POST",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}/deactivate"),
            None,
        ),
    ] {
        for jeton in [None, Some("jeton.invalide.xyz")] {
            let (status, corps) = envoyer(&app, methode, &uri, jeton, corps.clone()).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{methode} {uri} → {corps:?}"
            );
            assert_eq!(
                corps.expect("corps d'erreur")["code"],
                "SESSION_INVALID",
                "{methode} {uri}"
            );
        }
    }

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_role_personnalise_combine_uniquement_des_permissions_de_tenant() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (tenant, user, _email, jeton) =
        preparer_tenant_et_session(&admin, &state, "roles-perso").await?;

    // Création valide : deux permissions de tenant, listées et triées.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "SURVEILLANT_ADJOINT",
            "Surveillant adjoint",
            "Surveillance des présences, secondaire.",
            &["student.read", "attendance.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "création : {corps:?}");
    let role = &corps.expect("corps de création")["role"];
    let role_id = role["id"].as_str().expect("id du rôle").to_string();
    assert_eq!(role["code"], "SURVEILLANT_ADJOINT");
    assert_eq!(role["name"], "Surveillant adjoint");
    assert_eq!(role["active"], true);
    assert_eq!(role["scope"], "tenant");
    assert_eq!(role["used"], false);
    assert_eq!(role["used_count"], 0);
    assert_eq!(
        role["permissions"],
        json!(["attendance.read", "student.read"]),
        "permissions triées"
    );
    assert!(
        role["created_at"]
            .as_str()
            .is_some_and(|v| v.ends_with('Z'))
    );
    assert!(
        role["updated_at"]
            .as_str()
            .is_some_and(|v| v.ends_with('Z'))
    );

    // Persistance : rôle rattaché au tenant et à son auteur, permissions
    // uniquement de tenant (`permission_global = false`).
    let (tenant_bdd, code_bdd, actif_bdd, cree_par, maj_par): (Uuid, String, bool, Uuid, Uuid) =
        sqlx::query_as(
            "SELECT tenant_id, code, active, created_by, updated_by
             FROM custom_roles WHERE id = $1",
        )
        .bind(Uuid::parse_str(&role_id)?)
        .fetch_one(&admin)
        .await?;
    assert_eq!(tenant_bdd, tenant.as_uuid());
    assert_eq!(code_bdd, "SURVEILLANT_ADJOINT");
    assert!(actif_bdd);
    assert_eq!(cree_par, user);
    assert_eq!(maj_par, user);

    let lignes: Vec<(String, bool)> = sqlx::query_as(
        "SELECT permission_code, permission_global
         FROM custom_role_permissions WHERE role_id = $1 ORDER BY permission_code",
    )
    .bind(Uuid::parse_str(&role_id)?)
    .fetch_all(&admin)
    .await?;
    assert_eq!(
        lignes,
        vec![
            ("attendance.read".to_string(), false),
            ("student.read".to_string(), false)
        ]
    );

    // La liste et le détail exposent les permissions et la portée.
    let (status, corps) =
        envoyer(&app, "GET", CHEMIN_ROLES_PERSONNALISES, Some(&jeton), None).await;
    assert_eq!(status, StatusCode::OK);
    let roles = corps.expect("corps de liste")["roles"]
        .as_array()
        .expect("tableau roles")
        .clone();
    assert_eq!(roles.len(), 1);
    assert_eq!(roles[0]["id"], role_id.as_str());
    assert_eq!(roles[0]["scope"], "tenant");
    assert_eq!(
        roles[0]["permissions"],
        json!(["attendance.read", "student.read"])
    );

    let (status, corps) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail = &corps.expect("corps de détail")["role"];
    assert_eq!(detail["code"], "SURVEILLANT_ADJOINT");
    assert_eq!(detail["scope"], "tenant");
    assert_eq!(
        detail["permissions"],
        json!(["attendance.read", "student.read"])
    );

    // Refus : permission globale SaaS (EC-23, BR-IAM-03).
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "ROLE_SAAS",
            "Rôle SaaS",
            "Tentative de permission globale.",
            &["student.read", "saas.tenant.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
    assert_eq!(corps.as_ref().expect("corps")["code"], "VALIDATION_ERROR");
    assert!(
        corps.expect("corps")["details"]
            .as_array()
            .expect("détails")
            .iter()
            .any(|detail| detail.as_str().is_some_and(
                |texte| texte.contains("saas.tenant.read") && texte.contains("plateforme SaaS")
            ))
    );

    // Refus : permission inconnue du catalogue de tenant.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "ROLE_INCONNU",
            "Rôle inconnu",
            "Permission absente du catalogue.",
            &["module.inconnu"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
    assert!(
        corps.expect("corps")["details"]
            .as_array()
            .expect("détails")
            .iter()
            .any(|detail| detail
                .as_str()
                .is_some_and(|texte| texte.contains("inconnue du catalogue")))
    );

    // Refus : doublon, code mal formé, liste vide, champ manquant.
    for (payload, extrait) in [
        (
            corps_role(
                "ROLE_DOUBLON",
                "Rôle doublon",
                "Permission répétée.",
                &["student.read", "student.read"],
            ),
            "plusieurs fois",
        ),
        (
            corps_role(
                "ROLE_SAAS",
                "Rôle SaaS",
                "Permission mal formée.",
                &["Student.read"],
            ),
            "code de permission valide",
        ),
        (
            corps_role("ROLE_VIDE", "Rôle vide", "Aucune permission.", &[]),
            "au moins une permission",
        ),
        (
            json!({ "code": "ROLE_SANS_LISTE", "name": "Rôle", "description": "Sans liste." }),
            "au moins une permission",
        ),
        (
            corps_role(
                "role_minuscule",
                "Rôle",
                "Code invalide.",
                &["student.read"],
            ),
            "code de rôle est invalide",
        ),
        (
            json!({ "code": "ROLE_SANS_DESCRIPTION", "name": "Rôle", "permissions": ["student.read"] }),
            "description : La description du rôle est obligatoire.",
        ),
        (
            json!({
                "code": "ROLE_SANS_NOM",
                "name": "   ",
                "description": "Nom vide.",
                "permissions": ["student.read"],
            }),
            "name : Le nom du rôle est obligatoire.",
        ),
    ] {
        let (status, corps) = envoyer(
            &app,
            "POST",
            CHEMIN_ROLES_PERSONNALISES,
            Some(&jeton),
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
        assert_eq!(corps.as_ref().expect("corps")["code"], "VALIDATION_ERROR");
        assert!(
            corps.expect("corps")["details"]
                .as_array()
                .expect("détails")
                .iter()
                .any(|detail| detail.as_str().is_some_and(|texte| texte.contains(extrait))),
            "détail attendu « {extrait} » absent"
        );
    }

    // Refus : code de rôle système ou SaaS réservé, nom d'un rôle système.
    for (payload, extrait) in [
        (
            corps_role(
                "DIRECTEUR",
                "Doublon système",
                "Code système.",
                &["student.read"],
            ),
            "réservé à un rôle système",
        ),
        (
            corps_role(
                "SUPER_ADMIN",
                "Doublon SaaS",
                "Code SaaS.",
                &["student.read"],
            ),
            "réservé à la plateforme SaaS",
        ),
        (
            corps_role(
                "ADJOINT_DIRECTEUR",
                "Directeur",
                "Nom système.",
                &["student.read"],
            ),
            "Ce nom est réservé à un rôle système",
        ),
        (
            corps_role(
                "ADJOINT_ETUDES",
                "PRÉFET DES ÉTUDES",
                "Nom système sans accents.",
                &["student.read"],
            ),
            "Ce nom est réservé à un rôle système",
        ),
    ] {
        let (status, corps) = envoyer(
            &app,
            "POST",
            CHEMIN_ROLES_PERSONNALISES,
            Some(&jeton),
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
        assert!(
            corps.expect("corps")["details"]
                .as_array()
                .expect("détails")
                .iter()
                .any(|detail| detail.as_str().is_some_and(|texte| texte.contains(extrait))),
            "détail attendu « {extrait} » absent"
        );
    }

    // Refus : code déjà pris dans le même tenant (409).
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "SURVEILLANT_ADJOINT",
            "Autre nom",
            "Code en double.",
            &["student.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{corps:?}");
    assert_eq!(corps.expect("corps")["code"], "ROLE_CODE_TAKEN");

    // Une seule ligne créée malgré tous les refus.
    let nombre: i64 = sqlx::query_scalar("SELECT count(*) FROM custom_roles WHERE tenant_id = $1")
        .bind(tenant.as_uuid())
        .fetch_one(&admin)
        .await?;
    assert_eq!(nombre, 1);

    // Défense en profondeur en base : un rôle de tenant ne peut contenir de
    // permission globale SaaS (le CHECK `permission_global = false` est évalué
    // avant la FK composite, donc `23514`), ni citer un code SaaS avec le
    // drapeau `false` (FK composite → `23503`).
    let role_uuid = Uuid::parse_str(&role_id)?;
    let check_global = sqlx::query(
        "INSERT INTO custom_role_permissions
             (id, tenant_id, role_id, permission_code, permission_global)
         VALUES ($1, $2, $3, 'saas.tenant.read', true)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(role_uuid)
    .execute(&admin)
    .await
    .expect_err("permission globale SaaS acceptée dans un rôle personnalisé");
    assert_eq!(code_sqlstate(&check_global).as_deref(), Some("23514"));

    let fk_saas = sqlx::query(
        "INSERT INTO custom_role_permissions
             (id, tenant_id, role_id, permission_code, permission_global)
         VALUES ($1, $2, $3, 'saas.tenant.read', false)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(role_uuid)
    .execute(&admin)
    .await
    .expect_err("permission SaaS sans drapeau global acceptée");
    assert_eq!(code_sqlstate(&fk_saas).as_deref(), Some("23503"));

    let check_tenant_global = sqlx::query(
        "INSERT INTO custom_role_permissions
             (id, tenant_id, role_id, permission_code, permission_global)
         VALUES ($1, $2, $3, 'student.read', true)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(role_uuid)
    .execute(&admin)
    .await
    .expect_err("permission de tenant avec drapeau global acceptée");
    assert_eq!(
        code_sqlstate(&check_tenant_global).as_deref(),
        Some("23514")
    );

    for code_reserve in ["DIRECTEUR", "SUPER_ADMIN", "SUPER_COMPTABLE"] {
        let erreur = sqlx::query(
            "INSERT INTO custom_roles
                 (id, tenant_id, code, name, description, created_by, updated_by)
             VALUES ($1, $2, $3, 'Nom libre', 'Description libre.', $4, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant.as_uuid())
        .bind(code_reserve)
        .bind(user)
        .execute(&admin)
        .await
        .expect_err("code réservé accepté dans custom_roles");
        assert_eq!(
            code_sqlstate(&erreur).as_deref(),
            Some("23514"),
            "CHECK attendue pour {code_reserve} : {erreur:?}"
        );
    }

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_modification_et_les_basculements_sont_audites() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (tenant, user, _email, jeton) =
        preparer_tenant_et_session(&admin, &state, "roles-audit").await?;

    // Création auditée.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "SURVEILLANT_ADJOINT",
            "Surveillant adjoint",
            "Surveillance des présences.",
            &["attendance.read", "student.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_id = corps.expect("création")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();

    // Modification : nom, description et permissions (ajout + retrait).
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        Some(json!({
            "code": "SURVEILLANT_ADJOINT",
            "name": "Surveillant des études",
            "description": "Surveillance des présences et saisie.",
            "permissions": ["attendance.create", "attendance.read"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "modification : {corps:?}");
    let role = &corps.expect("corps")["role"];
    assert_eq!(role["name"], "Surveillant des études");
    assert_eq!(
        role["permissions"],
        json!(["attendance.create", "attendance.read"])
    );

    let version: i64 = sqlx::query_scalar("SELECT version FROM custom_roles WHERE id = $1")
        .bind(Uuid::parse_str(&role_id)?)
        .fetch_one(&admin)
        .await?;
    assert_eq!(version, 2, "version incrémentée à la modification");

    // Code immuable : un code différent est refusé.
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        Some(json!({
            "code": "AUTRE_CODE",
            "name": "Surveillant des études",
            "description": "Surveillance des présences et saisie.",
            "permissions": ["attendance.read"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
    assert!(
        corps.expect("corps")["details"]
            .as_array()
            .expect("détails")
            .iter()
            .any(|detail| detail
                .as_str()
                .is_some_and(|texte| texte.contains("n'est pas modifiable")))
    );

    // Modification invalide : nom système, permission SaaS.
    for (payload, extrait) in [
        (
            json!({
                "name": "Directeur",
                "description": "Nom réservé.",
                "permissions": ["attendance.read"],
            }),
            "Ce nom est réservé à un rôle système",
        ),
        (
            json!({
                "name": "Surveillant des études",
                "description": "Permission SaaS.",
                "permissions": ["attendance.read", "saas.tenant.read"],
            }),
            "plateforme SaaS",
        ),
    ] {
        let (status, corps) = envoyer(
            &app,
            "PUT",
            &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
            Some(&jeton),
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
        assert!(
            corps.expect("corps")["details"]
                .as_array()
                .expect("détails")
                .iter()
                .any(|detail| detail.as_str().is_some_and(|texte| texte.contains(extrait))),
            "détail attendu « {extrait} » absent"
        );
    }

    // Désactivation, idempotence, activation, idempotence.
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}/deactivate"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["role"]["active"], false);

    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}/deactivate"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["role"]["active"], false);

    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}/activate"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["role"]["active"], true);

    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}/activate"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["role"]["active"], true);

    // Journal d'audit : une entrée par création, modification et transition
    // effective (aucune entrée pour les basculements sans changement).
    type LigneAudit = (
        String,
        String,
        Option<Uuid>,
        String,
        Option<Uuid>,
        Option<String>,
    );
    let audits: Vec<LigneAudit> = sqlx::query_as(
        "SELECT action, resource_type, resource_id, metadata::text, actor_user_id, request_id
             FROM audit_events
             WHERE tenant_id = $1 AND resource_type = 'custom_role'
             ORDER BY action",
    )
    .bind(tenant.as_uuid())
    .fetch_all(&admin)
    .await?;

    let mut compte: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (action, resource_type, resource_id, metadata_texte, acteur, request_id) in &audits {
        let metadata: Value = serde_json::from_str(metadata_texte).expect("métadonnées JSON");
        assert_eq!(resource_type, "custom_role");
        assert_eq!(resource_id.map(|id| id.to_string()), Some(role_id.clone()));
        assert_eq!(*acteur, Some(user));
        assert!(request_id.as_deref().is_some_and(|v| !v.is_empty()));
        assert_eq!(metadata["code"], "SURVEILLANT_ADJOINT");
        *compte.entry(action.clone()).or_default() += 1;

        match action.as_str() {
            "iam.role_created" => {
                assert_eq!(
                    metadata["permissions"],
                    json!(["attendance.read", "student.read"])
                );
                assert_eq!(metadata["permission_count"], 2);
            }
            "iam.role_updated" => {
                assert_eq!(metadata["permissions_added"], json!(["attendance.create"]));
                assert_eq!(metadata["permissions_removed"], json!(["student.read"]));
                assert_eq!(
                    metadata["permissions"],
                    json!(["attendance.create", "attendance.read"])
                );
                assert_eq!(metadata["name"], "Surveillant des études");
            }
            "iam.role_activated" | "iam.role_deactivated" => {
                assert_eq!(metadata["name"], "Surveillant des études");
            }
            autre => panic!("action d'audit inattendue : {autre}"),
        }
    }
    assert_eq!(compte.get("iam.role_created"), Some(&1));
    assert_eq!(compte.get("iam.role_updated"), Some(&1));
    assert_eq!(compte.get("iam.role_deactivated"), Some(&1));
    assert_eq!(compte.get("iam.role_activated"), Some(&1));

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_role_utilise_peut_etre_desactive_mais_pas_supprime_sans_controle() -> anyhow::Result<()>
{
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (tenant, user, _email, jeton) =
        preparer_tenant_et_session(&admin, &state, "roles-utilise").await?;

    // Rôle utilisé par une invitation en attente.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "SURVEILLANT_ADJOINT",
            "Surveillant adjoint",
            "Surveillance des présences.",
            &["attendance.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_id = corps.expect("création")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();

    let suffixe = Uuid::now_v7().simple().to_string();
    let requete = Request::builder()
        .method("POST")
        .uri(CHEMIN_INVITATIONS)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {jeton}"))
        .body(Body::from(
            json!({
                "email": format!("adjoint-{suffixe}@example.rdc"),
                "role_code": "SURVEILLANT_ADJOINT",
            })
            .to_string(),
        ))
        .expect("requête d'invitation valide");
    let (status, corps) = lire_reponse(app.clone().oneshot(requete).await.expect("réponse")).await;
    assert_eq!(status, StatusCode::CREATED, "invitation : {corps:?}");

    // Le rôle est signalé utilisé.
    let (status, corps) =
        envoyer(&app, "GET", CHEMIN_ROLES_PERSONNALISES, Some(&jeton), None).await;
    assert_eq!(status, StatusCode::OK);
    let roles = corps.expect("liste")["roles"]
        .as_array()
        .expect("roles")
        .clone();
    assert_eq!(roles[0]["used"], true);
    assert_eq!(roles[0]["used_count"], 1);

    // Donné directement à un membre, sans invitation, il compte aussi.
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
         SELECT gen_random_uuid(), tenant_id, id, 'custom', $1, user_id
           FROM tenant_memberships WHERE tenant_id = $2 AND user_id = $3",
    )
    .bind(Uuid::parse_str(&role_id)?)
    .bind(tenant.as_uuid())
    .bind(user)
    .execute(&admin)
    .await?;
    let (_, corps) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(corps.expect("rôle")["role"]["used_count"], 2);
    sqlx::query("DELETE FROM membership_role_assignments WHERE custom_role_id = $1")
        .bind(Uuid::parse_str(&role_id)?)
        .execute(&admin)
        .await?;

    // Désactivation autorisée même utilisé.
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}/deactivate"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["role"]["active"], false);

    // Suppression sans contrôle : refusée (409 ROLE_IN_USE).
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{corps:?}");
    let corps = corps.expect("corps d'erreur");
    assert_eq!(corps["code"], "ROLE_IN_USE");
    assert!(
        corps["details"]
            .as_array()
            .expect("détails")
            .iter()
            .any(|detail| detail
                .as_str()
                .is_some_and(|texte| texte.contains("1 invitation")))
    );

    // Confirmation erronée : refusée aussi.
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}?confirmer=AUTRE_CODE"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{corps:?}");
    assert_eq!(corps.expect("corps")["code"], "ROLE_IN_USE");

    // Le rôle existe toujours.
    let (status, _) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Confirmation explicite avec le code du rôle : suppression autorisée.
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}?confirmer=SURVEILLANT_ADJOINT"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{corps:?}");
    assert!(corps.is_none());

    let (status, corps) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps.expect("corps")["code"], "ROLE_NOT_FOUND");

    // La cascade a supprimé les lignes de permissions du rôle.
    let permissions_restantes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_role_permissions WHERE role_id = $1")
            .bind(Uuid::parse_str(&role_id)?)
            .fetch_one(&admin)
            .await?;
    assert_eq!(permissions_restantes, 0);

    // Audit de la suppression : rôle utilisé confirmé explicitement.
    let metadata_texte: String = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.role_deleted' AND resource_id = $2",
    )
    .bind(tenant.as_uuid())
    .bind(Uuid::parse_str(&role_id)?)
    .fetch_one(&admin)
    .await?;
    let metadata: Value = serde_json::from_str(&metadata_texte)?;
    assert_eq!(metadata["was_used"], true);
    assert_eq!(metadata["used_count"], 1);
    assert_eq!(metadata["code"], "SURVEILLANT_ADJOINT");
    assert_eq!(metadata["permissions"], json!(["attendance.read"]));

    // Rôle libre (aucune invitation) : suppression directe acceptée.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "ROLE_LIBRE",
            "Rôle libre",
            "Rôle inutilisé.",
            &["library.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_libre = corps.expect("création")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_libre}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{corps:?}");

    // Une invitation révoquée ne rend pas le rôle « utilisé ».
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "ROLE_HISTORIQUE",
            "Rôle historique",
            "Référencé par une invitation révoquée.",
            &["library.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_historique = corps.expect("création")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();
    sqlx::query(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at, revoked_at)
         VALUES ($1, $2, $3, 'ROLE_HISTORIQUE', $4, 'revoked', $5,
                 now() + interval '1 hour', now())",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(format!("revoque-{suffixe}@example.rdc"))
    .bind(format!("{:064x}", Uuid::new_v4().as_u128()))
    .bind(user)
    .execute(&admin)
    .await?;
    let (status, corps) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_historique}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    assert_eq!(corps.expect("corps")["role"]["used"], false);
    let (status, _) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_historique}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_roles_personnalises_sont_isoles_par_tenant() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (tenant_a, _user_a, _email_a, jeton_a) =
        preparer_tenant_et_session(&admin, &state, "roles-iso-a").await?;
    let (tenant_b, _user_b, _email_b, jeton_b) =
        preparer_tenant_et_session(&admin, &state, "roles-iso-b").await?;

    // Le même code peut exister dans deux tenants (unique par tenant).
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton_a),
        Some(corps_role(
            "SURVEILLANT_ADJOINT",
            "Surveillant adjoint A",
            "Rôle du tenant A.",
            &["attendance.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_a = corps.expect("création A")["role"]["id"]
        .as_str()
        .expect("id A")
        .to_string();

    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton_b),
        Some(corps_role(
            "SURVEILLANT_ADJOINT",
            "Surveillant adjoint B",
            "Rôle du tenant B.",
            &["attendance.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_b = corps.expect("création B")["role"]["id"]
        .as_str()
        .expect("id B")
        .to_string();
    assert_ne!(role_a, role_b);

    // Chaque liste ne voit que son propre rôle.
    let (_, corps_a) = envoyer(
        &app,
        "GET",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton_a),
        None,
    )
    .await;
    let roles_a = corps_a.expect("liste A")["roles"]
        .as_array()
        .expect("roles")
        .clone();
    assert_eq!(roles_a.len(), 1);
    assert_eq!(roles_a[0]["id"], role_a.as_str());
    let (_, corps_b) = envoyer(
        &app,
        "GET",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton_b),
        None,
    )
    .await;
    let roles_b = corps_b.expect("liste B")["roles"]
        .as_array()
        .expect("roles")
        .clone();
    assert_eq!(roles_b.len(), 1);
    assert_eq!(roles_b[0]["id"], role_b.as_str());

    // Accès par identifiant d'un autre tenant : 404 sans données.
    for (methode, uri, corps) in [
        (
            "GET",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_a}"),
            None,
        ),
        (
            "PUT",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_a}"),
            Some(json!({
                "name": "Piraté",
                "description": "Tentative inter-tenant.",
                "permissions": ["student.read"],
            })),
        ),
        (
            "DELETE",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_a}"),
            None,
        ),
        (
            "POST",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_a}/deactivate"),
            None,
        ),
        (
            "POST",
            format!("{CHEMIN_ROLES_PERSONNALISES}/{role_a}/activate"),
            None,
        ),
    ] {
        let (status, corps) = envoyer(&app, methode, &uri, Some(&jeton_b), corps).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{methode} {uri} depuis B → {corps:?}"
        );
        let corps = corps.expect("corps d'erreur");
        assert_eq!(corps["code"], "ROLE_NOT_FOUND");
        assert_eq!(
            corps["message"],
            "Le rôle personnalisé demandé est introuvable."
        );
    }

    // Le rôle du tenant A est intact.
    let (nom_a, actif_a, code_a): (String, bool, String) = sqlx::query_as(
        "SELECT name, active, code FROM custom_roles WHERE id = $1 AND tenant_id = $2",
    )
    .bind(Uuid::parse_str(&role_a)?)
    .bind(tenant_a.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(nom_a, "Surveillant adjoint A");
    assert!(actif_a);
    assert_eq!(code_a, "SURVEILLANT_ADJOINT");
    let count_a: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM custom_role_permissions WHERE role_id = $1 AND tenant_id = $2",
    )
    .bind(Uuid::parse_str(&role_a)?)
    .bind(tenant_a.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(count_a, 1);

    // Aucune trace d'audit inter-tenant.
    let audits_b: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE tenant_id = $1 AND resource_type = 'custom_role'",
    )
    .bind(tenant_b.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(
        audits_b, 1,
        "seule la création du rôle B est auditée chez B"
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_portee_d_un_role_cible_les_six_types_et_filtre_les_listes() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (tenant, _user, _email, jeton) =
        preparer_tenant_et_session(&admin, &state, "roles-portee").await?;

    // Rôle de portée « Établissement » (aucune cible).
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role(
            "SURVEILLANT_GENERAL",
            "Surveillant général",
            "Couvre tout l'établissement.",
            &["attendance.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_etablissement = &corps.expect("création établissement")["role"];
    let id_etablissement = role_etablissement["id"]
        .as_str()
        .expect("id établissement")
        .to_string();
    assert_eq!(role_etablissement["scope"], "tenant");
    assert_eq!(role_etablissement["scopes"], json!([]));

    // Refus de validation des portées mal formées (AC1).
    let id_classe = Uuid::now_v7();
    for (scopes, extrait) in [
        (json!("grade"), "liste de cibles"),
        (json!([{ "type": "tenant" }]), "n'est pas autorisé"),
        (json!([{ "type": "subject" }]), "est invalide"),
        (
            json!([{ "type": "grade", "id": "pas-un-uuid" }]),
            "n'est pas un identifiant valide",
        ),
        (
            json!([{ "type": "grade", "id": 12 }]),
            "n'est pas un identifiant valide",
        ),
        (
            json!([{ "type": "grade" }, { "type": "grade" }]),
            "figure plusieurs fois",
        ),
        (
            json!([{ "type": "grade", "id": null }, { "type": "grade" }]),
            "figure plusieurs fois",
        ),
        (
            json!([{ "type": "grade", "cible": "x" }]),
            "n'accepte que les champs type et id",
        ),
        (json!(["grade"]), "Chaque portée doit préciser un type"),
        (json!([{}]), "Chaque portée doit préciser un type"),
    ] {
        let (status, corps) = envoyer(
            &app,
            "POST",
            CHEMIN_ROLES_PERSONNALISES,
            Some(&jeton),
            Some(corps_role_avec_portees(
                "ROLE_PORTEE_INVALIDE",
                "Portée invalide",
                "Tentative invalide.",
                &["attendance.read"],
                scopes,
            )),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
        assert_eq!(corps.as_ref().expect("corps")["code"], "VALIDATION_ERROR");
        assert!(
            corps.expect("corps")["details"]
                .as_array()
                .expect("détails")
                .iter()
                .any(|detail| detail.as_str().is_some_and(|texte| texte.contains(extrait))),
            "détail attendu « {extrait} » absent"
        );
    }
    let invalides: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_roles WHERE code = 'ROLE_PORTEE_INVALIDE'")
            .fetch_one(&admin)
            .await?;
    assert_eq!(invalides, 0, "aucun rôle invalide ne doit être créé");

    // Création valide : les six types de portée, avec ou sans identifiant.
    let id_campus = Uuid::now_v7();
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role_avec_portees(
            "ENSEIGNANT_LIMITE",
            "Enseignant limité",
            "Portée sur plusieurs cibles de l'établissement.",
            &["attendance.read", "student.read"],
            json!([
                { "type": "class", "id": id_classe },
                { "type": "campus", "id": id_campus },
                { "type": "education_level" },
                { "type": "school" },
                { "type": "section", "id": id_classe },
                { "type": "grade" },
            ]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role = &corps.expect("création portée")["role"];
    let role_restreint = role["id"].as_str().expect("id portée").to_string();
    assert_eq!(role["scope"], "restricted");
    assert_eq!(
        role["scopes"],
        json!([
            { "type": "school", "id": null },
            { "type": "campus", "id": id_campus },
            { "type": "education_level", "id": null },
            { "type": "grade", "id": null },
            { "type": "section", "id": id_classe },
            { "type": "class", "id": id_classe },
        ]),
        "portées triées par type puis identifiant"
    );

    // Persistance des portées sous le tenant courant.
    let lignes: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT scope_type, scope_id
         FROM custom_role_scopes
         WHERE role_id = $1 AND tenant_id = $2
         ORDER BY scope_type, scope_id NULLS FIRST",
    )
    .bind(Uuid::parse_str(&role_restreint)?)
    .bind(tenant.as_uuid())
    .fetch_all(&admin)
    .await?;
    assert_eq!(
        lignes,
        vec![
            ("campus".to_string(), Some(id_campus)),
            ("class".to_string(), Some(id_classe)),
            ("education_level".to_string(), None),
            ("grade".to_string(), None),
            ("school".to_string(), None),
            ("section".to_string(), Some(id_classe)),
        ]
    );

    // Le détail expose les portées.
    let (status, corps) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_restreint}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let detail = &corps.expect("détail")["role"];
    assert_eq!(detail["scope"], "restricted");
    assert_eq!(detail["scopes"][0], json!({ "type": "school", "id": null }));

    // Filtrage serveur de la liste par cible de portée (AC2).
    let tous = ids_roles(&app, &jeton, CHEMIN_ROLES_PERSONNALISES).await;
    assert_eq!(tous.len(), 2);
    assert!(tous.contains(&id_etablissement) && tous.contains(&role_restreint));

    let autre_campus = Uuid::now_v7();
    let autre_classe = Uuid::now_v7();
    let autre_grade = Uuid::now_v7();
    for (requete, restreint_attendu) in [
        ("?scope_type=school".to_string(), true),
        (format!("?scope_type=campus&scope_id={id_campus}"), true),
        (format!("?scope_type=campus&scope_id={autre_campus}"), false),
        ("?scope_type=education_level".to_string(), true),
        // Une portée de type sans identifiant couvre toute entité de ce type.
        (format!("?scope_type=grade&scope_id={autre_grade}"), true),
        (format!("?scope_type=class&scope_id={id_classe}"), true),
        (format!("?scope_type=class&scope_id={autre_classe}"), false),
        ("?scope_type=section".to_string(), true),
        (
            format!("?scope_type=section&scope_id={autre_classe}"),
            false,
        ),
    ] {
        let ids = ids_roles(
            &app,
            &jeton,
            &format!("{CHEMIN_ROLES_PERSONNALISES}{requete}"),
        )
        .await;
        assert!(
            ids.contains(&id_etablissement),
            "{requete} exclut le rôle Établissement"
        );
        assert_eq!(
            ids.contains(&role_restreint),
            restreint_attendu,
            "{requete} : rôle restreint présent attendu = {restreint_attendu}"
        );
        assert_eq!(ids.len(), if restreint_attendu { 2 } else { 1 });
    }

    // Filtre invalide : 422 détaillé.
    for (requete, extrait) in [
        ("?scope_type=tenant".to_string(), "est invalide"),
        (
            "?scope_type=grade&scope_id=pas-un-uuid".to_string(),
            "n'est pas un identifiant valide",
        ),
        (
            format!("?scope_id={id_classe}"),
            "obligatoire pour filtrer par identifiant",
        ),
    ] {
        let (status, corps) = envoyer(
            &app,
            "GET",
            &format!("{CHEMIN_ROLES_PERSONNALISES}{requete}"),
            Some(&jeton),
            None,
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{requete} : {corps:?}"
        );
        assert!(
            corps.expect("corps")["details"]
                .as_array()
                .expect("détails")
                .iter()
                .any(|detail| detail.as_str().is_some_and(|texte| texte.contains(extrait))),
            "détail attendu « {extrait} » absent pour {requete}"
        );
    }

    // Modification des portées : remplacement complet (DELETE + INSERT).
    let id_niveau = Uuid::now_v7();
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_restreint}"),
        Some(&jeton),
        Some(json!({
            "name": "Enseignant limité",
            "description": "Portée resserrée sur un niveau et un grade.",
            "permissions": ["attendance.read", "student.read"],
            "scopes": [
                { "type": "education_level", "id": id_niveau },
                { "type": "grade", "id": null },
            ],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let role_maj = &corps.expect("modification portée")["role"];
    assert_eq!(role_maj["scope"], "restricted");
    assert_eq!(
        role_maj["scopes"],
        json!([
            { "type": "education_level", "id": id_niveau },
            { "type": "grade", "id": null },
        ])
    );
    let apres_maj: Vec<(String, Option<Uuid>)> =
        sqlx::query_as("SELECT scope_type, scope_id FROM custom_role_scopes WHERE role_id = $1")
            .bind(Uuid::parse_str(&role_restreint)?)
            .fetch_all(&admin)
            .await?;
    let mut apres_maj = apres_maj;
    apres_maj.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        apres_maj,
        vec![
            ("education_level".to_string(), Some(id_niveau)),
            ("grade".to_string(), None),
        ]
    );

    // Le filtre suit la nouvelle portée : un autre campus et un autre niveau
    // n'incluent plus le rôle restreint.
    let ids_campus = ids_roles(
        &app,
        &jeton,
        &format!("{CHEMIN_ROLES_PERSONNALISES}?scope_type=campus&scope_id={id_campus}"),
    )
    .await;
    assert_eq!(ids_campus, vec![id_etablissement.clone()]);
    let ids_niveau = ids_roles(
        &app,
        &jeton,
        &format!("{CHEMIN_ROLES_PERSONNALISES}?scope_type=education_level&scope_id={id_niveau}"),
    )
    .await;
    assert_eq!(ids_niveau.len(), 2);
    let ids_autre_niveau = ids_roles(
        &app,
        &jeton,
        &format!(
            "{CHEMIN_ROLES_PERSONNALISES}?scope_type=education_level&scope_id={}",
            Uuid::now_v7()
        ),
    )
    .await;
    assert_eq!(ids_autre_niveau, vec![id_etablissement.clone()]);

    // Sans champ `scopes` en modification : retour à la portée « Établissement ».
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_restreint}"),
        Some(&jeton),
        Some(json!({
            "name": "Enseignant limité",
            "description": "Retour à la portée Établissement.",
            "permissions": ["attendance.read"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let role_tenant = &corps.expect("retour portée tenant")["role"];
    assert_eq!(role_tenant["scope"], "tenant");
    assert_eq!(role_tenant["scopes"], json!([]));
    let restantes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_role_scopes WHERE role_id = $1")
            .bind(Uuid::parse_str(&role_restreint)?)
            .fetch_one(&admin)
            .await?;
    assert_eq!(restantes, 0);
    let ids_apres = ids_roles(
        &app,
        &jeton,
        &format!("{CHEMIN_ROLES_PERSONNALISES}?scope_type=campus&scope_id={autre_campus}"),
    )
    .await;
    assert_eq!(ids_apres.len(), 2);

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_modifications_de_portee_sont_auditees_et_contraintes_en_base() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (tenant, user, _email, jeton) =
        preparer_tenant_et_session(&admin, &state, "roles-portee-audit").await?;
    let id_grade = Uuid::now_v7();
    let id_classe = Uuid::now_v7();

    // Création avec portée : l'audit de création contient les portées.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role_avec_portees(
            "SURVEILLANT_ZONE",
            "Surveillant zone",
            "Surveillance limitée à un grade.",
            &["attendance.read"],
            json!([{ "type": "grade", "id": id_grade }]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_id = corps.expect("création")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();

    // Modification de portée : grade → classe.
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        Some(json!({
            "name": "Surveillant zone",
            "description": "Surveillance limitée à une classe.",
            "permissions": ["attendance.read"],
            "scopes": [{ "type": "class", "id": id_classe }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");

    // Modification sans changement de portée : aucune entrée dédiée.
    let (status, _) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        Some(json!({
            "name": "Surveillant de classe",
            "description": "Surveillance limitée à une classe.",
            "permissions": ["attendance.read"],
            "scopes": [{ "type": "class", "id": id_classe }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    type LigneAuditRole = (String, String, String);
    let audits: Vec<LigneAuditRole> = sqlx::query_as(
        "SELECT action, metadata::text, request_id
         FROM audit_events
         WHERE tenant_id = $1 AND resource_type = 'custom_role' AND resource_id = $2
         ORDER BY created_at, id",
    )
    .bind(tenant.as_uuid())
    .bind(Uuid::parse_str(&role_id)?)
    .fetch_all(&admin)
    .await?;

    let mut par_action: std::collections::BTreeMap<String, Vec<Value>> =
        std::collections::BTreeMap::new();
    for (action, metadata_texte, request_id) in &audits {
        assert!(!request_id.is_empty(), "request_id absent pour {action}");
        par_action
            .entry(action.clone())
            .or_default()
            .push(serde_json::from_str(metadata_texte)?);
    }
    assert_eq!(par_action.get("iam.role_created").map(Vec::len), Some(1));
    assert_eq!(par_action.get("iam.role_updated").map(Vec::len), Some(2));
    assert_eq!(
        par_action.get("iam.role_scope_updated").map(Vec::len),
        Some(1),
        "une entrée de portée par modification effective"
    );

    let creation = &par_action["iam.role_created"][0];
    assert_eq!(
        creation["scopes"],
        json!([{ "type": "grade", "id": id_grade }])
    );
    assert_eq!(creation["scope_count"], 1);

    let modifs = &par_action["iam.role_updated"];
    let avec_changement = modifs
        .iter()
        .find(|metadata| metadata["name"] == "Surveillant zone")
        .expect("modification avec changement de portée");
    assert_eq!(
        avec_changement["scopes"],
        json!([{ "type": "class", "id": id_classe }])
    );
    assert_eq!(
        avec_changement["scopes_added"],
        json!([{ "type": "class", "id": id_classe }])
    );
    assert_eq!(
        avec_changement["scopes_removed"],
        json!([{ "type": "grade", "id": id_grade }])
    );
    assert_eq!(avec_changement["scope_count"], 1);
    let sans_changement = modifs
        .iter()
        .find(|metadata| metadata["name"] == "Surveillant de classe")
        .expect("modification sans changement de portée");
    assert_eq!(sans_changement["scopes_added"], json!([]));
    assert_eq!(sans_changement["scopes_removed"], json!([]));

    let portee = &par_action["iam.role_scope_updated"][0];
    assert_eq!(portee["code"], "SURVEILLANT_ZONE");
    assert_eq!(portee["name"], "Surveillant zone");
    assert_eq!(
        portee["previous_scopes"],
        json!([{ "type": "grade", "id": id_grade }])
    );
    assert_eq!(
        portee["scopes"],
        json!([{ "type": "class", "id": id_classe }])
    );
    assert_eq!(
        portee["scopes_added"],
        json!([{ "type": "class", "id": id_classe }])
    );
    assert_eq!(
        portee["scopes_removed"],
        json!([{ "type": "grade", "id": id_grade }])
    );
    assert_eq!(portee["scope_count"], 1);

    // Retour à la portée « Établissement » : deuxième entrée de portée.
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton),
        Some(json!({
            "name": "Surveillant de classe",
            "description": "Retour à la portée Établissement.",
            "permissions": ["attendance.read"],
            "scopes": [],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let dernier: (String, String) = sqlx::query_as(
        "SELECT metadata::text, action
         FROM audit_events
         WHERE tenant_id = $1 AND resource_type = 'custom_role'
           AND resource_id = $2 AND action = 'iam.role_scope_updated'
         ORDER BY created_at DESC, id DESC
         LIMIT 1",
    )
    .bind(tenant.as_uuid())
    .bind(Uuid::parse_str(&role_id)?)
    .fetch_one(&admin)
    .await?;
    let metadata_dernier: Value = serde_json::from_str(&dernier.0)?;
    assert_eq!(dernier.1, "iam.role_scope_updated");
    assert_eq!(
        metadata_dernier["previous_scopes"],
        json!([{ "type": "class", "id": id_classe }])
    );
    assert_eq!(metadata_dernier["scopes"], json!([]));
    assert_eq!(
        metadata_dernier["scopes_removed"],
        json!([{ "type": "class", "id": id_classe }])
    );
    assert_eq!(metadata_dernier["scope_count"], 0);

    // Suppression d'un rôle restreint : cascade des portées et audit.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role_avec_portees(
            "ROLE_PORTEE_SUPPR",
            "Rôle à supprimer",
            "Portée supprimée avec le rôle.",
            &["library.read"],
            json!([{ "type": "campus" }]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_suppr = corps.expect("création à supprimer")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let (status, corps) = envoyer(
        &app,
        "DELETE",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_suppr}"),
        Some(&jeton),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{corps:?}");
    let portees_supprimees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_role_scopes WHERE role_id = $1")
            .bind(Uuid::parse_str(&role_suppr)?)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        portees_supprimees, 0,
        "cascade des portées à la suppression"
    );
    let metadata_suppression_texte: String = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.role_deleted' AND resource_id = $2",
    )
    .bind(tenant.as_uuid())
    .bind(Uuid::parse_str(&role_suppr)?)
    .fetch_one(&admin)
    .await?;
    let metadata_suppression: Value = serde_json::from_str(&metadata_suppression_texte)?;
    assert_eq!(
        metadata_suppression["scopes"],
        json!([{ "type": "campus", "id": null }])
    );
    assert_eq!(metadata_suppression["scope_count"], 1);

    // Défense en profondeur en base : type inconnu refusé (CHECK), doublon
    // refusé (unicité NULLS NOT DISTINCT), portée d'un autre tenant refusée
    // par la clé étrangère composite.
    let role_uuid = Uuid::parse_str(&role_id)?;
    let type_invalide = sqlx::query(
        "INSERT INTO custom_role_scopes (id, tenant_id, role_id, scope_type, scope_id)
         VALUES ($1, $2, $3, 'matiere', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(role_uuid)
    .execute(&admin)
    .await
    .expect_err("type de portée inconnu accepté en base");
    assert_eq!(code_sqlstate(&type_invalide).as_deref(), Some("23514"));

    sqlx::query(
        "INSERT INTO custom_role_scopes (id, tenant_id, role_id, scope_type, scope_id)
         VALUES ($1, $2, $3, 'section', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(role_uuid)
    .execute(&admin)
    .await
    .context("insertion admin d'une portée de référence")?;
    let doublon = sqlx::query(
        "INSERT INTO custom_role_scopes (id, tenant_id, role_id, scope_type, scope_id)
         VALUES ($1, $2, $3, 'section', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(role_uuid)
    .execute(&admin)
    .await
    .expect_err("doublon de portée accepté en base");
    assert_eq!(code_sqlstate(&doublon).as_deref(), Some("23505"));

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant_b = creer_tenant(
        &admin,
        format!("roles-portee-b-{suffixe}"),
        "École Portée B",
    )
    .await?;
    let role_b = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO custom_roles
             (id, tenant_id, code, name, description, created_by, updated_by)
         VALUES ($1, $2, 'ROLE_PORTEE_B', 'Rôle portée B', 'Rôle de test.', $3, $3)",
    )
    .bind(role_b)
    .bind(tenant_b.as_uuid())
    .bind(user)
    .execute(&admin)
    .await
    .context("création du rôle du tenant B")?;
    let fk_inter_tenant = sqlx::query(
        "INSERT INTO custom_role_scopes (id, tenant_id, role_id, scope_type, scope_id)
         VALUES ($1, $2, $3, 'grade', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant.as_uuid())
    .bind(role_b)
    .execute(&admin)
    .await
    .expect_err("portée du tenant A rattachée à un rôle du tenant B");
    assert_eq!(code_sqlstate(&fk_inter_tenant).as_deref(), Some("23503"));

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_proprietaire_peut_attribuer_toutes_les_permissions_de_tenant() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (_tenant, _user, _email, jeton) =
        preparer_tenant_et_session(&admin, &state, "roles-escalade-owner").await?;

    // Catalogue : 91 permissions de tenant, toutes attribuables par le
    // propriétaire (équivalent PROMOTEUR, portée Établissement).
    let (status, corps) = envoyer(&app, "GET", "/api/v1/permissions", Some(&jeton), None).await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let corps = corps.expect("corps");
    let codes_catalogue: Vec<String> = corps["permissions"]
        .as_array()
        .expect("tableau permissions")
        .iter()
        .map(|permission| permission["code"].as_str().expect("code").to_string())
        .collect();
    assert_eq!(codes_catalogue.len(), 91);
    let attribuable = corps["attributable"]
        .as_array()
        .expect("tableau attributable");
    let codes_attribuables: Vec<String> = attribuable
        .iter()
        .map(|code| code.as_str().expect("code attribuable").to_string())
        .collect();
    assert_eq!(
        codes_attribuables, codes_catalogue,
        "le propriétaire détient toutes les permissions de tenant, triées"
    );
    assert!(
        codes_attribuables
            .iter()
            .all(|code| !est_permission_saas(code)),
        "aucune permission SaaS attribuable"
    );

    // Création d'un rôle restreint à une portée : la portée de l'acteur
    // (Établissement) couvre toute cible restreinte.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton),
        Some(corps_role_avec_portees(
            "SURVEILLANT_CAMPUS",
            "Surveillant de campus",
            "Surveillance limitée à un campus.",
            &["attendance.read", "student.read"],
            json!([{ "type": "campus", "id": "0195f0a0-0000-7000-8000-0000000000a1" }]),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "création : {corps:?}");
    let role = &corps.expect("corps")["role"];
    assert_eq!(role["scope"], "restricted");
    assert_eq!(
        role["permissions"],
        json!(["attendance.read", "student.read"])
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_membre_sans_droit_ne_peut_pas_attribuer_de_permissions() -> anyhow::Result<()> {
    let Contexte { admin, state, app } = preparer_contexte().await?;
    let (tenant, _proprietaire, _email, jeton_proprietaire) =
        preparer_tenant_et_session(&admin, &state, "roles-escalade").await?;

    // Le propriétaire crée un rôle de référence.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton_proprietaire),
        Some(corps_role(
            "AIDE_BIBLIO",
            "Aide bibliothèque",
            "Prêt et retour des ouvrages.",
            &["library.read"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_id = corps.expect("création")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let role_uuid = Uuid::parse_str(&role_id)?;

    // Un second utilisateur, membre actif non propriétaire, sans rôle : il ne
    // peut même pas lire le catalogue (US-03-06, gating `role.read`).
    let suffixe = Uuid::now_v7().simple().to_string();
    let mot_de_passe = "MotDePasseRolesPerso2026";
    let email_membre = format!("membre-{suffixe}@example.rdc");
    let membre = creer_utilisateur(&admin, &email_membre, mot_de_passe).await?;
    creer_appartenance(&admin, tenant, membre, false).await?;
    let jeton_membre = connecter(&app, &email_membre, mot_de_passe).await;
    let (status, corps) = envoyer(
        &app,
        "GET",
        "/api/v1/permissions",
        Some(&jeton_membre),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{corps:?}");
    assert_eq!(corps.expect("corps")["code"], "FORBIDDEN");

    // Le propriétaire lui attribue un rôle personnalisé ne contenant que les
    // permissions de gestion des rôles (pas les permissions métier) : le
    // catalogue devient lisible mais l'anti-escalade reste la seule barrière.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton_proprietaire),
        Some(corps_role(
            "GESTION_ROLES",
            "Gestion des rôles",
            "Lecture et création des rôles personnalisés.",
            &["role.read", "role.create", "role.update"],
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let role_gestion_id = corps.expect("création")["role"]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("/api/v1/users/{membre}/roles"),
        Some(&jeton_proprietaire),
        Some(json!({ "custom_role_id": role_gestion_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "attribution : {corps:?}");

    // Catalogue : les 91 permissions sont visibles, seules celles détenues
    // sont attribuables.
    let (status, corps) = envoyer(
        &app,
        "GET",
        "/api/v1/permissions",
        Some(&jeton_membre),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let corps = corps.expect("corps");
    assert_eq!(
        corps["permissions"]
            .as_array()
            .expect("tableau permissions")
            .len(),
        91
    );
    assert_eq!(
        corps["attributable"],
        json!(["role.create", "role.read", "role.update"])
    );

    // Tentative de création : refusée 403, expliquée sans exposer les droits.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_ROLES_PERSONNALISES,
        Some(&jeton_membre),
        Some(corps_role(
            "AIDE_ETUDES",
            "Aide études",
            "Suivi des élèves.",
            &["student.read"],
        )),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "création refusée : {corps:?}"
    );
    let corps = corps.expect("corps");
    assert_eq!(corps["code"], "PRIVILEGE_ESCALATION");
    assert_eq!(
        corps["message"],
        "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale."
    );
    assert_eq!(
        corps["details"],
        json!(["permissions : Un rôle ne peut contenir que des permissions que vous détenez."])
    );
    assert!(
        !corps.to_string().contains("student.read"),
        "le refus ne doit pas exposer les permissions en cause : {corps}"
    );

    let nombre: i64 = sqlx::query_scalar(
        "SELECT count(*)
         FROM custom_roles
         WHERE tenant_id = $1 AND code = 'AIDE_ETUDES'",
    )
    .bind(tenant.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(nombre, 0, "aucun rôle ne doit être créé lors d'un refus");

    // Modification du rôle existant : refusée tant que le rôle résultant
    // contient des permissions non détenues.
    let (status, corps) = envoyer(
        &app,
        "PUT",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton_membre),
        Some(json!({
            "name": "Aide bibliothèque élargie",
            "description": "Prêt, retour et suivi des élèves.",
            "permissions": ["library.read", "student.read"],
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "modification refusée : {corps:?}"
    );
    let corps = corps.expect("corps");
    assert_eq!(corps["code"], "PRIVILEGE_ESCALATION");
    assert!(
        !corps.to_string().contains("student.read") && !corps.to_string().contains("library.read"),
        "le refus ne doit pas exposer les permissions en cause : {corps}"
    );

    // Le rôle est resté intact.
    let (status, corps) = envoyer(
        &app,
        "GET",
        &format!("{CHEMIN_ROLES_PERSONNALISES}/{role_id}"),
        Some(&jeton_proprietaire),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{corps:?}");
    let role = &corps.expect("corps")["role"];
    assert_eq!(role["name"], "Aide bibliothèque");
    assert_eq!(role["permissions"], json!(["library.read"]));

    // Les deux tentatives sont auditées, sans effet sur les rôles.
    let refus: Vec<(Option<Uuid>, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT actor_user_id, resource_id, metadata::text
         FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.privilege_escalation_refused'
         ORDER BY resource_id NULLS FIRST",
    )
    .bind(tenant.as_uuid())
    .fetch_all(&admin)
    .await?;
    assert_eq!(
        refus.len(),
        2,
        "chaque tentative doit être auditée : {refus:?}"
    );

    let mut creation = false;
    let mut modification = false;
    for (acteur, resource_id, metadata_texte) in &refus {
        assert_eq!(*acteur, Some(membre));
        let metadata: Value = serde_json::from_str(metadata_texte).expect("métadonnées JSON");
        assert_eq!(metadata["scope_exceeded"], false);
        match resource_id {
            None => {
                creation = true;
                assert_eq!(metadata["code"], "AIDE_ETUDES");
                assert_eq!(metadata["permissions"], json!(["student.read"]));
                assert_eq!(metadata["permissions_not_held"], json!(["student.read"]));
                assert_eq!(metadata["scopes"], json!([]));
            }
            Some(id) => {
                modification = true;
                assert_eq!(*id, role_uuid);
                assert_eq!(metadata["code"], "AIDE_BIBLIO");
                assert_eq!(
                    metadata["permissions"],
                    json!(["library.read", "student.read"])
                );
                assert_eq!(
                    metadata["permissions_not_held"],
                    json!(["library.read", "student.read"])
                );
            }
        }
    }
    assert!(creation, "refus de création non audité");
    assert!(modification, "refus de modification non audité");

    Ok(())
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn modifier_ou_reactiver_un_role_sensible_demande_de_confirmer_son_identite() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let confirmee = banc.confirmation(&banc.directeur);
    let avec = [("X-Step-Up-Token", confirmee.as_str())];
    let appeler = async |methode: &str,
                         suite: &str,
                         permissions: Option<&[&str]>,
                         entetes: &[(&str, &str)]| {
        let corps = permissions
            .map(|codes| corps_role("ACCUEIL_CAISSE", "Accueil", "Accueil des familles.", codes));
        let chemin = format!("{CHEMIN_ROLES_PERSONNALISES}{suite}");
        let jeton = Some(banc.directeur.jeton.as_str());
        let corps =
            crate::test_support::avec_version_lue(&banc.app, methode, &chemin, jeton, corps).await;
        banc.appeler_avec(methode, &chemin, &banc.directeur, corps, entetes)
            .await
    };

    // Personne ne porte encore un rôle qui vient de naître.
    let (statut, corps) = appeler("POST", "", Some(&["payment.create"]), &[]).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let role = format!("/{}", corps["role"]["id"].as_str().expect("rôle"));
    let etat = async || {
        let (_, corps) = appeler("GET", &role, None, &[]).await;
        (
            corps["role"]["permissions"].clone(),
            corps["role"]["active"].clone(),
        )
    };

    let collegue = banc.compte("DIRECTEUR").await;
    let d_un_autre = banc.confirmation(&collegue);
    let sans_droit = [&[][..], &[("X-Step-Up-Token", d_un_autre.as_str())]];
    let elargi: &[&str] = &["payment.create", "payment.refund"];
    for entetes in sans_droit {
        let (statut, corps) = appeler("PUT", &role, Some(elargi), entetes).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
        assert_eq!(corps["code"], "STEP_UP_REQUIRED");
    }
    assert_eq!(etat().await, (json!(["payment.create"]), json!(true)));
    assert_eq!(banc.audits("iam.role_updated").await, 0);
    let (statut, corps) = appeler("PUT", &role, Some(elargi), &avec).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    // Couper un rôle reste immédiat ; le rendre à ses porteurs se confirme.
    let (desactiver, activer) = (format!("{role}/deactivate"), format!("{role}/activate"));
    let (statut, corps) = appeler("POST", &desactiver, None, &[]).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    for entetes in sans_droit {
        let (statut, corps) = appeler("POST", &activer, None, entetes).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{corps}");
        assert_eq!(corps["code"], "STEP_UP_REQUIRED");
    }
    assert_eq!(etat().await, (json!(elargi), json!(false)));
    assert_eq!(banc.audits("iam.role_activated").await, 0);
    let (statut, corps) = appeler("POST", &activer, None, &avec).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // Déjà actif : rien n'est donné, rien n'est demandé.
    let (statut, corps) = appeler("POST", &activer, None, &[]).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    // Ramené à des lectures ordinaires, le rôle n'a plus rien de sensible.
    let (statut, corps) = appeler("PUT", &role, Some(&["student.read"]), &[]).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    appeler("POST", &desactiver, None, &[]).await;
    let (statut, corps) = appeler("POST", &activer, None, &[]).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(etat().await, (json!(["student.read"]), json!(true)));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_existant_ne_change_que_par_qui_pourrait_l_accorder() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let creer = async |code: &str, permissions: &[&str]| {
        let saisie = corps_role(code, code, "Rôle de test.", permissions);
        let (statut, corps) = banc
            .appeler(
                "POST",
                CHEMIN_ROLES_PERSONNALISES,
                &banc.directeur,
                Some(saisie),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps["role"]["id"].as_str().expect("rôle").to_string()
    };
    let gestion = creer(
        "GESTION",
        &["role.read", "role.update", "role.delete", "student.read"],
    )
    .await;
    let caisse = creer("CAISSE", &["payment.read", "student.read"]).await;

    let confirmee = banc.confirmation(&banc.directeur);
    let gestionnaire = banc.compte_sans_role().await;
    let (statut, corps) = banc
        .appeler_avec(
            "POST",
            &format!("/api/v1/users/{}/roles", gestionnaire.user_id),
            &banc.directeur,
            Some(json!({ "custom_role_id": gestion })),
            &[("X-Step-Up-Token", &confirmee)],
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");

    let chemin = format!("{CHEMIN_ROLES_PERSONNALISES}/{caisse}");
    let reduit = || {
        let mut corps = corps_role("CAISSE", "Caisse", "Réduit.", &["student.read"]);
        corps["version"] = json!(1);
        Some(corps)
    };
    let appels = [
        ("PUT", chemin.clone(), reduit()),
        ("POST", format!("{chemin}/deactivate"), None),
        ("DELETE", format!("{chemin}?confirmer=CAISSE"), None),
    ];
    for (methode, chemin, corps) in &appels {
        let (statut, reponse) = banc
            .appeler(methode, chemin, &gestionnaire, corps.clone())
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} {reponse}");
        assert_eq!(reponse["code"], "PRIVILEGE_ESCALATION");
    }
    assert_eq!(banc.audits("iam.privilege_escalation_refused").await, 3);
    let (_, corps) = banc.appeler("GET", &chemin, &gestionnaire, None).await;
    assert_eq!(corps["role"]["active"], true);
    assert_eq!(
        corps["role"]["permissions"],
        json!(["payment.read", "student.read"])
    );

    // Le propriétaire n'est jamais bloqué.
    for (methode, chemin, corps) in appels {
        let (statut, reponse) = banc.appeler(methode, &chemin, &banc.directeur, corps).await;
        assert!(statut.is_success(), "{methode} {reponse}");
    }
}

/// Le compte doit-il avoir un second facteur, d'après l'API ?
async fn second_facteur_impose(banc: &Banc, compte: &crate::banc::Compte) -> bool {
    let (statut, corps) = banc.appeler("GET", "/api/v1/auth/mfa", compte, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["mfa_required"].as_bool().expect("mfa_required")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_personnalise_qui_agit_sur_l_argent_impose_le_second_facteur() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let confirmee = banc.confirmation(&banc.directeur);
    let entetes = [("X-Step-Up-Token", confirmee.as_str())];
    for (rang, (permission, impose)) in [
        ("payment.create", true),
        ("expense.manage", true),
        ("fee.manage", true),
        ("exchange_rate.manage", true),
        ("salary.manage", true),
        ("payroll.create", true),
        ("payroll.pay", true),
        ("payment.read", false),
        ("payroll.approve", false),
        ("grade.publish", false),
    ]
    .into_iter()
    .enumerate()
    {
        let code = format!("ARGENT_{rang}");
        let saisie = corps_role(&code, &code, "Rôle de test.", &["student.read", permission]);
        let (statut, corps) = banc
            .appeler_avec(
                "POST",
                CHEMIN_ROLES_PERSONNALISES,
                &banc.directeur,
                Some(saisie),
                &entetes,
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{permission} : {corps}");
        assert_eq!(corps["role"]["mfa_required"], impose, "{permission}");
        let role = corps["role"]["id"].as_str().expect("rôle").to_string();

        let porteur = banc.compte("ENSEIGNANT").await;
        assert!(!second_facteur_impose(&banc, &porteur).await);
        let (statut, corps) = banc
            .appeler_avec(
                "POST",
                &format!("/api/v1/users/{}/roles", porteur.user_id),
                &banc.directeur,
                Some(json!({ "custom_role_id": role })),
                &entetes,
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{permission} : {corps}");
        assert_eq!(
            second_facteur_impose(&banc, &porteur).await,
            impose,
            "{permission}"
        );
        // Un rôle désactivé n'ouvre plus rien : il n'impose plus rien.
        let desactiver = format!("{CHEMIN_ROLES_PERSONNALISES}/{role}/deactivate");
        let (statut, corps) = banc
            .appeler("POST", &desactiver, &banc.directeur, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        assert!(!second_facteur_impose(&banc, &porteur).await);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_regle_d_argent_designe_le_comptable_et_le_promoteur_parmi_les_roles_systeme() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let (_, corps) = banc
        .appeler("GET", "/api/v1/roles", &banc.directeur, None)
        .await;
    let imposes: Vec<&str> = corps["roles"]
        .as_array()
        .expect("rôles")
        .iter()
        .filter(|role| role["mfa_required"] == true)
        .map(|role| role["code"].as_str().expect("code"))
        .collect();
    assert_eq!(imposes, ["COMPTABLE", "PROMOTEUR"]);
    for (role, impose) in [
        ("COMPTABLE", true),
        ("PROMOTEUR", true),
        ("DIRECTEUR", false),
        ("ENSEIGNANT", false),
        ("PARENT", false),
    ] {
        let porteur = banc.compte(role).await;
        assert_eq!(
            second_facteur_impose(&banc, &porteur).await,
            impose,
            "{role}"
        );
    }

    // La même règle, permission par permission, pour l'éditeur de rôles.
    let (_, corps) = banc
        .appeler("GET", "/api/v1/permissions", &banc.directeur, None)
        .await;
    let marquees: Vec<&str> = corps["permissions"]
        .as_array()
        .expect("permissions")
        .iter()
        .filter(|permission| permission["mfa_required"] == true)
        .map(|permission| permission["code"].as_str().expect("code"))
        .collect();
    assert_eq!(
        marquees,
        [
            "exchange_rate.manage",
            "expense.manage",
            "fee.manage",
            "payment.create",
            "payment.refund",
            "payment.update",
            "payroll.create",
            "payroll.pay",
            "salary.manage",
        ]
    );
}
