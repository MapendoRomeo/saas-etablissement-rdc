//! Règles de décision : seuils, conditions par cours et libellés choisis par
//! l'école (DM-INV-045).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::annee::annee_demandee;
use crate::configuration::{
    ECRITURE, LECTURE, NOM_MAX, ParAnnee, annee_modifiable, pourcentage, reference, texte,
    verifier_portee, version_requise,
};

#[derive(sqlx::FromRow)]
struct RegleDecision {
    id: Uuid,
    academic_year_id: Uuid,
    grade_id: Option<Uuid>,
    grade_name: Option<String>,
    section_id: Option<Uuid>,
    section_name: Option<String>,
    name: String,
    pass_percentage: Decimal,
    conditions: Value,
    decision_labels: Value,
    active: bool,
    version: i64,
}

impl RegleDecision {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "academic_year_id": self.academic_year_id,
            "grade": reference(self.grade_id, self.grade_name.as_deref()),
            "section": reference(self.section_id, self.section_name.as_deref()),
            "name": self.name,
            "pass_percentage": self.pass_percentage,
            "conditions": self.conditions,
            "decision_labels": self.decision_labels,
            "active": self.active,
            "version": self.version,
        })
    }

    fn trace(&self) -> Value {
        json!({
            "name": self.name, "grade": self.grade_name, "section": self.section_name,
            "pass_percentage": self.pass_percentage, "conditions": self.conditions,
            "decision_labels": self.decision_labels, "active": self.active,
        })
    }
}

macro_rules! sql_regles {
    ($suite:literal) => {
        concat!(
            "SELECT r.id, r.academic_year_id, r.grade_id, g.name AS grade_name, r.section_id,
                    s.name AS section_name, r.name, r.pass_percentage, r.conditions,
                    r.decision_labels, r.active, r.version
             FROM decision_rules r
             LEFT JOIN grades g ON g.tenant_id = r.tenant_id AND g.id = r.grade_id
             LEFT JOIN sections s ON s.tenant_id = r.tenant_id AND s.id = r.section_id
             WHERE r.tenant_id = $1 ",
            $suite
        )
    };
}

async fn regle(op: &mut Operation<'_>, id: Uuid) -> Result<RegleDecision, ErreurApi> {
    sqlx::query_as(sql_regles!("AND r.id = $2"))
        .bind(op.acteur.tenant_id())
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Règle de décision introuvable."))
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<ParAnnee>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let annee = annee_demandee(&mut op, filtre.year_id).await?;
    let regles: Vec<RegleDecision> = sqlx::query_as(sql_regles!(
        "AND r.academic_year_id = $2
         ORDER BY g.sequence NULLS FIRST, g.name, s.name NULLS FIRST, r.name"
    ))
    .bind(acteur.tenant_id())
    .bind(annee)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = regles.iter().map(RegleDecision::json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Deserialize)]
pub struct SaisieRegle {
    academic_year_id: Option<Uuid>,
    grade_id: Option<Uuid>,
    section_id: Option<Uuid>,
    name: String,
    pass_percentage: Decimal,
    #[serde(default)]
    conditions: Conditions,
    decision_labels: Libelles,
    active: Option<bool>,
    version: Option<i64>,
}

/// Conditions par cours et zone de réussite conditionnelle, toutes facultatives.
#[derive(Debug, Default, Deserialize)]
struct Conditions {
    /// Un cours sous ce pourcentage est un échec.
    min_subject_percentage: Option<Decimal>,
    /// Nombre de cours en échec au-delà duquel l'élève ne réussit pas.
    max_failed_subjects: Option<i32>,
    /// Entre ce pourcentage et le seuil, la décision est conditionnelle.
    conditional_min_percentage: Option<Decimal>,
}

#[derive(Debug, Deserialize)]
struct Libelles {
    passed: String,
    failed: String,
    conditional: Option<String>,
}

struct RegleVerifiee {
    nom: String,
    conditions: Value,
    libelles: Value,
}

impl SaisieRegle {
    fn verifier(&self) -> Result<RegleVerifiee, ErreurApi> {
        let mut erreurs = Vec::new();
        let nom = texte("name", &self.name, NOM_MAX, &mut erreurs);
        pourcentage("pass_percentage", self.pass_percentage, &mut erreurs);
        let mut libelles = Map::new();
        for (cle, valeur) in [
            ("passed", Some(&self.decision_labels.passed)),
            ("failed", Some(&self.decision_labels.failed)),
            ("conditional", self.decision_labels.conditional.as_ref()),
        ] {
            let Some(valeur) = valeur.filter(|v| cle != "conditional" || !v.trim().is_empty())
            else {
                continue;
            };
            let libelle = texte(
                &format!("decision_labels.{cle}"),
                valeur,
                NOM_MAX,
                &mut erreurs,
            );
            libelles.insert(cle.to_string(), json!(libelle));
        }
        let mut conditions = Map::new();
        if let Some(seuil) = self.conditions.min_subject_percentage {
            pourcentage("conditions.min_subject_percentage", seuil, &mut erreurs);
            conditions.insert("min_subject_percentage".into(), json!(seuil));
        }
        if let Some(nombre) = self.conditions.max_failed_subjects {
            if !(0..=50).contains(&nombre) {
                erreurs.push(
                    "conditions.max_failed_subjects : indiquez un nombre entre 0 et 50."
                        .to_string(),
                );
            }
            if self.conditions.min_subject_percentage.is_none() {
                erreurs.push(
                    "conditions.min_subject_percentage : indiquez à partir de quel pourcentage un cours est réussi."
                        .to_string(),
                );
            }
            conditions.insert("max_failed_subjects".into(), json!(nombre));
        }
        if let Some(plancher) = self.conditions.conditional_min_percentage {
            pourcentage(
                "conditions.conditional_min_percentage",
                plancher,
                &mut erreurs,
            );
            if plancher >= self.pass_percentage {
                erreurs.push(
                    "conditions.conditional_min_percentage : ce plancher doit être inférieur au seuil de réussite."
                        .to_string(),
                );
            }
            if !libelles.contains_key("conditional") {
                erreurs.push(
                    "decision_labels.conditional : donnez un libellé à la décision conditionnelle."
                        .to_string(),
                );
            }
            conditions.insert("conditional_min_percentage".into(), json!(plancher));
        }
        if self.section_id.is_some() && self.grade_id.is_none() {
            erreurs.push("grade_id : choisissez le grade de cette section.".to_string());
        }
        if erreurs.is_empty() {
            Ok(RegleVerifiee {
                nom,
                conditions: Value::Object(conditions),
                libelles: Value::Object(libelles),
            })
        } else {
            Err(ErreurApi::validation(erreurs))
        }
    }
}

const REGLE_PRISE: &[(&str, &str, &str)] = &[(
    "decision_rules_unique",
    "DECISION_RULE_EXISTS",
    "Une règle existe déjà pour ce grade et cette section.",
)];

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieRegle>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let verifiee = saisie.verifier()?;
    let annee = annee_modifiable(&mut op, saisie.academic_year_id).await?;
    verifier_portee(&mut op, saisie.grade_id, saisie.section_id, None).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO decision_rules
             (id, tenant_id, academic_year_id, grade_id, section_id, name, pass_percentage,
              conditions, decision_labels, active)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee)
    .bind(saisie.grade_id)
    .bind(saisie.section_id)
    .bind(&verifiee.nom)
    .bind(saisie.pass_percentage)
    .bind(&verifiee.conditions)
    .bind(&verifiee.libelles)
    .bind(saisie.active.unwrap_or(true))
    .execute(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, REGLE_PRISE))?;
    let creee = regle(&mut op, id).await?;
    op.auditer(
        "grading.decision_rule_saved",
        "decision_rule",
        Some(id),
        None,
        Some(&creee.trace()),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(creee.json())).into_response())
}

/// Les bulletins publiés gardent la règle figée dans leur instantané : une
/// modification ne vaut que pour les suivants.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieRegle>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let verifiee = saisie.verifier()?;
    let avant = regle(&mut op, id).await?;
    annee_modifiable(&mut op, Some(avant.academic_year_id)).await?;
    verifier_portee(&mut op, saisie.grade_id, saisie.section_id, None).await?;
    let modifiees = sqlx::query(
        "UPDATE decision_rules
         SET grade_id = $4, section_id = $5, name = $6, pass_percentage = $7, conditions = $8,
             decision_labels = $9, active = coalesce($10, active), updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(version_requise(saisie.version)?)
    .bind(saisie.grade_id)
    .bind(saisie.section_id)
    .bind(&verifiee.nom)
    .bind(saisie.pass_percentage)
    .bind(&verifiee.conditions)
    .bind(&verifiee.libelles)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, REGLE_PRISE))?
    .rows_affected();
    if modifiees == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let apres = regle(&mut op, id).await?;
    op.auditer(
        "grading.decision_rule_saved",
        "decision_rule",
        Some(id),
        Some(&avant.trace()),
        Some(&apres.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres.json()).into_response())
}
