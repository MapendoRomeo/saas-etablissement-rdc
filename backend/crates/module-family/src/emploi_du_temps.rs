//! `GET /family/children/{id}/timetable` : emploi du temps de la classe en
//! vigueur aujourd'hui, même forme que `GET /timetable/classes/{id}`. Sans publication, la réponse
//! est vide et `status` vaut `null`. Un remplaçant y figure à la place de l'enseignant, d'après la
//! prochaine fois où la séance a lieu (FR-TTB-006).

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::nom_affiche;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Resultat};
use uuid::Uuid;

use crate::acces;
use crate::reponse::json_validable;

#[derive(sqlx::FromRow)]
struct Cours {
    id: Uuid,
    slot_id: Uuid,
    day_of_week: i16,
    start_time: String,
    end_time: String,
    subject_id: Uuid,
    subject_name: String,
    teacher_id: Uuid,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    replaced_id: Option<Uuid>,
    replaced_name: Option<String>,
    replaced_until: Option<NaiveDate>,
    room_id: Option<Uuid>,
    room_name: Option<String>,
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(eleve): Path<String>,
    entetes: HeaderMap,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let dossier = acces::exiger(&mut op, &eleve).await?;
    let tenant_id = acteur.tenant_id();
    // Les horaires d'une classe quittée ou d'une année finie n'ont plus cours.
    let classe = dossier.classe.filter(|_| dossier.en_cours);

    let publie: Option<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, published_at FROM timetables
         WHERE tenant_id = $1 AND class_id = $2
           AND id IN (SELECT e.timetable_id
                      FROM tenant_courant() c,
                           emplois_en_vigueur($1, (now() AT TIME ZONE c.timezone)::date) e)",
    )
    .bind(tenant_id)
    .bind(classe)
    .fetch_optional(&mut *op)
    .await?;
    let Some((emploi, publie_le)) = publie else {
        op.valider().await?;
        return json_validable(
            &entetes,
            &json!({
                "class": dossier.ref_classe(), "slots": [], "entries": [],
                "status": null, "published_at": null,
            }),
        );
    };

    // Grille du niveau : son horaire propre, à défaut l'horaire commun, plus
    // les créneaux retirés depuis mais encore occupés (comme module-timetable).
    let creneaux: Vec<(Uuid, i16, String, String, String, i32)> = sqlx::query_as(
        "WITH niveau AS (
             SELECT y.education_level_id AS id,
                    EXISTS (SELECT 1 FROM time_slots p
                            WHERE p.tenant_id = y.tenant_id AND p.active
                              AND p.education_level_id = y.education_level_id) AS horaire_propre
             FROM classes c
             JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
             JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
             WHERE c.tenant_id = $1 AND c.id = $2)
         SELECT ts.id, ts.day_of_week, to_char(ts.start_time, 'HH24:MI'),
                to_char(ts.end_time, 'HH24:MI'), ts.label, ts.sequence
         FROM time_slots ts
         CROSS JOIN niveau n
         WHERE ts.tenant_id = $1
           AND ((ts.active AND (ts.education_level_id = n.id
                                OR (ts.education_level_id IS NULL AND NOT n.horaire_propre)))
                OR EXISTS (SELECT 1 FROM timetable_entries x
                           WHERE x.tenant_id = ts.tenant_id AND x.timetable_id = $3
                             AND x.time_slot_id = ts.id))
         ORDER BY ts.day_of_week, ts.start_time, ts.id",
    )
    .bind(tenant_id)
    .bind(classe)
    .bind(emploi)
    .fetch_all(&mut *op)
    .await?;

    let cours: Vec<Cours> = sqlx::query_as(
        "SELECT x.id, ts.id AS slot_id, ts.day_of_week,
                to_char(ts.start_time, 'HH24:MI') AS start_time,
                to_char(ts.end_time, 'HH24:MI') AS end_time,
                su.id AS subject_id, su.name AS subject_name,
                t.id AS teacher_id, p.last_name, p.middle_name, p.first_name,
                rempl.replaced_id, rempl.replaced_name, rempl.end_date AS replaced_until,
                r.id AS room_id, r.name AS room_name
         FROM timetable_entries x
         JOIN time_slots ts ON ts.tenant_id = x.tenant_id AND ts.id = x.time_slot_id
         CROSS JOIN (SELECT (now() AT TIME ZONE timezone)::date AS jour FROM tenant_courant()) auj
         LEFT JOIN LATERAL (
             SELECT s.substitute_id, s.replaced_id, s.end_date,
                    concat_ws(' ', q.last_name, nullif(q.middle_name, ''), q.first_name)
                        AS replaced_name
             FROM remplacements_en_vigueur(
                      $1, auj.jour + (ts.day_of_week - extract(isodow FROM auj.jour)::int + 7) % 7) s
             JOIN teachers u ON u.tenant_id = s.tenant_id AND u.id = s.replaced_id
             JOIN persons q ON q.tenant_id = u.tenant_id AND q.id = u.person_id
             WHERE s.class_subject_id = x.class_subject_id
         ) rempl ON true
         JOIN class_subjects cs ON cs.tenant_id = x.tenant_id AND cs.id = x.class_subject_id
         JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects su ON su.tenant_id = o.tenant_id AND su.id = o.subject_id
         JOIN teachers t
           ON t.tenant_id = x.tenant_id AND t.id = coalesce(rempl.substitute_id, x.teacher_id)
         JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         LEFT JOIN rooms r ON r.tenant_id = x.tenant_id AND r.id = x.room_id
         WHERE x.tenant_id = $1 AND x.timetable_id = $2
         ORDER BY ts.day_of_week, ts.start_time, x.id",
    )
    .bind(tenant_id)
    .bind(emploi)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    let ref_classe = dossier.ref_classe();
    json_validable(
        &entetes,
        &json!({
            "class": ref_classe,
            "slots": creneaux.iter().map(|(id, jour, debut, fin, label, sequence)| json!({
                "id": id, "day_of_week": jour, "start_time": debut, "end_time": fin,
                "label": label, "sequence": sequence,
            })).collect::<Vec<_>>(),
            "entries": cours.iter().map(|cours| {
                let nom = nom_affiche(
                    &cours.last_name, cours.middle_name.as_deref(), &cours.first_name,
                );
                json!({
                "id": cours.id,
                "slot_id": cours.slot_id,
                "day_of_week": cours.day_of_week,
                "start_time": cours.start_time,
                "end_time": cours.end_time,
                "subject": { "id": cours.subject_id, "name": cours.subject_name },
                "class": ref_classe,
                "teacher": {
                    "id": cours.teacher_id,
                    // La mention est dans le nom : les téléphones déjà installés l'affichent.
                    "display_name": if cours.replaced_id.is_some() {
                        format!("{nom} (remplacement)")
                    } else {
                        nom
                    },
                },
                "replaces": cours.replaced_id.map(|id| json!({
                    "id": id, "display_name": cours.replaced_name, "until": cours.replaced_until,
                })),
                "room": cours.room_id.zip(cours.room_name.as_ref())
                    .map_or(Value::Null, |(id, name)| json!({ "id": id, "name": name })),
            })}).collect::<Vec<_>>(),
            "status": "published",
            "published_at": publie_le,
        }),
    )
}
