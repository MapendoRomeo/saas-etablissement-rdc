//! Apple Push Notification service : un appel HTTP/2 par téléphone, signé par la
//! clé `.p8` de l'équipe.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::Client;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use serde_json::{Value, json};

use super::{
    EnvoiPush, ErreurConfigurationPush, ErreurPush, MessagePush, PasserellePush, Plateforme,
    Telephone, VALIDITE_SECONDES, cle_privee, client_http, code_sur, construire, corps_json,
    injoignable, jeton_signe, maintenant, refus,
};

pub(super) const APPLICATION: &str = "APNS_TOPIC";
pub(super) const EQUIPE: &str = "APNS_TEAM_ID";
pub(super) const CLE_ID: &str = "APNS_KEY_ID";
pub(super) const CLE: &str = "APNS_PRIVATE_KEY";

const ADRESSE: &str = "https://api.push.apple.com";
const ADRESSE_ESSAI: &str = "https://api.sandbox.push.apple.com";
/// Apple refuse une signature de plus d'une heure, et plus d'un renouvellement
/// toutes les vingt minutes.
const DUREE_SIGNATURE: Duration = Duration::from_secs(50 * 60);

struct Signature {
    jeton: String,
    jusqu_a: Instant,
}

pub struct Apple {
    http: Client,
    adresse: String,
    adresse_essai: String,
    application: String,
    equipe: String,
    cle_id: String,
    cle: EcdsaKeyPair,
    signature: Mutex<Option<Signature>>,
}

impl Apple {
    /// `cle` est le contenu du fichier `.p8` remis par Apple.
    pub fn nouveau(
        application: &str,
        equipe: &str,
        cle_id: &str,
        cle: &str,
    ) -> Result<Self, ErreurConfigurationPush> {
        for (nom, valeur) in [(EQUIPE, equipe), (CLE_ID, cle_id)] {
            if valeur.len() != 10 || !valeur.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return refus(format!("{nom} compte dix lettres ou chiffres"));
            }
        }
        if !application
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b))
        {
            return refus(format!(
                "{APPLICATION} n'est pas un identifiant d'application"
            ));
        }
        let paire = cle_privee(cle).and_then(|contenu| {
            EcdsaKeyPair::from_pkcs8(
                &ECDSA_P256_SHA256_FIXED_SIGNING,
                &contenu,
                &SystemRandom::new(),
            )
            .ok()
        });
        let Some(paire) = paire else {
            return refus(format!("{CLE} n'est pas une clé .p8 d'Apple"));
        };
        Ok(Self {
            http: construire(client_http().http2_prior_knowledge())?,
            adresse: ADRESSE.to_string(),
            adresse_essai: ADRESSE_ESSAI.to_string(),
            application: application.to_string(),
            equipe: equipe.to_string(),
            cle_id: cle_id.to_string(),
            cle: paire,
            signature: Mutex::new(None),
        })
    }

    /// Remplace les serveurs d'Apple par des serveurs d'essai. Aucun réglage n'y
    /// mène : en service, les adresses sont celles de ce fichier.
    #[doc(hidden)]
    pub fn vers_un_serveur_d_essai(mut self, production: &str, essai: &str) -> Self {
        self.adresse = production.to_string();
        self.adresse_essai = essai.to_string();
        self
    }

    fn signature(&self) -> Result<String, ErreurPush> {
        let mut garde = self.signature.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(signature) = &*garde
            && signature.jusqu_a > Instant::now()
        {
            return Ok(signature.jeton.clone());
        }
        let jeton = jeton_signe(
            &json!({ "alg": "ES256", "kid": self.cle_id }),
            &json!({ "iss": self.equipe, "iat": maintenant() }),
            |a_signer| {
                let signature = self.cle.sign(&SystemRandom::new(), a_signer).ok()?;
                Some(signature.as_ref().to_vec())
            },
        )?;
        *garde = Some(Signature {
            jeton: jeton.clone(),
            jusqu_a: Instant::now() + DUREE_SIGNATURE,
        });
        Ok(jeton)
    }

    async fn expedier(
        &self,
        telephone: &Telephone,
        message: &MessagePush,
    ) -> Result<(), ErreurPush> {
        // Le jeton entre dans l'adresse.
        if !jeton_valide(telephone.jeton.lire()) {
            return Err(ErreurPush::JetonInvalide);
        }
        let adresse = if telephone.essai {
            &self.adresse_essai
        } else {
            &self.adresse
        };
        let mut corps = json!({
            "aps": {
                "alert": { "title": message.titre },
                "sound": "default",
                "thread-id": message.categorie,
            },
            "notification_id": message.notification_id,
        });
        if let Some(lien) = &message.lien {
            corps["link"] = json!(lien);
        }
        let reponse = self
            .http
            .post(format!("{adresse}/3/device/{}", telephone.jeton.lire()))
            .bearer_auth(self.signature()?)
            .header("apns-topic", &self.application)
            .header("apns-push-type", "alert")
            .header("apns-priority", "10")
            .header("apns-expiration", maintenant() + VALIDITE_SECONDES)
            // Le même message reçu deux fois ne s'affiche qu'une.
            .header("apns-collapse-id", message.notification_id.to_string())
            .body(corps.to_string())
            .send()
            .await
            .map_err(|erreur| injoignable("Apple", &erreur))?;
        let statut = reponse.status();
        if statut.is_success() {
            return Ok(());
        }
        if statut.as_u16() == 403 {
            // Signature refusée : le prochain essai en fait une autre.
            *self.signature.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
        Err(classer(statut.as_u16(), &corps_json(reponse).await))
    }
}

/// Sens d'un refus d'Apple. Un jeton n'est condamné que par un motif qui le vise
/// lui : une erreur de réglage ne doit pas retirer tous les téléphones.
fn classer(statut: u16, corps: &Value) -> ErreurPush {
    let code = code_sur(&corps["reason"]);
    let motif = format!("refus d'Apple ({statut}, {code})");
    match (statut, code) {
        (410, _) | (400, "BadDeviceToken") => ErreurPush::JetonInvalide,
        (429, "TooManyRequests") => ErreurPush::Sature(motif),
        // Une redirection vient d'un réseau intermédiaire, pas d'Apple.
        (300..=399 | 403 | 408 | 429 | 500.., _) => ErreurPush::Temporaire(motif),
        _ => ErreurPush::Definitive(motif),
    }
}

impl PasserellePush for Apple {
    fn plateforme(&self) -> Plateforme {
        Plateforme::Ios
    }

    fn envoyer<'a>(&'a self, telephone: &'a Telephone, message: &'a MessagePush) -> EnvoiPush<'a> {
        Box::pin(self.expedier(telephone, message))
    }
}

/// Jeton d'Apple : des octets en hexadécimal, de longueur variable.
pub(super) fn jeton_valide(jeton: &str) -> bool {
    (64..=400).contains(&jeton.len())
        && jeton.len().is_multiple_of(2)
        && jeton.bytes().all(|b| b.is_ascii_hexdigit())
}
