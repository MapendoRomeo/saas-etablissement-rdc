//! Stockage objet S3-compatible cloisonné par tenant et URLs présignées
//! (US-04-04, architecture § 6.4 et § 9.6).
//!
//! Chaque objet est rangé sous le préfixe `tenants/{tenant_id}/` via
//! [`crate::scope::storage_key`] (refus des chemins absolus, remontées `..`,
//! séparateurs Windows et segments vides) dans un bucket privé. L'accès se fait
//! uniquement par une URL présignée SigV4 de courte durée (900 s maximum),
//! signée localement avec `ring` (HMAC-SHA256) ; le bucket n'est jamais rendu
//! public et l'URL ne contient que le préfixe tenant et le chemin relatif de
//! l'objet, jamais de secret.

use std::fmt;
use std::sync::Arc;

use kernel::TenantId;
use ring::digest;
use ring::hmac;

use crate::scope;

/// Durée de vie maximale d'une URL présignée (15 minutes).
pub const MAX_PRESIGN_TTL_SECONDS: u32 = 900;

/// Erreur de configuration ou de génération d'URL présignée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    Configuration(String),
    CleInvalide,
    TtlInvalide { max_secondes: u32 },
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message) => {
                write!(f, "configuration du stockage objet invalide : {message}")
            }
            Self::CleInvalide => f.write_str(
                "chemin de stockage invalide : vide, absolu, avec séparateur Windows, \
                 segment vide, « . », « .. » ou caractère de contrôle",
            ),
            Self::TtlInvalide { max_secondes } => write!(
                f,
                "durée de vie d'URL présignée obligatoire, entre 1 et {max_secondes} secondes"
            ),
        }
    }
}

impl std::error::Error for StorageError {}

/// Configuration d'un stockage objet S3-compatible (bucket privé).
///
/// Le secret de signature n'apparaît dans aucune sortie `Debug`.
#[derive(Clone)]
pub struct StorageConfig {
    endpoint: String,
    host: String,
    region: String,
    bucket: String,
    access_key_id: String,
    secret_access_key: String,
}

impl fmt::Debug for StorageConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StorageConfig")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("bucket", &self.bucket)
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &"<masqué>")
            .finish()
    }
}

impl StorageConfig {
    /// Valide et construit une configuration (endpoint `http(s)://hôte[:port]`).
    pub fn nouveau(
        endpoint: &str,
        region: &str,
        bucket: &str,
        access_key_id: &str,
        secret_access_key: &str,
    ) -> Result<Self, StorageError> {
        let endpoint = endpoint.trim().trim_end_matches('/').to_string();
        let (schema, autorite) = endpoint.split_once("://").ok_or_else(|| {
            StorageError::Configuration(
                "S3_ENDPOINT invalide : préfixe http:// ou https:// attendu".to_string(),
            )
        })?;
        if schema != "http" && schema != "https" {
            return Err(StorageError::Configuration(
                "S3_ENDPOINT invalide : préfixe http:// ou https:// attendu".to_string(),
            ));
        }
        if autorite.is_empty()
            || autorite.contains('/')
            || autorite
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(StorageError::Configuration(
                "S3_ENDPOINT invalide : hôte (et port éventuel) attendu sans chemin".to_string(),
            ));
        }

        let region = region.trim();
        if region.is_empty()
            || !region
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(StorageError::Configuration(
                "S3_REGION invalide : caractères autorisés a-z, 0-9 et « - »".to_string(),
            ));
        }

        let bucket = bucket.trim();
        let bucket_valide = (3..=63).contains(&bucket.len())
            && bucket
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
            && !bucket.starts_with(['-', '.'])
            && !bucket.ends_with(['-', '.'])
            && !bucket.contains("..");
        if !bucket_valide {
            return Err(StorageError::Configuration(
                "S3_BUCKET invalide : 3 à 63 caractères [a-z0-9.-], sans « .. »".to_string(),
            ));
        }

        let access_key_id = access_key_id.trim();
        if access_key_id.is_empty()
            || access_key_id
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '/' || c == '?' || c == '#')
        {
            return Err(StorageError::Configuration(
                "S3_ACCESS_KEY_ID invalide : identifiant non vide sans blanc ni « /?# »"
                    .to_string(),
            ));
        }

        let secret_access_key = secret_access_key.trim();
        if secret_access_key.is_empty() || secret_access_key.chars().any(char::is_control) {
            return Err(StorageError::Configuration(
                "S3_SECRET_ACCESS_KEY invalide : secret non vide attendu".to_string(),
            ));
        }

        Ok(Self {
            host: autorite.to_string(),
            endpoint,
            region: region.to_string(),
            bucket: bucket.to_string(),
            access_key_id: access_key_id.to_string(),
            secret_access_key: secret_access_key.to_string(),
        })
    }

    /// Lit `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID` et
    /// `S3_SECRET_ACCESS_KEY` depuis l'environnement.
    ///
    /// Les erreurs nomment la variable manquante ou invalide, jamais sa valeur.
    pub fn depuis_env() -> Result<Self, StorageError> {
        let lire = |nom: &str| -> Result<String, StorageError> {
            match std::env::var(nom) {
                Ok(valeur) if !valeur.trim().is_empty() => Ok(valeur),
                _ => Err(StorageError::Configuration(format!(
                    "{nom} doit être défini pour le stockage objet S3-compatible"
                ))),
            }
        };
        Self::nouveau(
            &lire("S3_ENDPOINT")?,
            &lire("S3_REGION")?,
            &lire("S3_BUCKET")?,
            &lire("S3_ACCESS_KEY_ID")?,
            &lire("S3_SECRET_ACCESS_KEY")?,
        )
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn region(&self) -> &str {
        &self.region
    }

    pub fn bucket(&self) -> &str {
        &self.bucket
    }

    pub fn access_key_id(&self) -> &str {
        &self.access_key_id
    }
}

/// Stockage objet dont chaque URL présignée est liée à un tenant.
#[derive(Clone)]
pub struct TenantStorage {
    config: Arc<StorageConfig>,
}

impl TenantStorage {
    pub fn new(config: StorageConfig) -> Self {
        Self {
            config: Arc::new(config),
        }
    }

    pub fn config(&self) -> &StorageConfig {
        &self.config
    }

    /// URL présignée `GET` de courte durée pour un objet du tenant.
    ///
    /// `horodatage_unix` est le moment de signature (secondes Unix) ; l'URL
    /// expire après `ttl_secondes` (1 à [`MAX_PRESIGN_TTL_SECONDS`]).
    pub fn presign_get(
        &self,
        tenant: TenantId,
        relative_path: &str,
        ttl_secondes: u32,
        horodatage_unix: u64,
    ) -> Result<String, StorageError> {
        self.presigner("GET", tenant, relative_path, ttl_secondes, horodatage_unix)
    }

    /// URL présignée `PUT` de courte durée pour déposer un objet sous le
    /// préfixe du tenant.
    pub fn presign_put(
        &self,
        tenant: TenantId,
        relative_path: &str,
        ttl_secondes: u32,
        horodatage_unix: u64,
    ) -> Result<String, StorageError> {
        self.presigner("PUT", tenant, relative_path, ttl_secondes, horodatage_unix)
    }

    fn presigner(
        &self,
        methode: &str,
        tenant: TenantId,
        relative_path: &str,
        ttl_secondes: u32,
        horodatage_unix: u64,
    ) -> Result<String, StorageError> {
        if ttl_secondes == 0 || ttl_secondes > MAX_PRESIGN_TTL_SECONDS {
            return Err(StorageError::TtlInvalide {
                max_secondes: MAX_PRESIGN_TTL_SECONDS,
            });
        }
        let cle = scope::storage_key(tenant, relative_path).ok_or(StorageError::CleInvalide)?;
        let amz_date = date_amz(horodatage_unix);
        let (requete_canonique, signature) =
            parties_signees(&self.config, methode, &cle, ttl_secondes, &amz_date);
        let chemin = format!(
            "{}/{}/{}",
            self.config.endpoint,
            self.config.bucket,
            encoder_rfc3986(&cle, true)
        );
        Ok(format!(
            "{chemin}?{requete_canonique}&X-Amz-Signature={signature}"
        ))
    }
}

/// Encode une chaîne selon RFC 3986 (caractères non réservés conservés,
/// `%XX` en majuscules) ; `/` est conservé pour les chemins.
fn encoder_rfc3986(valeur: &str, conserver_slash: bool) -> String {
    let mut sortie = String::with_capacity(valeur.len());
    for octet in valeur.bytes() {
        let non_reserve =
            octet.is_ascii_alphanumeric() || matches!(octet, b'-' | b'_' | b'.' | b'~');
        if non_reserve || (conserver_slash && octet == b'/') {
            sortie.push(octet as char);
        } else {
            sortie.push_str(&format!("%{octet:02X}"));
        }
    }
    sortie
}

/// Date SigV4 `AAAAMMJJTHHMMSSZ` à partir de secondes Unix (UTC).
fn date_amz(horodatage_unix: u64) -> String {
    let jours = (horodatage_unix / 86_400) as i64;
    let reste = horodatage_unix % 86_400;
    let (annee, mois, jour) = civil_depuis_jours(jours);
    let heure = reste / 3_600;
    let minute = (reste % 3_600) / 60;
    let seconde = reste % 60;
    format!("{annee:04}{mois:02}{jour:02}T{heure:02}{minute:02}{seconde:02}Z")
}

/// Conversion jours depuis l'époque Unix → (année, mois, jour) grégorien UTC
/// (algorithme de Howard Hinnant).
fn civil_depuis_jours(jours: i64) -> (i64, u32, u32) {
    let z = jours + 719_468;
    let ere = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - ere * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let annee_base = yoe as i64 + ere * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let jour = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mois = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let annee = if mois <= 2 {
        annee_base + 1
    } else {
        annee_base
    };
    (annee, mois, jour)
}

/// Calcule la requête canonique (sans signature) et la signature SigV4 d'une
/// URL présignée `GET`/`PUT` en mode path-style.
fn parties_signees(
    config: &StorageConfig,
    methode: &str,
    cle: &str,
    ttl_secondes: u32,
    amz_date: &str,
) -> (String, String) {
    let jour = &amz_date[..8];
    let portee = format!("{jour}/{}/s3/aws4_request", config.region);
    let identifiant = encoder_rfc3986(&format!("{}/{portee}", config.access_key_id), false);
    let requete_canonique = [
        "X-Amz-Algorithm=AWS4-HMAC-SHA256".to_string(),
        format!("X-Amz-Credential={identifiant}"),
        format!("X-Amz-Date={amz_date}"),
        format!("X-Amz-Expires={ttl_secondes}"),
        "X-Amz-SignedHeaders=host".to_string(),
    ]
    .join("&");
    let uri_canonique = format!("/{}/{}", config.bucket, encoder_rfc3986(cle, true));
    let requete = format!(
        "{methode}\n{uri_canonique}\n{requete_canonique}\nhost:{}\n\nhost\nUNSIGNED-PAYLOAD",
        config.host
    );
    let empreinte = hex::encode(digest::digest(&digest::SHA256, requete.as_bytes()).as_ref());
    let a_signer = format!("AWS4-HMAC-SHA256\n{amz_date}\n{portee}\n{empreinte}");
    let cle_signature = hmac_sha256(
        &hmac_sha256(
            &hmac_sha256(
                &hmac_sha256(
                    format!("AWS4{}", config.secret_access_key).as_bytes(),
                    jour.as_bytes(),
                ),
                config.region.as_bytes(),
            ),
            b"s3",
        ),
        b"aws4_request",
    );
    let signature = hex::encode(hmac_sha256(&cle_signature, a_signer.as_bytes()));
    (requete_canonique, signature)
}

fn hmac_sha256(cle: &[u8], donnees: &[u8]) -> Vec<u8> {
    let cle_hmac = hmac::Key::new(hmac::HMAC_SHA256, cle);
    hmac::sign(&cle_hmac, donnees).as_ref().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configuration_test() -> StorageConfig {
        StorageConfig::nouveau(
            "http://127.0.0.1:9000",
            "us-east-1",
            "saas-etablissement-dev",
            "saas_minio",
            "secret-de-test-non-reel",
        )
        .expect("configuration de test")
    }

    #[test]
    fn les_dates_sigv4_sont_formatees_en_utc() {
        assert_eq!(date_amz(0), "19700101T000000Z");
        assert_eq!(date_amz(1_369_353_600), "20130524T000000Z");
        assert_eq!(date_amz(1_700_000_000), "20231114T221320Z");
        assert_eq!(date_amz(1_709_164_800), "20240229T000000Z");
    }

    #[test]
    fn les_urls_presignees_portent_le_prefixe_tenant_et_le_bucket_prive() {
        let stockage = TenantStorage::new(configuration_test());
        let tenant_a = TenantId::new();
        let tenant_b = TenantId::new();
        let url_a = stockage
            .presign_get(tenant_a, "eleves/bulletins/2026.pdf", 300, 1_700_000_000)
            .expect("URL A");
        let url_b = stockage
            .presign_get(tenant_b, "eleves/bulletins/2026.pdf", 300, 1_700_000_000)
            .expect("URL B");
        assert!(url_a.starts_with(&format!(
            "http://127.0.0.1:9000/saas-etablissement-dev/tenants/{tenant_a}/eleves/bulletins/2026.pdf?"
        )));
        assert!(url_b.starts_with(&format!(
            "http://127.0.0.1:9000/saas-etablissement-dev/tenants/{tenant_b}/eleves/bulletins/2026.pdf?"
        )));
        assert!(url_a.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256"));
        assert!(url_a.contains("X-Amz-Expires=300"));
        assert!(url_a.contains("X-Amz-SignedHeaders=host"));
        assert!(
            url_a
                .contains("X-Amz-Credential=saas_minio%2F20231114%2Fus-east-1%2Fs3%2Faws4_request")
        );
        assert!(!url_a.contains("secret-de-test-non-reel"));
        assert_ne!(url_a, url_b);
        assert!(!url_b.contains(&tenant_a.to_string()));
    }

    #[test]
    fn les_chemins_et_ttl_invalides_sont_refuses() {
        let stockage = TenantStorage::new(configuration_test());
        let tenant = TenantId::new();
        for invalide in [
            "",
            "/absolu.pdf",
            "../autre-tenant/secret.pdf",
            "eleves/../../autre-tenant/secret.pdf",
            "eleves/./fiche.pdf",
            "eleves//fiche.pdf",
            "eleves\\fiche.pdf",
            "eleves/fiche\n.pdf",
        ] {
            assert!(
                matches!(
                    stockage.presign_get(tenant, invalide, 60, 1_700_000_000),
                    Err(StorageError::CleInvalide)
                ),
                "chemin invalide accepté : {invalide:?}"
            );
        }
        for ttl in [0, MAX_PRESIGN_TTL_SECONDS + 1] {
            assert_eq!(
                stockage.presign_get(tenant, "eleves/fiche.pdf", ttl, 1_700_000_000),
                Err(StorageError::TtlInvalide {
                    max_secondes: MAX_PRESIGN_TTL_SECONDS
                })
            );
            assert_eq!(
                stockage.presign_put(tenant, "eleves/fiche.pdf", ttl, 1_700_000_000),
                Err(StorageError::TtlInvalide {
                    max_secondes: MAX_PRESIGN_TTL_SECONDS
                })
            );
        }
    }

    #[test]
    fn la_signature_est_deterministe_et_detecte_une_alteration() {
        let config = configuration_test();
        let tenant = TenantId::new();
        let cle = scope::storage_key(tenant, "eleves/fiche.pdf").expect("clé");
        let date = date_amz(1_700_000_000);
        let (requete, signature) = parties_signees(&config, "GET", &cle, 300, &date);
        let (requete_bis, signature_bis) = parties_signees(&config, "GET", &cle, 300, &date);
        assert_eq!(requete, requete_bis);
        assert_eq!(signature, signature_bis);
        assert_eq!(signature.len(), 64);

        let (_, autre_ttl) = parties_signees(&config, "GET", &cle, 301, &date);
        let (_, autre_methode) = parties_signees(&config, "PUT", &cle, 300, &date);
        let (_, autre_chemin) = parties_signees(
            &config,
            "GET",
            &scope::storage_key(tenant, "eleves/autre.pdf").expect("clé"),
            300,
            &date,
        );
        let (_, autre_secret) = parties_signees(
            &StorageConfig::nouveau(
                "http://127.0.0.1:9000",
                "us-east-1",
                "saas-etablissement-dev",
                "saas_minio",
                "un-autre-secret-de-test-non-reel",
            )
            .expect("configuration"),
            "GET",
            &cle,
            300,
            &date,
        );
        for differente in [&autre_ttl, &autre_methode, &autre_chemin, &autre_secret] {
            assert_ne!(&signature, differente);
        }
    }

    #[test]
    fn la_configuration_est_validee_et_le_secret_est_masque() {
        let config = configuration_test();
        assert_eq!(config.host(), "127.0.0.1:9000");
        assert!(!format!("{config:?}").contains("secret-de-test-non-reel"));
        assert!(format!("{config:?}").contains("<masqué>"));
        for (endpoint, region, bucket, cle, secret) in [
            (
                "ftp://127.0.0.1:9000",
                "us-east-1",
                "bucket-valide",
                "cle",
                "secret",
            ),
            (
                "http://127.0.0.1:9000/chemin",
                "us-east-1",
                "bucket-valide",
                "cle",
                "secret",
            ),
            ("http://", "us-east-1", "bucket-valide", "cle", "secret"),
            (
                "http://127.0.0.1:9000",
                "us east",
                "bucket-valide",
                "cle",
                "secret",
            ),
            ("http://127.0.0.1:9000", "us-east-1", "ab", "cle", "secret"),
            (
                "http://127.0.0.1:9000",
                "us-east-1",
                "Bucket/Maj",
                "cle",
                "secret",
            ),
            (
                "http://127.0.0.1:9000",
                "us-east-1",
                "bucket-valide",
                "",
                "secret",
            ),
            (
                "http://127.0.0.1:9000",
                "us-east-1",
                "bucket-valide",
                "cle",
                "",
            ),
        ] {
            assert!(
                StorageConfig::nouveau(endpoint, region, bucket, cle, secret).is_err(),
                "configuration invalide acceptée : {endpoint} {region} {bucket}"
            );
        }
    }

    #[test]
    fn le_put_signale_la_methode_dans_l_empreinte() {
        let config = configuration_test();
        let tenant = TenantId::new();
        let cle = scope::storage_key(tenant, "eleves/fiche.pdf").expect("clé");
        let date = date_amz(1_700_000_000);
        let (_, signature_get) = parties_signees(&config, "GET", &cle, 60, &date);
        let stockage = TenantStorage::new(config);
        let url_put = stockage
            .presign_put(tenant, "eleves/fiche.pdf", 60, 1_700_000_000)
            .expect("URL PUT");
        let signature_put = url_put
            .rsplit_once("X-Amz-Signature=")
            .map(|(_, signature)| signature.to_string())
            .expect("signature présente");
        assert_ne!(signature_get, signature_put);
        assert_eq!(signature_put.len(), 64);
    }
}
