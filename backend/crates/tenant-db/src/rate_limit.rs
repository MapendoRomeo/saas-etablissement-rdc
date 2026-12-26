//! Limiteur de débit Redis à fenêtre fixe (US-04-05, FR-API-006,
//! architecture § 9.5).
//!
//! Chaque clé de débit est lue par `INCR` puis, au premier incrément de la
//! fenêtre, expirée par `EXPIRE` (durée bornée de 1 seconde à
//! [`FENETRE_MAX_SECONDES`]). Au-delà de la limite, la durée restante est lue
//! par `TTL` pour le `Retry-After` ; une expiration absente est réparée.
//!
//! Redis reste non autoritaire (ADR-005) : en cas d'erreur, l'appelant peut
//! échouer ouvert et journaliser l'indisponibilité. Les clés doivent porter le
//! préfixe `rl:` et ne contiennent que des caractères sûrs (aucun blanc ni
//! caractère de contrôle) : une clé forgée ne sort pas de son espace de noms.

use std::fmt;
use std::sync::Arc;

use crate::redis::{RedisConfig, RedisError, Reponse};

/// Durée maximale acceptée pour une fenêtre de limitation (24 heures).
pub const FENETRE_MAX_SECONDES: u32 = 24 * 60 * 60;
/// Longueur maximale d'une clé de débit (préfixe et identifiants compris).
pub const LONGUEUR_CLE_MAX: usize = 192;

/// Décision du limiteur de débit pour une requête.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionDebit {
    /// Requête autorisée ; nombre de requêtes encore disponibles dans la
    /// fenêtre courante.
    Autorise { restant: u32 },
    /// Requête refusée ; délai minimal avant réouverture de la fenêtre.
    Refuse { retry_after_secondes: u64 },
}

/// Erreur du limiteur de débit (aucune donnée secrète ni identifiant brut).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateLimitError {
    Configuration(String),
    CleInvalide,
    ParametreInvalide,
    Redis(String),
}

impl fmt::Display for RateLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message) => write!(f, "configuration Redis invalide : {message}"),
            Self::CleInvalide => f.write_str(
                "clé de débit invalide : préfixe « rl: » requis, caractères [A-Za-z0-9:_.-] \
                 uniquement, longueur bornée",
            ),
            Self::ParametreInvalide => write!(
                f,
                "paramètres de débit invalides : limite ≥ 1 et fenêtre entre 1 et \
                 {FENETRE_MAX_SECONDES} secondes"
            ),
            Self::Redis(message) => write!(f, "erreur Redis : {message}"),
        }
    }
}

impl std::error::Error for RateLimitError {}

impl From<RedisError> for RateLimitError {
    fn from(err: RedisError) -> Self {
        match err {
            RedisError::Configuration(message) => Self::Configuration(message),
            autre => Self::Redis(autre.to_string()),
        }
    }
}

/// Valide le format d'une clé de débit (`rl:` + caractères sûrs, longueur
/// bornée). Partagé par le limiteur Redis et le limiteur en mémoire de l'API.
pub fn cle_de_debit_valide(cle: &str) -> bool {
    cle.starts_with("rl:")
        && cle.len() > 3
        && cle.len() <= LONGUEUR_CLE_MAX
        && cle.bytes().all(|octet| {
            octet.is_ascii_alphanumeric() || matches!(octet, b':' | b'_' | b'-' | b'.')
        })
}

/// Valide une limite (≥ 1) et une fenêtre (1 à [`FENETRE_MAX_SECONDES`]).
pub fn parametres_debit_valides(limite: u32, fenetre_secondes: u32) -> bool {
    limite >= 1 && (1..=FENETRE_MAX_SECONDES).contains(&fenetre_secondes)
}

/// Limiteur de débit adossé à Redis (compteur à fenêtre fixe `INCR`/`EXPIRE`).
#[derive(Clone)]
pub struct LimiteurRedis {
    config: Arc<RedisConfig>,
}

impl LimiteurRedis {
    pub fn new(config: RedisConfig) -> Self {
        Self {
            config: Arc::new(config),
        }
    }

    /// Construit le limiteur depuis une URL `redis://…` (mot de passe jamais
    /// exposé).
    pub fn depuis_url(url: &str) -> Result<Self, RateLimitError> {
        Ok(Self::new(RedisConfig::depuis_url(url)?))
    }

    async fn entier(&self, args: &[&[u8]]) -> Result<i64, RateLimitError> {
        match self.config.executer(args).await? {
            Reponse::Entier(nombre) => Ok(nombre),
            autre => Err(RateLimitError::Redis(format!(
                "réponse Redis inattendue : {autre:?}"
            ))),
        }
    }

    /// Incrémente le compteur de la clé dans la fenêtre courante puis décide :
    /// autorisé tant que le compteur ne dépasse pas `limite`, refusé ensuite
    /// avec `Retry-After` issu du `TTL` restant.
    pub async fn verifier(
        &self,
        cle: &str,
        limite: u32,
        fenetre_secondes: u32,
    ) -> Result<DecisionDebit, RateLimitError> {
        if !cle_de_debit_valide(cle) {
            return Err(RateLimitError::CleInvalide);
        }
        if !parametres_debit_valides(limite, fenetre_secondes) {
            return Err(RateLimitError::ParametreInvalide);
        }
        let fenetre = fenetre_secondes.to_string();

        let compteur = self.entier(&[b"INCR", cle.as_bytes()]).await?;
        if compteur < 1 {
            return Err(RateLimitError::Redis(
                "compteur de débit Redis invalide".to_string(),
            ));
        }
        if compteur == 1 {
            let expire = self
                .entier(&[b"EXPIRE", cle.as_bytes(), fenetre.as_bytes()])
                .await?;
            if expire != 1 {
                return Err(RateLimitError::Redis(
                    "expiration de la clé de débit refusée par Redis".to_string(),
                ));
            }
        }

        if compteur > i64::from(limite) {
            return self.refus(cle, fenetre_secondes).await;
        }

        let restant = limite - u32::try_from(compteur).unwrap_or(limite);
        Ok(DecisionDebit::Autorise { restant })
    }

    /// Décide sans compter : refus si la clé a déjà atteint `limite` dans la
    /// fenêtre courante.
    pub async fn consulter(
        &self,
        cle: &str,
        limite: u32,
        fenetre_secondes: u32,
    ) -> Result<DecisionDebit, RateLimitError> {
        if !cle_de_debit_valide(cle) {
            return Err(RateLimitError::CleInvalide);
        }
        if !parametres_debit_valides(limite, fenetre_secondes) {
            return Err(RateLimitError::ParametreInvalide);
        }
        let compteur = match self.config.executer(&[b"GET", cle.as_bytes()]).await? {
            Reponse::Bulk(None) => 0,
            Reponse::Bulk(Some(octets)) => std::str::from_utf8(&octets)
                .ok()
                .and_then(|texte| texte.parse::<u32>().ok())
                .ok_or_else(|| {
                    RateLimitError::Redis("compteur de débit Redis invalide".to_string())
                })?,
            autre => {
                return Err(RateLimitError::Redis(format!(
                    "réponse Redis inattendue : {autre:?}"
                )));
            }
        };
        if compteur >= limite {
            return self.refus(cle, fenetre_secondes).await;
        }
        Ok(DecisionDebit::Autorise {
            restant: limite - compteur,
        })
    }

    async fn refus(
        &self,
        cle: &str,
        fenetre_secondes: u32,
    ) -> Result<DecisionDebit, RateLimitError> {
        let ttl = self.entier(&[b"TTL", cle.as_bytes()]).await?;
        let retry_after_secondes = if ttl > 0 {
            u64::try_from(ttl).unwrap_or(u64::from(fenetre_secondes))
        } else {
            // Expiration absente (`-1`) : on la repose pour borner la clé ;
            // clé déjà disparue (`-2`) : la fenêtre repart de zéro.
            if ttl == -1 {
                let fenetre = fenetre_secondes.to_string();
                let _ = self
                    .entier(&[b"EXPIRE", cle.as_bytes(), fenetre.as_bytes()])
                    .await;
            }
            u64::from(fenetre_secondes)
        };
        Ok(DecisionDebit::Refuse {
            retry_after_secondes: retry_after_secondes.max(1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redis::test_support::FakeRedis;

    #[tokio::test]
    async fn le_compteur_est_incremente_expire_et_refuse_au_dela_de_la_limite() {
        let faux = FakeRedis::demarrer().await;
        let limiteur = LimiteurRedis::depuis_url(&faux.url()).expect("limiteur");
        let cle = "rl:ip:0123456789abcdef:auth";

        assert_eq!(
            limiteur.verifier(cle, 2, 60).await.expect("1re requête"),
            DecisionDebit::Autorise { restant: 1 }
        );
        assert_eq!(
            limiteur.verifier(cle, 2, 60).await.expect("2e requête"),
            DecisionDebit::Autorise { restant: 0 }
        );
        match limiteur.verifier(cle, 2, 60).await.expect("3e requête") {
            DecisionDebit::Refuse {
                retry_after_secondes,
            } => {
                assert!(
                    (1..=60).contains(&retry_after_secondes),
                    "Retry-After hors fenêtre : {retry_after_secondes}"
                );
            }
            autre => panic!("refus attendu, obtenu : {autre:?}"),
        }

        let commandes = faux.commandes();
        assert!(
            commandes
                .iter()
                .any(|commande| { commande == &vec!["INCR".to_string(), cle.to_string()] })
        );
        let expirations = commandes
            .iter()
            .filter(|commande| {
                commande.as_slice() == ["EXPIRE".to_string(), cle.to_string(), "60".to_string()]
            })
            .count();
        assert_eq!(
            expirations, 1,
            "EXPIRE doit être posé au seul premier incrément de la fenêtre"
        );
        assert!(
            commandes
                .iter()
                .any(|commande| { commande == &vec!["TTL".to_string(), cle.to_string()] })
        );
        assert_eq!(faux.expiration(cle), Some(60));
    }

    #[tokio::test]
    async fn consulter_decide_sans_compter() {
        let faux = FakeRedis::demarrer().await;
        let limiteur = LimiteurRedis::depuis_url(&faux.url()).expect("limiteur");
        let cle = "rl:ip:0123456789abcdef:auth-echecs";
        for _ in 0..3 {
            assert_eq!(
                limiteur.consulter(cle, 1, 60).await.expect("clé absente"),
                DecisionDebit::Autorise { restant: 1 }
            );
        }
        limiteur.verifier(cle, 1, 60).await.expect("premier échec");
        assert!(matches!(
            limiteur.consulter(cle, 1, 60).await.expect("limite atteinte"),
            DecisionDebit::Refuse { retry_after_secondes } if (1..=60).contains(&retry_after_secondes)
        ));
        // Une expiration perdue est reposée : le refus ne dure jamais.
        let orpheline = "rl:ip:fedcba9876543210:auth-echecs";
        faux.ecrire_valeur_brute(orpheline, "5");
        assert_eq!(
            limiteur.consulter(orpheline, 1, 60).await.expect("refus"),
            DecisionDebit::Refuse {
                retry_after_secondes: 60
            }
        );
        assert_eq!(faux.expiration(orpheline), Some(60));
    }

    #[tokio::test]
    async fn des_cles_distinctes_ne_partagent_pas_leur_compteur() {
        let faux = FakeRedis::demarrer().await;
        let limiteur = LimiteurRedis::depuis_url(&faux.url()).expect("limiteur");
        let cle_a = "rl:tenant:11111111-1111-7111-8111-111111111111:auth";
        let cle_b = "rl:tenant:22222222-2222-7222-8222-222222222222:auth";

        assert_eq!(
            limiteur.verifier(cle_a, 1, 60).await.expect("clé A"),
            DecisionDebit::Autorise { restant: 0 }
        );
        assert!(matches!(
            limiteur
                .verifier(cle_a, 1, 60)
                .await
                .expect("clé A saturée"),
            DecisionDebit::Refuse { .. }
        ));
        assert_eq!(
            limiteur.verifier(cle_b, 1, 60).await.expect("clé B"),
            DecisionDebit::Autorise { restant: 0 }
        );
    }

    #[tokio::test]
    async fn les_cles_et_parametres_invalides_sont_refuses_avant_redis() {
        let faux = FakeRedis::demarrer().await;
        let limiteur = LimiteurRedis::depuis_url(&faux.url()).expect("limiteur");
        for invalide in [
            "",
            "rl:",
            "ip:203.0.113.10:auth",
            "rl:ip:cle avec espace",
            "rl:ip:cle\nnouvelle-ligne",
            "rl:ip:é",
        ] {
            assert_eq!(
                limiteur.verifier(invalide, 1, 60).await,
                Err(RateLimitError::CleInvalide),
                "clé invalide acceptée : {invalide:?}"
            );
        }
        let cle_trop_longue = format!("rl:{}", "a".repeat(LONGUEUR_CLE_MAX));
        assert_eq!(
            limiteur.verifier(&cle_trop_longue, 1, 60).await,
            Err(RateLimitError::CleInvalide)
        );
        assert_eq!(
            limiteur.verifier("rl:ip:valide", 0, 60).await,
            Err(RateLimitError::ParametreInvalide)
        );
        assert_eq!(
            limiteur
                .verifier("rl:ip:valide", 1, FENETRE_MAX_SECONDES + 1)
                .await,
            Err(RateLimitError::ParametreInvalide)
        );
        assert!(
            faux.commandes().is_empty(),
            "aucune commande Redis ne doit partir pour une entrée invalide"
        );
    }

    #[tokio::test]
    async fn une_expiration_absente_est_reparee_au_refus() {
        let faux = FakeRedis::demarrer().await;
        let limiteur = LimiteurRedis::depuis_url(&faux.url()).expect("limiteur");
        let cle = "rl:ip:cle-sans-expiration:auth";
        faux.ecrire_valeur_brute(cle, "5");

        match limiteur.verifier(cle, 2, 45).await.expect("refus") {
            DecisionDebit::Refuse {
                retry_after_secondes,
            } => assert_eq!(retry_after_secondes, 45),
            autre => panic!("refus attendu, obtenu : {autre:?}"),
        }
        assert_eq!(faux.expiration(cle), Some(45));
    }

    #[tokio::test]
    async fn une_erreur_redis_ne_divulgue_pas_le_mot_de_passe() {
        let limiteur =
            LimiteurRedis::depuis_url("redis://utilisateur:secret-tres-prive@127.0.0.1:1")
                .expect("configuration valide");
        let erreur = limiteur
            .verifier("rl:ip:test:auth", 1, 60)
            .await
            .expect_err("connexion impossible");
        let message = format!("{erreur} {erreur:?}");
        assert!(
            !message.contains("secret-tres-prive"),
            "secret exposé : {message}"
        );
    }
}
