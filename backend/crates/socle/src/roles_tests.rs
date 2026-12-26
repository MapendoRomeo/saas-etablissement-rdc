//! Tests d'intégration du catalogue de permissions et des rôles système
//! (US-03-01, FR-IAM-004, FR-IAM-012, PRD § 9).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre les critères d'acceptation :
//! - les permissions du PRD § 9.1 sont seedées, uniques et nommées
//!   `domaine.action` (106 codes : 15 globaux `saas.*`, 91 de tenant) ;
//! - les rôles système de tenant (12) et les rôles SaaS (2) sont fournis avec
//!   leurs permissions, selon une matrice vérifiée ;
//! - les permissions d'un rôle système ne sont pas modifiables par un tenant
//!   (`app_rw` n'a aucun privilège direct ; aucune fonction d'écriture) ;
//! - les rôles SaaS sont totalement séparés des rôles de tenant (contraintes
//!   de clé étrangère composite, code SaaS réservé, aucun exposé par
//!   `GET /api/v1/roles`, code SaaS refusé à l'invitation) ;
//! - `GET /api/v1/roles` et `GET /api/v1/permissions` exigent une session
//!   valide et la permission `role.read` (US-03-06 : `403 FORBIDDEN` pour un
//!   membre sans permission) et n'exposent aucune donnée `saas.*` ;
//!   `attributable` (US-03-04) liste les permissions détenues par l'acteur
//!   (les 91 pour le propriétaire).

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{PERMISSIONS_PRD, ROLES_SAAS, ROLES_SYSTEME, est_permission_saas, hash_password};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const CHEMIN_ROLES: &str = "/api/v1/roles";
const CHEMIN_PERMISSIONS: &str = "/api/v1/permissions";
const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_INVITATIONS: &str = "/api/v1/invitations";
const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

const TABLES_CATALOGUE: [&str; 5] = [
    "permissions",
    "system_roles",
    "system_role_permissions",
    "saas_roles",
    "saas_role_permissions",
];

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
        app_rw: app_pool,
        app: crate::build_app(state.clone()),
        state,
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

async fn executer(app: &axum::Router, requete: Request<Body>) -> Response {
    app.clone().oneshot(requete).await.expect("réponse")
}

async fn post_json(
    app: &axum::Router,
    uri: &str,
    jeton: Option<&str>,
    corps: Value,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    let reponse = executer(
        app,
        builder
            .body(Body::from(corps.to_string()))
            .expect("requête de test valide"),
    )
    .await;
    lire_json(reponse).await
}

async fn get_json(app: &axum::Router, uri: &str, jeton: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    let reponse = executer(
        app,
        builder.body(Body::empty()).expect("requête de test valide"),
    )
    .await;
    lire_json(reponse).await
}

async fn poster_invitation(app: &axum::Router, jeton: &str, corps: Value) -> (StatusCode, Value) {
    let requete = Request::builder()
        .method("POST")
        .uri(CHEMIN_INVITATIONS)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {jeton}"))
        .body(Body::from(corps.to_string()))
        .expect("requête de test valide");
    let reponse = executer(app, requete).await;
    lire_json(reponse).await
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

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_catalogue_de_permissions_du_prd_est_seede_et_nomme_domaine_action() -> anyhow::Result<()>
{
    let Contexte { admin, .. } = preparer_contexte().await?;

    let lignes: Vec<(String, String, String, bool)> = sqlx::query_as(
        "SELECT code, domain, description, is_global
         FROM permissions
         ORDER BY code",
    )
    .fetch_all(&admin)
    .await?;

    let mut codes: Vec<String> = lignes.iter().map(|ligne| ligne.0.clone()).collect();
    codes.sort();
    let mut attendus: Vec<String> = PERMISSIONS_PRD.iter().map(|c| c.to_string()).collect();
    attendus.sort();
    assert_eq!(codes, attendus, "catalogue seedé différent du PRD § 9.1");
    assert_eq!(lignes.len(), 106);

    let mut globaux = 0;
    let mut locaux = 0;
    for (code, domain, description, is_global) in &lignes {
        assert_eq!(
            *is_global,
            est_permission_saas(code),
            "is_global incohérent pour {code}"
        );
        assert_eq!(
            domain,
            &code.split('.').next().unwrap_or_default(),
            "domaine incohérent pour {code}"
        );
        if *is_global {
            globaux += 1;
            assert!(code.starts_with("saas."));
        } else {
            locaux += 1;
            assert!(!code.starts_with("saas."));
        }
        assert_eq!(
            description.trim(),
            description,
            "description non normalisée"
        );
        assert!(
            (1..=200).contains(&description.chars().count()),
            "description hors bornes pour {code}"
        );
    }
    assert_eq!(globaux, 15, "15 permissions globales SaaS attendues");
    assert_eq!(locaux, 91, "91 permissions de tenant attendues");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_roles_systeme_et_saas_sont_fournis_avec_la_matrice_attendue() -> anyhow::Result<()> {
    let Contexte { admin, .. } = preparer_contexte().await?;

    let roles: Vec<(String, String, String, bool)> = sqlx::query_as(
        "SELECT code, name, description, secondary_only
         FROM system_roles
         ORDER BY code",
    )
    .fetch_all(&admin)
    .await?;
    let codes_roles: Vec<String> = roles.iter().map(|r| r.0.clone()).collect();
    let attendus: Vec<String> = ROLES_SYSTEME.iter().map(|c| c.to_string()).collect();
    assert_eq!(
        codes_roles, attendus,
        "rôles système différents du PRD § 9.2"
    );
    for (code, name, description, _) in &roles {
        assert!(!name.trim().is_empty(), "nom vide pour {code}");
        assert!(
            !description.trim().is_empty(),
            "description vide pour {code}"
        );
    }
    let secondaires: Vec<&str> = roles.iter().filter(|r| r.3).map(|r| r.0.as_str()).collect();
    assert_eq!(
        secondaires,
        vec![
            "DIRECTEUR_DISCIPLINES",
            "DIRECTEUR_ETUDES",
            "PREFET_ETUDES",
            "SURVEILLANT"
        ],
        "rôles secondaire uniquement inattendus (FR-IAM-007)"
    );

    let roles_saas: Vec<String> = sqlx::query_scalar("SELECT code FROM saas_roles ORDER BY code")
        .fetch_all(&admin)
        .await?;
    let attendus_saas: Vec<String> = ROLES_SAAS.iter().map(|c| c.to_string()).collect();
    assert_eq!(roles_saas, attendus_saas);
    for role in &roles_saas {
        assert!(
            !ROLES_SYSTEME.contains(&role.as_str()),
            "rôle SaaS exposé comme rôle de tenant : {role}"
        );
    }

    // Matrice rôle × permission : aucune permission SaaS dans un rôle de
    // tenant, aucune permission de tenant dans un rôle SaaS.
    let permissions_tenant: Vec<String> =
        sqlx::query_scalar("SELECT code FROM permissions WHERE NOT is_global ORDER BY code")
            .fetch_all(&admin)
            .await?;
    let permissions_saas: Vec<String> =
        sqlx::query_scalar("SELECT code FROM permissions WHERE is_global ORDER BY code")
            .fetch_all(&admin)
            .await?;
    assert_eq!(permissions_saas.len(), 15);

    let affectations: Vec<(String, String)> = sqlx::query_as(
        "SELECT role_code, permission_code
         FROM system_role_permissions
         ORDER BY role_code, permission_code",
    )
    .fetch_all(&admin)
    .await?;
    let mut par_role: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for (role, permission) in &affectations {
        assert!(
            !est_permission_saas(permission),
            "permission SaaS {permission} accordée au rôle de tenant {role}"
        );
        par_role
            .entry(role.clone())
            .or_default()
            .push(permission.clone());
    }
    assert_eq!(par_role.get("PROMOTEUR"), Some(&permissions_tenant));
    assert_eq!(par_role.get("PERSONNEL"), None, "PERSONNEL sans permission");
    for (role, nombre) in [
        ("DIRECTEUR", 74usize),
        ("PREFET_ETUDES", 35),
        ("DIRECTEUR_ETUDES", 21),
        ("DIRECTEUR_DISCIPLINES", 13),
        ("SURVEILLANT", 8),
        ("COMPTABLE", 30),
        ("BIBLIOTHECAIRE", 10),
        ("ENSEIGNANT", 16),
        ("PARENT", 12),
        ("ELEVE", 10),
    ] {
        assert_eq!(
            par_role.get(role).map(Vec::len),
            Some(nombre),
            "nombre de permissions inattendu pour {role}"
        );
    }

    let a = |role: &str, permission: &str| {
        par_role
            .get(role)
            .is_some_and(|liste| liste.iter().any(|p| p == permission))
    };
    // Séparation des tâches (PRD § 9.3) : le comptable paie mais n'approuve
    // pas ; le directeur approuve mais ne paie pas ; l'enseignant saisit mais
    // ne publie pas.
    assert!(a("COMPTABLE", "payroll.create") && a("COMPTABLE", "payroll.pay"));
    assert!(!a("COMPTABLE", "payroll.approve"));
    assert!(a("DIRECTEUR", "payroll.approve"));
    assert!(!a("DIRECTEUR", "payroll.pay"));
    assert!(a("ENSEIGNANT", "grade.create") && a("ENSEIGNANT", "grade.update"));
    assert!(!a("ENSEIGNANT", "grade.publish"));
    assert!(a("PREFET_ETUDES", "grade.publish"));
    assert!(a("DIRECTEUR", "audit.read"));
    assert!(!a("ENSEIGNANT", "student.medical.read"));
    assert!(!a("BIBLIOTHECAIRE", "fee.read"));
    // Migration 0079 (PRD § 9.2) : le surveillant traite les justificatifs ; qui prépare la
    // paie ne crée pas les personnes payées ; la bibliothèque ne lit pas le personnel.
    assert!(a("SURVEILLANT", "attendance.justify"));
    assert!(a("COMPTABLE", "employee.read"));
    assert!(!a("COMPTABLE", "employee.create") && !a("COMPTABLE", "employee.update"));
    assert!(!a("BIBLIOTHECAIRE", "employee.read") && a("BIBLIOTHECAIRE", "teacher.read"));

    let affectations_saas: Vec<(String, String)> = sqlx::query_as(
        "SELECT role_code, permission_code
         FROM saas_role_permissions
         ORDER BY role_code, permission_code",
    )
    .fetch_all(&admin)
    .await?;
    let mut saas_par_role: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for (role, permission) in &affectations_saas {
        assert!(
            est_permission_saas(permission),
            "permission de tenant {permission} accordée au rôle SaaS {role}"
        );
        saas_par_role
            .entry(role.clone())
            .or_default()
            .push(permission.clone());
    }
    assert_eq!(saas_par_role.get("SUPER_ADMIN").map(Vec::len), Some(12));
    assert_eq!(saas_par_role.get("SUPER_COMPTABLE").map(Vec::len), Some(6));
    let mut couvertes_saas: Vec<&String> = saas_par_role.values().flatten().collect();
    couvertes_saas.sort();
    couvertes_saas.dedup();
    assert_eq!(
        couvertes_saas.len(),
        permissions_saas.len(),
        "toutes les permissions SaaS doivent être couvertes"
    );
    let super_comptable = saas_par_role
        .get("SUPER_COMPTABLE")
        .expect("matrice SUPER_COMPTABLE");
    assert!(super_comptable.iter().any(|p| p == "saas.billing.manage"));
    assert!(!super_comptable.iter().any(|p| p == "saas.tenant.approve"));
    // Le tableau de bord porte les échéances et les impayés (UC-SAS-009).
    assert!(super_comptable.iter().any(|p| p == "saas.stats.read"));
    let super_admin = saas_par_role
        .get("SUPER_ADMIN")
        .expect("matrice SUPER_ADMIN");
    assert!(super_admin.iter().any(|p| p == "saas.tenant.approve"));
    // Il lit la facturation sans la modifier.
    assert!(super_admin.iter().any(|p| p == "saas.billing.read"));
    assert!(!super_admin.iter().any(|p| p == "saas.billing.manage"));

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn app_rw_n_a_aucun_privilege_direct_sur_le_catalogue_ni_surface_d_ecriture()
-> anyhow::Result<()> {
    let Contexte { admin, app_rw, .. } = preparer_contexte().await?;

    for table in TABLES_CATALOGUE {
        let lecture = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table}"
        )))
        .fetch_one(&app_rw)
        .await
        .expect_err("app_rw ne doit pas lire directement le catalogue");
        assert_eq!(
            code_sqlstate(&lecture).as_deref(),
            Some("42501"),
            "privilège de lecture inattendu sur {table} : {lecture:?}"
        );

        for requete in [
            "INSERT INTO permissions (code, domain, description) VALUES ('test.ecriture', 'test', 'test')",
            "UPDATE system_roles SET name = 'test'",
            "DELETE FROM system_role_permissions",
            "INSERT INTO saas_roles (code, name, description) VALUES ('TEST_ROLE', 'Test', 'Test')",
            "DELETE FROM saas_role_permissions",
        ] {
            let erreur = sqlx::query(sqlx::AssertSqlSafe(requete))
                .execute(&app_rw)
                .await
                .expect_err("app_rw ne doit pas modifier le catalogue");
            assert_eq!(
                code_sqlstate(&erreur).as_deref(),
                Some("42501"),
                "privilège d'écriture inattendu ({requete}) : {erreur:?}"
            );
        }
    }

    // Aucune fonction d'écriture n'est exposée sur le catalogue : seules les
    // fonctions de lecture des rôles, des permissions de tenant et des
    // permissions globales (US-05-01, contrôle `saas.tenant.approve`) existent.
    let fonctions: Vec<String> = sqlx::query_scalar(
        "SELECT p.proname
         FROM pg_proc p
         JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public'
           AND (p.proname LIKE 'iam_%permission%' OR p.proname LIKE 'iam_%roles%')
         ORDER BY p.proname",
    )
    .fetch_all(&admin)
    .await?;
    assert_eq!(
        fonctions,
        vec![
            "iam_lister_permissions_tenant".to_string(),
            "iam_lister_roles_systeme".to_string(),
            // La règle du second facteur : elle juge un code, sans rien lire.
            "iam_permission_d_argent".to_string(),
            "iam_permissions_globales_utilisateur".to_string(),
        ],
        "le catalogue ne doit exposer que les fonctions de lecture attendues"
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_contraintes_interdisent_les_melanges_saas_tenant_et_les_codes_reserves()
-> anyhow::Result<()> {
    let Contexte { admin, .. } = preparer_contexte().await?;

    // Un rôle de tenant ne peut recevoir une permission SaaS (FK composite
    // sur (permission_code, is_global)) ni porter permission_global = true.
    let fk = sqlx::query(
        "INSERT INTO system_role_permissions (role_code, permission_code)
         VALUES ('DIRECTEUR', 'saas.tenant.read')",
    )
    .execute(&admin)
    .await
    .expect_err("permission SaaS dans un rôle de tenant acceptée");
    assert_eq!(
        code_sqlstate(&fk).as_deref(),
        Some("23503"),
        "FK attendue : {fk:?}"
    );

    let check = sqlx::query(
        "INSERT INTO system_role_permissions (role_code, permission_code, permission_global)
         VALUES ('DIRECTEUR', 'saas.tenant.read', true)",
    )
    .execute(&admin)
    .await
    .expect_err("permission_global = true accepté pour un rôle de tenant");
    assert_eq!(
        code_sqlstate(&check).as_deref(),
        Some("23514"),
        "CHECK attendue : {check:?}"
    );

    // Un rôle SaaS ne peut recevoir une permission de tenant ni porter
    // permission_global = false.
    let fk = sqlx::query(
        "INSERT INTO saas_role_permissions (role_code, permission_code)
         VALUES ('SUPER_ADMIN', 'student.read')",
    )
    .execute(&admin)
    .await
    .expect_err("permission de tenant dans un rôle SaaS acceptée");
    assert_eq!(
        code_sqlstate(&fk).as_deref(),
        Some("23503"),
        "FK attendue : {fk:?}"
    );

    let check = sqlx::query(
        "INSERT INTO saas_role_permissions (role_code, permission_code, permission_global)
         VALUES ('SUPER_ADMIN', 'student.read', false)",
    )
    .execute(&admin)
    .await
    .expect_err("permission_global = false accepté pour un rôle SaaS");
    assert_eq!(
        code_sqlstate(&check).as_deref(),
        Some("23514"),
        "CHECK attendue : {check:?}"
    );

    // Un code de rôle SaaS est réservé : impossible dans system_roles.
    let reserve = sqlx::query(
        "INSERT INTO system_roles (code, name, description)
         VALUES ('SUPER_ADMIN', 'Doublon', 'Doublon')",
    )
    .execute(&admin)
    .await
    .expect_err("code de rôle SaaS accepté dans system_roles");
    assert_eq!(
        code_sqlstate(&reserve).as_deref(),
        Some("23514"),
        "CHECK attendue : {reserve:?}"
    );

    // Format et cohérence domaine / is_global des permissions.
    for requete in [
        "INSERT INTO permissions (code, domain, description) VALUES ('Student.read', 'Student', 'x')",
        "INSERT INTO permissions (code, domain, description) VALUES ('student.test.read', 'autre', 'x')",
        "INSERT INTO permissions (code, domain, description, is_global) VALUES ('saas.test.read', 'saas', 'x', false)",
        "INSERT INTO permissions (code, domain, description, is_global) VALUES ('student.test.read', 'student', 'x', true)",
        "INSERT INTO permissions (code, domain, description) VALUES ('saas.test.read', 'autre', 'x')",
    ] {
        let erreur = sqlx::query(sqlx::AssertSqlSafe(requete))
            .execute(&admin)
            .await
            .expect_err("contrainte de catalogue non respectée");
        assert_eq!(
            code_sqlstate(&erreur).as_deref(),
            Some("23514"),
            "CHECK attendue ({requete}) : {erreur:?}"
        );
    }

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_endpoints_exigent_une_session_et_exposent_seulement_le_tenant() -> anyhow::Result<()> {
    let Contexte {
        admin, state, app, ..
    } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(&admin, format!("roles-{suffixe}"), "École Rôles").await?;
    let mot_de_passe = "MotDePasseRoles2026";
    let email = format!("roles-{suffixe}@example.rdc");
    let user = creer_utilisateur(&admin, &email, mot_de_passe).await?;
    creer_appartenance(&admin, tenant, user, false).await?;

    // Sans jeton ou avec un jeton invalide : 401 générique.
    for uri in [CHEMIN_ROLES, CHEMIN_PERMISSIONS] {
        let (status, corps) = get_json(&app, uri, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri} → {corps}");
        assert_eq!(corps["code"], "SESSION_INVALID");
        let (status, corps) = get_json(&app, uri, Some("jeton.invalide.xyz")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri} → {corps}");
        assert_eq!(corps["code"], "SESSION_INVALID");
    }

    // Membre non propriétaire sans rôle attribué : aucune permission
    // (US-03-06, gating `role.read`).
    let (status, connexion) = post_json(
        &app,
        CHEMIN_CONNEXION,
        None,
        json!({ "email": email, "password": mot_de_passe }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "connexion : {connexion}");
    let jeton_membre = connexion["access_token"]
        .as_str()
        .expect("jeton")
        .to_string();
    for uri in [CHEMIN_ROLES, CHEMIN_PERMISSIONS] {
        let (status, corps) = get_json(&app, uri, Some(&jeton_membre)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri} → {corps}");
        assert_eq!(corps["code"], "FORBIDDEN");
        assert_eq!(
            corps["message"],
            "Vous n'avez pas la permission requise pour gérer les rôles de cet établissement."
        );
    }

    // Propriétaire : détient `role.read` et les 91 permissions de tenant.
    let email_owner = format!("owner-roles-{suffixe}@example.rdc");
    let owner = creer_utilisateur(&admin, &email_owner, "MotDePasseOwnerRoles2026").await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    let jetons_owner = crate::session::creer_session(
        &state,
        owner,
        tenant.as_uuid(),
        membership_owner,
        None,
        None,
    )
    .await
    .map_err(|_| anyhow::anyhow!("création de la session propriétaire refusée"))?;
    let jeton = jetons_owner.access_token;

    let (status, corps) = get_json(&app, CHEMIN_ROLES, Some(&jeton)).await;
    assert_eq!(status, StatusCode::OK, "GET {CHEMIN_ROLES} → {corps}");
    let roles = corps["roles"].as_array().expect("tableau roles");
    assert_eq!(roles.len(), 12, "12 rôles système de tenant exposés");
    let codes: Vec<&str> = roles
        .iter()
        .map(|r| r["code"].as_str().expect("code rôle"))
        .collect();
    assert_eq!(
        codes, ROLES_SYSTEME,
        "rôles triés et conformes au PRD § 9.2"
    );
    let mut secondaires = 0;
    for role in roles {
        let code = role["code"].as_str().expect("code rôle");
        assert!(!ROLES_SAAS.contains(&code), "rôle SaaS exposé : {code}");
        assert!(role["name"].as_str().is_some_and(|v| !v.trim().is_empty()));
        assert!(
            role["description"]
                .as_str()
                .is_some_and(|v| !v.trim().is_empty())
        );
        assert!(role["secondary_only"].is_boolean());
        if role["secondary_only"] == true {
            secondaires += 1;
        }
        let permissions = role["permissions"].as_array().expect("tableau permissions");
        let mut permissions_triees = true;
        let mut precedent = "";
        for permission in permissions {
            let permission = permission.as_str().expect("code permission");
            assert!(
                !est_permission_saas(permission),
                "permission SaaS exposée dans {code} : {permission}"
            );
            if permission < precedent {
                permissions_triees = false;
            }
            precedent = permission;
        }
        assert!(permissions_triees, "permissions non triées pour {code}");
        if code == "PERSONNEL" {
            assert!(
                permissions.is_empty(),
                "PERSONNEL doit être sans permission"
            );
        }
        if code == "PROMOTEUR" {
            assert_eq!(permissions.len(), 91);
        }
    }
    assert_eq!(secondaires, 4, "quatre rôles secondaire uniquement");

    let (status, corps) = get_json(&app, CHEMIN_PERMISSIONS, Some(&jeton)).await;
    assert_eq!(status, StatusCode::OK, "GET {CHEMIN_PERMISSIONS} → {corps}");
    let permissions = corps["permissions"]
        .as_array()
        .expect("tableau permissions");
    assert_eq!(permissions.len(), 91, "91 permissions de tenant");
    let mut codes_permissions: Vec<&str> = Vec::new();
    for permission in permissions {
        let code = permission["code"].as_str().expect("code");
        assert!(
            !est_permission_saas(code),
            "permission SaaS exposée : {code}"
        );
        let domaine = permission["domain"].as_str().expect("domaine texte");
        assert_eq!(domaine, code.split('.').next().unwrap_or_default());
        assert!(
            permission["description"]
                .as_str()
                .is_some_and(|v| !v.trim().is_empty())
        );
        codes_permissions.push(code);
    }
    let mut tries = codes_permissions.clone();
    tries.sort();
    assert_eq!(codes_permissions, tries, "permissions triées par code");
    assert_eq!(codes_permissions.len(), 91);
    // Propriétaire : les 91 permissions de tenant sont attribuables (US-03-04).
    let attribuables: Vec<String> = corps["attributable"]
        .as_array()
        .expect("tableau attributable")
        .iter()
        .map(|code| code.as_str().expect("code attribuable").to_string())
        .collect();
    let attendus: Vec<String> = codes_permissions
        .iter()
        .map(|code| (*code).to_string())
        .collect();
    assert_eq!(
        attribuables, attendus,
        "le propriétaire détient toutes les permissions de tenant, triées"
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn une_invitation_ne_peut_pas_accorder_un_role_saas() -> anyhow::Result<()> {
    let Contexte {
        admin, state, app, ..
    } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("roles-inv-{suffixe}"),
        "École Invitation Rôles",
    )
    .await?;
    let mot_de_passe = "MotDePasseInvitationRoles2026";
    let email_owner = format!("owner-roles-{suffixe}@example.rdc");
    let owner = creer_utilisateur(&admin, &email_owner, mot_de_passe).await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;
    // Session ouverte directement en base : propriétaire soumis au MFA au login.
    let jetons = crate::session::creer_session(
        &state,
        owner,
        tenant.as_uuid(),
        membership_owner,
        None,
        None,
    )
    .await
    .map_err(|_| anyhow::anyhow!("création de la session propriétaire refusée"))?;
    let jeton_owner = jetons.access_token;

    let email_invite = format!("invite-roles-{suffixe}@example.rdc");
    for role_reserve in ["SUPER_ADMIN", "SUPER_COMPTABLE"] {
        let (status, corps) = poster_invitation(
            &app,
            &jeton_owner,
            json!({ "email": email_invite, "role_code": role_reserve }),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{role_reserve} → {corps}"
        );
        assert_eq!(corps["code"], "VALIDATION_ERROR");
        let details = corps["details"].as_array().expect("détails");
        assert!(details.iter().any(|d| {
            d.as_str()
                .is_some_and(|texte| texte.contains("réservé à la plateforme SaaS"))
        }));
    }
    let nombre: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_invitations WHERE email = $1")
            .bind(&email_invite)
            .fetch_one(&admin)
            .await?;
    assert_eq!(nombre, 0, "aucune invitation SaaS ne doit être créée");

    // Un code de rôle de tenant valide reste accepté.
    let (status, corps) = poster_invitation(
        &app,
        &jeton_owner,
        json!({ "email": email_invite, "role_code": "ENSEIGNANT" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "invitation valide : {corps}");
    assert_eq!(corps["invitation"]["role_code"], "ENSEIGNANT");

    Ok(())
}
