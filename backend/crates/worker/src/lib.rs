//! Socle commun du worker : chargement de configuration, accès PostgreSQL
//! et opérations d'exploitation (migrations, données de démonstration).

pub mod seed;

use anyhow::Context;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// Charge `.env` depuis le répertoire courant ou un parent (voir `.env.example`).
pub fn load_env() {
    let _ = dotenvy::dotenv();
}

/// Lit `DATABASE_URL` depuis l'environnement.
pub fn database_url() -> anyhow::Result<String> {
    std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini (copier .env.example vers .env)")
}

/// Ouvre une connexion PostgreSQL à partir de `DATABASE_URL`.
pub async fn connect() -> anyhow::Result<PgPool> {
    let url = database_url()?;
    PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .context(
            "connexion PostgreSQL impossible — vérifier DATABASE_URL et `docker compose up -d`",
        )
}
