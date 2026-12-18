//! Racine de composition HTTP (Axum) du monolithe modulaire.
//!
//! Sprint S1 / EN-01-01 : serveur minimal, configuration par variables
//! d'environnement et connexion PostgreSQL. Les endpoints métier, les modules,
//! l'observabilité complète (`/health/ready`, `request_id`, `trace_id`…) sont
//! livrés par les stories suivantes (EN-01-04, S2, S3…).

use std::net::SocketAddr;

use anyhow::Context;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

mod version;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Charge `.env` depuis le répertoire courant ou un parent (voir `.env.example`).
    let _ = dotenvy::dotenv();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini (copier .env.example vers .env)")?;

    let bind_addr: SocketAddr = std::env::var("API_BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8081".to_string())
        .parse()
        .context("API_BIND_ADDR n'est pas une adresse valide (ex. 127.0.0.1:8081)")?;

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .context(
            "connexion PostgreSQL impossible — vérifier DATABASE_URL et `docker compose up -d`",
        )?;

    let app = Router::new()
        .route("/health/live", get(live))
        .route("/health/live/db", get(live_with_db))
        .route("/version", get(version::endpoint))
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("écoute impossible sur {bind_addr}"))?;

    tracing::info!(%bind_addr, "API démarrée");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("erreur du serveur HTTP")?;

    Ok(())
}

/// Sonde de vie minimale (EN-01-04 complétera `/health/live` et `/health/ready`).
async fn live() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// Sonde technique S1 : vérifie que la base répond. Ne remplace pas `/health/ready`.
async fn live_with_db(State(pool): State<PgPool>) -> (StatusCode, Json<Value>) {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&pool)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(json!({ "status": "ok", "database": "ok" })),
        ),
        Err(err) => {
            tracing::error!(error = %err, "échec de la vérification PostgreSQL");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "status": "error", "database": "unavailable" })),
            )
        }
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("arrêt de l'API demandé");
}
