//! US-11-05 et US-11-06 : calcul, matrice de classe, rangs et statistiques.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::commun::{Contexte, eleve};

/// Notes de l'exemple du domain-model § 10.7 pour Kabila : 16, 12 et 15 sur 20,
/// coefficients 2, 1 et 1,5.
async fn classe_de_reference(contexte: &Contexte) {
    let [maths, francais, info] = contexte.ecole.cours_a;
    // Mbuyi et Ilunga ont exactement les mêmes notes : ex æquo.
    contexte
        .publiee(maths, &["16", "10", "10", "4"], json!({}))
        .await;
    contexte
        .publiee(francais, &["12", "10", "10", "6"], json!({}))
        .await;
    contexte
        .publiee(info, &["15", "10", "10", ""], json!({}))
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_exemple_de_reference_se_retrouve_dans_la_matrice() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    classe_de_reference(&contexte).await;
    let directeur = &contexte.banc.directeur;
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/results/compute",
            directeur,
            Some(json!({ "class_id": ecole.classe_a, "period_id": ecole.periodes[0] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let kabila = eleve(&corps, "Kabila Aline");
    assert_eq!(
        [
            &kabila["weighted_points"],
            &kabila["weighted_max"],
            &kabila["percentage"],
            &kabila["rank"]
        ],
        [&json!("66.50"), &json!("90"), &json!("73.9"), &json!(1)],
        "66,5 / 90 = 73,89 %, affiché 73,9 %"
    );
    // Colonnes : cours obligatoires par ordre alphabétique, puis optionnels.
    let colonnes: Vec<_> = corps["courses"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|c| {
            (
                c["subject"]["name"].as_str().unwrap(),
                c["coefficient"].as_str().unwrap(),
                c["is_optional"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        colonnes,
        [
            ("Français", "1.00", false),
            ("Mathématiques", "2.00", false),
            ("Informatique", "1.50", true)
        ]
    );
    let cellule = &kabila["results"][1];
    assert_eq!(
        [
            &cellule["total"],
            &cellule["max_total"],
            &cellule["percentage"],
            &cellule["passed"]
        ],
        [&json!("16.00"), &json!("20"), &json!("80.0"), &json!(true)]
    );

    // Ex æquo à 50 % : Ilunga avant Mbuyi, rangs distincts.
    let (ilunga, mbuyi) = (
        eleve(&corps, "Ilunga Chantal"),
        eleve(&corps, "Mbuyi Benoît"),
    );
    assert_eq!(
        (&ilunga["percentage"], &mbuyi["percentage"]),
        (&json!("50.0"), &json!("50.0"))
    );
    assert_eq!((&ilunga["rank"], &mbuyi["rank"]), (&json!(2), &json!(3)));

    // Tshibangu n'a pas de note d'informatique : signalé, pas compté zéro.
    // (4 × 2 + 6 × 1) / (20 × 2 + 20 × 1) = 23,3 %.
    let tshibangu = eleve(&corps, "Tshibangu David");
    assert_eq!(
        [
            &tshibangu["percentage"],
            &tshibangu["missing_marks"],
            &tshibangu["courses_without_result"]
        ],
        [&json!("23.3"), &json!(1), &json!(1)]
    );
    assert_eq!(tshibangu["results"][2]["total"], Value::Null);
    assert_eq!(tshibangu["results"][2]["missing_marks"], 1);

    let stats = &corps["courses"][1]["stats"];
    assert_eq!(
        [
            &stats["count"],
            &stats["average"],
            &stats["min"],
            &stats["max"],
            &stats["passed"]
        ],
        [
            &json!(4),
            &json!("50.0"),
            &json!("20.0"),
            &json!("80.0"),
            &json!(3)
        ]
    );
    let repartition: Vec<_> = stats["distribution"]
        .as_array()
        .expect("répartition")
        .iter()
        .map(|t| t["count"].as_i64().unwrap())
        .collect();
    assert_eq!(repartition, [0, 1, 2, 0, 1]);
    assert_eq!(corps["ranked_count"], 4);
    assert_eq!(contexte.banc.audits("result.computed").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_calcul_enregistre_des_valeurs_exactes_et_rejouables() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    // 1/3 du maximum : une fraction sans écriture décimale finie.
    contexte
        .publiee(
            ecole.cours_a[0],
            &["1", "2", "3"],
            json!({ "max_score": "3" }),
        )
        .await;
    let lire = || async {
        sqlx::query_as::<_, (String, String, String, Option<i32>, i32)>(
            "SELECT r.total::text, r.percentage::text, r.weighted_points::text, r.rank,
                    r.missing_marks
             FROM subject_results r
             WHERE r.tenant_id = $1 AND r.period_id = $2 ORDER BY r.total",
        )
        .bind(contexte.banc.tenant)
        .bind(ecole.periodes[0])
        .fetch_all(&contexte.banc.admin)
        .await
        .expect("résultats")
    };
    let premier = lire().await;
    assert_eq!(premier.len(), 3, "l'élève sans note n'a pas de ligne");
    assert_eq!(premier[0].0, "6.6666666666666667");
    assert_eq!(premier[0].1, "33.3333333333333333");
    assert_eq!(premier[0].2, "13.3333333333333334", "coefficient 2");
    assert_eq!(premier[0].3, Some(3));
    let calculer = json!({ "class_id": ecole.classe_a, "period_id": ecole.periodes[0] });
    for _ in 0..2 {
        let (statut, _) = contexte
            .appeler(
                "POST",
                "/results/compute",
                &contexte.banc.directeur,
                Some(calculer.clone()),
            )
            .await;
        assert_eq!(statut, StatusCode::OK);
    }
    assert_eq!(lire().await, premier, "mêmes notes, mêmes résultats");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_semestre_agrege_ses_periodes_et_son_examen() {
    let contexte = Contexte::avec_maxima("10", "20").await;
    let ecole = &contexte.ecole;
    let maths = ecole.cours_a[0];
    let [p1, p2, ..] = ecole.periodes;
    contexte
        .publiee(maths, &["7", "5"], json!({ "max_score": "10" }))
        .await;
    contexte
        .publiee(
            maths,
            &["16", "10"],
            json!({ "period_id": p2, "evaluation_date": "2026-12-01" }),
        )
        .await;
    contexte
        .publiee(
            maths,
            &["26", "A"],
            json!({
                "title": "Examen", "period_id": ecole.semestres[0], "max_score": "40",
                "category_id": contexte.categories[1], "evaluation_date": "2027-01-20",
            }),
        )
        .await;
    let directeur = &contexte.banc.directeur;
    // 7/10 + 8/10 + 13/20 = 28/40 = 70 %.
    let semestre = contexte
        .resultats(directeur, ecole.classe_a, ecole.semestres[0])
        .await;
    let kabila = &eleve(&semestre, "Kabila Aline")["results"][1];
    assert_eq!(
        [
            &kabila["total"],
            &kabila["max_total"],
            &kabila["percentage"]
        ],
        [&json!("28.00"), &json!("40"), &json!("70.0")]
    );
    let detail: Vec<_> = kabila["categories"]
        .as_array()
        .expect("détail")
        .iter()
        .map(|c| {
            (
                c["code"].as_str().unwrap(),
                c["period_id"].clone(),
                c["score"].clone(),
            )
        })
        .collect();
    assert_eq!(
        detail,
        [
            ("TJ", json!(p1), json!("7.00")),
            ("TJ", json!(p2), json!("8.00")),
            ("EX", Value::Null, json!("13.00")),
        ]
    );
    // Absent à l'examen, règle « neutralisée » : 5/10 + 5/10 = 50 %, signalé.
    let mbuyi = &eleve(&semestre, "Mbuyi Benoît")["results"][1];
    assert_eq!(
        [
            &mbuyi["total"],
            &mbuyi["max_total"],
            &mbuyi["absences"],
            &mbuyi["missing_marks"]
        ],
        [&json!("10.00"), &json!("20"), &json!(1), &json!(0)]
    );
    // La période seule ne contient pas l'examen.
    let periode = contexte.resultats(directeur, ecole.classe_a, p2).await;
    let kabila = &eleve(&periode, "Kabila Aline")["results"][1];
    assert_eq!(
        (&kabila["total"], &kabila["max_total"]),
        (&json!("8.00"), &json!("10"))
    );
    assert_eq!(semestre["periods"].as_array().map(Vec::len), Some(3));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_repechage_ne_compte_que_s_il_est_active() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let examen = json!({
        "title": "Examen", "period_id": ecole.semestres[0], "category_id": contexte.categories[1],
        "evaluation_date": "2027-01-15",
    });
    contexte
        .publiee(ecole.cours_a[0], &["8", "15"], examen)
        .await;
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &format!("/schemes/{}", contexte.bareme),
            directeur,
            Some(json!({
                "grade_id": ecole.grade, "pass_threshold": "50", "maxima_scheme": "custom",
                "absence_rule": "exclude", "remedial_enabled": true, "remedial_rule": "best",
                "version": 1,
                "categories": [
                    { "category_id": contexte.categories[0], "max_score": "20" },
                    { "category_id": contexte.categories[1], "max_score": "20" },
                    { "category_id": contexte.categories[2], "max_score": "20" },
                ],
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let repechage = json!({
        "title": "Repêchage", "period_id": ecole.semestres[0],
        "category_id": contexte.categories[2], "evaluation_date": "2027-01-28",
    });
    let id = contexte.creer(directeur, ecole.cours_a[0], repechage).await;
    let corps = contexte.noter(directeur, id, &["14"]).await;
    assert_eq!(
        corps["evaluation"]["missing_count"], 0,
        "seuls les élèves concernés le passent"
    );
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/evaluations/{id}/publish"),
            directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let corps = contexte
        .resultats(directeur, ecole.classe_a, ecole.semestres[0])
        .await;
    assert_eq!(
        eleve(&corps, "Kabila Aline")["results"][1]["total"],
        "14.00"
    );
    assert_eq!(
        eleve(&corps, "Mbuyi Benoît")["results"][1]["total"],
        "15.00"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_repechage_suit_l_eligibilite_reglee_par_l_ecole() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let examen = json!({
        "title": "Examen", "period_id": ecole.semestres[0], "category_id": contexte.categories[1],
        "evaluation_date": "2027-01-15",
    });
    // Aline 8/20, soit 40 % ; Benoît 12/20, soit 60 %.
    contexte
        .publiee(ecole.cours_a[0], &["8", "12"], examen)
        .await;
    let chemin = format!("/schemes/{}", contexte.bareme);
    let regler = async |version: i64, eligibilite: Option<Value>| {
        let mut saisie = json!({
            "grade_id": ecole.grade, "pass_threshold": "50", "maxima_scheme": "custom",
            "absence_rule": "exclude", "remedial_enabled": true, "remedial_rule": "best",
            "version": version,
            "categories": [
                { "category_id": contexte.categories[0], "max_score": "20" },
                { "category_id": contexte.categories[1], "max_score": "20" },
                { "category_id": contexte.categories[2], "max_score": "20" },
            ],
        });
        if let Some(valeur) = eligibilite {
            saisie["remedial_max_percentage"] = valeur;
        }
        contexte
            .appeler("PUT", &chemin, directeur, Some(saisie))
            .await
    };
    for refuse in [json!("0"), json!("101"), json!("49.999")] {
        let (statut, corps) = regler(1, Some(refuse)).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        assert!(
            corps["details"][0]
                .as_str()
                .is_some_and(|detail| detail.starts_with("remedial_max_percentage")),
            "{corps}"
        );
    }
    let (statut, corps) = regler(1, Some(json!("50"))).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["remedial_max_percentage"], "50.00");
    // Un client qui ignore ce réglage ne l'efface pas ; `null` le retire.
    let (_, corps) = regler(2, None).await;
    assert_eq!(corps["remedial_max_percentage"], "50.00");
    let (_, corps) = regler(3, Some(Value::Null)).await;
    assert_eq!(corps["remedial_max_percentage"], Value::Null);
    let (_, corps) = regler(4, Some(json!("50"))).await;
    assert_eq!(corps["version"], 5);
    let historique: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT before_data ->> 'remedial_max_percentage',
                after_data ->> 'remedial_max_percentage'
         FROM audit_events WHERE tenant_id = $1 AND action = 'grading.scheme_saved'
           AND resource_id = $2 AND before_data IS NOT NULL
         ORDER BY created_at, id",
    )
    .bind(contexte.banc.tenant)
    .bind(contexte.bareme)
    .fetch_all(&contexte.banc.admin)
    .await
    .expect("historique");
    let valeur = |texte: &str| Some(texte.to_string());
    assert_eq!(
        historique,
        [
            (None, valeur("50.00")),
            (valeur("50.00"), valeur("50.00")),
            (valeur("50.00"), None),
            (None, valeur("50.00")),
        ]
    );

    let repechage = json!({
        "title": "Repêchage", "period_id": ecole.semestres[0],
        "category_id": contexte.categories[2], "evaluation_date": "2027-01-28",
    });
    contexte
        .publiee(ecole.cours_a[0], &["14", "19"], repechage)
        .await;
    let corps = contexte
        .resultats(directeur, ecole.classe_a, ecole.semestres[0])
        .await;
    assert_eq!(
        eleve(&corps, "Kabila Aline")["results"][1]["total"],
        "14.00",
        "éligible : repêchée"
    );
    assert_eq!(
        eleve(&corps, "Mbuyi Benoît")["results"][1]["total"],
        "12.00",
        "non éligible : la note de repêchage ne compte pas"
    );
    // Le bulletin lit ces catégories : la colonne n'existe que pour Aline.
    let repeches: Vec<uuid::Uuid> = sqlx::query_scalar(
        "SELECT r.enrollment_id FROM subject_results r
         WHERE r.tenant_id = $1 AND r.category_totals @> '[{\"kind\": \"remedial\"}]'::jsonb",
    )
    .bind(contexte.banc.tenant)
    .fetch_all(&contexte.banc.admin)
    .await
    .expect("résultats");
    assert_eq!(repeches, [ecole.eleves_a[0].inscription]);

    // Un repêchage publié fige la règle avec laquelle il a été jugé.
    let (statut, corps) = regler(5, Some(json!("70"))).await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("SCHEME_LOCKED"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_de_coefficient_rend_les_resultats_perimes() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    classe_de_reference(&contexte).await;
    let lire = || contexte.resultats(directeur, ecole.classe_a, ecole.periodes[0]);
    let corps = lire().await;
    assert_eq!(corps["stale"], false, "la publication a tout mis à jour");
    assert!(corps["computed_at"].is_string());
    contexte
        .executer(
            "UPDATE class_subjects SET coefficient_override = 4 WHERE tenant_id = $1 AND id = $2",
            &[ecole.cours_a[1]],
        )
        .await;
    let corps = lire().await;
    assert_eq!(corps["stale"], true);
    assert_eq!(
        eleve(&corps, "Kabila Aline")["percentage"],
        "73.9",
        "valeur encore officielle"
    );
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/results/compute",
            directeur,
            Some(json!({ "class_id": ecole.classe_a, "period_id": ecole.periodes[0] })),
        )
        .await;
    assert_eq!((statut, &corps["stale"]), (StatusCode::OK, &json!(false)));
    // (16 × 2 + 12 × 4 + 15 × 1,5) / 150 = 68,33 %.
    assert_eq!(eleve(&corps, "Kabila Aline")["percentage"], "68.3");

    // Une correction met aussitôt à jour le cours et ses rangs.
    let note: Uuid = sqlx::query_scalar(
        "SELECT n.id FROM marks n JOIN evaluations e ON e.tenant_id = n.tenant_id
              AND e.id = n.evaluation_id
         WHERE n.tenant_id = $1 AND n.enrollment_id = $2 AND e.class_subject_id = $3",
    )
    .bind(contexte.banc.tenant)
    .bind(ecole.eleves_a[3].inscription)
    .bind(ecole.cours_a[0])
    .fetch_one(&contexte.banc.admin)
    .await
    .expect("note");
    let (statut, _) = contexte
        .appeler(
            "POST",
            &format!("/marks/{note}/correct"),
            directeur,
            Some(json!({ "score": "20", "reason": "Erreur de report", "version": 2 })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let corps = lire().await;
    assert_eq!(corps["stale"], false);
    let cellule = &eleve(&corps, "Tshibangu David")["results"][1];
    assert_eq!(
        (&cellule["total"], &cellule["rank"]),
        (&json!("20.00"), &json!(1))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chacun_ne_voit_que_ses_cours_et_seule_la_direction_calcule() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    classe_de_reference(&contexte).await;
    let p1 = ecole.periodes[0];
    let corps = contexte
        .resultats(&ecole.enseignant, ecole.classe_a, p1)
        .await;
    let matieres: Vec<_> = corps["courses"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|c| c["subject"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(matieres, ["Français", "Mathématiques"]);
    assert_eq!(corps["full_class"], false);
    let kabila = eleve(&corps, "Kabila Aline");
    assert_eq!(
        [&kabila["percentage"], &kabila["rank"], &corps["stats"]],
        [&Value::Null, &Value::Null, &Value::Null],
        "le total général résume des cours qu'il n'enseigne pas"
    );
    assert_eq!(kabila["results"][1]["rank"], 1);

    let calcul = |classe: Uuid| Some(json!({ "class_id": classe, "period_id": p1 }));
    let (statut, _) = contexte
        .appeler(
            "POST",
            "/results/compute",
            &ecole.enseignant,
            calcul(ecole.classe_a),
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _) = contexte
        .appeler(
            "POST",
            "/results/compute",
            &ecole.enseignant,
            calcul(ecole.classe_b),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    // Le titulaire de B calcule sa classe : rien n'est encore publié.
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/results/compute",
            &ecole.enseignant_b,
            calcul(ecole.classe_b),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("NO_PUBLISHED_MARKS"))
    );

    let route = format!("/results?class_id={}&period_id={p1}", ecole.classe_a);
    let (_, etranger) = contexte.banc.autre_etablissement().await;
    for compte in [&ecole.parent, &ecole.eleve, &etranger] {
        let (statut, _) = contexte.appeler("GET", &route, compte, None).await;
        assert_eq!(statut, StatusCode::NOT_FOUND);
    }
    let (statut, _) = contexte
        .appeler(
            "POST",
            "/results/compute",
            &ecole.parent,
            calcul(ecole.classe_a),
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    // Un seul élève demandé : son rang reste celui de la classe.
    let (_, corps) = contexte
        .appeler(
            "GET",
            &format!("{route}&student_id={}", ecole.eleves_a[1].id),
            &contexte.banc.directeur,
            None,
        )
        .await;
    assert_eq!(corps["students"].as_array().map(Vec::len), Some(1));
    assert_eq!(corps["students"][0]["rank"], 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_verrouillee_garde_ses_resultats() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    classe_de_reference(&contexte).await;
    contexte
        .executer(
            "UPDATE academic_periods SET status = 'locked' WHERE tenant_id = $1 AND id = $2",
            &[ecole.periodes[0]],
        )
        .await;
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/results/compute",
            &contexte.banc.directeur,
            Some(json!({ "class_id": ecole.classe_a, "period_id": ecole.periodes[0] })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("GRADE_PERIOD_LOCKED")
        )
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_notes_suivent_un_eleve_qui_change_de_classe() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    contexte
        .publiee(ecole.cours_a[0], &["18", "10", "10", "10"], json!({}))
        .await;
    changer_de_classe(&contexte, ecole.eleves_a[0].inscription).await;
    let corps = contexte
        .resultats(&contexte.banc.directeur, ecole.classe_b, ecole.periodes[0])
        .await;
    assert_eq!(corps["stale"], true, "la classe d'arrivée est à recalculer");
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/results/compute",
            &contexte.banc.directeur,
            Some(json!({ "class_id": ecole.classe_b, "period_id": ecole.periodes[0] })),
        )
        .await;
    // Aucune évaluation publiée en B, mais les notes de A suivent l'élève.
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let kabila = &eleve(&corps, "Kabila Aline")["results"][1];
    assert_eq!(
        (&kabila["total"], &kabila["missing_marks"]),
        (&json!("18.00"), &json!(0))
    );
}

/// Note d'un élève à une évaluation : identifiant et version.
async fn note_de(contexte: &Contexte, evaluation: Uuid, inscription: Uuid) -> (Uuid, i64) {
    sqlx::query_as(
        "SELECT id, version FROM marks
         WHERE tenant_id = $1 AND evaluation_id = $2 AND enrollment_id = $3",
    )
    .bind(contexte.banc.tenant)
    .bind(evaluation)
    .bind(inscription)
    .fetch_one(&contexte.banc.admin)
    .await
    .expect("note")
}

async fn corriger(contexte: &Contexte, (note, version): (Uuid, i64), valeur: &str) {
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/marks/{note}/correct"),
            &contexte.banc.directeur,
            Some(json!({ "score": valeur, "reason": "Erreur de report", "version": version })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

/// Inscrit un élève de la classe A dans la classe B, comme le module Élèves.
async fn changer_de_classe(contexte: &Contexte, inscription: Uuid) {
    let classe = contexte.ecole.classe_b;
    contexte
        .executer(
            "UPDATE enrollments SET class_id = $3 WHERE tenant_id = $1 AND id = $2",
            &[inscription, classe],
        )
        .await;
    contexte
        .executer(
            "INSERT INTO enrollment_class_history
                 (id, tenant_id, enrollment_id, class_id, changed_by, start_date)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, DATE '2026-10-25')",
            &[inscription, classe, contexte.banc.directeur.user_id],
        )
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_corrections_simultanees_d_un_cours_comptent_toutes_les_deux() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let kabila = ecole.eleves_a[0].inscription;
    let mut notes = Vec::new();
    for titre in ["Interrogation 1", "Interrogation 2"] {
        let evaluation = contexte
            .publiee(
                ecole.cours_a[0],
                &["10", "12", "12", "12"],
                json!({ "title": titre }),
            )
            .await;
        notes.push(note_de(&contexte, evaluation, kabila).await);
    }
    // Un verrou extérieur amène les deux corrections au même point : chacune a
    // changé sa note, aucune n'a encore enregistré les résultats du cours.
    let mut barriere = contexte.banc.admin.begin().await.expect("transaction");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('resultats:' || $1::text, 0))")
        .bind(ecole.classe_a)
        .execute(&mut *barriere)
        .await
        .expect("verrou");
    let ouvrir = async {
        for _ in 0..200 {
            let en_attente: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_locks
                 WHERE locktype = 'advisory' AND NOT granted
                   AND (classid::bigint << 32) | objid::bigint
                       = hashtextextended('resultats:' || $1::text, 0)",
            )
            .bind(ecole.classe_a)
            .fetch_one(&contexte.banc.admin)
            .await
            .expect("verrous");
            if en_attente == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        barriere.commit().await.expect("barrière");
    };
    tokio::join!(
        corriger(&contexte, notes[0], "20"),
        corriger(&contexte, notes[1], "16"),
        ouvrir
    );
    // (20 + 16) / 40 du maximum 20, et première place.
    let corps = contexte
        .resultats(&contexte.banc.directeur, ecole.classe_a, ecole.periodes[0])
        .await;
    let maths = &eleve(&corps, "Kabila Aline")["results"][1];
    assert_eq!(
        (&maths["total"], &maths["rank"], &corps["stale"]),
        (&json!("18.00"), &json!(1), &json!(false)),
        "aucune des deux corrections n'est perdue"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_note_de_l_ancienne_classe_met_a_jour_les_resultats_de_la_nouvelle() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let (maths, kabila) = (ecole.cours_a[0], ecole.eleves_a[0].inscription);
    let publiee = contexte
        .publiee(maths, &["18", "10", "10", "10"], json!({}))
        .await;
    // Notée avant le départ de l'élève, publiée après.
    let tardive = contexte
        .creer(directeur, maths, json!({ "title": "Interrogation 2" }))
        .await;
    contexte
        .noter(directeur, tardive, &["6", "10", "10", "10"])
        .await;
    changer_de_classe(&contexte, kabila).await;
    let lire = || async {
        let corps = contexte
            .resultats(directeur, ecole.classe_b, ecole.periodes[0])
            .await;
        let cellule = &eleve(&corps, "Kabila Aline")["results"][1];
        (cellule["total"].clone(), corps["stale"].clone())
    };
    let (statut, corps) = contexte
        .appeler(
            "POST",
            "/results/compute",
            directeur,
            Some(json!({ "class_id": ecole.classe_b, "period_id": ecole.periodes[0] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(lire().await, (json!("18.00"), json!(false)));

    corriger(&contexte, note_de(&contexte, publiee, kabila).await, "12").await;
    assert_eq!(
        lire().await,
        (json!("12.00"), json!(false)),
        "la correction atteint la classe actuelle"
    );
    contexte.publier(tardive).await;
    assert_eq!(
        lire().await,
        (json!("9.00"), json!(false)),
        "la publication atteint la classe actuelle"
    );
}

/// Requêtes SQL émises par ce fil d'exécution (journal de sqlx) : début du
/// texte et durée en secondes.
#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<(String, f64)>>>);

impl Journal {
    fn vider(&self) -> Vec<(String, f64)> {
        std::mem::take(&mut *self.0.lock().expect("journal"))
            .into_iter()
            // Ouverture et fermeture de transaction dépendent du pool.
            .filter(|(texte, _)| {
                !["BEGIN", "COMMIT", "ROLLBACK"]
                    .iter()
                    .any(|mot| texte.starts_with(mot))
            })
            .collect()
    }
}

#[derive(Default)]
struct Champs(String, f64);

impl tracing::field::Visit for Champs {
    fn record_str(&mut self, champ: &tracing::field::Field, valeur: &str) {
        if champ.name() == "summary" {
            self.0 = valeur.split_whitespace().collect::<Vec<_>>().join(" ");
        }
    }
    fn record_f64(&mut self, champ: &tracing::field::Field, valeur: f64) {
        if champ.name() == "elapsed_secs" {
            self.1 = valeur;
        }
    }
    fn record_debug(&mut self, _: &tracing::field::Field, _: &dyn std::fmt::Debug) {}
}

impl tracing::Subscriber for Journal {
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        metadata.target() == "sqlx::query"
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, evenement: &tracing::Event<'_>) {
        let mut champs = Champs::default();
        evenement.record(&mut champs);
        self.0.lock().expect("journal").push((champs.0, champs.1));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// Classe de 60 élèves, 15 cours et 6 évaluations publiées par cours.
async fn grande_classe(contexte: &Contexte) -> Uuid {
    let ecole = &contexte.ecole;
    let (tenant, classe) = (contexte.banc.tenant, Uuid::now_v7());
    let auteur = contexte.banc.directeur.user_id;
    for sql in [
        "INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, section_id, parallel_code,
                              display_name)
         VALUES ($2, $1, $3, $4, $5, 'Z', 'Grande classe')",
        "INSERT INTO subjects (id, tenant_id, code, name)
         SELECT gen_random_uuid(), $1, 'Z' || n, 'Matière ' || lpad(n::text, 2, '0')
         FROM generate_series(1, 15) n
         WHERE $2::uuid IS NOT NULL AND $3::uuid IS NOT NULL AND $4::uuid IS NOT NULL
           AND $5::uuid IS NOT NULL",
        "INSERT INTO subject_offerings (id, tenant_id, academic_year_id, grade_id, section_id,
                                        subject_id, coefficient)
         SELECT gen_random_uuid(), $1, $3, $4, $5, m.id, 1.5 FROM subjects m
         WHERE m.tenant_id = $1 AND m.code LIKE 'Z%' AND $2::uuid IS NOT NULL",
        "INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
         SELECT gen_random_uuid(), $1, $2, o.id FROM subject_offerings o
         JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         WHERE o.tenant_id = $1 AND m.code LIKE 'Z%' AND $3::uuid IS NOT NULL
           AND $4::uuid IS NOT NULL AND $5::uuid IS NOT NULL",
    ] {
        sqlx::query(sql)
            .bind(tenant)
            .bind(classe)
            .bind(ecole.annee)
            .bind(ecole.grade)
            .bind(ecole.section)
            .execute(&contexte.banc.admin)
            .await
            .unwrap_or_else(|erreur| panic!("grande classe : {erreur} — {sql}"));
    }
    for sql in [
        "INSERT INTO persons (id, tenant_id, last_name, first_name, search_name)
         SELECT gen_random_uuid(), $1, 'Élève ' || lpad(n::text, 2, '0'), 'Zoé',
                'eleve ' || lpad(n::text, 2, '0') || ' zoe'
         FROM generate_series(1, 60) n
         WHERE $2::uuid IS NOT NULL AND $3::uuid IS NOT NULL AND $4::uuid IS NOT NULL
           AND $5::uuid IS NOT NULL",
        "INSERT INTO students (id, tenant_id, person_id, matricule)
         SELECT gen_random_uuid(), $1, p.id, 'Z-' || p.last_name FROM persons p
         WHERE p.tenant_id = $1 AND p.first_name = 'Zoé' AND $2::uuid IS NOT NULL
           AND $3::uuid IS NOT NULL AND $4::uuid IS NOT NULL AND $5::uuid IS NOT NULL",
        "INSERT INTO enrollments (id, tenant_id, academic_year_id, student_id, class_id, number,
                                  enrollment_date, created_by)
         SELECT gen_random_uuid(), $1, $3, s.id, $2, 'Z-' || s.matricule, DATE '2026-09-07', $4
         FROM students s WHERE s.tenant_id = $1 AND s.matricule LIKE 'Z-%'
           AND $5::uuid IS NOT NULL",
        "INSERT INTO evaluations (id, tenant_id, academic_year_id, class_subject_id, period_id,
                                  category_id, title, evaluation_date, max_score, status,
                                  published_at, created_by)
         SELECT gen_random_uuid(), $1, $3, cs.id, (SELECT id FROM academic_periods
                    WHERE tenant_id = $1 AND name = 'Période 1'), $5, 'Interrogation ' || n,
                DATE '2026-10-05', 20, 'published', now(), $4
         FROM class_subjects cs CROSS JOIN generate_series(1, 6) n
         WHERE cs.tenant_id = $1 AND cs.class_id = $2",
        "INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, score, status, entered_by)
         SELECT gen_random_uuid(), $1, e.id, i.id,
                abs(hashtext(e.id::text || i.id::text)) % 81 / 4.0, 'published', $4
         FROM evaluations e
         JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
         JOIN enrollments i ON i.tenant_id = e.tenant_id AND i.class_id = cs.class_id
         WHERE e.tenant_id = $1 AND cs.class_id = $2 AND $3::uuid IS NOT NULL
           AND $5::uuid IS NOT NULL",
    ] {
        sqlx::query(sql)
            .bind(tenant)
            .bind(classe)
            .bind(ecole.annee)
            .bind(auteur)
            .bind(contexte.categories[0])
            .execute(&contexte.banc.admin)
            .await
            .unwrap_or_else(|erreur| panic!("grande classe : {erreur} — {sql}"));
    }
    classe
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_de_60_eleves_se_calcule_en_un_nombre_constant_de_requetes() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    contexte
        .publiee(ecole.cours_a[0], &["12", "13", "14", "15"], json!({}))
        .await;
    let grande = grande_classe(&contexte).await;
    let (notes, resultats): (i64, i64) = sqlx::query_as(
        "SELECT count(*), 0::bigint FROM marks n
         JOIN enrollments i ON i.tenant_id = n.tenant_id AND i.id = n.enrollment_id
         WHERE n.tenant_id = $1 AND i.class_id = $2",
    )
    .bind(contexte.banc.tenant)
    .bind(grande)
    .fetch_one(&contexte.banc.admin)
    .await
    .expect("notes");
    assert_eq!((notes, resultats), (60 * 15 * 6, 0));

    // Avec un seul abonné, `tracing` n'interroge que celui du fil courant : si un
    // autre test émet la première requête, elles sont ignorées pour tout le
    // processus. Un second abonné l'oblige à les consulter tous.
    let _second = tracing::Dispatch::new(Journal::default());
    let journal = Journal::default();
    let _garde = tracing::subscriber::set_default(journal.clone());
    let mut mesures = Vec::new();
    for classe in [ecole.classe_a, grande] {
        // Le premier appel prépare les requêtes ; le second est mesuré.
        for _ in 0..2 {
            journal.vider();
            let debut = Instant::now();
            let (statut, corps) = contexte
                .appeler(
                    "POST",
                    "/results/compute",
                    &contexte.banc.directeur,
                    Some(json!({ "class_id": classe, "period_id": ecole.periodes[0] })),
                )
                .await;
            assert_eq!(statut, StatusCode::OK, "{}", corps["message"]);
            mesures.push((journal.vider(), debut.elapsed(), corps));
        }
    }
    let texte = |rang: usize| -> Vec<&str> {
        mesures[rang]
            .0
            .iter()
            .map(|(sql, _)| sql.as_str())
            .collect()
    };
    let (petite, grosse) = (texte(1), texte(3));
    let en_base: f64 = mesures[3].0.iter().map(|(_, duree)| duree).sum();
    println!(
        "calcul complet (HTTP, trois périodes) : 4 × 3 en {:?}, 60 × 15 × 6 en {:?} dont {en_base:.3} s en base ; {} requêtes SQL",
        mesures[1].1,
        mesures[3].1,
        grosse.len()
    );
    let mut lentes = mesures[3].0.clone();
    lentes.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (sql, duree) in lentes.iter().take(4) {
        println!(
            "  {duree:.3} s  {}",
            sql.chars().take(90).collect::<String>()
        );
    }
    assert!(
        petite.len() > 10,
        "le journal voit les requêtes : {petite:?}"
    );
    assert_eq!(
        petite, grosse,
        "les mêmes requêtes, quel que soit l'effectif"
    );
    let corps = &mesures[3].2;
    assert_eq!(corps["students"].as_array().map(Vec::len), Some(60));
    let mut rangs: Vec<_> = corps["students"]
        .as_array()
        .expect("élèves")
        .iter()
        .filter_map(|e| e["rank"].as_i64())
        .collect();
    rangs.sort_unstable();
    assert_eq!(rangs, (1..=60).collect::<Vec<_>>());
    assert!(
        mesures[3].1.as_secs() < 10,
        "calcul trop lent : {:?}",
        mesures[3].1
    );
}
