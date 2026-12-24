//! Publication, versions et notifications (US-09-03).

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::outils::{BASE, Essai, uuid};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn publier_conserve_l_ancienne_version_et_previent_les_personnes_concernees() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[2], None)
        .await;

    let bilan = essai
        .reussir("GET", &format!("/classes/{}/review", ecole.classe_a), None)
        .await;
    assert_eq!(
        (&bilan["ready"], &bilan["entry_count"]),
        (&json!(true), &json!(2))
    );
    assert_eq!(bilan["changes"]["added"].as_array().map(Vec::len), Some(2));
    // Deux enseignants ; le compte élève et le parent vérifié, une seule fois.
    assert_eq!(bilan["recipients"], json!({ "teachers": 2, "families": 2 }));

    let publiee = essai.publier(ecole.classe_a).await;
    assert_eq!(
        (&publiee["status"], &publiee["revision"]),
        (&json!("published"), &json!(1))
    );
    assert_eq!(publiee["notified"], json!({ "teachers": 2, "families": 2 }));
    assert_eq!(essai.banc.audits("timetable.published").await, 1);
    for compte in [
        &ecole.enseignant,
        &ecole.enseignant_b,
        &ecole.parent,
        &ecole.eleve,
    ] {
        let recues = essai.notifications(compte).await;
        assert_eq!(recues.len(), 1, "{}", compte.email);
        assert_eq!(recues[0].0, "Emploi du temps publié");
        assert!(recues[0].1.contains("1re Électronique A"));
    }
    assert!(essai.notifications(&essai.banc.directeur).await.is_empty());

    // Seul le cours de Mathématiques change : l'autre enseignant n'est pas
    // dérangé, les familles si.
    let deplace = essai
        .reussir(
            "PUT",
            &format!("/classes/{}/entries", ecole.classe_a),
            Some(
                json!({ "slot_id": creneaux[2], "class_subject_id": ecole.cours_a[0],
                         "from_slot_id": creneaux[0] }),
            ),
        )
        .await;
    assert_eq!(deplace["revision"], 2);
    let seconde = essai.publier(ecole.classe_a).await;
    assert_eq!(seconde["notified"], json!({ "teachers": 1, "families": 2 }));
    assert_eq!(
        essai.notifications(&ecole.enseignant).await[1].0,
        "Emploi du temps modifié"
    );
    assert_eq!(essai.notifications(&ecole.enseignant_b).await.len(), 1);
    assert_eq!(essai.notifications(&ecole.parent).await.len(), 2);

    let versions = essai
        .reussir("GET", &format!("/classes/{}/history", ecole.classe_a), None)
        .await;
    let etats: Vec<(&Value, &Value, &Value)> = versions["items"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| (&v["revision"], &v["status"], &v["entry_count"]))
        .collect();
    assert_eq!(
        etats,
        [
            (&json!(2), &json!("published"), &json!(2)),
            (&json!(1), &json!("archived"), &json!(2))
        ]
    );
    assert!(versions["items"][0]["published_by"]["label"].is_string());
    let premiere = essai
        .reussir(
            "GET",
            &format!("/classes/{}?revision=1", ecole.classe_a),
            None,
        )
        .await;
    assert_eq!(premiere["entries"][0]["start_time"], "08:00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_publication_est_refusee_tant_qu_il_reste_un_conflit() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    essai.affecter(ecole.cours_b[0], ecole.enseignant_id).await;
    // Deux brouillons incompatibles : le premier publié l'emporte.
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai
        .pose(ecole.classe_b, creneaux[0], ecole.cours_b[0], None)
        .await;
    essai.publier(ecole.classe_a).await;

    let bilan = essai
        .reussir("GET", &format!("/classes/{}/review", ecole.classe_b), None)
        .await;
    assert_eq!(
        (&bilan["ready"], &bilan["conflicts"][0]["blocking"]),
        (&json!(false), &json!(true))
    );
    let publier = format!("/classes/{}/publish", ecole.classe_b);
    let refus = essai
        .refuser(
            "POST",
            &publier,
            None,
            StatusCode::CONFLICT,
            "TIMETABLE_CONFLICT",
        )
        .await;
    assert_eq!(refus["data"]["conflicts"][0]["type"], "teacher");
    let brouillon = essai.brouillon(ecole.classe_b).await;
    assert_eq!(
        (&brouillon["status"], &brouillon["published"]),
        (&json!("draft"), &Value::Null)
    );
    assert_eq!(essai.banc.audits("timetable.published").await, 1);

    // Conflit levé : la publication passe.
    essai
        .reussir(
            "PUT",
            &format!("/classes/{}/entries", ecole.classe_b),
            Some(
                json!({ "slot_id": creneaux[1], "class_subject_id": ecole.cours_b[0],
                         "from_slot_id": creneaux[0] }),
            ),
        )
        .await;
    essai.reussir("POST", &publier, None).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_publications_simultanees_ne_creent_pas_de_conflit() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    essai.affecter(ecole.cours_b[0], ecole.enseignant_id).await;
    for (tour, creneau) in creneaux.iter().take(4).enumerate() {
        essai
            .pose(ecole.classe_a, *creneau, ecole.cours_a[0], None)
            .await;
        essai
            .pose(ecole.classe_b, *creneau, ecole.cours_b[0], None)
            .await;
        let chemin = |classe| format!("{BASE}/classes/{classe}/publish");
        let (chemin_a, chemin_b) = (chemin(ecole.classe_a), chemin(ecole.classe_b));
        let ((statut_a, a), (statut_b, b)) = tokio::join!(
            essai
                .banc
                .appeler("POST", &chemin_a, &essai.banc.directeur, None),
            essai
                .banc
                .appeler("POST", &chemin_b, &essai.banc.directeur, None),
        );
        let mut statuts = [statut_a, statut_b];
        statuts.sort();
        assert_eq!(
            statuts,
            [StatusCode::OK, StatusCode::CONFLICT],
            "tour {tour} : {a} {b}"
        );
        let refus = if statut_a == StatusCode::CONFLICT {
            &a
        } else {
            &b
        };
        assert_eq!(refus["code"], "TIMETABLE_CONFLICT");
        // Remise à zéro pour le tour suivant, à une autre heure.
        essai
            .executer("DELETE FROM timetables WHERE tenant_id = $1", &[])
            .await;
    }

    // La même classe publiée deux fois au même instant : une seule version.
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    let chemin = format!("{BASE}/classes/{}/publish", ecole.classe_a);
    let ((premier, a), (second, b)) = tokio::join!(
        essai
            .banc
            .appeler("POST", &chemin, &essai.banc.directeur, None),
        essai
            .banc
            .appeler("POST", &chemin, &essai.banc.directeur, None),
    );
    let mut statuts = [premier, second];
    statuts.sort();
    assert_eq!(statuts, [StatusCode::OK, StatusCode::CONFLICT], "{a} {b}");
    let refus = if premier == StatusCode::CONFLICT {
        &a
    } else {
        &b
    };
    assert_eq!(refus["code"], "NO_DRAFT");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_brouillon_absent_vide_ou_perime_ne_se_publie_pas() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let publier = format!("/classes/{}/publish", ecole.classe_a);
    essai
        .refuser("POST", &publier, None, StatusCode::CONFLICT, "NO_DRAFT")
        .await;
    let vue = essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai
        .refuser(
            "POST",
            &format!(
                "{publier}?version={}",
                vue["version"].as_i64().expect("version") + 1
            ),
            None,
            StatusCode::CONFLICT,
            "VERSION_CONFLICT",
        )
        .await;
    let entree = vue["entries"][0]["id"].as_str().expect("id");
    essai
        .reussir("DELETE", &format!("/entries/{entree}"), None)
        .await;
    essai
        .refuser(
            "POST",
            &publier,
            None,
            StatusCode::UNPROCESSABLE_ENTITY,
            "TIMETABLE_EMPTY",
        )
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_d_affectation_se_signale_puis_se_republie() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let lecture = format!("/classes/{}", ecole.classe_a);
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai.publier(ecole.classe_a).await;
    let etat = |vue: &Value| vue["classes"][0]["outdated"].clone();
    assert_eq!(etat(&essai.reussir("GET", "/overview", None).await), false);

    essai
        .affecter(ecole.cours_a[0], ecole.enseignant_b_id)
        .await;
    let vue = essai.reussir("GET", &lecture, None).await;
    assert_eq!(vue["issues"][0]["code"], "TEACHER_CHANGED");
    assert_eq!(
        uuid(&vue["entries"][0]["teacher"]["id"]),
        ecole.enseignant_id
    );
    assert_eq!(etat(&essai.reussir("GET", "/overview", None).await), true);

    // Le brouillon suivant prend l'enseignant actuel.
    let brouillon = essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[1], None)
        .await;
    assert_eq!(brouillon["issues"], json!([]));
    assert_eq!(
        uuid(&brouillon["entries"][0]["teacher"]["id"]),
        ecole.enseignant_b_id
    );
    let publiee = essai.publier(ecole.classe_a).await;
    // L'ancien et le nouvel enseignant sont prévenus.
    assert_eq!(publiee["notified"]["teachers"], 2);
    assert_eq!(etat(&essai.reussir("GET", "/overview", None).await), false);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_salle_ou_un_enseignant_retires_bloquent_la_publication() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], Some(salle))
        .await;
    essai
        .pose(ecole.classe_a, creneaux[1], ecole.cours_a[2], None)
        .await;
    essai
        .reussir(
            "PUT",
            &format!("/rooms/{salle}"),
            Some(json!({ "code": "S1", "name": "Salle S1", "active": false, "version": 1 })),
        )
        .await;
    essai.terminer_affectation(ecole.cours_a[2]).await;
    let refus = essai
        .refuser(
            "POST",
            &format!("/classes/{}/publish", ecole.classe_a),
            None,
            StatusCode::UNPROCESSABLE_ENTITY,
            "TIMETABLE_INVALID",
        )
        .await;
    let codes: Vec<&Value> = refus["data"]["issues"]
        .as_array()
        .expect("anomalies")
        .iter()
        .map(|a| &a["code"])
        .collect();
    assert_eq!(
        codes,
        [&json!("ROOM_INACTIVE"), &json!("COURSE_WITHOUT_TEACHER")]
    );
}
