//! Barèmes par grade, section et matière (US-11-01) : maxima du bulletin par
//! catégorie, seuil de réussite, absences et repêchage.
//!
//! Un barème qui a servi à des notes publiées ne change plus rétroactivement :
//! seul le repêchage peut encore être activé, tant qu'il n'a pas été publié, et le
//! maximum propre à une période réglé, tant qu'elle n'a pas de note publiée.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::annee::annee_demandee;
use crate::calcul::{Nature, RegleAbsence, RegleRepechage};
use crate::configuration::{
    ECRITURE, LECTURE, annee_modifiable, pourcentage, reference, verifier_portee, version_requise,
};
use crate::saisie::afficher;

/// Maximum d'une catégorie au bulletin (`numeric(6,2)`).
const MAXIMUM_ADMIS: Decimal = Decimal::from_parts(999_999, 0, 0, false, 2);

/// Maxima de référence (domain-model § 10.8) : travaux journaliers d'une
/// période et examen du semestre. `custom` laisse l'école choisir.
fn maxima_de_reference(code: &str) -> Option<Option<(Decimal, Decimal)>> {
    match code {
        "10_10_20_40" => Some(Some((Decimal::from(10), Decimal::from(20)))),
        "20_20_40_80" => Some(Some((Decimal::from(20), Decimal::from(40)))),
        "custom" => Some(None),
        _ => None,
    }
}

#[derive(sqlx::FromRow)]
struct Bareme {
    id: Uuid,
    academic_year_id: Uuid,
    grade_id: Uuid,
    grade_name: String,
    section_id: Option<Uuid>,
    section_name: Option<String>,
    subject_id: Option<Uuid>,
    subject_name: Option<String>,
    pass_threshold: Decimal,
    maxima_scheme: String,
    absence_rule: String,
    remedial_enabled: bool,
    remedial_rule: String,
    remedial_max_percentage: Option<Decimal>,
    active: bool,
    version: i64,
    categories: Value,
    locked: bool,
    used_maxima: Value,
}

/// Évaluations publiées que couvre un barème `b`.
macro_rules! evaluations_couvertes {
    () => {
        "FROM evaluations e
         JOIN evaluation_categories k ON k.tenant_id = e.tenant_id AND k.id = e.category_id
         JOIN academic_periods p ON p.tenant_id = e.tenant_id AND p.id = e.period_id
         JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
         JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
         JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         WHERE e.tenant_id = b.tenant_id AND e.status = 'published'
           AND e.academic_year_id = b.academic_year_id AND c.grade_id = b.grade_id
           AND (b.section_id IS NULL OR c.section_id = b.section_id)
           AND (b.subject_id IS NULL OR o.subject_id = b.subject_id)"
    };
}

/// `locked` : des notes publiées dépendent de ce barème. `used_maxima` : les
/// catégories et périodes (le semestre, pour un examen) où elles sont.
macro_rules! sql_baremes {
    ($suite:literal) => {
        concat!(
            "SELECT b.id, b.academic_year_id, b.grade_id, g.name AS grade_name, b.section_id,
                    s.name AS section_name, b.subject_id, m.name AS subject_name,
                    b.pass_threshold, b.maxima_scheme, b.absence_rule, b.remedial_enabled,
                    b.remedial_rule, b.remedial_max_percentage, b.active, b.version,
                    coalesce((SELECT jsonb_agg(jsonb_build_object(
                                  'category_id', k.id, 'code', k.code, 'name', k.name,
                                  'kind', k.kind, 'max_score', w.max_score::text,
                                  'sequence', w.sequence, 'period_maxima', coalesce(
                                      (SELECT jsonb_agg(jsonb_build_object(
                                                  'period_id', x.period_id,
                                                  'max_score', x.max_score::text)
                                              ORDER BY q.start_date, x.period_id)
                                       FROM category_period_maxima x
                                       JOIN academic_periods q
                                         ON q.tenant_id = x.tenant_id AND q.id = x.period_id
                                       WHERE x.tenant_id = w.tenant_id
                                         AND x.assessment_scheme_id = w.assessment_scheme_id
                                         AND x.category_id = w.category_id), '[]'::jsonb))
                              ORDER BY w.sequence, k.sequence, k.code)
                              FROM category_weights w
                              JOIN evaluation_categories k
                                ON k.tenant_id = w.tenant_id AND k.id = w.category_id
                              WHERE w.tenant_id = b.tenant_id AND w.assessment_scheme_id = b.id),
                             '[]'::jsonb) AS categories,
                    EXISTS (SELECT 1 ",
            evaluations_couvertes!(),
            ") AS locked,
                    coalesce((SELECT jsonb_agg(DISTINCT jsonb_build_object(
                                  'category_id', e.category_id,
                                  'period_id', CASE WHEN k.kind = 'continuous' THEN p.id
                                                    ELSE coalesce(p.parent_period_id, p.id) END))
                              ",
            evaluations_couvertes!(),
            "), '[]'::jsonb) AS used_maxima
             FROM assessment_schemes b
             JOIN grades g ON g.tenant_id = b.tenant_id AND g.id = b.grade_id
             LEFT JOIN sections s ON s.tenant_id = b.tenant_id AND s.id = b.section_id
             LEFT JOIN subjects m ON m.tenant_id = b.tenant_id AND m.id = b.subject_id
             WHERE b.tenant_id = $1 ",
            $suite
        )
    };
}

impl Bareme {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "academic_year_id": self.academic_year_id,
            "grade": reference(Some(self.grade_id), Some(&self.grade_name)),
            "section": reference(self.section_id, self.section_name.as_deref()),
            "subject": reference(self.subject_id, self.subject_name.as_deref()),
            "pass_threshold": self.pass_threshold,
            "maxima_scheme": self.maxima_scheme,
            "absence_rule": self.absence_rule,
            "remedial_enabled": self.remedial_enabled,
            "remedial_rule": self.remedial_rule,
            "remedial_max_percentage": self.remedial_max_percentage,
            "active": self.active,
            "categories": self.categories,
            "locked": self.locked,
            "used_maxima": self.used_maxima,
            "version": self.version,
        })
    }

    fn trace(&self) -> Value {
        json!({
            "grade": self.grade_name, "section": self.section_name, "subject": self.subject_name,
            "pass_threshold": self.pass_threshold, "maxima_scheme": self.maxima_scheme,
            "absence_rule": self.absence_rule, "remedial_enabled": self.remedial_enabled,
            "remedial_rule": self.remedial_rule,
            "remedial_max_percentage": self.remedial_max_percentage, "active": self.active,
            "categories": self.categories,
        })
    }

    /// Maxima hors repêchage, comparables à ceux d'une saisie.
    fn maxima(&self) -> BTreeSet<(Uuid, Decimal)> {
        self.categories
            .as_array()
            .into_iter()
            .flatten()
            .filter(|categorie| categorie["kind"] != Nature::Repechage.code())
            .filter_map(|categorie| {
                let id = categorie["category_id"].as_str()?.parse().ok()?;
                let maximum: Decimal = categorie["max_score"].as_str()?.parse().ok()?;
                Some((id, maximum.normalize()))
            })
            .collect()
    }

    /// Maxima propres à une période.
    fn exceptions(&self) -> Exceptions {
        let liste = |valeur: &Value| valeur.as_array().cloned().unwrap_or_default();
        liste(&self.categories)
            .iter()
            .flat_map(|categorie| {
                liste(&categorie["period_maxima"])
                    .into_iter()
                    .filter_map(|propre| {
                        let cle = cle_exception(&categorie["category_id"], &propre["period_id"])?;
                        let maximum: Decimal = propre["max_score"].as_str()?.parse().ok()?;
                        Some((cle, maximum.normalize()))
                    })
            })
            .collect()
    }

    /// Une exception qui change là où des notes sont publiées réécrirait des
    /// résultats déjà lus.
    fn exiger_periodes_libres(&self, nouvelles: &Exceptions) -> Result<(), ErreurApi> {
        let actuelles = self.exceptions();
        let changees = self
            .used_maxima
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|utilise| cle_exception(&utilise["category_id"], &utilise["period_id"]))
            .any(|cle| actuelles.get(&cle) != nouvelles.get(&cle));
        if changees {
            return Err(ErreurApi::conflit(
                "SCHEME_LOCKED",
                "Des notes sont déjà publiées dans cette période : son maximum ne change plus.",
            ));
        }
        Ok(())
    }
}

/// Maximum propre à une période, par catégorie et période.
type Exceptions = BTreeMap<(Uuid, Uuid), Decimal>;

fn cle_exception(categorie: &Value, periode: &Value) -> Option<(Uuid, Uuid)> {
    Some((
        categorie.as_str()?.parse().ok()?,
        periode.as_str()?.parse().ok()?,
    ))
}

async fn relire(op: &mut Operation<'_>, id: Uuid) -> Result<Bareme, ErreurApi> {
    sqlx::query_as(sql_baremes!("AND b.id = $2"))
        .bind(op.acteur.tenant_id())
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Barème introuvable."))
}

#[derive(Deserialize)]
pub struct Filtres {
    year_id: Option<Uuid>,
    grade_id: Option<Uuid>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let annee = annee_demandee(&mut op, filtres.year_id).await?;
    let baremes: Vec<Bareme> = sqlx::query_as(sql_baremes!(
        "AND b.academic_year_id = $2 AND ($3::uuid IS NULL OR b.grade_id = $3)
         ORDER BY g.sequence, g.name, s.name NULLS FIRST, m.name NULLS FIRST, b.id"
    ))
    .bind(acteur.tenant_id())
    .bind(annee)
    .bind(filtres.grade_id)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = baremes.iter().map(Bareme::json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Deserialize)]
pub struct Saisie {
    academic_year_id: Option<Uuid>,
    grade_id: Uuid,
    section_id: Option<Uuid>,
    subject_id: Option<Uuid>,
    pass_threshold: Decimal,
    maxima_scheme: String,
    absence_rule: String,
    #[serde(default)]
    remedial_enabled: bool,
    remedial_rule: Option<String>,
    /// Absent : inchangé. `null` : aucune règle d'éligibilité.
    #[serde(default, deserialize_with = "renseigne")]
    remedial_max_percentage: Option<Option<Decimal>>,
    active: Option<bool>,
    categories: Vec<Maximum>,
    version: Option<i64>,
}

/// Distingue un champ absent (`None`) d'un champ envoyé à `null`.
fn renseigne<'de, D: Deserializer<'de>>(lecteur: D) -> Result<Option<Option<Decimal>>, D::Error> {
    Option::<Decimal>::deserialize(lecteur).map(Some)
}

#[derive(Deserialize)]
struct Maximum {
    category_id: Uuid,
    max_score: Decimal,
    /// Périodes ou semestres dont le maximum diffère. Absent : inchangé.
    period_maxima: Option<Vec<MaximumDePeriode>>,
}

#[derive(Deserialize)]
struct MaximumDePeriode {
    period_id: Uuid,
    max_score: Decimal,
}

fn maximum_admis(maximum: Decimal) -> bool {
    maximum > Decimal::ZERO && maximum <= MAXIMUM_ADMIS && maximum.normalize().scale() <= 2
}

/// Période de l'année, et ce qui la contient ou qu'elle contient.
#[derive(sqlx::FromRow)]
struct PeriodeDeLAnnee {
    id: Uuid,
    interne: bool,
    a_des_periodes: bool,
}

async fn periodes_de_l_annee(
    op: &mut Operation<'_>,
    annee: Uuid,
) -> Result<Vec<PeriodeDeLAnnee>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.parent_period_id IS NOT NULL AS interne,
                EXISTS (SELECT 1 FROM academic_periods f
                        WHERE f.tenant_id = p.tenant_id AND f.parent_period_id = p.id)
                    AS a_des_periodes
         FROM academic_periods p WHERE p.tenant_id = $1 AND p.academic_year_id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(annee)
    .fetch_all(&mut **op)
    .await?)
}

/// Exceptions demandées, contrôlées. Un maximum égal à celui de l'année n'en est
/// pas une ; une catégorie qui n'en parle pas garde les siennes.
fn lire_exceptions(
    saisie: &Saisie,
    natures: &[(Uuid, String)],
    periodes: &[PeriodeDeLAnnee],
    avant: &Exceptions,
) -> Result<Exceptions, ErreurApi> {
    let mut erreurs = Vec::new();
    let mut exceptions = Exceptions::new();
    let mut vues = BTreeSet::new();
    for (rang, categorie) in saisie.categories.iter().enumerate() {
        let id = categorie.category_id;
        let Some(propres) = &categorie.period_maxima else {
            exceptions.extend(
                avant
                    .iter()
                    .filter(|((voulue, _), maximum)| {
                        *voulue == id && **maximum != categorie.max_score.normalize()
                    })
                    .map(|(cle, maximum)| (*cle, *maximum)),
            );
            continue;
        };
        let nature = natures
            .iter()
            .find(|(connue, _)| *connue == id)
            .and_then(|(_, nature)| Nature::lire(nature));
        for (position, propre) in propres.iter().enumerate() {
            let champ = format!("categories[{rang}].period_maxima[{position}]");
            let periode = periodes.iter().find(|p| p.id == propre.period_id);
            let refus = match (nature, periode) {
                (Some(Nature::Repechage), _) => Some("le repêchage suit le maximum de l'examen."),
                (_, None) => Some("cette période n'appartient pas à l'année du barème."),
                (Some(Nature::Continu), Some(periode)) if periode.a_des_periodes => Some(
                    "choisissez une période à l'intérieur : les travaux journaliers s'y rattachent.",
                ),
                (Some(Nature::Examen), Some(periode)) if periode.interne => Some(
                    "choisissez la partie entière de l'année : l'examen vaut pour toutes ses périodes.",
                ),
                _ => None,
            };
            if let Some(refus) = refus {
                erreurs.push(format!("{champ}.period_id : {refus}"));
            }
            if !maximum_admis(propre.max_score) {
                erreurs.push(format!(
                    "{champ}.max_score : indiquez un maximum supérieur à zéro, avec deux décimales au plus."
                ));
            }
            let maximum = propre.max_score.normalize();
            if !vues.insert((id, propre.period_id)) {
                erreurs.push(format!(
                    "{champ}.period_id : cette période figure deux fois."
                ));
            } else if maximum != categorie.max_score.normalize() {
                exceptions.insert((id, propre.period_id), maximum);
            }
        }
    }
    if erreurs.is_empty() {
        Ok(exceptions)
    } else {
        Err(ErreurApi::validation(erreurs))
    }
}

/// Somme des maxima d'une nature.
fn somme(categories: &[(Nature, &Maximum)], nature: Nature) -> Decimal {
    categories
        .iter()
        .filter(|(n, _)| *n == nature)
        .map(|(_, categorie)| categorie.max_score)
        .sum()
}

/// Vérifie la cohérence des maxima. `natures` : catégories actives de l'année.
fn verifier(saisie: &Saisie, natures: &[(Uuid, String)]) -> Result<(), ErreurApi> {
    let mut erreurs = Vec::new();
    pourcentage("pass_threshold", saisie.pass_threshold, &mut erreurs);
    let reference = maxima_de_reference(&saisie.maxima_scheme);
    if reference.is_none() {
        erreurs.push("maxima_scheme : choisissez un barème proposé ou personnalisé.".to_string());
    }
    if RegleAbsence::lire(&saisie.absence_rule).is_none() {
        erreurs.push("absence_rule : choisissez le traitement des absences.".to_string());
    }
    if saisie
        .remedial_rule
        .as_deref()
        .is_some_and(|regle| RegleRepechage::lire(regle).is_none())
    {
        erreurs.push("remedial_rule : choisissez une règle de repêchage.".to_string());
    }
    if let Some(Some(seuil)) = saisie.remedial_max_percentage {
        pourcentage("remedial_max_percentage", seuil, &mut erreurs);
        if seuil.is_zero() {
            erreurs.push(
                "remedial_max_percentage : zéro n'ouvrirait le repêchage à personne ; laissez vide pour l'ouvrir à tous."
                    .to_string(),
            );
        }
    }
    let mut vues = BTreeSet::new();
    let mut categories = Vec::new();
    for (rang, categorie) in saisie.categories.iter().enumerate() {
        let nature = natures
            .iter()
            .find(|(id, _)| *id == categorie.category_id)
            .and_then(|(_, nature)| Nature::lire(nature));
        match nature {
            Some(nature) if vues.insert(categorie.category_id) => {
                categories.push((nature, categorie));
            }
            Some(_) => erreurs.push(format!(
                "categories[{rang}].category_id : cette catégorie figure deux fois."
            )),
            None => erreurs.push(format!(
                "categories[{rang}].category_id : choisissez une catégorie active de l'année."
            )),
        }
        if !maximum_admis(categorie.max_score) {
            erreurs.push(format!(
                "categories[{rang}].max_score : indiquez un maximum supérieur à zéro, avec deux décimales au plus."
            ));
        }
    }
    let (continu, examen, repechage) = (
        somme(&categories, Nature::Continu),
        somme(&categories, Nature::Examen),
        somme(&categories, Nature::Repechage),
    );
    if erreurs.is_empty() {
        if let Some(Some((attendu_continu, attendu_examen))) = reference {
            for (nom, total, attendu) in [
                ("des travaux journaliers", continu, attendu_continu),
                ("de l'examen", examen, attendu_examen),
            ] {
                if total != attendu {
                    erreurs.push(format!(
                        "categories : la somme des maxima {nom} doit être {} dans ce barème ; elle vaut {}.",
                        afficher(attendu),
                        afficher(total)
                    ));
                }
            }
        } else if continu + examen == Decimal::ZERO {
            erreurs.push(
                "categories : donnez un maximum aux travaux journaliers ou à l'examen.".to_string(),
            );
        }
        // Le repêchage remplace l'examen : même maximum, total inchangé.
        let remplace = if examen > Decimal::ZERO {
            examen
        } else {
            continu
        };
        if saisie.remedial_enabled && repechage != remplace {
            erreurs.push(format!(
                "categories : le repêchage remplace l'examen, son maximum doit être {}.",
                afficher(remplace)
            ));
        }
        if !saisie.remedial_enabled && repechage > Decimal::ZERO {
            erreurs.push(
                "remedial_enabled : activez le repêchage pour lui donner un maximum.".to_string(),
            );
        }
    }
    if erreurs.is_empty() {
        Ok(())
    } else {
        Err(ErreurApi::validation(erreurs))
    }
}

async fn natures_de_l_annee(
    op: &mut Operation<'_>,
    annee: Uuid,
) -> Result<Vec<(Uuid, String)>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT id, kind FROM evaluation_categories
         WHERE tenant_id = $1 AND academic_year_id = $2 AND active",
    )
    .bind(op.acteur.tenant_id())
    .bind(annee)
    .fetch_all(&mut **op)
    .await?)
}

async fn enregistrer_maxima(
    op: &mut Operation<'_>,
    bareme: Uuid,
    categories: &[(Uuid, Decimal)],
    exceptions: &Exceptions,
) -> Result<(), ErreurApi> {
    let tenant = op.acteur.tenant_id();
    for ordre in [
        "DELETE FROM category_period_maxima WHERE tenant_id = $1 AND assessment_scheme_id = $2",
        "DELETE FROM category_weights WHERE tenant_id = $1 AND assessment_scheme_id = $2",
    ] {
        sqlx::query(ordre)
            .bind(tenant)
            .bind(bareme)
            .execute(&mut **op)
            .await?;
    }
    let ids: Vec<Uuid> = categories.iter().map(|(id, _)| *id).collect();
    let maxima: Vec<Decimal> = categories.iter().map(|(_, maximum)| *maximum).collect();
    sqlx::query(
        "INSERT INTO category_weights
             (id, tenant_id, assessment_scheme_id, category_id, max_score, sequence)
         SELECT gen_random_uuid(), $1, $2, x.categorie, x.maximum, x.rang::int
         FROM unnest($3::uuid[], $4::numeric[]) WITH ORDINALITY AS x(categorie, maximum, rang)",
    )
    .bind(tenant)
    .bind(bareme)
    .bind(&ids)
    .bind(&maxima)
    .execute(&mut **op)
    .await?;
    let (mut ids, mut periodes, mut maxima) = (Vec::new(), Vec::new(), Vec::new());
    for ((categorie, periode), maximum) in exceptions {
        ids.push(*categorie);
        periodes.push(*periode);
        maxima.push(*maximum);
    }
    sqlx::query(
        "INSERT INTO category_period_maxima
             (id, tenant_id, assessment_scheme_id, category_id, period_id, max_score)
         SELECT gen_random_uuid(), $1, $2, x.categorie, x.periode, x.maximum
         FROM unnest($3::uuid[], $4::uuid[], $5::numeric[]) AS x(categorie, periode, maximum)",
    )
    .bind(tenant)
    .bind(bareme)
    .bind(&ids)
    .bind(&periodes)
    .bind(&maxima)
    .execute(&mut **op)
    .await?;
    Ok(())
}

const BAREME_PRIS: &[(&str, &str, &str)] = &[(
    "assessment_schemes_unique",
    "SCHEME_EXISTS",
    "Un barème existe déjà pour ce grade, cette section et cette matière.",
)];

fn bareme_verrouille() -> ErreurApi {
    ErreurApi::conflit(
        "SCHEME_LOCKED",
        "Des notes publiées dépendent de ce barème : ses maxima, son seuil et ses règles ne peuvent plus changer. Seul le repêchage peut encore être activé.",
    )
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let annee = annee_modifiable(&mut op, saisie.academic_year_id).await?;
    let natures = natures_de_l_annee(&mut op, annee).await?;
    verifier(&saisie, &natures)?;
    let periodes = periodes_de_l_annee(&mut op, annee).await?;
    let exceptions = lire_exceptions(&saisie, &natures, &periodes, &Exceptions::new())?;
    verifier_portee(
        &mut op,
        Some(saisie.grade_id),
        saisie.section_id,
        saisie.subject_id,
    )
    .await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO assessment_schemes
             (id, tenant_id, academic_year_id, grade_id, section_id, subject_id, pass_threshold,
              maxima_scheme, absence_rule, remedial_enabled, remedial_rule, active,
              remedial_max_percentage)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee)
    .bind(saisie.grade_id)
    .bind(saisie.section_id)
    .bind(saisie.subject_id)
    .bind(saisie.pass_threshold)
    .bind(&saisie.maxima_scheme)
    .bind(&saisie.absence_rule)
    .bind(saisie.remedial_enabled)
    .bind(saisie.remedial_rule.as_deref().unwrap_or("best"))
    .bind(saisie.active.unwrap_or(true))
    .bind(saisie.remedial_max_percentage.flatten())
    .execute(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, BAREME_PRIS))?;
    let maxima: Vec<(Uuid, Decimal)> = saisie
        .categories
        .iter()
        .map(|categorie| (categorie.category_id, categorie.max_score))
        .collect();
    enregistrer_maxima(&mut op, id, &maxima, &exceptions).await?;
    let cree = relire(&mut op, id).await?;
    // Un barème plus précis changerait des résultats déjà publiés.
    if cree.locked && cree.active {
        return Err(bareme_verrouille());
    }
    op.auditer(
        "grading.scheme_saved",
        "assessment_scheme",
        Some(id),
        None,
        Some(&cree.trace()),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(cree.json())).into_response())
}

/// Modifications qu'interdit un barème déjà utilisé.
fn change_le_passe(avant: &Bareme, saisie: &Saisie, natures: &[(Uuid, String)]) -> bool {
    let maxima: BTreeSet<(Uuid, Decimal)> = saisie
        .categories
        .iter()
        .filter(|categorie| {
            natures.iter().any(|(id, nature)| {
                *id == categorie.category_id && nature != Nature::Repechage.code()
            })
        })
        .map(|categorie| (categorie.category_id, categorie.max_score.normalize()))
        .collect();
    avant.pass_threshold != saisie.pass_threshold
        || avant.maxima_scheme != saisie.maxima_scheme
        || avant.absence_rule != saisie.absence_rule
        || avant.grade_id != saisie.grade_id
        || avant.section_id != saisie.section_id
        || avant.subject_id != saisie.subject_id
        || avant.active != saisie.active.unwrap_or(avant.active)
        || avant.maxima() != maxima
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let version = version_requise(saisie.version)?;
    let avant = relire(&mut op, id).await?;
    annee_modifiable(&mut op, Some(avant.academic_year_id)).await?;
    let natures = natures_de_l_annee(&mut op, avant.academic_year_id).await?;
    verifier(&saisie, &natures)?;
    let periodes = periodes_de_l_annee(&mut op, avant.academic_year_id).await?;
    let exceptions = lire_exceptions(&saisie, &natures, &periodes, &avant.exceptions())?;
    verifier_portee(
        &mut op,
        Some(saisie.grade_id),
        saisie.section_id,
        saisie.subject_id,
    )
    .await?;
    let regle = saisie
        .remedial_rule
        .clone()
        .unwrap_or_else(|| avant.remedial_rule.clone());
    let eligibilite = saisie
        .remedial_max_percentage
        .unwrap_or(avant.remedial_max_percentage);
    if avant.locked {
        let repechage_change = avant.remedial_enabled != saisie.remedial_enabled
            || avant.remedial_rule != regle
            || avant.remedial_max_percentage != eligibilite;
        if change_le_passe(&avant, &saisie, &natures)
            || (repechage_change && repechage_publie(&mut op, &avant).await?)
        {
            return Err(bareme_verrouille());
        }
        avant.exiger_periodes_libres(&exceptions)?;
    }
    let modifies = sqlx::query(
        "UPDATE assessment_schemes
         SET grade_id = $4, section_id = $5, subject_id = $6, pass_threshold = $7,
             maxima_scheme = $8, absence_rule = $9, remedial_enabled = $10, remedial_rule = $11,
             active = coalesce($12, active), remedial_max_percentage = $13, updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(version)
    .bind(saisie.grade_id)
    .bind(saisie.section_id)
    .bind(saisie.subject_id)
    .bind(saisie.pass_threshold)
    .bind(&saisie.maxima_scheme)
    .bind(&saisie.absence_rule)
    .bind(saisie.remedial_enabled)
    .bind(&regle)
    .bind(saisie.active)
    .bind(eligibilite)
    .execute(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, BAREME_PRIS))?
    .rows_affected();
    if modifies == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let maxima: Vec<(Uuid, Decimal)> = saisie
        .categories
        .iter()
        .map(|categorie| (categorie.category_id, categorie.max_score))
        .collect();
    enregistrer_maxima(&mut op, id, &maxima, &exceptions).await?;
    let apres = relire(&mut op, id).await?;
    if apres.locked && !avant.locked {
        // La nouvelle portée couvre des notes déjà publiées.
        return Err(bareme_verrouille());
    }
    op.auditer(
        "grading.scheme_saved",
        "assessment_scheme",
        Some(id),
        Some(&avant.trace()),
        Some(&apres.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres.json()).into_response())
}

/// Un repêchage déjà publié fige aussi sa règle.
async fn repechage_publie(op: &mut Operation<'_>, bareme: &Bareme) -> Result<bool, ErreurApi> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM evaluations e
             JOIN evaluation_categories k ON k.tenant_id = e.tenant_id AND k.id = e.category_id
             JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
             JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             WHERE e.tenant_id = $1 AND e.status = 'published' AND k.kind = 'remedial'
               AND e.academic_year_id = $2 AND c.grade_id = $3
               AND ($4::uuid IS NULL OR c.section_id = $4)
               AND ($5::uuid IS NULL OR o.subject_id = $5))",
    )
    .bind(op.acteur.tenant_id())
    .bind(bareme.academic_year_id)
    .bind(bareme.grade_id)
    .bind(bareme.section_id)
    .bind(bareme.subject_id)
    .fetch_one(&mut **op)
    .await?)
}

#[derive(Deserialize)]
pub struct Copie {
    grade_ids: Vec<Uuid>,
}

/// `POST /assessment/schemes/{id}/duplicate` : applique les mêmes règles à
/// d'autres grades, en une fois. Un grade qui a déjà son barème est refusé.
pub async fn dupliquer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(copie): Corps<Copie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let modele = relire(&mut op, id).await?;
    annee_modifiable(&mut op, Some(modele.academic_year_id)).await?;
    let grades: BTreeSet<Uuid> = copie.grade_ids.into_iter().collect();
    if grades.is_empty() || grades.len() > 50 {
        return Err(ErreurApi::validation(vec![
            "grade_ids : choisissez de 1 à 50 grades.".to_string(),
        ]));
    }
    let grades: Vec<Uuid> = grades.into_iter().collect();
    let tenant = acteur.tenant_id();
    let connus: i64 =
        sqlx::query_scalar("SELECT count(*) FROM grades WHERE tenant_id = $1 AND id = ANY($2)")
            .bind(tenant)
            .bind(&grades)
            .fetch_one(&mut *op)
            .await?;
    if usize::try_from(connus).ok() != Some(grades.len()) {
        return Err(ErreurApi::validation(vec![
            "grade_ids : un grade est introuvable.".to_string(),
        ]));
    }
    // La section du modèle n'existe pas forcément dans les autres grades : la
    // copie vaut pour tout le grade.
    let copies: Vec<Uuid> = sqlx::query_scalar(
        "INSERT INTO assessment_schemes
             (id, tenant_id, academic_year_id, grade_id, section_id, subject_id, pass_threshold,
              maxima_scheme, absence_rule, remedial_enabled, remedial_rule,
              remedial_max_percentage, active)
         SELECT gen_random_uuid(), b.tenant_id, b.academic_year_id, x.grade, NULL, b.subject_id,
                b.pass_threshold, b.maxima_scheme, b.absence_rule, b.remedial_enabled,
                b.remedial_rule, b.remedial_max_percentage, true
         FROM assessment_schemes b CROSS JOIN unnest($3::uuid[]) AS x(grade)
         WHERE b.tenant_id = $1 AND b.id = $2
         RETURNING id",
    )
    .bind(tenant)
    .bind(id)
    .bind(&grades)
    .fetch_all(&mut *op)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[(
                "assessment_schemes_unique",
                "SCHEME_EXISTS",
                "Un des grades choisis a déjà son barème : retirez-le de la sélection.",
            )],
        )
    })?;
    sqlx::query(
        "INSERT INTO category_weights
             (id, tenant_id, assessment_scheme_id, category_id, max_score, weight, sequence)
         SELECT gen_random_uuid(), w.tenant_id, x.copie, w.category_id, w.max_score, w.weight,
                w.sequence
         FROM category_weights w CROSS JOIN unnest($3::uuid[]) AS x(copie)
         WHERE w.tenant_id = $1 AND w.assessment_scheme_id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(&copies)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "INSERT INTO category_period_maxima
             (id, tenant_id, assessment_scheme_id, category_id, period_id, max_score)
         SELECT gen_random_uuid(), m.tenant_id, x.copie, m.category_id, m.period_id, m.max_score
         FROM category_period_maxima m CROSS JOIN unnest($3::uuid[]) AS x(copie)
         WHERE m.tenant_id = $1 AND m.assessment_scheme_id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(&copies)
    .execute(&mut *op)
    .await?;
    let crees: Vec<Bareme> = sqlx::query_as(sql_baremes!(
        "AND b.id = ANY($2) ORDER BY g.sequence, g.name"
    ))
    .bind(tenant)
    .bind(&copies)
    .fetch_all(&mut *op)
    .await?;
    if crees.iter().any(|bareme| bareme.locked) {
        return Err(bareme_verrouille());
    }
    for bareme in &crees {
        op.auditer(
            "grading.scheme_saved",
            "assessment_scheme",
            Some(bareme.id),
            None,
            Some(&bareme.trace()),
        )
        .await?;
    }
    op.valider().await?;
    let items: Vec<Value> = crees.iter().map(Bareme::json).collect();
    Ok((StatusCode::CREATED, Json(json!({ "items": items }))).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(texte: &str) -> Decimal {
        texte.parse().expect("décimal")
    }

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn natures() -> Vec<(Uuid, String)> {
        vec![
            (id(1), "continuous".into()),
            (id(2), "continuous".into()),
            (id(3), "exam".into()),
            (id(4), "remedial".into()),
        ]
    }

    fn saisie(bareme: &str, maxima: &[(u128, &str)], repechage: bool) -> Saisie {
        Saisie {
            academic_year_id: None,
            grade_id: id(9),
            section_id: None,
            subject_id: None,
            pass_threshold: d("50"),
            maxima_scheme: bareme.into(),
            absence_rule: "exclude".into(),
            remedial_enabled: repechage,
            remedial_rule: None,
            remedial_max_percentage: None,
            active: None,
            categories: maxima
                .iter()
                .map(|(categorie, maximum)| Maximum {
                    category_id: id(*categorie),
                    max_score: d(maximum),
                    period_maxima: None,
                })
                .collect(),
            version: None,
        }
    }

    #[test]
    fn la_somme_des_maxima_suit_le_bareme_choisi() {
        for (bareme, maxima, valide) in [
            ("10_10_20_40", &[(1, "10"), (3, "20")][..], true),
            ("10_10_20_40", &[(1, "4"), (2, "6"), (3, "20")][..], true),
            ("10_10_20_40", &[(1, "10"), (2, "10"), (3, "20")][..], false),
            ("20_20_40_80", &[(1, "20"), (3, "40")][..], true),
            ("20_20_40_80", &[(1, "20"), (3, "20")][..], false),
            ("custom", &[(1, "15"), (3, "55.5")][..], true),
            ("custom", &[(1, "20")][..], true),
            ("custom", &[][..], false),
            ("custom", &[(1, "0")][..], false),
            ("custom", &[(1, "10"), (1, "10")][..], false),
            ("custom", &[(8, "10")][..], false),
            ("autre", &[(1, "10")][..], false),
        ] {
            assert_eq!(
                verifier(&saisie(bareme, maxima, false), &natures()).is_ok(),
                valide,
                "{bareme} {maxima:?}"
            );
        }
    }

    #[test]
    fn un_maximum_de_periode_suit_la_nature_de_sa_categorie() {
        let periodes = [(11, true, false), (12, true, false), (21, false, true)].map(
            |(periode, interne, a_des_periodes)| PeriodeDeLAnnee {
                id: id(periode),
                interne,
                a_des_periodes,
            },
        );
        let lire = |categorie: usize, propres: &[(u128, &str)]| {
            let mut saisie = saisie("custom", &[(1, "10"), (3, "20"), (4, "20")], true);
            saisie.categories[categorie].period_maxima = Some(
                propres
                    .iter()
                    .map(|(periode, maximum)| MaximumDePeriode {
                        period_id: id(*periode),
                        max_score: d(maximum),
                    })
                    .collect(),
            );
            lire_exceptions(&saisie, &natures(), &periodes, &Exceptions::new())
        };
        // TJ2 sur 20 ; TJ1 au maximum de l'année n'est pas une exception.
        let admises = lire(0, &[(11, "10.00"), (12, "20")]).expect("maxima admis");
        assert_eq!(admises, BTreeMap::from([((id(1), id(12)), d("20"))]));
        assert!(lire(1, &[(21, "40")]).is_ok(), "examen du semestre");
        for (categorie, propres) in [
            (0, &[(21, "20")][..]),
            (0, &[(99, "20")][..]),
            (0, &[(12, "0")][..]),
            (0, &[(12, "20"), (12, "30")][..]),
            (1, &[(11, "40")][..]),
            (2, &[(21, "40")][..]),
        ] {
            assert!(lire(categorie, propres).is_err(), "{categorie} {propres:?}");
        }
    }

    #[test]
    fn le_repechage_a_le_maximum_de_l_examen_et_doit_etre_active() {
        let avec = &[(1, "10"), (3, "20"), (4, "20")][..];
        assert!(verifier(&saisie("10_10_20_40", avec, true), &natures()).is_ok());
        assert!(verifier(&saisie("10_10_20_40", avec, false), &natures()).is_err());
        let autre = &[(1, "10"), (3, "20"), (4, "10")][..];
        assert!(verifier(&saisie("10_10_20_40", autre, true), &natures()).is_err());
        let sans = &[(1, "10"), (3, "20")][..];
        assert!(verifier(&saisie("10_10_20_40", sans, true), &natures()).is_err());
    }
}
