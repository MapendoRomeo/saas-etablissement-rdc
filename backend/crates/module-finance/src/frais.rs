//! Grille des frais (US-13-01) : montant, applicabilité et échéancier. Une
//! facture recopie le frais au moment de sa création ; le modifier ensuite ne
//! touche donc que les factures suivantes, et range l'état remplacé dans
//! `fee_versions`.

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Days, NaiveDate, Utc};
use kernel::Devise;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Annee, Auteurs, annee, reference, texte, vue_familiale};
use crate::impayes::NIVEAUX;

const TYPES: [&str; 8] = [
    "tuition",
    "registration",
    "exam",
    "transport",
    "uniform",
    "canteen",
    "activity",
    "other",
];
const ECHEANCES_MAX: usize = 24;
const CRITERES_MAX: usize = 60;
/// Borne de saisie : très au-dessus de tout frais réel, loin de déborder.
pub const MONTANT_MAX: i64 = 1_000_000_000_000;

#[derive(Debug, sqlx::FromRow)]
struct Frais {
    id: Uuid,
    academic_year_id: Uuid,
    code: String,
    name: String,
    fee_type: String,
    amount_minor: i64,
    currency: String,
    mandatory: bool,
    active: bool,
    version: i64,
    used_by_invoices: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct Applicabilite {
    fee_id: Uuid,
    class_id: Option<Uuid>,
    class: Option<String>,
    level_code: Option<String>,
    grade_id: Option<Uuid>,
    grade: Option<String>,
    section_id: Option<Uuid>,
    section: Option<String>,
    student_category_id: Option<Uuid>,
    category: Option<String>,
    campus_id: Option<Uuid>,
    campus: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct EcheanceFrais {
    fee_id: Uuid,
    sequence: i32,
    label: String,
    due_date: NaiveDate,
    amount_minor: i64,
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    year_id: Option<Uuid>,
    active: Option<bool>,
}

/// Frais d'une année (ou un seul), avec applicabilité et échéancier.
async fn charger(
    op: &mut Operation<'_>,
    annee_id: Option<Uuid>,
    frais_id: Option<Uuid>,
    actif: Option<bool>,
    familiale: bool,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let frais: Vec<Frais> = sqlx::query_as(
        "SELECT f.id, f.academic_year_id, f.code, f.name, f.fee_type, f.amount_minor, f.currency,
                f.mandatory, f.active, f.version,
                (SELECT count(DISTINCT i.id) FROM invoice_lines l
                   JOIN invoices i ON i.tenant_id = l.tenant_id AND i.id = l.invoice_id
                  WHERE l.tenant_id = f.tenant_id AND l.fee_id = f.id AND i.status <> 'void')
                  AS used_by_invoices
         FROM fees f
         WHERE f.tenant_id = $1 AND ($2::uuid IS NULL OR f.academic_year_id = $2)
           AND ($3::uuid IS NULL OR f.id = $3) AND ($4::boolean IS NULL OR f.active = $4)
         ORDER BY f.active DESC, f.mandatory DESC, f.name",
    )
    .bind(tenant_id)
    .bind(annee_id)
    .bind(frais_id)
    .bind(actif)
    .fetch_all(&mut **op)
    .await?;
    let ids: Vec<Uuid> = frais.iter().map(|f| f.id).collect();
    let applicabilites: Vec<Applicabilite> = sqlx::query_as(
        "SELECT a.fee_id, a.class_id, d.display_name AS class, a.level_code, a.grade_id, g.name AS grade,
                a.section_id, s.name AS section, a.student_category_id, k.name AS category,
                a.campus_id, c.name AS campus
         FROM fee_applicabilities a
         LEFT JOIN classes d ON d.tenant_id = a.tenant_id AND d.id = a.class_id
         LEFT JOIN grades g ON g.tenant_id = a.tenant_id AND g.id = a.grade_id
         LEFT JOIN sections s ON s.tenant_id = a.tenant_id AND s.id = a.section_id
         LEFT JOIN student_categories k
           ON k.tenant_id = a.tenant_id AND k.id = a.student_category_id
         LEFT JOIN campuses c ON c.tenant_id = a.tenant_id AND c.id = a.campus_id
         WHERE a.tenant_id = $1 AND a.fee_id = ANY($2)
         ORDER BY array_position(ARRAY['maternelle', 'primaire', 'secondaire'], a.level_code),
                  g.sequence, g.name, s.name, d.display_name, k.name, c.name",
    )
    .bind(tenant_id)
    .bind(&ids)
    .fetch_all(&mut **op)
    .await?;
    let echeances: Vec<EcheanceFrais> = sqlx::query_as(
        "SELECT fee_id, sequence, label, due_date, amount_minor FROM fee_installments
         WHERE tenant_id = $1 AND fee_id = ANY($2) ORDER BY fee_id, sequence",
    )
    .bind(tenant_id)
    .bind(&ids)
    .fetch_all(&mut **op)
    .await?;

    let mut criteres: HashMap<Uuid, Vec<Value>> = HashMap::new();
    for a in &applicabilites {
        criteres.entry(a.fee_id).or_default().push(json!({
            "class": a.class_id.map(|id| json!({ "id": id, "display_name": a.class })),
            "level": a.level_code,
            "grade": reference(a.grade_id, a.grade.as_deref()),
            "section": reference(a.section_id, a.section.as_deref()),
            "student_category": reference(a.student_category_id, a.category.as_deref()),
            "campus": reference(a.campus_id, a.campus.as_deref()),
        }));
    }
    let mut tranches: HashMap<Uuid, Vec<Value>> = HashMap::new();
    for e in &echeances {
        tranches.entry(e.fee_id).or_default().push(json!({
            "sequence": e.sequence, "label": e.label,
            "due_date": e.due_date, "amount_minor": e.amount_minor,
        }));
    }
    Ok(frais
        .iter()
        .map(|f| {
            let mut corps = json!({
                "id": f.id,
                "academic_year_id": f.academic_year_id,
                "code": f.code,
                "name": f.name,
                "fee_type": f.fee_type,
                "amount_minor": f.amount_minor,
                "currency": f.currency,
                "mandatory": f.mandatory,
                "active": f.active,
                "version": f.version,
                "applicabilities": criteres.remove(&f.id).unwrap_or_default(),
                "installments": tranches.remove(&f.id).unwrap_or_default(),
            });
            if !familiale {
                corps["used_by_invoices"] = json!(f.used_by_invoices);
            }
            corps
        })
        .collect())
}

async fn charger_un(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    charger(op, None, Some(id), None, false)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Frais introuvable."))
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "fee.read").await?;
    let familiale = vue_familiale(&op.perimetre("fee.read").await?);
    let annee = annee(&mut op, filtres.year_id).await?;
    // Une famille consulte la grille en vigueur, pas les frais archivés.
    let actif = if familiale {
        Some(true)
    } else {
        filtres.active
    };
    let items = charger(&mut op, Some(annee.id), None, actif, familiale).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items, "year": annee.json() })).into_response())
}

/// États remplacés d'un frais, du plus récent au plus ancien. Une famille lit la
/// grille en vigueur, pas son histoire ni ses auteurs.
pub async fn versions(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "fee.read").await?;
    let existe: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM fees WHERE tenant_id = $1 AND id = $2)")
            .bind(acteur.tenant_id())
            .bind(id)
            .fetch_one(&mut *op)
            .await?;
    if !existe || vue_familiale(&op.perimetre("fee.read").await?) {
        return Err(ErreurApi::introuvable("Frais introuvable."));
    }
    let versions: Vec<(i64, Value, Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT version, content, changed_by, changed_at FROM fee_versions
         WHERE tenant_id = $1 AND fee_id = $2 ORDER BY version DESC",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    let auteurs = Auteurs::charger(
        &mut op,
        versions.iter().map(|(_, _, auteur, _)| Some(*auteur)),
    )
    .await?;
    op.valider().await?;
    let items: Vec<Value> = versions
        .iter()
        .map(|(version, contenu, auteur, date)| {
            json!({
                "version": version, "content": contenu,
                "changed_by": auteurs.json(Some(*auteur)), "changed_at": date,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Deserialize)]
pub struct SaisieCritere {
    class_id: Option<Uuid>,
    /// `maternelle`, `primaire` ou `secondaire`.
    level: Option<String>,
    grade_id: Option<Uuid>,
    section_id: Option<Uuid>,
    student_category_id: Option<Uuid>,
    campus_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct SaisieEcheance {
    label: Option<String>,
    due_date: NaiveDate,
    amount_minor: i64,
}

#[derive(Debug, Deserialize)]
pub struct SaisieFrais {
    /// Création seulement ; à défaut, l'année active.
    year_id: Option<Uuid>,
    code: String,
    name: String,
    fee_type: String,
    amount_minor: i64,
    currency: Devise,
    #[serde(default = "vrai")]
    mandatory: bool,
    /// Modification seulement : réactive un frais archivé.
    active: Option<bool>,
    #[serde(default)]
    applicabilities: Vec<SaisieCritere>,
    installments: Vec<SaisieEcheance>,
    /// Modification seulement.
    version: Option<i64>,
}

const fn vrai() -> bool {
    true
}

struct FraisValide {
    code: String,
    nom: String,
    type_frais: String,
    montant: i64,
    devise: Devise,
    obligatoire: bool,
    criteres: Vec<SaisieCritere>,
    echeances: Vec<(String, NaiveDate, i64)>,
}

impl SaisieFrais {
    fn verifier(self, annee: &Annee) -> Result<FraisValide, ErreurApi> {
        let mut erreurs = Vec::new();
        let code = texte("code", &self.code, 1, 20, &mut erreurs).to_uppercase();
        if !code.is_empty()
            && !code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            erreurs.push(
                "code : utilisez seulement des lettres sans accent, des chiffres et des tirets."
                    .into(),
            );
        }
        let nom = texte("name", &self.name, 2, 120, &mut erreurs);
        if !TYPES.contains(&self.fee_type.as_str()) {
            erreurs.push("fee_type : choisissez un type de frais proposé.".into());
        }
        if !(1..=MONTANT_MAX).contains(&self.amount_minor) {
            erreurs.push("amount_minor : indiquez un montant supérieur à zéro.".into());
        }
        if self.applicabilities.len() > CRITERES_MAX {
            erreurs.push(format!(
                "applicabilities : {CRITERES_MAX} critères au plus."
            ));
        }
        if self
            .applicabilities
            .iter()
            .filter_map(|critere| critere.level.as_deref())
            .any(|niveau| !NIVEAUX.contains(&niveau))
        {
            erreurs.push("applicabilities : niveau inconnu.".into());
        }
        if self.applicabilities.contains(&SaisieCritere::default()) {
            erreurs.push("applicabilities : chaque ligne doit porter au moins un critère.".into());
        }
        let distincts: HashSet<&SaisieCritere> = self.applicabilities.iter().collect();
        if distincts.len() != self.applicabilities.len() {
            erreurs.push("applicabilities : la même combinaison figure deux fois.".into());
        }

        let mut echeances = self.installments;
        echeances.sort_by_key(|echeance| echeance.due_date);
        if echeances.is_empty() || echeances.len() > ECHEANCES_MAX {
            erreurs.push(format!(
                "installments : prévoyez de 1 à {ECHEANCES_MAX} échéances."
            ));
        }
        if echeances.iter().any(|echeance| echeance.amount_minor <= 0) {
            erreurs.push("installments : chaque échéance doit être supérieure à zéro.".into());
        }
        if echeances
            .windows(2)
            .any(|deux| deux[0].due_date == deux[1].due_date)
        {
            erreurs.push("installments : deux échéances portent la même date.".into());
        }
        // Filtre les fautes de frappe sur l'année sans imposer de calendrier.
        let (debut, fin) = (annee.debut - Days::new(366), annee.fin + Days::new(366));
        if echeances
            .iter()
            .any(|echeance| !(debut..=fin).contains(&echeance.due_date))
        {
            erreurs.push(format!(
                "installments : une date d'échéance est trop éloignée de l'année {}.",
                annee.nom
            ));
        }
        let somme: i128 = echeances
            .iter()
            .map(|echeance| i128::from(echeance.amount_minor))
            .sum();
        if !echeances.is_empty() && somme != i128::from(self.amount_minor) {
            erreurs.push(
                "installments : la somme des échéances doit égaler le montant du frais.".into(),
            );
        }
        let unique = echeances.len() == 1;
        let echeances = echeances
            .into_iter()
            .enumerate()
            .map(|(rang, echeance)| {
                let libelle = texte(
                    "installments",
                    echeance.label.as_deref().unwrap_or_default(),
                    0,
                    80,
                    &mut erreurs,
                );
                let libelle = match libelle.is_empty() {
                    false => libelle,
                    true if unique => "Paiement unique".to_string(),
                    true => format!("Échéance {}", rang + 1),
                };
                (libelle, echeance.due_date, echeance.amount_minor)
            })
            .collect();
        if !erreurs.is_empty() {
            return Err(ErreurApi::validation(erreurs));
        }
        Ok(FraisValide {
            code,
            nom,
            type_frais: self.fee_type,
            montant: self.amount_minor,
            devise: self.currency,
            obligatoire: self.mandatory,
            criteres: self.applicabilities,
            echeances,
        })
    }
}

/// Les critères ne peuvent viser que des éléments de l'établissement ; une
/// classe appartient en plus à l'année du frais.
async fn verifier_criteres(
    op: &mut Operation<'_>,
    annee: &Annee,
    criteres: &[SaisieCritere],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ids = |lire: fn(&SaisieCritere) -> Option<Uuid>| -> Vec<Uuid> {
        criteres.iter().filter_map(lire).collect()
    };
    let inconnus: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT v.libelle FROM (
             SELECT 'grade' AS libelle, unnest($2::uuid[]) AS id
             UNION ALL SELECT 'section', unnest($3::uuid[])
             UNION ALL SELECT 'catégorie d''élèves', unnest($4::uuid[])
             UNION ALL SELECT 'campus', unnest($5::uuid[])
             UNION ALL SELECT 'classe de cette année', unnest($6::uuid[])) v
         WHERE NOT EXISTS (SELECT 1 FROM grades g
                            WHERE v.libelle = 'grade' AND g.tenant_id = $1 AND g.id = v.id)
           AND NOT EXISTS (SELECT 1 FROM sections s
                            WHERE v.libelle = 'section' AND s.tenant_id = $1 AND s.id = v.id)
           AND NOT EXISTS (SELECT 1 FROM student_categories k
                            WHERE v.libelle = 'catégorie d''élèves' AND k.tenant_id = $1
                              AND k.id = v.id)
           AND NOT EXISTS (SELECT 1 FROM campuses c
                            WHERE v.libelle = 'campus' AND c.tenant_id = $1 AND c.id = v.id)
           AND NOT EXISTS (SELECT 1 FROM classes d
                            WHERE v.libelle = 'classe de cette année' AND d.tenant_id = $1
                              AND d.id = v.id AND d.academic_year_id = $7)",
    )
    .bind(tenant_id)
    .bind(ids(|c| c.grade_id))
    .bind(ids(|c| c.section_id))
    .bind(ids(|c| c.student_category_id))
    .bind(ids(|c| c.campus_id))
    .bind(ids(|c| c.class_id))
    .bind(annee.id)
    .fetch_all(&mut **op)
    .await?;
    if inconnus.is_empty() {
        return Ok(());
    }
    Err(ErreurApi::validation(
        inconnus
            .iter()
            .map(|libelle| format!("applicabilities : {libelle} introuvable."))
            .collect(),
    ))
}

/// Remplace l'applicabilité et l'échéancier d'un frais.
async fn ecrire_details(
    op: &mut Operation<'_>,
    frais_id: Uuid,
    frais: &FraisValide,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query("DELETE FROM fee_applicabilities WHERE tenant_id = $1 AND fee_id = $2")
        .bind(tenant_id)
        .bind(frais_id)
        .execute(&mut **op)
        .await?;
    sqlx::query("DELETE FROM fee_installments WHERE tenant_id = $1 AND fee_id = $2")
        .bind(tenant_id)
        .bind(frais_id)
        .execute(&mut **op)
        .await?;
    let colonne = |lire: fn(&SaisieCritere) -> Option<Uuid>| -> Vec<Option<Uuid>> {
        frais.criteres.iter().map(lire).collect()
    };
    sqlx::query(
        "INSERT INTO fee_applicabilities
             (id, tenant_id, fee_id, class_id, grade_id, section_id, student_category_id, campus_id,
              level_code)
         SELECT gen_random_uuid(), $1, $2, v.* FROM unnest
             ($3::uuid[], $4::uuid[], $5::uuid[], $6::uuid[], $7::uuid[], $8::text[]) AS v",
    )
    .bind(tenant_id)
    .bind(frais_id)
    .bind(colonne(|c| c.class_id))
    .bind(colonne(|c| c.grade_id))
    .bind(colonne(|c| c.section_id))
    .bind(colonne(|c| c.student_category_id))
    .bind(colonne(|c| c.campus_id))
    .bind(
        frais
            .criteres
            .iter()
            .map(|critere| critere.level.clone())
            .collect::<Vec<_>>(),
    )
    .execute(&mut **op)
    .await?;
    let (mut libelles, mut dates, mut montants) = (Vec::new(), Vec::new(), Vec::new());
    for (libelle, date, montant) in &frais.echeances {
        libelles.push(libelle.clone());
        dates.push(*date);
        montants.push(*montant);
    }
    sqlx::query(
        "INSERT INTO fee_installments
             (id, tenant_id, fee_id, label, due_date, amount_minor, sequence)
         SELECT gen_random_uuid(), $1, $2, v.libelle, v.echeance, v.montant, v.rang::int
         FROM unnest($3::text[], $4::date[], $5::bigint[])
              WITH ORDINALITY AS v(libelle, echeance, montant, rang)",
    )
    .bind(tenant_id)
    .bind(frais_id)
    .bind(libelles)
    .bind(dates)
    .bind(montants)
    .execute(&mut **op)
    .await?;
    Ok(())
}

fn erreur_ecriture(erreur: sqlx::Error) -> ErreurApi {
    ErreurApi::contrainte(
        erreur,
        &[(
            "fees_code_unique",
            "FEE_CODE_EXISTS",
            "Un frais porte déjà ce code pour cette année.",
        )],
    )
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieFrais>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let annee = annee(&mut op, saisie.year_id).await?;
    annee.exiger_ouverte()?;
    let frais = saisie.verifier(&annee)?;
    verifier_criteres(&mut op, &annee, &frais.criteres).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO fees
             (id, tenant_id, academic_year_id, code, name, fee_type, amount_minor, currency, mandatory)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(&frais.code)
    .bind(&frais.nom)
    .bind(&frais.type_frais)
    .bind(frais.montant)
    .bind(frais.devise.code())
    .bind(frais.obligatoire)
    .execute(&mut *op)
    .await
    .map_err(erreur_ecriture)?;
    ecrire_details(&mut op, id, &frais).await?;
    let corps = charger_un(&mut op, id).await?;
    op.auditer("fee.created", "fee", Some(id), None, Some(&corps))
        .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// Verrouille un frais avant de le changer, et renvoie son année : l'état lu
/// ensuite est exactement celui qui sera remplacé.
async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<Annee, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annee_id: Uuid = sqlx::query_scalar(
        "SELECT academic_year_id FROM fees WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Frais introuvable."))?;
    annee(op, Some(annee_id)).await
}

/// Range l'état remplacé d'un frais, noms des critères compris : ils se lisent
/// encore quand une classe ou un grade a changé de nom.
async fn ranger_version(
    op: &mut Operation<'_>,
    id: Uuid,
    remplace: &Value,
) -> Result<(), ErreurApi> {
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let mut contenu = remplace.clone();
    if let Some(champs) = contenu.as_object_mut() {
        champs.retain(|champ, _| {
            !matches!(
                champ.as_str(),
                "id" | "academic_year_id" | "version" | "used_by_invoices"
            )
        });
    }
    sqlx::query(
        "INSERT INTO fee_versions (id, tenant_id, fee_id, version, content, changed_by)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(id)
    .bind(remplace["version"].as_i64())
    .bind(contenu)
    .bind(auteur)
    .execute(&mut **op)
    .await?;
    Ok(())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieFrais>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let annee = verrouiller(&mut op, id).await?;
    annee.exiger_ouverte()?;
    let Some(version) = saisie.version else {
        return Err(ErreurApi::validation(vec![
            "version : ce champ est obligatoire.".into(),
        ]));
    };
    let actif = saisie.active;
    let frais = saisie.verifier(&annee)?;
    verifier_criteres(&mut op, &annee, &frais.criteres).await?;
    let avant = charger_un(&mut op, id).await?;
    let modifiees = sqlx::query(
        "UPDATE fees
            SET code = $4, name = $5, fee_type = $6, amount_minor = $7, currency = $8,
                mandatory = $9, active = coalesce($10, active), updated_at = now(),
                version = version + 1
          WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(version)
    .bind(&frais.code)
    .bind(&frais.nom)
    .bind(&frais.type_frais)
    .bind(frais.montant)
    .bind(frais.devise.code())
    .bind(frais.obligatoire)
    .bind(actif)
    .execute(&mut *op)
    .await
    .map_err(erreur_ecriture)?
    .rows_affected();
    if modifiees == 0 {
        return Err(ErreurApi::version_perimee());
    }
    ranger_version(&mut op, id, &avant).await?;
    ecrire_details(&mut op, id, &frais).await?;
    let corps = charger_un(&mut op, id).await?;
    op.auditer("fee.updated", "fee", Some(id), Some(&avant), Some(&corps))
        .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Un frais archivé n'est plus facturé ; ses factures restent dues.
pub async fn archiver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    verrouiller(&mut op, id).await?.exiger_ouverte()?;
    let avant = charger_un(&mut op, id).await?;
    let archivees = sqlx::query(
        "UPDATE fees SET active = false, updated_at = now(), version = version + 1
          WHERE tenant_id = $1 AND id = $2 AND active",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?
    .rows_affected();
    if archivees == 0 {
        return Err(ErreurApi::conflit(
            "FEE_ALREADY_ARCHIVED",
            "Ce frais est déjà archivé.",
        ));
    }
    ranger_version(&mut op, id, &avant).await?;
    let corps = charger_un(&mut op, id).await?;
    op.auditer(
        "fee.archived",
        "fee",
        Some(id),
        Some(&json!({ "active": true })),
        Some(&json!({ "active": false, "code": corps["code"] })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
