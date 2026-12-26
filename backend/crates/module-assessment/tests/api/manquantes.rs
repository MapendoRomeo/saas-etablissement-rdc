//! UX-ASM-07 : notes manquantes, et relance de l'enseignant une fois par jour.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::commun::Contexte;

const RELANCE: &str = "/missing-marks/remind";

/// Date hier : la liste ne montre que des évaluations passées.
async fn hier(contexte: &Contexte) {
    contexte
        .executer(
            "UPDATE evaluations SET evaluation_date = current_date - 1 WHERE tenant_id = $1",
            &[],
        )
        .await;
    contexte
        .executer(
            "UPDATE enrollment_class_history SET start_date = current_date - 90
             WHERE tenant_id = $1",
            &[],
        )
        .await;
}

fn relancer(ids: &[Uuid]) -> Option<Value> {
    Some(json!({ "evaluation_ids": ids }))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_direction_voit_qui_doit_quoi_et_relance_une_fois_par_jour() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let maths = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    contexte
        .noter(&ecole.enseignant, maths, &["12", "A", "", ""])
        .await;
    let francais = contexte
        .creer(
            &ecole.enseignant,
            ecole.cours_a[1],
            json!({ "title": "Dictée" }),
        )
        .await;
    let complete = contexte
        .creer(directeur, ecole.cours_a[2], json!({ "title": "Tableur" }))
        .await;
    contexte
        .noter(directeur, complete, &["12", "10", "A", "9"])
        .await;
    hier(&contexte).await;

    let (statut, corps) = contexte
        .appeler("GET", "/missing-marks", directeur, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (&corps["total"], &corps["missing_marks"]),
        (&json!(2), &json!(6)),
        "une absence n'est pas un oubli : {corps}"
    );
    let ligne = corps["items"]
        .as_array()
        .expect("lignes")
        .iter()
        .find(|ligne| ligne["id"] == json!(maths))
        .expect("maths");
    assert_eq!(
        (
            &ligne["missing_count"],
            &ligne["student_count"],
            &ligne["teacher"]["display_name"],
            &ligne["can_remind"],
        ),
        (&json!(2), &json!(4), &json!("Kalala Grâce"), &json!(true))
    );
    // Chacun ses cours : l'autre enseignant n'a rien à compléter.
    let (_, corps) = contexte
        .appeler("GET", "/missing-marks", &ecole.enseignant, None)
        .await;
    assert_eq!(corps["total"], 2);
    assert_eq!(corps["items"][0]["can_remind"], false);
    let (_, corps) = contexte
        .appeler("GET", "/missing-marks", &ecole.enseignant_b, None)
        .await;
    assert_eq!(corps["total"], 0, "{corps}");

    let (_, etranger) = contexte.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&ecole.enseignant, StatusCode::FORBIDDEN),
        (&ecole.parent, StatusCode::FORBIDDEN),
        (&etranger, StatusCode::NOT_FOUND),
    ] {
        let (statut, _) = contexte
            .appeler("POST", RELANCE, compte, relancer(&[maths]))
            .await;
        assert_eq!(statut, attendu);
    }

    // Deux évaluations d'un même enseignant : un seul avis.
    let (statut, corps) = contexte
        .appeler(
            "POST",
            RELANCE,
            directeur,
            relancer(&[maths, francais, complete]),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (&corps["reminded"], &corps["teachers"], &corps["skipped"]),
        (&json!(2), &json!(1), &json!(1))
    );
    let avis = contexte.notifications(&ecole.enseignant).await;
    assert_eq!(avis.len(), 1, "{avis:?}");
    let (type_code, _, texte, _) = &avis[0];
    assert_eq!(type_code, "evaluation.marks_missing");
    assert!(
        texte.contains("Dictée") && texte.contains("Mathématiques"),
        "{texte}"
    );
    assert!(!texte.contains("Kabila"), "aucun nom d'élève : {texte}");
    assert!(contexte.notifications(&ecole.enseignant_b).await.is_empty());
    assert_eq!(contexte.banc.audits("evaluation.reminded").await, 2);
    let (_, trace) = contexte.audit("evaluation.reminded").await;
    assert_eq!(trace["teacher"], "Kalala Grâce");

    let (statut, corps) = contexte
        .appeler("POST", RELANCE, directeur, relancer(&[maths]))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("ALREADY_REMINDED"))
    );
    let (_, corps) = contexte
        .appeler("GET", "/missing-marks", directeur, None)
        .await;
    assert_eq!(corps["items"][0]["reminded_today"], true);
    assert_eq!(corps["items"][0]["can_remind"], false);
    // Une relance n'est pas une modification : la saisie en cours garde sa version.
    let (_, corps) = contexte
        .appeler("GET", &format!("/evaluations/{maths}"), directeur, None)
        .await;
    assert_eq!(corps["version"], 1);

    // Le lendemain, on peut recommencer.
    contexte
        .executer(
            "UPDATE evaluations SET reminded_at = now() - interval '2 days'
             WHERE tenant_id = $1 AND id = $2",
            &[maths],
        )
        .await;
    let (statut, corps) = contexte
        .appeler("POST", RELANCE, directeur, relancer(&[maths]))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let avis = contexte.notifications(&ecole.enseignant).await;
    assert!(avis[1].2.contains("Il manque 2 notes"), "{:?}", avis[1]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_relance_que_personne_ne_recevrait_est_refusee() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    // Aucun enseignant n'est affecté aux cours de la classe B.
    let orpheline = contexte.creer(directeur, ecole.cours_b[0], json!({})).await;
    let maths = contexte.creer(directeur, ecole.cours_a[0], json!({})).await;
    hier(&contexte).await;
    let refus = |ids: Vec<Uuid>| {
        let contexte = &contexte;
        async move {
            let (statut, corps) = contexte
                .appeler("POST", RELANCE, directeur, relancer(&ids))
                .await;
            (statut, corps["code"].as_str().unwrap_or("").to_string())
        }
    };
    let conflit = |code: &str| (StatusCode::CONFLICT, code.to_string());
    assert_eq!(
        refus(vec![orpheline]).await,
        conflit("TEACHER_NOT_REACHABLE")
    );
    let (_, corps) = contexte
        .appeler(
            "GET",
            &format!("/missing-marks?class_id={}", ecole.classe_b),
            directeur,
            None,
        )
        .await;
    assert_eq!(
        (&corps["total"], &corps["items"][0]["teacher"]),
        (&json!(1), &Value::Null)
    );
    assert_eq!(corps["items"][0]["can_remind"], false);

    // Période fermée : l'enseignant ne pourrait rien y faire.
    contexte
        .executer(
            "UPDATE academic_periods SET status = 'closed' WHERE tenant_id = $1 AND id = $2",
            &[ecole.periodes[0]],
        )
        .await;
    assert_eq!(refus(vec![maths]).await, conflit("NOTHING_TO_REMIND"));
    let (_, corps) = contexte
        .appeler("GET", "/missing-marks", directeur, None)
        .await;
    assert_eq!(corps["total"], 0, "les périodes ouvertes d'abord");
    // Choisie, une période fermée se lit encore ; son semestre la contient.
    for periode in [ecole.periodes[0], ecole.semestres[0]] {
        let (_, corps) = contexte
            .appeler(
                "GET",
                &format!("/missing-marks?period_id={periode}"),
                directeur,
                None,
            )
            .await;
        assert_eq!(corps["total"], 2, "{corps}");
    }
    assert_eq!(refus(Vec::new()).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refus(vec![Uuid::now_v7()]).await.0, StatusCode::NOT_FOUND);
    assert_eq!(contexte.banc.audits("evaluation.reminded").await, 0);
}
