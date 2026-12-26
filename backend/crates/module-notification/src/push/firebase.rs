//! Firebase Cloud Messaging, HTTP v1 : jeton OAuth2 obtenu avec le compte de
//! service, puis un appel par téléphone.

use std::time::{Duration, Instant};

use reqwest::Client;
use reqwest::header::CONTENT_TYPE;
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::{
    EnvoiPush, ErreurConfigurationPush, ErreurPush, MessagePush, PasserellePush, Plateforme,
    Telephone, VALIDITE_SECONDES, cle_privee, client_http, code_sur, construire, corps_json,
    injoignable, jeton_signe, maintenant, refus,
};

pub(super) const PROJET: &str = "FCM_PROJECT_ID";
pub(super) const COMPTE: &str = "FCM_CREDENTIALS";

/// Adresses figées : celle que contient le fichier du compte de service est
/// ignorée, car un fichier modifié enverrait notre signature ailleurs.
const ADRESSE_ACCES: &str = "https://oauth2.googleapis.com/token";
const ADRESSE_ENVOI: &str = "https://fcm.googleapis.com";
const PORTEE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const DUREE_DEMANDE: i64 = 3600;
/// Un accès est renouvelé avant son terme, le temps d'un envoi.
const MARGE: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
struct CompteDeService {
    project_id: String,
    private_key_id: String,
    private_key: String,
    client_email: String,
}

struct Acces {
    jeton: String,
    jusqu_a: Instant,
}

pub struct Firebase {
    http: Client,
    adresse_acces: String,
    adresse_envoi: String,
    projet: String,
    compte: String,
    cle_id: String,
    cle: RsaKeyPair,
    /// Gardé jusqu'à son échéance ; le verrou évite des demandes simultanées.
    acces: Mutex<Option<Acces>>,
}

impl Firebase {
    /// `compte` est le contenu du fichier JSON téléchargé depuis Firebase.
    pub fn nouveau(projet: &str, compte: &str) -> Result<Self, ErreurConfigurationPush> {
        let Ok(compte) = serde_json::from_str::<CompteDeService>(compte) else {
            return refus(format!(
                "{COMPTE} n'est pas le fichier JSON d'un compte de service Firebase"
            ));
        };
        if compte.project_id != projet {
            return refus(format!(
                "{COMPTE} appartient à un autre projet que {PROJET}"
            ));
        }
        // Le projet entre dans l'adresse d'envoi.
        if !projet
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-.:".contains(&b))
        {
            return refus(format!("{PROJET} n'est pas un identifiant de projet"));
        }
        let cle = cle_privee(&compte.private_key)
            .and_then(|contenu| RsaKeyPair::from_pkcs8(&contenu).ok());
        let Some(cle) = cle else {
            return refus(format!("la clé privée de {COMPTE} est illisible"));
        };
        Ok(Self {
            http: construire(client_http())?,
            adresse_acces: ADRESSE_ACCES.to_string(),
            adresse_envoi: ADRESSE_ENVOI.to_string(),
            projet: compte.project_id,
            compte: compte.client_email,
            cle_id: compte.private_key_id,
            cle,
            acces: Mutex::new(None),
        })
    }

    /// Remplace les serveurs de Google par un serveur d'essai. Aucun réglage n'y
    /// mène : en service, les adresses sont celles de ce fichier.
    #[doc(hidden)]
    pub fn vers_un_serveur_d_essai(mut self, origine: &str) -> Self {
        self.adresse_acces = format!("{origine}/token");
        self.adresse_envoi = origine.to_string();
        self
    }

    async fn acces(&self) -> Result<String, ErreurPush> {
        let mut garde = self.acces.lock().await;
        if let Some(acces) = &*garde
            && acces.jusqu_a > Instant::now()
        {
            return Ok(acces.jeton.clone());
        }
        let acces = self.demander_acces().await?;
        let jeton = acces.jeton.clone();
        *garde = Some(acces);
        Ok(jeton)
    }

    async fn demander_acces(&self) -> Result<Acces, ErreurPush> {
        let emis = maintenant();
        let demande = jeton_signe(
            &json!({ "alg": "RS256", "typ": "JWT", "kid": self.cle_id }),
            &json!({
                "iss": self.compte,
                "scope": PORTEE,
                "aud": ADRESSE_ACCES,
                "iat": emis,
                "exp": emis + DUREE_DEMANDE,
            }),
            |a_signer| {
                let mut signature = vec![0; self.cle.public().modulus_len()];
                self.cle
                    .sign(
                        &RSA_PKCS1_SHA256,
                        &SystemRandom::new(),
                        a_signer,
                        &mut signature,
                    )
                    .ok()?;
                Some(signature)
            },
        )?;
        let reponse = self
            .http
            .post(&self.adresse_acces)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                ("assertion", demande.as_str()),
            ])
            .send()
            .await
            .map_err(|erreur| injoignable("Google", &erreur))?;
        let statut = reponse.status().as_u16();
        let corps = corps_json(reponse).await;
        let (Some(jeton), Some(duree)) =
            (corps["access_token"].as_str(), corps["expires_in"].as_u64())
        else {
            let motif = code_sur(&corps["error"]);
            return Err(ErreurPush::Temporaire(format!(
                "Google refuse le compte de service ({statut}, {motif})"
            )));
        };
        Ok(Acces {
            jeton: jeton.to_string(),
            jusqu_a: Instant::now() + Duration::from_secs(duree).saturating_sub(MARGE),
        })
    }

    async fn expedier(
        &self,
        telephone: &Telephone,
        message: &MessagePush,
    ) -> Result<(), ErreurPush> {
        let acces = self.acces().await?;
        let mut donnees = json!({ "notification_id": message.notification_id });
        if let Some(lien) = &message.lien {
            donnees["link"] = json!(lien);
        }
        let corps = json!({ "message": {
            "token": telephone.jeton.lire(),
            "notification": { "title": message.titre },
            "data": donnees,
            "android": {
                "priority": "HIGH",
                "ttl": format!("{VALIDITE_SECONDES}s"),
                "notification": {
                    "channel_id": message.categorie,
                    // Le même message reçu deux fois ne s'affiche qu'une.
                    "tag": message.notification_id,
                    "visibility": "PRIVATE",
                },
            },
        }});
        let reponse = self
            .http
            .post(format!(
                "{}/v1/projects/{}/messages:send",
                self.adresse_envoi, self.projet
            ))
            .bearer_auth(&acces)
            .header(CONTENT_TYPE, "application/json")
            .body(corps.to_string())
            .send()
            .await
            .map_err(|erreur| injoignable("Firebase", &erreur))?;
        let statut = reponse.status();
        if statut.is_success() {
            return Ok(());
        }
        if statut.as_u16() == 401 {
            // Accès révoqué avant son terme : le prochain essai en demande un autre.
            *self.acces.lock().await = None;
        }
        Err(classer(statut.as_u16(), &corps_json(reponse).await))
    }
}

/// Sens d'un refus de Firebase. Un jeton n'est condamné que par un code qui le vise
/// lui : une erreur de réglage ne doit pas retirer tous les téléphones.
fn classer(statut: u16, corps: &Value) -> ErreurPush {
    let details = corps["error"]["details"].as_array();
    let details = || details.into_iter().flatten();
    let code = details()
        .find_map(|detail| detail.get("errorCode"))
        .map(code_sur);
    // Une API non activée ou un rôle absent se refuse avant Firebase : seul l'état
    // général de Google dit alors pourquoi.
    let etat = code.unwrap_or_else(|| code_sur(&corps["error"]["status"]));
    let motif = format!("refus de Firebase ({statut}, {etat})");
    // Le message est figé dans le code : seul le jeton peut être invalide, sauf si
    // Firebase désigne un autre champ.
    let autre_champ = details()
        .filter_map(|detail| detail["fieldViolations"].as_array())
        .flatten()
        .any(|violation| violation["field"] != "message.token");
    match (statut, code.unwrap_or_default()) {
        (404, "UNREGISTERED") => ErreurPush::JetonInvalide,
        (400, "INVALID_ARGUMENT") if !autre_champ => ErreurPush::JetonInvalide,
        (403, "SENDER_ID_MISMATCH") => ErreurPush::Definitive(motif),
        (429, _) => ErreurPush::Sature(motif),
        // Une redirection vient d'un réseau intermédiaire, pas de Google.
        (300..=399 | 401 | 403 | 408 | 500.., _) => ErreurPush::Temporaire(motif),
        _ => ErreurPush::Definitive(motif),
    }
}

impl PasserellePush for Firebase {
    fn plateforme(&self) -> Plateforme {
        Plateforme::Android
    }

    fn envoyer<'a>(&'a self, telephone: &'a Telephone, message: &'a MessagePush) -> EnvoiPush<'a> {
        Box::pin(self.expedier(telephone, message))
    }
}

/// Jeton de Firebase : un seul mot, sans espace ni caractère de contrôle.
pub(super) fn jeton_valide(jeton: &str) -> bool {
    (32..=4096).contains(&jeton.len()) && jeton.bytes().all(|b| b.is_ascii_graphic())
}
