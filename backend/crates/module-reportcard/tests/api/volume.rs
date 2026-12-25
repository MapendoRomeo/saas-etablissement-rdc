//! Mesure : une classe de 60 élèves et 15 cours (objectif : moins de cinq
//! minutes par classe).

use std::time::{Duration, Instant};

use serde_json::json;

use crate::jeu::Jeu;

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_de_soixante_eleves_et_quinze_cours_se_genere_en_secondes() {
    let jeu = Jeu::nouveau().await;
    let tenant = jeu.banc.tenant;
    // Douze cours et cinquante-six élèves de plus dans la classe A.
    sqlx::query(
        "WITH matieres AS (
             INSERT INTO subjects (id, tenant_id, code, name)
             SELECT gen_random_uuid(), $1, 'M' || n, 'Matière ' || n FROM generate_series(1, 12) n
             RETURNING id),
         offres AS (
             INSERT INTO subject_offerings
                 (id, tenant_id, academic_year_id, grade_id, section_id, subject_id, coefficient)
             SELECT gen_random_uuid(), $1, $2, $3, $4, id, 2 FROM matieres RETURNING id)
         INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
         SELECT gen_random_uuid(), $1, $5, id FROM offres",
    )
    .bind(tenant)
    .bind(jeu.ecole.annee)
    .bind(jeu.ecole.grade)
    .bind(jeu.ecole.section)
    .bind(jeu.ecole.classe_a)
    .execute(&jeu.banc.admin)
    .await
    .expect("cours");
    sqlx::query(
        "WITH personnes AS (
             INSERT INTO persons (id, tenant_id, last_name, first_name, search_name)
             SELECT gen_random_uuid(), $1, 'Nom' || lpad(n::text, 2, '0'), 'Prénom',
                    'nom' || lpad(n::text, 2, '0') || ' prenom'
             FROM generate_series(1, 56) n RETURNING id, search_name),
         eleves AS (
             INSERT INTO students (id, tenant_id, person_id, matricule)
             SELECT gen_random_uuid(), $1, id, 'VOL-' || search_name FROM personnes
             RETURNING id, matricule)
         INSERT INTO enrollments
             (id, tenant_id, academic_year_id, student_id, class_id, number, created_by)
         SELECT gen_random_uuid(), $1, $2, id, $3, matricule, $4 FROM eleves",
    )
    .bind(tenant)
    .bind(jeu.ecole.annee)
    .bind(jeu.ecole.classe_a)
    .bind(jeu.banc.directeur.user_id)
    .execute(&jeu.banc.admin)
    .await
    .expect("élèves");
    let categories = json!([
        { "category_id": jeu.travaux, "code": "TJ", "name": "Travaux", "kind": "continuous",
          "period_id": jeu.ecole.periodes[0], "score": "7", "max_score": "10", "counted": true },
        { "category_id": jeu.travaux, "code": "TJ", "name": "Travaux", "kind": "continuous",
          "period_id": jeu.ecole.periodes[1], "score": "6.5", "max_score": "10", "counted": true },
        { "category_id": jeu.examen, "code": "EX", "name": "Examen", "kind": "exam",
          "period_id": null, "score": "13", "max_score": "20", "counted": true },
    ]);
    let resultats = sqlx::query(
        "INSERT INTO subject_results
             (id, tenant_id, enrollment_id, class_subject_id, period_id, category_totals, total,
              max_total, percentage, coefficient, weighted_points, weighted_max)
         SELECT gen_random_uuid(), $1, e.id, cs.id, $3, $4, 26.5, 40, 66.25, o.coefficient,
                26.5 * o.coefficient, 40 * o.coefficient
         FROM enrollments e
         JOIN class_subjects cs ON cs.class_id = e.class_id
         JOIN subject_offerings o ON o.id = cs.subject_offering_id
         WHERE e.tenant_id = $1 AND e.class_id = $2",
    )
    .bind(tenant)
    .bind(jeu.ecole.classe_a)
    .bind(jeu.ecole.semestres[0])
    .bind(categories)
    .execute(&jeu.banc.admin)
    .await
    .expect("résultats");
    assert_eq!(resultats.rows_affected(), 900);
    jeu.cloturer(0).await;
    jeu.regle_de_decision(json!({})).await;

    let chrono = Instant::now();
    assert_eq!(jeu.generer().await["created"], 60);
    let generation = chrono.elapsed();
    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": ids })))
        .await;
    let chrono = Instant::now();
    let publies = jeu
        .reussir("POST", "/publish", Some(json!({ "ids": ids })))
        .await;
    assert_eq!(publies["published"], 60);
    let publication = chrono.elapsed();
    let chrono = Instant::now();
    let (statut, _, pdf) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards/pdf{}", jeu.cible()),
            Some(&jeu.banc.directeur),
            None,
            &[],
        )
        .await;
    assert!(statut.is_success());
    println!(
        "60 élèves × 15 cours : génération {generation:?}, publication {publication:?}, \
         PDF de la classe {:?} ({} Ko)",
        chrono.elapsed(),
        pdf.len() / 1024
    );
    assert!(
        generation < Duration::from_secs(20),
        "génération trop lente : {generation:?}"
    );
}
