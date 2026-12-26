//! Charge d'un enseignant (US-08-06) : ses cours et classes de l'année, la
//! somme de leurs heures comparée à son contrat et à l'emploi du temps, cours par
//! cours (FR-TCH-006), ses remplacements, et les conflits à régler.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{NaiveDate, NaiveTime};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::affectations::{Portee, niveau_adapte};
use crate::annees::{self, Annee};
use crate::commun::{Filtres, Identifiant, Personne, aujourd_hui};
use crate::enseignants::LECTURE;
use crate::remplacements::{self, Critere};

#[derive(Debug, Deserialize)]
pub struct AnneeVoulue {
    year_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct Enseignant {
    id: Uuid,
    code: String,
    teacher_type: String,
    status: String,
    #[sqlx(flatten)]
    personne: Personne,
    employee_id: Option<Uuid>,
    contract_hours: Option<Decimal>,
    has_contract: bool,
}

#[derive(sqlx::FromRow)]
struct Cours {
    assignment_id: Uuid,
    class_id: Uuid,
    class_name: String,
    level_code: String,
    class_subject_id: Uuid,
    subject_id: Uuid,
    subject_name: String,
    weekly_hours: Option<Decimal>,
    /// Heures propres à cette personne ; nul : celles du cours.
    own_hours: Option<Decimal>,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    version: i64,
    status: String,
    scheduled_slots: i64,
    /// Heures de cours à l'emploi du temps ; nul si la classe n'en a pas.
    planned_hours: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct Titulariat {
    assignment_id: Uuid,
    class_id: Uuid,
    class_name: String,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    version: i64,
    status: String,
}

#[derive(sqlx::FromRow)]
struct Chevauchement {
    day_of_week: i16,
    start_time: NaiveTime,
    end_time: NaiveTime,
    class_a: String,
    class_b: String,
}

/// Compare les heures confiées à celles du contrat.
fn bilan(confiees: Decimal, contrat: Option<Decimal>) -> &'static str {
    match contrat {
        None => "unknown",
        Some(heures) if confiees > heures => "over",
        Some(heures) if confiees < heures => "under",
        Some(_) => "balanced",
    }
}

async fn charge(
    op: &mut Operation<'_>,
    id: Uuid,
    annee: &Annee,
    portee: Option<&Portee>,
) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let aujourd_hui = aujourd_hui(op).await?;
    let jour = annee.date_par_defaut(aujourd_hui);
    let enseignant: Enseignant = sqlx::query_as(
        "SELECT t.id, t.code, t.teacher_type, t.status, t.employee_id,
                p.id AS person_id, p.last_name, p.middle_name, p.first_name,
                c.weekly_hours AS contract_hours, c.id IS NOT NULL AS has_contract
         FROM teachers t
         JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         LEFT JOIN LATERAL (
             SELECT k.id, k.weekly_hours FROM contracts k
             WHERE k.tenant_id = t.tenant_id AND k.employee_id = t.employee_id
               AND k.status = 'active' AND daterange(k.start_date, k.end_date, '[]') @> $3::date
             LIMIT 1
         ) c ON true
         WHERE t.tenant_id = $1 AND t.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(jour)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Enseignant introuvable."))?;
    let cours: Vec<Cours> = sqlx::query_as(
        "SELECT a.id AS assignment_id, c.id AS class_id, c.display_name AS class_name,
                l.level_code, k.id AS class_subject_id, s.id AS subject_id,
                s.name AS subject_name, a.start_date, a.end_date, a.version,
                CASE WHEN a.status = 'planned' AND a.start_date <= $4 THEN 'active'
                     ELSE a.status END AS status,
                a.weekly_hours AS own_hours,
                coalesce(a.weekly_hours, k.weekly_hours_override, o.weekly_hours) AS weekly_hours,
                -- Une séance vaut une heure de cours, une double en vaut deux : la règle
                -- de `module-timetable`, sinon les deux écrans ne diraient pas pareil.
                (SELECT coalesce(sum(greatest(1, floor((extract(epoch FROM ts.end_time
                                    - ts.start_time) / 60 + 30) / 60)))
                            FILTER (WHERE ts.id IS NOT NULL), 0)::bigint
                   FROM emplois_en_vigueur($1, $4) v
                   JOIN timetables tt ON tt.tenant_id = $1 AND tt.id = v.timetable_id
                   LEFT JOIN timetable_entries te
                     ON te.tenant_id = $1 AND te.timetable_id = tt.id AND te.class_subject_id = k.id
                   LEFT JOIN time_slots ts ON ts.tenant_id = $1 AND ts.id = te.time_slot_id
                  WHERE tt.class_id = c.id
                 HAVING count(tt.id) > 0) AS planned_hours,
                (SELECT count(*) FROM timetable_entries te
                  WHERE te.tenant_id = a.tenant_id AND te.class_subject_id = k.id
                    AND te.teacher_id = a.teacher_id
                    AND te.timetable_id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $4)))
                    AS scheduled_slots
         FROM teaching_assignments a
         JOIN class_subjects k ON k.tenant_id = a.tenant_id AND k.id = a.class_subject_id
         JOIN classes c ON c.tenant_id = k.tenant_id AND c.id = k.class_id
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         JOIN subject_offerings o ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
         JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
         WHERE a.tenant_id = $1 AND a.teacher_id = $2 AND a.academic_year_id = $3
           AND (a.status = 'suspended' OR (a.status = 'planned' AND a.start_date > $4)
                OR a.id IN (SELECT v.id FROM cours_affectes($1, $4) v WHERE v.teacher_id = $2))
         ORDER BY c.display_name, s.name",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(annee.id)
    .bind(jour)
    .fetch_all(&mut **op)
    .await?;
    let titulariats: Vec<Titulariat> = sqlx::query_as(
        "SELECT h.id AS assignment_id, c.id AS class_id, c.display_name AS class_name,
                h.start_date, h.end_date, h.version,
                CASE WHEN h.start_date > $4 THEN h.status ELSE 'active' END AS status
         FROM homeroom_assignments h
         JOIN classes c ON c.tenant_id = h.tenant_id AND c.id = h.class_id
         WHERE h.tenant_id = $1 AND h.teacher_id = $2 AND h.academic_year_id = $3
           AND ((h.status = 'planned' AND h.start_date > $4)
                OR h.id IN (SELECT v.id FROM classes_affectees($1, $4) v WHERE v.teacher_id = $2))
         ORDER BY c.display_name",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(annee.id)
    .bind(jour)
    .fetch_all(&mut **op)
    .await?;
    let critere = Critere {
        annee: Some(annee.id),
        enseignant: Some(id),
        ..Critere::default()
    };
    let remplacements = remplacements::ouverts(op, critere, aujourd_hui).await?;
    let chevauchements: Vec<Chevauchement> = sqlx::query_as(
        "WITH places AS (
             SELECT te.id, ts.day_of_week, ts.start_time, ts.end_time, c.display_name
             FROM timetable_entries te
             JOIN timetables tt ON tt.tenant_id = te.tenant_id AND tt.id = te.timetable_id
             JOIN time_slots ts ON ts.tenant_id = te.tenant_id AND ts.id = te.time_slot_id
             JOIN classes c ON c.tenant_id = tt.tenant_id AND c.id = tt.class_id
             WHERE te.tenant_id = $1 AND te.teacher_id = $2 AND tt.academic_year_id = $3
               AND tt.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $4))
         )
         SELECT a.day_of_week, greatest(a.start_time, b.start_time) AS start_time,
                least(a.end_time, b.end_time) AS end_time,
                a.display_name AS class_a, b.display_name AS class_b
         FROM places a
         JOIN places b ON a.id < b.id AND a.day_of_week = b.day_of_week
          AND a.start_time < b.end_time AND b.start_time < a.end_time
         ORDER BY a.day_of_week, 2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(annee.id)
    .bind(jour)
    .fetch_all(&mut **op)
    .await?;

    let actifs = || cours.iter().filter(|cours| cours.status == "active");
    let confiees: Decimal = actifs().filter_map(|cours| cours.weekly_hours).sum();
    // Un total n'a de sens que sur les classes dont l'emploi du temps existe.
    let planifiees: Option<i64> = actifs()
        .filter_map(|cours| cours.planned_hours)
        .reduce(|total, heures| total + heures);
    let attendues: Decimal = actifs()
        .filter(|cours| cours.planned_hours.is_some())
        .filter_map(|cours| cours.weekly_hours)
        .sum();
    let sans_heures = actifs()
        .filter(|cours| cours.weekly_hours.is_none())
        .count();
    let mut alertes: Vec<Value> = chevauchements
        .iter()
        .map(|conflit| {
            json!({
                "code": "TIMETABLE_OVERLAP",
                "message": format!(
                    "Deux classes à la même heure : {} et {}.", conflit.class_a, conflit.class_b
                ),
                "day_of_week": conflit.day_of_week,
                "start_time": conflit.start_time.format("%H:%M").to_string(),
                "end_time": conflit.end_time.format("%H:%M").to_string(),
            })
        })
        .collect();
    if let Some(heures) = enseignant.contract_hours
        && confiees > heures
    {
        alertes.push(json!({
            "code": "OVERLOAD",
            "message": format!(
                "{} h confiées pour {} h au contrat.", confiees.normalize(), heures.normalize()
            ),
        }));
    }
    let visible = |classe: Uuid| portee.is_none_or(|portee| portee.voit(classe));
    for cours in actifs().filter(|cours| {
        visible(cours.class_id) && !niveau_adapte(&enseignant.teacher_type, &cours.level_code)
    }) {
        alertes.push(json!({
            "code": "LEVEL_MISMATCH",
            "message": format!(
                "{}, {} : ce niveau n'est pas déclaré dans son profil.",
                cours.class_name, cours.subject_name
            ),
        }));
    }
    if sans_heures > 0 {
        alertes.push(json!({
            "code": "HOURS_UNKNOWN",
            "message": if sans_heures == 1 {
                "Un cours n'a pas de volume horaire : le total est incomplet.".to_string()
            } else {
                format!("{sans_heures} cours n'ont pas de volume horaire : le total est incomplet.")
            },
        }));
    }
    let masques = cours
        .iter()
        .filter(|cours| !visible(cours.class_id))
        .count();

    Ok(json!({
        "teacher": {
            "id": enseignant.id,
            "display_name": enseignant.personne.affiche(),
            "code": enseignant.code,
            "teacher_type": enseignant.teacher_type,
            "status": enseignant.status,
            "employee_id": enseignant.employee_id,
        },
        "year": annee.en_json(),
        "assigned_hours": confiees,
        "contract_hours": enseignant.contract_hours,
        "has_contract": enseignant.has_contract,
        "difference_hours": enseignant.contract_hours.map(|heures| confiees - heures),
        "balance": bilan(confiees, enseignant.contract_hours),
        // Heures à l'emploi du temps, et celles qu'on y attend pour les mêmes cours.
        "planned_hours": planifiees.map(Decimal::from),
        "planned_expected_hours": planifiees.map(|_| attendues),
        "scheduled_slots": actifs().map(|cours| cours.scheduled_slots).sum::<i64>(),
        "courses": cours.iter().filter(|cours| visible(cours.class_id)).map(|cours| json!({
            "assignment_id": cours.assignment_id,
            "class": { "id": cours.class_id, "display_name": cours.class_name },
            "class_subject_id": cours.class_subject_id,
            "subject": { "id": cours.subject_id, "name": cours.subject_name },
            "weekly_hours": cours.weekly_hours,
            "own_weekly_hours": cours.own_hours,
            "planned_hours": cours.planned_hours.map(Decimal::from),
            "scheduled_slots": cours.scheduled_slots,
            "start_date": cours.start_date,
            "end_date": cours.end_date,
            "status": cours.status,
            "version": cours.version,
        })).collect::<Vec<_>>(),
        "homerooms": titulariats.iter().filter(|classe| visible(classe.class_id)).map(|classe| json!({
            "assignment_id": classe.assignment_id,
            "class": { "id": classe.class_id, "display_name": classe.class_name },
            "start_date": classe.start_date,
            "end_date": classe.end_date,
            "status": classe.status,
            "version": classe.version,
        })).collect::<Vec<_>>(),
        // Il remplace, ou on le remplace : en cours et à venir, du plus proche au plus lointain.
        "replacements": remplacements
            .iter()
            .rev()
            .filter(|ligne| visible(ligne.class_id))
            .map(|ligne| {
                let mut valeur = ligne.en_json(aujourd_hui);
                valeur["role"] = json!(if ligne.substitute_id == id {
                    "substitute"
                } else {
                    "replaced"
                });
                valeur
            })
            .collect::<Vec<_>>(),
        "hidden_courses": masques,
        "alerts": alertes,
    }))
}

/// `GET /staff/teachers/{id}/workload`. Un lecteur borné à certaines classes
/// voit le total, mais seulement le détail de ses classes.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(voulue): Filtres<AnneeVoulue>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &LECTURE).await?;
    let annee = annees::charger(&mut op, voulue.year_id).await?;
    let portee = Portee::charger(&mut op).await?;
    let corps = charge(&mut op, id, &annee, Some(&portee)).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// `GET /staff/me/workload` : l'enseignant connecté consulte sa propre charge,
/// sans permission particulière.
pub async fn lire_la_mienne(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(voulue): Filtres<AnneeVoulue>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let enseignant: Uuid = sqlx::query_scalar(
        "SELECT t.id FROM persons p
         JOIN teachers t ON t.tenant_id = p.tenant_id AND t.person_id = p.id
         WHERE p.tenant_id = $1 AND p.user_id = $2 AND t.status = 'active'",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Vous n'avez pas de profil enseignant."))?;
    let annee = annees::charger(&mut op, voulue.year_id).await?;
    let corps = charge(&mut op, enseignant, &annee, None).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_bilan_compare_les_heures_confiees_au_contrat() {
        let heures = |texte: &str| texte.parse::<Decimal>().expect("heures");
        assert_eq!(bilan(heures("8"), None), "unknown");
        assert_eq!(bilan(heures("8"), Some(heures("20"))), "under");
        assert_eq!(bilan(heures("20.0"), Some(heures("20"))), "balanced");
        assert_eq!(bilan(heures("22.5"), Some(heures("20"))), "over");
    }
}
