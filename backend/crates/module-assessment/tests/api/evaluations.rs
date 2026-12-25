//! US-11-02 : création, modification et suppression des évaluations.

use axum::http::StatusCode;
use serde_json::json;

use crate::commun::{Contexte, champs, identifiant};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_gere_les_evaluations_de_ses_cours() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let maths = contexte.ecole.cours_a[0];
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/evaluations",
            enseignant,
            Some(contexte.evaluation(maths)),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let id = identifiant(&corps, "id");
    assert_eq!(corps["class"]["display_name"], "1re Électronique A");
    assert_eq!(corps["subject"]["name"], "Mathématiques");
    assert_eq!(corps["period"]["name"], "Période 1");
    assert_eq!(corps["category"]["kind"], "continuous");
    assert_eq!(corps["max_score"], "20.00");
    assert_eq!(corps["status"], "open");
    assert_eq!(corps["editable"], true);
    assert_eq!(
        [
            &corps["entered_count"],
            &corps["student_count"],
            &corps["missing_count"]
        ],
        [&json!(0), &json!(4), &json!(4)]
    );

    let chemin = format!("/evaluations/{id}");
    let modification = json!({
        "title": "Devoir 1", "category_id": contexte.categories[0],
        "evaluation_date": "2026-10-12", "max_score": 30, "weight": "2", "version": 1,
    });
    let (statut, corps) = contexte
        .appeler("PUT", &chemin, enseignant, Some(modification.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["title"], "Devoir 1");
    assert_eq!(
        (corps["max_score"].as_str(), corps["version"].as_i64()),
        (Some("30.00"), Some(2))
    );
    let (statut, corps) = contexte
        .appeler("PUT", &chemin, enseignant, Some(modification))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("VERSION_CONFLICT"))
    );

    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!(
                "/evaluations?class_subject_id={maths}&period_id={}",
                contexte.ecole.periodes[0]
            ),
            enseignant,
            None,
        )
        .await;
    assert_eq!((statut, corps["total"].as_i64()), (StatusCode::OK, Some(1)));
    assert_eq!(corps["items"][0]["id"], json!(id));

    contexte.noter(enseignant, id, &["12"]).await;
    let (statut, corps) = contexte.appeler("DELETE", &chemin, enseignant, None).await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("EVALUATION_HAS_MARKS"))
    );
    let vide = contexte
        .creer(enseignant, maths, json!({ "title": "Erreur" }))
        .await;
    let (statut, _) = contexte
        .appeler("DELETE", &format!("/evaluations/{vide}"), enseignant, None)
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let (statut, _) = contexte
        .appeler("GET", &format!("/evaluations/{vide}"), enseignant, None)
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);

    for (action, nombre) in [
        ("evaluation.created", 2),
        ("evaluation.updated", 1),
        ("evaluation.deleted", 1),
    ] {
        assert_eq!(contexte.banc.audits(action).await, nombre, "{action}");
    }
    let (avant, apres) = contexte.audit("evaluation.updated").await;
    assert_eq!(
        (&avant["title"], &apres["title"]),
        (&json!("Interrogation 1"), &json!("Devoir 1"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_maximum_ne_descend_pas_sous_une_note_saisie() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let id = contexte
        .creer(enseignant, contexte.ecole.cours_a[0], json!({}))
        .await;
    contexte.noter(enseignant, id, &["17.5"]).await;
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &format!("/evaluations/{id}"),
            enseignant,
            Some(json!({
                "title": "Interrogation 1", "category_id": contexte.categories[0],
                "evaluation_date": "2026-10-05", "max_score": "15", "version": 1,
            })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("MARK_OUT_OF_RANGE"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_invalide_rend_toutes_ses_erreurs() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let maths = contexte.ecole.cours_a[0];
    let mut corps = contexte.evaluation(maths);
    corps["title"] = json!("  ");
    corps["max_score"] = json!("0");
    corps["weight"] = json!("1.234");
    corps["evaluation_date"] = json!("2027-03-01");
    corps["category_id"] = json!(contexte.ecole.grade);
    let (statut, corps) = contexte
        .appeler("POST", "/evaluations", enseignant, Some(corps))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("VALIDATION_ERROR"))
    );
    assert_eq!(
        champs(&corps),
        [
            "title",
            "max_score",
            "weight",
            "evaluation_date",
            "category_id"
        ]
    );

    // Des travaux journaliers se rattachent à une période, pas au semestre.
    let mut corps = contexte.evaluation(maths);
    corps["period_id"] = json!(contexte.ecole.semestres[0]);
    let (statut, corps) = contexte
        .appeler("POST", "/evaluations", enseignant, Some(corps))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(champs(&corps), ["period_id"]);
    // L'examen, lui, porte sur le semestre.
    contexte
        .creer(
            enseignant,
            maths,
            json!({
                "title": "Examen", "period_id": contexte.ecole.semestres[0],
                "category_id": contexte.categories[1], "evaluation_date": "2027-01-20",
            }),
        )
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_evaluation_exige_un_bareme_et_une_periode_ouverte() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let maths = contexte.ecole.cours_a[0];
    for (change, code) in [
        (
            json!({ "category_id": contexte.categories[2] }),
            "REMEDIAL_DISABLED",
        ),
        (
            json!({ "period_id": contexte.ecole.periodes[2], "evaluation_date": "2027-03-01" }),
            "GRADE_PERIOD_LOCKED",
        ),
    ] {
        let mut corps = contexte.evaluation(maths);
        for (cle, valeur) in change.as_object().expect("objet") {
            corps[cle] = valeur.clone();
        }
        let (statut, corps) = contexte
            .appeler("POST", "/evaluations", enseignant, Some(corps))
            .await;
        assert_eq!(
            (statut, corps["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(code)),
            "{corps}"
        );
    }
    contexte
        .executer(
            "UPDATE assessment_schemes SET active = false WHERE tenant_id = $1",
            &[],
        )
        .await;
    let (_, corps) = contexte
        .appeler(
            "POST",
            "/evaluations",
            enseignant,
            Some(contexte.evaluation(maths)),
        )
        .await;
    assert_eq!(corps["code"], "SCHEME_MISSING");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_reste_dans_ses_cours_et_un_titulaire_ne_fait_que_lire() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    // Informatique en A est donnée par l'autre enseignant.
    let (statut, _) = contexte
        .appeler(
            "POST",
            "/evaluations",
            &ecole.enseignant,
            Some(contexte.evaluation(ecole.cours_a[2])),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "cours d'un collègue");
    let (statut, _) = contexte
        .appeler(
            "POST",
            "/evaluations",
            &ecole.enseignant_b,
            Some(contexte.evaluation(ecole.cours_b[0])),
        )
        .await;
    assert_eq!(
        statut,
        StatusCode::FORBIDDEN,
        "titulaire de B sans ce cours"
    );

    let en_b = contexte
        .creer(&contexte.banc.directeur, ecole.cours_b[0], json!({}))
        .await;
    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!("/evaluations/{en_b}"),
            &ecole.enseignant_b,
            None,
        )
        .await;
    assert_eq!(
        (statut, &corps["editable"]),
        (StatusCode::OK, &json!(false))
    );
    let (statut, _) = contexte
        .appeler(
            "GET",
            &format!("/evaluations/{en_b}"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    for methode in ["PUT", "DELETE"] {
        let corps = (methode == "PUT").then(|| {
            json!({
                "title": "X", "category_id": contexte.categories[0],
                "evaluation_date": "2026-10-05", "max_score": "20", "version": 1,
            })
        });
        let (statut, _) = contexte
            .appeler(
                methode,
                &format!("/evaluations/{en_b}"),
                &ecole.enseignant_b,
                corps,
            )
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} par le titulaire");
    }

    let (_, corps) = contexte
        .appeler("GET", "/courses", &ecole.enseignant, None)
        .await;
    let cours: Vec<_> = corps["items"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|c| {
            (
                c["subject"]["name"].as_str().unwrap(),
                c["can_create"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(cours, [("Français", true), ("Mathématiques", true)]);
    let (_, corps) = contexte
        .appeler("GET", "/courses", &ecole.enseignant_b, None)
        .await;
    let cours: Vec<_> = corps["items"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|c| {
            (
                c["class"]["display_name"].as_str().unwrap(),
                c["subject"]["name"].as_str().unwrap(),
                c["can_create"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        cours,
        [
            ("1re Électronique A", "Informatique", true),
            ("1re Électronique B", "Français", false),
            ("1re Électronique B", "Informatique", false),
            ("1re Électronique B", "Mathématiques", false),
        ]
    );
    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!("/courses/{}", ecole.cours_a[0]),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps["scheme"]["categories"][0]["max_score"], "20.00");
    assert_eq!(corps["periods"][1]["open"], true);
    assert_eq!(corps["coefficient"], "2.00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_familles_et_les_autres_etablissements_ne_voient_aucune_evaluation() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let id = contexte
        .publiee(ecole.cours_a[0], &["12", "13", "14", "15"], json!({}))
        .await;
    let chemin = format!("/evaluations/{id}");
    for compte in [&ecole.parent, &ecole.eleve] {
        let (statut, corps) = contexte.appeler("GET", "/evaluations", compte, None).await;
        assert_eq!((statut, corps["total"].as_i64()), (StatusCode::OK, Some(0)));
        let (_, corps) = contexte.appeler("GET", "/courses", compte, None).await;
        assert_eq!(corps["items"], json!([]));
        for route in [chemin.clone(), format!("{chemin}/marks")] {
            let (statut, _) = contexte.appeler("GET", &route, compte, None).await;
            assert_eq!(statut, StatusCode::NOT_FOUND, "{route}");
        }
        let (statut, _) = contexte
            .appeler(
                "POST",
                "/evaluations",
                compte,
                Some(contexte.evaluation(ecole.cours_a[0])),
            )
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
        let (statut, _) = contexte.appeler("DELETE", &chemin, compte, None).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    let (_, etranger) = contexte.banc.autre_etablissement().await;
    for (methode, route, corps) in [
        ("GET", chemin.clone(), None),
        ("GET", format!("{chemin}/marks"), None),
        ("GET", format!("/courses/{}", ecole.cours_a[0]), None),
        ("DELETE", chemin.clone(), None),
        ("POST", format!("{chemin}/publish"), None),
        (
            "PUT",
            format!("{chemin}/marks"),
            Some(json!({ "marks": contexte.lignes(&["1"]) })),
        ),
        (
            "POST",
            "/evaluations".into(),
            Some(contexte.evaluation(ecole.cours_a[0])),
        ),
    ] {
        let (statut, _) = contexte.appeler(methode, &route, &etranger, corps).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{methode} {route}");
    }
    let sans_role = contexte.banc.compte_sans_role().await;
    let (statut, _) = contexte
        .appeler("GET", "/evaluations", &sans_role, None)
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_trace_d_une_suppression_dit_de_quel_cours() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let id = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let (statut, corps) = contexte
        .appeler(
            "DELETE",
            &format!("/evaluations/{id}"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT, "{corps}");
    let (avant, _) = contexte.audit("evaluation.deleted").await;
    assert_eq!(avant["class_subject_id"], json!(ecole.cours_a[0]));
}
