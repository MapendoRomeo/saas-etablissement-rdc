//! Processus worker (racine de composition des jobs asynchrones).
//!
//! Sprint S1 : processus de base sans job enregistré. Les jobs (notifications,
//! exports, génération PDF…) seront branchés au fil des stories P0.
//! US-04-04 : la file de jobs Redis cloisonnée par tenant (`TenantQueue`) et le
//! stockage objet présigné (`TenantStorage`) sont configurés et vérifiés au
//! démarrage lorsqu'ils sont définis (`REDIS_URL`, `S3_*`), sans journaliser
//! aucun secret.

use anyhow::Context;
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

    // Connexion avec le rôle applicatif `app_rw` uniquement : le worker ne
    // reçoit jamais le rôle propriétaire (US-04-01).
    let _pool = worker::connect_app().await?;

    // File de jobs cloisonnée par tenant (US-04-04) : chaque file est rangée
    // sous `t:{tenant_id}:jobs:{file}` avec expiration obligatoire.
    let _queue = match std::env::var("REDIS_URL") {
        Ok(url) if !url.trim().is_empty() => {
            let queue = tenant_db::jobs::TenantQueue::depuis_url(url.trim())
                .context("configuration Redis invalide (REDIS_URL)")?;
            tracing::info!(
                "file de jobs Redis prête — clés préfixées t:{{tenant_id}}:jobs:{{file}} (US-04-04)"
            );
            Some(queue)
        }
        _ => {
            tracing::warn!("REDIS_URL absent : file de jobs désactivée");
            None
        }
    };

    // Stockage objet privé (US-04-04) : préfixe `tenants/{tenant_id}/`, accès
    // uniquement par URL présignée SigV4 de courte durée (≤ 900 s).
    let _storage = match std::env::var("S3_ENDPOINT") {
        Ok(endpoint) if !endpoint.trim().is_empty() => {
            let config = tenant_db::storage::StorageConfig::depuis_env()
                .context("configuration du stockage objet S3 incomplète ou invalide (S3_*)")?;
            tracing::info!(
                bucket = %config.bucket(),
                region = %config.region(),
                "stockage objet prêt — préfixe tenants/{{tenant_id}}/, URLs présignées ≤ 900 s (US-04-04)"
            );
            Some(tenant_db::storage::TenantStorage::new(config))
        }
        _ => {
            tracing::warn!("S3_ENDPOINT absent : stockage objet désactivé");
            None
        }
    };

    tracing::info!(
        "Worker démarré — rôle applicatif vérifié, aucun job enregistré à ce stade (sprint S2)"
    );

    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("Arrêt du worker demandé");
    Ok(())
}
