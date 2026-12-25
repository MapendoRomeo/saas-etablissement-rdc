//! Cours d'une classe (UC-ACD-007) : cours obligatoires repris de l'offre du
//! grade et de la section, cours optionnels propres à la classe. Le
//! coefficient effectif est la surcharge de la classe, sinon celui de l'offre.
//!
//! Un cours ne se supprime pas : affectations, emploi du temps, évaluations et
//! bulletins peuvent le citer. Il se désactive, et se réactive au besoin.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::classes::{Classe, exiger_classe, verrouiller_classe};
use crate::commun::{
    Controle, CorpsFacultatif, Filtres, Identifiant, VersionLue, conflit_champ, exiger_version,
    facultatif, regle_champ,
};

const LECTURE: &str = "academic.class.read";
const ECRITURE: &str = "academic.class.manage";

#[derive(Debug, sqlx::FromRow)]
struct Cours {
    id: Uuid,
    class_id: Uuid,
    offering_id: Uuid,
    subject_id: Uuid,
    subject_code: String,
    subject_name: String,
    is_optional: bool,
    coefficient: Decimal,
    coefficient_override: Option<Decimal>,
    offering_coefficient: Decimal,
    weekly_hours: Option<Decimal>,
    weekly_hours_override: Option<Decimal>,
    active: bool,
    version: i64,
    teacher_id: Option<Uuid>,
    teacher_name: String,
    evaluation_count: i64,
    planned_slots: i64,
}

impl Cours {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "class_id": self.class_id,
            "offering_id": self.offering_id,
            "subject": {
                "id": self.subject_id, "code": self.subject_code, "name": self.subject_name,
            },
            "is_optional": self.is_optional,
            "coefficient": self.coefficient,
            "coefficient_override": self.coefficient_override,
            "offering_coefficient": self.offering_coefficient,
            "weekly_hours": self.weekly_hours,
            "weekly_hours_override": self.weekly_hours_override,
            "active": self.active,
            "teacher": self.teacher_id.map(|id| json!({
                "id": id, "display_name": self.teacher_name,
            })),
            "evaluation_count": self.evaluation_count,
            "planned_slots": self.planned_slots,
            "version": self.version,
        })
    }

    fn trace(&self) -> Value {
        json!({
            "class_id": self.class_id,
            "subject": self.subject_name,
            "is_optional": self.is_optional,
            "coefficient": self.coefficient,
            "coefficient_override": self.coefficient_override,
            "weekly_hours": self.weekly_hours,
            "active": self.active,
        })
    }
}

/// Cours d'une classe, ou un seul cours.
async fn charger(
    op: &mut Operation<'_>,
    classe: Option<Uuid>,
    cours: Option<Uuid>,
    inactifs: bool,
) -> Result<Vec<Cours>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut liste: Vec<Cours> = sqlx::query_as(
        "SELECT cs.id, cs.class_id, o.id AS offering_id, s.id AS subject_id,
                s.code AS subject_code, s.name AS subject_name, cs.is_optional,
                coalesce(cs.coefficient_override, o.coefficient) AS coefficient,
                cs.coefficient_override, o.coefficient AS offering_coefficient,
                coalesce(cs.weekly_hours_override, o.weekly_hours) AS weekly_hours,
                cs.weekly_hours_override, cs.active, cs.version, t.id AS teacher_id,
                concat_ws(' ', p.last_name, nullif(btrim(p.middle_name), ''), p.first_name)
                    AS teacher_name,
                (SELECT count(*) FROM evaluations e
                  WHERE e.tenant_id = cs.tenant_id AND e.class_subject_id = cs.id)
                    AS evaluation_count,
                (SELECT count(*) FROM timetable_entries te
                  WHERE te.tenant_id = cs.tenant_id AND te.class_subject_id = cs.id
                    AND te.timetable_id IN (
                        SELECT e.timetable_id FROM tenant_courant() c,
                               emplois_en_vigueur($1, (now() AT TIME ZONE c.timezone)::date) e))
                    AS planned_slots
         FROM class_subjects cs
         JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
         LEFT JOIN teaching_assignments a
           ON a.tenant_id = cs.tenant_id AND a.class_subject_id = cs.id AND a.status = 'active'
         LEFT JOIN teachers t ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id
         LEFT JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE cs.tenant_id = $1
           AND ($2::uuid IS NULL OR cs.class_id = $2)
           AND ($3::uuid IS NULL OR cs.id = $3)
           AND ($4 OR cs.active)",
    )
    .bind(tenant_id)
    .bind(classe)
    .bind(cours)
    .bind(inactifs)
    .fetch_all(&mut **op)
    .await?;
    // Obligatoires, optionnels, puis retirés. Trié ici : selon la locale de la
    // base, « Éducation » passerait après « Zoologie ».
    liste.sort_by_cached_key(|c| (!c.active, c.is_optional, normaliser(&c.subject_name)));
    Ok(liste)
}

async fn cours_par_id(op: &mut Operation<'_>, id: Uuid) -> Result<Cours, ErreurApi> {
    charger(op, None, Some(id), true)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Cours introuvable."))
}

/// Offre applicable à chaque classe visée : celle de la section prime sur le
/// tronc commun du grade (`section_id` nul).
macro_rules! offre_applicable {
    ($suite:literal) => {
        concat!(
            "WITH applicable AS (
                 SELECT DISTINCT ON (c.id, o.subject_id)
                        c.id AS class_id, o.subject_id, o.id AS offering_id
                 FROM classes c
                 JOIN subject_offerings o
                   ON o.tenant_id = c.tenant_id AND o.academic_year_id = c.academic_year_id
                  AND o.grade_id = c.grade_id AND o.active
                  AND (o.section_id IS NULL OR o.section_id = c.section_id)
                 JOIN subjects s
                   ON s.tenant_id = o.tenant_id AND s.id = o.subject_id AND s.active
                 WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND c.grade_id = $3
                   AND c.status IN ('planned', 'active')
                   AND ($4::uuid IS NULL OR c.id = $4)
                   AND ($5::uuid IS NULL OR c.section_id = $5)
                 ORDER BY c.id, o.subject_id, o.section_id NULLS LAST
             ) ",
            $suite
        )
    };
}

/// Classes dont les cours suivent l'offre du grade.
#[derive(Debug, Clone, Copy)]
pub enum Cible {
    Classe(Uuid),
    /// Classes d'une section, ou toutes celles du grade.
    Section(Option<Uuid>),
}

/// Crée les cours obligatoires absents des classes visées et rattache les
/// autres à l'offre qui leur correspond le mieux. Un cours désactivé par
/// l'école le reste. Rend le nombre de cours créés.
pub async fn appliquer_offre(
    op: &mut Operation<'_>,
    annee: Uuid,
    grade: Uuid,
    cible: Cible,
) -> Result<u64, ErreurApi> {
    let (classe, section) = match cible {
        Cible::Classe(classe) => (Some(classe), None),
        Cible::Section(section) => (None, section),
    };
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query(offre_applicable!(
        "UPDATE class_subjects cs
         SET subject_offering_id = a.offering_id, version = cs.version + 1, updated_at = now()
         FROM applicable a, subject_offerings actuelle
         WHERE cs.tenant_id = $1 AND cs.class_id = a.class_id AND NOT cs.is_optional
           AND actuelle.tenant_id = $1 AND actuelle.id = cs.subject_offering_id
           AND actuelle.subject_id = a.subject_id AND actuelle.id <> a.offering_id"
    ))
    .bind(tenant_id)
    .bind(annee)
    .bind(grade)
    .bind(classe)
    .bind(section)
    .execute(&mut **op)
    .await?;
    Ok(sqlx::query(offre_applicable!(
        "INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id, created_by)
         SELECT gen_random_uuid(), $1, a.class_id, a.offering_id, $6
         FROM applicable a
         WHERE NOT EXISTS (
             SELECT 1 FROM class_subjects cs
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             WHERE cs.tenant_id = $1 AND cs.class_id = a.class_id
               AND o.subject_id = a.subject_id)"
    ))
    .bind(tenant_id)
    .bind(annee)
    .bind(grade)
    .bind(classe)
    .bind(section)
    .bind(auteur)
    .execute(&mut **op)
    .await?
    .rows_affected())
}

/// Classe dont les cours peuvent changer.
async fn classe_ouverte(op: &mut Operation<'_>, id: Uuid) -> Result<Classe, ErreurApi> {
    let classe = verrouiller_classe(op, id).await?;
    if matches!(classe.status.as_str(), "planned" | "active") {
        Ok(classe)
    } else {
        Err(ErreurApi::conflit(
            "CLASS_LOCKED",
            format!(
                "La classe {} est verrouillée ou archivée : ses cours ne changent plus.",
                classe.display_name
            ),
        ))
    }
}

#[derive(Debug, Deserialize)]
pub struct FiltresCours {
    #[serde(default, deserialize_with = "facultatif")]
    include_inactive: Option<bool>,
}

/// `GET /academics/classes/{id}/subjects` : cours actifs, ou tous avec
/// `include_inactive=true`.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(filtres): Filtres<FiltresCours>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    exiger_classe(&mut op, LECTURE, id).await?;
    let inactifs = filtres.include_inactive.unwrap_or(false);
    let items = liste(&mut op, id, inactifs).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

async fn liste(
    op: &mut Operation<'_>,
    classe: Uuid,
    inactifs: bool,
) -> Result<Vec<Value>, ErreurApi> {
    let cours = charger(op, Some(classe), None, inactifs).await?;
    Ok(cours.iter().map(Cours::json).collect())
}

/// `POST /academics/classes/{id}/subjects/apply-offering` : ajoute les cours
/// obligatoires manquants, pour une classe créée avant l'offre de son grade.
pub async fn appliquer_offre_a_la_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let classe = classe_ouverte(&mut op, id).await?;
    let annee = classe.academic_year_id;
    let ajoutes = appliquer_offre(&mut op, annee, classe.grade_id, Cible::Classe(id)).await?;
    if ajoutes > 0 {
        op.auditer(
            "academic.class_subject_saved",
            "class",
            Some(id),
            None,
            Some(&json!({ "added_from_offering": ajoutes })),
        )
        .await?;
    }
    let items = liste(&mut op, id, false).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items, "added": ajoutes })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieAjout {
    #[serde(default, deserialize_with = "facultatif")]
    subject_id: Option<Uuid>,
    #[serde(default = "optionnel_par_defaut")]
    is_optional: bool,
    coefficient: Option<Value>,
    weekly_hours: Option<Value>,
}

const fn optionnel_par_defaut() -> bool {
    true
}

/// `POST /academics/classes/{id}/subjects` : ajoute un cours à la classe, ou
/// réactive celui qui avait été retiré.
pub async fn ajouter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieAjout>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let classe = classe_ouverte(&mut op, id).await?;

    let mut controle = Controle::default();
    let coefficient = controle.coefficient("coefficient", saisie.coefficient.as_ref());
    let heures = controle.heures("weekly_hours", saisie.weekly_hours.as_ref());
    let matiere: Option<(Uuid, Decimal, Option<Decimal>, bool)> = sqlx::query_as(
        "SELECT id, default_coefficient, weekly_hours, active FROM subjects
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(saisie.subject_id)
    .fetch_optional(&mut *op)
    .await?;
    match matiere {
        None => controle.refuser("subject_id", "Choisissez une matière."),
        Some((_, _, _, false)) => controle.refuser("subject_id", "Cette matière est désactivée."),
        Some(_) => {}
    }
    controle.verifier()?;
    let Some((matiere, coefficient_matiere, heures_matiere, _)) = matiere else {
        return Err(ErreurApi::introuvable("Matière introuvable."));
    };

    let existant: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT cs.id, cs.active FROM class_subjects cs
         JOIN subject_offerings o ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         WHERE cs.tenant_id = $1 AND cs.class_id = $2 AND o.subject_id = $3
         ORDER BY cs.active DESC LIMIT 1",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(matiere)
    .fetch_optional(&mut *op)
    .await?;
    if let Some((_, true)) = existant {
        return Err(conflit_champ(
            "COURSE_ALREADY_EXISTS",
            "subject_id",
            "Cette classe suit déjà cette matière.",
        ));
    }

    // L'offre de la section, puis celle du grade ; les offres retirées servent
    // encore de support à un cours optionnel.
    let offre: Option<(Uuid, Decimal, Option<Decimal>, bool)> = sqlx::query_as(
        "SELECT id, coefficient, weekly_hours, active FROM subject_offerings
         WHERE tenant_id = $1 AND academic_year_id = $2 AND grade_id = $3 AND subject_id = $5
           AND (section_id IS NULL OR section_id = $4)
         ORDER BY active DESC, section_id NULLS LAST LIMIT 1",
    )
    .bind(tenant_id)
    .bind(classe.academic_year_id)
    .bind(classe.grade_id)
    .bind(classe.section_id)
    .bind(matiere)
    .fetch_optional(&mut *op)
    .await?;
    if !saisie.is_optional && !offre.as_ref().is_some_and(|(_, _, _, active)| *active) {
        return Err(regle_champ(
            "SUBJECT_NOT_OFFERED",
            "is_optional",
            "Cette matière n'est pas dans l'offre du grade : ajoutez-la à l'offre, \
             ou déclarez le cours optionnel.",
        ));
    }
    let (offre, coefficient_offre, heures_offre) = match offre {
        Some((offre, coefficient, heures, _)) => (offre, coefficient, heures),
        None => {
            // Cours propre à la classe : l'offre porteuse reste inactive, donc
            // jamais proposée aux autres classes (US-06-08).
            let offre = Uuid::now_v7();
            let coefficient = coefficient.unwrap_or(coefficient_matiere);
            let heures = heures.or(heures_matiere);
            sqlx::query(
                "INSERT INTO subject_offerings
                     (id, tenant_id, academic_year_id, grade_id, section_id, subject_id,
                      coefficient, weekly_hours, active)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, false)",
            )
            .bind(offre)
            .bind(tenant_id)
            .bind(classe.academic_year_id)
            .bind(classe.grade_id)
            .bind(classe.section_id)
            .bind(matiere)
            .bind(coefficient)
            .bind(heures)
            .execute(&mut *op)
            .await?;
            (offre, coefficient, heures)
        }
    };
    let surcharge = coefficient.filter(|valeur| *valeur != coefficient_offre);
    let surcharge_heures = heures.filter(|valeur| Some(*valeur) != heures_offre);

    let (cours_id, statut) = match existant {
        Some((cours, _)) => {
            sqlx::query(
                "UPDATE class_subjects
                 SET subject_offering_id = $3, is_optional = $4, coefficient_override = $5,
                     weekly_hours_override = $6, active = true, version = version + 1,
                     updated_at = now()
                 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant_id)
            .bind(cours)
            .bind(offre)
            .bind(saisie.is_optional)
            .bind(surcharge)
            .bind(surcharge_heures)
            .execute(&mut *op)
            .await?;
            (cours, StatusCode::OK)
        }
        None => {
            let cours = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO class_subjects
                     (id, tenant_id, class_id, subject_offering_id, is_optional,
                      coefficient_override, weekly_hours_override, created_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(cours)
            .bind(tenant_id)
            .bind(id)
            .bind(offre)
            .bind(saisie.is_optional)
            .bind(surcharge)
            .bind(surcharge_heures)
            .bind(acteur.user_id())
            .execute(&mut *op)
            .await?;
            (cours, StatusCode::CREATED)
        }
    };
    let cours = cours_par_id(&mut op, cours_id).await?;
    op.auditer(
        "academic.class_subject_saved",
        "class_subject",
        Some(cours_id),
        None,
        Some(&cours.trace()),
    )
    .await?;
    op.valider().await?;
    Ok((statut, Json(cours.json())).into_response())
}

/// Cours modifiable par l'acteur, sa classe étant verrouillée.
async fn verrouiller_cours(op: &mut Operation<'_>, id: Uuid) -> Result<Cours, ErreurApi> {
    let classe = cours_par_id(op, id).await?.class_id;
    classe_ouverte(op, classe).await?;
    cours_par_id(op, id).await
}

/// Une note publiée fige la présence du cours : le retirer changerait la
/// lecture des résultats déjà communiqués (UC-ACD-007, A2).
async fn refuser_si_publie(op: &mut Operation<'_>, cours: &Cours) -> Result<(), ErreurApi> {
    let publiees: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM evaluations
         WHERE tenant_id = $1 AND class_subject_id = $2 AND status = 'published'",
    )
    .bind(op.acteur.tenant_id())
    .bind(cours.id)
    .fetch_one(&mut **op)
    .await?;
    if publiees == 0 {
        return Ok(());
    }
    Err(ErreurApi::conflit(
        "COURSE_HAS_PUBLISHED_MARKS",
        format!(
            "{} a des notes publiées dans cette classe : ce cours ne peut plus être retiré.",
            cours.subject_name
        ),
    ))
}

#[derive(Debug, Deserialize)]
pub struct SaisieCours {
    coefficient_override: Option<Value>,
    weekly_hours_override: Option<Value>,
    is_optional: Option<bool>,
    active: Option<bool>,
    version: Option<i64>,
}

/// `PUT /academics/class-subjects/{id}` : une surcharge absente ou nulle rend
/// la valeur de l'offre.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieCours>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let actuel = verrouiller_cours(&mut op, id).await?;
    exiger_version(saisie.version, actuel.version)?;
    let mut controle = Controle::default();
    let coefficient =
        controle.coefficient("coefficient_override", saisie.coefficient_override.as_ref());
    let heures = controle.heures(
        "weekly_hours_override",
        saisie.weekly_hours_override.as_ref(),
    );
    controle.verifier()?;
    let active = saisie.active.unwrap_or(actuel.active);
    if actuel.active && !active {
        refuser_si_publie(&mut op, &actuel).await?;
    }

    sqlx::query(
        "UPDATE class_subjects
         SET coefficient_override = $3, weekly_hours_override = $4, is_optional = $5,
             active = $6, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(coefficient)
    .bind(heures)
    .bind(saisie.is_optional.unwrap_or(actuel.is_optional))
    .bind(active)
    .execute(&mut *op)
    .await?;
    let cours = cours_par_id(&mut op, id).await?;
    op.auditer(
        if actuel.active && !active {
            "academic.class_subject_deactivated"
        } else {
            "academic.class_subject_saved"
        },
        "class_subject",
        Some(id),
        Some(&actuel.trace()),
        Some(&cours.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(cours.json()).into_response())
}

/// `POST /academics/class-subjects/{id}/deactivate`
pub async fn desactiver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    CorpsFacultatif(lue): CorpsFacultatif<VersionLue>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let actuel = verrouiller_cours(&mut op, id).await?;
    if lue.version.is_some() {
        exiger_version(lue.version, actuel.version)?;
    }
    if !actuel.active {
        op.valider().await?;
        return Ok(Json(actuel.json()).into_response());
    }
    refuser_si_publie(&mut op, &actuel).await?;
    sqlx::query(
        "UPDATE class_subjects SET active = false, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    let cours = cours_par_id(&mut op, id).await?;
    op.auditer(
        "academic.class_subject_deactivated",
        "class_subject",
        Some(id),
        Some(&actuel.trace()),
        Some(&cours.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(cours.json()).into_response())
}
