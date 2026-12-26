//! Faux serveurs de Firebase et d'Apple : ils gardent ce qu'ils reçoivent et
//! répondent ce que le test a prévu. Les passerelles testées sont les vraies.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, Version, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use module_notification::push::{Apple, Firebase};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use serde_json::{Value, json};
use tokio::net::TcpListener;

pub const PROJET: &str = "ecole-essai";
pub const APPLICATION: &str = "rdc.ecole.essai";
pub const EQUIPE: &str = "EQUIPE1234";
pub const CLE_ID: &str = "CLEDESSAI1";

/// Paire RSA (PKCS#8) tirée pour ces tests : elle n'ouvre rien.
pub const RSA_D_ESSAI: &str = "\
     MIIEvgIBADANBgkqhkiG9w0BAQEFAASCBKgwggSkAgEAAoIBAQCzEHeRgnrp5ZhmyN3giWmO5fM+940adqhl\
     QvomovBKwUBIxnvNRByhGmvMCAA0jLqUgws81dlvJTzDv7u0wH+IxFr7joxIjQmYvJqVhvn+qq/+lgXcDcNL\
     nzRC4LQGRt3TmR7DHDyBX/sPdBovdOtXmJe5DuxIg+J5bBHS4EI8UclK+YsCUXb+o7OSyc0LAnaEM1xVny3B\
     VZWuUrGzy2Ma9Jkem2aUk92qp3UTTbbG1vH8wrShdEy/y/kTt40jVUqFjLnkE/cAlgI822NGaRTlnskAkjYR\
     TYOcDq3KZGqofbc9SAsoFBIqClej7wvlkkKixnrTpdOiA1DP+/lgbEcnAgMBAAECggEAAXjeYskRCNQLmRy7\
     P9m69aL/IvXKDsoKJfr5yR0h0jUdU2I+XLh1bv89Atc1/58AkbDNUNmGCU6wqmaGVomwNe5w73LpxSO6GavD\
     R/0G5SJMgoO21jfoWSDP8mGcJhXcqp0U20Njw/SHQRNFSKQyox+5os3amqYEhwo6aa9qTzChZ7QlZkGEY8J0\
     9XAPabj1SzMCPVecuNhqMEUrWlRgZPyo6fAvziHTL4rnGE6D8JxesI+I7aWxhU1lBvXXlMRXGwpAEG1aEJJJ\
     J244DopYsL3An6BEcm5w/P0PkUWmYfNyk861O2LIZpNq/BOtzyYL/yjkj3sjTl5WpZxB2w5iEQKBgQDtk4t5\
     SUHI0isval8s4XGcbzVsSR1YkSH0m4gnEyPkxhwghBWJoALELtM++Qr+5PrmRCMoVEJBoApLotWywqaJDEWx\
     JybpesuH/pCSbzGkginAhl6jlVPFzcsi85Ajk8ZRhLeHKpPqYI8rmlzZyFSYYK6ME4JDXV5QZEaA7E7nMwKB\
     gQDA81HMKbTorFqG3mHb8SJUNerRqfDK5eveUyTOJN50XvzRdC39rs2rjdeE+DyE+7/ezpAEO5r3pU7ra1Z6\
     TVWukqud/K5KwX2jDJtC5CN4C0Cwx1HBeacnjjFpzVF+9K2kysTbLfTy4JBJWvpl/D2AQOkfapGcGIgC6myN\
     4CQQPQKBgQCKxXldwi276Q+ypZasd49OSiNRei+7ESNdZxATivmXYyUA1UZjWmTjRVq9WOlUVFo98KT8pKMD\
     BEGfRqE+xrZSLSn0PaNcFA8ZA9hcwLilmCZdP9+9+7awPvIeG1khfusDqNsvB+7Yo8hdNtBvobXQQAEU7zxS\
     rxItMTWBjwbTwwKBgGfHNzqZQA1ZDkO1/mpesrkaWtc0ESgALDHjBEu/9soegNpjI41rZIGeA8on/d0EzrkW\
     3sz4Biymg+EJVXTofWosxxNtYY0hruJwmF2M+SrK2pt6SRXHycjzqM4gOXIQRgj5apH8kN/FOrXJsh4CYk3G\
     G9zi47hSVW1ECujwIlV9AoGBAN0GyfF3e/coXvbQ1T+/gVBDG/msqbrB88hGlDfJJcSJiesw4zcFMdqx8I3b\
     2ZOmYbAMz3be9tm+cUADB6bBekRQTFTts4aVGzxbd5BmbyvmmujOWOwtJY3Kit7wpRqKCGvgfkRBsxG5LEEL\
     dNS72zKsEGrvFpOsr5vBO3WddBen";

/// Contenu PEM d'une paire, comme dans les fichiers des fournisseurs.
pub fn pem(contenu: &[u8]) -> String {
    let borne = |bord: &str| format!("-----{bord} PRIVATE KEY-----");
    let texte = STANDARD.encode(contenu);
    let lignes: Vec<&str> = (0..texte.len())
        .step_by(64)
        .map(|debut| &texte[debut..texte.len().min(debut + 64)])
        .collect();
    format!(
        "{}\n{}\n{}\n",
        borne("BEGIN"),
        lignes.join("\n"),
        borne("END")
    )
}

pub fn compte_de_service() -> Value {
    json!({
        "type": "service_account",
        "project_id": PROJET,
        "private_key_id": "cle-1",
        "private_key": pem(&STANDARD.decode(RSA_D_ESSAI).expect("base64")),
        "client_email": "worker@ecole-essai.iam.gserviceaccount.com",
        // Un fichier modifié ne détourne pas la demande d'accès.
        "token_uri": "https://ailleurs.example/token",
    })
}

/// Paire P-256 neuve : `(contenu du fichier .p8, clé publique)`. Le fichier suit la
/// forme de ceux d'Apple, qui répètent le nom de la courbe après la clé.
pub fn cle_apple() -> (String, Vec<u8>) {
    let hasard = SystemRandom::new();
    let document =
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &hasard).expect("paire");
    let document = document.as_ref();
    let (secret, publique) = (&document[36..68], &document[document.len() - 65..]);
    let mut contenu = vec![
        0x30, 0x81, 0x93, 0x02, 0x01, 0x00, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d,
        0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x04, 0x79, 0x30,
        0x77, 0x02, 0x01, 0x01, 0x04, 0x20,
    ];
    contenu.extend_from_slice(secret);
    contenu.extend_from_slice(&[
        0xa0, 0x0a, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0xa1, 0x44, 0x03,
        0x42, 0x00,
    ]);
    contenu.extend_from_slice(publique);
    (pem(&contenu), publique.to_vec())
}

/// Demande reçue par un faux serveur.
#[derive(Debug, Clone)]
pub struct Recue {
    pub version: Version,
    pub chemin: String,
    pub entetes: HeaderMap,
    pub corps: String,
}

impl Recue {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.corps).expect("corps JSON")
    }

    pub fn entete(&self, nom: &str) -> &str {
        let valeur = self.entetes.get(nom).expect("en-tête présent");
        valeur.to_str().expect("en-tête lisible")
    }

    /// Accès présenté dans `Authorization`.
    pub fn porteur(&self) -> &str {
        let valeur = self.entete("authorization");
        valeur
            .strip_prefix("Bearer ")
            .or_else(|| valeur.strip_prefix("bearer "))
            .expect("porteur")
    }
}

/// Réponse prévue pour les demandes qui citent `motif`, un nombre de fois.
struct Consigne {
    motif: String,
    statut: u16,
    corps: String,
    fois: usize,
}

#[derive(Default)]
struct Etat {
    recues: Vec<Recue>,
    consignes: Vec<Consigne>,
    acces: usize,
    duree_acces: u64,
}

#[derive(Clone)]
pub struct FauxServeur {
    pub origine: String,
    etat: Arc<Mutex<Etat>>,
}

impl FauxServeur {
    pub async fn demarrer() -> Self {
        let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("port libre");
        let origine = format!("http://{}", ecoute.local_addr().expect("adresse"));
        let etat = Arc::new(Mutex::new(Etat {
            duree_acces: 3600,
            ..Etat::default()
        }));
        let application = Router::new().fallback(repondre).with_state(etat.clone());
        tokio::spawn(async move { axum::serve(ecoute, application).await });
        Self { origine, etat }
    }

    /// Répond `statut` et `corps` aux `fois` prochaines demandes qui citent `motif`.
    pub fn prevoir(&self, motif: &str, statut: u16, corps: impl Into<String>, fois: usize) {
        self.etat.lock().expect("verrou").consignes.push(Consigne {
            motif: motif.to_string(),
            statut,
            corps: corps.into(),
            fois,
        });
    }

    /// Durée annoncée des prochains accès OAuth2, en secondes.
    pub fn durer(&self, secondes: u64) {
        self.etat.lock().expect("verrou").duree_acces = secondes;
    }

    /// Demandes d'envoi reçues, sans celles d'accès.
    pub fn envois(&self) -> Vec<Recue> {
        self.recues(|recue| recue.chemin != "/token")
    }

    pub fn demandes_d_acces(&self) -> Vec<Recue> {
        self.recues(|recue| recue.chemin == "/token")
    }

    fn recues(&self, garder: impl Fn(&Recue) -> bool) -> Vec<Recue> {
        let etat = self.etat.lock().expect("verrou");
        etat.recues.iter().filter(|r| garder(r)).cloned().collect()
    }
}

async fn repondre(State(etat): State<Arc<Mutex<Etat>>>, requete: Request) -> Response {
    let (parties, corps) = requete.into_parts();
    let corps: Bytes = axum::body::to_bytes(corps, 1 << 20).await.expect("corps");
    let recue = Recue {
        version: parties.version,
        chemin: parties.uri.path().to_string(),
        entetes: parties.headers,
        corps: String::from_utf8_lossy(&corps).to_string(),
    };
    let texte = format!("{} {}", recue.chemin, recue.corps);
    let mut etat = etat.lock().expect("verrou");
    let est_acces = recue.chemin == "/token";
    etat.recues.push(recue);
    let consigne = etat
        .consignes
        .iter_mut()
        .find(|consigne| consigne.fois > 0 && texte.contains(&consigne.motif));
    if let Some(consigne) = consigne {
        consigne.fois -= 1;
        let statut = StatusCode::from_u16(consigne.statut).expect("statut");
        return (statut, consigne.corps.clone()).into_response();
    }
    if est_acces {
        etat.acces += 1;
        let reponse = json!({
            "access_token": format!("acces-essai-{}", etat.acces),
            "expires_in": etat.duree_acces,
            "token_type": "Bearer",
        });
        return reponse.to_string().into_response();
    }
    ([(header::CONTENT_TYPE, "application/json")], "{}").into_response()
}

pub fn firebase(serveur: &FauxServeur) -> Firebase {
    Firebase::nouveau(PROJET, &compte_de_service().to_string())
        .expect("passerelle")
        .vers_un_serveur_d_essai(&serveur.origine)
}

/// Passerelle d'Apple et la clé publique qui vérifie ses signatures.
pub fn apple(production: &FauxServeur, essai: &FauxServeur) -> (Apple, Vec<u8>) {
    let (cle, publique) = cle_apple();
    let passerelle = Apple::nouveau(APPLICATION, EQUIPE, CLE_ID, &cle)
        .expect("passerelle")
        .vers_un_serveur_d_essai(&production.origine, &essai.origine);
    (passerelle, publique)
}

/// Refus de Firebase, dans la forme de son API.
pub fn refus_firebase(statut: u16, code: &str, champ: Option<&str>) -> String {
    let mut details = vec![json!({
        "@type": "type.googleapis.com/google.firebase.fcm.v1.FcmError", "errorCode": code,
    })];
    if let Some(champ) = champ {
        details.push(json!({
            "@type": "type.googleapis.com/google.rpc.BadRequest",
            "fieldViolations": [{ "field": champ, "description": "champ refusé" }],
        }));
    }
    json!({ "error": { "code": statut, "message": "refus d'essai", "details": details } })
        .to_string()
}

/// Refus de Google avant Firebase (API non activée, rôle absent, accès périmé) : un
/// état général, sans code de Firebase.
pub fn refus_google(statut: u16, etat: &str) -> String {
    json!({ "error": { "code": statut, "message": "refus d'essai", "status": etat, "details": [{
        "@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "MOTIF_D_ESSAI",
        "domain": "googleapis.com",
    }] } })
    .to_string()
}

/// Les trois parties d'un JWT : `(en-tête, contenu, texte signé, signature)`.
pub fn ouvrir_jeton(jeton: &str) -> (Value, Value, String, Vec<u8>) {
    let decoder = |partie: &str| URL_SAFE_NO_PAD.decode(partie).expect("base64url");
    let parties: Vec<&str> = jeton.split('.').collect();
    let [entete, contenu, signature] = parties[..] else {
        panic!("un JWT a trois parties");
    };
    (
        serde_json::from_slice(&decoder(entete)).expect("en-tête"),
        serde_json::from_slice(&decoder(contenu)).expect("contenu"),
        format!("{entete}.{contenu}"),
        decoder(signature),
    )
}
