//! US-11-01 : catégories, barèmes, appréciations et règles de décision.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::commun::{Contexte, champs, details, eleve, identifiant};

fn bareme(contexte: &Contexte) -> Value {
    json!({
        "grade_id": contexte.ecole.grade, "pass_threshold": "50", "maxima_scheme": "10_10_20_40",
        "absence_rule": "exclude",
        "categories": [
            { "category_id": contexte.categories[0], "max_score": "10" },
            { "category_id": contexte.categories[1], "max_score": 20 },
        ],
    })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_direction_configure_la_notation_et_tout_est_audite() {
    let contexte = Contexte::nouveau().await;
    let directeur = &contexte.banc.directeur;
    let (statut, corps) = contexte
        .appeler("GET", "/categories", directeur, None)
        .await;
    assert_eq!(statut, StatusCode::OK);
    let codes: Vec<_> = corps["items"]
        .as_array()
        .expect("catégories")
        .iter()
        .map(|c| (c["code"].as_str().unwrap(), c["sequence"].as_i64().unwrap()))
        .collect();
    assert_eq!(codes, [("TJ", 1), ("EX", 2), ("REP", 3)]);

    let (_, corps) = contexte.appeler("GET", "/schemes", directeur, None).await;
    let configure = &corps["items"][0];
    assert_eq!(configure["grade"]["name"], "1re année secondaire");
    assert_eq!(configure["categories"][0]["max_score"], "20.00");
    assert_eq!(configure["locked"], false);

    let (statut, vide) = contexte
        .appeler("GET", "/appreciations", directeur, None)
        .await;
    assert_eq!(
        (statut, vide["version"].as_i64()),
        (StatusCode::OK, Some(0))
    );
    let echelle = json!({ "version": 0, "items": [
        { "min_percentage": "70", "max_percentage": "100", "label": "Très bien" },
        { "min_percentage": 0, "max_percentage": "50", "label": "Insuffisant" },
        { "min_percentage": "50", "max_percentage": "70", "label": "Bien" },
    ] });
    let (statut, corps) = contexte
        .appeler("PUT", "/appreciations", directeur, Some(echelle.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["items"][0]["label"], "Insuffisant");
    // Remplacée entre-temps : la seconde saisie n'écrase rien.
    let (statut, corps) = contexte
        .appeler("PUT", "/appreciations", directeur, Some(echelle))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("VERSION_CONFLICT"))
    );

    let regle = json!({
        "name": "Délibération", "grade_id": contexte.ecole.grade, "pass_percentage": "50",
        "conditions": { "min_subject_percentage": "50", "max_failed_subjects": 2,
                        "conditional_min_percentage": "45" },
        "decision_labels": { "passed": "Réussit", "failed": "Double", "conditional": "À délibérer" },
    });
    let (statut, corps) = contexte
        .appeler("POST", "/decision-rules", directeur, Some(regle.clone()))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["conditions"]["max_failed_subjects"], 2);
    let id = identifiant(&corps, "id");
    let (statut, corps) = contexte
        .appeler("POST", "/decision-rules", directeur, Some(regle.clone()))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("DECISION_RULE_EXISTS"))
    );
    let mut modifiee = regle;
    modifiee["pass_percentage"] = json!("55");
    modifiee["version"] = json!(1);
    let chemin = format!("/decision-rules/{id}");
    let (statut, corps) = contexte
        .appeler("PUT", &chemin, directeur, Some(modifiee.clone()))
        .await;
    assert_eq!(
        (statut, corps["version"].as_i64()),
        (StatusCode::OK, Some(2))
    );
    let (statut, _) = contexte
        .appeler("PUT", &chemin, directeur, Some(modifiee))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);

    for (action, nombre) in [
        ("grading.category_saved", 3),
        ("grading.scheme_saved", 1),
        ("grading.appreciation_saved", 1),
        ("grading.decision_rule_saved", 2),
    ] {
        assert_eq!(contexte.banc.audits(action).await, nombre, "{action}");
    }
    let (avant, apres) = contexte.audit("grading.decision_rule_saved").await;
    assert_eq!(avant["pass_percentage"], "50.00");
    assert_eq!(apres["pass_percentage"], "55.00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_configuration_incoherente_est_refusee_avec_chaque_erreur() {
    let contexte = Contexte::nouveau().await;
    let directeur = &contexte.banc.directeur;
    let mut trop = bareme(&contexte);
    trop["section_id"] = json!(contexte.ecole.section);
    trop["categories"][0]["max_score"] = json!("12");
    let (statut, corps) = contexte
        .appeler("POST", "/schemes", directeur, Some(trop))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        details(&corps),
        [
            "categories : la somme des maxima des travaux journaliers doit être 10 dans ce barème ; elle vaut 12."
        ]
    );

    let (statut, corps) = contexte
        .appeler("POST", "/schemes", directeur, Some(bareme(&contexte)))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("SCHEME_EXISTS")),
        "un seul barème par grade, section et matière"
    );

    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/categories",
            directeur,
            Some(json!({ "code": "a b", "name": " ", "kind": "autre", "sequence": 0 })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(champs(&corps), ["code", "name", "sequence", "kind"]);
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/categories",
            directeur,
            Some(json!({ "code": "tj", "name": "Doublon", "kind": "continuous" })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("CATEGORY_CODE_TAKEN"))
    );

    // Trou entre 40 et 50 : aucune appréciation ne s'appliquerait à 45 %.
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            "/appreciations",
            directeur,
            Some(json!({ "version": 0, "items": [
                { "min_percentage": 0, "max_percentage": 40, "label": "Faible" },
                { "min_percentage": 50, "max_percentage": 100, "label": "Bien" },
            ] })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(champs(&corps), ["items"]);

    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/decision-rules",
            directeur,
            Some(json!({
                "name": "", "pass_percentage": 120,
                "conditions": { "max_failed_subjects": 1, "conditional_min_percentage": 130 },
                "decision_labels": { "passed": "", "failed": "Double" },
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        champs(&corps),
        [
            "name",
            "pass_percentage",
            "decision_labels.passed",
            "conditions.min_subject_percentage",
            "conditions.conditional_min_percentage",
            "conditions.conditional_min_percentage",
            "decision_labels.conditional",
        ]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bareme_utilise_ne_change_plus_retroactivement() {
    let contexte = Contexte::nouveau().await;
    let directeur = &contexte.banc.directeur;
    let chemin = format!("/schemes/{}", contexte.bareme);
    let mut saisie = json!({
        "grade_id": contexte.ecole.grade, "pass_threshold": "50", "maxima_scheme": "custom",
        "absence_rule": "zero", "version": 1,
        "categories": [
            { "category_id": contexte.categories[0], "max_score": "20" },
            { "category_id": contexte.categories[1], "max_score": "20" },
        ],
    });
    let (statut, corps) = contexte
        .appeler("PUT", &chemin, directeur, Some(saisie.clone()))
        .await;
    assert_eq!(
        (statut, corps["version"].as_i64()),
        (StatusCode::OK, Some(2))
    );
    let (statut, corps) = contexte
        .appeler("PUT", &chemin, directeur, Some(saisie.clone()))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("VERSION_CONFLICT"))
    );

    contexte
        .publiee(contexte.ecole.cours_a[0], &["12"], json!({}))
        .await;
    saisie["version"] = json!(2);
    saisie["categories"][0]["max_score"] = json!("30");
    let (statut, corps) = contexte
        .appeler("PUT", &chemin, directeur, Some(saisie.clone()))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("SCHEME_LOCKED"))
    );
    // Un barème plus précis réécrirait aussi les résultats publiés.
    let mut precis = bareme(&contexte);
    precis["subject_id"] = json!(contexte.ecole.matieres[0]);
    let (_, corps) = contexte
        .appeler("POST", "/schemes", directeur, Some(precis.clone()))
        .await;
    assert_eq!(corps["code"], "SCHEME_LOCKED");
    precis["subject_id"] = json!(contexte.ecole.matieres[1]);
    let (statut, corps) = contexte
        .appeler("POST", "/schemes", directeur, Some(precis))
        .await;
    assert_eq!(
        statut,
        StatusCode::CREATED,
        "matière sans note publiée : {corps}"
    );

    // Le repêchage s'active en fin d'année, sans toucher aux maxima.
    saisie["categories"][0]["max_score"] = json!("20");
    saisie["remedial_enabled"] = json!(true);
    saisie["categories"]
        .as_array_mut()
        .expect("catégories")
        .push(json!({ "category_id": contexte.categories[2], "max_score": "20" }));
    let (statut, corps) = contexte
        .appeler("PUT", &chemin, directeur, Some(saisie))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["remedial_enabled"], true);

    // Une catégorie utilisée ne change pas de nature.
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &format!("/categories/{}", contexte.categories[0]),
            directeur,
            Some(json!({ "code": "TJ", "name": "Travaux", "kind": "exam", "version": 1 })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("CATEGORY_IN_USE"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_maximum_peut_differer_d_une_periode_a_l_autre() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let chemin = format!("/schemes/{}", contexte.bareme);
    let [tj, examen, _] = contexte.categories;
    let [p1, p2, p3, _] = ecole.periodes;
    let saisie = |version: i64, propres: Value| {
        json!({
            "grade_id": ecole.grade, "pass_threshold": "50", "maxima_scheme": "custom",
            "absence_rule": "exclude", "version": version,
            "categories": [
                { "category_id": tj, "max_score": "10", "period_maxima": propres },
                { "category_id": examen, "max_score": "20" },
            ],
        })
    };
    let enregistrer = |corps: Value| {
        let contexte = &contexte;
        let chemin = &chemin;
        async move {
            contexte
                .appeler("PUT", chemin, directeur, Some(corps))
                .await
        }
    };

    let mauvaise = json!([{ "period_id": ecole.semestres[0], "max_score": "20" }]);
    let (statut, corps) = enregistrer(saisie(1, mauvaise)).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        champs(&corps),
        ["categories[0].period_maxima[0].period_id"],
        "un travail journalier ne se règle pas au semestre"
    );
    // TJ1 sur 10, TJ2 sur 20 ; le maximum de P1, égal au commun, n'est pas une exception.
    let propres = json!([
        { "period_id": p1, "max_score": "10" }, { "period_id": p2, "max_score": "20" },
    ]);
    let (statut, corps) = enregistrer(saisie(1, propres)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        corps["categories"][0]["period_maxima"],
        json!([{ "period_id": p2, "max_score": "20.00" }])
    );
    let (_, trace) = contexte.audit("grading.scheme_saved").await;
    assert_eq!(
        trace["categories"][0]["period_maxima"][0]["max_score"],
        "20.00"
    );
    let (_, cours) = contexte
        .appeler(
            "GET",
            &format!("/courses/{}", ecole.cours_a[0]),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(
        cours["scheme"]["categories"][0]["period_maxima"][0]["period_id"],
        json!(p2),
        "{cours}"
    );

    // Notes sur 20 : 16 en P1 vaut 8/10, 10 en P2 vaut 10/20.
    contexte.publiee(ecole.cours_a[0], &["16"], json!({})).await;
    contexte
        .publiee(
            ecole.cours_a[0],
            &["10"],
            json!({ "period_id": p2, "evaluation_date": "2026-11-20" }),
        )
        .await;
    let maths = |corps: &Value| {
        let rang = corps["courses"]
            .as_array()
            .expect("cours")
            .iter()
            .position(|cours| cours["subject"]["name"] == "Mathématiques")
            .expect("maths");
        let resultat = &eleve(corps, "Kabila Aline")["results"][rang];
        (resultat["total"].clone(), resultat["max_total"].clone())
    };
    for (periode, attendu) in [
        (p1, ("8.00", "10")),
        (p2, ("10.00", "20")),
        (ecole.semestres[0], ("18.00", "30")),
    ] {
        let corps = contexte.resultats(directeur, ecole.classe_a, periode).await;
        assert_eq!(maths(&corps), (json!(attendu.0), json!(attendu.1)));
    }

    // Là où des notes sont publiées, le maximum ne bouge plus ; ailleurs, si.
    let refusee = json!([{ "period_id": p2, "max_score": "30" }]);
    let (statut, corps) = enregistrer(saisie(2, refusee)).await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("SCHEME_LOCKED"))
    );
    let admise = json!([
        { "period_id": p2, "max_score": "20" }, { "period_id": p3, "max_score": "40" },
    ]);
    let (statut, corps) = enregistrer(saisie(2, admise)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // Un appelant qui ignore ces maxima ne les efface pas.
    let mut muette = saisie(3, Value::Null);
    muette["categories"][0]
        .as_object_mut()
        .expect("catégorie")
        .remove("period_maxima");
    let (statut, corps) = enregistrer(muette).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        corps["categories"][0]["period_maxima"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );

    // La copie sur un autre grade les emporte.
    let autre = uuid::Uuid::now_v7();
    contexte
        .executer(
            "INSERT INTO grades (id, tenant_id, cycle_id, code, name, sequence)
             VALUES ($2, $1, $3, 'S2', '2e année secondaire', 2)",
            &[autre, ecole.cycle],
        )
        .await;
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("{chemin}/duplicate"),
            directeur,
            Some(json!({ "grade_ids": [autre] })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(
        corps["items"][0]["categories"][0]["period_maxima"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bareme_se_copie_sur_d_autres_grades_en_une_fois() {
    let contexte = Contexte::nouveau().await;
    let directeur = &contexte.banc.directeur;
    let autre = uuid::Uuid::now_v7();
    contexte
        .executer(
            "INSERT INTO grades (id, tenant_id, cycle_id, code, name, sequence)
             VALUES ($2, $1, $3, 'S2', '2e année secondaire', 2)",
            &[autre, contexte.ecole.cycle],
        )
        .await;
    let chemin = format!("/schemes/{}/duplicate", contexte.bareme);
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &chemin,
            directeur,
            Some(json!({ "grade_ids": [autre] })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["items"][0]["grade"]["name"], "2e année secondaire");
    assert_eq!(corps["items"][0]["categories"][1]["max_score"], "20.00");
    // Un grade déjà pourvu fait échouer toute la copie.
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &chemin,
            directeur,
            Some(json!({ "grade_ids": [autre, contexte.ecole.grade] })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("SCHEME_EXISTS"))
    );
    assert_eq!(contexte.banc.audits("grading.scheme_saved").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seule_la_direction_modifie_la_notation() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    for ressource in [
        "/categories",
        "/schemes",
        "/appreciations",
        "/decision-rules",
    ] {
        let (statut, _) = contexte.appeler("GET", ressource, enseignant, None).await;
        assert_eq!(
            statut,
            StatusCode::OK,
            "{ressource} : lecture par un enseignant"
        );
        for compte in [&contexte.ecole.parent, &contexte.ecole.eleve] {
            let (statut, _) = contexte.appeler("GET", ressource, compte, None).await;
            assert_eq!(statut, StatusCode::FORBIDDEN, "{ressource} : famille");
        }
    }
    let prefet = contexte.banc.compte("PREFET_ETUDES").await;
    for compte in [enseignant, &prefet] {
        let (statut, _) = contexte
            .appeler("POST", "/schemes", compte, Some(bareme(&contexte)))
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
        let (statut, _) = contexte
            .appeler(
                "POST",
                "/categories",
                compte,
                Some(json!({ "code": "X", "name": "X", "kind": "exam" })),
            )
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
        let (statut, _) = contexte
            .appeler(
                "PUT",
                "/appreciations",
                compte,
                Some(json!({ "version": 0, "items": [] })),
            )
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    // Un autre établissement ne voit ni ne modifie cette configuration.
    let (_, etranger) = contexte.banc.autre_etablissement().await;
    let mut saisie = bareme(&contexte);
    saisie["version"] = json!(1);
    let (statut, _) = contexte
        .appeler(
            "PUT",
            &format!("/schemes/{}", contexte.bareme),
            &etranger,
            Some(saisie),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (statut, corps) = contexte.appeler("GET", "/schemes", &etranger, None).await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("NO_ACTIVE_YEAR"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_notation_commune_se_regle_avec_un_role_d_ecole_entiere() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let limite = contexte
        .banc
        .compte_limite("DIRECTEUR", ecole.classe_a)
        .await;
    let directeur = contexte.banc.compte("DIRECTEUR").await;
    let autre_grade = uuid::Uuid::now_v7();
    contexte
        .executer(
            "INSERT INTO grades (id, tenant_id, cycle_id, code, name, sequence)
             VALUES ($2, $1, $3, 'S2', '2e année secondaire', 2)",
            &[autre_grade, ecole.cycle],
        )
        .await;
    let regle = json!({
        "name": "Délibération", "grade_id": ecole.grade, "pass_percentage": "50",
        "conditions": {}, "decision_labels": { "passed": "Réussit", "failed": "Double" },
    });
    let (statut, posee) = contexte
        .appeler(
            "POST",
            "/decision-rules",
            &contexte.banc.directeur,
            Some(regle.clone()),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{posee}");
    let (mut autre_regle, mut regle) = (regle.clone(), regle);
    autre_regle["grade_id"] = json!(autre_grade);
    regle["version"] = json!(1);
    let (mut precis, mut bareme) = (bareme(&contexte), bareme(&contexte));
    precis["subject_id"] = json!(ecole.matieres[0]);
    bareme["version"] = json!(1);
    let echelle = json!({ "version": 0, "items": [
        { "min_percentage": 0, "max_percentage": 100, "label": "Appréciation" },
    ] });
    for (methode, chemin, corps) in [
        (
            "POST",
            "/categories".to_string(),
            json!({ "code": "PR", "name": "Projet", "kind": "continuous" }),
        ),
        (
            "PUT",
            format!("/categories/{}", contexte.categories[2]),
            json!({ "code": "REP", "name": "Rattrapage", "kind": "remedial", "version": 1 }),
        ),
        ("POST", "/schemes".to_string(), precis),
        ("PUT", format!("/schemes/{}", contexte.bareme), bareme),
        (
            "POST",
            format!("/schemes/{}/duplicate", contexte.bareme),
            json!({ "grade_ids": [autre_grade] }),
        ),
        ("POST", "/decision-rules".to_string(), autre_regle),
        (
            "PUT",
            format!("/decision-rules/{}", identifiant(&posee, "id")),
            regle,
        ),
        ("PUT", "/appreciations".to_string(), echelle),
    ] {
        let (statut, refus) = contexte
            .appeler(methode, &chemin, &limite, Some(corps.clone()))
            .await;
        assert_eq!(
            (statut, refus["code"].as_str()),
            (StatusCode::FORBIDDEN, Some("FORBIDDEN")),
            "{methode} {chemin}"
        );
        let (statut, accepte) = contexte
            .appeler(methode, &chemin, &directeur, Some(corps))
            .await;
        assert!(statut.is_success(), "{methode} {chemin} : {accepte}");
    }
}
