//! Préinscription : un dossier incomplet attend, se confirme ou s'abandonne
//! (FR-STD-005). Que les préinscrits ne comptent ni dans l'effectif, ni à l'appel,
//! ni à la facturation se vérifie sur l'application entière :
//! `api/tests/preinscription.rs`.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{banc, creer, dernier_audit, id, noms, nouvel_eleve, refuse};

const INSCRIPTIONS: &str = "/api/v1/enrollments";

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_dossier_incomplet_se_preinscrit_puis_se_confirme() {
    let (banc, ecole) = banc().await;
    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["draft"] = json!(true);
    // Une préinscription vise une classe.
    refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    saisie["class_id"] = json!(ecole.classe_a);
    let eleve = creer(&banc, saisie).await;
    let preinscription = &eleve["enrollments"][0];
    assert_eq!(preinscription["status"], "draft");
    assert_eq!(eleve["current_enrollment"], Value::Null);
    // Son parcours dans la classe n'a pas commencé.
    assert_eq!(preinscription["class_history"], json!([]));
    assert_eq!(banc.audits("enrollment.draft_created").await, 1);
    assert_eq!(banc.audits("enrollment.created").await, 0);

    // Les listes la montrent à part.
    let lire = async |chemin: &str| {
        let (statut, corps) = banc.appeler("GET", chemin, &banc.directeur, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    };
    let preinscrits = lire("/api/v1/students?enrolled=draft").await;
    assert_eq!(noms(&preinscrits), ["Ilunga Élodie"]);
    assert_eq!(
        preinscrits["items"][0]["draft_enrollment"]["class"]["id"],
        json!(ecole.classe_a)
    );
    assert_eq!(preinscrits["items"][0]["class"], Value::Null);
    assert_eq!(lire("/api/v1/students?enrolled=false").await["total"], 0);
    // Les préinscrits d'une classe : le filtre suit la classe prévue.
    for (classe, attendus) in [(ecole.classe_a, 1), (ecole.classe_b, 0)] {
        let liste = lire(&format!(
            "/api/v1/students?enrolled=draft&class_id={classe}"
        ))
        .await;
        assert_eq!(liste["total"], attendus, "{liste}");
    }
    let inscrits = lire(&format!("/api/v1/students?class_id={}", ecole.classe_a)).await;
    assert_eq!(inscrits["total"], ecole.eleves_a.len());
    assert_eq!(
        lire(&format!("{INSCRIPTIONS}?status=draft")).await["total"],
        1
    );

    // Confirmée dans une autre classe de l'année, avec ses contrôles habituels.
    let ligne = id(&preinscription["id"]);
    let confirmer = format!("{INSCRIPTIONS}/{ligne}/confirm");
    sqlx::query("UPDATE classes SET capacity = 2 WHERE id = $1")
        .bind(ecole.classe_b)
        .execute(&banc.admin)
        .await
        .expect("capacité");
    let mut corps = json!({ "class_id": ecole.classe_b, "version": 1 });
    refuse(
        &banc,
        "POST",
        &confirmer,
        &banc.directeur,
        Some(corps.clone()),
        (StatusCode::CONFLICT, "CLASS_FULL"),
    )
    .await;
    corps["confirm_capacity"] = json!(true);
    corps["version"] = json!(7);
    refuse(
        &banc,
        "POST",
        &confirmer,
        &banc.directeur,
        Some(corps.clone()),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;
    corps["version"] = json!(1);
    let (statut, confirmee) = banc
        .appeler("POST", &confirmer, &banc.directeur, Some(corps.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{confirmee}");
    assert_eq!(
        (&confirmee["status"], &confirmee["id"]),
        (&json!("active"), &json!(ligne))
    );
    assert_eq!(confirmee["class"]["id"], json!(ecole.classe_b));
    let (avant, apres) = dernier_audit(&banc, "enrollment.confirmed").await;
    assert_eq!(avant.expect("avant")["status"], "draft");
    assert_eq!(apres.expect("après")["class_id"], json!(ecole.classe_b));
    let fiche = lire(&format!("/api/v1/students/{}", id(&eleve["id"]))).await;
    assert_eq!(
        fiche["current_enrollment"]["class_history"][0]["class"]["id"],
        json!(ecole.classe_b)
    );
    corps["version"] = json!(2);
    refuse(
        &banc,
        "POST",
        &confirmer,
        &banc.directeur,
        Some(corps),
        (StatusCode::CONFLICT, "ENROLLMENT_NOT_DRAFT"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_preinscription_s_abandonne_avec_son_motif() {
    let (banc, ecole) = banc().await;
    let eleve = id(&creer(&banc, nouvel_eleve("Ilunga", "Élodie")).await["id"]);
    let saisie = json!({ "student_id": eleve, "class_id": ecole.classe_a, "draft": true });
    let preinscrire = async || {
        let (statut, corps) = banc
            .appeler("POST", INSCRIPTIONS, &banc.directeur, Some(saisie.clone()))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        assert_eq!(corps["status"], "draft");
        id(&corps["id"])
    };
    let premiere = preinscrire().await;
    // Une seule par année, et aucune action d'une inscription en cours.
    refuse(
        &banc,
        "POST",
        INSCRIPTIONS,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "ALREADY_PRE_ENROLLED"),
    )
    .await;
    refuse(
        &banc,
        "POST",
        &format!("{INSCRIPTIONS}/{premiere}/withdraw"),
        &banc.directeur,
        Some(json!({ "reason": "Départ" })),
        (StatusCode::CONFLICT, "ENROLLMENT_NOT_ACTIVE"),
    )
    .await;
    let abandon = format!("{INSCRIPTIONS}/{premiere}/abandon");
    refuse(
        &banc,
        "POST",
        &abandon,
        &banc.directeur,
        Some(json!({})),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    let (statut, abandonnee) = banc
        .appeler(
            "POST",
            &abandon,
            &banc.directeur,
            Some(json!({ "reason": "La famille a choisi une autre école", "version": 1 })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{abandonnee}");
    assert_eq!(abandonnee["status"], "archived");
    assert_eq!(
        abandonnee["exit_reason"],
        "La famille a choisi une autre école"
    );
    assert_eq!(banc.audits("enrollment.abandoned").await, 1);
    refuse(
        &banc,
        "POST",
        &abandon,
        &banc.directeur,
        Some(json!({ "reason": "Encore" })),
        (StatusCode::CONFLICT, "ENROLLMENT_NOT_DRAFT"),
    )
    .await;

    // La famille revient : nouvelle préinscription, puis inscription directe. Elle
    // devient l'inscription, sans doublon.
    let seconde = preinscrire().await;
    let (statut, corps) = banc
        .appeler(
            "POST",
            INSCRIPTIONS,
            &banc.directeur,
            Some(json!({ "student_id": eleve, "class_id": ecole.classe_b })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(
        (id(&corps["id"]), &corps["status"]),
        (seconde, &json!("active"))
    );
    refuse(
        &banc,
        "POST",
        INSCRIPTIONS,
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "ALREADY_ENROLLED"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn archiver_un_eleve_abandonne_sa_preinscription() {
    let (banc, ecole) = banc().await;
    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["class_id"] = json!(ecole.classe_a);
    saisie["draft"] = json!(true);
    let eleve = id(&creer(&banc, saisie).await["id"]);
    let (statut, archive) = banc
        .appeler(
            "POST",
            &format!("/api/v1/students/{eleve}/archive"),
            &banc.directeur,
            Some(json!({ "reason": "Dossier jamais complété" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{archive}");
    assert_eq!(archive["enrollments"][0]["status"], "archived");
    assert_eq!(banc.audits("enrollment.abandoned").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_preinscrit_n_est_montre_qu_a_ceux_qui_s_en_occupent() {
    let (banc, ecole) = banc().await;
    // Un directeur limité à la classe A y préinscrit un élève, et garde sa fiche.
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["class_id"] = json!(ecole.classe_a);
    saisie["draft"] = json!(true);
    let (statut, eleve) = banc
        .appeler("POST", "/api/v1/students", &limite, Some(saisie))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{eleve}");
    let fiche = format!("/api/v1/students/{}", id(&eleve["id"]));
    let preinscription = id(&eleve["enrollments"][0]["id"]);
    let (statut, _) = banc.appeler("GET", &fiche, &limite, None).await;
    assert_eq!(statut, StatusCode::OK);
    let (_, liste) = banc
        .appeler("GET", "/api/v1/students?enrolled=draft", &limite, None)
        .await;
    assert_eq!(liste["total"], 1);
    // Compléter le dossier, c'est aussi joindre et corriger son tuteur.
    let (_, familles) = banc
        .appeler("GET", "/api/v1/guardians?q=Ilunga", &limite, None)
        .await;
    let mere = &familles["items"][0];
    assert_eq!(mere["children"][0]["student"]["id"], eleve["id"]);
    let tutrice = format!("/api/v1/guardians/{}", id(&mere["id"]));
    let (statut, corrigee) = banc
        .appeler(
            "PUT",
            &tutrice,
            &limite,
            Some(json!({
                "last_name": "Ilunga", "first_name": "Mère de Élodie", "phone": "0812345679",
                "version": 1,
            })),
        )
        .await;
    assert_eq!(
        (statut, &corrigee["phone"]),
        (StatusCode::OK, &json!("+243812345679")),
        "{corrigee}"
    );

    // L'enseignant de la classe n'a pas encore cet élève.
    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND");
    refuse(&banc, "GET", &fiche, &ecole.enseignant, None, absent).await;
    let limite_b = banc.compte_limite("DIRECTEUR", ecole.classe_b).await;
    refuse(&banc, "GET", &tutrice, &limite_b, None, absent).await;
    let (_, liste) = banc
        .appeler("GET", "/api/v1/students", &ecole.enseignant, None)
        .await;
    assert_eq!(liste["total"], 4);

    // Le compte de l'élève ne voit pas la préinscription, ni son abandon.
    let compte = banc.compte("ELEVE").await;
    sqlx::query("UPDATE persons SET user_id = $2 WHERE id = $1")
        .bind(id(&eleve["person_id"]))
        .bind(compte.user_id)
        .execute(&banc.admin)
        .await
        .expect("compte de l'élève");
    let (statut, vue) = banc.appeler("GET", &fiche, &compte, None).await;
    assert_eq!(
        (statut, &vue["enrollments"]),
        (StatusCode::OK, &json!([])),
        "{vue}"
    );
    let (_, siennes) = banc
        .appeler(
            "GET",
            &format!("{INSCRIPTIONS}?year_id={}", ecole.annee),
            &compte,
            None,
        )
        .await;
    assert_eq!(siennes["total"], 0);

    // Confirmer et abandonner exigent leur droit, dans sa classe, dans son école.
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN");
    let (_, voisin) = banc.autre_etablissement().await;
    let inconnue = format!("{INSCRIPTIONS}/{}", Uuid::now_v7());
    for action in ["confirm", "abandon"] {
        let chemin = format!("{INSCRIPTIONS}/{preinscription}/{action}");
        let corps = Some(json!({ "reason": "Test" }));
        refuse(
            &banc,
            "POST",
            &chemin,
            &ecole.enseignant,
            corps.clone(),
            interdit,
        )
        .await;
        refuse(&banc, "POST", &chemin, &compte, corps.clone(), interdit).await;
        refuse(&banc, "POST", &chemin, &limite_b, corps.clone(), absent).await;
        refuse(&banc, "POST", &chemin, &voisin, corps.clone(), absent).await;
        let ailleurs = format!("{inconnue}/{action}");
        refuse(&banc, "POST", &ailleurs, &banc.directeur, corps, absent).await;
    }
    let (statut, confirmee) = banc
        .appeler(
            "POST",
            &format!("{INSCRIPTIONS}/{preinscription}/confirm"),
            &limite,
            Some(json!({})),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{confirmee}");
    let (_, liste) = banc
        .appeler("GET", "/api/v1/students", &ecole.enseignant, None)
        .await;
    assert_eq!(liste["total"], 5);
}
