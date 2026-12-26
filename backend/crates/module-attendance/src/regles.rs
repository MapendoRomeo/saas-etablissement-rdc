//! Règles communes à la saisie en ligne et à la synchronisation : à quelle
//! date, dans quelle classe et pour quels élèves un appel est possible.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::perimetre::{charger_au, cours_remplaces};
use socle::{ErreurApi, Operation, Perimetre};
use uuid::Uuid;

pub const NOTE_MAX: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatutPresence {
    Present,
    Absent,
    AbsentJustified,
    Late,
}

impl StatutPresence {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Absent => "absent",
            Self::AbsentJustified => "absent_justified",
            Self::Late => "late",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeSeance {
    #[default]
    Daily,
    HalfDay,
    Course,
}

impl TypeSeance {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::HalfDay => "half_day",
            Self::Course => "course",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DemiJournee {
    Morning,
    Afternoon,
}

impl DemiJournee {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Afternoon => "afternoon",
        }
    }
}

/// Identité d'une feuille : une seule par classe, date et type de séance.
#[derive(Debug, Clone, Deserialize)]
pub struct CleSeance {
    pub class_id: Uuid,
    pub date: NaiveDate,
    #[serde(default)]
    pub session_type: TypeSeance,
    pub half_day: Option<DemiJournee>,
    pub slot_id: Option<Uuid>,
}

impl CleSeance {
    pub fn verifier(&self) -> Result<(), ErreurApi> {
        let mut erreurs = Vec::new();
        match (self.session_type, self.half_day) {
            (TypeSeance::HalfDay, None) => {
                erreurs.push("half_day : indiquez le matin ou l'après-midi.".to_string());
            }
            (TypeSeance::Daily | TypeSeance::Course, Some(_)) => {
                erreurs.push("half_day : réservé à un appel par demi-journée.".to_string());
            }
            _ => {}
        }
        match (self.session_type, self.slot_id) {
            (TypeSeance::Course, None) => {
                erreurs.push("slot_id : indiquez le créneau du cours.".to_string());
            }
            (TypeSeance::Daily | TypeSeance::HalfDay, Some(_)) => {
                erreurs.push("slot_id : réservé à un appel par cours.".to_string());
            }
            _ => {}
        }
        if erreurs.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(erreurs))
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Feuille {
    pub id: Uuid,
    pub class_id: Uuid,
    pub class_name: String,
    pub session_date: NaiveDate,
    pub session_type: String,
    pub half_day: Option<String>,
    pub time_slot_id: Option<Uuid>,
    pub slot_label: Option<String>,
    pub start_time: Option<NaiveTime>,
    pub end_time: Option<NaiveTime>,
    pub class_subject_id: Option<Uuid>,
    pub subject_name: Option<String>,
    pub status: String,
    pub taken_by: Uuid,
    pub taken_at: DateTime<Utc>,
    pub submitted_at: Option<DateTime<Utc>>,
    pub locked_at: Option<DateTime<Utc>>,
    pub version: i64,
}

macro_rules! sql_feuille {
    ($suite:literal) => {
        concat!(
            "SELECT f.id, f.class_id, c.display_name AS class_name, f.session_date, f.session_type,
                    f.half_day, f.time_slot_id, t.label AS slot_label, t.start_time, t.end_time,
                    f.class_subject_id, m.name AS subject_name, f.status, f.taken_by, f.taken_at,
                    f.submitted_at, f.locked_at, f.version
             FROM attendance_sessions f
             JOIN classes c ON c.tenant_id = f.tenant_id AND c.id = f.class_id
             LEFT JOIN time_slots t ON t.tenant_id = f.tenant_id AND t.id = f.time_slot_id
             LEFT JOIN class_subjects cs
               ON cs.tenant_id = f.tenant_id AND cs.id = f.class_subject_id
             LEFT JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             LEFT JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id ",
            $suite
        )
    };
}

/// Élèves attendus dans une classe à une date : la dernière affectation
/// commencée à cette date fait foi, et l'inscription ne doit pas avoir pris
/// fin. `$1` établissement, `$2` date, `$3` classes.
macro_rules! sql_effectif {
    () => {
        "effectif AS (
             SELECT h.enrollment_id, h.class_id
             FROM enrollment_class_history h
             JOIN enrollments e ON e.tenant_id = h.tenant_id AND e.id = h.enrollment_id
             JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
             WHERE h.tenant_id = $1 AND h.class_id = ANY($3)
               AND h.start_date <= $2 AND (h.end_date IS NULL OR h.end_date >= $2)
               AND e.status <> 'draft'
               AND CASE WHEN e.exit_date IS NULL THEN e.status IN ('active', 'completed')
                        ELSE e.exit_date >= $2 END
               AND (s.status = 'active' OR s.archived_at::date >= $2)
               AND NOT EXISTS (
                   SELECT 1 FROM enrollment_class_history n
                   WHERE n.tenant_id = h.tenant_id AND n.enrollment_id = h.enrollment_id
                     AND n.start_date <= $2
                     AND (n.start_date, n.created_at, n.id) > (h.start_date, h.created_at, h.id))
         )"
    };
}
pub(crate) use sql_effectif;

pub async fn feuille(op: &mut Operation<'_>, id: Uuid) -> Result<Feuille, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    sqlx::query_as(sql_feuille!("WHERE f.tenant_id = $1 AND f.id = $2"))
        .bind(tenant)
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(feuille_introuvable)
}

/// Feuille verrouillée jusqu'à la fin de la transaction : saisie, validation et
/// verrouillage concurrents se suivent.
pub async fn feuille_reservee(op: &mut Operation<'_>, id: Uuid) -> Result<Feuille, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    sqlx::query_as(sql_feuille!(
        "WHERE f.tenant_id = $1 AND f.id = $2 FOR UPDATE OF f"
    ))
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(feuille_introuvable)
}

async fn chercher_feuille(
    op: &mut Operation<'_>,
    cle: &CleSeance,
) -> Result<Option<Feuille>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    Ok(sqlx::query_as(sql_feuille!(
        "WHERE f.tenant_id = $1 AND f.class_id = $2 AND f.session_date = $3
           AND f.session_type = $4 AND f.half_day IS NOT DISTINCT FROM $5
           AND f.time_slot_id IS NOT DISTINCT FROM $6
         FOR UPDATE OF f"
    ))
    .bind(tenant)
    .bind(cle.class_id)
    .bind(cle.date)
    .bind(cle.session_type.code())
    .bind(cle.half_day.map(DemiJournee::code))
    .bind(cle.slot_id)
    .fetch_optional(&mut **op)
    .await?)
}

pub fn feuille_introuvable() -> ErreurApi {
    ErreurApi::introuvable("Cette feuille d'appel est introuvable.")
}

pub fn classe_introuvable() -> ErreurApi {
    ErreurApi::introuvable("Cette classe est introuvable.")
}

/// Qui fait l'appel (FR-TCH-008, BR-TCH-03, FR-ATT-006). Celui d'un cours revient à
/// l'enseignant affecté à ce cours, au titulaire de la classe et aux rôles qui la
/// couvrent en entier ; un enseignant d'une autre matière le lit sans y toucher.
/// `cours` est vide quand l'emploi du temps n'en prévoyait aucun à cette heure.
fn fait_l_appel(perimetre: &Perimetre, classe: Uuid, seance: &str, cours: Option<Uuid>) -> bool {
    if seance != TypeSeance::Course.code() {
        return perimetre.couvre_classe(classe);
    }
    perimetre.complet
        || perimetre.classes.contains(&classe)
        || cours.is_some_and(|cours| perimetre.couvre_cours(cours))
}

/// Droit d'écrire l'appel d'un jour avec une permission : celui d'aujourd'hui et, pour
/// un autre jour, celui de ce jour-là (BR-TCH-04). Un remplaçant ne fait l'appel que de
/// ses dates ; la personne remplacée laisse celles où un autre tenait sa classe.
pub struct DroitDAppel {
    actuel: Perimetre,
    ce_jour: Option<Perimetre>,
    /// Ses cours que quelqu'un d'autre assure en ce moment, pour le dire au refus.
    remplaces: Vec<Uuid>,
}

impl DroitDAppel {
    pub async fn charger(
        op: &mut Operation<'_>,
        permission: &str,
        date: NaiveDate,
    ) -> Result<Self, ErreurApi> {
        let actuel = op.perimetre(permission).await?;
        let (tenant, compte) = (op.acteur.tenant_id(), op.acteur.user_id());
        let ce_jour = if actuel.complet || date == aujourd_hui(op).await? {
            None
        } else {
            Some(charger_au(op, tenant, compte, permission, Some(date)).await?)
        };
        let remplaces = if actuel.complet {
            Vec::new()
        } else {
            cours_remplaces(op, tenant, compte).await?
        };
        Ok(Self {
            actuel,
            ce_jour,
            remplaces,
        })
    }

    /// La classe est `introuvable` pour qui ne la voit pas ; qui en lit les appels sans
    /// les faire, comme un enseignant pendant qu'on le remplace, l'apprend clairement.
    pub async fn exiger_classe(
        &self,
        op: &mut Operation<'_>,
        classe: Uuid,
        introuvable: fn() -> ErreurApi,
    ) -> Result<(), ErreurApi> {
        if self.actuel.couvre_classe(classe) {
            return Ok(());
        }
        let lisible = op.perimetre("attendance.read").await?;
        Err(if lisible.couvre_classe(classe) {
            appel_d_un_autre()
        } else {
            introuvable()
        })
    }

    pub fn permet(&self, classe: Uuid, seance: &str, cours: Option<Uuid>) -> bool {
        self.exiger(classe, seance, cours).is_ok()
    }

    pub fn exiger(&self, classe: Uuid, seance: &str, cours: Option<Uuid>) -> Result<(), ErreurApi> {
        if !fait_l_appel(&self.actuel, classe, seance, cours) {
            let remplace = cours.is_some_and(|cours| self.remplaces.contains(&cours));
            return Err(if remplace {
                cours_remplace()
            } else {
                cours_non_affecte()
            });
        }
        match &self.ce_jour {
            Some(ce_jour) if !fait_l_appel(ce_jour, classe, seance, cours) => {
                Err(appel_d_un_autre())
            }
            _ => Ok(()),
        }
    }
}

/// Date du jour dans le fuseau de l'établissement.
pub async fn aujourd_hui(op: &mut Operation<'_>) -> Result<NaiveDate, ErreurApi> {
    Ok(
        sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenant_courant()")
            .fetch_one(&mut **op)
            .await?,
    )
}

fn appel_d_un_autre() -> ErreurApi {
    ErreurApi::nouvelle(
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
        "Cet appel revient à une autre personne ce jour-là : vous pouvez le lire, pas le faire.",
    )
}

fn cours_remplace() -> ErreurApi {
    ErreurApi::nouvelle(
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
        "Quelqu'un vous remplace en ce moment : vous pouvez lire cet appel, pas le faire.",
    )
}

fn cours_non_affecte() -> ErreurApi {
    ErreurApi::nouvelle(
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
        "Ce cours ne vous est pas affecté : vous pouvez lire son appel, pas le faire.",
    )
}

#[derive(Debug, sqlx::FromRow)]
pub struct Cadre {
    pub class_id: Uuid,
    pub display_name: String,
    pub class_status: String,
    pub academic_year_id: Uuid,
    pub year_status: String,
    pub year_start: NaiveDate,
    pub year_end: NaiveDate,
    /// Date du jour dans le fuseau de l'établissement.
    pub today: NaiveDate,
    /// Une période couvrant la date est clôturée.
    pub period_closed: bool,
}

impl Cadre {
    pub async fn charger(
        op: &mut Operation<'_>,
        classe: Uuid,
        date: NaiveDate,
    ) -> Result<Self, ErreurApi> {
        let tenant = op.acteur.tenant_id();
        sqlx::query_as(
            "SELECT c.id AS class_id, c.display_name, c.status AS class_status, c.academic_year_id,
                    y.status AS year_status, y.start_date AS year_start, y.end_date AS year_end,
                    (now() AT TIME ZONE t.timezone)::date AS today,
                    EXISTS (SELECT 1 FROM academic_periods p
                             WHERE p.tenant_id = c.tenant_id
                               AND p.academic_year_id = c.academic_year_id
                               AND $3 BETWEEN p.start_date AND p.end_date
                               AND p.status IN ('closed', 'locked')) AS period_closed
             FROM classes c
             JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
             CROSS JOIN tenant_courant() t
             WHERE c.tenant_id = $1 AND c.id = $2",
        )
        .bind(tenant)
        .bind(classe)
        .bind(date)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(classe_introuvable)
    }

    /// Une date future, hors année ou d'une période close n'accepte pas
    /// d'écriture. Après la clôture de la période, seule la gestion de l'année
    /// scolaire, pour cette classe, permet encore de corriger (US-10-02).
    pub async fn verifier_ecriture(
        &self,
        op: &mut Operation<'_>,
        date: NaiveDate,
    ) -> Result<(), ErreurApi> {
        let refus = |code: &'static str, message: &'static str| {
            Err(ErreurApi::regle(code, message).avec_details(vec![format!("date : {message}")]))
        };
        if date > self.today {
            return refus(
                "ATTENDANCE_DATE_FUTURE",
                "L'appel ne peut pas être fait pour une date future.",
            );
        }
        if self.year_status != "active" {
            return refus(
                "ACADEMIC_YEAR_NOT_ACTIVE",
                "L'année scolaire de cette classe n'est pas active : ses présences ne changent plus.",
            );
        }
        if date < self.year_start || date > self.year_end {
            return refus(
                "ATTENDANCE_DATE_OUT_OF_YEAR",
                "Cette date est en dehors de l'année scolaire.",
            );
        }
        if self.class_status == "archived" {
            return refus(
                "CLASS_ARCHIVED",
                "Cette classe est archivée : ses présences ne changent plus.",
            );
        }
        if self.period_closed
            && !op
                .perimetre("academic.year.manage")
                .await?
                .couvre_classe(self.class_id)
        {
            return refus(
                "ATTENDANCE_PERIOD_CLOSED",
                "La période est clôturée : seule la direction peut encore corriger ses présences.",
            );
        }
        Ok(())
    }
}

/// Retrouve la feuille ou la crée ; `true` si elle vient d'être créée. Deux
/// créations simultanées aboutissent à la même feuille. `droit` est celui
/// d'`attendance.create` ce jour-là : la feuille d'un collègue ne s'ouvre pas.
pub async fn trouver_ou_creer(
    op: &mut Operation<'_>,
    cle: &CleSeance,
    droit: &DroitDAppel,
) -> Result<(Feuille, bool), ErreurApi> {
    let seance = cle.session_type.code();
    if let Some(feuille) = chercher_feuille(op, cle).await? {
        droit.exiger(cle.class_id, seance, feuille.class_subject_id)?;
        return Ok((feuille, false));
    }
    let cadre = Cadre::charger(op, cle.class_id, cle.date).await?;
    cadre.verifier_ecriture(op, cle.date).await?;
    let cours = match cle.slot_id {
        Some(creneau) => cours_du_creneau(op, cle, creneau).await?,
        None => None,
    };
    droit.exiger(cle.class_id, seance, cours)?;
    if let Some(feuille) = feuille_avant_decalage(op, cle, cours).await? {
        return Ok((feuille, false));
    }
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let creee: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO attendance_sessions
             (id, tenant_id, academic_year_id, class_id, session_date, session_type, half_day,
              time_slot_id, class_subject_id, taken_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT ON CONSTRAINT attendance_sessions_unique DO NOTHING
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(tenant)
    .bind(cadre.academic_year_id)
    .bind(cle.class_id)
    .bind(cle.date)
    .bind(cle.session_type.code())
    .bind(cle.half_day.map(DemiJournee::code))
    .bind(cle.slot_id)
    .bind(cours)
    .bind(auteur)
    .fetch_optional(&mut **op)
    .await?;
    let feuille = chercher_feuille(op, cle)
        .await?
        .ok_or_else(feuille_introuvable)?;
    if let Some(id) = creee {
        op.auditer(
            "attendance.session_opened",
            "attendance_session",
            Some(id),
            None,
            Some(&json!({
                "class_id": cle.class_id, "class": cadre.display_name, "date": cle.date,
                "session_type": cle.session_type.code(),
                "half_day": cle.half_day.map(DemiJournee::code), "slot_id": cle.slot_id,
            })),
        )
        .await?;
    }
    Ok((feuille, creee.is_some()))
}

/// Feuille du même cours, ouverte avant que l'école ne décale ses heures : un
/// téléphone resté hors ligne n'en ouvre pas une seconde, qui compterait double.
async fn feuille_avant_decalage(
    op: &mut Operation<'_>,
    cle: &CleSeance,
    cours: Option<Uuid>,
) -> Result<Option<Feuille>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    Ok(sqlx::query_as(sql_feuille!(
        "JOIN time_slots n ON n.tenant_id = f.tenant_id AND n.id = $5
              AND n.start_time < t.end_time AND t.start_time < n.end_time
         WHERE f.tenant_id = $1 AND f.class_id = $2 AND f.session_date = $3
           AND f.class_subject_id = $4
         ORDER BY f.taken_at LIMIT 1 FOR UPDATE OF f"
    ))
    .bind(tenant)
    .bind(cle.class_id)
    .bind(cle.date)
    .bind(cours)
    .bind(cle.slot_id)
    .fetch_optional(&mut **op)
    .await?)
}

/// Cours planifié sur le créneau dans l'emploi du temps publié, s'il existe.
async fn cours_du_creneau(
    op: &mut Operation<'_>,
    cle: &CleSeance,
    creneau: Uuid,
) -> Result<Option<Uuid>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let creneau_vu: Option<(bool, bool)> = sqlx::query_as(
        "SELECT active, day_of_week = extract(isodow FROM $3::date) FROM time_slots
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(creneau)
    .bind(cle.date)
    .fetch_optional(&mut **op)
    .await?;
    match creneau_vu {
        None => return Err(ErreurApi::introuvable("Ce créneau est introuvable.")),
        Some((false, _)) => {
            return Err(ErreurApi::introuvable(
                "L'horaire de l'école a changé : relisez les cours du jour.",
            ));
        }
        Some((true, false)) => {
            return Err(ErreurApi::validation(vec![
                "slot_id : ce créneau n'a pas lieu ce jour-là.".to_string(),
            ]));
        }
        Some((true, true)) => {}
    }
    Ok(sqlx::query_scalar(
        "SELECT x.class_subject_id
         FROM timetables t
         JOIN timetable_entries x ON x.tenant_id = t.tenant_id AND x.timetable_id = t.id
         WHERE t.tenant_id = $1 AND t.class_id = $2
           AND t.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $4))
           AND x.time_slot_id = $3",
    )
    .bind(tenant)
    .bind(cle.class_id)
    .bind(creneau)
    .bind(cle.date)
    .fetch_optional(&mut **op)
    .await?)
}

/// Parmi `inscriptions`, celles attendues dans la classe à cette date.
pub async fn inscriptions_attendues(
    op: &mut Operation<'_>,
    classe: Uuid,
    date: NaiveDate,
    inscriptions: &[Uuid],
) -> Result<BTreeSet<Uuid>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let attendues: Vec<Uuid> = sqlx::query_scalar(concat!(
        "WITH ",
        sql_effectif!(),
        " SELECT enrollment_id FROM effectif WHERE enrollment_id = ANY($4)"
    ))
    .bind(tenant)
    .bind(date)
    .bind(vec![classe])
    .bind(inscriptions)
    .fetch_all(&mut **op)
    .await?;
    Ok(attendues.into_iter().collect())
}

/// Auteurs d'écritures, par compte : `{user_id, label}`.
pub async fn auteurs(
    op: &mut Operation<'_>,
    comptes: BTreeSet<Uuid>,
) -> Result<BTreeMap<Uuid, Value>, ErreurApi> {
    if comptes.is_empty() {
        return Ok(BTreeMap::new());
    }
    let lignes: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT user_id, label FROM libelles_comptes($1)")
            .bind(comptes.into_iter().collect::<Vec<_>>())
            .fetch_all(&mut **op)
            .await?;
    Ok(lignes
        .into_iter()
        .map(|(id, label)| (id, json!({ "user_id": id, "label": label })))
        .collect())
}

/// « 07:30 ».
pub fn heure(heure: NaiveTime) -> String {
    heure.format("%H:%M").to_string()
}

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// « 5 octobre 2026 ».
pub fn date_longue(date: NaiveDate) -> String {
    use chrono::Datelike;
    let jour = match date.day() {
        1 => "1er".to_string(),
        autre => autre.to_string(),
    };
    format!("{jour} {} {}", MOIS[date.month0() as usize], date.year())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cle(session_type: TypeSeance, half_day: Option<DemiJournee>, slot: bool) -> CleSeance {
        CleSeance {
            class_id: Uuid::nil(),
            date: NaiveDate::from_ymd_opt(2026, 10, 5).expect("date"),
            session_type,
            half_day,
            slot_id: slot.then(Uuid::nil),
        }
    }

    #[test]
    fn chaque_type_de_seance_porte_exactement_ses_precisions() {
        assert!(cle(TypeSeance::Daily, None, false).verifier().is_ok());
        assert!(
            cle(TypeSeance::HalfDay, Some(DemiJournee::Morning), false)
                .verifier()
                .is_ok()
        );
        assert!(cle(TypeSeance::Course, None, true).verifier().is_ok());
        for invalide in [
            cle(TypeSeance::Daily, Some(DemiJournee::Morning), false),
            cle(TypeSeance::Daily, None, true),
            cle(TypeSeance::HalfDay, None, false),
            cle(TypeSeance::Course, None, false),
        ] {
            assert_eq!(
                invalide.verifier().expect_err("séance incohérente").code(),
                "VALIDATION_ERROR"
            );
        }
    }

    #[test]
    fn une_date_se_lit_en_francais() {
        let date = |jour| NaiveDate::from_ymd_opt(2026, 10, jour).expect("date");
        assert_eq!(date_longue(date(5)), "5 octobre 2026");
        assert_eq!(date_longue(date(1)), "1er octobre 2026");
    }
}
