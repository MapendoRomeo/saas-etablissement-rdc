//! Coût de la détection des conflits à l'échelle d'une grande école.
//!
//! `cargo test -p module-timetable -- --ignored --nocapture mesure`

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use chrono::NaiveTime;
use serde_json::json;
use uuid::Uuid;

use module_timetable::conflits::{Occupation, Ressource, chevauchements};

use crate::outils::{BASE, Essai, uuid};

const CLASSES: usize = 60;
const CRENEAUX: usize = 40;

fn mediane(mut durees: Vec<Duration>) -> Duration {
    durees.sort_unstable();
    durees[durees.len() / 2]
}

async fn analyser(essai: &Essai) {
    sqlx::query(
        "ANALYZE classes, rooms, persons, teachers, subjects, subject_offerings, class_subjects,
                 teaching_assignments, time_slots, timetables, timetable_entries",
    )
    .execute(&essai.banc.admin)
    .await
    .expect("statistiques");
}

fn instant(minutes: usize) -> NaiveTime {
    let secondes = u32::try_from(minutes * 60).expect("minutes de la journée");
    NaiveTime::from_num_seconds_from_midnight_opt(secondes, 0).expect("heure")
}

/// 60 classes, 40 créneaux de 50 minutes (5 jours de 8 heures), chaque cours
/// occupant une classe, un enseignant et une salle, sans conflit.
fn semaine() -> Vec<Occupation> {
    let id = |rang: usize| Uuid::from_u128(rang as u128);
    let mut occupations = Vec::with_capacity(CLASSES * CRENEAUX * 3);
    for classe in 0..CLASSES {
        for creneau in 0..CRENEAUX {
            let debut = 450 + (creneau % 8) * 50;
            for ressource in [
                Ressource::Classe(id(classe)),
                // 24 séances par enseignant, soit 100 enseignants.
                Ressource::Enseignant(id((classe + CLASSES * (creneau % 5)) / 3)),
                Ressource::Salle(id(classe)),
            ] {
                occupations.push(Occupation {
                    ressource,
                    jour: i16::try_from(1 + creneau / 8).expect("jour"),
                    debut: instant(debut),
                    fin: instant(debut + 50),
                    cours: classe * CRENEAUX + creneau,
                });
            }
        }
    }
    occupations
}

#[test]
#[ignore = "mesure"]
fn mesure_du_balayage_face_a_la_comparaison_de_toutes_les_paires() {
    let occupations = semaine();
    let balayage = mediane(
        (0..50)
            .map(|_| {
                let copie = occupations.clone();
                let depart = Instant::now();
                std::hint::black_box(chevauchements(copie));
                depart.elapsed()
            })
            .collect(),
    );
    let naif = mediane(
        (0..3)
            .map(|_| {
                let depart = Instant::now();
                let mut paires = 0_usize;
                for (rang, x) in occupations.iter().enumerate() {
                    for y in &occupations[rang + 1..] {
                        if x.ressource == y.ressource
                            && x.jour == y.jour
                            && x.debut < y.fin
                            && y.debut < x.fin
                        {
                            paires += 1;
                        }
                    }
                }
                std::hint::black_box(paires);
                depart.elapsed()
            })
            .collect(),
    );
    println!(
        "balayage de {} occupations : {balayage:?} ; comparaison de toutes les paires : {naif:?}",
        occupations.len()
    );
    assert!(balayage < naif);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn mesure_sur_60_classes_et_40_creneaux() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let auteur = essai.banc.directeur.user_id;
    // Semaine de cinq jours de huit heures.
    let slots: Vec<_> = (0..8)
        .map(|rang| {
            json!({
                "label": format!("{}e heure", rang + 1),
                "start_time": instant(450 + rang * 50).format("%H:%M").to_string(),
                "end_time": instant(500 + rang * 50).format("%H:%M").to_string(),
            })
        })
        .collect();
    essai
        .reussir(
            "PUT",
            "/slots/day",
            Some(json!({ "day_of_week": 1, "slots": slots })),
        )
        .await;
    essai
        .reussir(
            "POST",
            "/slots/duplicate",
            Some(json!({ "education_level_id": null, "day_of_week": 1,
                         "target_days": [2, 3, 4, 5] })),
        )
        .await;

    // 60 classes de dix cours de quatre heures. Six classes voisines partagent
    // dix enseignants, chargés chacun de 24 séances ; à chaque heure, elles
    // suivent dix cours décalés, donc sans conflit. Une salle par classe.
    let (annee, grade, section) = (ecole.annee, ecole.grade, ecole.section);
    for (sql, ids) in [
        (
            "INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, section_id,
                                  parallel_code, display_name)
             SELECT gen_random_uuid(), $1, $2, $3, $4, 'M' || n, 'Classe ' || n
             FROM generate_series(0, 59) n",
            vec![annee, grade, section],
        ),
        (
            "INSERT INTO rooms (id, tenant_id, code, name)
             SELECT gen_random_uuid(), $1, 'M' || n, 'Salle ' || n FROM generate_series(0, 59) n",
            vec![],
        ),
        (
            "INSERT INTO persons (id, tenant_id, last_name, first_name, search_name)
             SELECT gen_random_uuid(), $1, 'Mesure', 'E' || n, 'mesure e' || n
             FROM generate_series(0, 99) n",
            vec![],
        ),
        (
            "INSERT INTO teachers (id, tenant_id, person_id, code, teacher_type)
             SELECT gen_random_uuid(), $1, id, first_name, 'secondary' FROM persons
             WHERE tenant_id = $1 AND last_name = 'Mesure'",
            vec![],
        ),
        (
            "INSERT INTO subjects (id, tenant_id, code, name)
             SELECT gen_random_uuid(), $1, 'K' || n, 'Matière ' || n FROM generate_series(0, 9) n",
            vec![],
        ),
        (
            "INSERT INTO subject_offerings (id, tenant_id, academic_year_id, grade_id, section_id,
                                            subject_id, coefficient, weekly_hours)
             SELECT gen_random_uuid(), $1, $2, $3, $4, id, 1, 4 FROM subjects
             WHERE tenant_id = $1 AND code LIKE 'K%'",
            vec![annee, grade, section],
        ),
        (
            "INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
             SELECT gen_random_uuid(), $1, c.id, o.id
             FROM classes c
             JOIN subject_offerings o ON o.tenant_id = c.tenant_id
             JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             WHERE c.tenant_id = $1 AND c.parallel_code LIKE 'M%' AND m.code LIKE 'K%'",
            vec![],
        ),
        (
            "INSERT INTO teaching_assignments (id, tenant_id, academic_year_id, class_subject_id,
                                               teacher_id, start_date, created_by)
             SELECT gen_random_uuid(), $1, $2, cs.id, t.id, DATE '2026-09-07', $3
             FROM class_subjects cs
             JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
             JOIN subject_offerings o ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             JOIN teachers t ON t.tenant_id = cs.tenant_id AND t.code = 'E' ||
                  (nullif(substr(c.parallel_code, 2), '')::int / 6 * 10 + nullif(substr(m.code, 2), '')::int)
             WHERE cs.tenant_id = $1 AND c.parallel_code LIKE 'M%' AND m.code ~ '^K[0-9]+$'",
            vec![annee, auteur],
        ),
        (
            "INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, status,
                                     published_at, published_by, created_by)
             SELECT gen_random_uuid(), $1, $2, id, 'published', now(), $3, $3
             FROM classes WHERE tenant_id = $1 AND parallel_code LIKE 'M%'",
            vec![annee, auteur],
        ),
        (
            "INSERT INTO timetable_entries (id, tenant_id, timetable_id, class_subject_id,
                                            teacher_id, room_id, time_slot_id)
             SELECT gen_random_uuid(), $1, v.id, cs.id, a.teacher_id, r.id, s.id
             FROM timetables v
             JOIN classes c ON c.tenant_id = v.tenant_id AND c.id = v.class_id
             CROSS JOIN (SELECT id, row_number() OVER (ORDER BY day_of_week, start_time) - 1 AS n
                         FROM time_slots WHERE tenant_id = $1) s
             JOIN subjects m ON m.tenant_id = $1 AND m.code = 'K' ||
                  (s.n + nullif(substr(c.parallel_code, 2), '')::int % 6) % 10
             JOIN subject_offerings o ON o.tenant_id = $1 AND o.subject_id = m.id
             JOIN class_subjects cs
               ON cs.tenant_id = $1 AND cs.class_id = c.id AND cs.subject_offering_id = o.id
             JOIN teaching_assignments a ON a.tenant_id = $1 AND a.class_subject_id = cs.id
             JOIN rooms r ON r.tenant_id = $1 AND r.code = c.parallel_code
             WHERE v.tenant_id = $1",
            vec![],
        ),
    ] {
        // Tables remplies à l'instant : sans statistiques, la préparation des
        // données durerait plus longtemps que ce que l'on mesure.
        analyser(&essai).await;
        essai.executer(sql, &ids).await;
    }
    analyser(&essai).await;
    let seances = essai
        .compter("SELECT count(*) FROM timetable_entries WHERE tenant_id = $1")
        .await;
    assert_eq!(seances, 2400);

    // On reprend les 40 séances d'une classe : ses dix enseignants ont 200
    // séances dans les classes voisines.
    let classe: Uuid =
        sqlx::query_scalar("SELECT id FROM classes WHERE tenant_id = $1 AND parallel_code = 'M59'")
            .bind(essai.banc.tenant)
            .fetch_one(&essai.banc.admin)
            .await
            .expect("classe mesurée");
    let publiee = essai
        .reussir("GET", &format!("/classes/{classe}"), None)
        .await;
    let seances = publiee["entries"].as_array().expect("séances");
    assert_eq!(seances.len(), CRENEAUX);
    let mut placements = Vec::new();
    for seance in seances {
        let depart = Instant::now();
        let vue = essai
            .pose(
                classe,
                uuid(&seance["slot_id"]),
                uuid(&seance["class_subject_id"]),
                Some(uuid(&seance["room"]["id"])),
            )
            .await;
        placements.push(depart.elapsed());
        assert_eq!(vue["conflicts"], json!([]));
    }
    let chronometrer = async |methode: &str, chemin: String| {
        let mut durees = Vec::new();
        for _ in 0..15 {
            let depart = Instant::now();
            let (statut, corps) = essai
                .banc
                .appeler(methode, &chemin, &essai.banc.directeur, None)
                .await;
            assert_eq!(statut, StatusCode::OK, "{corps}");
            durees.push(depart.elapsed());
        }
        mediane(durees)
    };
    let controle = chronometrer("GET", format!("{BASE}/classes/{}/review", classe)).await;
    let ensemble = chronometrer("GET", format!("{BASE}/overview")).await;
    let depart = Instant::now();
    essai.publier(classe).await;
    let publication = depart.elapsed();
    println!(
        "2 400 séances publiées ; médianes, requête HTTP entière comprise : placer un cours avec \
         contrôle {:?}, récapitulatif de publication {controle:?}, vue d'ensemble de l'année \
         {ensemble:?} ; publication {publication:?}",
        mediane(placements)
    );
}
