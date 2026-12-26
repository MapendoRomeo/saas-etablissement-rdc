//! Une préinscription ne compte nulle part avant d'être confirmée (FR-STD-005) : ni
//! dans l'effectif, ni à l'appel, ni à la facturation. Vérifié sur l'application
//! telle qu'elle est servie, où ces trois modules se croisent.

mod commun;

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Ecole};

use commun::banc;

/// Effectif de la classe, élèves appelés, et élèves à facturer.
async fn compter(banc: &Banc, ecole: &Ecole, appel: &str) -> [usize; 3] {
    let lire = async |methode: &str, chemin: &str, corps: Option<Value>| {
        let (statut, recu) = banc.appeler(methode, chemin, &banc.directeur, corps).await;
        assert!(statut.is_success(), "{chemin} : {recu}");
        recu
    };
    let classe = lire(
        "GET",
        &format!("/api/v1/academics/classes/{}", ecole.classe_a),
        None,
    )
    .await;
    let feuille = lire("GET", appel, None).await;
    let factures = lire(
        "POST",
        "/api/v1/finance/invoices/batch/preview",
        Some(json!({ "class_id": ecole.classe_a })),
    )
    .await;
    let nombre = |valeur: &Value| {
        valeur
            .as_u64()
            .and_then(|nombre| usize::try_from(nombre).ok())
            .unwrap_or_else(|| panic!("nombre attendu : {valeur}"))
    };
    [
        nombre(&classe["student_count"]),
        feuille["records"].as_array().expect("élèves appelés").len(),
        nombre(&factures["student_count"]),
    ]
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_preinscrit_ne_compte_qu_une_fois_confirme() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (statut, feuille) = banc
        .appeler(
            "POST",
            "/api/v1/attendance/sessions",
            &banc.directeur,
            Some(json!({ "class_id": ecole.classe_a, "date": "2026-10-05" })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{feuille}");
    let appel = format!(
        "/api/v1/attendance/sessions/{}",
        feuille["id"].as_str().expect("feuille")
    );
    let avant = compter(&banc, &ecole, &appel).await;
    assert_eq!(avant, [ecole.eleves_a.len(); 3]);

    let (statut, eleve) = banc
        .appeler(
            "POST",
            "/api/v1/students",
            &banc.directeur,
            Some(json!({
                "last_name": "Ilunga", "first_name": "Élodie", "gender": "F",
                "birth_date": "2012-03-14", "class_id": ecole.classe_a,
                "enrollment_date": "2026-09-07", "draft": true,
                "guardians": [{
                    "last_name": "Ilunga", "first_name": "Rose", "gender": "F",
                    "phone": "0812345678", "relationship_type": "mother",
                }],
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{eleve}");
    let preinscription = &eleve["enrollments"][0];
    assert_eq!(preinscription["status"], "draft", "{eleve}");
    assert_eq!(compter(&banc, &ecole, &appel).await, avant);

    let (statut, confirmee) = banc
        .appeler(
            "POST",
            &format!(
                "/api/v1/enrollments/{}/confirm",
                preinscription["id"].as_str().expect("inscription")
            ),
            &banc.directeur,
            Some(json!({ "enrollment_date": "2026-09-07" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{confirmee}");
    assert_eq!(
        compter(&banc, &ecole, &appel).await,
        avant.map(|nombre| nombre + 1)
    );
}
