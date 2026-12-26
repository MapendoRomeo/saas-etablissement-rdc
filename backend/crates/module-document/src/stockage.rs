//! Accès du serveur au stockage S3 privé, par les mêmes URL présignées que les
//! clients (`tenant_db::storage`).

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kernel::TenantId;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_RANGE, CONTENT_TYPE, RANGE};
use reqwest::redirect::Policy;
use reqwest::{Client, StatusCode, Url};
use tenant_db::storage::{StorageConfig, StorageError, TenantStorage};

/// Validité d'une URL de dépôt : 20 Mo sur une liaison mobile lente.
pub const VALIDITE_DEPOT: u32 = 900;
/// Validité d'une URL de téléchargement.
pub const VALIDITE_LECTURE: u32 = 300;
const VALIDITE_INTERNE: u32 = 120;
const DELAI_CONNEXION: Duration = Duration::from_secs(5);
const DELAI_ECHANGE: Duration = Duration::from_secs(60);
/// Octets lus pour vérifier la signature d'un dépôt.
const APERCU: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurStockage {
    /// L'objet n'existe pas : le client n'a rien déposé.
    Absent,
    /// L'objet dépasse la taille demandée.
    TropGrand,
    /// Service injoignable, refus ou réponse inattendue.
    Indisponible(String),
}

impl fmt::Display for ErreurStockage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Absent => f.write_str("objet absent du stockage"),
            Self::TropGrand => f.write_str("objet plus grand que la taille admise"),
            Self::Indisponible(motif) => write!(f, "stockage indisponible : {motif}"),
        }
    }
}

impl std::error::Error for ErreurStockage {}

impl From<StorageError> for ErreurStockage {
    fn from(erreur: StorageError) -> Self {
        Self::Indisponible(erreur.to_string())
    }
}

/// L'URL, qui porte la signature, est retirée du message.
impl From<reqwest::Error> for ErreurStockage {
    fn from(erreur: reqwest::Error) -> Self {
        Self::Indisponible(erreur.without_url().to_string())
    }
}

/// Début et taille réelle d'un objet déposé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Apercu {
    pub taille: u64,
    pub debut: Vec<u8>,
}

pub struct Stockage {
    presignature: TenantStorage,
    http: Client,
}

impl Stockage {
    pub fn nouveau(config: StorageConfig) -> Result<Self, ErreurStockage> {
        let http = Client::builder()
            .connect_timeout(DELAI_CONNEXION)
            .timeout(DELAI_ECHANGE)
            // Une redirection enverrait la signature à un autre hôte.
            .redirect(Policy::none())
            .no_proxy()
            .build()?;
        Ok(Self {
            presignature: TenantStorage::new(config),
            http,
        })
    }

    /// `None` si `S3_ENDPOINT` est absent ou si `S3_*` est invalide.
    pub fn depuis_env() -> Option<Self> {
        if std::env::var("S3_ENDPOINT").map_or(true, |valeur| valeur.trim().is_empty()) {
            tracing::warn!("S3_ENDPOINT absent : dépôt et téléchargement de documents désactivés");
            return None;
        }
        let stockage = StorageConfig::depuis_env()
            .map_err(ErreurStockage::from)
            .and_then(Self::nouveau);
        match stockage {
            Ok(stockage) => Some(stockage),
            Err(erreur) => {
                tracing::error!(%erreur, "documents_stockage_invalide");
                None
            }
        }
    }

    /// Origine (`https://hôte`) à laquelle le navigateur envoie les fichiers.
    pub fn origine(&self) -> &str {
        self.presignature.config().endpoint()
    }

    pub fn url_depot(&self, tenant: TenantId, chemin: &str) -> Result<String, ErreurStockage> {
        Ok(self
            .presignature
            .presign_put(tenant, chemin, VALIDITE_DEPOT, maintenant())?)
    }

    pub fn url_lecture(&self, tenant: TenantId, chemin: &str) -> Result<String, ErreurStockage> {
        Ok(self
            .presignature
            .presign_get(tenant, chemin, VALIDITE_LECTURE, maintenant())?)
    }

    fn url_interne(
        &self,
        tenant: TenantId,
        chemin: &str,
        ecriture: bool,
    ) -> Result<Url, ErreurStockage> {
        let url = if ecriture {
            self.presignature
                .presign_put(tenant, chemin, VALIDITE_INTERNE, maintenant())?
        } else {
            self.presignature
                .presign_get(tenant, chemin, VALIDITE_INTERNE, maintenant())?
        };
        Url::parse(&url).map_err(|_| ErreurStockage::Indisponible("URL invalide".to_string()))
    }

    /// Taille et premiers octets, sans rapatrier le fichier.
    pub async fn apercu(&self, tenant: TenantId, chemin: &str) -> Result<Apercu, ErreurStockage> {
        let mut reponse = self
            .http
            .get(self.url_interne(tenant, chemin, false)?)
            .header(RANGE, format!("bytes=0-{}", APERCU - 1))
            .send()
            .await?;
        let taille = match reponse.status() {
            StatusCode::PARTIAL_CONTENT => reponse
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|valeur| valeur.to_str().ok())
                .and_then(|valeur| valeur.rsplit_once('/'))
                .and_then(|(_, total)| total.parse::<u64>().ok()),
            // Service qui ignore `Range` : la taille totale est annoncée.
            StatusCode::OK => reponse.content_length(),
            // Un objet vide n'a aucun octet à renvoyer.
            StatusCode::RANGE_NOT_SATISFIABLE => {
                return Ok(Apercu {
                    taille: 0,
                    debut: Vec::new(),
                });
            }
            autre => return Err(refus(autre)),
        }
        .ok_or_else(|| ErreurStockage::Indisponible("taille de l'objet inconnue".to_string()))?;
        let mut debut = Vec::with_capacity(APERCU);
        while debut.len() < APERCU
            && let Some(morceau) = reponse.chunk().await?
        {
            debut.extend_from_slice(&morceau);
        }
        debut.truncate(APERCU);
        Ok(Apercu { taille, debut })
    }

    /// Contenu complet, abandonné dès qu'il dépasse `max` octets.
    pub async fn lire(
        &self,
        tenant: TenantId,
        chemin: &str,
        max: usize,
    ) -> Result<Vec<u8>, ErreurStockage> {
        let mut reponse = self
            .http
            .get(self.url_interne(tenant, chemin, false)?)
            .send()
            .await?;
        if reponse.status() != StatusCode::OK {
            return Err(refus(reponse.status()));
        }
        let mut contenu = Vec::new();
        while let Some(morceau) = reponse.chunk().await? {
            if contenu.len() + morceau.len() > max {
                return Err(ErreurStockage::TropGrand);
            }
            contenu.extend_from_slice(&morceau);
        }
        Ok(contenu)
    }

    /// Écrit l'objet avec le type et le nom de téléchargement que le stockage
    /// renverra aux lecteurs.
    pub async fn ecrire(
        &self,
        tenant: TenantId,
        chemin: &str,
        contenu: Vec<u8>,
        mime: &str,
        disposition: &str,
    ) -> Result<(), ErreurStockage> {
        let reponse = self
            .http
            .put(self.url_interne(tenant, chemin, true)?)
            .header(CONTENT_TYPE, mime)
            .header(CONTENT_DISPOSITION, disposition)
            .body(contenu)
            .send()
            .await?;
        if reponse.status().is_success() {
            Ok(())
        } else {
            Err(refus(reponse.status()))
        }
    }

    /// Efface le contenu d'un dépôt traité ou refusé en le remplaçant par un
    /// objet vide : `tenant_db::storage` ne signe pas `DELETE`.
    pub async fn vider(&self, tenant: TenantId, chemin: &str) -> Result<(), ErreurStockage> {
        self.ecrire(
            tenant,
            chemin,
            Vec::new(),
            "application/octet-stream",
            "attachment",
        )
        .await
    }
}

fn refus(statut: StatusCode) -> ErreurStockage {
    if statut == StatusCode::NOT_FOUND {
        ErreurStockage::Absent
    } else {
        ErreurStockage::Indisponible(format!("réponse HTTP {}", statut.as_u16()))
    }
}

fn maintenant() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duree| duree.as_secs())
        .unwrap_or_default()
}
