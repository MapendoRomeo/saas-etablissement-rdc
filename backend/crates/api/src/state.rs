//! État partagé de l'API (base, configuration de readiness, métriques,
//! transport e-mail transactionnel, configuration des sessions).

use std::sync::Arc;

use anyhow::Context;
use iam::{ACCESS_TOKEN_TTL_SECONDS, REFRESH_TOKEN_TTL_SECONDS, SELECTION_TICKET_TTL_SECONDS};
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

/// Configuration de signature et de durée de vie des sessions (US-02-04).
///
/// Le secret HMAC-SHA256 (`AUTH_JWT_SECRET`) est lu depuis l'environnement,
/// jamais journalisé ni stocké dans le dépôt ; `.env.example` ne contient
/// qu'une valeur factice de développement local d'au moins 32 octets.
#[derive(Clone)]
pub struct AuthConfig {
    secret: Arc<Vec<u8>>,
    pub access_ttl_seconds: i64,
    pub selection_ttl_seconds: i64,
    pub refresh_ttl_seconds: i64,
}

impl AuthConfig {
    /// Lit `AUTH_JWT_SECRET` depuis l'environnement (obligatoire, ≥ 32 octets).
    pub fn depuis_env() -> anyhow::Result<Self> {
        let secret = std::env::var("AUTH_JWT_SECRET").context(
            "AUTH_JWT_SECRET doit être défini (secret de signature des jetons d'accès, \
             au moins 32 caractères — voir .env.example et docs/runbooks/iam-auth.md)",
        )?;
        Self::nouveau(&secret)
    }

    /// Valide et construit la configuration à partir d'un secret brut.
    pub fn nouveau(secret: &str) -> anyhow::Result<Self> {
        let secret = secret.trim();
        if secret.len() < 32 {
            anyhow::bail!(
                "AUTH_JWT_SECRET doit contenir au moins 32 caractères (secret de signature HS256)"
            );
        }
        Ok(Self {
            secret: Arc::new(secret.as_bytes().to_vec()),
            access_ttl_seconds: ACCESS_TOKEN_TTL_SECONDS,
            selection_ttl_seconds: SELECTION_TICKET_TTL_SECONDS,
            refresh_ttl_seconds: REFRESH_TOKEN_TTL_SECONDS,
        })
    }

    /// Secret de signature (jamais journalisé).
    pub fn secret(&self) -> &[u8] {
        &self.secret
    }

    /// Configuration factice réservée aux tests (aucune valeur réelle).
    #[cfg(test)]
    pub fn pour_tests() -> Self {
        Self::nouveau("secret-de-test-uniquement-non-produit-0123456789")
            .expect("secret de test conforme")
    }
}

#[derive(Clone)]
pub struct AppState {
    /// Seul point d'accès prévu aux tables métier soumises à RLS (US-04-01).
    pub tenant_db: TenantDb,
    pub readiness: ReadinessConfig,
    pub metrics: Arc<Metrics>,
    /// Port d'envoi des e-mails transactionnels (US-02-03).
    pub mailer: Arc<dyn TransportEmail>,
    /// Signature et durées de vie des jetons de session (US-02-04).
    pub auth: AuthConfig,
}

impl AppState {
    /// Pool du rôle applicatif (`app_rw`), réservé aux sondes techniques et aux
    /// tables de plateforme via un chemin applicatif explicite.
    pub fn pool(&self) -> &PgPool {
        self.tenant_db.pool()
    }
}
