//! Les absences d'un bulletin : une journée ne se compte qu'une fois, et un cours
//! manqué se dit « cours manqué » (FR-ATT-001, FR-RCP-012).

use serde_json::{Value, json};
use uuid::Uuid;

use crate::jeu::{Jeu, chemin};

/// Appel validé de la classe A, `heure` pour un cours, `None` pour la journée.
/// Kabila Aline y a ce statut ; ses camarades sont présents.
async fn appel(jeu: &Jeu, jour: &str, heure: Option<&str>, statut: &str) {
    let feuille = Uuid::now_v7();
    let creneau = heure.map(|_| Uuid::now_v7());
    if let (Some(id), Some(debut)) = (creneau, heure) {
        sqlx::query(
            "INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
             VALUES ($1, $2, extract(isodow FROM $3::date), $4::time,
                     $4::time + interval '50 minutes', 'Cours')",
        )
        .bind(id)
        .bind(jeu.banc.tenant)
        .bind(jour)
        .bind(debut)
        .execute(&jeu.banc.admin)
        .await
        .expect("créneau");
    }
    sqlx::query(
        "WITH feuille AS (
             INSERT INTO attendance_sessions
                 (id, tenant_id, academic_year_id, class_id, session_date, session_type,
                  time_slot_id, status, taken_by)
             VALUES ($1, $2, $3, $4, $5::date,
                     CASE WHEN $6::uuid IS NULL THEN 'daily' ELSE 'course' END, $6, 'submitted', $7)
             RETURNING id)
         INSERT INTO attendance_records
             (id, tenant_id, session_id, enrollment_id, status, recorded_by)
         SELECT gen_random_uuid(), $2, feuille.id, e.id,
                CASE WHEN e.id = $8 THEN $9 ELSE 'present' END, $7
         FROM feuille, enrollments e WHERE e.tenant_id = $2 AND e.class_id = $4",
    )
    .bind(feuille)
    .bind(jeu.banc.tenant)
    .bind(jeu.ecole.annee)
    .bind(jeu.ecole.classe_a)
    .bind(jour)
    .bind(creneau)
    .bind(jeu.banc.directeur.user_id)
    .bind(jeu.ecole.eleves_a[0].inscription)
    .bind(statut)
    .execute(&jeu.banc.admin)
    .await
    .expect("appel validé");
}

/// Assiduité de Kabila Aline sur son bulletin, puis le texte de son PDF.
async fn bulletin(jeu: &Jeu) -> (Value, String) {
    jeu.generer().await;
    let bulletins = jeu.bulletins().await;
    let id = &bulletins[1]["id"];
    assert_eq!(bulletins[1]["student"]["display_name"], "Kabila Aline");
    let detail = jeu.reussir("GET", &chemin(id), None).await;
    let (statut, _, pdf) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards{}/pdf", chemin(id)),
            Some(&jeu.banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut.as_u16(), 200);
    (
        detail["snapshot"]["attendance"].clone(),
        socle::banc::textes_du_pdf(&pdf).join(" "),
    )
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_journee_appelee_aussi_par_cours_compte_une_absence_sur_le_bulletin() {
    let jeu = Jeu::complet().await;
    // Lundi : la journée et trois cours. Mardi : la journée, présente.
    appel(&jeu, "2026-10-05", None, "absent").await;
    for heure in ["07:30", "08:20", "09:10"] {
        appel(&jeu, "2026-10-05", Some(heure), "absent").await;
    }
    appel(&jeu, "2026-10-06", None, "present").await;
    let (assiduite, pdf) = bulletin(&jeu).await;
    // Rien de plus qu'avant dans l'instantané : l'empreinte des bulletins déjà émis
    // en dépend.
    assert_eq!(
        assiduite,
        json!({ "absent": 1, "justified": 0, "late": 0, "calls": 2 })
    );
    assert!(
        pdf.contains("0 justifiée, 1 non justifiée, 0 retard"),
        "{pdf}"
    );
    assert!(!pdf.contains("Cours manqués"), "{pdf}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ecole_qui_n_appelle_que_ses_cours_lit_des_cours_manques() {
    let jeu = Jeu::complet().await;
    for (heure, statut) in [
        ("07:30", "absent"),
        ("08:20", "absent"),
        ("09:10", "absent_justified"),
        ("10:20", "late"),
    ] {
        appel(&jeu, "2026-10-05", Some(heure), statut).await;
    }
    let (assiduite, pdf) = bulletin(&jeu).await;
    assert_eq!(
        assiduite,
        json!({
            "absent": 2, "justified": 1, "late": 1, "calls": 4,
            "absent_lessons": 2, "justified_lessons": 1,
        })
    );
    assert!(
        pdf.contains("Cours manqués") && pdf.contains("1 justifié, 2 non justifiés, 1 retard"),
        "{pdf}"
    );

    // Un jour où seule la journée est appelée s'y ajoute : le texte dit la part des cours.
    appel(&jeu, "2026-10-06", None, "absent").await;
    let (_, pdf) = bulletin(&jeu).await;
    assert!(
        pdf.contains("1 justifiée dont 1 cours, 3 non justifiées dont 2 cours, 1 retard"),
        "{pdf}"
    );
    assert!(!pdf.contains("Cours manqués"), "{pdf}");
}
