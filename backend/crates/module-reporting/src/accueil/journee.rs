//! « Ma journée » : cours du jour, classes et notes à compléter de
//! l'enseignant connecté, d'après ce qu'il enseigne ce jour-là : ses affectations, et
//! les cours où il remplace quelqu'un.

use chrono::NaiveTime;
use serde_json::{Value, json};
use socle::perimetre::service;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::contexte::Contexte;

/// Créneau, début, fin, classe, matière, salle, état de l'appel du cours, personne
/// remplacée ce jour-là.
type Cours = (
    Uuid,
    NaiveTime,
    NaiveTime,
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Classe, nom, titulaire, effectif, appel validé (`None` : pas commencé).
type Classe = (Uuid, String, bool, i64, Option<bool>);

/// Évaluation, titre, classe, matière, notes manquantes, total de lignes.
type Evaluation = (Uuid, String, String, String, i64, i64);

pub async fn lire(op: &mut Operation<'_>, contexte: &Contexte) -> Result<Value, ErreurApi> {
    let (tenant_id, compte) = (op.acteur.tenant_id(), op.acteur.user_id());
    let tenus = service(op, tenant_id, compte, Some(contexte.aujourdhui)).await?;
    let cours: Vec<Cours> = sqlx::query_as(
        "WITH seances AS MATERIALIZED (
             SELECT te.class_subject_id, te.room_id, ts.id AS creneau, ts.start_time, ts.end_time
             FROM timetable_entries te
             JOIN emplois_en_vigueur($1, $4) v ON v.timetable_id = te.timetable_id
             JOIN time_slots ts ON ts.tenant_id = te.tenant_id AND ts.id = te.time_slot_id
                  AND ts.day_of_week = extract(isodow FROM $4::date)::int
             WHERE te.tenant_id = $1 AND te.class_subject_id = ANY($2)
         )
         SELECT x.creneau, x.start_time, x.end_time, c.id, c.display_name, m.name, r.name, f.status,
                (SELECT concat_ws(' ', q.last_name, nullif(q.middle_name, ''), q.first_name)
                 FROM remplacements_en_vigueur($1, $4) s
                 JOIN teachers u ON u.tenant_id = $1 AND u.id = s.replaced_id
                 JOIN persons q ON q.tenant_id = $1 AND q.id = u.person_id
                 WHERE s.class_subject_id = x.class_subject_id)
         FROM seances x
         JOIN class_subjects cs ON cs.tenant_id = $1 AND cs.id = x.class_subject_id
         JOIN classes c ON c.tenant_id = $1 AND c.id = cs.class_id AND c.academic_year_id = $3
         JOIN subject_offerings o ON o.tenant_id = $1 AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = $1 AND m.id = o.subject_id
         LEFT JOIN rooms r ON r.tenant_id = $1 AND r.id = x.room_id
         LEFT JOIN attendance_sessions f ON f.tenant_id = $1 AND f.class_id = c.id
              AND f.session_date = $4 AND f.session_type = 'course' AND f.time_slot_id = x.creneau
         ORDER BY x.start_time, c.display_name",
    )
    .bind(tenant_id)
    .bind(&tenus.cours)
    .bind(contexte.annee_id)
    .bind(contexte.aujourdhui)
    .fetch_all(&mut **op)
    .await?;

    // Une classe qui n'a jamais eu que des appels de cours n'attend pas celui de la
    // journée : ses cours validés suffisent.
    let classes: Vec<Classe> = sqlx::query_as(
        "SELECT c.id, c.display_name, bool_or(x.titulaire),
                (SELECT count(*) FROM enrollments e WHERE e.tenant_id = c.tenant_id
                   AND e.class_id = c.id AND e.status = 'active'),
                (SELECT bool_or(f.status IN ('submitted', 'locked')) FROM attendance_sessions f
                  WHERE f.tenant_id = c.tenant_id AND f.class_id = c.id
                    AND f.session_date = $4
                    AND (f.session_type <> 'course' OR NOT EXISTS (
                         SELECT 1 FROM attendance_sessions j
                         WHERE j.tenant_id = c.tenant_id AND j.class_id = c.id
                           AND j.session_type <> 'course')))
         FROM (
             SELECT classe AS class_id, true AS titulaire FROM unnest($5::uuid[]) AS t (classe)
             UNION ALL
             SELECT cs.class_id, false FROM class_subjects cs
             WHERE cs.tenant_id = $1 AND cs.id = ANY($2)
         ) x
         JOIN classes c ON c.tenant_id = $1 AND c.id = x.class_id
              AND c.academic_year_id = $3 AND c.status <> 'archived'
         GROUP BY c.tenant_id, c.id, c.display_name
         ORDER BY bool_or(x.titulaire) DESC, c.display_name",
    )
    .bind(tenant_id)
    .bind(&tenus.cours)
    .bind(contexte.annee_id)
    .bind(contexte.aujourdhui)
    .bind(&tenus.classes)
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
                           AND i.status = 'active'
                           AND coalesce((SELECT max(h.start_date)
                                         FROM enrollment_class_history h
                                         WHERE h.tenant_id = $1 AND h.enrollment_id = i.id
                                           AND h.class_id = i.class_id), i.enrollment_date)
                               <= e.evaluation_date
                           AND NOT EXISTS (
                               SELECT 1 FROM marks n WHERE n.tenant_id = $1
                                 AND n.evaluation_id = e.id AND n.enrollment_id = i.id
                                 AND (n.score IS NOT NULL OR n.is_absent))) AS manque
                 FROM class_subjects cs
                 JOIN evaluations e ON e.tenant_id = cs.tenant_id AND e.class_subject_id = cs.id
                      AND e.academic_year_id = $3 AND e.status <> 'draft'
                      AND e.evaluation_date <= $4
                 JOIN evaluation_categories k ON k.tenant_id = e.tenant_id
                      AND k.id = e.category_id AND k.kind <> 'remedial'
                 JOIN academic_periods p ON p.tenant_id = e.tenant_id AND p.id = e.period_id
                      AND p.status = 'open'
                 WHERE cs.tenant_id = $1 AND cs.id = ANY($2)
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
    .bind(&tenus.cours)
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
            |(creneau, debut, fin, classe, nom, matiere, salle, appel, remplace)| json!({
                "slot_id": creneau,
                "start_time": debut.format("%H:%M").to_string(),
                "end_time": fin.format("%H:%M").to_string(),
                "class": { "id": classe, "display_name": nom },
                "subject": matiere,
                "room": salle,
                "attendance": etat(appel.map(|statut| statut != "open")),
                "replaces": remplace,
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
