//! Offre de matières d'un grade et d'une section, pour une année (US-06-08).
//!
//! `section_id` nul : tronc commun, valable pour toutes les sections du grade.
//! L'offre d'une section prime sur le tronc commun pour la même matière.
//! Une offre retirée est supprimée si aucune classe ne l'utilise, sinon
//! désactivée : les classes existantes gardent leurs cours.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::attributions_roles::charger_attributions_effectives;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Controle, Filtres, annee_de_lecture, annee_modifiable, facultatif, regle_champ,
};
use crate::cours::{Cible, appliquer_offre};

const LECTURE: &[&str] = &["academic.class.read", "academic.subject.manage"];
const ECRITURE: &str = "academic.subject.manage";

#[derive(Debug, sqlx::FromRow)]
struct Offre {
    id: Uuid,
    academic_year_id: Uuid,
    grade_id: Uuid,
    grade_rank: i32,
    section_id: Option<Uuid>,
    subject_id: Uuid,
    subject_code: String,
    subject_name: String,
    coefficient: Decimal,
    weekly_hours: Option<Decimal>,
    active: bool,
    version: i64,
}

impl Offre {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "academic_year_id": self.academic_year_id,
            "grade_id": self.grade_id,
            "section_id": self.section_id,
            "subject": {
                "id": self.subject_id, "code": self.subject_code, "name": self.subject_name,
            },
            "coefficient": self.coefficient,
            "weekly_hours": self.weekly_hours,
            "active": self.active,
            "version": self.version,
        })
    }

    fn trace(&self) -> Value {
        json!({
            "subject": self.subject_name,
            "coefficient": self.coefficient,
            "weekly_hours": self.weekly_hours,
        })
    }
}

/// Offres d'une année. `exacte` limite au couple (grade, section) demandé, une
/// section nulle désignant alors le tronc commun.
async fn charger(
    op: &mut Operation<'_>,
    annee: Uuid,
    grade: Option<Uuid>,
    section: Option<Uuid>,
    exacte: bool,
    inactives: bool,
) -> Result<Vec<Offre>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut offres: Vec<Offre> = sqlx::query_as(
        "SELECT o.id, o.academic_year_id, o.grade_id, g.sequence AS grade_rank, o.section_id,
                o.subject_id,
                s.code AS subject_code, s.name AS subject_name, o.coefficient, o.weekly_hours,
                o.active, o.version
         FROM subject_offerings o
         JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
         JOIN grades g ON g.tenant_id = o.tenant_id AND g.id = o.grade_id
         WHERE o.tenant_id = $1 AND o.academic_year_id = $2
           AND ($3::uuid IS NULL OR o.grade_id = $3)
           AND CASE WHEN $5 THEN o.section_id IS NOT DISTINCT FROM $4
                    ELSE $4::uuid IS NULL OR o.section_id = $4 END
           AND ($6 OR o.active)",
    )
    .bind(tenant_id)
    .bind(annee)
    .bind(grade)
    .bind(section)
    .bind(exacte)
    .bind(inactives)
    .fetch_all(&mut **op)
    .await?;
    offres.sort_by_cached_key(|o| {
        let nom = normaliser(&o.subject_name);
        (o.grade_rank, o.grade_id, o.section_id, nom)
    });
    Ok(offres)
}

#[derive(Debug, Deserialize)]
pub struct FiltresOffres {
    #[serde(default, deserialize_with = "facultatif")]
    year_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    grade_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    section_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    include_inactive: Option<bool>,
}

/// `GET /academics/offerings` : offres actives, ou toutes avec
/// `include_inactive=true`.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresOffres>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let annee = annee_de_lecture(&mut op, filtres.year_id).await?;
    let offres = charger(
        &mut op,
        annee,
        filtres.grade_id,
        filtres.section_id,
        false,
        filtres.include_inactive.unwrap_or(false),
    )
    .await?;
    op.valider().await?;
    let items: Vec<Value> = offres.iter().map(Offre::json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
struct LigneOffre {
    #[serde(default, deserialize_with = "facultatif")]
    subject_id: Option<Uuid>,
    coefficient: Option<Value>,
    weekly_hours: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct SaisieOffre {
    #[serde(default, deserialize_with = "facultatif")]
    academic_year_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    grade_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    section_id: Option<Uuid>,
    #[serde(default)]
    items: Vec<LigneOffre>,
    /// Offres actives lues par le client : `{ identifiant: version }`. Si elles
    /// ont changé depuis, le remplacement est refusé (`409 VERSION_CONFLICT`).
    #[serde(default)]
    versions: BTreeMap<Uuid, i64>,
    /// Ajoute aussi les nouveaux cours aux classes existantes de la section, ou
    /// de tout le grade pour le tronc commun.
    #[serde(default)]
    apply_to_classes: bool,
}

/// Lignes contrôlées, en colonnes pour `unnest`.
#[derive(Default)]
struct Lignes {
    ids: Vec<Uuid>,
    matieres: Vec<Uuid>,
    coefficients: Vec<Option<Decimal>>,
    heures: Vec<Option<Decimal>>,
}

fn controler_lignes(items: &[LigneOffre]) -> Result<Lignes, ErreurApi> {
    let mut controle = Controle::default();
    let mut lignes = Lignes::default();
    if items.len() > 100 {
        controle.refuser("items", "100 matières au plus par grade et section.");
    }
    for (rang, ligne) in items.iter().enumerate() {
        let champ = |nom: &str| format!("items.{rang}.{nom}");
        let coefficient = controle.coefficient(&champ("coefficient"), ligne.coefficient.as_ref());
        let heures = controle.heures(&champ("weekly_hours"), ligne.weekly_hours.as_ref());
        match ligne.subject_id {
            None => controle.refuser(&champ("subject_id"), "Choisissez une matière."),
            Some(matiere) if lignes.matieres.contains(&matiere) => {
                controle.refuser(&champ("subject_id"), "Cette matière figure deux fois.");
            }
            Some(matiere) => {
                lignes.ids.push(Uuid::now_v7());
                lignes.matieres.push(matiere);
                lignes.coefficients.push(coefficient);
                lignes.heures.push(heures);
            }
        }
    }
    controle.verifier()?;
    Ok(lignes)
}

/// Vérifie que le grade existe et propose la section.
async fn controler_cible(
    op: &mut Operation<'_>,
    grade: Option<Uuid>,
    section: Option<Uuid>,
) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let trouve: Option<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT g.id, g.name, $3::uuid IS NULL OR EXISTS (
                    SELECT 1 FROM grade_sections gs
                    WHERE gs.tenant_id = g.tenant_id AND gs.grade_id = g.id
                      AND gs.section_id = $3)
         FROM grades g WHERE g.tenant_id = $1 AND g.id = $2",
    )
    .bind(tenant_id)
    .bind(grade)
    .bind(section)
    .fetch_optional(&mut **op)
    .await?;
    match trouve {
        None => Err(ErreurApi::validation(vec![
            "grade_id : Choisissez le grade.".into(),
        ])),
        Some((_, nom, false)) => Err(regle_champ(
            "SECTION_NOT_OFFERED",
            "section_id",
            &format!("Cette section n'est pas proposée en {nom}."),
        )),
        Some((id, _, true)) => Ok(id),
    }
}

/// Une offre appartient à un niveau, un grade et parfois une section : un rôle
/// limité ne change que celles de sa portée (US-03-03, FR-IAM-014). Une classe
/// ou un campus ne suffit pas, car l'offre fixe les coefficients de toutes les
/// classes du grade.
async fn exiger_portee(
    op: &mut Operation<'_>,
    grade: Uuid,
    section: Option<Uuid>,
) -> Result<(), ErreurApi> {
    if op.perimetre(ECRITURE).await?.complet {
        return Ok(());
    }
    let tenant_id = op.acteur.tenant_id();
    let membre = op.acteur.session.membership_id;
    let niveau: Uuid = sqlx::query_scalar(
        "SELECT c.education_level_id FROM grades g
         JOIN cycles c ON c.tenant_id = g.tenant_id AND c.id = g.cycle_id
         WHERE g.tenant_id = $1 AND g.id = $2",
    )
    .bind(tenant_id)
    .bind(grade)
    .fetch_one(&mut **op)
    .await?;
    let attributions = charger_attributions_effectives(op, tenant_id, membre).await?;
    let couverte = attributions
        .iter()
        .filter(|attribution| attribution.permissions.iter().any(|p| p == ECRITURE))
        .flat_map(|attribution| &attribution.portees)
        .any(|portee| {
            let coordonnee = match portee.scope_type.as_str() {
                "education_level" => Some(niveau),
                "grade" => Some(grade),
                "section" => section,
                _ => None,
            };
            coordonnee.is_some_and(|id| portee.scope_id.is_none_or(|cible| cible == id))
        });
    if couverte {
        Ok(())
    } else {
        Err(ErreurApi::interdit())
    }
}

/// `PUT /academics/offerings` : remplace l'offre d'un grade et d'une section.
pub async fn remplacer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieOffre>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let annee = annee_modifiable(&mut op, saisie.academic_year_id).await?;
    let section = saisie.section_id;
    let grade = controler_cible(&mut op, saisie.grade_id, section).await?;
    exiger_portee(&mut op, grade, section).await?;
    let lignes = controler_lignes(&saisie.items)?;

    let avant = charger(&mut op, annee, Some(grade), section, true, false).await?;
    let lues: BTreeMap<Uuid, i64> = avant.iter().map(|o| (o.id, o.version)).collect();
    if lues != saisie.versions {
        return Err(ErreurApi::version_perimee());
    }
    // Une matière désactivée depuis reste admise si l'offre la portait déjà.
    let refusees: Vec<Uuid> = sqlx::query_scalar(
        "SELECT u.id FROM unnest($2::uuid[]) AS u (id)
         WHERE NOT EXISTS (SELECT 1 FROM subjects s
                            WHERE s.tenant_id = $1 AND s.id = u.id
                              AND (s.active OR s.id = ANY($3)))",
    )
    .bind(tenant_id)
    .bind(&lignes.matieres)
    .bind(avant.iter().map(|o| o.subject_id).collect::<Vec<_>>())
    .fetch_all(&mut *op)
    .await?;
    if !refusees.is_empty() {
        let mut controle = Controle::default();
        for (rang, ligne) in saisie.items.iter().enumerate() {
            if ligne.subject_id.is_some_and(|id| refusees.contains(&id)) {
                controle.refuser(
                    &format!("items.{rang}.subject_id"),
                    "Matière introuvable ou désactivée.",
                );
            }
        }
        controle.verifier()?;
    }

    let retirees: Vec<Uuid> = avant
        .iter()
        .filter(|offre| !lignes.matieres.contains(&offre.subject_id))
        .map(|offre| offre.id)
        .collect();
    sqlx::query(
        "UPDATE subject_offerings
         SET active = false, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(&retirees)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "INSERT INTO subject_offerings
             (id, tenant_id, academic_year_id, grade_id, section_id, subject_id, coefficient,
              weekly_hours)
         SELECT u.id, $1, $2, $3, $4, s.id, coalesce(u.coefficient, s.default_coefficient),
                u.heures
         FROM unnest($5::uuid[], $6::uuid[], $7::numeric[], $8::numeric[])
              AS u (id, matiere, coefficient, heures)
         JOIN subjects s ON s.tenant_id = $1 AND s.id = u.matiere
         ON CONFLICT ON CONSTRAINT subject_offerings_unique DO UPDATE
         SET coefficient = excluded.coefficient, weekly_hours = excluded.weekly_hours,
             active = true, version = subject_offerings.version + 1, updated_at = now()
         WHERE (subject_offerings.coefficient, subject_offerings.weekly_hours,
                subject_offerings.active)
               IS DISTINCT FROM (excluded.coefficient, excluded.weekly_hours, true)",
    )
    .bind(tenant_id)
    .bind(annee)
    .bind(grade)
    .bind(section)
    .bind(&lignes.ids)
    .bind(&lignes.matieres)
    .bind(&lignes.coefficients)
    .bind(&lignes.heures)
    .execute(&mut *op)
    .await?;
    let cours_ajoutes = if saisie.apply_to_classes {
        appliquer_offre(&mut op, annee, grade, Cible::Section(section)).await?
    } else {
        0
    };
    // Après rattachement des cours, une offre que plus personne ne cite part.
    let supprimees = sqlx::query(
        "DELETE FROM subject_offerings o
         WHERE o.tenant_id = $1 AND o.id = ANY($2)
           AND NOT EXISTS (SELECT 1 FROM class_subjects cs
                            WHERE cs.tenant_id = $1 AND cs.subject_offering_id = o.id)",
    )
    .bind(tenant_id)
    .bind(&retirees)
    .execute(&mut *op)
    .await?
    .rows_affected();

    let apres = charger(&mut op, annee, Some(grade), section, true, false).await?;
    let trace = |offres: &[Offre]| {
        json!({
            "academic_year_id": annee,
            "section_id": section,
            "offerings": offres.iter().map(Offre::trace).collect::<Vec<_>>(),
        })
    };
    let apres_versions: BTreeMap<Uuid, i64> = apres.iter().map(|o| (o.id, o.version)).collect();
    if apres_versions != lues || cours_ajoutes > 0 {
        let mut suivant = trace(&apres);
        suivant["courses_added"] = json!(cours_ajoutes);
        op.auditer(
            "academic.offering_saved",
            "grade",
            Some(grade),
            Some(&trace(&avant)),
            Some(&suivant),
        )
        .await?;
    }
    if !retirees.is_empty() {
        let partantes: Vec<&Offre> = avant.iter().filter(|o| retirees.contains(&o.id)).collect();
        op.auditer(
            "academic.offering_removed",
            "grade",
            Some(grade),
            Some(&json!({
                "academic_year_id": annee,
                "section_id": section,
                "offerings": partantes.iter().map(|o| o.trace()).collect::<Vec<_>>(),
            })),
            None,
        )
        .await?;
    }
    op.valider().await?;
    let items: Vec<Value> = apres.iter().map(Offre::json).collect();
    Ok(Json(json!({
        "items": items,
        "removed": supprimees,
        "deactivated": u64::try_from(retirees.len()).unwrap_or(0) - supprimees,
        "courses_added": cours_ajoutes,
    }))
    .into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieReprise {
    #[serde(default, deserialize_with = "facultatif")]
    from_year_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    academic_year_id: Option<Uuid>,
}

/// `POST /academics/offerings/copy` : reprend les offres actives d'une autre
/// année, sans toucher à celles que l'année cible a déjà.
pub async fn reprendre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieReprise>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let cible = annee_modifiable(&mut op, saisie.academic_year_id).await?;
    let source: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM academic_years WHERE tenant_id = $1 AND id = $2 AND id <> $3",
    )
    .bind(tenant_id)
    .bind(saisie.from_year_id)
    .bind(cible)
    .fetch_optional(&mut *op)
    .await?;
    let Some(source) = source else {
        return Err(ErreurApi::validation(vec![
            "from_year_id : Choisissez une autre année de l'établissement.".into(),
        ]));
    };
    let reprises = sqlx::query(
        "INSERT INTO subject_offerings
             (id, tenant_id, academic_year_id, grade_id, section_id, subject_id, coefficient,
              weekly_hours)
         SELECT gen_random_uuid(), $1, $3, o.grade_id, o.section_id, o.subject_id, o.coefficient,
                o.weekly_hours
         FROM subject_offerings o
         JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id AND s.active
         JOIN grades g ON g.tenant_id = o.tenant_id AND g.id = o.grade_id AND g.active
         LEFT JOIN sections x ON x.tenant_id = o.tenant_id AND x.id = o.section_id
         WHERE o.tenant_id = $1 AND o.academic_year_id = $2 AND o.active
           AND (o.section_id IS NULL OR x.active)
         ON CONFLICT ON CONSTRAINT subject_offerings_unique DO NOTHING",
    )
    .bind(tenant_id)
    .bind(source)
    .bind(cible)
    .execute(&mut *op)
    .await?
    .rows_affected();
    if reprises > 0 {
        op.auditer(
            "academic.offering_saved",
            "academic_year",
            Some(cible),
            None,
            Some(&json!({ "copied_from_year_id": source, "copied": reprises })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "copied": reprises })).into_response())
}
