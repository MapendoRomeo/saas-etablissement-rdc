//! `/metrics` de l'application servie (US-25-05) : elle relève l'état de la base sans
//! qu'on le lui demande, compte les saisies hors ligne, et ne désigne ni une école, ni
//! une personne, ni un élève.

mod commun;

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::types::Uuid;

use commun::banc;

/// `(nom, valeur)` de chaque étiquette exposée.
fn etiquettes(texte: &str) -> Vec<(&str, &str)> {
    let series = texte.lines().filter(|ligne| !ligne.starts_with('#'));
    series
        .filter_map(|ligne| Some(ligne.split_once('{')?.1.rsplit_once('}')?.0))
        .flat_map(|toutes| toutes.split("\",").filter_map(|une| une.split_once("=\"")))
        .map(|(nom, valeur)| (nom, valeur.trim_end_matches('"')))
        .collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_application_servie_releve_d_elle_meme_l_etat_de_la_base() {
    let banc = banc().await;
    let debut = Instant::now();
    loop {
        let (statut, _, octets) = banc.appeler_brut("GET", "/metrics", None, None, &[]).await;
        assert_eq!(statut, StatusCode::OK);
        let texte = String::from_utf8(octets).expect("UTF-8");
        if texte.contains("\ndb_up 1\n") {
            for mesure in [
                "outbox_oldest_due_age_seconds",
                "worker_heartbeat_age_seconds",
            ] {
                assert!(texte.contains(mesure), "{mesure}");
            }
            return;
        }
        assert!(debut.elapsed() < Duration::from_secs(30), "{texte}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Une invitation ne passe pas par la file : seul ce compteur dit si elle est partie.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_application_servie_compte_les_e_mails_de_compte() {
    let banc = banc().await;
    let invitation = json!({ "email": "invite@example.rdc", "role_code": "ENSEIGNANT" });
    let (statut, corps) = banc
        .appeler(
            "POST",
            "/api/v1/invitations",
            &banc.directeur,
            Some(invitation),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(banc.emails.messages().len(), 1);
    let (_, _, octets) = banc.appeler_brut("GET", "/metrics", None, None, &[]).await;
    let texte = String::from_utf8(octets).expect("UTF-8");
    assert!(
        texte.contains("account_emails_total{result=\"sent\"} 1\n"),
        "{texte}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_mesures_comptent_les_saisies_hors_ligne_et_ne_designent_personne() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let eleve = &ecole.eleves_a[0];
    let compteur = |texte: &str, serie: &str| -> u64 {
        let ligne = texte.lines().find_map(|ligne| ligne.strip_prefix(serie));
        ligne.expect(serie).trim().parse().expect("nombre")
    };
    let lire = async || -> String {
        let (statut, _, octets) = banc.appeler_brut("GET", "/metrics", None, None, &[]).await;
        assert_eq!(statut, StatusCode::OK);
        String::from_utf8(octets).expect("UTF-8")
    };
    let refusees = "sync_mutations_total{type=\"attendance.record\",result=\"rejected\"}";
    let inconnues = "sync_mutations_total{type=\"other\",result=\"rejected\"}";
    let avant = lire().await;
    assert_eq!(compteur(&avant, refusees), 0, "exposée avant tout envoi");

    // Une présence illisible, puis un type inventé qui porte une adresse.
    let saisie = |type_mutation: &str| {
        json!({
            "client_mutation_id": Uuid::now_v7(), "type": type_mutation, "base_version": null,
            "recorded_at": "2026-10-05T08:00:00Z", "payload": { "student_id": eleve.id },
        })
    };
    let lot = json!({ "mutations": [saisie("attendance.record"), saisie("parent@example.rdc")] });
    let (statut, corps) = banc
        .appeler("POST", "/api/v1/sync/push", &ecole.enseignant, Some(lot))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let statuts: Vec<&Value> = corps["results"]
        .as_array()
        .expect("résultats")
        .iter()
        .map(|resultat| &resultat["status"])
        .collect();
    assert_eq!(statuts, ["rejected", "rejected"]);

    // Adresses qui portent un identifiant, un nom ou une méthode inventée.
    for (methode, chemin) in [
        ("GET", format!("/api/v1/students/{}", eleve.id)),
        ("GET", format!("/api/v1/users/{}", banc.directeur.user_id)),
        ("GET", format!("/{}", banc.directeur.email)),
        ("MUKENDI", "/api/v1/students?q=Mukendi".to_string()),
    ] {
        banc.appeler_brut(methode, &chemin, Some(&banc.directeur), None, &[])
            .await;
    }

    let texte = lire().await;
    assert_eq!(compteur(&texte, refusees), 1);
    assert_eq!(compteur(&texte, inconnues), 1);
    assert!(texte.contains("method=\"OTHER\""), "méthode ramenée");

    let connues = [
        "method",
        "route",
        "status",
        "le",
        "dimension",
        "classe",
        "type",
        "result",
        "state",
        "event_type",
    ];
    for (nom, valeur) in etiquettes(&texte) {
        assert!(connues.contains(&nom), "étiquette inconnue : {nom}");
        assert!(
            !valeur.contains('@')
                && valeur.split(['/', '-', '.', '_']).all(|mot| {
                    // Ni identifiant ni numéro : une route garde ses `{id}`.
                    mot.len() < 8 || !mot.bytes().any(|b| b.is_ascii_digit())
                }),
            "étiquette {nom} trop précise : {valeur}"
        );
    }
    let sensibles = [
        banc.tenant.to_string(),
        banc.directeur.user_id.to_string(),
        eleve.id.to_string(),
        "École du banc".to_string(),
        "example.rdc".to_string(),
        "ukendi".to_string(),
        "UKENDI".to_string(),
    ];
    for sensible in &sensibles {
        assert!(!texte.contains(sensible), "{sensible} dans les mesures");
    }
}
