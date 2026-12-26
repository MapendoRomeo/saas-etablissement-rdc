//! Doublons probables : avertir sans bloquer, et une liste pour l'école
//! (FR-STD-003, UX-STD-07).

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Banc;
use uuid::Uuid;

use crate::{banc, creer, dernier_audit, id, nouvel_eleve, refuse};

const DOUBLONS: &str = "/api/v1/students/duplicates";
const SIGNALE: (StatusCode, &str) = (StatusCode::CONFLICT, "POSSIBLE_DUPLICATE");

/// Saisie dont le tuteur n'a rien de commun avec celui d'un autre élève.
fn saisie(nom: &str, prenom: &str, naissance: &str, rang: u32) -> Value {
    let mut corps = nouvel_eleve(nom, prenom);
    corps["birth_date"] = json!(naissance);
    corps["guardians"][0]["last_name"] = json!(format!("Tutrice{rang}"));
    corps["guardians"][0]["first_name"] = json!(format!("Numéro{rang}"));
    corps["guardians"][0]["phone"] = json!(format!("0812345{rang:03}"));
    corps
}

async fn paires(banc: &Banc, requete: &str) -> Value {
    let (statut, corps) = banc
        .appeler(
            "GET",
            &format!("{DOUBLONS}{requete}"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_post_nom_omis_une_faute_ou_un_jour_d_ecart_sont_signales_a_la_creation() {
    let (banc, _) = banc().await;
    let mut original = saisie("Kabeya", "Élodie", "2012-03-14", 1);
    original["middle_name"] = json!("Ilunga");
    let original = creer(&banc, original).await;

    for (essai, motifs) in [
        (
            saisie("Kabeya", "Elodie", "2012-03-14", 2),
            json!(["Même nom, moins complet", "Même date de naissance"]),
        ),
        (
            saisie("Kabea Ilunga", "Élodie", "2012-03-14", 2),
            json!(["Nom presque identique", "Même date de naissance"]),
        ),
        (
            saisie("Elodie", "Kabeya Ilunga", "2012-03-15", 2),
            json!(["Même nom", "Dates de naissance voisines"]),
        ),
        (
            // Date de naissance fausse, mais le même téléphone de contact.
            saisie("Kabeya Ilunga", "Élodie", "2009-07-02", 1),
            json!(["Même nom", "Même tuteur", "Même téléphone"]),
        ),
    ] {
        let mut essai = essai;
        // Le tuteur connu se signale à part : ici, on ne regarde que l'élève.
        let refus = refuse(
            &banc,
            "POST",
            "/api/v1/students",
            &banc.directeur,
            Some(essai.clone()),
            SIGNALE,
        )
        .await;
        let trouve = &refus["data"]["duplicates"][0];
        assert_eq!(trouve["id"], original["id"], "{refus}");
        assert_eq!(trouve["reasons"], motifs);
        // L'avertissement se confirme : la fiche est créée, distincte.
        essai["confirm_duplicate"] = json!(true);
        let creee = creer(&banc, essai).await;
        assert_ne!(creee["id"], original["id"]);
        sqlx::query("UPDATE students SET status = 'archived' WHERE id = $1")
            .bind(id(&creee["id"]))
            .execute(&banc.admin)
            .await
            .expect("essai suivant");
        sqlx::query("UPDATE persons SET search_name = 'retire ' || id WHERE id = $1")
            .bind(id(&creee["person_id"]))
            .execute(&banc.admin)
            .await
            .expect("essai suivant");
    }

    // Au-delà de cinq fiches, le refus dit combien il n'en montre pas.
    let homonyme = |rang: u32| saisie("Ngoy", "Grâce", "2013-04-02", rang);
    for rang in 20..27 {
        let mut fiche = homonyme(rang);
        fiche["confirm_duplicate"] = json!(true);
        creer(&banc, fiche).await;
    }
    let refus = refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(homonyme(27)),
        SIGNALE,
    )
    .await;
    assert_eq!(
        refus["data"]["duplicates"].as_array().map(Vec::len),
        Some(5)
    );
    assert_eq!(refus["data"]["more_count"], 2);

    // Un homonyme né une autre année, d'une autre famille : aucune question.
    creer(&banc, saisie("Kabeya Ilunga", "Élodie", "2009-07-02", 9)).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_correction_qui_rapproche_deux_fiches_avertit_sans_bloquer() {
    let (banc, _) = banc().await;
    let premiere = creer(&banc, saisie("Kabeya", "Élodie", "2012-03-14", 1)).await;
    let seconde = creer(&banc, saisie("Mwamba", "Ruth", "2012-03-14", 2)).await;
    let chemin = format!("/api/v1/students/{}", id(&seconde["id"]));
    let mut corps = json!({
        "last_name": "Mwamba", "first_name": "Ruth", "gender": "F", "birth_date": "2012-03-14",
        "matricule": seconde["matricule"], "admission_date": seconde["admission_date"],
        "address": "12, av. Lumumba", "version": 1,
    });
    // Une adresse ne change pas l'identité.
    let (statut, reponse) = banc
        .appeler("PUT", &chemin, &banc.directeur, Some(corps.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{reponse}");

    corps["last_name"] = json!("Kabeya");
    corps["first_name"] = json!("Elodi");
    corps["version"] = json!(2);
    let refus = refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(corps.clone()),
        SIGNALE,
    )
    .await;
    assert_eq!(refus["data"]["duplicates"][0]["id"], premiere["id"]);
    assert_eq!(
        refus["data"]["duplicates"].as_array().map(Vec::len),
        Some(1),
        "la fiche modifiée n'est pas son propre doublon"
    );
    // Rien n'est écrit tant que la personne n'a pas confirmé.
    let (_, inchangee) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
    assert_eq!(inchangee["display_name"], "Mwamba Ruth");

    corps["confirm_duplicate"] = json!(true);
    let (statut, corrigee) = banc
        .appeler("PUT", &chemin, &banc.directeur, Some(corps))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corrigee}");
    assert_eq!(corrigee["display_name"], "Kabeya Elodi");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_ecole_parcourt_les_paires_en_ecarte_une_et_peut_y_revenir() {
    let (banc, ecole) = banc().await;
    assert_eq!(paires(&banc, "").await["total"], 0);
    let a = creer(&banc, saisie("Kabeya", "Élodie", "2012-03-14", 1)).await;
    let mut copie = saisie("Kabeya", "Elodie", "2012-03-14", 2);
    copie["confirm_duplicate"] = json!(true);
    let b = creer(&banc, copie).await;
    let mut proche = saisie("Tshala", "Merveille", "2011-05-02", 3);
    let c = creer(&banc, proche.clone()).await;
    proche["first_name"] = json!("Merveile");
    proche["guardians"][0]["last_name"] = json!("Autre");
    proche["confirm_duplicate"] = json!(true);
    let d = creer(&banc, proche).await;

    let liste = paires(&banc, "").await;
    assert_eq!(liste["total"], 2, "{liste}");
    let ids = |paire: &Value| -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = paire["students"]
            .as_array()
            .expect("deux fiches")
            .iter()
            .map(|eleve| id(&eleve["id"]))
            .collect();
        ids.sort_unstable();
        ids
    };
    let trie = |x: &Value, y: &Value| {
        let mut ids = vec![id(&x["id"]), id(&y["id"])];
        ids.sort_unstable();
        ids
    };
    // La plus ressemblante d'abord : même nom, puis une lettre d'écart.
    assert_eq!(ids(&liste["items"][0]), trie(&a, &b));
    assert_eq!(ids(&liste["items"][1]), trie(&c, &d));
    assert_eq!(
        liste["items"][1]["reasons"],
        json!([
            "Nom presque identique",
            "Même date de naissance",
            "Même téléphone"
        ])
    );
    assert_eq!(paires(&banc, "?page=2&page_size=1").await["total"], 2);

    // « Ce sont deux élèves » : la paire disparaît, les fiches ne changent pas.
    let corps = json!({ "student_ids": [b["id"], a["id"]] });
    let ecarter = format!("{DOUBLONS}/dismiss");
    for _ in 0..2 {
        let (statut, reponse) = banc
            .appeler("POST", &ecarter, &banc.directeur, Some(corps.clone()))
            .await;
        assert_eq!(statut, StatusCode::OK, "{reponse}");
        assert_eq!(reponse["dismissed"], true);
    }
    assert_eq!(banc.audits("student.duplicate_dismissed").await, 1);
    let reste = paires(&banc, "").await;
    assert_eq!(reste["total"], 1);
    assert_eq!(ids(&reste["items"][0]), trie(&c, &d));
    let ecartees = paires(&banc, "?dismissed=true").await;
    assert_eq!(ecartees["total"], 1);
    assert!(ecartees["items"][0]["dismissed_at"].is_string());
    assert!(ecartees["items"][0]["dismissed_by"].is_string());
    let (_, inchangee) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{}", id(&b["id"])),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(inchangee["version"], 1);
    // Une paire écartée ne se signale plus quand on corrige l'une des fiches.
    let (statut, reponse) = banc
        .appeler(
            "PUT",
            &format!("/api/v1/students/{}", id(&b["id"])),
            &banc.directeur,
            Some(json!({
                "last_name": "Kabeya", "first_name": "Élodi", "gender": "F",
                "birth_date": "2012-03-14", "matricule": b["matricule"],
                "admission_date": b["admission_date"], "version": 1,
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{reponse}");

    let (statut, _) = banc
        .appeler(
            "POST",
            &format!("{DOUBLONS}/restore"),
            &banc.directeur,
            Some(corps),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(banc.audits("student.duplicate_restored").await, 1);
    assert_eq!(
        dernier_audit(&banc, "student.duplicate_restored").await.1,
        None
    );
    assert_eq!(paires(&banc, "").await["total"], 2);

    // Archiver la fiche en trop règle la question.
    let (statut, _) = banc
        .appeler(
            "POST",
            &format!("/api/v1/students/{}/archive", id(&d["id"])),
            &banc.directeur,
            Some(json!({ "reason": "Saisie deux fois" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(paires(&banc, "").await["total"], 1);

    // Saisies invalides, droits, autre école.
    let invalide = (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR");
    for corps in [
        json!({}),
        json!({ "student_ids": [a["id"]] }),
        json!({ "student_ids": [a["id"], a["id"]] }),
    ] {
        refuse(
            &banc,
            "POST",
            &ecarter,
            &banc.directeur,
            Some(corps),
            invalide,
        )
        .await;
    }
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN");
    let deux = Some(json!({ "student_ids": [c["id"], a["id"]] }));
    for compte in [&ecole.enseignant, &ecole.parent] {
        refuse(&banc, "GET", DOUBLONS, compte, None, interdit).await;
        refuse(&banc, "POST", &ecarter, compte, deux.clone(), interdit).await;
    }
    let (_, voisin) = banc.autre_etablissement().await;
    refuse(
        &banc,
        "POST",
        &ecarter,
        &voisin,
        deux.clone(),
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
    let (_, vide) = banc.appeler("GET", DOUBLONS, &voisin, None).await;
    assert_eq!(vide["total"], 0);

    // Un directeur limité à une classe ne voit que les paires de ses élèves.
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let (statut, vide) = banc.appeler("GET", DOUBLONS, &limite, None).await;
    assert_eq!((statut, &vide["total"]), (StatusCode::OK, &json!(0)));
    for eleve in [&a, &b] {
        let (statut, corps) = banc
            .appeler(
                "POST",
                "/api/v1/enrollments",
                &banc.directeur,
                Some(json!({ "student_id": eleve["id"], "class_id": ecole.classe_a })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
    }
    let (_, sienne) = banc.appeler("GET", DOUBLONS, &limite, None).await;
    assert_eq!(sienne["total"], 1);
    refuse(
        &banc,
        "POST",
        &ecarter,
        &limite,
        deux,
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
}

/// Deux mille élèves, soit deux millions de paires : la liste et la création
/// restent rapides. La borne est large, pour une machine partagée ; la mesure est
/// écrite dans la sortie du test.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_mille_eleves_se_comparent_vite() {
    let (banc, _) = banc().await;
    sqlx::query(
        "WITH noms AS (
             SELECT ARRAY['kabila','kabeya','ilunga','mbuyi','tshala','mutombo','ngoy','kasongo',
                          'lukusa','tshibangu','mwamba','kalala','banza','nsimba','lunda',
                          'kapinga','mulamba','katanga','bope','mpiana'] AS familles,
                    ARRAY['aline','david','ruth','marc','sarah','esther','jean','grace','henri',
                          'chantal','merveille','exauce','dorcas','joel','naomie','patrick',
                          'gloire','plamedi','trésor','christelle','benoit','fabrice','rachel',
                          'daniel','elodie'] AS prenoms),
         suite AS (
             SELECT rang, gen_random_uuid() AS personne, gen_random_uuid() AS eleve,
                    familles[1 + rang % 20] AS nom,
                    familles[1 + (rang * 7 + rang / 20) % 20] AS post_nom,
                    prenoms[1 + (rang * 11 + rang / 25) % 25] AS prenom
             FROM generate_series(1, 2000) AS rang, noms),
         ajoutees AS (
             INSERT INTO persons (id, tenant_id, last_name, middle_name, first_name, gender,
                                  birth_date, search_name)
             SELECT personne, $1, nom, post_nom, prenom, 'F',
                    DATE '2005-01-01' + (rang * 37) % 5000,
                    nom || ' ' || post_nom || ' ' || prenom
             FROM suite RETURNING id)
         INSERT INTO students (id, tenant_id, person_id, matricule)
         SELECT eleve, $1, personne, 'VOL-' || rang
         FROM suite WHERE personne IN (SELECT id FROM ajoutees)",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("deux mille élèves");

    let debut = Instant::now();
    let liste = paires(&banc, "").await;
    let parcours = debut.elapsed();
    let debut = Instant::now();
    creer(&banc, saisie("Zolana", "Priscille", "2012-03-14", 1)).await;
    let creation = debut.elapsed();
    println!(
        "2 000 élèves : {} paire(s), liste en {parcours:?}, création en {creation:?}",
        liste["total"]
    );
    // Large : une machine occupée ne doit pas faire échouer ce test.
    assert!(parcours < Duration::from_secs(20), "{parcours:?}");
    assert!(creation < Duration::from_secs(10), "{creation:?}");
}
