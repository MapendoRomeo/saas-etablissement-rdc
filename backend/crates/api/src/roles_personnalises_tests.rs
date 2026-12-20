//! Tests d'intégration des rôles personnalisés d'établissement (US-03-02,
//! FR-IAM-005, BR-IAM-02, BR-IAM-03, EC-23, UX-IAM-04/05).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre les critères d'acceptation :
//! - un rôle personnalisé combine uniquement des permissions de tenant
//!   (`saas.*`, permissions inconnues, doublons, vides refusés ; contraintes
//!   de clé étrangère composite et de CHECK vérifiées en base) ;
//! - l'écran dispose des permissions sélectionnées et de leur portée
//!   (`scope = "tenant"`, « Établissement ») via `GET /api/v1/roles/custom` ;
//! - un rôle utilisé peut être désactivé mais sa suppression exige une
//!   confirmation explicite (`409 ROLE_IN_USE` sans `?confirmer=<code>`) ;
//! - la création, la modification, l'activation, la désactivation et la
//!   suppression sont auditées (`iam.role_*`, `resource_type = custom_role`) ;
//! - les rôles personnalisés sont isolés par tenant (RLS) et les codes
//!   système / SaaS sont réservés.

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

use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const CHEMIN_ROLES_PERSONNALISES: &str = "/api/v1/roles/custom";
const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_INVITATIONS: &str = "/api/v1/invitations";
const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

struct Contexte {
    admin: sqlx::PgPool,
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
    };
    Ok(Contexte {
        admin,
        app: crate::build_app(state),
    })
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

async fn envoyer(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Option<Value>) {
    let mut builder = Request::builder().method(methode).uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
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

/// Crée un tenant, un utilisateur membre actif et retourne
/// `(tenant, user_id, email, jeton)`.
async fn preparer_tenant_et_session(
    admin: &sqlx::PgPool,
    app: &axum::Router,
    prefixe: &str,
) -> anyhow::Result<(TenantId, Uuid, String, String)> {
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(admin, format!("{prefixe}-{suffixe}"), "École Rôles").await?;
    let mot_de_passe = "MotDePasseRolesPerso2026";
    let email = format!("{prefixe}-{suffixe}@example.rdc");
    let user = creer_utilisateur(admin, &email, mot_de_passe).await?;
    creer_appartenance(admin, tenant, user).await?;
    let jeton = connecter(app, &email, mot_de_passe).await;
    Ok((tenant, user, email, jeton))
}

fn corps_role(code: &str, name: &str, description: &str, permissions: &[&str]) -> Value {
    json!({
        "code": code,
        "name": name,
        "description": description,
        "permissions": permissions,
    })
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
    let Contexte { admin, app } = preparer_contexte().await?;
    let (tenant, user, _email, jeton) =
        preparer_tenant_et_session(&admin, &app, "roles-perso").await?;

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
    let Contexte { admin, app } = preparer_contexte().await?;
    let (tenant, user, _email, jeton) =
        preparer_tenant_et_session(&admin, &app, "roles-audit").await?;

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
    let Contexte { admin, app } = preparer_contexte().await?;
    let (tenant, user, _email, jeton) =
        preparer_tenant_et_session(&admin, &app, "roles-utilise").await?;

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
        .header("x-tenant-id", tenant.to_string())
        .header("x-user-id", user.to_string())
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
    let Contexte { admin, app } = preparer_contexte().await?;
    let (tenant_a, _user_a, _email_a, jeton_a) =
        preparer_tenant_et_session(&admin, &app, "roles-iso-a").await?;
    let (tenant_b, _user_b, _email_b, jeton_b) =
        preparer_tenant_et_session(&admin, &app, "roles-iso-b").await?;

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
