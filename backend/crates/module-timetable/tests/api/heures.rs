//! Heures prévues : signaler le dépassement, ou bloquer la publication si l'école
//! l'exige (BR-TTB-05, FR-TTB-004).

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::outils::Essai;

const REGLAGES: &str = "/settings";

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_depassement_se_signale_ou_bloque_la_publication_selon_l_ecole() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    // Deux heures prévues, trois placées.
    essai
        .executer(
            "UPDATE class_subjects SET weekly_hours_override = 2 WHERE tenant_id = $1 AND id = $2",
            &[ecole.cours_a[0]],
        )
        .await;
    for creneau in &creneaux[..3] {
        essai
            .pose(ecole.classe_a, *creneau, ecole.cours_a[0], None)
            .await;
    }
    let bilan = format!("/classes/{}/review", ecole.classe_a);
    let publier = format!("/classes/{}/publish", ecole.classe_a);

    // Sans choix de l'école : signalé, et publiable.
    assert_eq!(
        essai.reussir("GET", REGLAGES, None).await,
        json!({ "hours_policy": "warn", "version": 0 })
    );
    let avant = essai.reussir("GET", &bilan, None).await;
    assert_eq!(
        (&avant["ready"], &avant["hours"]["blocking"]),
        (&json!(true), &json!(false))
    );
    let depassement = &avant["hours"]["exceeded"][0];
    assert_eq!(
        depassement["message"],
        "3 h placées en Mathématiques, pour 2 h prévues."
    );

    // L'école l'exige : la publication est refusée et dit quel cours réduire.
    let regle = essai
        .reussir(
            "PUT",
            REGLAGES,
            Some(json!({ "hours_policy": "block", "version": 0 })),
        )
        .await;
    assert_eq!(regle, json!({ "hours_policy": "block", "version": 1 }));
    assert_eq!(essai.banc.audits("timetable.settings_saved").await, 1);
    let apres = essai.reussir("GET", &bilan, None).await;
    assert_eq!(
        (&apres["ready"], &apres["hours"]["blocking"]),
        (&json!(false), &json!(true))
    );
    let refus = essai
        .refuser(
            "POST",
            &publier,
            None,
            StatusCode::UNPROCESSABLE_ENTITY,
            "HOURS_EXCEEDED",
        )
        .await;
    assert_eq!(
        refus["details"],
        json!(["3 h placées en Mathématiques, pour 2 h prévues."])
    );
    assert_eq!(essai.banc.audits("timetable.published").await, 0);

    // Une heure retirée, et l'emploi du temps se publie.
    let brouillon = essai.brouillon(ecole.classe_a).await;
    let entree = brouillon["entries"][2]["id"].as_str().expect("cours");
    essai
        .reussir("DELETE", &format!("/entries/{entree}"), None)
        .await;
    essai.publier(ecole.classe_a).await;
}

/// L'emploi du temps publié s'allonge avec ses créneaux : la règle vaut aussi là.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn allonger_un_creneau_publie_ne_contourne_pas_le_blocage() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    essai
        .executer(
            "UPDATE class_subjects SET weekly_hours_override = 1 WHERE tenant_id = $1 AND id = $2",
            &[ecole.cours_a[0]],
        )
        .await;
    essai
        .pose(ecole.classe_a, creneaux[2], ecole.cours_a[0], None)
        .await;
    essai.publier(ecole.classe_a).await;
    let regle = |politique: &str, version: i64| {
        Some(json!({ "hours_policy": politique, "version": version }))
    };
    essai.reussir("PUT", REGLAGES, regle("block", 0)).await;

    // De 50 à 100 minutes : une séance double, pour une seule heure prévue.
    let chemin = format!("/slots/{}", creneaux[2]);
    let jusqu_a = |fin: &str| {
        Some(json!({
            "education_level_id": null, "day_of_week": 1, "start_time": "10:00",
            "end_time": fin, "label": "3e heure", "version": 1,
        }))
    };
    let refus = essai
        .refuser(
            "PUT",
            &chemin,
            jusqu_a("11:40"),
            StatusCode::UNPROCESSABLE_ENTITY,
            "HOURS_EXCEEDED",
        )
        .await;
    assert_eq!(
        refus["details"],
        json!(["1re Électronique A : 2 h placées en Mathématiques, pour 1 h prévue."])
    );
    // L'école qui signale sans bloquer change ses horaires librement.
    essai.reussir("PUT", REGLAGES, regle("warn", 1)).await;
    let allonge = essai.reussir("PUT", &chemin, jusqu_a("11:40")).await;
    assert_eq!(allonge["end_time"], "11:40");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_regle_des_heures_a_une_version_et_reste_a_son_ecole() {
    let essai = Essai::nouveau().await;
    let bloquer = |version: i64| Some(json!({ "hours_policy": "block", "version": version }));
    // Une version qui n'existe pas encore, puis deux personnes en même temps.
    essai
        .refuser(
            "PUT",
            REGLAGES,
            bloquer(3),
            StatusCode::CONFLICT,
            "VERSION_CONFLICT",
        )
        .await;
    essai.reussir("PUT", REGLAGES, bloquer(0)).await;
    essai
        .refuser(
            "PUT",
            REGLAGES,
            Some(json!({ "hours_policy": "warn", "version": 0 })),
            StatusCode::CONFLICT,
            "VERSION_CONFLICT",
        )
        .await;
    essai
        .refuser(
            "PUT",
            REGLAGES,
            Some(json!({ "hours_policy": "ignorer", "version": 1 })),
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        )
        .await;

    // Un rôle limité à une classe ne décide pas pour l'école ; un parent ne lit pas.
    let limite = essai
        .banc
        .compte_limite("DIRECTEUR", essai.ecole.classe_a)
        .await;
    for (methode, compte, corps) in [
        ("PUT", &limite, bloquer(1)),
        ("PUT", &essai.ecole.enseignant, bloquer(1)),
        ("GET", &essai.ecole.parent, None),
    ] {
        let (statut, reponse) = essai.appel(methode, REGLAGES, compte, corps).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} : {reponse}");
    }
    let (_, voisin) = essai.banc.autre_etablissement().await;
    let (statut, sienne) = essai.appel("GET", REGLAGES, &voisin, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(sienne["hours_policy"], Value::from("warn"));
}
