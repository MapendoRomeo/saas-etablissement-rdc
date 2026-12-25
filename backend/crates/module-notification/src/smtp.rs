//! Transport SMTP des e-mails (US-16-02, FR-NTF-002).
//!
//! | Variable | Rôle |
//! |---|---|
//! | `SMTP_HOST` | serveur ; absent : transport désactivé |
//! | `SMTP_FROM` | expéditeur, `Nom <adresse@domaine>` |
//! | `SMTP_TLS` | `starttls` (défaut), `tls`, ou `none` pour un serveur local |
//! | `SMTP_PORT` | 587, 465 ou 25 selon `SMTP_TLS` |
//! | `SMTP_USERNAME`, `SMTP_PASSWORD` | ensemble ou absents |
//! | `SMTP_TIMEOUT_SECONDS` | délai par échange, 10 par défaut, 60 au plus |
//!
//! Le chiffrement n'est jamais opportuniste : sans STARTTLS côté serveur,
//! l'envoi échoue. Les erreurs ne reprennent que le code de réponse, car le
//! texte d'un serveur cite souvent l'adresse du destinataire.

use std::error::Error as _;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::PoolConfig;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{Address, Message, SmtpTransport, Transport};
use socle::mail::{ErreurTransportEmail, MessageEmail, TransportEmail};
use uuid::Uuid;

const DELAI_PAR_DEFAUT: u64 = 10;
const DELAI_MAX: u64 = 60;
/// Connexions conservées : une annonce part vers plusieurs centaines de
/// comptes sans rouvrir une session TLS à chaque message.
const CONNEXIONS_MAX: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurConfigurationSmtp(pub String);

impl fmt::Display for ErreurConfigurationSmtp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "configuration SMTP invalide : {}", self.0)
    }
}

impl std::error::Error for ErreurConfigurationSmtp {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chiffrement {
    StartTls,
    Tls,
    Aucun,
}

#[derive(Clone)]
pub struct ConfigSmtp {
    hote: String,
    port: u16,
    chiffrement: Chiffrement,
    identifiants: Option<(String, String)>,
    expediteur: Mailbox,
    delai: Duration,
}

/// Le mot de passe n'apparaît dans aucune sortie `Debug`.
impl fmt::Debug for ConfigSmtp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigSmtp")
            .field("hote", &self.hote)
            .field("port", &self.port)
            .field("chiffrement", &self.chiffrement)
            .field("authentification", &self.identifiants.is_some())
            .field("delai", &self.delai)
            .finish()
    }
}

impl ConfigSmtp {
    /// `None` si `SMTP_HOST` est absent.
    pub fn depuis_env() -> Result<Option<Self>, ErreurConfigurationSmtp> {
        Self::lire(|nom| std::env::var(nom).ok())
    }

    /// Lit la configuration avec `variable` ; les erreurs nomment la variable
    /// fautive, jamais sa valeur.
    pub fn lire(
        variable: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, ErreurConfigurationSmtp> {
        let lue = |nom: &str| {
            variable(nom)
                .map(|valeur| valeur.trim().to_string())
                .filter(|valeur| !valeur.is_empty())
        };
        let refus = |message: &str| Err(ErreurConfigurationSmtp(message.to_string()));
        let Some(hote) = lue("SMTP_HOST") else {
            return Ok(None);
        };
        if hote.contains(['/', ' ', '@']) {
            return refus("SMTP_HOST doit être un nom d'hôte, sans schéma ni port");
        }
        let chiffrement = match lue("SMTP_TLS").as_deref() {
            None | Some("starttls") => Chiffrement::StartTls,
            Some("tls") => Chiffrement::Tls,
            Some("none") if matches!(hote.as_str(), "localhost" | "127.0.0.1" | "::1") => {
                Chiffrement::Aucun
            }
            Some("none") => {
                return refus("SMTP_TLS=none n'est admis que pour un serveur local (localhost)");
            }
            Some(_) => return refus("SMTP_TLS doit valoir starttls, tls ou none"),
        };
        let port = match lue("SMTP_PORT") {
            None => match chiffrement {
                Chiffrement::StartTls => 587,
                Chiffrement::Tls => 465,
                Chiffrement::Aucun => 25,
            },
            Some(valeur) => match valeur.parse::<u16>() {
                Ok(port) if port > 0 => port,
                _ => return refus("SMTP_PORT doit être un port valide"),
            },
        };
        let Some(expediteur) = lue("SMTP_FROM") else {
            return refus("SMTP_FROM est obligatoire");
        };
        let Ok(expediteur) = expediteur.parse::<Mailbox>() else {
            return refus("SMTP_FROM doit être une adresse, « Nom <adresse@domaine> »");
        };
        let identifiants = match (lue("SMTP_USERNAME"), lue("SMTP_PASSWORD")) {
            (Some(compte), Some(secret)) => Some((compte, secret)),
            (None, None) => None,
            _ => return refus("SMTP_USERNAME et SMTP_PASSWORD vont ensemble"),
        };
        let delai = match lue("SMTP_TIMEOUT_SECONDS") {
            None => DELAI_PAR_DEFAUT,
            Some(valeur) => match valeur.parse::<u64>() {
                Ok(secondes) if (1..=DELAI_MAX).contains(&secondes) => secondes,
                _ => return refus("SMTP_TIMEOUT_SECONDS doit être compris entre 1 et 60"),
            },
        };
        Ok(Some(Self {
            hote,
            port,
            chiffrement,
            identifiants,
            expediteur,
            delai: Duration::from_secs(delai),
        }))
    }
}

/// Échec d'envoi ; `definitif` si une nouvelle tentative serait inutile
/// (adresse refusée par le serveur).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurEnvoi {
    pub motif: String,
    pub definitif: bool,
}

pub struct TransportSmtp {
    transport: SmtpTransport,
    expediteur: Mailbox,
}

impl TransportSmtp {
    pub fn nouveau(config: &ConfigSmtp) -> Result<Self, ErreurConfigurationSmtp> {
        let parametres = || {
            TlsParameters::new(config.hote.clone())
                .map_err(|_| ErreurConfigurationSmtp("TLS indisponible pour SMTP_HOST".into()))
        };
        let tls = match config.chiffrement {
            Chiffrement::StartTls => Tls::Required(parametres()?),
            Chiffrement::Tls => Tls::Wrapper(parametres()?),
            Chiffrement::Aucun => Tls::None,
        };
        let mut transport = SmtpTransport::builder_dangerous(&config.hote)
            .port(config.port)
            .tls(tls)
            .timeout(Some(config.delai))
            .pool_config(PoolConfig::new().max_size(CONNEXIONS_MAX));
        if let Some((compte, secret)) = &config.identifiants {
            transport = transport.credentials(Credentials::new(compte.clone(), secret.clone()));
        }
        Ok(Self {
            transport: transport.build(),
            expediteur: config.expediteur.clone(),
        })
    }

    /// Envoi bloquant. `reference` fixe l'identifiant du message : si une
    /// reprise le renvoie, les messageries reconnaissent le doublon.
    pub fn expedier(
        &self,
        message: &MessageEmail,
        reference: Option<Uuid>,
    ) -> Result<(), ErreurEnvoi> {
        let definitif = |motif: &str| ErreurEnvoi {
            motif: motif.to_string(),
            definitif: true,
        };
        let destinataire: Address = message
            .destinataire
            .trim()
            .parse()
            .map_err(|_| definitif("adresse du destinataire invalide"))?;
        let identifiant = format!(
            "<{}@{}>",
            reference.unwrap_or_else(Uuid::new_v4),
            self.expediteur.email.domain()
        );
        let sujet: String = message
            .sujet
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let courriel = Message::builder()
            .from(self.expediteur.clone())
            .to(Mailbox::new(None, destinataire))
            .message_id(Some(identifiant))
            .subject(sujet)
            .header(ContentType::TEXT_PLAIN)
            .body(message.corps_texte.clone())
            .map_err(|_| definitif("message impossible à construire"))?;
        self.transport
            .send(&courriel)
            .map(|_| ())
            .map_err(|erreur| decrire(&erreur))
    }
}

fn decrire(erreur: &lettre::transport::smtp::Error) -> ErreurEnvoi {
    let motif = if let Some(code) = erreur.status() {
        format!("refus du serveur SMTP (code {code})")
    } else if erreur.is_timeout() {
        "délai dépassé en joignant le serveur SMTP".to_string()
    } else if erreur.is_tls() {
        "échec de la négociation TLS avec le serveur SMTP".to_string()
    } else {
        "serveur SMTP injoignable ou réponse inattendue".to_string()
    };
    ErreurEnvoi {
        motif,
        definitif: adresse_refusee(erreur),
    }
}

/// Le serveur refuse-t-il cette adresse, ou tous nos envois ? Un mot de passe expiré
/// (535) ou un expéditeur non autorisé (550 5.7.1) bloque chaque message : ils se
/// reprennent une fois le réglage corrigé, et la file en erreur déclenche l'alerte.
fn adresse_refusee(erreur: &lettre::transport::smtp::Error) -> bool {
    let non_autorise = erreur
        .source()
        .is_some_and(|reponse| reponse.to_string().contains("5.7."));
    matches!(erreur.status().map(u16::from), Some(550 | 551 | 553 | 556)) && !non_autorise
}

impl TransportEmail for TransportSmtp {
    /// Rend la main une fois le message accepté par le serveur. Dans l'API, le
    /// fil d'exécution est cédé pendant l'échange réseau.
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail> {
        let expedier = || self.expedier(message, None);
        let resultat = match tokio::runtime::Handle::try_current() {
            Ok(runtime)
                if runtime.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread =>
            {
                tokio::task::block_in_place(expedier)
            }
            _ => expedier(),
        };
        resultat.map_err(|erreur| ErreurTransportEmail(erreur.motif))
    }
}

/// Transport de l'API : SMTP s'il est configuré, sinon celui du socle (fichiers
/// de développement ou journal). Une configuration SMTP invalide empêche le
/// démarrage plutôt que de perdre des messages en silence.
pub fn transport_depuis_env() -> Result<Arc<dyn TransportEmail>, ErreurConfigurationSmtp> {
    match ConfigSmtp::depuis_env()? {
        Some(config) => {
            tracing::info!(?config, "transport e-mail SMTP actif");
            Ok(Arc::new(TransportSmtp::nouveau(&config)?))
        }
        None => Ok(socle::mail::transport_depuis_env()),
    }
}

/// `true` si un e-mail peut partir : SMTP, ou fichiers de développement.
pub fn email_configure() -> bool {
    matches!(ConfigSmtp::depuis_env(), Ok(Some(_)))
        || std::env::var("MAIL_OUTBOX_DIR").is_ok_and(|dossier| !dossier.trim().is_empty())
}
