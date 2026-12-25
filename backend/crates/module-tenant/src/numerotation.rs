//! `GET|PUT /school/numbering` : format des matricules, reçus et bulletins
//! (US-06-09). Un changement ne vaut que pour les numéros à venir : ceux déjà
//! attribués sont conservés tels quels et la séquence ne repart jamais.

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Resultat};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::saisie::Saisie;

struct TypeDocument {
    code: &'static str,
    libelle: &'static str,
    /// Valeurs retenues par `prochain_numero` (migration 0020) tant que
    /// l'école n'a rien réglé ; un test vérifie qu'elles coïncident.
    prefixe: &'static str,
    par_an: bool,
}

const REMPLISSAGE_PAR_DEFAUT: i32 = 5;

const TYPES: [TypeDocument; 11] = [
    TypeDocument {
        code: "student",
        libelle: "Matricules des élèves",
        prefixe: "ELV",
        par_an: true,
    },
    TypeDocument {
        code: "employee",
        libelle: "Matricules du personnel",
        prefixe: "EMP",
        par_an: false,
    },
    TypeDocument {
        code: "enrollment",
        libelle: "Inscriptions",
        prefixe: "INS",
        par_an: true,
    },
    TypeDocument {
        code: "report_card",
        libelle: "Bulletins",
        prefixe: "BUL",
        par_an: true,
    },
    TypeDocument {
        code: "invoice",
        libelle: "Factures",
        prefixe: "FAC",
        par_an: true,
    },
    TypeDocument {
        code: "credit_note",
        libelle: "Avoirs",
        prefixe: "AV",
        par_an: true,
    },
    TypeDocument {
        code: "payment",
        libelle: "Paiements",
        prefixe: "PAI",
        par_an: true,
    },
    TypeDocument {
        code: "receipt",
        libelle: "Reçus",
        prefixe: "REC",
        par_an: true,
    },
    TypeDocument {
        code: "refund",
        libelle: "Remboursements",
        prefixe: "RMB",
        par_an: true,
    },
    TypeDocument {
        code: "expense",
        libelle: "Dépenses",
        prefixe: "DEP",
        par_an: true,
    },
    TypeDocument {
        code: "payslip",
        libelle: "Fiches de paie",
        prefixe: "FDP",
        par_an: true,
    },
];

/// Même mise en forme que `prochain_numero`.
fn formater(prefixe: &str, annee: Option<i32>, remplissage: i32, numero: i64) -> String {
    let largeur = usize::try_from(remplissage).unwrap_or(0);
    match annee {
        Some(annee) => format!("{prefixe}-{annee}-{numero:0largeur$}"),
        None => format!("{prefixe}-{numero:0largeur$}"),
    }
}

#[derive(Debug, Clone, Serialize)]
struct Numerotation {
    #[serde(skip)]
    id: Option<Uuid>,
    document_type: &'static str,
    label: &'static str,
    prefix: String,
    padding: i32,
    per_year: bool,
    /// Prochain numéro qui serait attribué aujourd'hui.
    example: String,
    /// Dernier rang attribué dans la séquence en cours.
    last_number: i64,
    /// Prochain rang de chaque séquence, pour l'aperçu d'un nouveau format.
    next_yearly: i64,
    next_continuous: i64,
    /// Numéros déjà attribués, toutes années confondues.
    issued_count: i64,
    /// `0` tant que l'école garde le format proposé.
    version: i64,
}

#[derive(sqlx::FromRow)]
struct Ligne {
    document_type: String,
    id: Option<Uuid>,
    prefix: Option<String>,
    padding: Option<i32>,
    per_year: Option<bool>,
    version: Option<i64>,
    dernier_annuel: i64,
    dernier_continu: i64,
    attribues: i64,
}

async fn charger(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<Numerotation>, sqlx::Error> {
    let annee: i32 = sqlx::query_scalar(
        "SELECT extract(year FROM now() AT TIME ZONE timezone)::int FROM tenant_courant()",
    )
    .fetch_one(&mut *conn)
    .await?;
    let codes: Vec<&str> = TYPES
        .iter()
        .map(|type_document| type_document.code)
        .collect();
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT t.code AS document_type, r.id, r.prefix, r.padding, r.per_year, r.version,
                coalesce(max(s.last_number) FILTER (WHERE s.year_label = $3), 0) AS dernier_annuel,
                coalesce(max(s.last_number) FILTER (WHERE s.year_label = ''), 0) AS dernier_continu,
                coalesce(sum(s.last_number), 0)::bigint AS attribues
         FROM unnest($2::text[]) AS t(code)
         LEFT JOIN numbering_rules r ON r.tenant_id = $1 AND r.document_type = t.code
         LEFT JOIN document_sequences s ON s.tenant_id = $1 AND s.document_type = t.code
         GROUP BY t.code, r.tenant_id, r.id",
    )
    .bind(tenant_id)
    .bind(&codes)
    .bind(annee.to_string())
    .fetch_all(conn)
    .await?;
    let mut par_code: HashMap<String, Ligne> = lignes
        .into_iter()
        .map(|ligne| (ligne.document_type.clone(), ligne))
        .collect();

    Ok(TYPES
        .iter()
        .filter_map(|type_document| {
            let ligne = par_code.remove(type_document.code)?;
            let prefix = ligne
                .prefix
                .unwrap_or_else(|| type_document.prefixe.to_string());
            let padding = ligne.padding.unwrap_or(REMPLISSAGE_PAR_DEFAUT);
            let per_year = ligne.per_year.unwrap_or(type_document.par_an);
            let last_number = if per_year {
                ligne.dernier_annuel
            } else {
                ligne.dernier_continu
            };
            Some(Numerotation {
                id: ligne.id,
                document_type: type_document.code,
                label: type_document.libelle,
                example: formater(&prefix, per_year.then_some(annee), padding, last_number + 1),
                prefix,
                padding,
                per_year,
                last_number,
                next_yearly: ligne.dernier_annuel + 1,
                next_continuous: ligne.dernier_continu + 1,
                issued_count: ligne.attribues,
                version: ligne.version.unwrap_or(0),
            })
        })
        .collect())
}

pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "tenant.settings.read").await?;
    let items = charger(&mut op, acteur.tenant_id()).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieNumerotations {
    items: Vec<SaisieNumerotation>,
}

#[derive(Debug, Deserialize)]
struct SaisieNumerotation {
    document_type: String,
    prefix: String,
    padding: i32,
    per_year: bool,
    /// Contrôlée si elle est fournie.
    version: Option<i64>,
}

struct Changement {
    avant: Numerotation,
    prefix: String,
    padding: i32,
    per_year: bool,
}

/// Compare la saisie à l'état actuel et ne retient que les formats modifiés.
fn changements(
    items: &[SaisieNumerotation],
    actuelles: &[Numerotation],
) -> Result<Vec<Changement>, ErreurApi> {
    let mut saisie = Saisie::default();
    let mut vus: HashSet<&str> = HashSet::new();
    let mut retenus = Vec::new();
    let mut prefixes: HashMap<&str, String> = actuelles
        .iter()
        .map(|n| (n.document_type, n.prefix.clone()))
        .collect();
    let mut perimee = false;
    for (rang, item) in items.iter().enumerate() {
        let Some(avant) = actuelles
            .iter()
            .find(|n| n.document_type == item.document_type)
        else {
            saisie.refuser(
                &format!("items.{rang}.document_type"),
                "Ce type de document n'existe pas.",
            );
            continue;
        };
        if !vus.insert(avant.document_type) {
            saisie.refuser(
                &format!("items.{rang}.document_type"),
                "Ce type de document figure deux fois.",
            );
        }
        perimee |= item.version.is_some_and(|version| version != avant.version);
        let prefix = item.prefix.trim().to_uppercase();
        if prefix.is_empty()
            || prefix.len() > 10
            || !prefix
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            saisie.refuser(
                &format!("items.{rang}.prefix"),
                "Indiquez de 1 à 10 lettres sans accent ou chiffres.",
            );
        }
        if !(3..=9).contains(&item.padding) {
            saisie.refuser(
                &format!("items.{rang}.padding"),
                "Choisissez entre 3 et 9 chiffres.",
            );
        }
        prefixes.insert(avant.document_type, prefix.clone());
        if prefix != avant.prefix
            || item.padding != avant.padding
            || item.per_year != avant.per_year
        {
            retenus.push((rang, avant.clone(), prefix, item));
        }
    }
    // Deux documents de même préfixe porteraient des numéros identiques.
    for (rang, avant, prefix, _) in &retenus {
        if let Some(autre) = TYPES
            .iter()
            .find(|t| t.code != avant.document_type && prefixes.get(t.code) == Some(prefix))
        {
            saisie.refuser(
                &format!("items.{rang}.prefix"),
                format!("Ce préfixe sert déjà pour « {} ».", autre.libelle),
            );
        }
    }
    saisie.conclure()?;
    if perimee {
        return Err(ErreurApi::version_perimee());
    }
    Ok(retenus
        .into_iter()
        .map(|(_, avant, prefix, item)| Changement {
            avant,
            prefix,
            padding: item.padding,
            per_year: item.per_year,
        })
        .collect())
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(corps): Corps<SaisieNumerotations>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur
        .ouvrir_etablissement(&etat, "tenant.settings.update")
        .await?;
    let avant = charger(&mut op, tenant_id).await?;
    let changements = changements(&corps.items, &avant)?;
    for changement in &changements {
        let id = changement.avant.id.unwrap_or_else(Uuid::now_v7);
        let ecriture = sqlx::query(
            "INSERT INTO numbering_rules AS r
                 (id, tenant_id, document_type, prefix, padding, per_year)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (tenant_id, document_type) DO UPDATE
             SET prefix = excluded.prefix, padding = excluded.padding,
                 per_year = excluded.per_year, updated_at = now(), version = r.version + 1
             WHERE r.version = $7",
        )
        .bind(id)
        .bind(tenant_id)
        .bind(changement.avant.document_type)
        .bind(&changement.prefix)
        .bind(changement.padding)
        .bind(changement.per_year)
        .bind(changement.avant.version)
        .execute(&mut *op)
        .await?;
        if ecriture.rows_affected() == 0 {
            return Err(ErreurApi::version_perimee());
        }
    }
    let apres = charger(&mut op, tenant_id).await?;
    for changement in &changements {
        let nouvelle = apres
            .iter()
            .find(|n| n.document_type == changement.avant.document_type);
        op.auditer(
            "numbering.updated",
            "numbering_rule",
            nouvelle.and_then(|n| n.id),
            Some(&json!(changement.avant)),
            nouvelle.map(|n| json!(n)).as_ref(),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "items": apres })).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_numero_suit_le_format_de_la_base() {
        assert_eq!(formater("ELV", Some(2026), 5, 42), "ELV-2026-00042");
        assert_eq!(formater("EMP", None, 3, 7), "EMP-007");
        // Une séquence plus longue que le remplissage n'est jamais tronquée.
        assert_eq!(formater("REC", Some(2026), 3, 12_345), "REC-2026-12345");
    }
}
