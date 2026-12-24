//! « Ma journée » : cours du jour, classes et notes à compléter de
//! l'enseignant connecté, d'après ses seules affectations actives.

use chrono::NaiveTime;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::Contexte;

/// Créneau, début, fin, classe, matière, salle, état de l'appel du cours.
type Cours = (
    Uuid,
    NaiveTime,
    NaiveTime,
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
);

/// Classe, nom, titulaire, effectif, appel validé (`None` : pas commencé).
type Classe = (Uuid, String, bool, i64, Option<bool>);

/// Évaluation, titre, classe, matière, notes manquantes, total de lignes.
type Evaluation = (Uuid, String, String, String, i64, i64);

pub async fn lire(
    op: &mut Operation<'_>,
    contexte: &Contexte,
    enseignant: Uuid,
) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let cours: Vec<Cours> = sqlx::query_as(
        "WITH seances AS MATERIALIZED (
             SELECT te.class_subject_id, te.room_id, ts.id AS creneau, ts.start_time, ts.end_time
             FROM teaching_assignments ta
             JOIN timetable_entries te ON te.tenant_id = ta.tenant_id
                  AND te.class_subject_id = ta.class_subject_id
             JOIN timetables t ON t.tenant_id = te.tenant_id AND t.id = te.timetable_id
                  AND t.status = 'published'
             JOIN time_slots ts ON ts.tenant_id = te.tenant_id AND ts.id = te.time_slot_id
                  AND ts.day_of_week = extract(isodow FROM $4::date)::int
             WHERE ta.tenant_id = $1 AND ta.teacher_id = $2 AND ta.academic_year_id = $3
               AND ta.status = 'active'
         )
         SELECT x.creneau, x.start_time, x.end_time, c.id, c.display_name, m.name, r.name, f.status
         FROM seances x
         JOIN class_subjects cs ON cs.tenant_id = $1 AND cs.id = x.class_subject_id
         JOIN classes c ON c.tenant_id = $1 AND c.id = cs.class_id
         JOIN subject_offerings o ON o.tenant_id = $1 AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = $1 AND m.id = o.subject_id
         LEFT JOIN rooms r ON r.tenant_id = $1 AND r.id = x.room_id
         LEFT JOIN attendance_sessions f ON f.tenant_id = $1 AND f.class_id = c.id
              AND f.session_date = $4 AND f.session_type = 'course' AND f.time_slot_id = x.creneau
         ORDER BY x.start_time, c.display_name",
    )
    .bind(tenant_id)
    .bind(enseignant)
    .bind(contexte.annee_id)
    .bind(contexte.aujourdhui)
    .fetch_all(&mut **op)
    .await?;

    let classes: Vec<Classe> = sqlx::query_as(
        "SELECT c.id, c.display_name, bool_or(x.titulaire),
                (SELECT count(*) FROM enrollments e WHERE e.tenant_id = c.tenant_id
                   AND e.class_id = c.id AND e.status = 'active'),
                (SELECT bool_or(f.status IN ('submitted', 'locked')) FROM attendance_sessions f
                  WHERE f.tenant_id = c.tenant_id AND f.class_id = c.id
                    AND f.session_date = $4 AND f.session_type <> 'course')
         FROM (
             SELECT h.class_id, true AS titulaire FROM homeroom_assignments h
             WHERE h.tenant_id = $1 AND h.teacher_id = $2 AND h.status = 'active'
             UNION ALL
             SELECT cs.class_id, false FROM teaching_assignments ta
             JOIN class_subjects cs ON cs.tenant_id = ta.tenant_id AND cs.id = ta.class_subject_id
                  AND cs.active
             WHERE ta.tenant_id = $1 AND ta.teacher_id = $2 AND ta.status = 'active'
         ) x
         JOIN classes c ON c.tenant_id = $1 AND c.id = x.class_id
              AND c.academic_year_id = $3 AND c.status <> 'archived'
         GROUP BY c.tenant_id, c.id, c.display_name
         ORDER BY bool_or(x.titulaire) DESC, c.display_name",
    )
    .bind(tenant_id)
    .bind(enseignant)
    .bind(contexte.annee_id)
    .bind(contexte.aujourdhui)
    .fetch_all(&mut **op)
    .await?;

    // Ses propres cours seulement : un titulaire ne saisit pas les notes de
    // ses collègues.
    let evaluations: Vec<Evaluation> = sqlx::query_as(
        "WITH incompletes AS MATERIALIZED (
             SELECT x.* FROM (
                 SELECT e.id, e.title, e.evaluation_date, e.class_subject_id, cs.class_id,
                        cs.subject_offering_id,
                        (SELECT count(*) FROM enrollments i
                         WHERE i.tenant_id = $1 AND i.class_id = cs.class_id
                           AND i.status = 'active' AND i.enrollment_date <= e.evaluation_date
                           AND NOT EXISTS (
                               SELECT 1 FROM marks n WHERE n.tenant_id = $1
                                 AND n.evaluation_id = e.id AND n.enrollment_id = i.id
                                 AND (n.score IS NOT NULL OR n.is_absent))) AS manque
                 FROM teaching_assignments ta
                 JOIN class_subjects cs ON cs.tenant_id = ta.tenant_id
                      AND cs.id = ta.class_subject_id
                 JOIN evaluations e ON e.tenant_id = ta.tenant_id
                      AND e.class_subject_id = ta.class_subject_id AND e.status <> 'draft'
                      AND e.evaluation_date <= $4
                 JOIN academic_periods p ON p.tenant_id = e.tenant_id AND p.id = e.period_id
                      AND p.status = 'open'
                 WHERE ta.tenant_id = $1 AND ta.teacher_id = $2 AND ta.academic_year_id = $3
                   AND ta.status = 'active'
             ) x WHERE x.manque > 0
         )
         SELECT x.id, x.title, c.display_name, m.name, x.manque, count(*) OVER ()
         FROM incompletes x
         JOIN classes c ON c.tenant_id = $1 AND c.id = x.class_id
         JOIN subject_offerings o ON o.tenant_id = $1 AND o.id = x.subject_offering_id
         JOIN subjects m ON m.tenant_id = $1 AND m.id = o.subject_id
         ORDER BY x.evaluation_date, x.title, x.id LIMIT 5",
    )
    .bind(tenant_id)
    .bind(enseignant)
    .bind(contexte.annee_id)
    .bind(contexte.aujourdhui)
    .fetch_all(&mut **op)
    .await?;

    let etat = |valide: Option<bool>| match valide {
        Some(true) => "done",
        Some(false) => "open",
        None => "missing",
    };
    let total = evaluations.first().map_or(0, |evaluation| evaluation.5);
    Ok(json!({
        "date": contexte.aujourdhui,
        "courses": cours.into_iter().map(
            |(creneau, debut, fin, classe, nom, matiere, salle, appel)| json!({
                "slot_id": creneau,
                "start_time": debut.format("%H:%M").to_string(),
                "end_time": fin.format("%H:%M").to_string(),
                "class": { "id": classe, "display_name": nom },
                "subject": matiere,
                "room": salle,
                "attendance": etat(appel.map(|statut| statut != "open")),
            })
        ).collect::<Vec<_>>(),
        "classes": classes.into_iter().map(|(id, nom, titulaire, effectif, appel)| json!({
            "class": { "id": id, "display_name": nom },
            "is_homeroom": titulaire,
            "student_count": effectif,
            "attendance": etat(appel),
        })).collect::<Vec<_>>(),
        "evaluations": evaluations.into_iter().map(|(id, titre, classe, matiere, manque, _)| json!({
            "id": id, "title": titre, "class": classe, "subject": matiere, "missing": manque,
            "href": format!("/enseignement/evaluations/{id}"),
        })).collect::<Vec<_>>(),
        "evaluations_total": total,
    }))
}
