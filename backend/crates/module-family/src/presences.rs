//! `GET /family/children/{id}/attendance` : même forme que l'historique de
//! l'école, limité aux appels validés (US-21-09).
//!
//! Deux différences assumées avec la vue de l'école :
//! - `records` ne contient que les absences et les retards ; les présences,
//!   des centaines par an, ne figurent que dans `summary` ;
//! - `note` vaut toujours `null` : cette remarque libre, saisie pendant
//!   l'appel, est interne à l'école et peut toucher à la santé.
//!
//! Une journée ne se compte qu'une fois dans `summary` (`appels_comptes`) : un
//! cours manqué un jour où l'appel de la journée a été fait garde sa ligne, avec
//! `counted: false`. `absent_lessons` et `justified_lessons` disent l'unité : la
//! part des absences qui sont des cours manqués, non des journées.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Resultat};

use crate::acces;
use crate::reponse::json_validable;

/// Statuts des appels comptés ; `*_lessons` : la part relevée cours par cours.
#[derive(sqlx::FromRow)]
struct Totaux {
    total: i64,
    present: i64,
    absent: i64,
    justified: i64,
    late: i64,
    absent_lessons: i64,
    justified_lessons: i64,
}

#[derive(sqlx::FromRow)]
struct Evenement {
    session_date: NaiveDate,
    session_type: String,
    half_day: Option<String>,
    slot_label: Option<String>,
    start_time: Option<String>,
    subject_name: Option<String>,
    status: String,
    minutes_late: Option<i32>,
    counted: bool,
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(eleve): Path<String>,
    Query(filtres): Query<HashMap<String, String>>,
    entetes: HeaderMap,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let dossier = acces::exiger(&mut op, &eleve).await?;
    let (debut, fin) = bornes(&filtres)?;
    // Sans borne demandée : l'année scolaire de l'élève.
    let (debut, fin) = if debut.is_none() && fin.is_none() {
        (dossier.annee_debut, dossier.annee_fin)
    } else {
        (debut, fin)
    };

    let totaux: Totaux = sqlx::query_as(
        "SELECT count(*) AS total,
                count(*) FILTER (WHERE r.status = 'present') AS present,
                count(*) FILTER (WHERE r.status = 'absent') AS absent,
                count(*) FILTER (WHERE r.status = 'absent_justified') AS justified,
                count(*) FILTER (WHERE r.status = 'late') AS late,
                count(*) FILTER (WHERE r.status = 'absent' AND a.session_type = 'course')
                    AS absent_lessons,
                count(*) FILTER (WHERE r.status = 'absent_justified'
                                   AND a.session_type = 'course') AS justified_lessons
         FROM enrollments e
         JOIN attendance_records r ON r.tenant_id = e.tenant_id AND r.enrollment_id = e.id
         JOIN appels_comptes($1) a ON a.tenant_id = r.tenant_id AND a.id = r.session_id
         WHERE e.tenant_id = $1 AND e.student_id = $2
           AND ($3::date IS NULL OR a.session_date >= $3)
           AND ($4::date IS NULL OR a.session_date <= $4)",
    )
    .bind(acteur.tenant_id())
    .bind(dossier.eleve)
    .bind(debut)
    .bind(fin)
    .fetch_one(&mut *op)
    .await?;

    let evenements: Vec<Evenement> = sqlx::query_as(
        "SELECT a.session_date, a.session_type, a.half_day, ts.label AS slot_label,
                to_char(ts.start_time, 'HH24:MI') AS start_time, su.name AS subject_name,
                r.status, r.minutes_late,
                EXISTS (SELECT 1 FROM appels_comptes($1) k WHERE k.id = a.id) AS counted
         FROM enrollments e
         JOIN attendance_records r
           ON r.tenant_id = e.tenant_id AND r.enrollment_id = e.id AND r.status <> 'present'
         JOIN attendance_sessions a
           ON a.tenant_id = r.tenant_id AND a.id = r.session_id
          AND a.status IN ('submitted', 'locked')
         LEFT JOIN time_slots ts ON ts.tenant_id = a.tenant_id AND ts.id = a.time_slot_id
         LEFT JOIN class_subjects cs
           ON cs.tenant_id = a.tenant_id AND cs.id = a.class_subject_id
         LEFT JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         LEFT JOIN subjects su ON su.tenant_id = o.tenant_id AND su.id = o.subject_id
         WHERE e.tenant_id = $1 AND e.student_id = $2
           AND ($3::date IS NULL OR a.session_date >= $3)
           AND ($4::date IS NULL OR a.session_date <= $4)
         ORDER BY a.session_date DESC, a.half_day DESC NULLS LAST, ts.start_time DESC, a.id",
    )
    .bind(acteur.tenant_id())
    .bind(dossier.eleve)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    json_validable(
        &entetes,
        &json!({
            "from": debut,
            "to": fin,
            "summary": {
                "present": totaux.present,
                "absent": totaux.absent,
                "justified": totaux.justified,
                "late": totaux.late,
                "total": totaux.total,
                "rate": taux(totaux.present + totaux.late, totaux.total),
                "absent_lessons": totaux.absent_lessons,
                "justified_lessons": totaux.justified_lessons,
            },
            "records": evenements.iter().map(|evenement| json!({
                "date": evenement.session_date,
                "session_type": evenement.session_type,
                "half_day": evenement.half_day,
                "slot_label": evenement.slot_label,
                "start_time": evenement.start_time,
                "subject_name": evenement.subject_name,
                "status": evenement.status,
                "minutes_late": evenement.minutes_late,
                "note": Value::Null,
                "counted": evenement.counted,
            })).collect::<Vec<_>>(),
        }),
    )
}

/// Pourcentage d'appels où l'élève était là, retards compris, comme dans la
/// vue de l'école ; `None` sans appel.
fn taux(la: i64, total: i64) -> Option<String> {
    (total > 0).then(|| {
        let taux = Decimal::from(la * 100) / Decimal::from(total);
        format!("{:.2}", taux.round_dp(2))
    })
}

fn bornes(
    filtres: &HashMap<String, String>,
) -> Result<(Option<NaiveDate>, Option<NaiveDate>), ErreurApi> {
    let mut erreurs = Vec::new();
    let mut lire = |champ: &str| {
        let texte = filtres.get(champ).filter(|texte| !texte.is_empty())?;
        let date = NaiveDate::parse_from_str(texte, "%Y-%m-%d").ok();
        if date.is_none() {
            erreurs.push(format!("{champ} : date attendue au format AAAA-MM-JJ."));
        }
        date
    };
    let (debut, fin) = (lire("from"), lire("to"));
    if let (Some(debut), Some(fin)) = (debut, fin)
        && debut > fin
    {
        erreurs.push("to : la date de fin doit suivre la date de début.".into());
    }
    if erreurs.is_empty() {
        Ok((debut, fin))
    } else {
        Err(ErreurApi::validation(erreurs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_taux_compte_les_retards_comme_presents_et_reste_absent_sans_appel() {
        assert_eq!(taux(27, 28).as_deref(), Some("96.43"));
        assert_eq!(taux(4, 4).as_deref(), Some("100.00"));
        assert_eq!(taux(0, 0), None);
    }

    #[test]
    fn les_bornes_invalides_sont_toutes_signalees() {
        let filtres = |de: &str, a: &str| {
            HashMap::from([
                ("from".to_string(), de.into()),
                ("to".to_string(), a.into()),
            ])
        };
        assert!(bornes(&filtres("2026-09-07", "2026-10-07")).is_ok());
        assert!(bornes(&filtres("", "")).is_ok());
        assert!(bornes(&filtres("07/09/2026", "demain")).is_err());
        assert!(bornes(&filtres("2026-10-07", "2026-09-07")).is_err());
    }
}
