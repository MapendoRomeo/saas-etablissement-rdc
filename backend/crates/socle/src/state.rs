//! État partagé de l'API (base, configuration de readiness, métriques,
//! transport e-mail transactionnel, configuration des sessions).

use std::sync::Arc;

use anyhow::Context;
use iam::{
    ACCESS_TOKEN_TTL_SECONDS, MFA_CHALLENGE_TTL_SECONDS, MFA_ENROLLMENT_TTL_SECONDS,
    REFRESH_TOKEN_TTL_SECONDS, SELECTION_TICKET_TTL_SECONDS, STEP_UP_TTL_SECONDS,
};
use sqlx::PgPool;
use tenant_db::TenantDb;

use crate::garde_fous::GardeFous;
use crate::mail::TransportEmail;
use crate::metrics::Metrics;

#[derive(Debug, Clone, Default)]
pub struct ReadinessConfig {
    /// URL Redis (`redis://host:port`) ; absente en développement si non configurée.
    pub redis_url: Option<String>,
    /// Endpoint S3-compatible (`http://host:port` ou `https://host`).
    pub s3_endpoint: Option<String>,
}

/// Configuration de signature et de durée de vie des sessions (US-02-04) et du
/// MFA TOTP (US-02-08).
///
/// Le secret HMAC-SHA256 (`AUTH_JWT_SECRET`) est lu depuis l'environnement,
/// jamais journalisé ni stocké dans le dépôt ; `.env.example` ne contient
/// qu'une valeur factice de développement local d'au moins 32 octets.
/// La clé de chiffrement des secrets TOTP (`AUTH_MFA_ENCRYPTION_KEY`,
/// optionnelle : absente, les endpoints MFA répondent `503 MFA_UNAVAILABLE`)
/// est dérivée par SHA-256 et n'est jamais journalisée.
#[derive(Clone)]
pub struct AuthConfig {
    secret: Arc<Vec<u8>>,
    mfa_key: Option<Arc<[u8; 32]>>,
    pub access_ttl_seconds: i64,
    pub selection_ttl_seconds: i64,
    pub refresh_ttl_seconds: i64,
    pub mfa_challenge_ttl_seconds: i64,
    pub mfa_enrollment_ttl_seconds: i64,
    pub step_up_ttl_seconds: i64,
}

impl AuthConfig {
    /// Lit `AUTH_JWT_SECRET` (obligatoire, ≥ 32 octets) et
    /// `AUTH_MFA_ENCRYPTION_KEY` (optionnel, ≥ 32 caractères si défini) depuis
    /// l'environnement.
    pub fn depuis_env() -> anyhow::Result<Self> {
        let secret = std::env::var("AUTH_JWT_SECRET").context(
            "AUTH_JWT_SECRET doit être défini (secret de signature des jetons d'accès, \
             au moins 32 caractères — voir .env.example et docs/runbooks/iam-auth.md)",
        )?;
        let mut config = Self::nouveau(&secret)?;
        if let Some(cle) = std::env::var("AUTH_MFA_ENCRYPTION_KEY")
            .ok()
            .map(|valeur| valeur.trim().to_string())
            .filter(|valeur| !valeur.is_empty())
        {
            let cle = iam::deriver_cle_mfa(&cle).context(
                "AUTH_MFA_ENCRYPTION_KEY doit contenir au moins 32 caractères \
                 (clé de chiffrement des secrets TOTP — voir .env.example)",
            )?;
            config.mfa_key = Some(Arc::new(cle));
        }
        Ok(config)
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
            mfa_key: None,
            access_ttl_seconds: ACCESS_TOKEN_TTL_SECONDS,
            selection_ttl_seconds: SELECTION_TICKET_TTL_SECONDS,
            refresh_ttl_seconds: REFRESH_TOKEN_TTL_SECONDS,
            mfa_challenge_ttl_seconds: MFA_CHALLENGE_TTL_SECONDS,
            mfa_enrollment_ttl_seconds: MFA_ENROLLMENT_TTL_SECONDS,
            step_up_ttl_seconds: STEP_UP_TTL_SECONDS,
        })
    }

    /// Secret de signature (jamais journalisé).
    pub fn secret(&self) -> &[u8] {
        &self.secret
    }

    /// Clé de chiffrement des secrets TOTP (jamais journalisée), absente si
    /// `AUTH_MFA_ENCRYPTION_KEY` n'est pas configurée.
    pub fn mfa_key(&self) -> Option<&[u8; 32]> {
        self.mfa_key.as_deref()
    }

    /// Configuration factice réservée aux tests (aucune valeur réelle).
    #[cfg(any(test, feature = "banc-essai"))]
    pub fn pour_tests() -> Self {
        Self::nouveau("secret-de-test-uniquement-non-produit-0123456789")
            .expect("secret de test conforme")
    }

    /// Configuration de test sans clé MFA (vérifie le refus `503`).
    #[cfg(any(test, feature = "banc-essai"))]
    pub fn pour_tests_sans_cle_mfa() -> Self {
        Self::pour_tests()
    }

    /// Configuration de test avec une clé MFA factice (aucune valeur réelle).
    #[cfg(any(test, feature = "banc-essai"))]
    pub fn pour_tests_avec_cle_mfa() -> Self {
        let mut config = Self::pour_tests();
        config.mfa_key = Some(Arc::new(
            iam::deriver_cle_mfa("cle-mfa-de-test-uniquement-non-produite-0123456789")
                .expect("clé MFA de test conforme"),
        ));
        config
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
    /// Garde-fous réseau : limitation de débit, en-têtes de sécurité, délai
    /// maximal et taille maximale de requête (US-04-05).
    pub garde_fous: Arc<GardeFous>,
}

impl AppState {
    /// Pool du rôle applicatif (`app_rw`), réservé aux sondes techniques et aux
    /// tables de plateforme via un chemin applicatif explicite.
    pub fn pool(&self) -> &PgPool {
        self.tenant_db.pool()
    }
}
