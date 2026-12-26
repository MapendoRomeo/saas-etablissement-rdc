//! UX-ASM-04 : le carnet d'un cours, et l'élève que le repêchage n'attend pas.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::commun::{Contexte, eleve};

async fn carnet(contexte: &Contexte, cours: Uuid, periode: Uuid) -> Value {
    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!("/courses/{cours}/gradebook?period_id={periode}"),
            &contexte.ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_carnet_montre_tout_le_cours_et_une_moyenne_provisoire() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let (enseignant, maths) = (&ecole.enseignant, ecole.cours_a[0]);
    let publiee = contexte
        .publiee(maths, &["16", "10", "A", ""], json!({}))
        .await;
    let ouverte = contexte
        .creer(
            enseignant,
            maths,
            json!({
                "title": "Interrogation 2", "evaluation_date": "2026-10-20", "max_score": "10",
            }),
        )
        .await;
    contexte
        .noter(enseignant, ouverte, &["4", "", "", ""])
        .await;
    let examen = contexte
        .creer(
            enseignant,
            maths,
            json!({
                "title": "Examen", "evaluation_date": "2027-01-20",
                "period_id": ecole.semestres[0], "category_id": contexte.categories[1],
            }),
        )
        .await;

    let corps = carnet(&contexte, maths, ecole.periodes[0]).await;
    let colonnes: Vec<&Value> = corps["evaluations"]
        .as_array()
        .expect("évaluations")
        .iter()
        .map(|evaluation| &evaluation["id"])
        .collect();
    assert_eq!(colonnes, [&json!(publiee), &json!(ouverte)], "par date");
    assert_eq!(corps["evaluations"][0]["editable"], false);
    assert!(corps["evaluations"][0]["lock_reason"].is_string());
    assert_eq!(corps["evaluations"][1]["editable"], true);
    assert_eq!(corps["provisional"], true);
    // Interrogations de même poids : (16/20 + 4/10) / 2 = 60 %.
    let kabila = eleve(&corps, "Kabila Aline");
    assert_eq!(kabila["percentage"], "60.0", "{kabila}");
    assert_eq!(kabila["marks"].as_array().map(Vec::len), Some(2));
    // Une absence exclue ne compte pas ; une note manquante se signale.
    let ilunga = eleve(&corps, "Ilunga Chantal");
    assert_eq!(
        (&ilunga["percentage"], &ilunga["missing_marks"]),
        (&Value::Null, &json!(1))
    );

    // Une note s'enregistre avec la version lue ici, par la route de son évaluation.
    let note = kabila["marks"]
        .as_array()
        .expect("notes")
        .iter()
        .find(|note| note["evaluation_id"] == json!(ouverte))
        .expect("note");
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &format!("/evaluations/{ouverte}/marks"),
            enseignant,
            Some(json!({ "marks": [{
                "enrollment_id": kabila["enrollment_id"], "score": "8", "is_absent": false,
                "version": note["version"],
            }] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let corps = carnet(&contexte, maths, ecole.periodes[0]).await;
    assert_eq!(eleve(&corps, "Kabila Aline")["percentage"], "80.0");

    // Le semestre réunit ses périodes et son examen.
    let corps = carnet(&contexte, maths, ecole.semestres[0]).await;
    assert_eq!(corps["evaluations"].as_array().map(Vec::len), Some(3));
    assert_eq!(corps["evaluations"][2]["id"], json!(examen));
    assert_eq!(corps["periods"].as_array().map(Vec::len), Some(6));

    // Sans période, une période simple s'ouvre, jamais un semestre.
    let chemin = format!("/courses/{maths}/gradebook");
    let (statut, corps) = contexte.appeler("GET", &chemin, enseignant, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(corps["period"]["parent_period_id"].is_string(), "{corps}");
    let (_, etranger) = contexte.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&ecole.enseignant_b, StatusCode::NOT_FOUND),
        (&etranger, StatusCode::NOT_FOUND),
        (&ecole.parent, StatusCode::NOT_FOUND),
    ] {
        let (statut, _) = contexte.appeler("GET", &chemin, compte, None).await;
        assert_eq!(statut, attendu);
    }
    let (statut, _) = contexte
        .appeler(
            "GET",
            &format!("{chemin}?period_id={}", Uuid::now_v7()),
            enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "période inconnue");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_evaluation_a_venir_n_attend_encore_aucune_note() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let maths = ecole.cours_a[0];
    let prevue = contexte.creer(&ecole.enseignant, maths, json!({})).await;
    contexte
        .executer(
            "UPDATE enrollment_class_history SET start_date = current_date - 90
             WHERE tenant_id = $1",
            &[],
        )
        .await;
    for (dater, manquantes) in [
        (
            "UPDATE evaluations SET evaluation_date = current_date + 2
             WHERE tenant_id = $1 AND id = $2",
            0,
        ),
        (
            "UPDATE evaluations SET evaluation_date = current_date - 2
             WHERE tenant_id = $1 AND id = $2",
            1,
        ),
    ] {
        contexte.executer(dater, &[prevue]).await;
        let corps = carnet(&contexte, maths, ecole.periodes[0]).await;
        assert_eq!(
            corps["evaluations"][0]["id"],
            json!(prevue),
            "colonne déjà là"
        );
        assert_eq!(
            eleve(&corps, "Kabila Aline")["missing_marks"],
            json!(manquantes),
            "{dater}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn tout_publie_la_moyenne_du_carnet_est_celle_du_resultat() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let maths = ecole.cours_a[0];
    contexte
        .publiee(maths, &["16", "10", "7", "4"], json!({}))
        .await;
    contexte
        .publiee(
            maths,
            &["5", "9", "A", "3"],
            json!({ "title": "Interrogation 2", "max_score": "10", "weight": "2" }),
        )
        .await;
    let corps = carnet(&contexte, maths, ecole.periodes[0]).await;
    assert_eq!(corps["provisional"], false);
    let resultats = contexte
        .resultats(&contexte.banc.directeur, ecole.classe_a, ecole.periodes[0])
        .await;
    let rang = resultats["courses"]
        .as_array()
        .expect("cours")
        .iter()
        .position(|cours| cours["subject"]["name"] == "Mathématiques")
        .expect("maths");
    for nom in [
        "Kabila Aline",
        "Mbuyi Benoît",
        "Ilunga Chantal",
        "Tshibangu David",
    ] {
        let attendu = &eleve(&resultats, nom)["results"][rang];
        let lu = eleve(&corps, nom);
        assert_eq!(
            (&lu["percentage"], &lu["max_total"]),
            (&attendu["percentage"], &attendu["max_total"]),
            "{nom}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_repechage_signale_qui_n_y_a_pas_droit() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &format!("/schemes/{}", contexte.bareme),
            directeur,
            Some(json!({
                "grade_id": ecole.grade, "pass_threshold": "50", "maxima_scheme": "custom",
                "absence_rule": "exclude", "remedial_enabled": true, "remedial_rule": "best",
                "remedial_max_percentage": "50", "version": 1,
                "categories": [
                    { "category_id": contexte.categories[0], "max_score": "20" },
                    { "category_id": contexte.categories[1], "max_score": "20" },
                    { "category_id": contexte.categories[2], "max_score": "20" },
                ],
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let examen = json!({
        "title": "Examen", "period_id": ecole.semestres[0],
        "category_id": contexte.categories[1], "evaluation_date": "2027-01-20",
    });
    contexte
        .publiee(ecole.cours_a[0], &["15", "6"], examen.clone())
        .await;
    let mut repechage = examen;
    repechage["title"] = json!("Repêchage");
    repechage["category_id"] = json!(contexte.categories[2]);
    repechage["evaluation_date"] = json!("2027-01-28");
    let id = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], repechage)
        .await;
    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!("/evaluations/{id}/marks"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let fermes: Vec<(&str, &Value)> = corps["marks"]
        .as_array()
        .expect("notes")
        .iter()
        .map(|ligne| {
            (
                ligne["student"]["display_name"].as_str().expect("nom"),
                &ligne["remedial_closed_at"],
            )
        })
        .collect();
    assert_eq!(
        fermes,
        [
            ("Ilunga Chantal", &Value::Null),
            ("Kabila Aline", &json!("75.0")),
            ("Mbuyi Benoît", &Value::Null),
            ("Tshibangu David", &Value::Null),
        ],
        "seul un élève au-dessus du seuil est signalé"
    );
}
