//! Tests d'intégration PostgreSQL de la RLS et du wrapper `TenantDb` (US-04-01).
//!
//! Exécuté par la CI avec un service PostgreSQL éphémère ; localement, après
//! `docker compose up -d` (rôle `app_rw` initialisé par le conteneur) :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored` afin que
//! `cargo test --workspace` reste utilisable sans base démarrée.

use std::str::FromStr;

use anyhow::Context;
use kernel::{TenantId, UserId};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::{RoleCheckError, TenantDb, verify_application_role};
use uuid::Uuid;

const APP_ROLE: &str = "app_rw";
/// Mot de passe éphémère du rôle applicatif pour les tests (jamais utilisé hors
/// base de test/CI par défaut).
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_contexte_tenant_transactionnel_et_la_rls_sont_garantis() -> anyhow::Result<()> {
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

    // Le mot de passe du rôle applicatif est provisionné hors migration ; en CI
    // le rôle admin est superutilisateur et peut le définir pour le test.
    sqlx::query("ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_test_password'")
        .execute(&admin)
        .await
        .context("provisionnement du mot de passe de test de app_rw")?;

    let options = PgConnectOptions::from_str(&database_url)
        .context("DATABASE_URL invalide")?
        .username(APP_ROLE)
        .password(APP_ROLE_TEST_PASSWORD);
    // Une seule connexion dans le pool : les transactions successives
    // réutilisent la même connexion, ce qui rend la preuve de réinitialisation
    // du contexte déterministe.
    let app = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .context("connexion PostgreSQL avec le rôle applicatif app_rw impossible")?;

    // Le rôle applicatif ne doit pas pouvoir contourner la RLS.
    let attributes = verify_application_role(&app)
        .await
        .context("le rôle app_rw doit respecter le moindre privilège")?;
    assert_eq!(attributes.role, APP_ROLE);
    assert!(!attributes.superuser);
    assert!(!attributes.bypass_rls);
    assert!(!attributes.create_role);
    assert!(!attributes.create_db);
    assert!(
        matches!(
            verify_application_role(&admin).await,
            Err(RoleCheckError::NotLeastPrivilege(_))
        ),
        "le rôle admin/superutilisateur ne doit pas être accepté comme rôle applicatif"
    );

    // Les tables de plateforme ne sont pas accessibles à app_rw sans chemin
    // applicatif explicite.
    let denied = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tenants")
        .fetch_one(&app)
        .await
        .expect_err("app_rw ne doit pas avoir de privilège sur les tables de plateforme");
    assert!(
        matches!(denied, sqlx::Error::Database(_)),
        "erreur attendue de la base : {denied:?}"
    );

    // Deux tenants, trois utilisateurs et deux appartenances préparés avec le
    // rôle admin (qui contourne la RLS).
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let user_a = UserId::new();
    let user_b = UserId::new();
    let user_c = UserId::new();
    let membership_a = Uuid::now_v7();
    let membership_b = Uuid::now_v7();

    for (tenant, suffix) in [(tenant_a, "a"), (tenant_b, "b")] {
        let code = format!("rls-{suffix}-{}", tenant.as_uuid().simple());
        sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
            .bind(tenant.as_uuid())
            .bind(code)
            .bind(format!("Tenant RLS {suffix}"))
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
            "rls-{suffix}-{}@example.rdc",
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

    // 1. Sans contexte tenant, lecture et écriture échouent.
    let missing_context = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tenant_memberships")
        .fetch_one(&app)
        .await
        .expect_err("une requête sans contexte tenant doit échouer");
    assert!(
        matches!(missing_context, sqlx::Error::Database(_)),
        "erreur attendue de la base : {missing_context:?}"
    );

    let without_context = Uuid::now_v7();
    let insert_error = sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
         VALUES ($1, $2, $3, 'active')",
    )
    .bind(without_context)
    .bind(tenant_a.as_uuid())
    .bind(user_b.as_uuid())
    .execute(&app)
    .await
    .expect_err("une insertion sans contexte tenant doit échouer");
    assert!(
        matches!(insert_error, sqlx::Error::Database(_)),
        "erreur attendue de la base : {insert_error:?}"
    );

    // 2. Avec contexte A : seules les lignes de A sont visibles, l'insertion
    //    dans A est autorisée.
    let tenant_db = TenantDb::new(app.clone());
    let mut tx_a = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A")?;
    assert_eq!(tx_a.tenant_id(), tenant_a);

    let visible_a: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM tenant_memberships ORDER BY id")
        .fetch_all(&mut *tx_a)
        .await?;
    assert!(visible_a.contains(&membership_a));
    assert!(!visible_a.contains(&membership_b));

    let allowed = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
         VALUES ($1, $2, $3, 'active')",
    )
    .bind(allowed)
    .bind(tenant_a.as_uuid())
    .bind(user_b.as_uuid())
    .execute(&mut *tx_a)
    .await
    .context("insertion dans le tenant courant")?;
    tx_a.commit().await?;

    // 3. Le contexte est strictement transactionnel : après COMMIT, la même
    //    connexion du pool n'a plus de tenant et la requête échoue à nouveau.
    let residual: Option<String> =
        sqlx::query_scalar("SELECT current_setting('app.tenant_id', true)")
            .fetch_one(&app)
            .await?;
    assert!(
        residual.as_deref().unwrap_or("").is_empty(),
        "contexte tenant résiduel après COMMIT : {residual:?}"
    );
    let after_commit = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tenant_memberships")
        .fetch_one(&app)
        .await
        .expect_err("le contexte tenant ne doit pas survivre au COMMIT");
    assert!(
        matches!(after_commit, sqlx::Error::Database(_)),
        "erreur attendue de la base : {after_commit:?}"
    );

    // 4. Avec contexte B : seules les lignes de B sont visibles ; une écriture
    //    vers le tenant A est rejetée par la politique WITH CHECK.
    let mut tx_b = tenant_db
        .begin(tenant_b, Some(user_b))
        .await
        .context("ouverture du contexte tenant B")?;
    let visible_b: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM tenant_memberships ORDER BY id")
        .fetch_all(&mut *tx_b)
        .await?;
    assert!(visible_b.contains(&membership_b));
    assert!(!visible_b.contains(&membership_a));
    assert!(!visible_b.contains(&allowed));

    let cross_insert = Uuid::now_v7();
    let cross_error = sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
         VALUES ($1, $2, $3, 'active')",
    )
    .bind(cross_insert)
    .bind(tenant_a.as_uuid())
    .bind(user_c.as_uuid())
    .execute(&mut *tx_b)
    .await
    .expect_err("une insertion inter-tenant doit être rejetée par la RLS");
    assert!(
        matches!(&cross_error, sqlx::Error::Database(db) if db.code().as_deref() == Some("42501")),
        "violation RLS attendue (SQLSTATE 42501) : {cross_error:?}"
    );
    tx_b.rollback().await?;

    // 5. Une mise à jour qui déplacerait une ligne vers un autre tenant est
    //    également rejetée.
    let mut tx_a2 = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du second contexte tenant A")?;
    let update_error = sqlx::query("UPDATE tenant_memberships SET tenant_id = $1 WHERE id = $2")
        .bind(tenant_b.as_uuid())
        .bind(membership_a)
        .execute(&mut *tx_a2)
        .await
        .expect_err("un déplacement inter-tenant doit être rejeté par la RLS");
    assert!(
        matches!(&update_error, sqlx::Error::Database(db) if db.code().as_deref() == Some("42501")),
        "violation RLS attendue (SQLSTATE 42501) : {update_error:?}"
    );
    tx_a2.rollback().await?;

    Ok(())
}
