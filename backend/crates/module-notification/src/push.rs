//! Notifications des téléphones (US-16-03) : Firebase pour Android, Apple pour
//! iPhone. Un fournisseur n'est en service que si tous ses réglages sont là ; sans
//! aucun, l'API annonce le canal indisponible et rien ne part.
//!
//! | Variable | Rôle |
//! |---|---|
//! | `FCM_PROJECT_ID` | projet Firebase ; absent : rien vers Android |
//! | `FCM_CREDENTIALS` | compte de service : chemin du fichier JSON, ou son contenu |
//! | `APNS_TOPIC` | identifiant de l'application iPhone ; absent : rien vers iPhone |
//! | `APNS_TEAM_ID`, `APNS_KEY_ID` | équipe Apple et clé d'envoi |
//! | `APNS_PRIVATE_KEY` | clé `.p8` : chemin du fichier, ou son contenu |
//!
//! `FCM_PROJECT_ID` et `APNS_TOPIC` ne sont pas des secrets : l'API ne reçoit
//! qu'eux, pour annoncer le canal. Seul le worker lit les deux clés, et un réglage
//! incomplet l'empêche de démarrer (`docs/runbooks/notifications-push.md`).

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use reqwest::redirect::Policy;
use reqwest::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

mod apple;
mod firebase;
pub(crate) mod telephones;

pub use apple::Apple;
pub use firebase::Firebase;

const DELAI_CONNEXION: Duration = Duration::from_secs(5);
const DELAI_ECHANGE: Duration = Duration::from_secs(10);
/// Une réponse utile tient en quelques centaines d'octets.
const CORPS_MAX: usize = 16 * 1024;
/// Un téléphone éteint plus longtemps ne reçoit plus le message ; il reste dans la
/// boîte de l'application.
const VALIDITE_SECONDES: i64 = 7 * 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Plateforme {
    /// Firebase Cloud Messaging, HTTP v1.
    Android,
    /// Apple Push Notification service, HTTP/2.
    Ios,
}

impl Plateforme {
    pub fn code(self) -> &'static str {
        match self {
            Self::Android => "android",
            Self::Ios => "ios",
        }
    }

    fn depuis_code(code: &str) -> Option<Self> {
        [Self::Android, Self::Ios]
            .into_iter()
            .find(|plateforme| plateforme.code() == code)
    }

    /// Forme d'un jeton de ce fournisseur.
    pub fn jeton_valide(self, jeton: &str) -> bool {
        match self {
            Self::Android => firebase::jeton_valide(jeton),
            Self::Ios => apple::jeton_valide(jeton),
        }
    }
}

/// Jeton d'un téléphone : qui le connaît peut lui écrire. Il ne s'affiche jamais.
#[derive(Clone, Deserialize)]
pub struct JetonTelephone(String);

impl JetonTelephone {
    pub fn nouveau(jeton: String) -> Self {
        Self(jeton)
    }

    pub fn lire(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for JetonTelephone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JetonTelephone(…)")
    }
}

/// Téléphone à prévenir.
#[derive(Debug, Clone)]
pub struct Telephone {
    pub id: Uuid,
    pub plateforme: Plateforme,
    /// Application d'essai d'Apple, servie par une autre adresse.
    pub essai: bool,
    pub jeton: JetonTelephone,
}

/// Ce que reçoit le téléphone. Le détail se lit dans l'application, après contrôle
/// de la session et des droits (architecture § 11.5) : le titre vient du catalogue,
/// jamais du texte de la notification.
#[derive(Debug, Clone)]
pub struct MessagePush {
    /// Sert aussi à remplacer, sur le téléphone, un message reçu deux fois.
    pub notification_id: Uuid,
    pub titre: &'static str,
    /// Code de la catégorie : le canal de notification d'Android.
    pub categorie: &'static str,
    pub lien: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurPush {
    /// Application désinstallée ou jeton remplacé : retirer ce téléphone seul.
    JetonInvalide,
    /// Trop de messages vers ce téléphone : à reprendre, sans retenir les autres.
    Sature(String),
    /// Panne ou identifiants refusés, pour tous les téléphones : à reprendre.
    Temporaire(String),
    Definitive(String),
}

impl fmt::Display for ErreurPush {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::JetonInvalide => f.write_str("jeton refusé par le fournisseur"),
            Self::Sature(motif) | Self::Temporaire(motif) | Self::Definitive(motif) => {
                f.write_str(motif)
            }
        }
    }
}

impl std::error::Error for ErreurPush {}

pub type EnvoiPush<'a> = Pin<Box<dyn Future<Output = Result<(), ErreurPush>> + Send + 'a>>;

/// Passerelle d'un fournisseur. Le worker l'appelle hors de toute transaction.
pub trait PasserellePush: Send + Sync {
    fn plateforme(&self) -> Plateforme;

    fn envoyer<'a>(&'a self, telephone: &'a Telephone, message: &'a MessagePush) -> EnvoiPush<'a>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurConfigurationPush(pub String);

impl fmt::Display for ErreurConfigurationPush {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "configuration des notifications des téléphones invalide : {}",
            self.0
        )
    }
}

impl std::error::Error for ErreurConfigurationPush {}

fn refus<T>(motif: impl Into<String>) -> Result<T, ErreurConfigurationPush> {
    Err(ErreurConfigurationPush(motif.into()))
}

fn variable(nom: &str) -> Option<String> {
    std::env::var(nom).ok()
}

/// Plateformes en service, d'après les seuls réglages publics.
pub fn plateformes_depuis_env() -> Vec<Plateforme> {
    plateformes(variable)
}

pub fn plateformes(variable: impl Fn(&str) -> Option<String>) -> Vec<Plateforme> {
    let renseignee = |nom: &str| variable(nom).is_some_and(|valeur| !valeur.trim().is_empty());
    let mut plateformes = Vec::new();
    if renseignee(firebase::PROJET) {
        plateformes.push(Plateforme::Android);
    }
    if renseignee(apple::APPLICATION) {
        plateformes.push(Plateforme::Ios);
    }
    plateformes
}

pub type Passerelles = Vec<Arc<dyn PasserellePush>>;

/// Passerelles configurées ; vide si aucun fournisseur ne l'est.
pub fn passerelles_depuis_env() -> Result<Passerelles, ErreurConfigurationPush> {
    let passerelles = passerelles(variable)?;
    if passerelles.is_empty() {
        tracing::warn!(
            "FCM_PROJECT_ID et APNS_TOPIC absents : aucune notification ne part vers les téléphones"
        );
    }
    for passerelle in &passerelles {
        let plateforme = passerelle.plateforme().code();
        tracing::info!(plateforme, "notifications des téléphones en service");
    }
    Ok(passerelles)
}

/// Lit les réglages avec `variable`. Les erreurs nomment la variable fautive, jamais
/// sa valeur.
pub fn passerelles(
    variable: impl Fn(&str) -> Option<String>,
) -> Result<Passerelles, ErreurConfigurationPush> {
    let mut passerelles: Passerelles = Vec::new();
    if let Some([projet, compte]) = groupe(&variable, [firebase::PROJET, firebase::COMPTE])? {
        let compte = secret(firebase::COMPTE, compte, "{")?;
        passerelles.push(Arc::new(Firebase::nouveau(&projet, &compte)?));
    }
    if let Some([application, equipe, cle_id, cle]) = groupe(
        &variable,
        [apple::APPLICATION, apple::EQUIPE, apple::CLE_ID, apple::CLE],
    )? {
        let cle = secret(apple::CLE, cle, "-----")?;
        passerelles.push(Arc::new(Apple::nouveau(
            &application,
            &equipe,
            &cle_id,
            &cle,
        )?));
    }
    Ok(passerelles)
}

/// Réglages d'un fournisseur : tous présents, ou tous absents.
fn groupe<const N: usize>(
    variable: &impl Fn(&str) -> Option<String>,
    noms: [&str; N],
) -> Result<Option<[String; N]>, ErreurConfigurationPush> {
    let valeurs = noms.map(|nom| {
        variable(nom)
            .map(|valeur| valeur.trim().to_string())
            .unwrap_or_default()
    });
    let manquants: Vec<&str> = noms
        .iter()
        .zip(&valeurs)
        .filter(|(_, valeur)| valeur.is_empty())
        .map(|(nom, _)| *nom)
        .collect();
    match manquants.len() {
        0 => Ok(Some(valeurs)),
        n if n == N => Ok(None),
        _ => refus(format!(
            "{} : ces réglages vont ensemble, il manque {}",
            noms.join(", "),
            manquants.join(", ")
        )),
    }
}

/// Un secret est donné par son contenu, reconnu à son `debut` (Secrets Manager ne
/// remplit que des variables), ou par le chemin de son fichier.
fn secret(nom: &str, valeur: String, debut: &str) -> Result<String, ErreurConfigurationPush> {
    if valeur.starts_with(debut) {
        return Ok(valeur);
    }
    std::fs::read_to_string(&valeur)
        .or_else(|_| refus(format!("le fichier indiqué par {nom} est illisible")))
}

/// Contenu d'une clé privée PEM (PKCS#8), format des deux fournisseurs.
fn cle_privee(texte: &str) -> Option<Vec<u8>> {
    let borne = |bord: &str| format!("-----{bord} PRIVATE KEY-----");
    let (_, suite) = texte.split_once(&borne("BEGIN"))?;
    let (contenu, _) = suite.split_once(&borne("END"))?;
    let contenu: String = contenu.split_whitespace().collect();
    STANDARD.decode(contenu).ok()
}

fn client_http() -> reqwest::ClientBuilder {
    Client::builder()
        .connect_timeout(DELAI_CONNEXION)
        .timeout(DELAI_ECHANGE)
        // Une redirection enverrait le jeton du téléphone et le nôtre à un autre hôte.
        .redirect(Policy::none())
        .no_proxy()
}

fn construire(client: reqwest::ClientBuilder) -> Result<Client, ErreurConfigurationPush> {
    client
        .build()
        .or_else(|_| refus("client HTTPS indisponible"))
}

/// JWT signé par `signer`, qui rend la signature brute.
fn jeton_signe(
    entete: &Value,
    contenu: &Value,
    signer: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
) -> Result<String, ErreurPush> {
    let encoder = |valeur: &Value| URL_SAFE_NO_PAD.encode(valeur.to_string());
    let a_signer = format!("{}.{}", encoder(entete), encoder(contenu));
    let signature = signer(a_signer.as_bytes())
        .ok_or_else(|| ErreurPush::Temporaire("signature impossible".to_string()))?;
    Ok(format!("{a_signer}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

/// Un échec de transport ne cite pas l'adresse : celle d'Apple porte le jeton.
fn injoignable(fournisseur: &str, erreur: &reqwest::Error) -> ErreurPush {
    ErreurPush::Temporaire(if erreur.is_timeout() {
        format!("délai dépassé en joignant {fournisseur}")
    } else {
        format!("{fournisseur} injoignable ou réponse inattendue")
    })
}

/// Corps JSON d'une réponse, lu jusqu'à une taille bornée ; `null` s'il est illisible.
async fn corps_json(mut reponse: Response) -> Value {
    let mut corps = Vec::new();
    while corps.len() <= CORPS_MAX
        && let Ok(Some(morceau)) = reponse.chunk().await
    {
        corps.extend_from_slice(&morceau);
    }
    if corps.len() > CORPS_MAX {
        return Value::Null;
    }
    serde_json::from_slice(&corps).unwrap_or_default()
}

/// Code d'erreur d'un fournisseur, seul repris de sa réponse : un texte libre
/// pourrait citer le jeton.
fn code_sur(valeur: &Value) -> &str {
    valeur
        .as_str()
        .filter(|code| {
            code.len() <= 40 && code.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
        })
        .unwrap_or("sans motif")
}

fn maintenant() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Vingt-quatre dernières heures d'une plateforme, toutes écoles réunies.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Mesure {
    pub platform: String,
    pub sent: i64,
    pub refused: i64,
    /// Téléphones retirés parce que le fournisseur a refusé leur jeton.
    pub disabled: i64,
    /// Messages ouverts depuis le téléphone.
    pub opened: i64,
}

pub async fn mesures(pool: &PgPool) -> Result<Vec<Mesure>, sqlx::Error> {
    sqlx::query_as("SELECT platform, sent, refused, disabled, opened FROM push_mesures()")
        .fetch_all(pool)
        .await
}

/// Efface les jetons restés derrière une session échue, toutes écoles réunies.
pub async fn retirer_echus(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT telephones_retirer_echus()")
        .fetch_one(pool)
        .await
}
