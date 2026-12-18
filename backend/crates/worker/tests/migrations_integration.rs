//! Test d'intégration PostgreSQL des migrations (EN-01-02).
//!
//! Exécuté par la CI avec un service PostgreSQL éphémère ; localement, après
//! `docker compose up -d` :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored` afin que
//! `cargo test --workspace` reste utilisable sans base démarrée.

use anyhow::Context;
use sqlx::postgres::PgPoolOptions;

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_migrations_creent_le_socle_et_sont_idempotentes() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL")?;

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .context("connexion PostgreSQL impossible pour le test d'intégration")?;

    let migrator = sqlx::migrate!("../../migrations");
    migrator
        .run(&pool)
        .await
        .context("première application des migrations")?;
    migrator
        .run(&pool)
        .await
        .context("seconde application des migrations (idempotence)")?;

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name FROM information_schema.tables
         WHERE table_schema = 'public'
         ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await?;

    for expected in ["_sqlx_migrations", "tenants", "users", "tenant_memberships"] {
        assert!(
            tables.iter().any(|table| table == expected),
            "table attendue absente : {expected}"
        );
    }

    let email_index: Option<String> = sqlx::query_scalar(
        "SELECT indexname FROM pg_indexes
         WHERE schemaname = 'public' AND indexname = 'users_email_lower_unique'",
    )
    .fetch_optional(&pool)
    .await?;
    assert_eq!(email_index.as_deref(), Some("users_email_lower_unique"));

    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await?;
    assert!(applied >= 1, "au moins une migration doit être consignée");

    Ok(())
}
