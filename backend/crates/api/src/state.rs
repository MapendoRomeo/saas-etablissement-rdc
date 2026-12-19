//! État partagé de l'API (base, configuration de readiness, métriques,
//! transport e-mail transactionnel).

use std::sync::Arc;

use sqlx::PgPool;
use tenant_db::TenantDb;

use crate::mail::TransportEmail;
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
    /// Seul point d'accès prévu aux tables métier soumises à RLS (US-04-01).
    pub tenant_db: TenantDb,
    pub readiness: ReadinessConfig,
    pub metrics: Arc<Metrics>,
    /// Port d'envoi des e-mails transactionnels (US-02-03).
    pub mailer: Arc<dyn TransportEmail>,
}

impl AppState {
    /// Pool du rôle applicatif (`app_rw`), réservé aux sondes techniques et aux
    /// tables de plateforme via un chemin applicatif explicite.
    pub fn pool(&self) -> &PgPool {
        self.tenant_db.pool()
    }
}
