//! État partagé de l'API (base, configuration de readiness, métriques).

use std::sync::Arc;

use sqlx::PgPool;

use crate::metrics::Metrics;

#[derive(Debug, Clone, Default)]
pub struct ReadinessConfig {
    /// URL Redis (`redis://host:port`) ; absente en développement si non configurée.
    pub redis_url: Option<String>,
    /// Endpoint S3-compatible (`http://host:port` ou `https://host`).
    pub s3_endpoint: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub readiness: ReadinessConfig,
    pub metrics: Arc<Metrics>,
}
