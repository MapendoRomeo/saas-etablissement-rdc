//! Transport SMTP contre un faux serveur local : dialogue, refus et délais. Le
//! chiffrement n'est pas vérifié ici contre un vrai fournisseur.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use module_notification::smtp::{ConfigSmtp, TransportSmtp};
use socle::mail::{MessageEmail, TransportEmail};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq)]
enum Comportement {
    Accepte,
    RefuseDestinataire,
    RefuseIdentifiants,
    RefuseExpediteur,
    Sature,
    Muet,
}

struct FauxSmtp {
    port: u16,
    recus: Arc<Mutex<Vec<String>>>,
}

impl FauxSmtp {
    fn demarrer(comportement: Comportement) -> Self {
        let ecoute = TcpListener::bind("127.0.0.1:0").expect("port libre");
        let port = ecoute.local_addr().expect("adresse").port();
        let recus = Arc::new(Mutex::new(Vec::new()));
        let journal = recus.clone();
        std::thread::spawn(move || {
            for connexion in ecoute.incoming().flatten() {
                let journal = journal.clone();
                std::thread::spawn(move || servir(connexion, comportement, &journal));
            }
        });
        Self { port, recus }
    }

    fn recus(&self) -> Vec<String> {
        self.recus.lock().expect("verrou").clone()
    }
}

fn servir(mut flux: TcpStream, comportement: Comportement, journal: &Mutex<Vec<String>>) {
    if comportement == Comportement::Muet {
        std::thread::sleep(Duration::from_secs(20));
        return;
    }
    let mut lecteur = BufReader::new(flux.try_clone().expect("flux"));
    let mut repondre = |texte: &str| flux.write_all(format!("{texte}\r\n").as_bytes()).is_ok();
    repondre("220 faux.local ESMTP");
    let mut ligne = String::new();
    while lecteur.read_line(&mut ligne).is_ok_and(|lus| lus > 0) {
        let commande = ligne.trim_end().to_string();
        ligne.clear();
        let suite = match commande.split([' ', ':']).next().unwrap_or_default() {
            "EHLO" | "HELO" => repondre("250-faux.local\r\n250-8BITMIME\r\n250 AUTH PLAIN"),
            "AUTH" if comportement == Comportement::RefuseIdentifiants => {
                repondre("535 5.7.8 mot de passe expire")
            }
            "AUTH" => {
                journal.lock().expect("verrou").push(commande);
                repondre("235 2.7.0 accepte")
            }
            "RCPT" if comportement == Comportement::RefuseDestinataire => {
                repondre("550 5.1.1 <inconnu@example.rdc> boite inexistante")
            }
            "RCPT" if comportement == Comportement::RefuseExpediteur => {
                repondre("550 5.7.1 envoi non autorise")
            }
            "RCPT" if comportement == Comportement::Sature => repondre("451 4.3.0 plus tard"),
            "DATA" => {
                repondre("354 envoyez");
                let mut message = String::new();
                while lecteur.read_line(&mut message).is_ok_and(|lus| lus > 0) {
                    if message.ends_with("\r\n.\r\n") {
                        break;
                    }
                }
                journal.lock().expect("verrou").push(message);
                repondre("250 2.0.0 en file")
            }
            "QUIT" => {
                repondre("221 au revoir");
                false
            }
            _ => repondre("250 2.0.0 ok"),
        };
        if !suite {
            break;
        }
    }
}

fn configuration(port: u16, extra: &[(&str, &str)]) -> ConfigSmtp {
    let mut variables = vec![
        ("SMTP_HOST".to_string(), "127.0.0.1".to_string()),
        ("SMTP_PORT".to_string(), port.to_string()),
        ("SMTP_TLS".to_string(), "none".to_string()),
        (
            "SMTP_FROM".to_string(),
            "École <ne-pas-repondre@ecole.example>".to_string(),
        ),
        ("SMTP_TIMEOUT_SECONDS".to_string(), "2".to_string()),
    ];
    for (nom, valeur) in extra {
        variables.retain(|(existant, _)| existant != nom);
        variables.push((nom.to_string(), valeur.to_string()));
    }
    ConfigSmtp::lire(|nom| {
        variables
            .iter()
            .find(|(existant, _)| existant == nom)
            .map(|(_, valeur)| valeur.clone())
    })
    .expect("configuration valide")
    .expect("transport configuré")
}

fn message() -> MessageEmail {
    MessageEmail {
        destinataire: "parent@example.rdc".to_string(),
        sujet: "Bulletin publié\r\nBcc: pirate@example.rdc".to_string(),
        corps_texte: "Le bulletin est disponible.\n.\nFin".to_string(),
    }
}

#[test]
fn un_message_est_transmis_avec_un_identifiant_stable() {
    let serveur = FauxSmtp::demarrer(Comportement::Accepte);
    let transport = TransportSmtp::nouveau(&configuration(serveur.port, &[])).expect("transport");
    let reference = Uuid::now_v7();
    transport
        .expedier(&message(), Some(reference))
        .expect("envoi");
    transport
        .expedier(&message(), Some(reference))
        .expect("second envoi");
    let recus = serveur.recus();
    assert_eq!(recus.len(), 2);
    let identifiant = format!("Message-ID: <{reference}@ecole.example>");
    assert!(
        recus.iter().all(|recu| recu.contains(&identifiant)),
        "{}",
        recus[0]
    );
    assert!(recus[0].contains("To: parent@example.rdc"));
    assert!(recus[0].contains("Le bulletin est disponible."));
    // Un saut de ligne dans le sujet n'ajoute pas d'en-tête.
    assert!(
        !recus[0]
            .lines()
            .any(|ligne| ligne.to_lowercase().starts_with("bcc"))
    );
}

#[test]
fn un_refus_du_serveur_est_definitif_et_ne_cite_pas_l_adresse() {
    let serveur = FauxSmtp::demarrer(Comportement::RefuseDestinataire);
    let transport = TransportSmtp::nouveau(&configuration(serveur.port, &[])).expect("transport");
    let erreur = transport.expedier(&message(), None).expect_err("refus");
    assert!(erreur.definitif);
    assert_eq!(erreur.motif, "refus du serveur SMTP (code 550)");

    let serveur = FauxSmtp::demarrer(Comportement::Sature);
    let transport = TransportSmtp::nouveau(&configuration(serveur.port, &[])).expect("transport");
    let erreur = transport
        .expedier(&message(), None)
        .expect_err("saturation");
    assert!(!erreur.definitif, "une saturation se reprend");
}

#[test]
fn un_reglage_a_corriger_ne_fait_perdre_aucun_message() {
    let identifiants = [("SMTP_USERNAME", "ecole"), ("SMTP_PASSWORD", "expire")];
    for (comportement, motif) in [
        (
            Comportement::RefuseIdentifiants,
            "refus du serveur SMTP (code 535)",
        ),
        (
            Comportement::RefuseExpediteur,
            "refus du serveur SMTP (code 550)",
        ),
    ] {
        let serveur = FauxSmtp::demarrer(comportement);
        let transport =
            TransportSmtp::nouveau(&configuration(serveur.port, &identifiants)).expect("transport");
        let erreur = transport.expedier(&message(), None).expect_err("refus");
        assert_eq!(erreur.motif, motif);
        assert!(!erreur.definitif, "{motif} touche tous les messages");
    }
}

#[test]
fn un_serveur_muet_ou_absent_respecte_le_delai() {
    let serveur = FauxSmtp::demarrer(Comportement::Muet);
    let config = configuration(serveur.port, &[("SMTP_TIMEOUT_SECONDS", "1")]);
    let transport = TransportSmtp::nouveau(&config).expect("transport");
    let debut = Instant::now();
    let erreur = transport.expedier(&message(), None).expect_err("délai");
    assert!(!erreur.definitif);
    assert!(
        debut.elapsed() < Duration::from_secs(8),
        "{:?}",
        debut.elapsed()
    );

    let libre = TcpListener::bind("127.0.0.1:0").expect("port");
    let port = libre.local_addr().expect("adresse").port();
    drop(libre);
    let transport = TransportSmtp::nouveau(&configuration(port, &[])).expect("transport");
    assert!(
        !transport
            .expedier(&message(), None)
            .expect_err("absent")
            .definitif
    );
}

#[test]
fn rien_ne_part_si_le_serveur_n_offre_pas_starttls() {
    let serveur = FauxSmtp::demarrer(Comportement::Accepte);
    let config = configuration(serveur.port, &[("SMTP_TLS", "starttls")]);
    let transport = TransportSmtp::nouveau(&config).expect("transport");
    assert!(transport.expedier(&message(), None).is_err());
    assert!(serveur.recus().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn l_envoi_depuis_l_api_ne_bloque_pas_les_autres_requetes() {
    let serveur = FauxSmtp::demarrer(Comportement::Muet);
    let config = configuration(serveur.port, &[("SMTP_TIMEOUT_SECONDS", "1")]);
    let transport = Arc::new(TransportSmtp::nouveau(&config).expect("transport"));
    let debut = Instant::now();
    let envoi = {
        let transport = transport.clone();
        tokio::spawn(async move { transport.envoyer(&message()) })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let autre = tokio::spawn(async { 1 + 1 }).await.expect("autre tâche");
    assert_eq!(autre, 2);
    assert!(
        debut.elapsed() < Duration::from_millis(900),
        "{:?}",
        debut.elapsed()
    );
    assert!(envoi.await.expect("tâche").is_err());
}

#[test]
fn les_identifiants_servent_a_s_authentifier_sans_etre_affiches() {
    let serveur = FauxSmtp::demarrer(Comportement::Accepte);
    let config = configuration(
        serveur.port,
        &[
            ("SMTP_USERNAME", "ecole"),
            ("SMTP_PASSWORD", "secret-de-test-smtp"),
        ],
    );
    assert!(!format!("{config:?}").contains("secret-de-test-smtp"));
    let transport = TransportSmtp::nouveau(&config).expect("transport");
    transport.expedier(&message(), None).expect("envoi");
    assert!(serveur.recus()[0].starts_with("AUTH PLAIN"));
}

#[test]
fn une_configuration_incomplete_ou_dangereuse_est_refusee() {
    let lire = |variables: &[(&str, &str)]| {
        ConfigSmtp::lire(|nom| {
            variables
                .iter()
                .find(|(existant, _)| *existant == nom)
                .map(|(_, valeur)| valeur.to_string())
        })
    };
    assert!(lire(&[]).expect("absence admise").is_none());
    let de = ("SMTP_FROM", "ecole@example.rdc");
    assert!(
        lire(&[("SMTP_HOST", "smtp.example.rdc"), de])
            .expect("valide")
            .is_some()
    );
    for (variables, nom) in [
        (vec![("SMTP_HOST", "smtp.example.rdc")], "SMTP_FROM"),
        (
            vec![
                ("SMTP_HOST", "smtp.example.rdc"),
                ("SMTP_FROM", "pas une adresse"),
            ],
            "SMTP_FROM",
        ),
        (
            vec![("SMTP_HOST", "smtp.example.rdc"), de, ("SMTP_TLS", "none")],
            "SMTP_TLS",
        ),
        (
            vec![
                ("SMTP_HOST", "smtp.example.rdc"),
                de,
                ("SMTP_TLS", "peut-être"),
            ],
            "SMTP_TLS",
        ),
        (
            vec![("SMTP_HOST", "smtp.example.rdc"), de, ("SMTP_PORT", "0")],
            "SMTP_PORT",
        ),
        (
            vec![
                ("SMTP_HOST", "smtp.example.rdc"),
                de,
                ("SMTP_USERNAME", "x"),
            ],
            "SMTP_PASSWORD",
        ),
        (
            vec![("SMTP_HOST", "smtps://smtp.example.rdc"), de],
            "SMTP_HOST",
        ),
        (
            vec![
                ("SMTP_HOST", "smtp.example.rdc"),
                de,
                ("SMTP_TIMEOUT_SECONDS", "600"),
            ],
            "SMTP_TIMEOUT_SECONDS",
        ),
    ] {
        let erreur = lire(&variables).expect_err(nom);
        assert!(erreur.0.contains(nom), "{erreur}");
    }
}
