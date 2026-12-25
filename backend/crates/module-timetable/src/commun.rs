//! Références, périmètre et chargement des cours planifiés, partagés par les
//! écrans de lecture, d'édition et de publication.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use socle::{ErreurApi, Operation};

pub const LECTURE: &str = "timetable.read";
pub const ELABORATION: &str = "timetable.manage";
pub const PUBLICATION: &str = "timetable.publish";
/// Salles et créneaux.
pub const CADRE: &str = "academic.timetable_slot.manage";

const JOURS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

/// Nom du jour ISO (1 = lundi).
pub fn nom_jour(jour: i16) -> &'static str {
    usize::try_from(jour - 1)
        .ok()
        .and_then(|rang| JOURS.get(rang).copied())
        .unwrap_or("jour inconnu")
}

pub fn heure(valeur: NaiveTime) -> String {
    valeur.format("%H:%M").to_string()
}

/// Lit une heure `HH:MM`.
pub fn lire_heure(texte: &str) -> Option<NaiveTime> {
    let texte = texte.trim();
    (texte.len() == 5)
        .then(|| NaiveTime::parse_from_str(texte, "%H:%M").ok())
        .flatten()
}

/// Heures de cours d'une séance. Les programmes comptent en heures de cours
/// (45, 50 ou 60 minutes selon l'école) : une séance vaut une heure, une séance
/// double (90 minutes et plus) en vaut deux.
pub fn heures_de_cours(debut: NaiveTime, fin: NaiveTime) -> i64 {
    (((fin - debut).num_minutes() + 30) / 60).max(1)
}

pub fn reference(id: Uuid, nom: &str) -> Value {
    json!({ "id": id, "display_name": nom })
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Annee {
    pub id: Uuid,
    pub name: String,
    pub status: String,
}

/// Année demandée, à défaut l'année active.
pub async fn annee(op: &mut Operation<'_>, demandee: Option<Uuid>) -> Result<Annee, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annee: Option<Annee> = sqlx::query_as(
        "SELECT id, name, status FROM academic_years
         WHERE tenant_id = $1 AND (id = $2::uuid OR ($2::uuid IS NULL AND status = 'active'))",
    )
    .bind(tenant_id)
    .bind(demandee)
    .fetch_optional(&mut **op)
    .await?;
    match (annee, demandee) {
        (Some(annee), _) => Ok(annee),
        (None, Some(_)) => Err(ErreurApi::introuvable("Année scolaire introuvable.")),
        (None, None) => Err(ErreurApi::conflit(
            "NO_ACTIVE_YEAR",
            "Aucune année scolaire n'est active. Activez une année avant de continuer.",
        )),
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Classe {
    pub id: Uuid,
    pub display_name: String,
    pub status: String,
    pub academic_year_id: Uuid,
    pub year_name: String,
    pub year_status: String,
    pub education_level_id: Uuid,
}

impl Classe {
    pub fn reference(&self) -> Value {
        reference(self.id, &self.display_name)
    }
}

pub fn classe_introuvable() -> ErreurApi {
    ErreurApi::introuvable("Classe introuvable.")
}

async fn charger_classe(op: &mut Operation<'_>, id: Uuid) -> Result<Classe, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(
        "SELECT c.id, c.display_name, c.status, c.academic_year_id, a.name AS year_name,
                a.status AS year_status, y.education_level_id
         FROM classes c
         JOIN academic_years a ON a.tenant_id = c.tenant_id AND a.id = c.academic_year_id
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         WHERE c.tenant_id = $1 AND c.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(classe_introuvable)
}

/// Classe dont l'acteur peut consulter l'emploi du temps publié : tout
/// l'établissement, ses classes, ou celle d'un élève qui lui est rattaché.
pub async fn classe_lisible(op: &mut Operation<'_>, id: Uuid) -> Result<Classe, ErreurApi> {
    let classe = charger_classe(op, id).await?;
    let perimetre = op.perimetre(LECTURE).await?;
    if perimetre.couvre_classe(id)
        || classes_des_eleves(op, &perimetre.eleves)
            .await?
            .contains(&id)
    {
        Ok(classe)
    } else {
        Err(classe_introuvable())
    }
}

/// Classe que l'acteur peut planifier ou publier, dans une année ouverte.
pub async fn classe_modifiable(
    op: &mut Operation<'_>,
    id: Uuid,
    permission: &str,
) -> Result<Classe, ErreurApi> {
    let classe = classe_geree(op, id, permission).await?;
    if matches!(classe.year_status.as_str(), "closed" | "archived") {
        return Err(ErreurApi::conflit(
            "YEAR_CLOSED",
            format!(
                "L'année {} est clôturée : son emploi du temps n'est plus modifiable.",
                classe.year_name
            ),
        ));
    }
    if classe.status == "archived" {
        return Err(ErreurApi::conflit(
            "CLASS_ARCHIVED",
            "Cette classe est archivée : son emploi du temps n'est plus modifiable.",
        ));
    }
    Ok(classe)
}

/// Classe couverte par une permission de gestion, quel que soit l'état de
/// l'année (lecture du brouillon et de l'historique).
pub async fn classe_geree(
    op: &mut Operation<'_>,
    id: Uuid,
    permission: &str,
) -> Result<Classe, ErreurApi> {
    let classe = charger_classe(op, id).await?;
    if op.perimetre(permission).await?.couvre_classe(id) {
        Ok(classe)
    } else {
        Err(classe_introuvable())
    }
}

/// Période à laquelle se limite un emploi du temps ; sans elle, il vaut pour
/// toute l'année.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Periode {
    pub id: Uuid,
    pub parent_period_id: Option<Uuid>,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
}

impl Periode {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "start_date": self.start_date,
            "end_date": self.end_date,
        })
    }

    pub fn close(&self) -> bool {
        matches!(self.status.as_str(), "closed" | "locked")
    }
}

/// Périodes de l'année d'une classe, dans l'ordre du calendrier.
pub async fn periodes(op: &mut Operation<'_>, annee: Uuid) -> Result<Vec<Periode>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT id, parent_period_id, name, start_date, end_date, status
         FROM academic_periods WHERE tenant_id = $1 AND academic_year_id = $2
         ORDER BY start_date, parent_period_id NULLS FIRST, sequence",
    )
    .bind(tenant_id)
    .bind(annee)
    .fetch_all(&mut **op)
    .await?)
}

/// Période de l'année de la classe ; `None` désigne toute l'année. Une période
/// d'une autre année ou d'une autre école est introuvable.
pub async fn periode(
    op: &mut Operation<'_>,
    classe: &Classe,
    id: Option<Uuid>,
) -> Result<Option<Periode>, ErreurApi> {
    let Some(id) = id else {
        return Ok(None);
    };
    periodes(op, classe.academic_year_id)
        .await?
        .into_iter()
        .find(|periode| periode.id == id)
        .map(Some)
        .ok_or_else(|| ErreurApi::introuvable("Période introuvable."))
}

/// Période dont l'emploi du temps peut encore changer. Le verrou partagé
/// empêche qu'elle soit clôturée pendant l'écriture.
pub async fn periode_modifiable(
    op: &mut Operation<'_>,
    classe: &Classe,
    id: Option<Uuid>,
) -> Result<Option<Periode>, ErreurApi> {
    if id.is_some() {
        let tenant_id = op.acteur.tenant_id();
        sqlx::query("SELECT 1 FROM academic_periods WHERE tenant_id = $1 AND id = $2 FOR SHARE")
            .bind(tenant_id)
            .bind(id)
            .execute(&mut **op)
            .await?;
    }
    let periode = periode(op, classe, id).await?;
    match &periode {
        Some(p) if p.close() => Err(ErreurApi::conflit(
            "PERIOD_CLOSED",
            format!(
                "« {} » est clôturée : son emploi du temps n'est plus modifiable.",
                p.name
            ),
        )),
        _ => Ok(periode),
    }
}

/// Classes où des élèves ont une inscription active.
pub async fn classes_des_eleves(
    op: &mut Operation<'_>,
    eleves: &[Uuid],
) -> Result<Vec<Uuid>, ErreurApi> {
    if eleves.is_empty() {
        return Ok(Vec::new());
    }
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT class_id FROM enrollments
         WHERE tenant_id = $1 AND student_id = ANY($2) AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(eleves)
    .fetch_all(&mut **op)
    .await?)
}

/// Sérialise les écritures sur les emplois du temps publiés d'une année.
/// Le contrôle des conflits lit les versions publiées puis en publie une : sans
/// ce verrou, deux publications simultanées pourraient chacune ignorer l'autre.
pub async fn verrouiller_annee(op: &mut Operation<'_>, annee: Uuid) -> Result<(), ErreurApi> {
    verrouiller(op, format!("emploi-du-temps/annee/{annee}")).await
}

/// Sérialise les écritures sur le brouillon d'une classe. Toujours pris après
/// celui de l'année, pour éviter un interblocage.
pub async fn verrouiller_classe(op: &mut Operation<'_>, classe: Uuid) -> Result<(), ErreurApi> {
    verrouiller(op, format!("emploi-du-temps/classe/{classe}")).await
}

async fn verrouiller(op: &mut Operation<'_>, cle: String) -> Result<(), ErreurApi> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(cle)
        .execute(&mut **op)
        .await?;
    Ok(())
}

/// Version d'emploi du temps d'une classe.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Version {
    pub id: Uuid,
    pub academic_period_id: Option<Uuid>,
    pub revision: i32,
    pub status: String,
    pub published_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
    pub version: i64,
}

/// Version publiée ou brouillon de la classe pour une période, à défaut pour
/// toute l'année : au plus une de chaque.
pub async fn version(
    op: &mut Operation<'_>,
    classe: Uuid,
    periode: Option<Uuid>,
    statut: &str,
) -> Result<Option<Version>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT id, academic_period_id, revision, status, published_at, updated_at, version
         FROM timetables
         WHERE tenant_id = $1 AND class_id = $2 AND status = $3
           AND academic_period_id IS NOT DISTINCT FROM $4",
    )
    .bind(tenant_id)
    .bind(classe)
    .bind(statut)
    .bind(periode)
    .fetch_optional(&mut **op)
    .await?)
}

/// Version publiée qu'une classe suit pendant une période où elle n'a pas la
/// sienne : celle du semestre qui la contient, à défaut celle de l'année.
pub async fn version_suivie(
    op: &mut Operation<'_>,
    classe: Uuid,
    periode: Option<&Periode>,
) -> Result<Option<Version>, ErreurApi> {
    let Some(periode) = periode else {
        return Ok(None);
    };
    if periode.parent_period_id.is_some()
        && let Some(parente) = version(op, classe, periode.parent_period_id, "published").await?
    {
        return Ok(Some(parente));
    }
    version(op, classe, None, "published").await
}

/// Version de la classe en vigueur aujourd'hui.
pub async fn version_en_vigueur(
    op: &mut Operation<'_>,
    classe: Uuid,
) -> Result<Option<Version>, ErreurApi> {
    let jour = aujourd_hui(op).await?;
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT id, academic_period_id, revision, status, published_at, updated_at, version
         FROM timetables
         WHERE tenant_id = $1 AND class_id = $2
           AND id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $3))",
    )
    .bind(tenant_id)
    .bind(classe)
    .bind(jour)
    .fetch_optional(&mut **op)
    .await?)
}

/// Date du jour dans le fuseau de l'établissement.
pub async fn aujourd_hui(op: &mut Operation<'_>) -> Result<NaiveDate, ErreurApi> {
    Ok(
        sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenant_courant()")
            .fetch_one(&mut **op)
            .await?,
    )
}

/// Cours planifié, avec les libellés utiles à l'affichage et aux conflits.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Cours {
    pub id: Uuid,
    pub timetable_id: Uuid,
    pub timetable_status: String,
    pub academic_year_id: Uuid,
    pub period_id: Option<Uuid>,
    pub period_name: Option<String>,
    pub class_id: Uuid,
    pub class_name: String,
    pub education_level_id: Uuid,
    pub class_subject_id: Uuid,
    pub course_active: bool,
    pub subject_id: Uuid,
    pub subject_name: String,
    pub teacher_id: Uuid,
    pub last_name: String,
    pub middle_name: Option<String>,
    pub first_name: String,
    /// Le cours a une affectation active, confiée à un enseignant en activité.
    pub assigned: bool,
    /// L'enseignant affiché est celui de l'affectation active.
    pub teacher_current: bool,
    pub room_id: Option<Uuid>,
    pub room_name: Option<String>,
    pub room_active: Option<bool>,
    pub slot_id: Uuid,
    pub slot_label: String,
    pub slot_active: bool,
    pub day_of_week: i16,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
}

impl Cours {
    pub fn enseignant(&self) -> String {
        nom_affiche(
            &self.last_name,
            self.middle_name.as_deref(),
            &self.first_name,
        )
    }

    /// « lundi de 08:00 à 08:50 »
    pub fn moment(&self) -> String {
        format!(
            "{} de {} à {}",
            nom_jour(self.day_of_week),
            heure(self.start_time),
            heure(self.end_time)
        )
    }

    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "slot_id": self.slot_id,
            "slot_label": self.slot_label,
            "day_of_week": self.day_of_week,
            "start_time": heure(self.start_time),
            "end_time": heure(self.end_time),
            "class_subject_id": self.class_subject_id,
            "subject": { "id": self.subject_id, "name": self.subject_name },
            "class": reference(self.class_id, &self.class_name),
            "teacher": reference(self.teacher_id, &self.enseignant()),
            "room": self.room_id.map(|id| json!({ "id": id, "name": self.room_name })),
        })
    }
}

/// Requête des cours planifiés, complétée par un filtre littéral sur `t`
/// (emploi du temps), `e` (séance), `s` (créneau), `a` (affectation active) et
/// `pe` (période). `$1` est l'établissement. L'enseignant est celui de
/// l'affectation active pour un brouillon, celui enregistré à la publication
/// sinon.
///
/// Les séances se choisissent d'abord, les noms s'y joignent ensuite : PostgreSQL
/// estime une école d'après la moyenne de toutes, et comparait sinon chaque
/// enseignant à chaque séance d'une grande école.
macro_rules! requete_cours {
    ($filtre:literal) => {
        concat!(
            "WITH cours AS MATERIALIZED (
                 SELECT e.id, e.tenant_id, e.timetable_id, e.class_subject_id, e.room_id,
                        t.status, t.academic_year_id, t.academic_period_id, t.class_id,
                        pe.name AS period_name, a.teacher_id AS assigned_id,
                        CASE WHEN t.status = 'draft' THEN coalesce(a.teacher_id, e.teacher_id)
                             ELSE e.teacher_id END AS teacher_id,
                        s.id AS slot_id, s.label, s.active AS slot_active, s.day_of_week,
                        s.start_time, s.end_time
                 FROM timetables t
                 JOIN timetable_entries e ON e.tenant_id = t.tenant_id AND e.timetable_id = t.id
                 JOIN time_slots s ON s.tenant_id = e.tenant_id AND s.id = e.time_slot_id
                 LEFT JOIN teaching_assignments a
                   ON a.tenant_id = e.tenant_id AND a.class_subject_id = e.class_subject_id
                  AND a.status = 'active'
                 LEFT JOIN academic_periods pe
                   ON pe.tenant_id = t.tenant_id AND pe.id = t.academic_period_id
                 WHERE t.tenant_id = $1 AND ",
            $filtre,
            ")
             SELECT co.id, co.timetable_id, co.status AS timetable_status, co.academic_year_id,
                    co.academic_period_id AS period_id, co.period_name, co.class_id,
                    c.display_name AS class_name, y.education_level_id,
                    co.class_subject_id, cs.active AS course_active,
                    m.id AS subject_id, m.name AS subject_name,
                    pr.id AS teacher_id, p.last_name, p.middle_name, p.first_name,
                    coalesce(pa.status = 'active', false) AS assigned,
                    coalesce(co.assigned_id = pr.id, false) AS teacher_current,
                    co.room_id, r.name AS room_name, r.active AS room_active,
                    co.slot_id, co.label AS slot_label, co.slot_active,
                    co.day_of_week, co.start_time, co.end_time
             FROM cours co
             JOIN classes c ON c.tenant_id = co.tenant_id AND c.id = co.class_id
             JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
             JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
             JOIN class_subjects cs ON cs.tenant_id = co.tenant_id AND cs.id = co.class_subject_id
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             LEFT JOIN teachers pa ON pa.tenant_id = co.tenant_id AND pa.id = co.assigned_id
             JOIN teachers pr ON pr.tenant_id = co.tenant_id AND pr.id = co.teacher_id
             JOIN persons p ON p.tenant_id = pr.tenant_id AND p.id = pr.person_id
             LEFT JOIN rooms r ON r.tenant_id = co.tenant_id AND r.id = co.room_id
             ORDER BY co.day_of_week, co.start_time, c.display_name"
        )
    };
}
pub(crate) use requete_cours;

/// Cours d'une version d'emploi du temps.
pub async fn cours_de_la_version(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    version: Uuid,
) -> Result<Vec<Cours>, sqlx::Error> {
    sqlx::query_as(requete_cours!("t.id = $2"))
        .bind(tenant_id)
        .bind(version)
        .fetch_all(conn)
        .await
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Creneau {
    pub id: Uuid,
    pub education_level_id: Option<Uuid>,
    pub day_of_week: i16,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub label: String,
    pub sequence: i32,
    pub active: bool,
    pub version: i64,
}

impl Creneau {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "education_level_id": self.education_level_id,
            "day_of_week": self.day_of_week,
            "start_time": heure(self.start_time),
            "end_time": heure(self.end_time),
            "label": self.label,
            "sequence": self.sequence,
            "active": self.active,
            "version": self.version,
        })
    }
}

/// Grille horaire de niveaux d'enseignement : l'horaire propre du niveau, à
/// défaut l'horaire commun. `utilises` ajoute des créneaux déjà occupés, même
/// retirés de la grille depuis, pour qu'aucun cours planifié ne disparaisse.
pub async fn grille(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    niveaux: &[Uuid],
    utilises: &[Uuid],
) -> Result<Vec<Creneau>, sqlx::Error> {
    sqlx::query_as(
        "WITH niveaux AS (
             SELECT n.id, EXISTS (SELECT 1 FROM time_slots p
                                   WHERE p.tenant_id = $1 AND p.active
                                     AND p.education_level_id = n.id) AS horaire_propre
             FROM unnest($2::uuid[]) AS n (id))
         SELECT s.id, s.education_level_id, s.day_of_week, s.start_time, s.end_time, s.label,
                s.sequence, s.active, s.version
         FROM time_slots s
         WHERE s.tenant_id = $1
           AND (s.id = ANY($3)
                OR (s.active AND (
                    s.education_level_id IN (SELECT id FROM niveaux)
                    OR (s.education_level_id IS NULL
                        AND EXISTS (SELECT 1 FROM niveaux WHERE NOT horaire_propre)))))
         ORDER BY s.day_of_week, s.start_time, s.end_time",
    )
    .bind(tenant_id)
    .bind(niveaux)
    .bind(utilises)
    .fetch_all(conn)
    .await
}

/// Cours de la classe avec son enseignant affecté et son volume prévu.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CoursDeClasse {
    pub id: Uuid,
    pub subject_id: Uuid,
    pub subject_name: String,
    pub is_optional: bool,
    pub weekly_hours: Option<Decimal>,
    pub teacher_id: Option<Uuid>,
    pub last_name: Option<String>,
    pub middle_name: Option<String>,
    pub first_name: Option<String>,
}

impl CoursDeClasse {
    pub fn enseignant(&self) -> Option<(Uuid, String)> {
        let nom = nom_affiche(
            self.last_name.as_deref()?,
            self.middle_name.as_deref(),
            self.first_name.as_deref()?,
        );
        Some((self.teacher_id?, nom))
    }

    /// Volume planifié dans `cours`, comparé au volume prévu.
    pub fn json(&self, cours: &[Cours]) -> Value {
        let seances = cours.iter().filter(|c| c.class_subject_id == self.id);
        let (mut nombre, mut heures, mut minutes) = (0_i64, 0_i64, 0_i64);
        for seance in seances {
            nombre += 1;
            heures += heures_de_cours(seance.start_time, seance.end_time);
            minutes += (seance.end_time - seance.start_time).num_minutes();
        }
        json!({
            "class_subject_id": self.id,
            "subject": { "id": self.subject_id, "name": self.subject_name },
            "is_optional": self.is_optional,
            "teacher": self.enseignant().map(|(id, nom)| reference(id, &nom)),
            "weekly_hours": self.weekly_hours,
            "planned_hours": Decimal::from(heures),
            "planned_minutes": minutes,
            "planned_sessions": nombre,
        })
    }
}

pub async fn cours_de_la_classe(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    classe: Uuid,
) -> Result<Vec<CoursDeClasse>, sqlx::Error> {
    let mut cours: Vec<CoursDeClasse> = sqlx::query_as(
        "SELECT cs.id, m.id AS subject_id, m.name AS subject_name, cs.is_optional,
                coalesce(cs.weekly_hours_override, o.weekly_hours) AS weekly_hours,
                t.id AS teacher_id, p.last_name, p.middle_name, p.first_name
         FROM class_subjects cs
         JOIN subject_offerings o ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         LEFT JOIN teaching_assignments a
           ON a.tenant_id = cs.tenant_id AND a.class_subject_id = cs.id AND a.status = 'active'
         LEFT JOIN teachers t
           ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id AND t.status = 'active'
         LEFT JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE cs.tenant_id = $1 AND cs.class_id = $2 AND cs.active",
    )
    .bind(tenant_id)
    .bind(classe)
    .fetch_all(conn)
    .await?;
    cours.sort_by_cached_key(|c| normaliser(&c.subject_name));
    Ok(cours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_heures_se_lisent_au_format_hh_mm() {
        assert_eq!(lire_heure("07:30").map(heure).as_deref(), Some("07:30"));
        for invalide in ["7:30", "24:00", "07h30", "", "07:30:00"] {
            assert_eq!(lire_heure(invalide), None, "{invalide}");
        }
    }

    #[test]
    fn une_seance_simple_vaut_une_heure_de_cours_et_une_double_deux() {
        let duree = |minutes: i64| {
            let debut = lire_heure("08:00").expect("heure");
            heures_de_cours(debut, debut + chrono::Duration::minutes(minutes))
        };
        assert_eq!([20, 45, 50, 60, 89].map(duree), [1, 1, 1, 1, 1]);
        assert_eq!([90, 100, 120].map(duree), [2, 2, 2]);
        assert_eq!(duree(180), 3);
    }

    #[test]
    fn les_jours_suivent_la_norme_iso() {
        assert_eq!((nom_jour(1), nom_jour(7)), ("lundi", "dimanche"));
        assert_eq!(nom_jour(0), "jour inconnu");
    }
}
