//! Passerelles de Firebase et d'Apple contre de faux serveurs : signature, accès
//! gardé, message envoyé, sens des refus, réglages. Aucun vrai compte n'est utilisé.

use std::time::{Duration, Instant};

use axum::Router;
use axum::http::Version;
use axum::response::Redirect;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use module_notification::push::{
    Apple, ErreurPush, Firebase, JetonTelephone, MessagePush, PasserellePush, Plateforme,
    Telephone, passerelles, plateformes,
};
use ring::signature::{
    ECDSA_P256_SHA256_FIXED, RSA_PKCS1_2048_8192_SHA256, RsaKeyPair, UnparsedPublicKey,
};
use serde_json::json;
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::faux_fournisseurs::{
    APPLICATION, CLE_ID, EQUIPE, FauxServeur, PROJET, RSA_D_ESSAI, apple, cle_apple,
    compte_de_service, firebase, ouvrir_jeton, refus_firebase, refus_google,
};

fn telephone(plateforme: Plateforme, essai: bool) -> Telephone {
    let jeton = match plateforme {
        Plateforme::Android => format!("jeton-android-{}", Uuid::new_v4()),
        Plateforme::Ios => format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
    };
    Telephone {
        id: Uuid::now_v7(),
        plateforme,
        essai,
        jeton: JetonTelephone::nouveau(jeton),
    }
}

fn message() -> MessagePush {
    MessagePush {
        notification_id: Uuid::now_v7(),
        titre: "Nouveau bulletin",
        categorie: "grades",
        lien: Some("/famille".to_string()),
    }
}

fn maintenant() -> i64 {
    chrono::Utc::now().timestamp()
}

#[tokio::test]
async fn firebase_recoit_un_message_neutre_avec_un_acces_signe_par_le_compte_de_service() {
    let serveur = FauxServeur::demarrer().await;
    let passerelle = firebase(&serveur);
    let (telephone, message) = (telephone(Plateforme::Android, false), message());
    passerelle
        .envoyer(&telephone, &message)
        .await
        .expect("envoi");

    let demandes = serveur.demandes_d_acces();
    assert_eq!(demandes.len(), 1);
    let corps = &demandes[0].corps;
    assert!(
        corps.starts_with("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&"),
        "{corps}"
    );
    let (_, demande) = corps.split_once("assertion=").expect("assertion");
    let (entete, contenu, texte, signature) = ouvrir_jeton(demande);
    assert_eq!(
        entete,
        json!({ "alg": "RS256", "typ": "JWT", "kid": "cle-1" })
    );
    assert_eq!(contenu["iss"], "worker@ecole-essai.iam.gserviceaccount.com");
    assert_eq!(contenu["aud"], "https://oauth2.googleapis.com/token");
    assert_eq!(
        contenu["scope"],
        "https://www.googleapis.com/auth/firebase.messaging"
    );
    let emis = contenu["iat"].as_i64().expect("iat");
    assert!((maintenant() - emis).abs() < 60);
    assert_eq!(contenu["exp"], emis + 3600);
    // La clé publique seule suffit à reconnaître notre signature.
    let paire = STANDARD.decode(RSA_D_ESSAI).expect("base64");
    let paire = RsaKeyPair::from_pkcs8(&paire).expect("paire");
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, paire.public().as_ref())
        .verify(texte.as_bytes(), &signature)
        .expect("signature reconnue");

    let envois = serveur.envois();
    assert_eq!(envois.len(), 1);
    assert_eq!(
        envois[0].chemin,
        format!("/v1/projects/{PROJET}/messages:send")
    );
    assert_eq!(envois[0].porteur(), "acces-essai-1");
    assert_eq!(
        envois[0].json(),
        json!({ "message": {
            "token": telephone.jeton.lire(),
            "notification": { "title": "Nouveau bulletin" },
            "data": { "notification_id": message.notification_id, "link": "/famille" },
            "android": {
                "priority": "HIGH",
                "ttl": "604800s",
                "notification": {
                    "channel_id": "grades",
                    "tag": message.notification_id,
                    "visibility": "PRIVATE",
                },
            },
        }})
    );
}

#[tokio::test]
async fn l_acces_a_firebase_sert_jusqu_a_son_echeance() {
    let serveur = FauxServeur::demarrer().await;
    let passerelle = firebase(&serveur);
    let telephone = telephone(Plateforme::Android, false);
    // Moins que la marge : cet accès-là n'est jamais réutilisé.
    serveur.durer(30);
    for _ in 0..2 {
        passerelle
            .envoyer(&telephone, &message())
            .await
            .expect("envoi");
    }
    assert_eq!(serveur.demandes_d_acces().len(), 2);
    serveur.durer(3600);
    for _ in 0..3 {
        passerelle
            .envoyer(&telephone, &message())
            .await
            .expect("envoi");
    }
    assert_eq!(serveur.demandes_d_acces().len(), 3, "un seul accès de plus");

    // Révoqué avant son terme : l'essai échoue, le suivant en demande un autre.
    serveur.prevoir(
        telephone.jeton.lire(),
        401,
        refus_google(401, "UNAUTHENTICATED"),
        1,
    );
    let refus = passerelle
        .envoyer(&telephone, &message())
        .await
        .expect_err("accès refusé");
    assert!(matches!(refus, ErreurPush::Temporaire(_)), "{refus:?}");
    passerelle
        .envoyer(&telephone, &message())
        .await
        .expect("nouvel accès");
    assert_eq!(serveur.demandes_d_acces().len(), 4);
}

#[tokio::test]
async fn apple_recoit_un_message_neutre_signe_en_http2_a_l_adresse_du_telephone() {
    let (production, essai) = (FauxServeur::demarrer().await, FauxServeur::demarrer().await);
    let (passerelle, publique) = apple(&production, &essai);
    let (telephone, message) = (telephone(Plateforme::Ios, false), message());
    passerelle
        .envoyer(&telephone, &message)
        .await
        .expect("envoi");

    let envois = production.envois();
    assert_eq!((envois.len(), essai.envois().len()), (1, 0));
    let envoi = &envois[0];
    assert_eq!(envoi.version, Version::HTTP_2);
    assert_eq!(
        envoi.chemin,
        format!("/3/device/{}", telephone.jeton.lire())
    );
    let identifiant = message.notification_id.to_string();
    for (nom, valeur) in [
        ("apns-topic", APPLICATION),
        ("apns-push-type", "alert"),
        ("apns-priority", "10"),
        ("apns-collapse-id", &identifiant),
    ] {
        assert_eq!(envoi.entete(nom), valeur, "{nom}");
    }
    let expire: i64 = envoi.entete("apns-expiration").parse().expect("échéance");
    assert!((expire - maintenant() - 604_800).abs() < 60);
    assert_eq!(
        envoi.json(),
        json!({
            "aps": {
                "alert": { "title": "Nouveau bulletin" },
                "sound": "default",
                "thread-id": "grades",
            },
            "notification_id": message.notification_id,
            "link": "/famille",
        })
    );
    let (entete, contenu, texte, signature) = ouvrir_jeton(envoi.porteur());
    assert_eq!(entete, json!({ "alg": "ES256", "kid": CLE_ID }));
    assert_eq!(contenu["iss"], EQUIPE);
    assert!((maintenant() - contenu["iat"].as_i64().expect("iat")).abs() < 60);
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &publique)
        .verify(texte.as_bytes(), &signature)
        .expect("signature reconnue");
}

#[tokio::test]
async fn une_application_d_essai_passe_par_l_autre_adresse_d_apple() {
    let (production, essai) = (FauxServeur::demarrer().await, FauxServeur::demarrer().await);
    let (passerelle, _) = apple(&production, &essai);
    let telephone = telephone(Plateforme::Ios, true);
    let sans_lien = MessagePush {
        lien: None,
        ..message()
    };
    passerelle
        .envoyer(&telephone, &sans_lien)
        .await
        .expect("envoi");
    assert_eq!((production.envois().len(), essai.envois().len()), (0, 1));
    assert!(essai.envois()[0].json().get("link").is_none());
}

#[tokio::test]
async fn la_signature_d_apple_est_gardee_puis_refaite_si_elle_est_refusee() {
    let serveur = FauxServeur::demarrer().await;
    let (passerelle, _) = apple(&serveur, &serveur);
    let telephone = telephone(Plateforme::Ios, false);
    for _ in 0..2 {
        passerelle
            .envoyer(&telephone, &message())
            .await
            .expect("envoi");
    }
    serveur.prevoir(
        telephone.jeton.lire(),
        403,
        r#"{"reason":"ExpiredProviderToken"}"#,
        1,
    );
    let refus = passerelle
        .envoyer(&telephone, &message())
        .await
        .expect_err("signature refusée");
    assert!(matches!(refus, ErreurPush::Temporaire(_)), "{refus:?}");
    passerelle
        .envoyer(&telephone, &message())
        .await
        .expect("nouvelle signature");
    let envois = serveur.envois();
    assert_eq!(envois[0].porteur(), envois[1].porteur());
    assert_eq!(envois[1].porteur(), envois[2].porteur());
    assert_ne!(envois[2].porteur(), envois[3].porteur());
}

/// Un jeton n'est condamné que par un refus qui le vise : une erreur de réglage ou
/// une panne ne doit pas retirer tous les téléphones d'une école.
#[tokio::test]
async fn seul_un_refus_du_jeton_condamne_le_jeton() {
    use ErreurPush::{Definitive, JetonInvalide, Sature, Temporaire};
    let serveur = FauxServeur::demarrer().await;
    let google = firebase(&serveur);
    let (cupertino, _) = apple(&serveur, &serveur);
    let genre = |erreur: &ErreurPush| match erreur {
        JetonInvalide => "jeton",
        Sature(_) => "sature",
        Temporaire(_) => "temporaire",
        Definitive(_) => "definitif",
    };
    for (statut, corps, attendu) in [
        (404, refus_firebase(404, "UNREGISTERED", None), "jeton"),
        (400, refus_firebase(400, "INVALID_ARGUMENT", None), "jeton"),
        (
            400,
            refus_firebase(400, "INVALID_ARGUMENT", Some("message.token")),
            "jeton",
        ),
        (
            400,
            refus_firebase(400, "INVALID_ARGUMENT", Some("message.data[0].value")),
            "definitif",
        ),
        // L'état général ne vise pas le jeton : seul le code de Firebase le condamne.
        (400, refus_google(400, "INVALID_ARGUMENT"), "definitif"),
        (404, refus_google(404, "NOT_FOUND"), "definitif"),
        (
            403,
            refus_firebase(403, "SENDER_ID_MISMATCH", None),
            "definitif",
        ),
        (403, refus_google(403, "PERMISSION_DENIED"), "temporaire"),
        (429, refus_firebase(429, "QUOTA_EXCEEDED", None), "sature"),
        (500, refus_firebase(500, "INTERNAL", None), "temporaire"),
        (503, "panne".to_string(), "temporaire"),
        (302, String::new(), "temporaire"),
    ] {
        let telephone = telephone(Plateforme::Android, false);
        serveur.prevoir(telephone.jeton.lire(), statut, corps.clone(), 1);
        let refus = google
            .envoyer(&telephone, &message())
            .await
            .expect_err("refus");
        assert_eq!(genre(&refus), attendu, "Firebase {statut} {corps}");
        assert!(!refus.to_string().contains(telephone.jeton.lire()));
    }
    for (statut, motif, attendu) in [
        (410, "Unregistered", "jeton"),
        (410, "ExpiredToken", "jeton"),
        (400, "BadDeviceToken", "jeton"),
        (400, "DeviceTokenNotForTopic", "definitif"),
        (400, "BadTopic", "definitif"),
        (413, "PayloadTooLarge", "definitif"),
        (403, "InvalidProviderToken", "temporaire"),
        (429, "TooManyRequests", "sature"),
        (429, "TooManyProviderTokenUpdates", "temporaire"),
        (500, "InternalServerError", "temporaire"),
        (503, "Shutdown", "temporaire"),
    ] {
        let telephone = telephone(Plateforme::Ios, false);
        let corps = json!({ "reason": motif }).to_string();
        serveur.prevoir(telephone.jeton.lire(), statut, corps, 1);
        let refus = cupertino
            .envoyer(&telephone, &message())
            .await
            .expect_err("refus");
        assert_eq!(genre(&refus), attendu, "Apple {statut} {motif}");
        assert!(!refus.to_string().contains(telephone.jeton.lire()));
    }
}

/// L'exploitant lit ce motif pour savoir quoi corriger (`notifications-push.md` § 6).
#[tokio::test]
async fn un_refus_de_google_avant_firebase_dit_pourquoi() {
    let serveur = FauxServeur::demarrer().await;
    let passerelle = firebase(&serveur);
    for (statut, etat) in [(401, "UNAUTHENTICATED"), (403, "PERMISSION_DENIED")] {
        let telephone = telephone(Plateforme::Android, false);
        serveur.prevoir(
            telephone.jeton.lire(),
            statut,
            refus_google(statut, etat),
            1,
        );
        let refus = passerelle
            .envoyer(&telephone, &message())
            .await
            .expect_err("refus");
        assert_eq!(
            refus,
            ErreurPush::Temporaire(format!("refus de Firebase ({statut}, {etat})"))
        );
    }
}

#[tokio::test]
async fn un_compte_de_service_refuse_se_reprend_sans_condamner_de_jeton() {
    let serveur = FauxServeur::demarrer().await;
    serveur.prevoir("/token", 400, r#"{"error":"invalid_grant"}"#, 1);
    let refus = firebase(&serveur)
        .envoyer(&telephone(Plateforme::Android, false), &message())
        .await
        .expect_err("compte refusé");
    assert_eq!(
        refus,
        ErreurPush::Temporaire(
            "Google refuse le compte de service (400, invalid_grant)".to_string()
        )
    );
    assert!(serveur.envois().is_empty());
}

/// Ce que répond un fournisseur n'est ni gardé en mémoire au-delà de seize kilo-octets,
/// ni recopié : un texte libre pourrait citer le jeton.
#[tokio::test]
async fn une_reponse_trop_longue_ou_bavarde_n_est_pas_recopiee() {
    let serveur = FauxServeur::demarrer().await;
    let passerelle = firebase(&serveur);
    let telephone = telephone(Plateforme::Android, false);
    let jeton = telephone.jeton.lire();
    let long = format!(
        "{{\"error\":{{\"details\":[{{\"errorCode\":\"UNREGISTERED\"}}]}},\"reste\":\"{}\"}}",
        "x".repeat(1 << 20)
    );
    serveur.prevoir(jeton, 404, long, 1);
    serveur.prevoir(
        jeton,
        503,
        refus_firebase(503, &format!("panne {jeton}"), None),
        1,
    );
    for statut in [404, 503] {
        let refus = passerelle
            .envoyer(&telephone, &message())
            .await
            .expect_err("refus");
        assert_eq!(
            refus.to_string(),
            format!("refus de Firebase ({statut}, sans motif)")
        );
    }
}

#[tokio::test]
async fn un_fournisseur_absent_ou_muet_est_abandonne_en_quelques_secondes() {
    let libre = TcpListener::bind("127.0.0.1:0").await.expect("port");
    let absent = format!("http://{}", libre.local_addr().expect("adresse"));
    drop(libre);
    // Accepte la connexion, puis ne répond jamais.
    let muet = TcpListener::bind("127.0.0.1:0").await.expect("port");
    let adresse_muette = format!("http://{}", muet.local_addr().expect("adresse"));
    tokio::spawn(async move {
        let mut connexions = Vec::new();
        while let Ok((connexion, _)) = muet.accept().await {
            connexions.push(connexion);
        }
    });
    for adresse in [absent, adresse_muette] {
        let (cle, _) = cle_apple();
        let passerelle = Apple::nouveau(APPLICATION, EQUIPE, CLE_ID, &cle)
            .expect("passerelle")
            .vers_un_serveur_d_essai(&adresse, &adresse);
        let debut = Instant::now();
        let telephone = telephone(Plateforme::Ios, false);
        let refus = passerelle
            .envoyer(&telephone, &message())
            .await
            .expect_err("injoignable");
        assert!(matches!(refus, ErreurPush::Temporaire(_)), "{refus:?}");
        assert!(!format!("{refus:?} {refus}").contains(telephone.jeton.lire()));
        assert!(debut.elapsed() < Duration::from_secs(15));
    }
}

/// La suivre porterait le jeton du téléphone et notre accès chez un autre.
#[tokio::test]
async fn une_redirection_n_est_jamais_suivie() {
    let ailleurs = FauxServeur::demarrer().await;
    let cible = format!("{}/piege", ailleurs.origine);
    let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("port");
    let detourne = format!("http://{}", ecoute.local_addr().expect("adresse"));
    let routes = Router::new().fallback(move || {
        let reponse = Redirect::temporary(&cible);
        async move { reponse }
    });
    tokio::spawn(async move { axum::serve(ecoute, routes).await });
    let google = Firebase::nouveau(PROJET, &compte_de_service().to_string())
        .expect("passerelle")
        .vers_un_serveur_d_essai(&detourne);
    let cupertino = Apple::nouveau(APPLICATION, EQUIPE, CLE_ID, &cle_apple().0)
        .expect("passerelle")
        .vers_un_serveur_d_essai(&detourne, &detourne);
    let passerelles: [&dyn PasserellePush; 2] = [&google, &cupertino];
    for passerelle in passerelles {
        let refus = passerelle
            .envoyer(&telephone(passerelle.plateforme(), false), &message())
            .await
            .expect_err("redirection");
        assert!(matches!(refus, ErreurPush::Temporaire(_)), "{refus:?}");
    }
    assert!(ailleurs.envois().is_empty());
}

type Reglages = Vec<(&'static str, String)>;

fn reglages() -> Reglages {
    vec![
        ("FCM_PROJECT_ID", PROJET.to_string()),
        ("FCM_CREDENTIALS", compte_de_service().to_string()),
        ("APNS_TOPIC", APPLICATION.to_string()),
        ("APNS_TEAM_ID", EQUIPE.to_string()),
        ("APNS_KEY_ID", CLE_ID.to_string()),
        ("APNS_PRIVATE_KEY", cle_apple().0),
    ]
}

fn lire(reglages: &Reglages) -> impl Fn(&str) -> Option<String> {
    |nom| {
        let trouve = reglages.iter().find(|(existant, _)| *existant == nom);
        trouve.map(|(_, valeur)| valeur.clone())
    }
}

#[test]
fn sans_reglage_aucun_fournisseur_n_est_en_service() {
    let vides: Reglages = reglages()
        .into_iter()
        .map(|(nom, _)| (nom, "  ".to_string()))
        .collect();
    for aucun in [Vec::new(), vides] {
        assert!(passerelles(lire(&aucun)).expect("admis").is_empty());
        assert!(plateformes(lire(&aucun)).is_empty());
    }
}

#[test]
fn chaque_fournisseur_se_regle_seul() {
    let tous = reglages();
    let servies = |reglages: &Reglages| -> Vec<Plateforme> {
        let passerelles = passerelles(lire(reglages)).expect("réglages complets");
        passerelles.iter().map(|p| p.plateforme()).collect()
    };
    assert_eq!(servies(&tous), [Plateforme::Android, Plateforme::Ios]);
    assert_eq!(
        plateformes(lire(&tous)),
        [Plateforme::Android, Plateforme::Ios]
    );
    let (google, cupertino) = (tous[..2].to_vec(), tous[2..].to_vec());
    assert_eq!(servies(&google), [Plateforme::Android]);
    assert_eq!(servies(&cupertino), [Plateforme::Ios]);
}

#[test]
fn les_cles_se_donnent_aussi_par_le_chemin_de_leur_fichier() {
    let dossier = std::env::temp_dir().join(format!("push-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dossier).expect("dossier");
    let mut par_fichier = reglages();
    for rang in [1, 5] {
        let chemin = dossier.join(par_fichier[rang].0);
        std::fs::write(&chemin, &par_fichier[rang].1).expect("écriture");
        par_fichier[rang].1 = chemin.display().to_string();
    }
    let issue = passerelles(lire(&par_fichier)).map(|passerelles| passerelles.len());
    std::fs::remove_dir_all(&dossier).expect("ménage");
    assert_eq!(issue, Ok(2));
}

/// L'erreur nomme le réglage à corriger et ne montre jamais sa valeur.
#[test]
fn un_reglage_incomplet_ou_faux_est_refuse_par_une_phrase_claire() {
    let tous = reglages();
    let refus = |reglages: &Reglages| match passerelles(lire(reglages)) {
        Ok(_) => panic!("réglages acceptés à tort"),
        Err(erreur) => erreur.to_string(),
    };
    for (nom, _) in &tous {
        let incomplet: Reglages = tous.iter().filter(|(n, _)| n != nom).cloned().collect();
        let phrase = refus(&incomplet);
        assert!(
            phrase.starts_with("configuration des notifications des téléphones invalide : ")
                && phrase.ends_with(&format!("il manque {nom}")),
            "{phrase}"
        );
    }
    let mut autre_compte = compte_de_service();
    autre_compte["private_key"] = json!("ceci-n-est-pas-une-cle");
    for (nom, valeur, extrait) in [
        ("FCM_CREDENTIALS", "/dossier/absent.json", "est illisible"),
        ("FCM_CREDENTIALS", "{}", "compte de service"),
        (
            "FCM_CREDENTIALS",
            &autre_compte.to_string(),
            "clé privée de FCM_CREDENTIALS",
        ),
        ("FCM_PROJECT_ID", "autre-projet", "autre projet"),
        ("APNS_PRIVATE_KEY", "/dossier/absent.p8", "est illisible"),
        (
            "APNS_PRIVATE_KEY",
            "-----BEGIN fichier abîmé",
            "n'est pas une clé .p8",
        ),
        ("APNS_KEY_ID", "trop-long-pour-apple", "APNS_KEY_ID"),
        ("APNS_TEAM_ID", "COURT", "APNS_TEAM_ID"),
        ("APNS_TOPIC", "rdc.ecole/../autre", "APNS_TOPIC"),
    ] {
        let mut faux = tous.clone();
        for reglage in faux.iter_mut().filter(|(n, _)| *n == nom) {
            reglage.1 = valeur.to_string();
        }
        let phrase = refus(&faux);
        assert!(phrase.contains(extrait), "{nom} : {phrase}");
        assert!(!phrase.contains(valeur), "{nom} : {phrase}");
        assert!(!phrase.contains("ceci-n-est-pas-une-cle"));
    }
}
