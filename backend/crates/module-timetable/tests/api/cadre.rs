//! Salles et créneaux (US-09-01).

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::outils::{Essai, uuid};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_salle_se_cree_se_modifie_et_n_est_plus_proposee_une_fois_indisponible() {
    let essai = Essai::nouveau().await;
    let salle = essai
        .reussir(
            "POST",
            "/rooms",
            Some(json!({ "code": " labo1 ", "name": "Laboratoire", "capacity": 24, "room_type": "laboratory" })),
        )
        .await;
    assert_eq!(salle["code"], "LABO1");
    assert_eq!(
        (&salle["active"], &salle["version"]),
        (&json!(true), &json!(1))
    );
    let chemin = format!("/rooms/{}", salle["id"].as_str().expect("id"));

    essai
        .refuser(
            "POST",
            "/rooms",
            Some(json!({ "code": "LABO1", "name": "Autre" })),
            StatusCode::CONFLICT,
            "ROOM_CODE_TAKEN",
        )
        .await;

    let retiree = essai
        .reussir(
            "PUT",
            &chemin,
            Some(
                json!({ "code": "LABO1", "name": "Laboratoire de chimie", "room_type": "laboratory",
                         "active": false, "version": 1 }),
            ),
        )
        .await;
    assert_eq!(
        (&retiree["version"], &retiree["capacity"]),
        (&json!(2), &Value::Null)
    );
    essai
        .refuser(
            "PUT",
            &chemin,
            Some(json!({ "code": "LABO1", "name": "Périmé", "version": 1 })),
            StatusCode::CONFLICT,
            "VERSION_CONFLICT",
        )
        .await;

    let toutes = essai.reussir("GET", "/rooms", None).await;
    assert_eq!(toutes["items"].as_array().map(Vec::len), Some(1));
    let actives = essai.reussir("GET", "/rooms?active=true", None).await;
    assert_eq!(actives["items"], json!([]));
    assert_eq!(essai.banc.audits("room.saved").await, 2);

    // La salle indisponible n'est ni proposée ni acceptée.
    let creneaux = essai.horaire().await;
    let ecole = &essai.ecole;
    let options = essai
        .reussir(
            "GET",
            &format!(
                "/classes/{}/options?slot_id={}",
                ecole.classe_a, creneaux[0]
            ),
            None,
        )
        .await;
    assert_eq!(options["rooms"], json!([]));
    let (statut, refus) = essai
        .placer(
            ecole.classe_a,
            creneaux[0],
            ecole.cours_a[0],
            Some(uuid(&salle["id"])),
        )
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("ROOM_UNAVAILABLE"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_ne_change_pas_l_horaire_de_tous() {
    let essai = Essai::nouveau().await;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    let limite = essai.banc.compte("PREFET_ETUDES").await;
    let classe = essai.ecole.classe_a;
    essai.limiter_a_la_classe(&limite, classe).await;
    let plage = json!({ "label": "Soir", "start_time": "16:00", "end_time": "16:50" });
    let mut creneau = plage.clone();
    creneau["day_of_week"] = json!(1);
    creneau["version"] = json!(1);
    for (methode, chemin, corps) in [
        (
            "POST",
            "/rooms".to_string(),
            Some(json!({ "code": "S2", "name": "Autre salle" })),
        ),
        (
            "PUT",
            format!("/rooms/{salle}"),
            Some(json!({ "code": "S1", "name": "Salle prise", "version": 1 })),
        ),
        ("POST", "/slots".to_string(), Some(creneau.clone())),
        ("PUT", format!("/slots/{}", creneaux[0]), Some(creneau)),
        ("DELETE", format!("/slots/{}", creneaux[5]), None),
        (
            "PUT",
            "/slots/day".to_string(),
            Some(json!({ "education_level_id": null, "day_of_week": 3, "slots": [plage] })),
        ),
        (
            "POST",
            "/slots/duplicate".to_string(),
            Some(json!({ "education_level_id": null, "day_of_week": 1, "target_days": [4] })),
        ),
    ] {
        let (statut, reponse) = essai.appel(methode, &chemin, &limite, corps).await;
        assert_eq!(
            statut,
            StatusCode::FORBIDDEN,
            "{methode} {chemin} : {reponse}"
        );
    }
    // Il élabore toujours l'emploi du temps de sa classe.
    let (statut, vue) = essai
        .appel(
            "PUT",
            &format!("/classes/{classe}/entries"),
            &limite,
            Some(
                json!({ "slot_id": creneaux[0], "class_subject_id": essai.ecole.cours_a[0],
                         "room_id": salle }),
            ),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{vue}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_invalide_cite_chaque_champ() {
    let essai = Essai::nouveau().await;
    let refus = essai
        .refuser(
            "POST",
            "/rooms",
            Some(
                json!({ "code": "", "name": " ", "capacity": 0, "room_type": "grotte",
                         "campus_id": uuid::Uuid::now_v7() }),
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        )
        .await;
    let details = refus["details"].to_string();
    for champ in [
        "code :",
        "name :",
        "capacity :",
        "room_type :",
        "campus_id :",
    ] {
        assert!(details.contains(champ), "{champ} absent de {details}");
    }

    let refus = essai
        .refuser(
            "POST",
            "/slots",
            Some(
                json!({ "day_of_week": 8, "start_time": "9h", "end_time": "08:00", "label": "",
                         "education_level_id": uuid::Uuid::now_v7() }),
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        )
        .await;
    let details = refus["details"].to_string();
    for champ in [
        "day_of_week :",
        "start_time :",
        "label :",
        "education_level_id :",
    ] {
        assert!(details.contains(champ), "{champ} absent de {details}");
    }

    let refus = essai
        .refuser(
            "PUT",
            "/slots/day",
            Some(json!({ "day_of_week": 1, "slots": [
                { "label": "1re heure", "start_time": "08:00", "end_time": "08:50" },
                { "label": "2e heure", "start_time": "08:40", "end_time": "09:30" },
            ] })),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        )
        .await;
    assert!(
        refus["details"].to_string().contains("chevauche"),
        "{refus}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_journee_type_se_duplique_sur_la_semaine_sans_ecraser_en_silence() {
    let essai = Essai::nouveau().await;
    let creneaux = essai.horaire().await;
    assert_eq!(creneaux.len(), 6);
    let duplication = |jours: Value, remplacer: bool| {
        Some(
            json!({ "education_level_id": null, "day_of_week": 1, "target_days": jours,
                     "replace": remplacer }),
        )
    };
    let semaine = essai
        .reussir(
            "POST",
            "/slots/duplicate",
            duplication(json!([2, 3, 4, 5]), false),
        )
        .await;
    let creneaux_de = |liste: &Value, jour: i64| -> Vec<(String, String, i64)> {
        liste["items"]
            .as_array()
            .expect("créneaux")
            .iter()
            .filter(|c| c["day_of_week"] == jour)
            .map(|c| {
                (
                    c["start_time"].as_str().expect("début").to_string(),
                    c["label"].as_str().expect("libellé").to_string(),
                    c["sequence"].as_i64().expect("rang"),
                )
            })
            .collect()
    };
    let modele = creneaux_de(&semaine, 1);
    assert_eq!(modele[2], ("10:00".to_string(), "3e heure".to_string(), 3));
    for jour in 2..=5 {
        assert_eq!(creneaux_de(&semaine, jour), modele, "jour {jour}");
    }

    // Une heure de plus le mercredi : la recopie ne la retire pas sans accord.
    essai
        .reussir(
            "POST",
            "/slots",
            Some(
                json!({ "day_of_week": 3, "start_time": "10:50", "end_time": "11:40",
                         "label": "4e heure" }),
            ),
        )
        .await;
    let refus = essai
        .refuser(
            "POST",
            "/slots/duplicate",
            duplication(json!([3]), false),
            StatusCode::CONFLICT,
            "DAY_NOT_EMPTY",
        )
        .await;
    assert_eq!(refus["data"]["days"], json!([3]));

    // Un créneau occupé par un cours n'est jamais retiré, même avec accord.
    let quatrieme = essai.reussir("GET", "/slots", None).await["items"]
        .as_array()
        .expect("créneaux")
        .iter()
        .find(|c| c["label"] == "4e heure")
        .map(|c| uuid(&c["id"]))
        .expect("4e heure");
    let vue = essai
        .pose(
            essai.ecole.classe_a,
            quatrieme,
            essai.ecole.cours_a[0],
            None,
        )
        .await;
    essai
        .refuser(
            "POST",
            "/slots/duplicate",
            duplication(json!([3]), true),
            StatusCode::CONFLICT,
            "SLOT_IN_USE",
        )
        .await;
    let entree = vue["entries"][0]["id"].as_str().expect("cours");
    essai
        .reussir("DELETE", &format!("/entries/{entree}"), None)
        .await;
    let semaine = essai
        .reussir("POST", "/slots/duplicate", duplication(json!([3]), true))
        .await;
    assert_eq!(creneaux_de(&semaine, 3), modele);

    // Les créneaux de mêmes horaires gardent leur identité, donc leurs cours.
    let apres: Vec<_> = semaine["items"]
        .as_array()
        .expect("créneaux")
        .iter()
        .map(|c| uuid(&c["id"]))
        .collect();
    assert!(creneaux.iter().all(|id| apres.contains(id)));
    // Une entrée par journée écrite : lundi, mardi, mardi à vendredi, puis mercredi.
    assert_eq!(essai.banc.audits("time_slot.saved").await, 8);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_creneaux_d_un_niveau_ne_se_chevauchent_pas() {
    let essai = Essai::nouveau().await;
    let creneaux = essai.horaire().await;
    let creneau = |niveau: Value, debut: &str, fin: &str| {
        Some(
            json!({ "education_level_id": niveau, "day_of_week": 1, "start_time": debut,
                     "end_time": fin, "label": "Étude" }),
        )
    };
    let refus = essai
        .refuser(
            "POST",
            "/slots",
            creneau(Value::Null, "09:30", "10:10"),
            StatusCode::CONFLICT,
            "SLOT_OVERLAP",
        )
        .await;
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|m| m.contains("« 2e heure » (08:50 – 09:40) lundi")),
        "{refus}"
    );
    // La récréation (09:40 – 10:00) est libre ; un autre niveau l'est aussi.
    essai
        .reussir("POST", "/slots", creneau(Value::Null, "09:40", "10:00"))
        .await;
    let propre = essai
        .reussir(
            "POST",
            "/slots",
            creneau(json!(essai.ecole.niveau), "08:10", "09:00"),
        )
        .await;
    let liste = essai.reussir("GET", "/slots", None).await;
    let secondaire = liste["levels"]
        .as_array()
        .expect("niveaux")
        .iter()
        .find(|n| n["code"] == "secondaire")
        .expect("secondaire");
    assert_eq!(secondaire["has_own_schedule"], true);

    // Suppression et modification d'un créneau libre.
    essai
        .reussir(
            "DELETE",
            &format!("/slots/{}", propre["id"].as_str().expect("id")),
            None,
        )
        .await;
    assert_eq!(essai.banc.audits("time_slot.deleted").await, 1);
    let chemin = format!("/slots/{}", creneaux[2]);
    let modifie = essai
        .reussir(
            "PUT",
            &chemin,
            Some(
                json!({ "day_of_week": 1, "start_time": "10:05", "end_time": "10:55",
                         "label": "3e heure", "version": 1 }),
            ),
        )
        .await;
    assert_eq!(
        (&modifie["start_time"], &modifie["version"]),
        (&json!("10:05"), &json!(2))
    );
    essai
        .refuser(
            "PUT",
            &chemin,
            Some(
                json!({ "day_of_week": 1, "start_time": "10:10", "end_time": "11:00",
                         "label": "3e heure", "version": 1 }),
            ),
            StatusCode::CONFLICT,
            "VERSION_CONFLICT",
        )
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_creneau_occupe_ne_se_supprime_pas_et_ne_se_deplace_pas_sur_un_conflit() {
    let essai = Essai::nouveau().await;
    let creneaux = essai.horaire().await;
    let ecole = &essai.ecole;
    // Le même enseignant à 08:00 au secondaire, puis à 08:50 au primaire, qui a
    // son propre horaire.
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai.publier(ecole.classe_a).await;
    let (primaire, cours) = essai.classe_primaire(ecole.enseignant_id).await;
    let niveau = essai.reussir("GET", "/slots", None).await["levels"][1]["id"].clone();
    let propre = essai
        .reussir(
            "POST",
            "/slots",
            Some(
                json!({ "education_level_id": niveau, "day_of_week": 1, "start_time": "08:50",
                         "end_time": "09:35", "label": "1re séance" }),
            ),
        )
        .await;
    essai.pose(primaire, uuid(&propre["id"]), cours, None).await;
    essai.publier(primaire).await;

    essai
        .refuser(
            "DELETE",
            &format!("/slots/{}", creneaux[0]),
            None,
            StatusCode::CONFLICT,
            "SLOT_IN_USE",
        )
        .await;
    let deplacer = |debut: &str| {
        Some(
            json!({ "education_level_id": niveau, "day_of_week": 1, "start_time": debut,
                     "end_time": "09:35", "label": "1re séance", "version": 1 }),
        )
    };
    let chemin = format!("/slots/{}", propre["id"].as_str().expect("id"));
    // Le message nomme le cours qui gêne, jamais celui qu'on déplace, que le créneau
    // commence après lui ou avant.
    for (debut, commun) in [("08:30", "08:30"), ("07:30", "08:00")] {
        let refus = essai
            .refuser(
                "PUT",
                &chemin,
                deplacer(debut),
                StatusCode::CONFLICT,
                "TIMETABLE_CONFLICT",
            )
            .await;
        let conflit = &refus["data"]["conflicts"][0];
        assert_eq!(conflit["type"], "teacher");
        assert_eq!(
            (&conflit["start_time"], &conflit["end_time"]),
            (&json!(commun), &json!("08:50"))
        );
        assert_eq!(
            refus["message"],
            "Kalala Grâce a déjà cours en 1re Électronique A (Mathématiques), lundi de 08:00 à 08:50."
        );
    }
    essai.reussir("PUT", &chemin, deplacer("09:00")).await;
}

/// Un créneau qui en vient à gêner des brouillons le dit avant d'être enregistré,
/// et se confirme (FR-TTB-008).
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deplacer_un_creneau_liste_les_conflits_des_brouillons_et_se_confirme() {
    let essai = Essai::nouveau().await;
    let creneaux = essai.horaire().await;
    let ecole = &essai.ecole;
    // Deux heures de suite dans la même classe : deux cours à déplacer, pas un.
    for creneau in &creneaux[..2] {
        essai
            .pose(ecole.classe_a, *creneau, ecole.cours_a[0], None)
            .await;
    }
    let (primaire, cours) = essai.classe_primaire(ecole.enseignant_id).await;
    let niveau = essai.reussir("GET", "/slots", None).await["levels"][1]["id"].clone();
    let propre = essai
        .reussir(
            "POST",
            "/slots",
            Some(
                json!({ "education_level_id": niveau, "day_of_week": 1, "start_time": "11:00",
                         "end_time": "11:45", "label": "1re séance" }),
            ),
        )
        .await;
    essai.pose(primaire, uuid(&propre["id"]), cours, None).await;
    let chemin = format!("/slots/{}", propre["id"].as_str().expect("id"));
    let mut corps = json!({
        "education_level_id": niveau, "day_of_week": 1, "start_time": "08:30",
        "end_time": "09:35", "label": "1re séance", "version": 1,
    });
    let refus = essai
        .refuser(
            "PUT",
            &chemin,
            Some(corps.clone()),
            StatusCode::CONFLICT,
            "DRAFT_CONFLICT",
        )
        .await;
    assert_eq!(
        refus["details"],
        json!([
            "Kalala Grâce figure aussi dans le brouillon de 1re Électronique A (Mathématiques), lundi de 08:00 à 08:50.",
            "Kalala Grâce figure aussi dans le brouillon de 1re Électronique A (Mathématiques), lundi de 08:50 à 09:40.",
        ])
    );
    assert_eq!(refus["data"]["conflicts"][0]["type"], "teacher");
    corps["confirm_conflicts"] = json!(true);
    let deplace = essai.reussir("PUT", &chemin, Some(corps)).await;
    assert_eq!(deplace["start_time"], "08:30");
    // Le journal garde ce que la personne a confirmé.
    let confirmes: Value = sqlx::query_scalar(
        "SELECT after_data->'confirmed_conflicts' FROM audit_events
         WHERE tenant_id = $1 AND action = 'time_slot.saved' ORDER BY created_at DESC LIMIT 1",
    )
    .bind(essai.banc.tenant)
    .fetch_one(&essai.banc.admin)
    .await
    .expect("audit");
    assert_eq!(confirmes, refus["details"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn changer_les_heures_ne_reecrit_pas_les_versions_passees() {
    let essai = Essai::nouveau().await;
    let creneaux = essai.horaire().await;
    let ecole = &essai.ecole;
    let classe = ecole.classe_a;
    essai
        .pose(classe, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai.publier(classe).await;
    essai
        .pose(classe, creneaux[1], ecole.cours_a[1], None)
        .await;
    essai.publier(classe).await;

    let avance = essai
        .reussir(
            "PUT",
            &format!("/slots/{}", creneaux[0]),
            Some(
                json!({ "day_of_week": 1, "start_time": "07:30", "end_time": "08:20",
                         "label": "1re heure", "version": 1 }),
            ),
        )
        .await;
    assert_ne!(uuid(&avance["id"]), creneaux[0]);
    // La version en vigueur suit le nouvel horaire, la version archivée non.
    let actuelle = essai
        .reussir("GET", &format!("/classes/{classe}"), None)
        .await;
    assert_eq!(actuelle["entries"][0]["start_time"], "07:30");
    assert_eq!(actuelle["issues"], json!([]));
    let archivee = essai
        .reussir("GET", &format!("/classes/{classe}?revision=1"), None)
        .await;
    assert_eq!(archivee["entries"][0]["start_time"], "08:00");

    // Une journée se recompose : seul un cours en vigueur la retient.
    let journee = |jour: i64| {
        Some(json!({ "day_of_week": jour, "replace": true, "slots": [
            { "label": "Matinée", "start_time": "09:00", "end_time": "12:00" },
        ] }))
    };
    essai
        .refuser(
            "PUT",
            "/slots/day",
            journee(1),
            StatusCode::CONFLICT,
            "SLOT_IN_USE",
        )
        .await;
    essai
        .executer(
            "UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1",
            &[],
        )
        .await;
    let recomposee = essai.reussir("PUT", "/slots/day", journee(1)).await;
    let actifs: Vec<&Value> = recomposee["items"]
        .as_array()
        .expect("créneaux")
        .iter()
        .filter(|c| c["day_of_week"] == 1 && c["active"] == true)
        .map(|c| &c["label"])
        .collect();
    assert_eq!(actifs, [&json!("Matinée")]);
    let close = essai
        .reussir("GET", &format!("/classes/{classe}"), None)
        .await;
    assert_eq!(close["entries"][0]["start_time"], "07:30");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_cadre_ne_se_modifie_pas_sans_la_permission() {
    let essai = Essai::nouveau().await;
    let surveillant = essai.banc.compte("SURVEILLANT").await;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    for (methode, chemin, corps) in [
        (
            "POST",
            "/rooms".to_string(),
            json!({ "code": "X", "name": "X" }),
        ),
        (
            "PUT",
            format!("/rooms/{salle}"),
            json!({ "code": "X", "name": "X", "version": 1 }),
        ),
        (
            "POST",
            "/slots".to_string(),
            json!({ "day_of_week": 4, "start_time": "08:00", "end_time": "09:00", "label": "X" }),
        ),
        (
            "POST",
            "/slots/duplicate".to_string(),
            json!({ "education_level_id": null, "day_of_week": 1, "target_days": [3] }),
        ),
        (
            "PUT",
            "/slots/day".to_string(),
            json!({ "day_of_week": 4, "slots": [] }),
        ),
        ("DELETE", format!("/slots/{}", creneaux[0]), Value::Null),
    ] {
        let corps = (!corps.is_null()).then_some(corps);
        let (statut, _) = essai.appel(methode, &chemin, &surveillant, corps).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} {chemin}");
    }
    let (statut, liste) = essai.appel("GET", "/slots", &surveillant, None).await;
    assert_eq!(
        (statut, liste["items"].as_array().map(Vec::len)),
        (StatusCode::OK, Some(6))
    );
}
