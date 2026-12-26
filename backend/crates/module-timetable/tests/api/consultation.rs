//! Droits, périmètre et isolation (FR-TTB-007).

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::outils::{Essai, uuid};

fn nombre(liste: &Value) -> usize {
    liste.as_array().map_or(0, Vec::len)
}

/// Classe A publiée (deux enseignants), classe B publiée avec un troisième cours.
async fn deux_classes_publiees(essai: &Essai) -> Vec<uuid::Uuid> {
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], Some(salle))
        .await;
    essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[2], None)
        .await;
    essai.publier(ecole.classe_a).await;
    essai
        .affecter(ecole.cours_b[0], ecole.enseignant_b_id)
        .await;
    essai
        .pose(ecole.classe_b, creneaux[0], ecole.cours_b[0], None)
        .await;
    essai.publier(ecole.classe_b).await;
    vec![creneaux[0], salle]
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_voit_son_emploi_du_temps_et_ceux_de_ses_classes() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let references = deux_classes_publiees(&essai).await;
    let grace = &ecole.enseignant;

    let (statut, moi) = essai.appel("GET", "/me", grace, None).await;
    assert_eq!(
        (statut, &moi["profile"]),
        (StatusCode::OK, &json!("teacher"))
    );
    assert_eq!(
        (nombre(&moi["entries"]), &moi["planned_hours"]),
        (1, &json!("1"))
    );
    assert_eq!(
        moi["entries"][0]["class"]["display_name"],
        "1re Électronique A"
    );
    // Les heures libres restent visibles.
    assert_eq!(nombre(&moi["slots"]), 6);
    let (statut, sien) = essai
        .appel(
            "GET",
            &format!("/teachers/{}", ecole.enseignant_id),
            grace,
            None,
        )
        .await;
    assert_eq!(
        (statut, &sien["entries"]),
        (StatusCode::OK, &moi["entries"])
    );

    let (statut, vue) = essai
        .appel("GET", &format!("/classes/{}", ecole.classe_a), grace, None)
        .await;
    assert_eq!((statut, nombre(&vue["entries"])), (StatusCode::OK, 2));
    // Ni volumes, ni conflits, ni trace d'un brouillon pour un lecteur.
    assert!(
        vue.get("draft").is_none() && vue.get("courses").is_none(),
        "{vue}"
    );

    for chemin in [
        format!("/classes/{}", ecole.classe_b),
        format!("/teachers/{}", ecole.enseignant_b_id),
        format!("/rooms/{}/week", references[1]),
    ] {
        let (statut, _) = essai.appel("GET", &chemin, grace, None).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin}");
    }
    let (statut, _) = essai
        .appel(
            "GET",
            &format!("/classes/{}?status=draft", ecole.classe_a),
            grace,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);

    let (_, ensemble) = essai.appel("GET", "/overview", grace, None).await;
    assert_eq!(
        (nombre(&ensemble["classes"]), &ensemble["can_manage"]),
        (1, &json!(false))
    );
    assert_eq!(
        (nombre(&ensemble["teachers"]), nombre(&ensemble["rooms"])),
        (0, 0)
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_famille_ne_voit_que_la_classe_de_son_enfant() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    deux_classes_publiees(&essai).await;
    for compte in [&ecole.parent, &ecole.eleve] {
        let (statut, vue) = essai
            .appel("GET", &format!("/classes/{}", ecole.classe_a), compte, None)
            .await;
        assert_eq!((statut, nombre(&vue["entries"])), (StatusCode::OK, 2));
        for chemin in [
            format!("/classes/{}", ecole.classe_b),
            format!("/teachers/{}", ecole.enseignant_id),
        ] {
            let (statut, _) = essai.appel("GET", &chemin, compte, None).await;
            assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin}");
        }
        let (_, ensemble) = essai.appel("GET", "/overview", compte, None).await;
        assert_eq!(nombre(&ensemble["classes"]), 1);
        assert_eq!(uuid(&ensemble["classes"][0]["id"]), ecole.classe_a);
    }
    let (_, moi) = essai.appel("GET", "/me", &ecole.eleve, None).await;
    assert_eq!(
        (&moi["profile"], nombre(&moi["entries"])),
        (&json!("student"), 2)
    );
    let (statut, parent) = essai.appel("GET", "/me", &ecole.parent, None).await;
    assert_eq!((statut, &parent["profile"]), (StatusCode::OK, &Value::Null));

    // Le lien perdu, l'accès l'est aussi.
    essai
        .executer(
            "UPDATE guardian_students SET status = 'ended' WHERE tenant_id = $1",
            &[],
        )
        .await;
    let (statut, _) = essai
        .appel(
            "GET",
            &format!("/classes/{}", ecole.classe_a),
            &ecole.parent,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_direction_consulte_enseignants_salles_et_avancement() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let references = deux_classes_publiees(&essai).await;
    let (creneau, salle) = (references[0], references[1]);
    let semaine = essai
        .reussir("GET", &format!("/teachers/{}", ecole.enseignant_b_id), None)
        .await;
    assert_eq!(
        (nombre(&semaine["entries"]), &semaine["planned_hours"]),
        (2, &json!("2"))
    );
    assert_eq!(semaine["teacher"]["display_name"], "Ngoy Henri");
    let occupation = essai
        .reussir("GET", &format!("/rooms/{salle}/week"), None)
        .await;
    assert_eq!(
        (nombre(&occupation["entries"]), &occupation["room"]["name"]),
        (1, &json!("Salle S1"))
    );
    let salles = essai.reussir("GET", "/rooms", None).await;
    assert_eq!(salles["items"][0]["planned_sessions"], 1);

    // Un brouillon en conflit apparaît dans la vue d'ensemble.
    let (primaire, cours) = essai.classe_primaire(ecole.enseignant_id).await;
    let niveaux = essai.reussir("GET", "/overview", None).await;
    assert_eq!(nombre(&niveaux["classes"]), 3);
    essai
        .executer(
            "INSERT INTO timetables (tenant_id, id, academic_year_id, class_id, created_by)
             VALUES ($1, $2, $3, $4, $5)",
            &[cours, ecole.annee, primaire, essai.banc.directeur.user_id],
        )
        .await;
    essai
        .executer(
            "INSERT INTO timetable_entries
                 (tenant_id, id, timetable_id, class_subject_id, teacher_id, time_slot_id)
             VALUES ($1, gen_random_uuid(), $2, $2, $3, $4)",
            &[cours, ecole.enseignant_id, creneau],
        )
        .await;
    let ensemble = essai.reussir("GET", "/overview", None).await;
    let classe = ensemble["classes"]
        .as_array()
        .expect("classes")
        .iter()
        .find(|c| uuid(&c["id"]) == primaire)
        .expect("classe de primaire");
    assert_eq!(classe["draft"]["conflict_count"], 1);
    assert_eq!(
        (
            &classe["planned_hours"],
            &classe["expected_hours"],
            &classe["courses_without_teacher"]
        ),
        (&json!("1"), &json!("2.0"), &json!(0))
    );
    assert_eq!(nombre(&ensemble["teachers"]), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_portee_limitee_borne_la_planification() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let references = deux_classes_publiees(&essai).await;
    let prefet = essai.banc.compte("PREFET_ETUDES").await;
    essai.limiter_a_la_classe(&prefet, ecole.classe_a).await;

    let corps = |cours| Some(json!({ "slot_id": references[0], "class_subject_id": cours }));
    let (statut, _) = essai
        .appel(
            "PUT",
            &format!("/classes/{}/entries", ecole.classe_a),
            &prefet,
            corps(ecole.cours_a[0]),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    for (methode, chemin, corps) in [
        (
            "PUT",
            format!("/classes/{}/entries", ecole.classe_b),
            corps(ecole.cours_b[0]),
        ),
        (
            "GET",
            format!("/classes/{}?status=draft", ecole.classe_b),
            None,
        ),
        ("GET", format!("/classes/{}/review", ecole.classe_b), None),
        ("GET", format!("/classes/{}/history", ecole.classe_b), None),
        ("POST", format!("/classes/{}/publish", ecole.classe_b), None),
    ] {
        let (statut, _) = essai.appel(methode, &chemin, &prefet, corps).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{methode} {chemin}");
    }
    // Un enseignant n'est montré que pour les classes de la portée.
    let (statut, semaine) = essai
        .appel(
            "GET",
            &format!("/teachers/{}", ecole.enseignant_b_id),
            &prefet,
            None,
        )
        .await;
    assert_eq!((statut, nombre(&semaine["entries"])), (StatusCode::OK, 1));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_permission_l_acces_est_refuse() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let references = deux_classes_publiees(&essai).await;
    let sans_role = essai.banc.compte_sans_role().await;
    let classe = ecole.classe_a;
    for chemin in [
        "/overview".to_string(),
        "/me".to_string(),
        "/rooms".to_string(),
        "/slots".to_string(),
        format!("/classes/{classe}"),
        format!("/teachers/{}", ecole.enseignant_id),
        format!("/rooms/{}/week", references[1]),
    ] {
        let (statut, _) = essai.appel("GET", &chemin, &sans_role, None).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin}");
    }
    let entree = essai
        .reussir("GET", &format!("/classes/{classe}"), None)
        .await["entries"][0]["id"]
        .as_str()
        .expect("id")
        .to_string();
    for (methode, chemin, corps) in [
        (
            "PUT",
            format!("/classes/{classe}/entries"),
            Some(json!({ "slot_id": references[0], "class_subject_id": ecole.cours_a[0] })),
        ),
        (
            "GET",
            format!("/classes/{classe}/options?slot_id={}", references[0]),
            None,
        ),
        ("GET", format!("/classes/{classe}/review"), None),
        ("GET", format!("/classes/{classe}/history"), None),
        ("DELETE", format!("/classes/{classe}/draft"), None),
        ("DELETE", format!("/entries/{entree}"), None),
        ("POST", format!("/classes/{classe}/publish"), None),
    ] {
        let (statut, _) = essai
            .appel(methode, &chemin, &ecole.enseignant, corps)
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} {chemin}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_et_ne_modifie_rien() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let references = deux_classes_publiees(&essai).await;
    let (_, etranger) = essai.banc.autre_etablissement().await;
    let classe = ecole.classe_a;
    let entree = essai
        .reussir("GET", &format!("/classes/{classe}"), None)
        .await["entries"][0]["id"]
        .as_str()
        .expect("id")
        .to_string();
    for (methode, chemin, corps) in [
        ("GET", format!("/classes/{classe}"), None),
        ("GET", format!("/classes/{classe}?status=draft"), None),
        ("GET", format!("/classes/{classe}/history"), None),
        (
            "GET",
            format!("/classes/{classe}/options?slot_id={}", references[0]),
            None,
        ),
        ("GET", format!("/classes/{classe}/review"), None),
        (
            "PUT",
            format!("/classes/{classe}/entries"),
            Some(json!({ "slot_id": references[0], "class_subject_id": ecole.cours_a[0] })),
        ),
        ("POST", format!("/classes/{classe}/publish"), None),
        ("DELETE", format!("/classes/{classe}/draft"), None),
        ("DELETE", format!("/entries/{entree}"), None),
        ("GET", format!("/teachers/{}", ecole.enseignant_id), None),
        ("GET", format!("/rooms/{}/week", references[1]), None),
        (
            "PUT",
            format!("/rooms/{}", references[1]),
            Some(json!({ "code": "S1", "name": "Prise", "version": 1 })),
        ),
        (
            "PUT",
            format!("/slots/{}", references[0]),
            Some(
                json!({ "day_of_week": 1, "start_time": "08:00", "end_time": "08:50",
                         "label": "Prise", "version": 1 }),
            ),
        ),
        ("DELETE", format!("/slots/{}", references[0]), None),
    ] {
        let (statut, _) = essai.appel(methode, &chemin, &etranger, corps).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{methode} {chemin}");
    }
    for chemin in ["/rooms", "/slots"] {
        let (statut, liste) = essai.appel("GET", chemin, &etranger, None).await;
        assert_eq!(
            (statut, &liste["items"]),
            (StatusCode::OK, &json!([])),
            "{chemin}"
        );
    }
    let (statut, refus) = essai.appel("GET", "/overview", &etranger, None).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("NO_ACTIVE_YEAR"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_remplacant_apparait_a_ses_dates_sans_changer_la_grille() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let maths = ecole.cours_a[0];
    // Les mathématiques lundi et mardi ; Joël remplace Grâce le prochain lundi seulement.
    for creneau in [creneaux[0], creneaux[3]] {
        essai.pose(ecole.classe_a, creneau, maths, None).await;
    }
    essai.publier(ecole.classe_a).await;
    let (joel, joel_id) = essai.banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    let aujourd_hui = essai.banc.jour(0).await;
    let lundi = (7 - i64::from(chrono::Datelike::weekday(&aujourd_hui).num_days_from_monday())) % 7;
    essai
        .banc
        .remplacer(
            (ecole.classe_a, Some(maths)),
            ecole.enseignant_id,
            joel_id,
            (lundi, lundi),
        )
        .await;

    let noms = |vue: &Value| -> Vec<(i64, String)> {
        vue["entries"]
            .as_array()
            .expect("cours")
            .iter()
            .map(|cours| {
                (
                    cours["day_of_week"].as_i64().unwrap_or_default(),
                    cours["teacher"]["display_name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .collect()
    };
    let classe = essai
        .reussir("GET", &format!("/classes/{}", ecole.classe_a), None)
        .await;
    assert_eq!(
        noms(&classe),
        [
            (1, "Mwamba Joël (remplacement)".to_string()),
            (2, "Kalala Grâce".to_string())
        ]
    );
    let du_lundi = &classe["entries"][0]["replaces"];
    assert_eq!(du_lundi["display_name"], "Kalala Grâce");
    assert_eq!(
        du_lundi["until"],
        json!(essai.banc.jour(lundi).await),
        "{du_lundi}"
    );
    assert_eq!(classe["entries"][1]["replaces"], Value::Null);

    // Chacun voit sa semaine : le lundi chez Joël, le mardi chez Grâce.
    let (_, sienne) = essai.appel("GET", "/me", &joel, None).await;
    assert_eq!(
        noms(&sienne),
        [(1, "Mwamba Joël (remplacement)".to_string())]
    );
    assert_eq!(sienne["planned_hours"], "1");
    let (_, sienne) = essai.appel("GET", "/me", &ecole.enseignant, None).await;
    assert_eq!(noms(&sienne), [(2, "Kalala Grâce".to_string())]);
    assert_eq!(nombre(&sienne["replaced_entries"]), 1);
    assert_eq!(sienne["replaced_entries"][0]["day_of_week"], 1);

    // Sans cours à lui, Joël figure parmi les enseignants dont la direction ouvre la semaine.
    let ensemble = essai.reussir("GET", "/overview", None).await;
    let enseignants: Vec<&Value> = ensemble["teachers"]
        .as_array()
        .expect("enseignants")
        .iter()
        .map(|enseignant| &enseignant["display_name"])
        .collect();
    assert!(
        enseignants.contains(&&json!("Mwamba Joël")),
        "{enseignants:?}"
    );

    // La grille enregistrée n'a pas bougé : le brouillon suivant repart de Grâce.
    let brouillon = essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[2], None)
        .await;
    let de_maths: Vec<&Value> = brouillon["entries"]
        .as_array()
        .expect("cours")
        .iter()
        .filter(|cours| cours["class_subject_id"] == json!(maths))
        .map(|cours| &cours["teacher"]["display_name"])
        .collect();
    assert_eq!(de_maths, ["Kalala Grâce", "Kalala Grâce"], "{brouillon}");
}
