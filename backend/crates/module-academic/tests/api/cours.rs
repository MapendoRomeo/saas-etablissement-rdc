use serde_json::{Value, json};
use uuid::Uuid;

use crate::{detail, direction, elements, executer, matiere, noms, preparer, refus};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_coefficient_effectif_est_la_surcharge_de_la_classe_sinon_l_offre() {
    let (banc, ecole) = preparer().await;
    let chemin_a = format!("/classes/{}/subjects", ecole.classe_a);
    let cours = direction(&banc, "GET", &chemin_a, None, 200).await;
    let maths = elements(&cours)
        .iter()
        .find(|c| c["id"] == json!(ecole.cours_a[0]))
        .expect("mathématiques")
        .clone();
    assert_eq!(maths["coefficient"], "2.00");
    assert_eq!(maths["weekly_hours"], "4.0");
    assert_eq!(maths["teacher"]["display_name"], "Kalala Grâce");
    // Le cours optionnel vient après les cours obligatoires.
    assert_eq!(elements(&cours)[2]["subject"]["name"], "Informatique");
    assert_eq!(elements(&cours)[2]["is_optional"], true);

    let chemin = format!("/class-subjects/{}", ecole.cours_a[0]);
    let saisie = json!({ "coefficient_override": "3,5", "version": 1 });
    let modifie = direction(&banc, "PUT", &chemin, Some(saisie.clone()), 200).await;
    assert_eq!(modifie["coefficient"], "3.50");
    assert_eq!(modifie["offering_coefficient"], "2.00");
    refus(&banc, "PUT", &chemin, saisie, (409, "VERSION_CONFLICT")).await;
    let corps = refus(
        &banc,
        "PUT",
        &chemin,
        json!({ "coefficient_override": "0", "version": 2 }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert!(detail(&corps, "coefficient_override"));
    // L'autre classe suit toujours l'offre ; sans surcharge, celle-ci revient.
    let cours_b = direction(
        &banc,
        "GET",
        &format!("/classes/{}/subjects", ecole.classe_b),
        None,
        200,
    )
    .await;
    let maths_b = elements(&cours_b)
        .iter()
        .find(|c| c["id"] == json!(ecole.cours_b[0]))
        .expect("mathématiques");
    assert_eq!(maths_b["coefficient"], "2.00");
    let rendu = direction(
        &banc,
        "PUT",
        &chemin,
        Some(json!({ "coefficient_override": null, "version": 2 })),
        200,
    )
    .await;
    assert_eq!(rendu["coefficient"], "2.00");
    assert_eq!(banc.audits("academic.class_subject_saved").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_optionnel_reste_propre_a_sa_classe() {
    let (banc, ecole) = preparer().await;
    let musique = matiere(&banc, "MUS", "Musique", "1").await;
    let chemin = format!("/classes/{}/subjects", ecole.classe_a);
    // Hors de l'offre, un cours ne peut pas être obligatoire.
    refus(
        &banc,
        "POST",
        &chemin,
        json!({ "subject_id": musique, "is_optional": false }),
        (422, "SUBJECT_NOT_OFFERED"),
    )
    .await;
    let cours = direction(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "subject_id": musique, "coefficient": "0.5", "weekly_hours": 1 })),
        201,
    )
    .await;
    assert_eq!(cours["is_optional"], true);
    assert_eq!(cours["coefficient"], "0.50");
    refus(
        &banc,
        "POST",
        &chemin,
        json!({ "subject_id": musique }),
        (409, "COURSE_ALREADY_EXISTS"),
    )
    .await;

    // Une nouvelle classe du même grade ne reçoit pas ce cours.
    let voisine = direction(
        &banc,
        "POST",
        "/classes",
        Some(json!({
            "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
        })),
        201,
    )
    .await;
    assert_eq!(voisine["course_count"], 3);
    let chemin_offre = format!("/offerings?grade_id={}", ecole.grade);
    let offre = direction(&banc, "GET", &chemin_offre, None, 200).await;
    assert!(!noms(elements(&offre), "/subject/name").contains(&"Musique"));

    // La classe voisine peut l'ajouter à son tour, avec son propre poids.
    let chemin = format!("/classes/{}/subjects", voisine["id"].as_str().unwrap());
    let cours = direction(
        &banc,
        "POST",
        &chemin,
        Some(json!({ "subject_id": musique, "coefficient": "2" })),
        201,
    )
    .await;
    assert_eq!(cours["coefficient"], "2.00");
    assert_eq!(cours["coefficient_override"], "2.00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_se_desactive_puis_se_reactive_sans_perdre_ses_affectations() {
    let (banc, ecole) = preparer().await;
    let chemin = format!("/class-subjects/{}", ecole.cours_a[1]);
    refus(
        &banc,
        "POST",
        &format!("{chemin}/deactivate"),
        json!({ "version": 7 }),
        (409, "VERSION_CONFLICT"),
    )
    .await;
    let cours = direction(&banc, "POST", &format!("{chemin}/deactivate"), None, 200).await;
    assert_eq!(cours["active"], false);
    assert_eq!(cours["teacher"]["display_name"], "Kalala Grâce");
    let liste = format!("/classes/{}/subjects", ecole.classe_a);
    let actifs = direction(&banc, "GET", &liste, None, 200).await;
    assert_eq!(elements(&actifs).len(), 2);
    let tous = direction(
        &banc,
        "GET",
        &format!("{liste}?include_inactive=true"),
        None,
        200,
    )
    .await;
    assert_eq!(elements(&tous).len(), 3);
    // Réappliquer l'offre ne ranime pas un cours retiré volontairement.
    let corps = direction(&banc, "POST", &format!("{liste}/apply-offering"), None, 200).await;
    assert_eq!(corps["added"], 0);

    let retour = direction(
        &banc,
        "POST",
        &liste,
        Some(json!({ "subject_id": ecole.matieres[1], "is_optional": false })),
        200,
    )
    .await;
    assert_eq!(
        retour["id"],
        json!(ecole.cours_a[1]),
        "même cours, même historique"
    );
    assert_eq!(retour["active"], true);
    assert_eq!(banc.audits("academic.class_subject_deactivated").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_aux_notes_publiees_ne_se_retire_plus() {
    let (banc, ecole) = preparer().await;
    let (categorie, evaluation) = (Uuid::now_v7(), Uuid::now_v7());
    executer(
        &banc,
        "INSERT INTO evaluation_categories (id, tenant_id, academic_year_id, code, name, kind)
         VALUES ($2, $1, $3, 'TJ', 'Travaux journaliers', 'continuous')",
        &[categorie, ecole.annee],
    )
    .await;
    executer(
        &banc,
        "INSERT INTO evaluations
             (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id,
              created_by, title, evaluation_date, max_score, status)
         VALUES ($2, $1, $3, $4, $5, $6, $7, 'Interrogation 1', DATE '2026-10-05', 20,
                 'published')",
        &[
            evaluation,
            ecole.annee,
            ecole.cours_a[0],
            ecole.periodes[0],
            categorie,
            banc.directeur.user_id,
        ],
    )
    .await;
    let chemin = format!("/class-subjects/{}", ecole.cours_a[0]);
    refus(
        &banc,
        "POST",
        &format!("{chemin}/deactivate"),
        json!({}),
        (409, "COURSE_HAS_PUBLISHED_MARKS"),
    )
    .await;
    refus(
        &banc,
        "PUT",
        &chemin,
        json!({ "active": false, "version": 1 }),
        (409, "COURSE_HAS_PUBLISHED_MARKS"),
    )
    .await;
    let liste = format!("/classes/{}/subjects", ecole.classe_a);
    let cours = direction(&banc, "GET", &liste, None, 200).await;
    let maths = elements(&cours)
        .iter()
        .find(|c| c["id"] == json!(ecole.cours_a[0]))
        .expect("mathématiques");
    assert_eq!(maths["evaluation_count"], 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_cours_d_une_classe_verrouillee_ne_changent_plus() {
    let (banc, ecole) = preparer().await;
    executer(
        &banc,
        "UPDATE classes SET status = 'locked' WHERE tenant_id = $1 AND id = $2",
        &[ecole.classe_a],
    )
    .await;
    let liste = format!("/classes/{}/subjects", ecole.classe_a);
    let ajout = json!({ "subject_id": ecole.matieres[0] });
    refus(&banc, "POST", &liste, ajout, (409, "CLASS_LOCKED")).await;
    refus(
        &banc,
        "PUT",
        &format!("/class-subjects/{}", ecole.cours_a[0]),
        json!({ "coefficient_override": "3", "version": 1 }),
        (409, "CLASS_LOCKED"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_creee_avant_l_offre_recoit_ses_cours_ensuite() {
    let (banc, ecole) = preparer().await;
    let grade = direction(
        &banc,
        "POST",
        "/grades",
        Some(json!({ "cycle_id": ecole.cycle, "code": "S2", "name": "2e secondaire" })),
        201,
    )
    .await;
    let classe = direction(
        &banc,
        "POST",
        "/classes",
        Some(json!({ "grade_id": grade["id"], "parallel_code": "A" })),
        201,
    )
    .await;
    assert_eq!(classe["display_name"], "2e secondaire A");
    assert_eq!(classe["course_count"], 0);
    direction(
        &banc,
        "PUT",
        "/offerings",
        Some(json!({
            "grade_id": grade["id"],
            "items": [{ "subject_id": ecole.matieres[0], "coefficient": 4 }],
        })),
        200,
    )
    .await;
    let chemin = format!(
        "/classes/{}/subjects/apply-offering",
        classe["id"].as_str().unwrap()
    );
    let corps = direction(&banc, "POST", &chemin, None, 200).await;
    assert_eq!(corps["added"], 1);
    assert_eq!(elements(&corps)[0]["coefficient"], "4.00");
    assert_eq!(elements(&corps)[0]["teacher"], Value::Null);
}
