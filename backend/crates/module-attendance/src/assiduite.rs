//! Historique et taux d'assiduité (US-10-03).
//!
//! **Taux d'assiduité** = (présents + retards) ÷ appels faits × 100, à deux
//! décimales. Un « appel fait » est un statut porté sur une feuille validée ou
//! verrouillée : une feuille encore ouverte n'entre ni dans l'historique ni
//! dans le taux. Une absence justifiée reste une absence. Sans appel fait, le
//! taux est nul (`null`), jamais 0 ni 100.
//!
//! **Une journée ne se compte qu'une fois.** Quand une classe a plusieurs sortes
//! d'appels le même jour, la plus large fait foi : la journée, sinon les
//! demi-journées, sinon les cours (`appels_comptes`, migration 0064). Les autres
//! restent dans l'historique, avec `counted: false`.
//!
//! **L'unité est dite.** `absent_lessons` et `justified_lessons` sont la part de
//! `absent` et de `justified` comptée en cours : égale au total dans une école qui
//! ne fait que l'appel des cours, nulle dans une école qui appelle la journée.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{NaiveDate, NaiveTime};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Perimetre, Resultat};
use uuid::Uuid;

use crate::regles::{TypeSeance, classe_introuvable, heure, sql_effectif};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Bilan {
    present: i64,
    absent: i64,
    justified: i64,
    late: i64,
    /// Part de `absent` et de `justified` relevée cours par cours : six cours
    /// manqués le même jour ne sont pas six journées d'absence.
    absent_lessons: i64,
    justified_lessons: i64,
}

impl Bilan {
    fn ajouter(&mut self, statut: &str, seance: &str) {
        let cours = i64::from(seance == TypeSeance::Course.code());
        match statut {
            "present" => self.present += 1,
            "absent" => {
                self.absent += 1;
                self.absent_lessons += cours;
            }
            "absent_justified" => {
                self.justified += 1;
                self.justified_lessons += cours;
            }
            "late" => self.late += 1,
            _ => {}
        }
    }

    fn cumuler(&mut self, autre: Self) {
        self.present += autre.present;
        self.absent += autre.absent;
        self.justified += autre.justified;
        self.late += autre.late;
        self.absent_lessons += autre.absent_lessons;
        self.justified_lessons += autre.justified_lessons;
    }

    fn appels(self) -> i64 {
        self.present + self.absent + self.justified + self.late
    }

    fn taux(self) -> Option<String> {
        let appels = self.appels();
        (appels > 0).then(|| {
            let taux = Decimal::from((self.present + self.late) * 100) / Decimal::from(appels);
            format!("{:.2}", taux.round_dp(2))
        })
    }

    /// `absent` exclut les absences justifiées, comptées à part.
    fn json(self) -> Value {
        json!({
            "present": self.present,
            "absent": self.absent,
            "justified": self.justified,
            "late": self.late,
            "total": self.appels(),
            "rate": self.taux(),
            "absent_lessons": self.absent_lessons,
            "justified_lessons": self.justified_lessons,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct Plage {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub status: Option<String>,
}

impl Plage {
    /// Bornes demandées ; à défaut, celles de l'année active.
    async fn bornes(&self, op: &mut Operation<'_>) -> Result<(NaiveDate, NaiveDate), ErreurApi> {
        let (debut, fin) = if let (Some(debut), Some(fin)) = (self.from, self.to) {
            (debut, fin)
        } else {
            let tenant = op.acteur.tenant_id();
            let annee: Option<(NaiveDate, NaiveDate)> = sqlx::query_as(
                "SELECT start_date, end_date FROM academic_years
                 WHERE tenant_id = $1 AND status = 'active'",
            )
            .bind(tenant)
            .fetch_optional(&mut **op)
            .await?;
            let (debut, fin) = annee.ok_or_else(|| {
                ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active.")
            })?;
            (self.from.unwrap_or(debut), self.to.unwrap_or(fin))
        };
        if debut > fin {
            return Err(ErreurApi::validation(vec![
                "to : la fin précède le début de la période.".to_string(),
            ]));
        }
        Ok((debut, fin))
    }
}

#[derive(sqlx::FromRow)]
struct Appel {
    session_id: Uuid,
    session_date: NaiveDate,
    session_type: String,
    half_day: Option<String>,
    slot_label: Option<String>,
    start_time: Option<NaiveTime>,
    subject_name: Option<String>,
    class_id: Uuid,
    class_name: String,
    status: String,
    minutes_late: Option<i32>,
    note: Option<String>,
    counted: bool,
}

/// `GET /attendance/students/{id}/history` : appels faits d'un élève.
pub async fn eleve(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(plage): Query<Plage>,
) -> Resultat {
    let tenant = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, "attendance.read").await?;
    let perimetre = op.perimetre("attendance.read").await?;
    let identite: Option<(String, String)> = sqlx::query_as(
        "SELECT s.matricule,
                concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
         FROM students s JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.tenant_id = $1 AND s.id = $2",
    )
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut *op)
    .await?;
    let introuvable = || ErreurApi::introuvable("Cet élève est introuvable.");
    let (matricule, nom) = identite.ok_or_else(introuvable)?;
    if !perimetre.couvre_eleve(&mut op, tenant, id).await? {
        return Err(introuvable());
    }
    // La remarque est destinée à l'équipe : la famille ne la reçoit pas.
    let equipe = Perimetre {
        eleves: Vec::new(),
        ..perimetre
    };
    let remarques = equipe.couvre_eleve(&mut op, tenant, id).await?;
    let (debut, fin) = plage.bornes(&mut op).await?;
    let appels: Vec<Appel> = sqlx::query_as(
        "SELECT f.id AS session_id, f.session_date, f.session_type, f.half_day,
                t.label AS slot_label, t.start_time, m.name AS subject_name, c.id AS class_id,
                c.display_name AS class_name, r.status, r.minutes_late, r.note,
                EXISTS (SELECT 1 FROM appels_comptes($1) k WHERE k.id = f.id) AS counted
         FROM enrollments e
         JOIN attendance_records r ON r.tenant_id = e.tenant_id AND r.enrollment_id = e.id
         JOIN attendance_sessions f ON f.tenant_id = r.tenant_id AND f.id = r.session_id
              AND f.status IN ('submitted', 'locked') AND f.session_date BETWEEN $3 AND $4
         JOIN classes c ON c.tenant_id = f.tenant_id AND c.id = f.class_id
         LEFT JOIN time_slots t ON t.tenant_id = f.tenant_id AND t.id = f.time_slot_id
         LEFT JOIN class_subjects cs ON cs.tenant_id = f.tenant_id AND cs.id = f.class_subject_id
         LEFT JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         LEFT JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         WHERE e.tenant_id = $1 AND e.student_id = $2
         ORDER BY f.session_date DESC, t.start_time DESC NULLS LAST, f.half_day, f.id",
    )
    .bind(tenant)
    .bind(id)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let mut bilan = Bilan::default();
    for appel in appels.iter().filter(|appel| appel.counted) {
        bilan.ajouter(&appel.status, &appel.session_type);
    }
    let lignes: Vec<Value> = appels
        .iter()
        .filter(|appel| {
            plage
                .status
                .as_ref()
                .is_none_or(|statut| *statut == appel.status)
        })
        .map(|appel| {
            json!({
                "session_id": appel.session_id,
                "date": appel.session_date,
                "session_type": appel.session_type,
                "half_day": appel.half_day,
                "slot_label": appel.slot_label,
                "start_time": appel.start_time.map(heure),
                "subject_name": appel.subject_name,
                "class": { "id": appel.class_id, "display_name": appel.class_name },
                "status": appel.status,
                "minutes_late": appel.minutes_late,
                "note": appel.note.as_ref().filter(|_| remarques),
                "counted": appel.counted,
            })
        })
        .collect();
    Ok(Json(json!({
        "student": { "id": id, "matricule": matricule, "display_name": nom },
        "from": debut,
        "to": fin,
        "summary": bilan.json(),
        "records": lignes,
    }))
    .into_response())
}

/// `GET /attendance/classes/{id}/summary` : assiduité de chaque élève d'une
/// classe sur une période.
pub async fn classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(plage): Query<Plage>,
) -> Resultat {
    let tenant = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, "attendance.read").await?;
    let perimetre = op.perimetre("attendance.read").await?;
    let nom: Option<String> =
        sqlx::query_scalar("SELECT display_name FROM classes WHERE tenant_id = $1 AND id = $2")
            .bind(tenant)
            .bind(id)
            .fetch_optional(&mut *op)
            .await?;
    let nom = nom
        .filter(|_| perimetre.couvre_classe(id))
        .ok_or_else(classe_introuvable)?;
    let (debut, fin) = plage.bornes(&mut op).await?;
    let appels_faits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM appels_comptes($1)
         WHERE class_id = $2 AND session_date BETWEEN $3 AND $4",
    )
    .bind(tenant)
    .bind(id)
    .bind(debut)
    .bind(fin)
    .fetch_one(&mut *op)
    .await?;
    /// Inscription, élève, matricule, nom, puis présents, absents, justifiés,
    /// retards et, parmi les absences, cours manqués et cours justifiés.
    type Compte = (Uuid, Uuid, String, String, i64, i64, i64, i64, i64, i64);
    let eleves: Vec<Compte> = sqlx::query_as(concat!(
        "WITH ",
        sql_effectif!(),
        ", faits AS (
             SELECT r.enrollment_id, r.status, f.session_type = 'course' AS cours
             FROM appels_comptes($1) f
             JOIN attendance_records r ON r.tenant_id = f.tenant_id AND r.session_id = f.id
             WHERE f.class_id = ANY($3) AND f.session_date BETWEEN $4 AND $2)
         SELECT e.id, s.id, s.matricule,
                concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name),
                count(x.status) FILTER (WHERE x.status = 'present'),
                count(x.status) FILTER (WHERE x.status = 'absent'),
                count(x.status) FILTER (WHERE x.status = 'absent_justified'),
                count(x.status) FILTER (WHERE x.status = 'late'),
                count(x.status) FILTER (WHERE x.status = 'absent' AND x.cours),
                count(x.status) FILTER (WHERE x.status = 'absent_justified' AND x.cours)
         FROM enrollments e
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         LEFT JOIN faits x ON x.enrollment_id = e.id
         WHERE e.tenant_id = $1
           AND e.id IN (SELECT enrollment_id FROM effectif UNION SELECT enrollment_id FROM faits)
         GROUP BY e.id, s.id, s.matricule, p.last_name, p.middle_name, p.first_name, p.search_name
         ORDER BY p.search_name, s.matricule"
    ))
    .bind(tenant)
    .bind(fin)
    .bind(vec![id])
    .bind(debut)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let mut total = Bilan::default();
    let items: Vec<Value> = eleves
        .into_iter()
        .map(
            |(
                inscription,
                eleve,
                matricule,
                nom,
                present,
                absent,
                justified,
                late,
                absent_lessons,
                justified_lessons,
            )| {
                let bilan = Bilan {
                    present,
                    absent,
                    justified,
                    late,
                    absent_lessons,
                    justified_lessons,
                };
                total.cumuler(bilan);
                json!({
                    "enrollment_id": inscription,
                    "student": { "id": eleve, "matricule": matricule, "display_name": nom },
                    "summary": bilan.json(),
                })
            },
        )
        .collect();
    Ok(Json(json!({
        "class": { "id": id, "display_name": nom },
        "from": debut,
        "to": fin,
        "session_count": appels_faits,
        "summary": total.json(),
        "items": items,
    }))
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_taux_compte_les_retards_comme_presents_et_les_justifiees_comme_absents() {
        let bilan = Bilan {
            present: 7,
            absent: 1,
            justified: 1,
            late: 1,
            ..Bilan::default()
        };
        assert_eq!(bilan.taux().as_deref(), Some("80.00"));
        let tiers = Bilan {
            present: 2,
            absent: 1,
            ..Bilan::default()
        };
        assert_eq!(tiers.taux().as_deref(), Some("66.67"));
    }

    #[test]
    fn sans_appel_fait_il_n_y_a_pas_de_taux() {
        assert_eq!(Bilan::default().taux(), None);
        assert_eq!(Bilan::default().json()["rate"], Value::Null);
    }
}
