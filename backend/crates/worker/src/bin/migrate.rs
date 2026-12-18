//! Job de migration : applique les migrations SQLx (forward-only) des
//! `backend/migrations/` avant le démarrage applicatif (architecture § 8.4, § 16.2).

use anyhow::Context;
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini (copier .env.example vers .env)")?;

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .context(
            "connexion PostgreSQL impossible — vérifier DATABASE_URL et `docker compose up -d`",
        )?;

    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .context("échec de l'application des migrations")?;

    println!("Migrations appliquées (base à jour).");
    Ok(())
}
