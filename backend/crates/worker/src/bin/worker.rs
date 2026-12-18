//! Processus worker (racine de composition des jobs asynchrones).
//!
//! Sprint S1 : processus de base sans job enregistré. Les jobs (notifications,
//! exports, génération PDF…) seront branchés au fil des stories P0.

use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    worker::load_env();

    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_current_span(false)
        .with_span_list(false)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Worker démarré — aucun job enregistré à ce stade (sprint S1)");

    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("Arrêt du worker demandé");
    Ok(())
}
