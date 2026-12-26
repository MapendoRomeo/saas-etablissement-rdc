//! Références, périmètre et chargement des cours planifiés, partagés par les
//! écrans de lecture, d'édition et de publication.

use std::collections::{BTreeSet, HashMap};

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
#[derive(Debug, Clone)]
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
    /// L'enseignant affiché en remplace un autre à la prochaine séance.
    pub remplacement: Option<Remplacement>,
}

#[derive(Debug, Clone)]
pub struct Remplacement {
    pub replaced_id: Uuid,
    pub replaced_name: String,
    pub until: NaiveDate,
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
        // La mention est dans le nom : les téléphones déjà installés l'affichent aussi.
        let enseignant = match self.remplacement {
            Some(_) => format!("{} (remplacement)", self.enseignant()),
            None => self.enseignant(),
        };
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
            "teacher": reference(self.teacher_id, &enseignant),
            "replaces": self.remplacement.as_ref().map(|r| json!({
                "id": r.replaced_id, "display_name": r.replaced_name, "until": r.until,
            })),
            "room": self.room_id.map(|id| json!({ "id": id, "name": self.room_name })),
        })
    }
}

/// Séance choisie par [`requete_seances`] ; [`avec_libelles`] en fait un [`Cours`].
#[derive(Debug, sqlx::FromRow)]
pub struct Seance {
    id: Uuid,
    timetable_id: Uuid,
    timetable_status: String,
    academic_year_id: Uuid,
    period_id: Option<Uuid>,
    period_name: Option<String>,
    class_id: Uuid,
    class_subject_id: Uuid,
    /// Enseignant de l'affectation active.
    assigned_id: Option<Uuid>,
    teacher_id: Uuid,
    room_id: Option<Uuid>,
    slot_id: Uuid,
    slot_label: String,
    slot_active: bool,
    day_of_week: i16,
    start_time: NaiveTime,
    end_time: NaiveTime,
}

/// Requête des séances planifiées, complétée par un filtre littéral sur `t`
/// (emploi du temps), `e` (séance), `s` (créneau), `a` (affectation active) et
/// `pe` (période). `$1` est l'établissement. L'enseignant est celui de
/// l'affectation active pour un brouillon, celui enregistré à la publication
/// sinon.
macro_rules! requete_seances {
    ($filtre:literal) => {
        concat!(
            "SELECT e.id, e.timetable_id, t.status AS timetable_status, t.academic_year_id,
                    t.academic_period_id AS period_id, pe.name AS period_name, t.class_id,
                    e.class_subject_id, a.teacher_id AS assigned_id,
                    CASE WHEN t.status = 'draft' THEN coalesce(a.teacher_id, e.teacher_id)
                         ELSE e.teacher_id END AS teacher_id,
                    e.room_id, s.id AS slot_id, s.label AS slot_label, s.active AS slot_active,
                    s.day_of_week, s.start_time, s.end_time
             FROM timetables t
             JOIN timetable_entries e ON e.tenant_id = t.tenant_id AND e.timetable_id = t.id
             JOIN time_slots s ON s.tenant_id = e.tenant_id AND s.id = e.time_slot_id
             LEFT JOIN teaching_assignments a
               ON a.tenant_id = e.tenant_id AND a.class_subject_id = e.class_subject_id
              AND a.status = 'active'
             LEFT JOIN academic_periods pe
               ON pe.tenant_id = t.tenant_id AND pe.id = t.academic_period_id
             WHERE t.tenant_id = $1 AND ",
            $filtre
        )
    };
}
pub(crate) use requete_seances;

/// Complète des séances par les noms à afficher, chacun lu une fois. Joints à la
/// requête des séances, ils la rendaient très lente dans une grande école :
/// PostgreSQL prévoit la taille d'une école moyenne, et relisait neuf tables pour
/// chacune de ses milliers de séances.
pub async fn avec_libelles(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    mut seances: Vec<Seance>,
) -> Result<Vec<Cours>, sqlx::Error> {
    if seances.is_empty() {
        return Ok(Vec::new());
    }
    let distincts = |ids: &mut dyn Iterator<Item = Uuid>| -> Vec<Uuid> {
        ids.collect::<BTreeSet<_>>().into_iter().collect()
    };
    let classes: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT c.id, c.display_name, y.education_level_id
         FROM classes c
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         WHERE c.tenant_id = $1 AND c.id = ANY($2)
         ORDER BY c.display_name",
    )
    .bind(tenant_id)
    .bind(distincts(&mut seances.iter().map(|s| s.class_id)))
    .fetch_all(&mut *conn)
    .await?;
    let matieres: Vec<(Uuid, bool, Uuid, String)> = sqlx::query_as(
        "SELECT cs.id, cs.active, m.id, m.name
         FROM class_subjects cs
         JOIN subject_offerings o ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         WHERE cs.tenant_id = $1 AND cs.id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(distincts(&mut seances.iter().map(|s| s.class_subject_id)))
    .fetch_all(&mut *conn)
    .await?;
    let enseignants: Vec<(Uuid, bool, String, Option<String>, String)> = sqlx::query_as(
        "SELECT t.id, t.status = 'active', p.last_name, p.middle_name, p.first_name
         FROM teachers t
         JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE t.tenant_id = $1 AND t.id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(distincts(&mut seances.iter().flat_map(|s| {
        [Some(s.teacher_id), s.assigned_id].into_iter().flatten()
    })))
    .fetch_all(&mut *conn)
    .await?;
    let salles: Vec<(Uuid, String, bool)> =
        sqlx::query_as("SELECT id, name, active FROM rooms WHERE tenant_id = $1 AND id = ANY($2)")
            .bind(tenant_id)
            .bind(distincts(&mut seances.iter().filter_map(|s| s.room_id)))
            .fetch_all(&mut *conn)
            .await?;

    let rangs: HashMap<Uuid, usize> = classes.iter().map(|c| c.0).zip(0..).collect();
    let matieres: HashMap<Uuid, _> = matieres.into_iter().map(|m| (m.0, m)).collect();
    let enseignants: HashMap<Uuid, _> = enseignants.into_iter().map(|e| (e.0, e)).collect();
    let salles: HashMap<Uuid, _> = salles.into_iter().map(|s| (s.0, s)).collect();
    seances.sort_by_key(|s| (s.day_of_week, s.start_time, rangs.get(&s.class_id).copied()));
    Ok(seances
        .into_iter()
        .filter_map(|s| {
            let (_, class_name, education_level_id) = &classes[*rangs.get(&s.class_id)?];
            let (_, course_active, subject_id, subject_name) = matieres.get(&s.class_subject_id)?;
            let (_, _, last_name, middle_name, first_name) = enseignants.get(&s.teacher_id)?;
            let salle = s.room_id.and_then(|id| salles.get(&id));
            Some(Cours {
                id: s.id,
                timetable_id: s.timetable_id,
                timetable_status: s.timetable_status,
                academic_year_id: s.academic_year_id,
                period_id: s.period_id,
                period_name: s.period_name,
                class_id: s.class_id,
                class_name: class_name.clone(),
                education_level_id: *education_level_id,
                class_subject_id: s.class_subject_id,
                course_active: *course_active,
                subject_id: *subject_id,
                subject_name: subject_name.clone(),
                teacher_id: s.teacher_id,
                last_name: last_name.clone(),
                middle_name: middle_name.clone(),
                first_name: first_name.clone(),
                assigned: s
                    .assigned_id
                    .and_then(|id| enseignants.get(&id))
                    .is_some_and(|(_, en_activite, ..)| *en_activite),
                teacher_current: s.assigned_id == Some(s.teacher_id),
                room_id: s.room_id,
                room_name: salle.map(|(_, nom, _)| nom.clone()),
                room_active: salle.map(|(.., ouverte)| *ouverte),
                slot_id: s.slot_id,
                slot_label: s.slot_label,
                slot_active: s.slot_active,
                day_of_week: s.day_of_week,
                start_time: s.start_time,
                end_time: s.end_time,
                remplacement: None,
            })
        })
        .collect())
}

/// Remplaçant de la prochaine séance d'un cours, un jour de semaine donné.
#[derive(sqlx::FromRow)]
struct Remplacant {
    day_of_week: i16,
    class_subject_id: Uuid,
    substitute_id: Uuid,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    replaced_id: Uuid,
    replaced_last_name: String,
    replaced_middle_name: Option<String>,
    replaced_first_name: String,
    until: NaiveDate,
}

/// Met le remplaçant à sa place dans les emplois du temps en vigueur (FR-TTB-006). La
/// grille elle-même ne change pas : chaque séance montre qui la donnera la prochaine
/// fois qu'elle a lieu, aujourd'hui compris.
pub async fn avec_remplacants(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    aujourd_hui: NaiveDate,
    cours: &mut [Cours],
) -> Result<(), sqlx::Error> {
    let ids: Vec<Uuid> = cours.iter().map(|c| c.class_subject_id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let remplacants: Vec<Remplacant> = sqlx::query_as(
        "SELECT extract(isodow FROM jours.jour)::smallint AS day_of_week, r.class_subject_id,
                r.substitute_id, p.last_name, p.middle_name, p.first_name, r.replaced_id,
                q.last_name AS replaced_last_name, q.middle_name AS replaced_middle_name,
                q.first_name AS replaced_first_name, r.end_date AS until
         FROM (SELECT $2::date + rang AS jour FROM generate_series(0, 6) AS s (rang)) jours
         CROSS JOIN LATERAL remplacements_en_vigueur($1, jours.jour) r
         JOIN teachers t ON t.tenant_id = r.tenant_id AND t.id = r.substitute_id
         JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         JOIN teachers u ON u.tenant_id = r.tenant_id AND u.id = r.replaced_id
         JOIN persons q ON q.tenant_id = u.tenant_id AND q.id = u.person_id
         WHERE r.class_subject_id = ANY($3)",
    )
    .bind(tenant_id)
    .bind(aujourd_hui)
    .bind(&ids)
    .fetch_all(conn)
    .await?;
    let remplacants: HashMap<(i16, Uuid), Remplacant> = remplacants
        .into_iter()
        .map(|r| ((r.day_of_week, r.class_subject_id), r))
        .collect();
    for c in cours {
        if let Some(r) = remplacants.get(&(c.day_of_week, c.class_subject_id)) {
            c.teacher_id = r.substitute_id;
            c.last_name.clone_from(&r.last_name);
            c.middle_name.clone_from(&r.middle_name);
            c.first_name.clone_from(&r.first_name);
            c.remplacement = Some(Remplacement {
                replaced_id: r.replaced_id,
                replaced_name: nom_affiche(
                    &r.replaced_last_name,
                    r.replaced_middle_name.as_deref(),
                    &r.replaced_first_name,
                ),
                until: r.until,
            });
        }
    }
    Ok(())
}

/// Cours d'une version d'emploi du temps.
pub async fn cours_de_la_version(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    version: Uuid,
) -> Result<Vec<Cours>, sqlx::Error> {
    let seances = sqlx::query_as(requete_seances!("t.id = $2"))
        .bind(tenant_id)
        .bind(version)
        .fetch_all(&mut *conn)
        .await?;
    avec_libelles(conn, tenant_id, seances).await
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

    fn seances<'a>(&'a self, cours: &'a [Cours]) -> impl Iterator<Item = &'a Cours> {
        cours.iter().filter(|c| c.class_subject_id == self.id)
    }

    /// Heures de cours que lui donne cette grille.
    pub fn heures_placees(&self, cours: &[Cours]) -> i64 {
        self.seances(cours)
            .map(|seance| heures_de_cours(seance.start_time, seance.end_time))
            .sum()
    }

    /// Volume planifié dans `cours`, comparé au volume prévu.
    pub fn json(&self, cours: &[Cours]) -> Value {
        let heures = self.heures_placees(cours);
        let nombre = self.seances(cours).count();
        let minutes: i64 = self
            .seances(cours)
            .map(|seance| (seance.end_time - seance.start_time).num_minutes())
            .sum();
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
