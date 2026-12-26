//! Un enseignant qui reçoit un cours a-t-il déjà classe à la même heure
//! (FR-TCH-004, UX-ACA-04) ? L'emploi du temps le dit, publié ou en préparation.
//! L'affectation reste permise : c'est l'emploi du temps qui sera à revoir.

use chrono::NaiveDate;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

const JOURS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

/// Au-delà, la liste n'aide plus : le premier conflit envoie déjà à la grille.
const CITES: usize = 3;

#[derive(sqlx::FromRow)]
struct Conflit {
    classe: String,
    matiere: String,
    jour: i16,
    heure: String,
}

/// Cours que cet enseignant donne déjà, ailleurs, aux heures où `cours` est planifié.
/// Deux grilles qui ne valent pas aux mêmes dates ne se gênent pas. Pour un remplacement,
/// `periode` borne les jours à regarder, et les cours où il remplace déjà comptent aussi.
pub async fn alerte(
    op: &mut Operation<'_>,
    cours: Uuid,
    enseignant: Uuid,
    nom: &str,
    periode: Option<(NaiveDate, NaiveDate)>,
) -> Result<Option<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (debut, fin) = periode.unzip();
    let conflits: Vec<Conflit> = sqlx::query_as(
        "SELECT DISTINCT k.display_name AS classe, m.name AS matiere, sa.day_of_week AS jour,
                to_char(sa.start_time, 'FMHH24 \"h\" MI') AS heure, sa.start_time
         FROM timetable_entries e
         JOIN timetables t ON t.tenant_id = e.tenant_id AND t.id = e.timetable_id
         JOIN time_slots s ON s.tenant_id = e.tenant_id AND s.id = e.time_slot_id
         LEFT JOIN academic_periods p
           ON p.tenant_id = t.tenant_id AND p.id = t.academic_period_id
         JOIN timetable_entries a
           ON a.tenant_id = e.tenant_id AND a.class_subject_id <> e.class_subject_id
          AND (a.teacher_id = $3 OR a.class_subject_id IN (
               SELECT r.class_subject_id FROM assignment_replacements r
                WHERE r.tenant_id = $1 AND r.substitute_id = $3 AND r.status = 'active'
                  AND r.start_date <= $5 AND r.end_date >= $4))
         JOIN timetables ta
           ON ta.tenant_id = a.tenant_id AND ta.id = a.timetable_id
          AND ta.academic_year_id = t.academic_year_id AND ta.class_id <> t.class_id
         JOIN time_slots sa
           ON sa.tenant_id = a.tenant_id AND sa.id = a.time_slot_id
          AND sa.day_of_week = s.day_of_week
          AND sa.start_time < s.end_time AND s.start_time < sa.end_time
         LEFT JOIN academic_periods pa
           ON pa.tenant_id = ta.tenant_id AND pa.id = ta.academic_period_id
         JOIN classes k ON k.tenant_id = ta.tenant_id AND k.id = ta.class_id
         JOIN class_subjects cs ON cs.tenant_id = a.tenant_id AND cs.id = a.class_subject_id
         JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         WHERE e.tenant_id = $1 AND e.class_subject_id = $2
           AND t.status IN ('draft', 'published') AND ta.status IN ('draft', 'published')
           AND (p.id IS NULL OR p.status IN ('planned', 'open'))
           AND (pa.id IS NULL OR pa.status IN ('planned', 'open'))
           AND (p.id IS NULL OR pa.id IS NULL
                OR (p.start_date <= pa.end_date AND pa.start_date <= p.end_date))
           AND ($4::date IS NULL OR (
                EXISTS (SELECT 1 FROM generate_series(0, least($5::date - $4::date, 6)) AS j (rang)
                         WHERE extract(isodow FROM $4::date + j.rang) = s.day_of_week)
                AND (p.id IS NULL OR (p.start_date <= $5 AND p.end_date >= $4))
                AND (pa.id IS NULL OR (pa.start_date <= $5 AND pa.end_date >= $4))))
         ORDER BY sa.day_of_week, sa.start_time, k.display_name",
    )
    .bind(tenant_id)
    .bind(cours)
    .bind(enseignant)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut **op)
    .await?;
    if conflits.is_empty() {
        return Ok(None);
    }
    Ok(Some(json!({
        "code": "TEACHER_BUSY",
        "message": format!("{nom} a déjà cours à la même heure : {}.", citer(&conflits)),
    })))
}

/// Les premiers conflits, puis combien il en reste.
fn citer(conflits: &[Conflit]) -> String {
    let mut cites: Vec<String> = conflits
        .iter()
        .take(CITES)
        .map(|conflit| {
            let jour = usize::try_from(conflit.jour - 1)
                .ok()
                .and_then(|rang| JOURS.get(rang))
                .unwrap_or(&"");
            format!(
                "{jour} à {}, {} en {}",
                conflit.heure, conflit.matiere, conflit.classe
            )
        })
        .collect();
    match conflits.len().saturating_sub(CITES) {
        0 => {}
        1 => cites.push("et un autre".to_string()),
        reste => cites.push(format!("et {reste} autres")),
    }
    cites.join(" ; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn au_dela_de_trois_les_conflits_se_comptent() {
        let conflits: Vec<Conflit> = (1..=5)
            .map(|jour| Conflit {
                classe: "1re A".to_string(),
                matiere: "Français".to_string(),
                jour,
                heure: "8 h 00".to_string(),
            })
            .collect();
        assert_eq!(citer(&conflits[..1]), "lundi à 8 h 00, Français en 1re A");
        assert!(citer(&conflits[..3]).ends_with("mercredi à 8 h 00, Français en 1re A"));
        assert!(citer(&conflits[..4]).ends_with("Français en 1re A ; et un autre"));
        assert!(citer(&conflits).ends_with("Français en 1re A ; et 2 autres"));
    }
}
