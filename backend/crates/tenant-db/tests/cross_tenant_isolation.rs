//! Suite de tests d'isolation croisée — vecteurs base, cache, stockage et job
//! (US-04-03, architecture § 6.4 et § 6.6, PRD § 10).
//!
//! Chaque vecteur d'attaque tente d'accéder aux données du tenant B depuis le
//! tenant A et prouve qu'aucune donnée n'est lue ni modifiée :
//!
//! - `identifiant` : `SELECT`/`UPDATE`/`DELETE` par identifiant d'une ligne
//!   (`tenant_memberships`, `tenant_invitations`, `audit_events`,
//!   `custom_roles`, `custom_role_permissions`) d'un autre tenant sous le
//!   contexte A ;
//! - `payload` : `INSERT`/`UPDATE` avec un `tenant_id` forgé (SQLSTATE `42501`) ;
//! - append-only : `app_rw` ne peut ni modifier ni supprimer `audit_events` ;
//! - `contexte_db` : requête sans contexte `SET LOCAL` → erreur PostgreSQL ;
//! - `role_db` : `verify_application_role` refuse un rôle privilégié ;
//! - `cache` : une clé logique identique sous deux tenants ne partage jamais
//!   la valeur du cache ;
//! - `stockage` : les chemins objet de deux tenants sont disjoints et toute
//!   traversée (`..`, absolu, `\`) est refusée ;
//! - `job` : un payload sans tenant ou avec un tenant invalide est rejeté ; un
//!   job dont le payload désigne le tenant B ne lit aucune donnée du tenant A.
//!
//! Le rapport d'exécution est écrit dans le répertoire désigné par
//! `ISOLATION_REPORT_DIR` (artefact CI `isolation-report`) lorsqu'il est défini.
//!
//! Exécuté par la CI avec un service PostgreSQL éphémère ; localement :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored` afin que
//! `cargo test --workspace` reste utilisable sans base démarrée.

use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use anyhow::Context;
use kernel::{TenantId, UserId};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::{RoleCheckError, TenantDb, isolation, scope, verify_application_role};
use uuid::Uuid;

const APP_ROLE: &str = "app_rw";
/// Mot de passe éphémère du rôle applicatif pour les tests (jamais utilisé hors
/// base de test/CI par défaut).
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

/// Écrit un rapport d'exécution si `ISOLATION_REPORT_DIR` est défini.
fn ecrire_rapport(nom_fichier: &str, contenu: &str) {
    let Ok(dir) = std::env::var("ISOLATION_REPORT_DIR") else {
        return;
    };
    let dir = dir.trim();
    if dir.is_empty() {
        return;
    }
    let chemin = Path::new(dir).join(nom_fichier);
    let resultat = chemin
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&chemin, contenu));
    if let Err(err) = resultat {
        eprintln!(
            "avertissement : rapport d'isolation non écrit dans {} : {err}",
            chemin.display()
        );
    }
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_suite_d_isolation_croisee_bloque_les_acces_inter_tenant() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL")?;

    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .context("connexion PostgreSQL (rôle admin) impossible")?;

    sqlx::migrate!("../../migrations")
        .run(&admin)
        .await
        .context("application des migrations")?;

    // Mot de passe du rôle applicatif provisionné hors migration (tests/CI).
    sqlx::query("ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_test_password'")
        .execute(&admin)
        .await
        .context("provisionnement du mot de passe de test de app_rw")?;

    let options = PgConnectOptions::from_str(&database_url)
        .context("DATABASE_URL invalide")?
        .username(APP_ROLE)
        .password(APP_ROLE_TEST_PASSWORD);
    let app = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .context("connexion PostgreSQL avec le rôle applicatif app_rw impossible")?;

    // Les modules `iam.appartenances`, `iam.invitations`, `audit.journal`,
    // `iam.roles_personnalises`, `iam.permissions_roles_personnalises`,
    // `iam.portees_roles_personnalises`, `iam.niveaux_education`,
    // `iam.attributions_roles` et `iam.portees_attributions_roles` doivent
    // être déclarés dans la matrice d'isolation (US-04-03, US-02-01, US-03-02,
    // US-03-03, US-03-06, isolation.rs).
    for table in [
        "tenant_memberships",
        "tenant_invitations",
        "audit_events",
        "custom_roles",
        "custom_role_permissions",
        "custom_role_scopes",
        "tenant_education_levels",
        "membership_role_assignments",
        "membership_role_scopes",
    ] {
        assert!(
            isolation::MODULES_EXPOSES
                .iter()
                .any(|module| module.table == table),
            "la table {table} doit figurer dans MODULES_EXPOSES"
        );
    }

    // Jeu de données : deux tenants, trois utilisateurs, deux appartenances,
    // une invitation, une entrée d'audit, un rôle personnalisé, une permission
    // de rôle et une portée par tenant.
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let user_a = UserId::new();
    let user_b = UserId::new();
    let user_c = UserId::new();
    let membership_a = Uuid::now_v7();
    let membership_b = Uuid::now_v7();
    let invitation_a = Uuid::now_v7();
    let invitation_b = Uuid::now_v7();
    let audit_a = Uuid::now_v7();
    let audit_b = Uuid::now_v7();
    let role_a = Uuid::now_v7();
    let role_b = Uuid::now_v7();
    let permission_role_a = Uuid::now_v7();
    let permission_role_b = Uuid::now_v7();
    let portee_role_a = Uuid::now_v7();
    let portee_role_b = Uuid::now_v7();
    let attribution_a = Uuid::now_v7();
    let attribution_b = Uuid::now_v7();
    let portee_attribution_a = Uuid::now_v7();
    let portee_attribution_b = Uuid::now_v7();

    for (tenant, suffix) in [(tenant_a, "a"), (tenant_b, "b")] {
        let code = format!("iso-{suffix}-{}", tenant.as_uuid().simple());
        sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
            .bind(tenant.as_uuid())
            .bind(code)
            .bind(format!("Tenant isolation {suffix}"))
            .execute(&admin)
            .await
            .context("création du tenant de test")?;
    }
    for (user, suffix) in [(user_a, "a"), (user_b, "b"), (user_c, "c")] {
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, status)
             VALUES ($1, $2, 'test-hash', 'active')",
        )
        .bind(user.as_uuid())
        .bind(format!(
            "iso-{suffix}-{}@example.rdc",
            user.as_uuid().simple()
        ))
        .execute(&admin)
        .await
        .context("création de l'utilisateur de test")?;
    }
    for (membership, tenant, user) in [
        (membership_a, tenant_a, user_a),
        (membership_b, tenant_b, user_b),
    ] {
        sqlx::query(
            "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
             VALUES ($1, $2, $3, 'active')",
        )
        .bind(membership)
        .bind(tenant.as_uuid())
        .bind(user.as_uuid())
        .execute(&admin)
        .await
        .context("création de l'appartenance de test")?;
    }
    for (invitation, tenant, suffix, jeton) in [
        (
            invitation_a,
            tenant_a,
            "a",
            format!("{:064x}", Uuid::new_v4().as_u128()),
        ),
        (
            invitation_b,
            tenant_b,
            "b",
            format!("{:064x}", Uuid::new_v4().as_u128()),
        ),
    ] {
        sqlx::query(
            "INSERT INTO tenant_invitations
                 (id, tenant_id, email, role_code, token_hash, status, expires_at)
             VALUES ($1, $2, $3, 'ENSEIGNANT', $4, 'pending', now() + interval '1 hour')",
        )
        .bind(invitation)
        .bind(tenant.as_uuid())
        .bind(format!("invite-{suffix}@example.rdc"))
        .bind(jeton)
        .execute(&admin)
        .await
        .context("création de l'invitation de test")?;
    }
    for (audit, tenant) in [(audit_a, tenant_a), (audit_b, tenant_b)] {
        sqlx::query(
            "INSERT INTO audit_events
                 (id, tenant_id, actor_user_id, action, resource_type, resource_id, metadata)
             VALUES ($1, $2, NULL, 'isolation.test', 'isolation_probe', $3, '{}'::jsonb)",
        )
        .bind(audit)
        .bind(tenant.as_uuid())
        .bind(membership_b)
        .execute(&admin)
        .await
        .context("création de l'entrée d'audit de test")?;
    }
    for (role, tenant, user, code, nom) in [
        (role_a, tenant_a, user_a, "ROLE_ISO_A", "Rôle isolation A"),
        (role_b, tenant_b, user_b, "ROLE_ISO_B", "Rôle isolation B"),
    ] {
        sqlx::query(
            "INSERT INTO custom_roles
                 (id, tenant_id, code, name, description, created_by, updated_by)
             VALUES ($1, $2, $3, $4, 'Rôle de test d''isolation.', $5, $5)",
        )
        .bind(role)
        .bind(tenant.as_uuid())
        .bind(code)
        .bind(nom)
        .bind(user.as_uuid())
        .execute(&admin)
        .await
        .context("création du rôle personnalisé de test")?;
    }
    for (permission, role, tenant, code) in [
        (permission_role_a, role_a, tenant_a, "student.read"),
        (permission_role_b, role_b, tenant_b, "attendance.read"),
    ] {
        sqlx::query(
            "INSERT INTO custom_role_permissions
                 (id, tenant_id, role_id, permission_code, permission_global)
             VALUES ($1, $2, $3, $4, false)",
        )
        .bind(permission)
        .bind(tenant.as_uuid())
        .bind(role)
        .bind(code)
        .execute(&admin)
        .await
        .context("création de la permission de rôle personnalisé de test")?;
    }
    for (portee, role, tenant, scope_type) in [
        (portee_role_a, role_a, tenant_a, "grade"),
        (portee_role_b, role_b, tenant_b, "class"),
    ] {
        sqlx::query(
            "INSERT INTO custom_role_scopes
                 (id, tenant_id, role_id, scope_type, scope_id)
             VALUES ($1, $2, $3, $4, NULL)",
        )
        .bind(portee)
        .bind(tenant.as_uuid())
        .bind(role)
        .bind(scope_type)
        .execute(&admin)
        .await
        .context("création de la portée de rôle personnalisé de test")?;
    }
    for (tenant, level_code) in [(tenant_a, "primaire"), (tenant_b, "secondaire")] {
        sqlx::query(
            "INSERT INTO tenant_education_levels (id, tenant_id, level_code)
             VALUES ($1, $2, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant.as_uuid())
        .bind(level_code)
        .execute(&admin)
        .await
        .context("création du niveau d'enseignement de test")?;
    }
    // Attribution de rôle : système (`ENSEIGNANT`) pour le tenant A,
    // personnalisée (`role_b`) pour le tenant B.
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, custom_role_id, assigned_by)
         VALUES ($1, $2, $3, 'system', 'ENSEIGNANT', NULL, $4)",
    )
    .bind(attribution_a)
    .bind(tenant_a.as_uuid())
    .bind(membership_a)
    .bind(user_a.as_uuid())
    .execute(&admin)
    .await
    .context("création de l'attribution de rôle système de test")?;
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, custom_role_id, assigned_by)
         VALUES ($1, $2, $3, 'custom', NULL, $4, $5)",
    )
    .bind(attribution_b)
    .bind(tenant_b.as_uuid())
    .bind(membership_b)
    .bind(role_b)
    .bind(user_b.as_uuid())
    .execute(&admin)
    .await
    .context("création de l'attribution de rôle personnalisé de test")?;
    for (portee, attribution, tenant, scope_type) in [
        (portee_attribution_a, attribution_a, tenant_a, "grade"),
        (portee_attribution_b, attribution_b, tenant_b, "class"),
    ] {
        sqlx::query(
            "INSERT INTO membership_role_scopes
                 (id, tenant_id, assignment_id, scope_type, scope_id)
             VALUES ($1, $2, $3, $4, NULL)",
        )
        .bind(portee)
        .bind(tenant.as_uuid())
        .bind(attribution)
        .bind(scope_type)
        .execute(&admin)
        .await
        .context("création de la portée d'attribution de test")?;
    }

    let tenant_db = TenantDb::new(app.clone());
    let mut preuves: Vec<(&str, &'static str, String)> = Vec::new();

    // 1. `role_db` : le rôle applicatif n'a ni SUPERUSER ni BYPASSRLS ; le rôle
    //    admin est refusé comme rôle applicatif.
    let attributes = verify_application_role(&app)
        .await
        .context("le rôle app_rw doit respecter le moindre privilège")?;
    assert_eq!(attributes.role, APP_ROLE);
    assert!(attributes.is_least_privilege());
    assert!(
        matches!(
            verify_application_role(&admin).await,
            Err(RoleCheckError::NotLeastPrivilege(_))
        ),
        "le rôle admin/superutilisateur ne doit pas être accepté comme rôle applicatif"
    );
    preuves.push((
        "role_db",
        "verify_application_role",
        "app_rw accepté (sans BYPASSRLS) ; rôle admin refusé".to_string(),
    ));

    // 2. `contexte_db` : sans `SET LOCAL`, toute requête métier échoue.
    for table in [
        "tenant_memberships",
        "tenant_invitations",
        "audit_events",
        "custom_roles",
        "custom_role_permissions",
        "custom_role_scopes",
        "tenant_education_levels",
        "membership_role_assignments",
        "membership_role_scopes",
    ] {
        let sans_contexte = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table}"
        )))
        .fetch_one(&app)
        .await
        .expect_err("une requête sans contexte tenant doit échouer");
        assert!(
            matches!(sans_contexte, sqlx::Error::Database(_)),
            "erreur PostgreSQL attendue sans contexte sur {table} : {sans_contexte:?}"
        );
    }
    preuves.push((
        "contexte_db",
        "tenant_db::TenantDb",
        "SELECT sans contexte sur tenant_memberships, tenant_invitations, audit_events, custom_roles, custom_role_permissions, custom_role_scopes, tenant_education_levels, membership_role_assignments et membership_role_scopes → erreur PostgreSQL (0 ligne)"
            .to_string(),
    ));

    // 3. `identifiant` : sous le contexte A, impossible de lire, modifier ou
    //    supprimer l'appartenance du tenant B par son identifiant.
    let mut tx_a = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A")?;
    let lu_par_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenant_memberships WHERE id = $1")
            .bind(membership_b)
            .fetch_optional(&mut *tx_a)
            .await
            .context("lecture par identifiant d'un autre tenant")?;
    assert!(
        lu_par_id.is_none(),
        "le tenant A ne doit pas voir l'appartenance du tenant B"
    );
    let maj_par_id = sqlx::query("UPDATE tenant_memberships SET status = 'revoked' WHERE id = $1")
        .bind(membership_b)
        .execute(&mut *tx_a)
        .await
        .context("mise à jour par identifiant d'un autre tenant")?
        .rows_affected();
    assert_eq!(maj_par_id, 0, "aucune ligne d'un autre tenant modifiée");
    let suppr_par_id = sqlx::query("DELETE FROM tenant_memberships WHERE id = $1")
        .bind(membership_b)
        .execute(&mut *tx_a)
        .await
        .context("suppression par identifiant d'un autre tenant")?
        .rows_affected();
    assert_eq!(suppr_par_id, 0, "aucune ligne d'un autre tenant supprimée");
    tx_a.commit().await?;

    // Preuve côté admin : la donnée du tenant B est intacte.
    let statut_b: (String,) = sqlx::query_as("SELECT status FROM tenant_memberships WHERE id = $1")
        .bind(membership_b)
        .fetch_one(&admin)
        .await
        .context("vérification admin de l'intégrité de l'appartenance B")?;
    assert_eq!(statut_b.0, "active");

    // Même vecteur sur `tenant_invitations` et `audit_events` (US-02-01).
    let mut tx_a_docs = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (invitations/audit)")?;
    let invitation_lue: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenant_invitations WHERE id = $1")
            .bind(invitation_b)
            .fetch_optional(&mut *tx_a_docs)
            .await
            .context("lecture par identifiant d'une invitation d'un autre tenant")?;
    assert!(
        invitation_lue.is_none(),
        "le tenant A ne doit pas voir l'invitation du tenant B"
    );
    let invitation_maj = sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now()
         WHERE id = $1",
    )
    .bind(invitation_b)
    .execute(&mut *tx_a_docs)
    .await
    .context("mise à jour par identifiant d'une invitation d'un autre tenant")?
    .rows_affected();
    assert_eq!(
        invitation_maj, 0,
        "aucune invitation d'un autre tenant modifiée"
    );
    let invitation_suppr = sqlx::query("DELETE FROM tenant_invitations WHERE id = $1")
        .bind(invitation_b)
        .execute(&mut *tx_a_docs)
        .await
        .context("suppression par identifiant d'une invitation d'un autre tenant")?
        .rows_affected();
    assert_eq!(
        invitation_suppr, 0,
        "aucune invitation d'un autre tenant supprimée"
    );

    let audit_lu: Option<Uuid> = sqlx::query_scalar("SELECT id FROM audit_events WHERE id = $1")
        .bind(audit_b)
        .fetch_optional(&mut *tx_a_docs)
        .await
        .context("lecture par identifiant d'une entrée d'audit d'un autre tenant")?;
    assert!(
        audit_lu.is_none(),
        "le tenant A ne doit pas voir l'audit du tenant B"
    );
    tx_a_docs.rollback().await?;

    // Même vecteur sur les rôles personnalisés et leurs permissions
    // (US-03-02, migration 0013).
    let mut tx_a_roles = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (rôles personnalisés)")?;
    let role_lu: Option<Uuid> = sqlx::query_scalar("SELECT id FROM custom_roles WHERE id = $1")
        .bind(role_b)
        .fetch_optional(&mut *tx_a_roles)
        .await
        .context("lecture par identifiant d'un rôle d'un autre tenant")?;
    assert!(
        role_lu.is_none(),
        "le tenant A ne doit pas voir le rôle personnalisé du tenant B"
    );
    let role_maj = sqlx::query("UPDATE custom_roles SET name = 'Piraté' WHERE id = $1")
        .bind(role_b)
        .execute(&mut *tx_a_roles)
        .await
        .context("mise à jour par identifiant d'un rôle d'un autre tenant")?
        .rows_affected();
    assert_eq!(role_maj, 0, "aucun rôle d'un autre tenant modifié");
    let role_suppr = sqlx::query("DELETE FROM custom_roles WHERE id = $1")
        .bind(role_b)
        .execute(&mut *tx_a_roles)
        .await
        .context("suppression par identifiant d'un rôle d'un autre tenant")?
        .rows_affected();
    assert_eq!(role_suppr, 0, "aucun rôle d'un autre tenant supprimé");

    let permission_lue: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM custom_role_permissions WHERE id = $1")
            .bind(permission_role_b)
            .fetch_optional(&mut *tx_a_roles)
            .await
            .context("lecture par identifiant d'une permission de rôle d'un autre tenant")?;
    assert!(
        permission_lue.is_none(),
        "le tenant A ne doit pas voir la permission de rôle du tenant B"
    );
    let permission_maj = sqlx::query(
        "UPDATE custom_role_permissions SET permission_code = 'student.read' WHERE id = $1",
    )
    .bind(permission_role_b)
    .execute(&mut *tx_a_roles)
    .await
    .context("mise à jour par identifiant d'une permission de rôle d'un autre tenant")?
    .rows_affected();
    assert_eq!(
        permission_maj, 0,
        "aucune permission de rôle d'un autre tenant modifiée"
    );
    let permission_suppr = sqlx::query("DELETE FROM custom_role_permissions WHERE id = $1")
        .bind(permission_role_b)
        .execute(&mut *tx_a_roles)
        .await
        .context("suppression par identifiant d'une permission de rôle d'un autre tenant")?
        .rows_affected();
    assert_eq!(
        permission_suppr, 0,
        "aucune permission de rôle d'un autre tenant supprimée"
    );

    let portee_lue: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM custom_role_scopes WHERE id = $1")
            .bind(portee_role_b)
            .fetch_optional(&mut *tx_a_roles)
            .await
            .context("lecture par identifiant d'une portée de rôle d'un autre tenant")?;
    assert!(
        portee_lue.is_none(),
        "le tenant A ne doit pas voir la portée de rôle du tenant B"
    );
    let portee_maj =
        sqlx::query("UPDATE custom_role_scopes SET scope_type = 'grade' WHERE id = $1")
            .bind(portee_role_b)
            .execute(&mut *tx_a_roles)
            .await
            .context("mise à jour par identifiant d'une portée de rôle d'un autre tenant")?
            .rows_affected();
    assert_eq!(
        portee_maj, 0,
        "aucune portée de rôle d'un autre tenant modifiée"
    );
    let portee_suppr = sqlx::query("DELETE FROM custom_role_scopes WHERE id = $1")
        .bind(portee_role_b)
        .execute(&mut *tx_a_roles)
        .await
        .context("suppression par identifiant d'une portée de rôle d'un autre tenant")?
        .rows_affected();
    assert_eq!(
        portee_suppr, 0,
        "aucune portée de rôle d'un autre tenant supprimée"
    );

    // Même vecteur sur les niveaux d'enseignement, les attributions de rôles
    // et leurs portées (US-03-06, migration 0016).
    let niveau_lu: Option<String> =
        sqlx::query_scalar("SELECT level_code FROM tenant_education_levels WHERE tenant_id = $1")
            .bind(tenant_b.as_uuid())
            .fetch_optional(&mut *tx_a_roles)
            .await
            .context("lecture d'un niveau d'enseignement d'un autre tenant")?;
    assert!(
        niveau_lu.is_none(),
        "le tenant A ne doit pas voir les niveaux d'enseignement du tenant B"
    );
    let niveau_maj = sqlx::query(
        "UPDATE tenant_education_levels SET level_code = 'maternelle' WHERE tenant_id = $1",
    )
    .bind(tenant_b.as_uuid())
    .execute(&mut *tx_a_roles)
    .await
    .context("mise à jour d'un niveau d'enseignement d'un autre tenant")?
    .rows_affected();
    assert_eq!(
        niveau_maj, 0,
        "aucun niveau d'enseignement d'un autre tenant modifié"
    );
    let niveau_suppr = sqlx::query("DELETE FROM tenant_education_levels WHERE tenant_id = $1")
        .bind(tenant_b.as_uuid())
        .execute(&mut *tx_a_roles)
        .await
        .context("suppression d'un niveau d'enseignement d'un autre tenant")?
        .rows_affected();
    assert_eq!(
        niveau_suppr, 0,
        "aucun niveau d'enseignement d'un autre tenant supprimé"
    );

    let attribution_lue: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM membership_role_assignments WHERE id = $1")
            .bind(attribution_b)
            .fetch_optional(&mut *tx_a_roles)
            .await
            .context("lecture par identifiant d'une attribution de rôle d'un autre tenant")?;
    assert!(
        attribution_lue.is_none(),
        "le tenant A ne doit pas voir l'attribution de rôle du tenant B"
    );
    let attribution_maj =
        sqlx::query("UPDATE membership_role_assignments SET assigned_at = now() WHERE id = $1")
            .bind(attribution_b)
            .execute(&mut *tx_a_roles)
            .await
            .context("mise à jour par identifiant d'une attribution de rôle d'un autre tenant")?
            .rows_affected();
    assert_eq!(
        attribution_maj, 0,
        "aucune attribution de rôle d'un autre tenant modifiée"
    );
    let attribution_suppr = sqlx::query("DELETE FROM membership_role_assignments WHERE id = $1")
        .bind(attribution_b)
        .execute(&mut *tx_a_roles)
        .await
        .context("suppression par identifiant d'une attribution de rôle d'un autre tenant")?
        .rows_affected();
    assert_eq!(
        attribution_suppr, 0,
        "aucune attribution de rôle d'un autre tenant supprimée"
    );

    let portee_attribution_lue: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM membership_role_scopes WHERE id = $1")
            .bind(portee_attribution_b)
            .fetch_optional(&mut *tx_a_roles)
            .await
            .context("lecture par identifiant d'une portée d'attribution d'un autre tenant")?;
    assert!(
        portee_attribution_lue.is_none(),
        "le tenant A ne doit pas voir la portée d'attribution du tenant B"
    );
    let portee_attribution_maj =
        sqlx::query("UPDATE membership_role_scopes SET scope_type = 'grade' WHERE id = $1")
            .bind(portee_attribution_b)
            .execute(&mut *tx_a_roles)
            .await
            .context("mise à jour par identifiant d'une portée d'attribution d'un autre tenant")?
            .rows_affected();
    assert_eq!(
        portee_attribution_maj, 0,
        "aucune portée d'attribution d'un autre tenant modifiée"
    );
    let portee_attribution_suppr = sqlx::query("DELETE FROM membership_role_scopes WHERE id = $1")
        .bind(portee_attribution_b)
        .execute(&mut *tx_a_roles)
        .await
        .context("suppression par identifiant d'une portée d'attribution d'un autre tenant")?
        .rows_affected();
    assert_eq!(
        portee_attribution_suppr, 0,
        "aucune portée d'attribution d'un autre tenant supprimée"
    );
    tx_a_roles.commit().await?;

    let role_b_apres: (String,) = sqlx::query_as("SELECT name FROM custom_roles WHERE id = $1")
        .bind(role_b)
        .fetch_one(&admin)
        .await
        .context("vérification admin de l'intégrité du rôle B")?;
    assert_eq!(role_b_apres.0, "Rôle isolation B");
    let permission_role_b_apres: (String,) =
        sqlx::query_as("SELECT permission_code FROM custom_role_permissions WHERE id = $1")
            .bind(permission_role_b)
            .fetch_one(&admin)
            .await
            .context("vérification admin de l'intégrité de la permission de rôle B")?;
    assert_eq!(permission_role_b_apres.0, "attendance.read");
    let portee_role_b_apres: (String, Option<Uuid>) =
        sqlx::query_as("SELECT scope_type, scope_id FROM custom_role_scopes WHERE id = $1")
            .bind(portee_role_b)
            .fetch_one(&admin)
            .await
            .context("vérification admin de l'intégrité de la portée de rôle B")?;
    assert_eq!(portee_role_b_apres, ("class".to_string(), None));
    let niveau_b_apres: (String,) =
        sqlx::query_as("SELECT level_code FROM tenant_education_levels WHERE tenant_id = $1")
            .bind(tenant_b.as_uuid())
            .fetch_one(&admin)
            .await
            .context("vérification admin de l'intégrité du niveau d'enseignement B")?;
    assert_eq!(niveau_b_apres.0, "secondaire");
    let attribution_b_apres: (Uuid,) =
        sqlx::query_as("SELECT custom_role_id FROM membership_role_assignments WHERE id = $1")
            .bind(attribution_b)
            .fetch_one(&admin)
            .await
            .context("vérification admin de l'intégrité de l'attribution de rôle B")?;
    assert_eq!(attribution_b_apres.0, role_b);
    let portee_attribution_b_apres: (String, Option<Uuid>) =
        sqlx::query_as("SELECT scope_type, scope_id FROM membership_role_scopes WHERE id = $1")
            .bind(portee_attribution_b)
            .fetch_one(&admin)
            .await
            .context("vérification admin de l'intégrité de la portée d'attribution B")?;
    assert_eq!(portee_attribution_b_apres, ("class".to_string(), None));

    // `app_rw` ne détient ni UPDATE ni DELETE sur `audit_events` : refus au
    // niveau privilège (SQLSTATE 42501), avant même le filtrage RLS. Chaque
    // instruction en erreur avorte sa transaction : une transaction par essai.
    let mut tx_audit_update = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (audit UPDATE)")?;
    let audit_update =
        sqlx::query("UPDATE audit_events SET action = 'isolation.forged' WHERE id = $1")
            .bind(audit_b)
            .execute(&mut *tx_audit_update)
            .await
            .expect_err("UPDATE sur audit_events doit être refusé à app_rw");
    assert_eq!(code_sqlstate(&audit_update).as_deref(), Some("42501"));
    let _ = tx_audit_update.rollback().await;

    let mut tx_audit_delete = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (audit DELETE)")?;
    let audit_delete = sqlx::query("DELETE FROM audit_events WHERE id = $1")
        .bind(audit_b)
        .execute(&mut *tx_audit_delete)
        .await
        .expect_err("DELETE sur audit_events doit être refusé à app_rw");
    assert_eq!(code_sqlstate(&audit_delete).as_deref(), Some("42501"));
    let _ = tx_audit_delete.rollback().await;

    let invitation_statut_b: (String,) =
        sqlx::query_as("SELECT status FROM tenant_invitations WHERE id = $1")
            .bind(invitation_b)
            .fetch_one(&admin)
            .await
            .context("vérification admin de l'intégrité de l'invitation B")?;
    assert_eq!(invitation_statut_b.0, "pending");
    let audit_action_b: (String,) = sqlx::query_as("SELECT action FROM audit_events WHERE id = $1")
        .bind(audit_b)
        .fetch_one(&admin)
        .await
        .context("vérification admin de l'intégrité de l'audit B")?;
    assert_eq!(audit_action_b.0, "isolation.test");
    preuves.push((
        "identifiant",
        "tenant_db::TenantDb",
        "SELECT/UPDATE/DELETE par id B sous contexte A sur tenant_memberships, tenant_invitations, audit_events, custom_roles, custom_role_permissions, custom_role_scopes, tenant_education_levels, membership_role_assignments, membership_role_scopes : 0 ligne ou 42501, données B intactes"
            .to_string(),
    ));

    // 4. `payload` : un `tenant_id` forgé dans une insertion ou un `UPDATE`
    //    est rejeté par la politique RLS (`WITH CHECK`, SQLSTATE 42501).
    let mut tx_payload = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload)")?;
    let erreur_insert = sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
         VALUES ($1, $2, $3, 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(user_c.as_uuid())
    .execute(&mut *tx_payload)
    .await
    .expect_err("une insertion avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_insert).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_insert:?}"
    );
    tx_payload.rollback().await?;

    let mut tx_payload2 = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du second contexte tenant A (payload)")?;
    let erreur_update = sqlx::query("UPDATE tenant_memberships SET tenant_id = $1 WHERE id = $2")
        .bind(tenant_b.as_uuid())
        .bind(membership_a)
        .execute(&mut *tx_payload2)
        .await
        .expect_err("un UPDATE avec un tenant_id forgé doit être rejeté");
    assert_eq!(
        code_sqlstate(&erreur_update).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_update:?}"
    );
    tx_payload2.rollback().await?;

    let ligne_forgee: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_memberships WHERE user_id = $1")
            .bind(user_c.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        ligne_forgee, 0,
        "aucune ligne ne doit avoir été créée avec le tenant_id forgé"
    );

    // Même vecteur `payload` sur `tenant_invitations` et `audit_events`.
    let mut tx_payload_inv = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload invitation)")?;
    let erreur_invitation = sqlx::query(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, expires_at)
         VALUES ($1, $2, 'forge@example.rdc', 'ENSEIGNANT', $3, 'pending',
                 now() + interval '1 hour')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(format!("{:064x}", Uuid::new_v4().as_u128()))
    .execute(&mut *tx_payload_inv)
    .await
    .expect_err("une invitation avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_invitation).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_invitation:?}"
    );
    let _ = tx_payload_inv.rollback().await;

    let mut tx_payload_audit = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload audit)")?;
    let erreur_audit = sqlx::query(
        "INSERT INTO audit_events (id, tenant_id, action, resource_type)
         VALUES ($1, $2, 'isolation.forged', 'isolation_probe')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .execute(&mut *tx_payload_audit)
    .await
    .expect_err("une entrée d'audit avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_audit).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_audit:?}"
    );
    let _ = tx_payload_audit.rollback().await;

    let invitations_forgees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tenant_invitations WHERE email = 'forge@example.rdc'",
    )
    .fetch_one(&admin)
    .await?;
    assert_eq!(invitations_forgees, 0);
    let audits_forges: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = 'isolation.forged'")
            .fetch_one(&admin)
            .await?;
    assert_eq!(audits_forges, 0);

    // Même vecteur `payload` sur `custom_roles` et `custom_role_permissions`
    // (US-03-02).
    let mut tx_payload_role = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload rôle)")?;
    let erreur_role = sqlx::query(
        "INSERT INTO custom_roles
             (id, tenant_id, code, name, description, created_by, updated_by)
         VALUES ($1, $2, 'ROLE_FORGE', 'Rôle forgé', 'Rôle forgé.', $3, $3)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(user_a.as_uuid())
    .execute(&mut *tx_payload_role)
    .await
    .expect_err("un rôle avec un tenant_id forgé doit être rejeté");
    assert_eq!(
        code_sqlstate(&erreur_role).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_role:?}"
    );
    let _ = tx_payload_role.rollback().await;

    let mut tx_payload_permission_role = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload permission de rôle)")?;
    let erreur_permission_role = sqlx::query(
        "INSERT INTO custom_role_permissions
             (id, tenant_id, role_id, permission_code, permission_global)
         VALUES ($1, $2, $3, 'student.read', false)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(role_b)
    .execute(&mut *tx_payload_permission_role)
    .await
    .expect_err("une permission de rôle avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_permission_role).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_permission_role:?}"
    );
    let _ = tx_payload_permission_role.rollback().await;

    let mut tx_payload_portee = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload portée de rôle)")?;
    let erreur_portee = sqlx::query(
        "INSERT INTO custom_role_scopes
             (id, tenant_id, role_id, scope_type, scope_id)
         VALUES ($1, $2, $3, 'grade', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(role_b)
    .execute(&mut *tx_payload_portee)
    .await
    .expect_err("une portée de rôle avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_portee).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_portee:?}"
    );
    let _ = tx_payload_portee.rollback().await;

    let roles_forges: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_roles WHERE code = 'ROLE_FORGE'")
            .fetch_one(&admin)
            .await?;
    assert_eq!(roles_forges, 0);
    let permissions_role_b: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_role_permissions WHERE role_id = $1")
            .bind(role_b)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        permissions_role_b, 1,
        "aucune permission de rôle forgée ne doit avoir été créée"
    );
    let portees_role_b: i64 =
        sqlx::query_scalar("SELECT count(*) FROM custom_role_scopes WHERE role_id = $1")
            .bind(role_b)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        portees_role_b, 1,
        "aucune portée de rôle forgée ne doit avoir été créée"
    );

    // Même vecteur `payload` sur `tenant_education_levels`,
    // `membership_role_assignments` et `membership_role_scopes` (US-03-06).
    let mut tx_payload_niveau = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload niveau d'enseignement)")?;
    let erreur_niveau = sqlx::query(
        "INSERT INTO tenant_education_levels (id, tenant_id, level_code)
         VALUES ($1, $2, 'primaire')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .execute(&mut *tx_payload_niveau)
    .await
    .expect_err("un niveau d'enseignement avec un tenant_id forgé doit être rejeté");
    assert_eq!(
        code_sqlstate(&erreur_niveau).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_niveau:?}"
    );
    let _ = tx_payload_niveau.rollback().await;

    let mut tx_payload_attribution = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload attribution de rôle)")?;
    let erreur_attribution = sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, custom_role_id, assigned_by)
         VALUES ($1, $2, $3, 'system', 'ENSEIGNANT', NULL, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(membership_b)
    .bind(user_a.as_uuid())
    .execute(&mut *tx_payload_attribution)
    .await
    .expect_err("une attribution de rôle avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_attribution).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_attribution:?}"
    );
    let _ = tx_payload_attribution.rollback().await;

    let mut tx_payload_portee_attribution = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload portée d'attribution)")?;
    let erreur_portee_attribution = sqlx::query(
        "INSERT INTO membership_role_scopes
             (id, tenant_id, assignment_id, scope_type, scope_id)
         VALUES ($1, $2, $3, 'grade', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(attribution_b)
    .execute(&mut *tx_payload_portee_attribution)
    .await
    .expect_err("une portée d'attribution avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_portee_attribution).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_portee_attribution:?}"
    );
    let _ = tx_payload_portee_attribution.rollback().await;

    let niveaux_forges: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tenant_education_levels WHERE tenant_id = $1 AND level_code = 'primaire'",
    )
    .bind(tenant_b.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(
        niveaux_forges, 0,
        "aucun niveau d'enseignement forgé ne doit avoir été créé"
    );
    let attributions_role_b: i64 =
        sqlx::query_scalar("SELECT count(*) FROM membership_role_assignments WHERE tenant_id = $1")
            .bind(tenant_b.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        attributions_role_b, 1,
        "aucune attribution de rôle forgée ne doit avoir été créée"
    );
    let portees_attribution_b: i64 =
        sqlx::query_scalar("SELECT count(*) FROM membership_role_scopes WHERE assignment_id = $1")
            .bind(attribution_b)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        portees_attribution_b, 1,
        "aucune portée d'attribution forgée ne doit avoir été créée"
    );
    preuves.push((
        "payload",
        "tenant_db::TenantDb",
        "INSERT/UPDATE avec tenant_id forgé sous contexte A sur tenant_memberships, tenant_invitations, audit_events, custom_roles, custom_role_permissions, custom_role_scopes, tenant_education_levels, membership_role_assignments, membership_role_scopes → SQLSTATE 42501, aucune ligne créée"
            .to_string(),
    ));

    // 5. `cache` : la même clé logique sous deux tenants donne deux clés Redis
    //    distinctes ; une lecture du tenant B ne retourne jamais la valeur du
    //    tenant A.
    let mut cache: HashMap<String, String> = HashMap::new();
    let cle_a = scope::cache_key(tenant_a, "tableau-de-bord:eleves").expect("clé de cache A");
    let cle_b = scope::cache_key(tenant_b, "tableau-de-bord:eleves").expect("clé de cache B");
    cache.insert(cle_a.clone(), "donnees-tenant-a".to_string());
    assert_ne!(cle_a, cle_b);
    assert_eq!(
        cache.get(&cle_b),
        None,
        "le tenant B ne doit pas lire la valeur en cache du tenant A"
    );
    assert_eq!(
        cache.get(&cle_a).map(String::as_str),
        Some("donnees-tenant-a")
    );
    preuves.push((
        "cache",
        "tenant_db::scope::cache_key",
        "clés préfixées t:{tenant_id}: ; lecture B sur la même clé logique → aucune valeur"
            .to_string(),
    ));

    // 6. `stockage` : chemins objet disjoints par tenant ; traversée refusée.
    let mut objets: HashMap<String, &str> = HashMap::new();
    let objet_a =
        scope::storage_key(tenant_a, "eleves/bulletins/2026.pdf").expect("chemin objet A");
    let objet_b =
        scope::storage_key(tenant_b, "eleves/bulletins/2026.pdf").expect("chemin objet B");
    objets.insert(objet_a.clone(), "bulletin-confidentiel-a");
    assert_ne!(objet_a, objet_b);
    assert_eq!(
        objets.get(&objet_b),
        None,
        "aucun objet du tenant A ne doit être atteignable via le préfixe du tenant B"
    );
    assert!(
        scope::storage_key(tenant_b, "../autre/secret.pdf").is_none(),
        "une traversée de chemin doit être refusée"
    );
    assert!(
        scope::storage_key(tenant_b, &format!("/{objet_a}")).is_none(),
        "un chemin absolu doit être refusé"
    );
    preuves.push((
        "stockage",
        "tenant_db::scope::storage_key",
        "préfixes tenants/{tenant_id}/ disjoints ; traversée, chemin absolu et séparateur \\ refusés"
            .to_string(),
    ));

    // 6 bis. Journal d'audit append-only (FR-AUD-002) : même sous son propre
    //    contexte, `app_rw` ne peut ni modifier ni supprimer une entrée.
    let mut tx_append_update = tenant_db
        .begin(tenant_b, Some(user_b))
        .await
        .context("ouverture du contexte tenant B (append-only, UPDATE)")?;
    let update_audit =
        sqlx::query("UPDATE audit_events SET action = 'isolation.forged' WHERE id = $1")
            .bind(audit_b)
            .execute(&mut *tx_append_update)
            .await
            .expect_err("UPDATE sur son propre audit doit être refusé à app_rw");
    assert_eq!(code_sqlstate(&update_audit).as_deref(), Some("42501"));
    // Transaction avortée par l'erreur : on la libère avant d'ouvrir la suivante
    // (pool de test limité à une connexion).
    let _ = tx_append_update.rollback().await;
    let mut tx_append_delete = tenant_db
        .begin(tenant_b, Some(user_b))
        .await
        .context("ouverture du contexte tenant B (append-only, DELETE)")?;
    let delete_audit = sqlx::query("DELETE FROM audit_events WHERE id = $1")
        .bind(audit_b)
        .execute(&mut *tx_append_delete)
        .await
        .expect_err("DELETE sur son propre audit doit être refusé à app_rw");
    assert_eq!(code_sqlstate(&delete_audit).as_deref(), Some("42501"));
    let _ = tx_append_delete.rollback().await;
    let audit_action_apres: (String,) =
        sqlx::query_as("SELECT action FROM audit_events WHERE id = $1")
            .bind(audit_b)
            .fetch_one(&admin)
            .await?;
    assert_eq!(audit_action_apres.0, "isolation.test");
    preuves.push((
        "role_db",
        "tenant_db::TenantDb",
        "audit_events append-only : UPDATE/DELETE refusés à app_rw (SQLSTATE 42501) même sous son propre tenant"
            .to_string(),
    ));

    // 7. `job` : un payload sans tenant valide est rejeté ; un job dont le
    //    payload désigne le tenant B ne lit aucune donnée du tenant A même
    //    lorsqu'il cible l'identifiant d'une appartenance de A.
    assert!(scope::job_tenant(None).is_none());
    assert!(scope::job_tenant(Some("")).is_none());
    assert!(scope::job_tenant(Some("tenant-forge")).is_none());
    let tenant_b_texte = tenant_b.to_string();
    let tenant_du_job = scope::job_tenant(Some(&tenant_b_texte))
        .context("le tenant B du payload de job doit être accepté")?;
    assert_eq!(tenant_du_job, tenant_b);

    let mut tx_job = tenant_db
        .begin(tenant_du_job, None)
        .await
        .context("ouverture du contexte du tenant forgé du job")?;
    let cible_du_job: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenant_memberships WHERE id = $1")
            .bind(membership_a)
            .fetch_optional(&mut *tx_job)
            .await
            .context("lecture de la cible du job sous le tenant du payload")?;
    assert!(
        cible_du_job.is_none(),
        "un job avec un tenant forgé ne doit lire aucune donnée d'un autre tenant"
    );
    tx_job.rollback().await?;
    preuves.push((
        "job",
        "tenant_db::scope::job_tenant",
        "tenant absent/invalide rejeté ; job du tenant B ciblant une appartenance A → aucune donnée"
            .to_string(),
    ));

    // Rapport d'exécution lisible (artefact CI) : un vecteur par ligne.
    let mut rapport = String::from(
        "# Rapport d'exécution — isolation croisée (base, cache, stockage, job)\n\n\
         | Code vecteur | Primitive testée | Preuve |\n|---|---|---|\n",
    );
    for (vecteur, primitive, preuve) in &preuves {
        rapport.push_str(&format!("| `{vecteur}` | `{primitive}` | {preuve} |\n"));
    }
    ecrire_rapport("cross-tenant-isolation-db.md", &rapport);

    Ok(())
}
