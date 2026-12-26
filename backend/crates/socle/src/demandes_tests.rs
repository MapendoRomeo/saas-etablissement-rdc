//! Demandes d'inscription d'une école (FR-SAAS-001 à 003, UC-SAS-001 et 002) : dépôt
//! sans compte, suivi par lien, lien redemandé, décisions de la plateforme, réponse à une
//! mise en attente et effacement.

use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use iam::hash_token;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};
use crate::mail::{DELAI_REPONSE, TransportJournal};

const DEPOT: &str = "/api/v1/school-applications";
const DEMANDES: &str = "/api/v1/platform/applications";

/// Mot propre à un essai : la table est celle de toute la plateforme, donc des essais qui
/// tournent en même temps.
fn marque() -> String {
    format!("z{}", &Uuid::new_v4().simple().to_string()[..12])
}

fn saisie(marque: &str) -> Value {
    json!({
        "school_name": format!("École du Lac {marque}"),
        "levels": ["secondaire", "primaire"],
        "province": "Sud-Kivu",
        "city": "Bukavu",
        "address": "12, avenue des Palmiers",
        "student_estimate": 420,
        "contact_name": "Aline Mapendo Furaha",
        "contact_role": "Directrice des études",
        "contact_email": format!(" {marque}@Ecole.example "),
        "contact_phone": "0812  345 678",
        "message": "Nous ouvrons une maternelle en mai.",
        "consent": true,
    })
}

fn avec(mut corps: Value, champ: &str, valeur: Value) -> Value {
    corps[champ] = valeur;
    corps
}

async fn deposer(banc: &Banc, ip: &str, corps: Value) -> (StatusCode, HeaderMap, Value) {
    let entetes = [("X-Forwarded-For", ip)];
    let (statut, recus, octets) = banc
        .appeler_brut("POST", DEPOT, None, Some(corps), &entetes)
        .await;
    let corps = serde_json::from_slice(&octets).expect("réponse JSON");
    (statut, recus, corps)
}

/// Une adresse IP par envoi : la limite a son propre essai.
fn ip_neuve() -> String {
    format!("2001:db8::{}", &Uuid::new_v4().simple().to_string()[..4])
}

/// Dépose une demande valide et rend sa référence.
async fn deposee(banc: &Banc, corps: Value) -> String {
    let (statut, _, corps) = deposer(banc, &ip_neuve(), corps).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps.as_object().expect("objet").len(), 1, "{corps}");
    corps["reference"].as_str().expect("référence").to_string()
}

async fn suivre(banc: &Banc, jeton: &str) -> (StatusCode, Value) {
    let chemin = format!("{DEPOT}/{jeton}");
    let (statut, _, octets) = banc.appeler_brut("GET", &chemin, None, None, &[]).await;
    let corps = serde_json::from_slice(&octets).expect("réponse JSON");
    (statut, corps)
}

/// Jeton de suivi porté par le dernier accusé reçu à cette adresse.
async fn jeton_recu(banc: &Banc, adresse: &str) -> String {
    let message = crate::test_support::attendre(async || {
        let recus = banc.emails.messages();
        recus.into_iter().rfind(|m| {
            m.destinataire == adresse && m.corps_texte.contains("/inscription-ecole/suivi")
        })
    })
    .await;
    let (_, suite) = message
        .corps_texte
        .split_once("/inscription-ecole/suivi?token=")
        .expect("lien de suivi");
    suite.chars().take_while(char::is_ascii_hexdigit).collect()
}

async fn gardees(banc: &Banc, marque: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM school_applications WHERE contact_email LIKE $1")
        .bind(format!("%{marque}%"))
        .fetch_one(&banc.admin)
        .await
        .expect("demandes gardées")
}

/// Membre du banc qui porte aussi un rôle de la plateforme.
async fn agent(banc: &Banc, role: &str) -> Compte {
    let compte = banc.compte("ENSEIGNANT").await;
    sqlx::query("INSERT INTO global_role_assignments (user_id, role_code) VALUES ($1, $2)")
        .bind(compte.user_id)
        .bind(role)
        .execute(&banc.admin)
        .await
        .expect("rôle de plateforme");
    compte
}

/// La seule demande qui porte ce mot, telle que la plateforme la lit.
async fn trouver(banc: &Banc, agent: &Compte, marque: &str) -> Value {
    let chemin = format!("{DEMANDES}?q={marque}");
    let (statut, corps) = banc.appeler("GET", &chemin, agent, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["total"], 1, "{corps}");
    corps["items"][0].clone()
}

async fn decider(
    banc: &Banc,
    agent: &Compte,
    demande: &Value,
    geste: &str,
    corps: Value,
) -> (StatusCode, Value) {
    let id = demande["id"].as_str().expect("identifiant");
    let chemin = format!("{DEMANDES}/{id}/{geste}");
    let preuve = banc.confirmation(agent);
    let entetes = [("X-Step-Up-Token", preuve.as_str())];
    banc.appeler_avec("POST", &chemin, agent, Some(corps), &entetes)
        .await
}

fn refuse(reponse: &(StatusCode, Value), statut: StatusCode, code: &str) {
    assert_eq!(reponse.0, statut, "{}", reponse.1);
    assert_eq!(reponse.1["code"], code, "{}", reponse.1);
}

/// Écoles créées sous un nom qui porte ce mot.
async fn ecoles(banc: &Banc, marque: &str) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM tenants WHERE name LIKE $1")
        .bind(format!("%{marque}%"))
        .fetch_all(&banc.admin)
        .await
        .expect("écoles")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_demande_rend_une_reference_et_son_lien_de_suivi_ne_part_que_par_e_mail() {
    let banc = Banc::nouveau(Router::new()).await;
    let marque = marque();
    let reference = deposee(&banc, saisie(&marque)).await;
    let adresse = format!("{marque}@ecole.example");
    let jeton = jeton_recu(&banc, &adresse).await;
    assert_eq!(jeton.len(), 64);

    // L'adresse peut être celle d'un tiers : l'accusé ne reprend rien de la saisie.
    let messages = banc.emails.messages();
    assert_eq!(messages.len(), 1);
    let accuse = format!("{} {}", messages[0].sujet, messages[0].corps_texte);
    assert!(accuse.contains(&reference), "{accuse}");
    // Tiré au sort, le jeton pourrait contenir l'effectif.
    let accuse = accuse.replace(&jeton, "");
    for (champ, valeur) in saisie(&marque).as_object().expect("saisie") {
        let texte = valeur
            .as_str()
            .map_or_else(|| valeur.to_string(), str::to_string);
        if champ != "consent" {
            assert!(!accuse.contains(texte.trim()), "{champ} dans l'accusé");
        }
    }

    // Haché en base, jamais en clair ; textes sur une ligne, adresse normalisée.
    let (ligne, hache, email, telephone, niveaux): (String, bool, String, String, Vec<String>) =
        sqlx::query_as(
            "SELECT to_jsonb(d)::text, d.tracking_hash = $2, contact_email, contact_phone, levels
             FROM school_applications d WHERE reference = $1",
        )
        .bind(&reference)
        .bind(hash_token(&jeton))
        .fetch_one(&banc.admin)
        .await
        .expect("demande gardée");
    assert!(hache && !ligne.contains(&jeton));
    assert_eq!((email, telephone.as_str()), (adresse, "0812 345 678"));
    assert_eq!(niveaux, ["primaire", "secondaire"]);

    let (statut, corps) = suivre(&banc, &jeton).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["reference"], reference);
    assert_eq!(corps["status"], "received");
    assert!(corps["submitted_at"].is_string());
    for vide in ["decided_at", "reason", "erased_on"] {
        assert!(corps[vide].is_null(), "{vide}");
    }
    // Un lien transféré ne livre rien de la personne ni de l'école.
    assert!(!corps.to_string().contains(&marque), "{corps}");

    for inconnu in ["x", reference.as_str(), &"0".repeat(64)] {
        refuse(
            &suivre(&banc, inconnu).await,
            StatusCode::NOT_FOUND,
            "APPLICATION_NOT_FOUND",
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_invalide_nomme_chaque_champ_et_ne_garde_rien() {
    let banc = Banc::nouveau(Router::new()).await;
    let marque = marque();
    let fautes = [
        ("school_name", json!(" É ")),
        ("school_name", json!("x".repeat(201))),
        ("school_name", json!("Lac\u{0}Kivu")),
        ("school_name", json!("\u{200b}\u{202e}\u{feff}")),
        ("school_name", json!("?!...")),
        ("levels", json!([])),
        ("levels", json!(["primaire", "universitaire"])),
        ("province", json!("Katanga")),
        ("city", json!("")),
        ("address", json!("12")),
        ("student_estimate", json!(0)),
        ("student_estimate", json!(50_001)),
        ("contact_name", json!("\n")),
        ("contact_role", json!("x")),
        ("contact_email", json!("aline@")),
        ("contact_email", json!("ali\u{0}ne@ecole.example")),
        ("contact_email", json!("<aline@ecole.example>")),
        ("contact_phone", json!("")),
        ("contact_phone", json!("0812 345")),
        ("contact_phone", json!("appelez l'école")),
        ("message", json!("x".repeat(1_001))),
        ("message", json!("Lac\u{0}Kivu")),
        ("consent", json!(false)),
    ];
    for (champ, valeur) in fautes {
        let (statut, _, corps) = deposer(
            &banc,
            "203.0.113.20",
            avec(saisie(&marque), champ, valeur.clone()),
        )
        .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{champ} {valeur}");
        assert_eq!(corps["code"], "VALIDATION_ERROR");
        let details = corps["details"].as_array().expect("détails");
        assert_eq!(details.len(), 1, "{champ} {valeur} : {corps}");
        assert!(
            details[0]
                .as_str()
                .is_some_and(|detail| detail.starts_with(&format!("{champ} : "))),
            "{corps}"
        );
    }
    // Tous les défauts à la fois, et un champ absent se nomme aussi.
    let vide = json!({
        "school_name": "", "levels": [], "province": "", "city": "", "address": "",
        "student_estimate": 0, "contact_name": "", "contact_role": "", "contact_email": "",
        "contact_phone": "", "consent": false,
    });
    let (_, _, corps) = deposer(&banc, "203.0.113.20", vide).await;
    assert_eq!(
        corps["details"].as_array().expect("détails").len(),
        11,
        "{corps}"
    );
    let (statut, _, corps) = deposer(&banc, "203.0.113.20", json!({ "levels": [] })).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        corps["details"],
        json!(["school_name : valeur manquante ou invalide."])
    );

    assert_eq!(gardees(&banc, &marque).await, 0);
    assert!(banc.emails.messages().is_empty());
    // Une saisie refusée ne compte pas : la suivante, corrigée, passe. Le message est
    // facultatif.
    let mut sans_message = saisie(&marque);
    sans_message
        .as_object_mut()
        .expect("saisie")
        .remove("message");
    let (statut, _, _) = deposer(&banc, "203.0.113.20", sans_message).await;
    assert_eq!(statut, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_signe_invisible_ne_se_garde_pas() {
    let banc = Banc::nouveau(Router::new()).await;
    let marque = marque();
    let mut corps = saisie(&marque);
    // Ce signe retourne le sens de lecture ; un carnet d'adresses entoure ainsi ses numéros.
    corps["school_name"] = json!(format!("École\u{202e} du Lac {marque}\u{200b}"));
    corps["contact_phone"] = json!("\u{202d}+243 812 345 678\u{202c}");
    corps["message"] = json!("\u{feff}Agrément\u{2066} 114");
    let reference = deposee(&banc, corps).await;
    let gardes: (String, String, String) = sqlx::query_as(
        "SELECT school_name, contact_phone, message FROM school_applications WHERE reference = $1",
    )
    .bind(&reference)
    .fetch_one(&banc.admin)
    .await
    .expect("demande gardée");
    assert_eq!(gardes.0, format!("École du Lac {marque}"));
    assert_eq!(gardes.1, "+243 812 345 678");
    assert_eq!(gardes.2, "Agrément 114");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_reponse_ne_dit_ni_ecole_connue_ni_adresse_connue_ni_demande_ecartee() {
    let banc = Banc::nouveau(Router::new()).await;
    let marque = marque();
    sqlx::query("UPDATE tenants SET name = $2 WHERE id = $1")
        .bind(banc.tenant)
        .bind(format!("École du Lac {marque}"))
        .execute(&banc.admin)
        .await
        .expect("école déjà inscrite");

    let commune = format!("commune-{marque}@ecole.example");
    let sienne = |champ: &str, valeur: Value| avec(saisie(&marque), champ, valeur);
    let envois = [
        // Une école neuve, une école et un compte qui existent, puis quatre fois la même
        // adresse, et un robot.
        sienne("school_name", json!("Institut Nouveau")),
        saisie(&marque),
        sienne("contact_email", json!(banc.directeur.email)),
        sienne("contact_email", json!(commune)),
        sienne("contact_email", json!(commune)),
        sienne("contact_email", json!(commune)),
        sienne("contact_email", json!(commune)),
        avec(
            sienne(
                "contact_email",
                json!(format!("robot-{marque}@spam.example")),
            ),
            "website",
            json!("https://spam.example"),
        ),
    ];
    let mut references = std::collections::HashSet::new();
    for envoi in envois {
        let debut = Instant::now();
        references.insert(deposee(&banc, envoi).await);
        assert!(debut.elapsed() >= DELAI_REPONSE, "réponse trop rapide");
    }
    assert_eq!(references.len(), 8, "chacun reçoit sa référence");

    // Trois demandes par adresse et par jour ; la quatrième et celle du robot ne laissent
    // rien, et n'écrivent à personne.
    let compter = async |adresse: &str| -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM school_applications WHERE contact_email = $1")
            .bind(adresse)
            .fetch_one(&banc.admin)
            .await
            .expect("demandes")
    };
    assert_eq!(compter(&commune).await, 3);
    assert_eq!(compter(&format!("robot-{marque}@spam.example")).await, 0);
    assert_eq!(compter(&banc.directeur.email).await, 1);
    let recus = banc.emails.attendre(6).await;
    assert_eq!(recus.len(), 6);
    let vers = |adresse: &str| recus.iter().filter(|m| m.destinataire == adresse).count();
    assert_eq!(vers(&commune), 3);

    // Le lendemain, l'adresse peut écrire de nouveau.
    sqlx::query(
        "UPDATE school_applications SET created_at = created_at - interval '25 hours'
         WHERE contact_email = $1",
    )
    .bind(&commune)
    .execute(&banc.admin)
    .await
    .expect("un jour passe");
    deposee(&banc, sienne("contact_email", json!(commune))).await;
    assert_eq!(compter(&commune).await, 4);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_envoi_repete_apres_une_coupure_ne_garde_rien_de_plus() {
    let banc = Banc::nouveau(Router::new()).await;
    let marque = marque();
    let envoyer = async |cle: &str, corps: Value| -> String {
        let ip = ip_neuve();
        let entetes = [("X-Forwarded-For", ip.as_str()), ("Idempotency-Key", cle)];
        let (statut, _, octets) = banc
            .appeler_brut("POST", DEPOT, None, Some(corps), &entetes)
            .await;
        let corps: Value = serde_json::from_slice(&octets).expect("réponse JSON");
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps["reference"].as_str().expect("référence").to_string()
    };
    let cle = |rang: usize| format!("envoi-{rang}-{marque}");

    // La réponse s'est perdue : la même saisie repart avec la même clé.
    let premiere = envoyer(&cle(1), saisie(&marque)).await;
    assert_eq!(envoyer(&cle(1), saisie(&marque)).await, premiere);
    assert_eq!(gardees(&banc, &marque).await, 1);
    // Deux envois au même instant.
    let deux = cle(2);
    let (une, autre) = tokio::join!(
        envoyer(&deux, saisie(&marque)),
        envoyer(&deux, saisie(&marque)),
    );
    assert_eq!(une, autre);
    assert_ne!(une, premiere);
    assert_eq!(gardees(&banc, &marque).await, 2);

    // Au-delà de trois demandes par adresse, rien n'est gardé ; répété, l'envoi reçoit
    // quand même la même référence, pour ne pas le dire.
    envoyer(&cle(3), saisie(&marque)).await;
    let ecartee = envoyer(&cle(4), saisie(&marque)).await;
    assert_eq!(envoyer(&cle(4), saisie(&marque)).await, ecartee);
    assert_eq!(gardees(&banc, &marque).await, 3);
    // Un accusé par demande gardée, aucun pour les répétitions.
    assert_eq!(banc.emails.attendre(3).await.len(), 3);

    // La clé d'un autre visiteur n'ouvre rien : sa demande est la sienne.
    let ailleurs = avec(
        saisie(&marque),
        "contact_email",
        json!(format!("autre-{marque}@ecole.example")),
    );
    assert_ne!(envoyer(&cle(1), ailleurs).await, premiere);
    assert_eq!(gardees(&banc, &marque).await, 4);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_lien_de_suivi_se_redemande_par_la_reference_et_l_adresse() {
    let banc = Banc::nouveau(Router::new()).await;
    let marque = marque();
    let reference = deposee(&banc, saisie(&marque)).await;
    let adresse = format!("{marque}@ecole.example");
    let premier = jeton_recu(&banc, &adresse).await;

    // Toujours la même réponse, dans le même délai.
    let redemander = async |reference: &str, adresse: &str| {
        let debut = Instant::now();
        let (statut, _, corps) = demander_lien(
            &banc,
            &ip_neuve(),
            json!({ "reference": reference, "email": adresse }),
        )
        .await;
        assert_eq!(statut, StatusCode::ACCEPTED, "{corps}");
        assert!(debut.elapsed() >= DELAI_REPONSE, "réponse trop rapide");
        corps
    };
    let avancer = async || {
        sqlx::query(
            "UPDATE school_applications
             SET tracking_sent_at = tracking_sent_at - interval '2 minutes'
             WHERE reference = $1",
        )
        .bind(&reference)
        .execute(&banc.admin)
        .await
        .expect("deux minutes passent");
    };

    // Dans les deux minutes, rien ne part et le premier lien vaut toujours.
    let reponse = redemander(&reference, &adresse).await;
    assert_eq!(suivre(&banc, &premier).await.0, StatusCode::OK);
    avancer().await;
    // Une référence sans son adresse, ou l'inverse : même réponse, rien ne part.
    for (reference, adresse) in [
        (reference.as_str(), "un-autre@ecole.example"),
        ("K7QM-2XRT", adresse.as_str()),
    ] {
        assert_eq!(redemander(reference, adresse).await, reponse);
    }
    assert_eq!(suivre(&banc, &premier).await.0, StatusCode::OK);
    assert_eq!(banc.emails.messages().len(), 1);

    // La bonne paire, recopiée sans façon : le même lien repart, et le premier message vaut
    // toujours.
    let recopiee = reference.to_lowercase().replace('-', " ");
    let en_majuscules = format!(" {} ", adresse.to_uppercase());
    assert_eq!(redemander(&recopiee, &en_majuscules).await, reponse);
    let messages = banc.emails.attendre(2).await;
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].destinataire, adresse);
    assert!(messages[1].corps_texte.contains(&reference));
    assert!(messages[1].corps_texte.contains(&premier));
    let renvoi = format!("{} {}", messages[1].sujet, messages[1].corps_texte).replace(&premier, "");
    for saisi in ["École du Lac", "Bukavu", "Aline", "0812", "maternelle"] {
        assert!(!renvoi.contains(saisi), "{saisi} dans le renvoi");
    }
    let (statut, suivi) = suivre(&banc, &premier).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(suivi["reference"], reference);
    // La fiche ouverte par la plateforme reste à jour.
    let version: i64 =
        sqlx::query_scalar("SELECT version FROM school_applications WHERE reference = $1")
            .bind(&reference)
            .fetch_one(&banc.admin)
            .await
            .expect("version");
    assert_eq!(version, 1);

    // Trois renvois au plus : l'adresse peut être celle d'un tiers.
    for recus in [3, 4] {
        avancer().await;
        redemander(&reference, &adresse).await;
        assert_eq!(banc.emails.attendre(recus).await.len(), recus);
    }
    avancer().await;
    assert_eq!(redemander(&reference, &adresse).await, reponse);
    assert_eq!(suivre(&banc, &premier).await.0, StatusCode::OK);
    assert_eq!(banc.emails.messages().len(), 4);

    // Le secret du serveur a changé depuis : le lien renvoyé est celui qui vaut.
    sqlx::query(
        "UPDATE school_applications SET tracking_hash = repeat('0', 64), tracking_sends = 1
         WHERE reference = $1",
    )
    .bind(&reference)
    .execute(&banc.admin)
    .await
    .expect("ancien secret");
    assert_eq!(suivre(&banc, &premier).await.0, StatusCode::NOT_FOUND);
    avancer().await;
    redemander(&reference, &adresse).await;
    assert_eq!(banc.emails.attendre(5).await.len(), 5);
    let renouvele = jeton_recu(&banc, &adresse).await;
    assert_eq!(suivre(&banc, &renouvele).await.0, StatusCode::OK);
}

/// `POST /school-applications/resend`, depuis cette adresse IP.
async fn demander_lien(banc: &Banc, ip: &str, corps: Value) -> (StatusCode, HeaderMap, Value) {
    let chemin = format!("{DEPOT}/resend");
    let entetes = [("X-Forwarded-For", ip)];
    let (statut, recus, octets) = banc
        .appeler_brut("POST", &chemin, None, Some(corps), &entetes)
        .await;
    let corps = serde_json::from_slice(&octets).expect("réponse JSON");
    (statut, recus, corps)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn redemander_un_lien_se_controle_et_se_limite() {
    let banc = Banc::nouveau(Router::new()).await;
    let ip = "203.0.113.41";
    for email in ["aline@", "ali\u{0}ne@ecole.example"] {
        let faute = json!({ "reference": "K7QM", "email": email });
        let (statut, _, corps) = demander_lien(&banc, ip, faute).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        let details: Vec<&str> = corps["details"]
            .as_array()
            .expect("détails")
            .iter()
            .map(|detail| detail.as_str().expect("texte"))
            .collect();
        assert_eq!(details.len(), 2, "{corps}");
        assert!(details[0].starts_with("reference : "), "{corps}");
        assert!(details[1].starts_with("email : "), "{corps}");
    }

    let bonne = json!({ "reference": "K7QM-2XRT", "email": "personne@ecole.example" });
    for _ in 0..5 {
        let (statut, _, corps) = demander_lien(&banc, ip, bonne.clone()).await;
        assert_eq!(statut, StatusCode::ACCEPTED, "{corps}");
    }
    let (statut, entetes, corps) = demander_lien(&banc, ip, bonne).await;
    refuse(
        &(statut, corps),
        StatusCode::TOO_MANY_REQUESTS,
        "TOO_MANY_REQUESTS",
    );
    assert!(entetes.contains_key(header::RETRY_AFTER));
    assert!(banc.emails.messages().is_empty());
    // Redemander un lien n'empêche pas de déposer une demande.
    let (statut, _, _) = deposer(&banc, ip, saisie(&marque())).await;
    assert_eq!(statut, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_adresse_ip_depose_cinq_demandes_par_heure() {
    let banc = Banc::nouveau(Router::new()).await;
    let marque = marque();
    let numero = |rang: usize| {
        let adresse = format!("{marque}-{rang}@ecole.example");
        avec(saisie(&marque), "contact_email", json!(adresse))
    };
    let ip = "203.0.113.31";
    // Une faute de saisie ne prend pas une place.
    let faute = avec(numero(0), "consent", json!(false));
    assert_eq!(deposer(&banc, ip, faute).await.0, 422);
    for rang in 0..5 {
        let (statut, _, corps) = deposer(&banc, ip, numero(rang)).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
    }
    let (statut, entetes, corps) = deposer(&banc, ip, numero(5)).await;
    refuse(
        &(statut, corps),
        StatusCode::TOO_MANY_REQUESTS,
        "TOO_MANY_REQUESTS",
    );
    let attente: u64 = entetes[header::RETRY_AFTER]
        .to_str()
        .expect("en-tête")
        .parse()
        .expect("secondes");
    assert!((3_000..=3_600).contains(&attente), "{attente}");
    assert_eq!(gardees(&banc, &marque).await, 5);
    // Ailleurs, on dépose toujours.
    let (statut, _, _) = deposer(&banc, "203.0.113.32", numero(6)).await;
    assert_eq!(statut, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_plateforme_seule_lit_cherche_et_filtre_les_demandes() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let comptable = agent(&banc, "SUPER_COMPTABLE").await;
    let marque = marque();
    let reference = deposee(&banc, saisie(&marque)).await;
    let demande = trouver(&banc, &admin, &marque).await;
    let fiche = format!("{DEMANDES}/{}", demande["id"].as_str().expect("id"));

    // Ni sans session, ni avec tous les droits d'une école, ni avec un autre rôle de la
    // plateforme ; et la base le refuse aussi.
    for chemin in [DEMANDES, &fiche] {
        let (statut, _, _) = banc.appeler_brut("GET", chemin, None, None, &[]).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED);
        for compte in [&banc.directeur, &comptable] {
            refuse(
                &banc.appeler("GET", chemin, compte, None).await,
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
            );
        }
    }
    let lues: i64 = sqlx::query_scalar("SELECT count(*) FROM saas_demandes($1)")
        .bind(banc.directeur.user_id)
        .fetch_one(banc.etat.pool())
        .await
        .expect("fonction");
    assert_eq!(lues, 0);
    let directe = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM school_applications")
        .fetch_one(banc.etat.pool())
        .await
        .expect_err("app_rw n'a aucun privilège sur la table");
    assert_eq!(
        directe
            .as_database_error()
            .and_then(|e| e.code())
            .as_deref(),
        Some("42501")
    );
    // Décider demande un droit de plus que lire.
    let trancher: Vec<String> =
        sqlx::query_scalar("SELECT permission_code FROM iam_permissions_globales_utilisateur($1)")
            .bind(comptable.user_id)
            .fetch_all(banc.etat.pool())
            .await
            .expect("droits");
    assert!(!trancher.contains(&"saas.tenant.approve".to_string()));
    let motif = json!({ "version": 1, "reason": "Dossier incomplet" });
    for geste in ["refuse", "hold"] {
        refuse(
            &decider(&banc, &comptable, &demande, geste, motif.clone()).await,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
        );
    }
    let acceptation = json!({ "version": 1, "domain": format!("{marque}.cd") });
    refuse(
        &decider(&banc, &comptable, &demande, "accept", acceptation).await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );

    let (statut, corps) = banc.appeler("GET", &fiche, &admin, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps, demande);
    assert_eq!(corps["reference"], reference);
    assert_eq!(corps["school_name"], format!("École du Lac {marque}"));
    assert_eq!(corps["levels"], json!(["primaire", "secondaire"]));
    assert_eq!(corps["student_estimate"], 420);
    assert_eq!(corps["contact_name"], "Aline Mapendo Furaha");
    assert_eq!(corps["message"], "Nous ouvrons une maternelle en mai.");
    assert_eq!(corps["exchanges"], json!([]));
    assert_eq!(corps["status"], "received");
    assert_eq!(corps["version"], 1);
    assert_eq!(corps["possible_duplicates"], json!([]));
    assert!(!corps.to_string().contains("tracking"));
    let absente = format!("{DEMANDES}/{}", Uuid::now_v7());
    refuse(
        &banc.appeler("GET", &absente, &admin, None).await,
        StatusCode::NOT_FOUND,
        "APPLICATION_NOT_FOUND",
    );

    // La recherche ignore casse et accents, et lit aussi la référence.
    for q in [
        format!("ecole%20LAC%20{marque}"),
        format!("bukavu%20{marque}"),
        reference.clone(),
    ] {
        assert_eq!(trouver(&banc, &admin, &q).await["reference"], reference);
    }
    let total = async |filtre: &str| {
        let chemin = format!("{DEMANDES}?q={marque}&{filtre}");
        let (statut, corps) = banc.appeler("GET", &chemin, &admin, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["total"].as_i64().expect("total")
    };
    assert_eq!(total("status=received").await, 1);
    assert_eq!(total("status=refused").await, 0);
    refuse(
        &banc
            .appeler("GET", &format!("{DEMANDES}?status=perdue"), &admin, None)
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_demandes_a_traiter_viennent_d_abord_page_par_page() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let marque = marque();
    sqlx::query(
        "INSERT INTO school_applications
             (id, reference, tracking_hash, school_name, levels, province, city, address,
              student_estimate, contact_name, contact_role, contact_email, contact_phone,
              status, decision_reason, decided_by, decided_at, created_at)
         SELECT gen_random_uuid(),
                upper(translate(substr(m, 1, 4) || '-' || substr(m, 5, 4), '01', 'xy')),
                encode(sha256(convert_to(m, 'UTF8')), 'hex'), 'École ' || n || ' ' || $1,
                ARRAY['primaire'], 'Kinshasa', 'Kinshasa', '1, avenue du Port', 100, 'Jean Ilunga',
                'Promoteur', $1 || n || '@ecole.example', '0812345678',
                CASE WHEN n <= 27 THEN 'received' ELSE 'refused' END,
                CASE WHEN n > 27 THEN 'Hors du pays' END, CASE WHEN n > 27 THEN $2 END,
                CASE WHEN n > 27 THEN now() END, now() - make_interval(hours => 100 - n)
         FROM generate_series(1, 30) n, LATERAL md5(gen_random_uuid()::text || n) m",
    )
    .bind(&marque)
    .bind(admin.user_id)
    .execute(&banc.admin)
    .await
    .expect("demandes");
    let lire = async |page: &str| {
        let chemin = format!("{DEMANDES}?q={marque}&{page}");
        let (statut, corps) = banc.appeler("GET", &chemin, &admin, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        assert_eq!(corps["total"], 30);
        let noms: Vec<String> = corps["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|demande| demande["school_name"].as_str().expect("nom").to_string())
            .collect();
        (corps["page_size"].clone(), noms)
    };
    let attendus: Vec<String> = (1..=27)
        .rev()
        .chain((28..=30).rev())
        .map(|n| format!("École {n} {marque}"))
        .collect();
    let (taille, premiere) = lire("page=1").await;
    let (_, seconde) = lire("page=2").await;
    assert_eq!(taille, 25);
    assert_eq!([premiere, seconde].concat(), attendus);
    assert_eq!(lire("page=3").await.1, Vec::<String>::new());
    assert_eq!(lire("page_size=500").await, (json!(100), attendus));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_demandes_se_trient_par_leurs_colonnes() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let marque = marque();
    // Déposées dans cet ordre ; la troisième est en attente.
    for (nom, ville, effectif) in [
        ("Lycée Umoja", "Kalemie", 300),
        ("École Amani", "Bukavu", 900),
        ("institut Zawadi", "goma", 40),
    ] {
        let mut corps = avec(saisie(&marque), "city", json!(ville));
        corps["school_name"] = json!(format!("{nom} {marque}"));
        corps["student_estimate"] = json!(effectif);
        corps["contact_email"] = json!(format!("{effectif}-{marque}@ecole.example"));
        deposee(&banc, corps).await;
    }
    let derniere = trouver(&banc, &admin, &format!("zawadi%20{marque}")).await;
    let motif = json!({ "version": 1, "reason": "Agrément manquant" });
    let (statut, corps) = decider(&banc, &admin, &derniere, "hold", motif).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    let ordre = async |tri: &str| -> Vec<i64> {
        let chemin = format!("{DEMANDES}?q={marque}&sort={tri}");
        let (statut, corps) = banc.appeler("GET", &chemin, &admin, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        let lignes = corps["items"].as_array().expect("items");
        assert!(lignes.iter().all(|ligne| ligne.get("school_key").is_none()));
        lignes
            .iter()
            .map(|ligne| ligne["student_estimate"].as_i64().expect("effectif"))
            .collect()
    };
    for (tri, attendu) in [
        // Ni la casse ni l'accent d'« École » ne changent l'ordre.
        ("school_name", [900, 40, 300]),
        ("city", [900, 40, 300]),
        ("student_estimate", [40, 300, 900]),
        ("submitted_at", [300, 900, 40]),
    ] {
        assert_eq!(ordre(tri).await, attendu, "{tri}");
        let inverse: Vec<i64> = attendu.into_iter().rev().collect();
        assert_eq!(ordre(&format!("-{tri}")).await, inverse, "-{tri}");
    }
    // `on_hold` avant `received` ; à statut égal, la plus récente d'abord.
    assert_eq!(ordre("status").await, [40, 900, 300]);
    assert_eq!(ordre("-status").await, [900, 300, 40]);
    // Sans tri, ou avec un tri inconnu : celles à traiter d'abord.
    for tri in ["", "contact_phone"] {
        assert_eq!(ordre(tri).await, [900, 300, 40], "{tri}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn accepter_cree_l_ecole_et_invite_son_responsable_en_une_fois() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let marque = marque();
    let reference = deposee(&banc, saisie(&marque)).await;
    let adresse = format!("{marque}@ecole.example");
    let jeton = jeton_recu(&banc, &adresse).await;
    let demande = trouver(&banc, &admin, &marque).await;
    let id = demande["id"].as_str().expect("id").to_string();
    let domaine = format!("{marque}.cd");
    let occupe = format!("pris-{marque}.cd");
    let code_occupe: String =
        sqlx::query_scalar("UPDATE tenants SET domain = $2 WHERE id = $1 RETURNING code")
            .bind(banc.tenant)
            .bind(&occupe)
            .fetch_one(&banc.admin)
            .await
            .expect("domaine déjà pris");

    // Une saisie fausse se corrige avant de confirmer son identité.
    let chemin = format!("{DEMANDES}/{id}/accept");
    let sans_preuve = async |corps: Value| banc.appeler("POST", &chemin, &admin, Some(corps)).await;
    for (corps, champ) in [
        (json!({ "version": 1, "domain": "ecole du lac" }), "domain"),
        (
            json!({ "version": 1, "domain": domaine, "code": "École" }),
            "code",
        ),
    ] {
        let reponse = sans_preuve(corps).await;
        refuse(
            &reponse,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        );
        assert!(
            reponse.1["details"][0]
                .as_str()
                .is_some_and(|detail| detail.starts_with(champ))
        );
    }
    let bonne = json!({ "version": 1, "domain": domaine });
    refuse(
        &sans_preuve(bonne.clone()).await,
        StatusCode::UNAUTHORIZED,
        "STEP_UP_REQUIRED",
    );
    // Un domaine ou un code déjà pris : rien n'est créé, la demande reste à traiter.
    for (corps, code) in [
        (
            json!({ "version": 1, "domain": occupe }),
            "DOMAIN_ALREADY_USED",
        ),
        (
            json!({ "version": 1, "domain": domaine, "code": code_occupe }),
            "CODE_ALREADY_USED",
        ),
        (
            json!({ "version": 7, "domain": domaine }),
            "VERSION_CONFLICT",
        ),
    ] {
        refuse(
            &decider(&banc, &admin, &demande, "accept", corps).await,
            StatusCode::CONFLICT,
            code,
        );
    }
    assert_eq!(trouver(&banc, &admin, &marque).await, demande);
    assert!(ecoles(&banc, &marque).await.is_empty());
    assert_eq!(banc.emails.messages().len(), 1);

    let (statut, corps) = decider(&banc, &admin, &demande, "accept", bonne.clone()).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let ecole: Uuid = corps["tenant"]["id"]
        .as_str()
        .expect("école")
        .parse()
        .expect("uuid");
    assert_eq!(ecoles(&banc, &marque).await, [ecole]);
    assert_eq!(corps["tenant"]["status"], "configuration");
    assert_eq!(corps["tenant"]["establishment_type"], "mixte");
    assert_eq!(corps["tenant"]["country"], "CD");
    assert_eq!(corps["tenant"]["domain"], domaine);
    assert_eq!(corps["invitation"]["email"], adresse);
    assert_eq!(corps["invitation_email_sent"], true);
    assert_eq!(corps["email_sent"], true);
    assert_eq!(corps["application"]["status"], "accepted");
    assert_eq!(corps["application"]["tenant_id"], ecole.to_string());
    assert_eq!(corps["application"]["decided_by"]["label"], admin.email);
    // L'école qu'elle vient de créer n'est pas son doublon.
    assert_eq!(corps["application"]["possible_duplicates"], json!([]));

    // La même création qu'à la main : invitation du premier administrateur, et les trois
    // gestes au journal de la nouvelle école.
    let (role, premier): (String, bool) = sqlx::query_as(
        "SELECT role_code, is_initial_admin FROM tenant_invitations
         WHERE tenant_id = $1 AND email = $2 AND status = 'pending'",
    )
    .bind(ecole)
    .bind(&adresse)
    .fetch_one(&banc.admin)
    .await
    .expect("invitation");
    assert_eq!((role.as_str(), premier), ("PROMOTEUR", true));
    let traces: Vec<(String, Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT action, actor_user_id, metadata FROM audit_events WHERE tenant_id = $1
         ORDER BY action",
    )
    .bind(ecole)
    .fetch_all(&banc.admin)
    .await
    .expect("journal");
    let actions: Vec<&str> = traces.iter().map(|(action, ..)| action.as_str()).collect();
    assert_eq!(
        actions,
        [
            "iam.invitation_created",
            "tenant.application_accepted",
            "tenant.provisioned"
        ]
    );
    assert!(traces.iter().all(|(_, qui, _)| *qui == Some(admin.user_id)));
    assert_eq!(traces[1].2, json!({ "reference": reference }));

    let messages = banc.emails.messages();
    assert_eq!(messages.len(), 3);
    assert!(messages.iter().all(|m| m.destinataire == adresse));
    assert!(messages[1].corps_texte.contains("est acceptée"));
    assert!(messages[1].corps_texte.contains(&reference));
    assert!(messages[2].corps_texte.contains("/activation?token="));
    let (_, suivi) = suivre(&banc, &jeton).await;
    assert_eq!(suivi["status"], "accepted");
    assert!(suivi["erased_on"].is_string());

    // Tranchée, elle ne change plus.
    for (geste, corps) in [
        ("accept", json!({ "version": 2, "domain": domaine })),
        ("refuse", json!({ "version": 2, "reason": "Trop tard" })),
        ("hold", json!({ "version": 2, "reason": "Trop tard" })),
    ] {
        refuse(
            &decider(&banc, &admin, &demande, geste, corps).await,
            StatusCode::CONFLICT,
            "APPLICATION_ALREADY_DECIDED",
        );
    }
    assert_eq!(ecoles(&banc, &marque).await, [ecole]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_code_choisi_est_celui_de_l_ecole() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let marque = marque();
    let seul = avec(saisie(&marque), "levels", json!(["maternelle"]));
    deposee(&banc, seul).await;
    let demande = trouver(&banc, &admin, &marque).await;
    let corps = json!({
        "version": 1, "domain": format!("{marque}.cd"), "code": format!(" Lac-{marque} "),
    });
    let (statut, corps) = decider(&banc, &admin, &demande, "accept", corps).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["tenant"]["code"], format!("lac-{marque}"));
    assert_eq!(corps["tenant"]["establishment_type"], "maternelle");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_service_d_e_mail_la_decision_est_prise_et_dit_que_rien_n_est_parti() {
    let mut banc = Banc::nouveau(Router::new()).await;
    banc.etat.mailer = Arc::new(TransportJournal);
    banc.app = crate::composer(banc.etat.clone(), Router::new());
    let admin = agent(&banc, "SUPER_ADMIN").await;
    for (geste, statut) in [
        ("accept", "accepted"),
        ("refuse", "refused"),
        ("hold", "on_hold"),
    ] {
        let marque = marque();
        deposee(&banc, saisie(&marque)).await;
        let demande = trouver(&banc, &admin, &marque).await;
        let corps = json!({
            "version": 1, "reason": "Agrément manquant", "domain": format!("{marque}.cd"),
        });
        let (code, corps) = decider(&banc, &admin, &demande, geste, corps).await;
        assert!(code.is_success(), "{geste} : {corps}");
        assert_eq!(corps["email_sent"], false, "{geste}");
        assert_eq!(corps["application"]["status"], statut);
        if geste == "accept" {
            assert_eq!(corps["invitation_email_sent"], false);
            assert_eq!(ecoles(&banc, &marque).await.len(), 1);
        }
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn refuser_ou_mettre_en_attente_se_motive_se_confirme_et_se_dit() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let marque = marque();
    let reference = deposee(&banc, saisie(&marque)).await;
    let adresse = format!("{marque}@ecole.example");
    let jeton = jeton_recu(&banc, &adresse).await;
    let demande = trouver(&banc, &admin, &marque).await;
    let id = demande["id"].as_str().expect("id").to_string();

    for geste in ["refuse", "hold"] {
        let chemin = format!("{DEMANDES}/{id}/{geste}");
        for motif in ["", " non ", &"x".repeat(501)] {
            let corps = json!({ "version": 1, "reason": motif });
            refuse(
                &banc.appeler("POST", &chemin, &admin, Some(corps)).await,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
            );
        }
        let corps = json!({ "version": 1, "reason": "Agrément manquant" });
        refuse(
            &banc.appeler("POST", &chemin, &admin, Some(corps)).await,
            StatusCode::UNAUTHORIZED,
            "STEP_UP_REQUIRED",
        );
    }
    assert_eq!(trouver(&banc, &admin, &marque).await, demande);

    let mut version = 1;
    for (geste, statut, motif, action) in [
        (
            "hold",
            "on_hold",
            "Envoyez le numéro d'agrément",
            "tenant.application_held",
        ),
        (
            "refuse",
            "refused",
            "Agrément introuvable",
            "tenant.application_refused",
        ),
    ] {
        let deja = banc.emails.messages().len();
        let corps = json!({ "version": version, "reason": format!(" {motif} ") });
        let (code, corps) = decider(&banc, &admin, &demande, geste, corps).await;
        assert_eq!(code, StatusCode::OK, "{corps}");
        assert_eq!(corps["email_sent"], true);
        version += 1;
        let tranchee = &corps["application"];
        assert_eq!(tranchee["status"], statut);
        assert_eq!(tranchee["decision_reason"], motif);
        assert_eq!(tranchee["version"], version);
        assert_eq!(*tranchee, trouver(&banc, &admin, &marque).await);

        let messages = banc.emails.messages();
        assert_eq!(messages.len(), deja + 1);
        assert_eq!(messages[deja].destinataire, adresse);
        for attendu in [reference.as_str(), motif, "90 jours"] {
            assert!(messages[deja].corps_texte.contains(attendu), "{attendu}");
        }
        // Une mise en attente se répond depuis son message ; un refus ne se discute pas là.
        assert_eq!(
            messages[deja].corps_texte.contains(&jeton),
            statut == "on_hold"
        );
        let (_, suivi) = suivre(&banc, &jeton).await;
        assert_eq!(suivi["status"], statut);
        assert_eq!(suivi["reason"], motif);
        assert!(suivi["erased_on"].is_string(), "{statut}");

        // Au journal de l'établissement par lequel passe la session : la référence et le
        // motif, rien de la personne ni de son école.
        let trace: (Option<Uuid>, Option<Uuid>, Value) = sqlx::query_as(
            "SELECT actor_user_id, resource_id, metadata FROM audit_events
             WHERE tenant_id = $1 AND action = $2",
        )
        .bind(banc.tenant)
        .bind(action)
        .fetch_one(&banc.admin)
        .await
        .expect("une trace");
        assert_eq!(trace.0, Some(admin.user_id));
        assert_eq!(trace.1.map(|id| id.to_string()), Some(id.clone()));
        assert_eq!(trace.2, json!({ "reference": reference, "reason": motif }));
    }
    refuse(
        &decider(
            &banc,
            &admin,
            &demande,
            "accept",
            json!({ "version": version, "domain": format!("{marque}.cd") }),
        )
        .await,
        StatusCode::CONFLICT,
        "APPLICATION_ALREADY_DECIDED",
    );
    assert!(ecoles(&banc, &marque).await.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn repondre_a_une_mise_en_attente_remet_la_demande_a_traiter() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let marque = marque();
    deposee(&banc, saisie(&marque)).await;
    let adresse = format!("{marque}@ecole.example");
    let jeton = jeton_recu(&banc, &adresse).await;
    let repondre = async |jeton: &str, message: &str| -> (StatusCode, Value) {
        let chemin = format!("{DEPOT}/{jeton}/reply");
        let corps = json!({ "message": message });
        let (statut, _, octets) = banc
            .appeler_brut("POST", &chemin, None, Some(corps), &[])
            .await;
        (
            statut,
            serde_json::from_slice(&octets).expect("réponse JSON"),
        )
    };
    // Personne n'a rien demandé, ou le lien ne désigne rien.
    refuse(
        &repondre(&jeton, "Bonjour").await,
        StatusCode::CONFLICT,
        "APPLICATION_NOT_ON_HOLD",
    );
    for inconnu in ["x", &"0".repeat(64)] {
        refuse(
            &repondre(inconnu, "Bonjour").await,
            StatusCode::NOT_FOUND,
            "APPLICATION_NOT_FOUND",
        );
    }

    let echanges = [
        (
            "Quel est votre numéro d'agrément ?",
            "Agrément 114,\nde mai 2019.",
        ),
        ("Et votre commune ?", "Ibanda"),
    ];
    for (question, reponse) in echanges {
        let demande = trouver(&banc, &admin, &marque).await;
        let motif = json!({ "version": demande["version"], "reason": question });
        let (statut, corps) = decider(&banc, &admin, &demande, "hold", motif).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        // Le message de mise en attente porte le lien où répondre.
        assert_eq!(jeton_recu(&banc, &adresse).await, jeton);
        for defaut in ["  ", &"x".repeat(1_001)] {
            let reponse = repondre(&jeton, defaut).await;
            refuse(
                &reponse,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
            );
        }
        let (statut, suivi) = repondre(&jeton, &format!(" {reponse} ")).await;
        assert_eq!(statut, StatusCode::OK, "{suivi}");
        assert_eq!(suivi["status"], "received");
        // Répondre garde la demande : elle ne s'efface plus tant qu'elle est à traiter.
        for vide in ["reason", "decided_at", "erased_on"] {
            assert!(suivi[vide].is_null(), "{vide}");
        }
        // Envoyée deux fois après une coupure, elle n'est gardée qu'une fois.
        refuse(
            &repondre(&jeton, reponse).await,
            StatusCode::CONFLICT,
            "APPLICATION_NOT_ON_HOLD",
        );
    }

    let demande = trouver(&banc, &admin, &marque).await;
    assert_eq!(demande["status"], "received");
    for vide in ["decided_by", "decided_at", "decision_reason"] {
        assert!(demande[vide].is_null(), "{vide}");
    }
    let gardes = demande["exchanges"].as_array().expect("échanges");
    assert_eq!(gardes.len(), 2);
    for (garde, (question, reponse)) in gardes.iter().zip(echanges) {
        assert_eq!(garde["question"], question);
        assert_eq!(garde["answer"], reponse);
        assert!(garde["answered_at"].is_string());
    }
    // Une décision préparée avant de lire la réponse ne passe pas.
    let refus = json!({ "version": 4, "reason": "Sans réponse de votre part" });
    refuse(
        &decider(&banc, &admin, &demande, "refuse", refus).await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );
    let refus = json!({ "version": 5, "reason": "Agrément introuvable" });
    let (statut, corps) = decider(&banc, &admin, &demande, "refuse", refus).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    refuse(
        &repondre(&jeton, "Le voici").await,
        StatusCode::CONFLICT,
        "APPLICATION_NOT_ON_HOLD",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn de_deux_decisions_simultanees_une_seule_passe() {
    let banc = Banc::nouveau(Router::new()).await;
    let (une, autre) = (
        agent(&banc, "SUPER_ADMIN").await,
        agent(&banc, "SUPER_ADMIN").await,
    );
    for (rang, gestes) in [
        ["accept", "accept"],
        ["accept", "refuse"],
        ["refuse", "hold"],
        ["hold", "hold"],
    ]
    .into_iter()
    .enumerate()
    {
        let marque = marque();
        deposee(&banc, saisie(&marque)).await;
        let demande = trouver(&banc, &une, &marque).await;
        let corps = |qui: &str| {
            json!({
                "version": 1, "reason": "Décision prise en même temps",
                "domain": format!("{qui}-{marque}.cd"),
            })
        };
        let (a, b) = tokio::join!(
            decider(&banc, &une, &demande, gestes[0], corps("a")),
            decider(&banc, &autre, &demande, gestes[1], corps("b")),
        );
        let (passees, refusees): (Vec<_>, Vec<_>) = [a, b]
            .into_iter()
            .partition(|(statut, _)| statut.is_success());
        assert_eq!(passees.len(), 1, "cas {rang} : {passees:?} {refusees:?}");
        assert_eq!(refusees[0].0, StatusCode::CONFLICT, "{}", refusees[0].1);
        assert!(
            ["APPLICATION_ALREADY_DECIDED", "VERSION_CONFLICT"]
                .contains(&refusees[0].1["code"].as_str().expect("code")),
            "{}",
            refusees[0].1
        );
        let finale = trouver(&banc, &une, &marque).await;
        assert_eq!(finale["version"], 2);
        let creees = ecoles(&banc, &marque).await.len();
        assert_eq!(creees, usize::from(finale["status"] == "accepted"));
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_doublon_probable_est_signale_sans_dire_qui_a_un_compte() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    let marque = marque();
    let commune = format!("commune-{marque}@ecole.example");
    let deposer = async |nom: String, adresse: &str| {
        let corps = avec(saisie(&marque), "school_name", json!(nom));
        deposee(&banc, avec(corps, "contact_email", json!(adresse))).await
    };
    let premiere = deposer(format!("Institut Éclat-{marque}"), &commune).await;
    let meme_nom = deposer(
        format!("INSTITUT  eclat {marque}."),
        &format!("b-{marque}@ecole.example"),
    )
    .await;
    let meme_adresse = deposer(format!("Collège Uhuru {marque}"), &commune).await;
    // L'adresse d'un membre d'école : la plateforme n'a pas à savoir qu'il a un compte.
    let membre = deposer(format!("Lycée Umoja {marque}"), &banc.directeur.email).await;
    sqlx::query("UPDATE tenants SET name = $2 WHERE id = $1")
        .bind(banc.tenant)
        .bind(format!("institut éclat {marque}"))
        .execute(&banc.admin)
        .await
        .expect("école déjà inscrite");

    let doublons = async |reference: &str| -> Vec<(String, String, bool, bool)> {
        let demande = trouver(&banc, &admin, reference).await;
        let mut lus: Vec<_> = demande["possible_duplicates"]
            .as_array()
            .expect("doublons")
            .iter()
            .map(|doublon| {
                (
                    doublon["kind"].as_str().expect("genre").to_string(),
                    doublon["name"].as_str().expect("nom").to_string(),
                    doublon["same_name"].as_bool().expect("nom"),
                    doublon["same_email"].as_bool().expect("adresse"),
                )
            })
            .collect();
        lus.sort();
        lus
    };
    let ligne = |genre: &str, nom: String, par_nom, par_adresse| {
        (genre.to_string(), nom, par_nom, par_adresse)
    };
    assert_eq!(
        doublons(&premiere).await,
        [
            ligne(
                "application",
                format!("Collège Uhuru {marque}"),
                false,
                true
            ),
            ligne(
                "application",
                format!("INSTITUT eclat {marque}."),
                true,
                false
            ),
            ligne("school", format!("institut éclat {marque}"), true, false),
        ]
    );
    assert!(doublons(&membre).await.is_empty());

    // Acceptée, la demande d'une adresse rend visible l'école qu'elle a ouverte.
    let demande = trouver(&banc, &admin, &meme_adresse).await;
    let corps = json!({ "version": 1, "domain": format!("{marque}.cd") });
    let (statut, corps) = decider(&banc, &admin, &demande, "accept", corps).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert!(doublons(&premiere).await.contains(&ligne(
        "school",
        format!("Collège Uhuru {marque}"),
        false,
        true
    )));
    assert_eq!(doublons(&meme_nom).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_demande_s_efface_quatre_vingt_dix_jours_apres_la_reponse() {
    let banc = Banc::nouveau(Router::new()).await;
    let admin = agent(&banc, "SUPER_ADMIN").await;
    // Celle que personne n'a encore traitée attend, même vieille.
    let oubliee = deposee(&banc, saisie(&marque())).await;
    sqlx::query(
        "UPDATE school_applications SET created_at = now() - interval '400 days'
         WHERE reference = $1",
    )
    .bind(&oubliee)
    .execute(&banc.admin)
    .await
    .expect("vieille demande");
    let mut restantes = vec![(oubliee, marque(), "received", true)];
    for (geste, jours, gardee) in [
        ("refuse", 91, false),
        ("refuse", 89, true),
        ("accept", 91, false),
        // Mise en attente, puis restée sans réponse.
        ("hold", 91, false),
        ("hold", 89, true),
    ] {
        let marque = marque();
        let reference = deposee(&banc, saisie(&marque)).await;
        let demande = trouver(&banc, &admin, &marque).await;
        let corps = json!({
            "version": 1, "reason": "Hors du pays", "domain": format!("{marque}.cd"),
        });
        let (statut, corps) = decider(&banc, &admin, &demande, geste, corps).await;
        assert!(statut.is_success(), "{corps}");
        sqlx::query(
            "UPDATE school_applications SET decided_at = decided_at - make_interval(days => $2)
             WHERE reference = $1",
        )
        .bind(&reference)
        .bind(jours)
        .execute(&banc.admin)
        .await
        .expect("le temps passe");
        restantes.push((reference, marque, geste, gardee));
    }
    let effacees = crate::demandes::effacer_echues(banc.etat.pool())
        .await
        .expect("effacement");
    assert!(effacees >= 3, "{effacees}");
    for (reference, marque, geste, gardee) in restantes {
        let presente: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM school_applications WHERE reference = $1)",
        )
        .bind(&reference)
        .fetch_one(&banc.admin)
        .await
        .expect("demande");
        assert_eq!(presente, gardee, "{geste} {reference}");
        // L'école née d'une acceptation reste, avec sa trace.
        assert_eq!(
            ecoles(&banc, &marque).await.len(),
            usize::from(geste == "accept")
        );
    }
}
