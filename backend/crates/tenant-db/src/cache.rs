//! Cache Redis cloisonné par tenant (US-04-04, architecture § 6.4).
//!
//! Toute clé est préfixée `t:{tenant_id}:` par [`crate::scope::cache_key`]
//! (refus des clés vides, déjà préfixées, avec blanc ou caractère de contrôle)
//! et toute écriture exige une durée de vie (`EX`, de 1 seconde à
//! [`TTL_MAX_SECONDES`]). Une clé logique identique sous deux tenants produit
//! deux clés physiques distinctes : aucune valeur d'un tenant ne peut être
//! servie à un autre, même en cas de collision de nom de clé logique.

use std::fmt;
use std::sync::Arc;

use kernel::TenantId;

use crate::redis::{RedisConfig, RedisError, Reponse};
use crate::scope;

/// Durée de vie maximale acceptée pour une entrée de cache (7 jours).
pub const TTL_MAX_SECONDES: u32 = 7 * 24 * 60 * 60;

/// Erreur du cache tenant (aucune donnée secrète ni contenu de cache).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheError {
    Configuration(String),
    CleInvalide,
    TtlInvalide { max_secondes: u32 },
    Redis(String),
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message) => write!(f, "configuration Redis invalide : {message}"),
            Self::CleInvalide => f.write_str(
                "clé de cache invalide : vide, commençant par « : », avec blanc ou caractère de contrôle",
            ),
            Self::TtlInvalide { max_secondes } => write!(
                f,
                "durée de vie de cache obligatoire, entre 1 et {max_secondes} secondes"
            ),
            Self::Redis(message) => write!(f, "erreur Redis : {message}"),
        }
    }
}

impl std::error::Error for CacheError {}

impl From<RedisError> for CacheError {
    fn from(err: RedisError) -> Self {
        match err {
            RedisError::Configuration(message) => Self::Configuration(message),
            autre => Self::Redis(autre.to_string()),
        }
    }
}

/// Cache Redis dont chaque opération exige le tenant propriétaire de la clé.
#[derive(Clone)]
pub struct TenantCache {
    config: Arc<RedisConfig>,
}

impl TenantCache {
    pub fn new(config: RedisConfig) -> Self {
        Self {
            config: Arc::new(config),
        }
    }

    /// Construit un cache depuis une URL `redis://…` (mot de passe jamais exposé).
    pub fn depuis_url(url: &str) -> Result<Self, CacheError> {
        Ok(Self::new(RedisConfig::depuis_url(url)?))
    }

    fn cle(tenant: TenantId, key: &str) -> Result<String, CacheError> {
        scope::cache_key(tenant, key).ok_or(CacheError::CleInvalide)
    }

    fn valider_ttl(ttl_secondes: u32) -> Result<String, CacheError> {
        if ttl_secondes == 0 || ttl_secondes > TTL_MAX_SECONDES {
            return Err(CacheError::TtlInvalide {
                max_secondes: TTL_MAX_SECONDES,
            });
        }
        Ok(ttl_secondes.to_string())
    }

    /// Lit la valeur d'une clé logique dans l'espace du tenant.
    pub async fn get(&self, tenant: TenantId, key: &str) -> Result<Option<Vec<u8>>, CacheError> {
        let cle = Self::cle(tenant, key)?;
        match self.config.executer(&[b"GET", cle.as_bytes()]).await? {
            Reponse::Bulk(valeur) => Ok(valeur),
            autre => Err(CacheError::Redis(format!(
                "réponse GET inattendue : {autre:?}"
            ))),
        }
    }

    /// Écrit une valeur avec une durée de vie obligatoire (`EX`).
    pub async fn set(
        &self,
        tenant: TenantId,
        key: &str,
        value: &[u8],
        ttl_secondes: u32,
    ) -> Result<(), CacheError> {
        let cle = Self::cle(tenant, key)?;
        let ttl = Self::valider_ttl(ttl_secondes)?;
        let reponse = self
            .config
            .executer(&[b"SET", cle.as_bytes(), value, b"EX", ttl.as_bytes()])
            .await?;
        match reponse {
            Reponse::Simple(ref texte) if texte == "OK" => Ok(()),
            autre => Err(CacheError::Redis(format!(
                "réponse SET inattendue : {autre:?}"
            ))),
        }
    }

    /// Supprime une clé ; `true` si la clé existait.
    pub async fn delete(&self, tenant: TenantId, key: &str) -> Result<bool, CacheError> {
        let cle = Self::cle(tenant, key)?;
        match self.config.executer(&[b"DEL", cle.as_bytes()]).await? {
            Reponse::Entier(nombre) => Ok(nombre > 0),
            autre => Err(CacheError::Redis(format!(
                "réponse DEL inattendue : {autre:?}"
            ))),
        }
    }

    /// Invalide explicitement plusieurs clés du tenant (changement de rôle,
    /// réglages ou année scolaire) ; retourne le nombre de clés supprimées.
    pub async fn invalider(&self, tenant: TenantId, keys: &[&str]) -> Result<usize, CacheError> {
        if keys.is_empty() {
            return Ok(0);
        }
        let mut args: Vec<Vec<u8>> = Vec::with_capacity(keys.len() + 1);
        args.push(b"DEL".to_vec());
        for key in keys {
            args.push(Self::cle(tenant, key)?.into_bytes());
        }
        let references: Vec<&[u8]> = args.iter().map(Vec::as_slice).collect();
        match self.config.executer(&references).await? {
            Reponse::Entier(nombre) => Ok(usize::try_from(nombre).unwrap_or(0)),
            autre => Err(CacheError::Redis(format!(
                "réponse DEL inattendue : {autre:?}"
            ))),
        }
    }

    /// Durée de vie restante d'une clé (`-2` absente, `-1` sans expiration).
    pub async fn ttl(&self, tenant: TenantId, key: &str) -> Result<i64, CacheError> {
        let cle = Self::cle(tenant, key)?;
        match self.config.executer(&[b"TTL", cle.as_bytes()]).await? {
            Reponse::Entier(secondes) => Ok(secondes),
            autre => Err(CacheError::Redis(format!(
                "réponse TTL inattendue : {autre:?}"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redis::test_support::FakeRedis;

    #[tokio::test]
    async fn les_cles_sont_prefixees_expirantes_et_isolees_par_tenant() {
        let faux = FakeRedis::demarrer().await;
        let cache = TenantCache::depuis_url(&faux.url()).expect("cache");
        let tenant_a = TenantId::new();
        let tenant_b = TenantId::new();

        cache
            .set(tenant_a, "tableau-de-bord:eleves", b"donnees-a", 120)
            .await
            .expect("écriture tenant A");

        let cle_a = scope::cache_key(tenant_a, "tableau-de-bord:eleves").expect("clé A");
        let cle_b = scope::cache_key(tenant_b, "tableau-de-bord:eleves").expect("clé B");
        assert_ne!(cle_a, cle_b);
        assert_eq!(
            cache
                .get(tenant_a, "tableau-de-bord:eleves")
                .await
                .expect("lecture tenant A"),
            Some(b"donnees-a".to_vec())
        );
        assert_eq!(
            cache
                .get(tenant_b, "tableau-de-bord:eleves")
                .await
                .expect("lecture tenant B"),
            None,
            "le tenant B ne doit pas lire la valeur du tenant A"
        );

        let commandes = faux.commandes();
        assert!(commandes.iter().any(|commande| {
            commande
                == &vec![
                    "SET".to_string(),
                    cle_a.clone(),
                    "donnees-a".to_string(),
                    "EX".to_string(),
                    "120".to_string(),
                ]
        }));
        assert!(
            commandes
                .iter()
                .any(|commande| commande == &vec!["GET".to_string(), cle_b.clone()])
        );
        assert!(
            commandes
                .iter()
                .filter(|commande| commande.first().map(String::as_str) == Some("SET"))
                .all(|commande| commande.iter().any(|argument| argument == "EX")),
            "toute écriture doit porter un EX"
        );
        assert_eq!(faux.expiration(&cle_a), Some(120));
        assert_eq!(
            cache
                .ttl(tenant_a, "tableau-de-bord:eleves")
                .await
                .expect("ttl"),
            120
        );
    }

    #[tokio::test]
    async fn le_ttl_est_obligatoire_et_borne_sans_commande_envoyee() {
        let faux = FakeRedis::demarrer().await;
        let cache = TenantCache::depuis_url(&faux.url()).expect("cache");
        let tenant = TenantId::new();
        for ttl in [0, TTL_MAX_SECONDES + 1] {
            assert_eq!(
                cache.set(tenant, "cle", b"valeur", ttl).await,
                Err(CacheError::TtlInvalide {
                    max_secondes: TTL_MAX_SECONDES
                })
            );
        }
        assert!(
            faux.commandes().is_empty(),
            "aucune commande ne doit partir avec un TTL invalide"
        );
    }

    #[tokio::test]
    async fn les_cles_invalides_sont_refusees_sans_commande_envoyee() {
        let faux = FakeRedis::demarrer().await;
        let cache = TenantCache::depuis_url(&faux.url()).expect("cache");
        let tenant = TenantId::new();
        for invalide in [
            "",
            ":deja-prefixee",
            "cle avec espace",
            "cle\nnouvelle-ligne",
        ] {
            assert_eq!(
                cache.get(tenant, invalide).await,
                Err(CacheError::CleInvalide),
                "clé invalide acceptée : {invalide:?}"
            );
            assert_eq!(
                cache.set(tenant, invalide, b"v", 60).await,
                Err(CacheError::CleInvalide),
                "clé invalide acceptée : {invalide:?}"
            );
        }
        assert!(
            faux.commandes().is_empty(),
            "aucune commande ne doit partir avec une clé invalide"
        );
    }

    #[tokio::test]
    async fn la_suppression_et_l_invalidation_sont_cloisonnees() {
        let faux = FakeRedis::demarrer().await;
        let cache = TenantCache::depuis_url(&faux.url()).expect("cache");
        let tenant_a = TenantId::new();
        let tenant_b = TenantId::new();

        cache.set(tenant_a, "roles", b"a1", 60).await.expect("set");
        cache
            .set(tenant_a, "reglages", b"a2", 60)
            .await
            .expect("set");
        cache.set(tenant_b, "roles", b"b1", 60).await.expect("set");

        assert!(!cache.delete(tenant_b, "reglages").await.expect("delete B"));
        assert_eq!(
            cache
                .invalider(tenant_a, &["roles", "reglages"])
                .await
                .expect("invalider A"),
            2
        );
        assert_eq!(cache.get(tenant_a, "roles").await.expect("get A"), None);
        assert_eq!(
            cache.get(tenant_b, "roles").await.expect("get B"),
            Some(b"b1".to_vec()),
            "l'invalidation du tenant A ne touche pas le tenant B"
        );
        assert_eq!(cache.invalider(tenant_a, &[]).await.expect("liste vide"), 0);
        assert!(cache.delete(tenant_b, "roles").await.expect("delete B"));
    }

    #[tokio::test]
    async fn la_configuration_accepte_auth_et_base_sans_exposer_le_mot_de_passe() {
        let faux = FakeRedis::demarrer().await;
        let url = format!("redis://:mot-de-passe-de-test@{}", faux.adresse);
        let config = RedisConfig::depuis_url(&url).expect("configuration");
        assert_eq!(config.host(), "127.0.0.1");
        assert_eq!(
            faux.adresse
                .rsplit_once(':')
                .and_then(|(_, port)| port.parse::<u16>().ok()),
            Some(config.port())
        );
        assert!(!format!("{config:?}").contains("mot-de-passe-de-test"));
        assert_eq!(
            RedisConfig::depuis_url("http://127.0.0.1:6379")
                .expect_err("préfixe refusé")
                .to_string(),
            "URL Redis invalide : préfixe redis:// attendu"
        );
        let cache = TenantCache::new(
            RedisConfig::depuis_url(&format!(
                "redis://utilisateur:mot-de-passe-de-test@{}",
                faux.adresse
            ))
            .expect("configuration"),
        );
        cache
            .set(TenantId::new(), "cle", b"valeur", 30)
            .await
            .expect("écriture authentifiée");
        let commandes = faux.commandes();
        assert_eq!(
            commandes.first(),
            Some(&vec![
                "AUTH".to_string(),
                "utilisateur".to_string(),
                "mot-de-passe-de-test".to_string(),
            ])
        );
        let avec_base = TenantCache::depuis_url(&format!("redis://{}/3", faux.adresse))
            .expect("cache avec base");
        avec_base
            .set(TenantId::new(), "cle", b"valeur", 30)
            .await
            .expect("écriture avec base");
        assert!(
            faux.commandes()
                .iter()
                .any(|commande| commande == &vec!["SELECT".to_string(), "3".to_string()])
        );
    }
}
