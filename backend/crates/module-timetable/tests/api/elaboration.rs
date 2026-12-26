//! Planification d'une classe et détection des conflits (US-09-02, US-09-03).

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{Essai, uuid};

const TIMETABLE_CONFLICT: &str = "TIMETABLE_CONFLICT";

fn cours_affiche(vue: &Value, matiere: &str) -> Value {
    vue["courses"]
        .as_array()
        .expect("cours")
        .iter()
        .find(|c| c["subject"]["name"] == matiere)
        .cloned()
        .unwrap_or_else(|| panic!("{matiere} absent : {vue}"))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn placer_un_cours_ouvre_un_brouillon_avec_l_enseignant_affecte() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    let vide = essai.brouillon(ecole.classe_a).await;
    assert_eq!(
        (&vide["status"], &vide["entries"]),
        (&Value::Null, &json!([]))
    );
    assert_eq!(vide["slots"].as_array().map(Vec::len), Some(6));

    let vue = essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], Some(salle))
        .await;
    assert_eq!(
        (&vue["status"], &vue["revision"]),
        (&json!("draft"), &json!(1))
    );
    let pose = &vue["entries"][0];
    assert_eq!(pose["subject"]["name"], "Mathématiques");
    assert_eq!(uuid(&pose["teacher"]["id"]), ecole.enseignant_id);
    assert_eq!(pose["teacher"]["display_name"], "Kalala Grâce");
    assert_eq!(pose["class"]["display_name"], "1re Électronique A");
    assert_eq!(
        (
            &pose["day_of_week"],
            &pose["start_time"],
            &pose["end_time"],
            &pose["room"]["name"]
        ),
        (
            &json!(1),
            &json!("08:00"),
            &json!("08:50"),
            &json!("Salle S1")
        )
    );

    // Heures planifiées et heures prévues, cours par cours.
    let vue = essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[0], Some(salle))
        .await;
    let maths = cours_affiche(&vue, "Mathématiques");
    assert_eq!(
        (
            &maths["planned_hours"],
            &maths["weekly_hours"],
            &maths["planned_minutes"]
        ),
        (&json!("2"), &json!("4.0"), &json!(100))
    );
    assert_eq!(cours_affiche(&vue, "Français")["planned_hours"], "0");
    assert_eq!(essai.banc.audits("timetable.entry_saved").await, 2);

    // Le brouillon reste invisible tant qu'il n'est pas publié.
    let publie = essai
        .reussir("GET", &format!("/classes/{}", ecole.classe_a), None)
        .await;
    assert_eq!(
        (&publie["status"], &publie["entries"]),
        (&Value::Null, &json!([]))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_sans_enseignant_ne_se_planifie_pas() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let (statut, refus) = essai
        .placer(ecole.classe_b, creneaux[0], ecole.cours_b[0], None)
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refus["code"], "COURSE_WITHOUT_TEACHER");
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|m| m.contains("Mathématiques")),
        "{refus}"
    );
    // Un refus n'ouvre pas de brouillon.
    let versions = essai
        .compter("SELECT count(*) FROM timetables WHERE tenant_id = $1")
        .await;
    assert_eq!(versions, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_references_etrangeres_a_la_classe_sont_refusees() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let inconnu = Uuid::now_v7();
    for (creneau, cours, salle, champ) in [
        (inconnu, ecole.cours_a[0], None, "slot_id :"),
        (creneaux[0], ecole.cours_b[0], None, "class_subject_id :"),
        (creneaux[0], ecole.cours_a[0], Some(inconnu), "room_id :"),
    ] {
        let (statut, refus) = essai.placer(ecole.classe_a, creneau, cours, salle).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
        assert!(
            refus["details"][0]
                .as_str()
                .is_some_and(|d| d.starts_with(champ)),
            "{refus}"
        );
    }
    let (statut, _) = essai
        .placer(inconnu, creneaux[0], ecole.cours_a[0], None)
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_conflit_avec_une_classe_publiee_est_refuse_et_explique() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], Some(salle))
        .await;
    essai.publier(ecole.classe_a).await;

    // Même enseignant, même heure, autre classe.
    essai.affecter(ecole.cours_b[1], ecole.enseignant_id).await;
    let (statut, refus) = essai
        .placer(ecole.classe_b, creneaux[0], ecole.cours_b[1], None)
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!(TIMETABLE_CONFLICT))
    );
    assert_eq!(
        refus["message"],
        "Kalala Grâce a déjà cours en 1re Électronique A (Mathématiques), lundi de 08:00 à 08:50."
    );
    let conflit = &refus["data"]["conflicts"][0];
    assert_eq!(
        (&conflit["type"], &conflit["blocking"]),
        (&json!("teacher"), &json!(true))
    );
    assert_eq!(uuid(&conflit["with"]["class"]["id"]), ecole.classe_a);
    assert_eq!(conflit["with"]["timetable_status"], "published");

    // Autre enseignant, même salle.
    essai
        .affecter(ecole.cours_b[0], ecole.enseignant_b_id)
        .await;
    let (statut, refus) = essai
        .placer(ecole.classe_b, creneaux[0], ecole.cours_b[0], Some(salle))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    assert_eq!(refus["data"]["conflicts"].as_array().map(Vec::len), Some(1));
    assert_eq!(refus["data"]["conflicts"][0]["type"], "room");
    assert_eq!(
        refus["message"],
        "Salle S1 accueille déjà 1re Électronique A (Mathématiques), lundi de 08:00 à 08:50."
    );

    // L'heure suivante est libre pour les deux.
    essai
        .pose(ecole.classe_b, creneaux[1], ecole.cours_b[1], Some(salle))
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_niveaux_aux_horaires_differents_se_genent_quand_les_heures_se_recouvrent() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let (primaire, cours) = essai.classe_primaire(ecole.enseignant_id).await;
    let niveau = essai.reussir("GET", "/slots", None).await["levels"][1]["id"].clone();
    essai
        .reussir(
            "PUT",
            "/slots/day",
            Some(
                json!({ "education_level_id": niveau, "day_of_week": 1, "slots": [
                { "label": "1re séance", "start_time": "08:30", "end_time": "09:15" },
                { "label": "2e séance", "start_time": "09:40", "end_time": "10:00" },
            ] }),
            ),
        )
        .await;
    let grille = essai.brouillon(primaire).await;
    let propres: Vec<Uuid> = grille["slots"]
        .as_array()
        .expect("grille")
        .iter()
        .map(|s| uuid(&s["id"]))
        .collect();
    assert_eq!(
        propres.len(),
        2,
        "le primaire suit son horaire, pas l'horaire commun"
    );
    // Un créneau de l'horaire commun n'y est plus admis.
    let (statut, _) = essai.placer(primaire, creneaux[0], cours, None).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);

    essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[0], None)
        .await;
    essai.publier(ecole.classe_a).await;
    // 08:30 – 09:15 recouvre 08:50 – 09:40, avec des créneaux distincts.
    let (statut, refus) = essai.placer(primaire, propres[0], cours, None).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!(TIMETABLE_CONFLICT))
    );
    let conflit = &refus["data"]["conflicts"][0];
    assert_eq!(
        (&conflit["start_time"], &conflit["end_time"]),
        (&json!("08:50"), &json!("09:15"))
    );
    // 09:40 – 10:00 commence quand l'autre cours finit.
    essai.pose(primaire, propres[1], cours, None).await;
}

/// À la rentrée, toutes les grilles sont des brouillons : l'enseignant ou la salle
/// déjà pris ailleurs se disent à l'enregistrement, et se confirment.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_ou_une_salle_pris_dans_un_autre_brouillon_se_confirment() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    essai.affecter(ecole.cours_b[0], ecole.enseignant_id).await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], Some(salle))
        .await;

    let (statut, refus) = essai
        .placer(ecole.classe_b, creneaux[0], ecole.cours_b[0], Some(salle))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("DRAFT_CONFLICT")),
        "{refus}"
    );
    // Chaque conflit est nommé : qui, où, quand.
    assert_eq!(refus["message"], "2 conflits sont à régler.");
    assert_eq!(
        refus["details"],
        json!([
            "Kalala Grâce figure aussi dans le brouillon de 1re Électronique A (Mathématiques), lundi de 08:00 à 08:50.",
            "Salle S1 figure aussi dans le brouillon de 1re Électronique A (Mathématiques), lundi de 08:00 à 08:50.",
        ])
    );
    assert_eq!(refus["data"]["conflicts"].as_array().map(Vec::len), Some(2));
    // Rien n'est écrit sans confirmation, pas même un brouillon vide.
    assert_eq!(essai.brouillon(ecole.classe_b).await["status"], Value::Null);

    let vue = essai
        .pose(ecole.classe_b, creneaux[0], ecole.cours_b[0], None)
        .await;
    let confirmes: Value = sqlx::query_scalar(
        "SELECT after_data->'confirmed_conflicts' FROM audit_events
         WHERE tenant_id = $1 AND action = 'timetable.entry_saved'
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(essai.banc.tenant)
    .fetch_one(&essai.banc.admin)
    .await
    .expect("audit");
    assert_eq!(confirmes.as_array().map(Vec::len), Some(1));
    let conflits = vue["conflicts"].as_array().expect("conflits");
    assert_eq!(conflits.len(), 1);
    assert_eq!(conflits[0]["blocking"], false);
    assert_eq!(
        uuid(&conflits[0]["entry_id"]),
        uuid(&vue["entries"][0]["id"])
    );
    assert!(
        conflits[0]["message"]
            .as_str()
            .is_some_and(|m| m.contains("dans le brouillon de")),
        "{vue}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_se_deplace_et_s_echange_avec_un_autre() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let chemin = format!("/classes/{}/entries", ecole.classe_a);
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[1], None)
        .await;
    let placement = |vue: &Value| -> Vec<(String, String)> {
        vue["entries"]
            .as_array()
            .expect("cours")
            .iter()
            .map(|c| {
                (
                    c["start_time"].as_str().expect("heure").to_string(),
                    c["subject"]["name"].as_str().expect("matière").to_string(),
                )
            })
            .collect()
    };
    let paire = |heure: &str, nom: &str| (heure.to_string(), nom.to_string());

    // Vers une case libre, puis vers une case occupée : les cours s'échangent.
    let deplace = essai
        .reussir(
            "PUT",
            &chemin,
            Some(
                json!({ "slot_id": creneaux[2], "class_subject_id": ecole.cours_a[0],
                         "from_slot_id": creneaux[0] }),
            ),
        )
        .await;
    assert_eq!(
        placement(&deplace),
        [paire("08:50", "Français"), paire("10:00", "Mathématiques")]
    );
    let echange = essai
        .reussir(
            "PUT",
            &chemin,
            Some(
                json!({ "slot_id": creneaux[1], "class_subject_id": ecole.cours_a[0],
                         "from_slot_id": creneaux[2] }),
            ),
        )
        .await;
    assert_eq!(
        placement(&echange),
        [paire("08:50", "Mathématiques"), paire("10:00", "Français")]
    );
    essai
        .refuser(
            "PUT",
            &chemin,
            Some(
                json!({ "slot_id": creneaux[0], "class_subject_id": ecole.cours_a[0],
                         "from_slot_id": creneaux[2] }),
            ),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        )
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn modifier_une_version_publiee_travaille_sur_une_copie() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[1], None)
        .await;
    let publiee = essai.publier(ecole.classe_a).await;
    let lecture = format!("/classes/{}", ecole.classe_a);

    let entree = publiee["entries"][0]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let brouillon = essai
        .reussir("DELETE", &format!("/entries/{entree}"), None)
        .await;
    assert_eq!(
        (&brouillon["status"], &brouillon["revision"]),
        (&json!("draft"), &json!(2))
    );
    assert_eq!(brouillon["entries"].as_array().map(Vec::len), Some(1));
    assert_eq!(essai.banc.audits("timetable.entry_deleted").await, 1);
    let inchangee = essai.reussir("GET", &lecture, None).await;
    assert_eq!(inchangee["entries"], publiee["entries"]);
    assert_eq!(inchangee["draft"]["revision"], 2);

    // Le brouillon existe : la version publiée n'est plus le point de départ.
    essai
        .refuser(
            "DELETE",
            &format!("/entries/{entree}"),
            None,
            StatusCode::CONFLICT,
            "DRAFT_EXISTS",
        )
        .await;

    // Une grille périmée ne s'enregistre pas par-dessus le travail d'un autre.
    let version = brouillon["version"].as_i64().expect("version");
    essai
        .pose(ecole.classe_a, creneaux[2], ecole.cours_a[2], None)
        .await;
    essai
        .refuser(
            "PUT",
            &format!("/classes/{}/entries", ecole.classe_a),
            Some(
                json!({ "slot_id": creneaux[2], "class_subject_id": ecole.cours_a[0],
                         "version": version }),
            ),
            StatusCode::CONFLICT,
            "VERSION_CONFLICT",
        )
        .await;

    let retour = essai
        .reussir(
            "DELETE",
            &format!("/classes/{}/draft", ecole.classe_a),
            None,
        )
        .await;
    assert_eq!(
        (&retour["status"], &retour["draft"]),
        (&json!("published"), &Value::Null)
    );
    assert_eq!(retour["entries"], publiee["entries"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_options_d_une_case_expliquent_les_indisponibilites() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let (occupee, libre) = (essai.salle("S1").await, essai.salle("S2").await);
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], Some(occupee))
        .await;
    essai.publier(ecole.classe_a).await;
    essai.affecter(ecole.cours_b[0], ecole.enseignant_id).await;
    essai
        .affecter(ecole.cours_b[1], ecole.enseignant_b_id)
        .await;

    let chemin = |creneau: Uuid| format!("/classes/{}/options?slot_id={creneau}", ecole.classe_b);
    let options = essai.reussir("GET", &chemin(creneaux[0]), None).await;
    assert_eq!(options["student_count"], 2);
    assert_eq!(options["current"], Value::Null);
    let cours = |nom: &str| cours_affiche(&options, nom);
    assert_eq!(cours("Mathématiques")["available"], false);
    assert_eq!(
        cours("Mathématiques")["busy"]["message"],
        "08:00 – 08:50, 1re Électronique A"
    );
    assert_eq!(
        (&cours("Français")["available"], &cours("Français")["busy"]),
        (&json!(true), &Value::Null)
    );
    // Sans enseignant affecté : indisponible, sans autre motif.
    assert_eq!(cours("Informatique")["available"], false);
    assert_eq!(cours("Informatique")["teacher"], Value::Null);
    let salles = options["rooms"].as_array().expect("salles");
    assert_eq!(
        (&salles[0]["available"], uuid(&salles[0]["id"])),
        (&json!(false), occupee)
    );
    assert_eq!(
        (&salles[1]["available"], uuid(&salles[1]["id"])),
        (&json!(true), libre)
    );

    let ailleurs = essai.reussir("GET", &chemin(creneaux[1]), None).await;
    assert_eq!(cours_affiche(&ailleurs, "Mathématiques")["available"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_cloturee_n_est_plus_planifiable() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai.publier(ecole.classe_a).await;
    essai
        .executer(
            "UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1",
            &[],
        )
        .await;
    let (statut, refus) = essai
        .placer(ecole.classe_a, creneaux[1], ecole.cours_a[0], None)
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("YEAR_CLOSED"))
    );
    // Elle reste consultable.
    let vue = essai
        .reussir("GET", &format!("/classes/{}", ecole.classe_a), None)
        .await;
    assert_eq!(
        (&vue["editable"], &vue["status"]),
        (&json!(false), &json!("published"))
    );
}
