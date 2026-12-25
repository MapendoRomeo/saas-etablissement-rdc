//! Configuration de la notation (US-11-01) : contrôles communs et catégories
//! d'évaluation. Voir aussi [`crate::baremes`], [`crate::appreciations`] et
//! [`crate::decisions`].

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::annee::annee_demandee;
use crate::calcul::Nature;

/// Qui prépare des évaluations lit la configuration ; `tenant.settings.update`
/// seule la modifie.
pub const LECTURE: &[&str] = &[
    "tenant.settings.read",
    "tenant.settings.update",
    "exam.create",
];
pub const ECRITURE: &str = "tenant.settings.update";

pub const NOM_MAX: usize = 100;

#[derive(Deserialize)]
pub struct ParAnnee {
    pub year_id: Option<Uuid>,
}

/// Texte obligatoire nettoyé, ou une erreur sur son champ.
pub fn texte(champ: &str, valeur: &str, max: usize, erreurs: &mut Vec<String>) -> String {
    let valeur = valeur.trim();
    if valeur.is_empty() || valeur.chars().count() > max {
        erreurs.push(format!("{champ} : renseignez {max} caractères au plus."));
    }
    valeur.to_string()
}

pub fn pourcentage(champ: &str, valeur: Decimal, erreurs: &mut Vec<String>) {
    if valeur < Decimal::ZERO || valeur > Decimal::ONE_HUNDRED || valeur.normalize().scale() > 2 {
        erreurs.push(format!(
            "{champ} : indiquez un pourcentage entre 0 et 100, avec deux décimales au plus."
        ));
    }
}

pub fn reference(id: Option<Uuid>, nom: Option<&str>) -> Value {
    id.map_or(Value::Null, |id| json!({ "id": id, "name": nom }))
}

/// Noms des éléments désignés, en refusant ceux d'un autre établissement.
pub async fn verifier_portee(
    op: &mut Operation<'_>,
    grade: Option<Uuid>,
    section: Option<Uuid>,
    matiere: Option<Uuid>,
) -> Result<(), ErreurApi> {
    let (grade_connu, section_connue, matiere_connue): (bool, bool, bool) = sqlx::query_as(
        "SELECT $2::uuid IS NULL
                    OR EXISTS (SELECT 1 FROM grades WHERE tenant_id = $1 AND id = $2),
                $3::uuid IS NULL
                    OR EXISTS (SELECT 1 FROM grade_sections
                               WHERE tenant_id = $1 AND section_id = $3 AND grade_id = $2),
                $4::uuid IS NULL
                    OR EXISTS (SELECT 1 FROM subjects WHERE tenant_id = $1 AND id = $4)",
    )
    .bind(op.acteur.tenant_id())
    .bind(grade)
    .bind(section)
    .bind(matiere)
    .fetch_one(&mut **op)
    .await?;
    let erreurs: BTreeMap<&str, &str> = [
        (grade_connu, "grade_id", "grade introuvable."),
        (
            section_connue,
            "section_id",
            "cette section n'est pas ouverte dans ce grade.",
        ),
        (matiere_connue, "subject_id", "matière introuvable."),
    ]
    .into_iter()
    .filter(|(connu, _, _)| !connu)
    .map(|(_, champ, message)| (champ, message))
    .collect();
    if erreurs.is_empty() {
        Ok(())
    } else {
        Err(ErreurApi::validation(
            erreurs
                .iter()
                .map(|(champ, message)| format!("{champ} : {message}"))
                .collect(),
        ))
    }
}

#[derive(sqlx::FromRow)]
struct Categorie {
    id: Uuid,
    academic_year_id: Uuid,
    code: String,
    name: String,
    kind: String,
    sequence: i32,
    active: bool,
    version: i64,
    used: bool,
}

impl Categorie {
    fn json(&self) -> Value {
        json!({
            "id": self.id, "academic_year_id": self.academic_year_id, "code": self.code,
            "name": self.name, "kind": self.kind, "sequence": self.sequence,
            "active": self.active, "used": self.used, "version": self.version,
        })
    }

    fn trace(&self) -> Value {
        json!({
            "code": self.code, "name": self.name, "kind": self.kind, "sequence": self.sequence,
            "active": self.active,
        })
    }
}

macro_rules! sql_categories {
    ($suite:literal) => {
        concat!(
            "SELECT k.id, k.academic_year_id, k.code, k.name, k.kind, k.sequence, k.active,
                    k.version,
                    EXISTS (SELECT 1 FROM evaluations e
                            WHERE e.tenant_id = k.tenant_id AND e.category_id = k.id) AS used
             FROM evaluation_categories k WHERE k.tenant_id = $1 ",
            $suite
        )
    };
}

async fn categorie(op: &mut Operation<'_>, id: Uuid) -> Result<Categorie, ErreurApi> {
    sqlx::query_as(sql_categories!("AND k.id = $2"))
        .bind(op.acteur.tenant_id())
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Catégorie introuvable."))
}

pub async fn lister_categories(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<ParAnnee>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let annee = annee_demandee(&mut op, filtre.year_id).await?;
    let categories: Vec<Categorie> = sqlx::query_as(sql_categories!(
        "AND k.academic_year_id = $2 ORDER BY k.sequence, k.code"
    ))
    .bind(acteur.tenant_id())
    .bind(annee)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = categories.iter().map(Categorie::json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Deserialize)]
pub struct SaisieCategorie {
    academic_year_id: Option<Uuid>,
    code: String,
    name: String,
    kind: String,
    sequence: Option<i32>,
    active: Option<bool>,
    version: Option<i64>,
}

impl SaisieCategorie {
    fn verifier(&self) -> Result<(String, String, Nature), ErreurApi> {
        let mut erreurs = Vec::new();
        let code = self.code.trim().to_uppercase();
        let code_valide = (1..=20).contains(&code.len())
            && code
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        if !code_valide {
            erreurs.push(
                "code : 1 à 20 lettres sans accent, chiffres, tirets ou soulignés.".to_string(),
            );
        }
        let nom = texte("name", &self.name, NOM_MAX, &mut erreurs);
        if self.sequence.is_some_and(|rang| !(1..=99).contains(&rang)) {
            erreurs.push("sequence : indiquez un ordre entre 1 et 99.".to_string());
        }
        let nature = Nature::lire(&self.kind);
        if nature.is_none() {
            erreurs.push("kind : choisissez travaux journaliers, examen ou repêchage.".to_string());
        }
        match nature {
            Some(nature) if erreurs.is_empty() => Ok((code, nom, nature)),
            _ => Err(ErreurApi::validation(erreurs)),
        }
    }
}

const CODE_PRIS: &[(&str, &str, &str)] = &[(
    "evaluation_categories_code_unique",
    "CATEGORY_CODE_TAKEN",
    "Ce code est déjà utilisé par une autre catégorie de l'année.",
)];

pub async fn creer_categorie(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieCategorie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let (code, nom, nature) = saisie.verifier()?;
    let annee = annee_modifiable(&mut op, saisie.academic_year_id).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO evaluation_categories
             (id, tenant_id, academic_year_id, code, name, kind, sequence, active)
         VALUES ($1, $2, $3, $4, $5, $6,
                 coalesce($7, (SELECT coalesce(max(sequence), 0) + 1 FROM evaluation_categories
                               WHERE tenant_id = $2 AND academic_year_id = $3)), $8)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee)
    .bind(code)
    .bind(nom)
    .bind(nature.code())
    .bind(saisie.sequence)
    .bind(saisie.active.unwrap_or(true))
    .execute(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, CODE_PRIS))?;
    let creee = categorie(&mut op, id).await?;
    op.auditer(
        "grading.category_saved",
        "evaluation_category",
        Some(id),
        None,
        Some(&creee.trace()),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(creee.json())).into_response())
}

pub async fn modifier_categorie(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieCategorie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let (code, nom, nature) = saisie.verifier()?;
    let avant = categorie(&mut op, id).await?;
    annee_modifiable(&mut op, Some(avant.academic_year_id)).await?;
    // Changer la nature d'une catégorie utilisée réécrirait des résultats.
    if avant.used && avant.kind != nature.code() {
        return Err(ErreurApi::conflit(
            "CATEGORY_IN_USE",
            "Des évaluations utilisent déjà cette catégorie : sa nature ne peut plus changer.",
        ));
    }
    let modifiees = sqlx::query(
        "UPDATE evaluation_categories
         SET code = $4, name = $5, kind = $6, sequence = coalesce($7, sequence),
             active = coalesce($8, active), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(version_requise(saisie.version)?)
    .bind(code)
    .bind(nom)
    .bind(nature.code())
    .bind(saisie.sequence)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, CODE_PRIS))?
    .rows_affected();
    if modifiees == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let apres = categorie(&mut op, id).await?;
    op.auditer(
        "grading.category_saved",
        "evaluation_category",
        Some(id),
        Some(&avant.trace()),
        Some(&apres.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres.json()).into_response())
}

pub fn version_requise(version: Option<i64>) -> Result<i64, ErreurApi> {
    version.ok_or_else(|| {
        ErreurApi::validation(vec!["version : la version lue est requise.".to_string()])
    })
}

/// Année dont la notation peut encore changer.
pub async fn annee_modifiable(
    op: &mut Operation<'_>,
    demandee: Option<Uuid>,
) -> Result<Uuid, ErreurApi> {
    let annee = annee_demandee(op, demandee).await?;
    let statut: String =
        sqlx::query_scalar("SELECT status FROM academic_years WHERE tenant_id = $1 AND id = $2")
            .bind(op.acteur.tenant_id())
            .bind(annee)
            .fetch_one(&mut **op)
            .await?;
    if ["planned", "active"].contains(&statut.as_str()) {
        Ok(annee)
    } else {
        Err(ErreurApi::regle(
            "YEAR_CLOSED",
            "Cette année scolaire est clôturée : sa notation ne peut plus changer.",
        ))
    }
}
