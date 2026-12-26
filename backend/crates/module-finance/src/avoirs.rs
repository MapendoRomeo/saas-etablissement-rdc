//! Avoirs (US-13-02, US-13-07) : seule correction d'une facture émise.
//!
//! Un avoir baisse d'abord le solde. Ce qui le dépasse a déjà été payé : les
//! dernières affectations de la facture sont libérées d'autant, et chaque part
//! rendue devient un crédit de l'élève, dans la devise de son paiement. Le
//! guichet l'affecte à une autre facture ou la rembourse.

use std::collections::BTreeMap;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{aujourdhui, exiger_annee_ouverte, texte};
use crate::factures::{detail, verrouiller};

const PORTEE: &str = "finance.credit_note.issue";

/// Avoir d'une facture, avec sa date dans le fuseau de l'établissement.
#[derive(Debug, sqlx::FromRow)]
pub struct Avoir {
    pub id: Uuid,
    pub number: String,
    pub amount_minor: i64,
    pub released_minor: i64,
    pub reason: String,
    pub issued_at: DateTime<Utc>,
    pub issued_by: Uuid,
    pub emis_le: NaiveDate,
}

/// Avoirs d'une facture, du plus ancien au plus récent.
pub async fn de_la_facture(op: &mut Operation<'_>, facture: Uuid) -> Result<Vec<Avoir>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT n.id, n.number, n.amount_minor, n.released_minor, n.reason, n.issued_at,
                n.issued_by, (n.issued_at AT TIME ZONE t.timezone)::date AS emis_le
         FROM credit_notes n CROSS JOIN tenant_courant() t
         WHERE n.tenant_id = $1 AND n.invoice_id = $2 ORDER BY n.issued_at, n.id",
    )
    .bind(tenant_id)
    .bind(facture)
    .fetch_all(&mut **op)
    .await?)
}

#[derive(Debug, sqlx::FromRow)]
struct Paiement {
    id: Uuid,
    student_id: Uuid,
    number: String,
    currency: String,
    amount_minor: i64,
    base_currency: String,
    base_amount_minor: i64,
}

/// Affectation active de la facture.
#[derive(Debug, Clone, Copy, sqlx::FromRow)]
struct Affectation {
    id: Uuid,
    payment_id: Uuid,
    amount_invoice_minor: i64,
    amount_payment_minor: i64,
}

/// Effet d'un avoir sur une affectation : elle est annulée, puis remplacée si
/// une part reste acquise à la facture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Liberation {
    affectation: Uuid,
    paiement: Uuid,
    /// `(montant paiement, montant facture)` conservés.
    conserve: Option<(i64, i64)>,
    /// Part rendue à l'élève, dans la devise du paiement.
    rendu: i64,
}

/// Libère `excedent` (devise de la facture) en commençant par les premières
/// affectations de la liste. Miroir du remboursement (`module-cash`), qui part
/// d'un montant du paiement : une part conservée garde la proportion d'origine,
/// donc le taux d'origine, et vaut au moins une unité mineure du paiement.
fn liberer(affectations: &[Affectation], excedent: i64) -> Vec<Liberation> {
    let mut reste = excedent;
    let mut liberations = Vec::new();
    for active in affectations {
        if reste <= 0 {
            break;
        }
        let libere = reste.min(active.amount_invoice_minor);
        reste -= libere;
        let garde = active.amount_invoice_minor - libere;
        let conserve = (garde > 0).then(|| {
            let part = part_arrondie(
                active.amount_payment_minor,
                garde,
                active.amount_invoice_minor,
            );
            (part.max(1), garde)
        });
        liberations.push(Liberation {
            affectation: active.id,
            paiement: active.payment_id,
            conserve,
            rendu: active.amount_payment_minor - conserve.map_or(0, |(paye, _)| paye),
        });
    }
    liberations
}

/// `total × partie ÷ somme`, au plus proche.
fn part_arrondie(total: i64, partie: i64, somme: i64) -> i64 {
    let (total, partie, somme) = (i128::from(total), i128::from(partie), i128::from(somme));
    // Le quotient est borné par `total`, qui tient dans un i64.
    i64::try_from((2 * total * partie + somme) / (2 * somme)).unwrap_or(i64::MAX)
}

/// Verrouille les paiements affectés à la facture, par identifiant croissant et
/// avant elle : c'est l'ordre des verrous de la caisse.
async fn verrouiller_paiements(
    op: &mut Operation<'_>,
    facture: Uuid,
) -> Result<Vec<Paiement>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT p.id, p.student_id, p.number, p.currency, p.amount_minor, p.base_currency,
                p.base_amount_minor
         FROM payments p
         WHERE p.tenant_id = $1 AND p.id IN (SELECT a.payment_id FROM payment_allocations a
               WHERE a.tenant_id = $1 AND a.invoice_id = $2 AND a.reversed_at IS NULL)
         ORDER BY p.id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(facture)
    .fetch_all(&mut **op)
    .await?)
}

/// Choisit les affectations à libérer, des plus récentes aux plus anciennes.
async fn choisir_liberations(
    op: &mut Operation<'_>,
    facture: Uuid,
    excedent: i64,
    paiements: &[Paiement],
) -> Result<Vec<Liberation>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let actives: Vec<Affectation> = sqlx::query_as(
        "SELECT id, payment_id, amount_invoice_minor, amount_payment_minor
         FROM payment_allocations
         WHERE tenant_id = $1 AND invoice_id = $2 AND reversed_at IS NULL
         ORDER BY created_at DESC, id DESC",
    )
    .bind(tenant_id)
    .bind(facture)
    .fetch_all(&mut **op)
    .await?;
    // Un paiement arrivé entre les deux verrous n'est pas tenu : le toucher
    // laisserait passer un remboursement simultané.
    if actives
        .iter()
        .any(|active| !paiements.iter().any(|p| p.id == active.payment_id))
    {
        return Err(ErreurApi::version_perimee());
    }
    let liberations = liberer(&actives, excedent);
    let touches: Vec<Uuid> = liberations.iter().map(|l| l.paiement).collect();
    let en_cours: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM refunds
          WHERE tenant_id = $1 AND payment_id = ANY($2) AND status IN ('requested', 'approved'))",
    )
    .bind(tenant_id)
    .bind(&touches)
    .fetch_one(&mut **op)
    .await?;
    if en_cours {
        return Err(ErreurApi::conflit(
            "PAYMENT_HAS_PENDING_REFUND",
            "Un remboursement est en cours sur un paiement de cette facture : attendez qu'il soit versé ou refusé.",
        ));
    }
    Ok(liberations)
}

/// Annule les affectations choisies, réécrit la part conservée et dépose les
/// parts rendues en crédits de l'élève.
async fn appliquer(
    op: &mut Operation<'_>,
    avoir: Uuid,
    devise_facture: &str,
    liberations: &[Liberation],
    paiements: &[Paiement],
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annulees: Vec<Uuid> = liberations.iter().map(|l| l.affectation).collect();
    sqlx::query(
        "UPDATE payment_allocations SET reversed_at = now()
         WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(&annulees)
    .execute(&mut **op)
    .await?;
    let mut rendus: BTreeMap<Uuid, i64> = BTreeMap::new();
    for liberation in liberations {
        *rendus.entry(liberation.paiement).or_default() += liberation.rendu;
        let paiement = paiements.iter().find(|p| p.id == liberation.paiement);
        let (Some((paye, regle)), Some(paiement)) = (liberation.conserve, paiement) else {
            continue;
        };
        // Même équivalent qu'après un remboursement partiel.
        let reference = if paiement.currency == paiement.base_currency {
            paye
        } else if devise_facture == paiement.base_currency {
            regle
        } else {
            part_arrondie(paiement.base_amount_minor, paye, paiement.amount_minor)
        };
        sqlx::query(
            "INSERT INTO payment_allocations
                 (id, tenant_id, payment_id, invoice_id, amount_payment_minor,
                  amount_invoice_minor, amount_base_minor, exchange_rate_id)
             SELECT $3, tenant_id, payment_id, invoice_id, $4, $5, $6, exchange_rate_id
               FROM payment_allocations WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(liberation.affectation)
        .bind(Uuid::now_v7())
        .bind(paye)
        .bind(regle)
        .bind(reference)
        .execute(&mut **op)
        .await?;
    }
    let mut credits = Vec::new();
    for paiement in paiements {
        // Moins d'une demi-unité de la devise payée s'arrondit à rien.
        let Some(montant) = rendus.get(&paiement.id).copied().filter(|m| *m > 0) else {
            continue;
        };
        sqlx::query(
            "INSERT INTO student_credits
                 (id, tenant_id, student_id, source_payment_id, source_credit_note_id, currency,
                  amount_minor, remaining_minor)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(paiement.student_id)
        .bind(paiement.id)
        .bind(avoir)
        .bind(&paiement.currency)
        .bind(montant)
        .execute(&mut **op)
        .await?;
        credits.push(json!({
            "payment_id": paiement.id, "payment_number": paiement.number,
            "amount_minor": montant, "currency": paiement.currency,
        }));
    }
    Ok(credits)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Saisie {
    amount_minor: i64,
    reason: String,
    version: i64,
}

pub async fn emettre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    entetes: HeaderMap,
    cle: CleIdempotence,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "invoice.void").await?;
    let perimetre = op.perimetre("invoice.void").await?;
    let mut erreurs = Vec::new();
    if saisie.amount_minor <= 0 {
        erreurs.push("amount_minor : le montant doit être supérieur à zéro.".to_string());
    }
    let motif = texte("reason", &saisie.reason, 5, 500, &mut erreurs);
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let paiements = verrouiller_paiements(&mut op, id).await?;
    let facture = verrouiller(&mut op, id, &perimetre).await?;
    if matches!(facture.status.as_str(), "draft" | "void") {
        return Err(ErreurApi::conflit(
            "INVOICE_NOT_ISSUED",
            "Un avoir corrige une facture émise. Celle-ci est un brouillon ou une facture annulée.",
        ));
    }
    exiger_annee_ouverte(&mut op, facture.academic_year_id).await?;
    if facture.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    let creditable = facture.total_minor - facture.credited_minor;
    if saisie.amount_minor > creditable {
        return Err(ErreurApi::regle(
            "CREDIT_NOTE_EXCEEDS_INVOICE",
            "Le montant dépasse ce qui reste à corriger sur cette facture.",
        )
        .avec_details(vec![
            "amount_minor : montant supérieur au total de la facture, avoirs déduits.".into(),
        ])
        .avec_donnees(json!({ "creditable_minor": creditable, "currency": facture.currency })));
    }
    let excedent = (saisie.amount_minor - facture.balance_minor).max(0);
    let liberations = if excedent > 0 {
        choisir_liberations(&mut op, id, excedent, &paiements).await?
    } else {
        Vec::new()
    };
    exiger_confirmation(&op, &etat, &entetes)?;

    let jour = aujourdhui(&mut op).await?;
    let numero = op.numero("credit_note", jour.year()).await?;
    let avoir = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO credit_notes
             (id, tenant_id, invoice_id, number, currency, amount_minor, released_minor, reason,
              issued_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(avoir)
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&numero)
    .bind(&facture.currency)
    .bind(saisie.amount_minor)
    .bind(excedent)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    let credits = if liberations.is_empty() {
        Vec::new()
    } else {
        appliquer(&mut op, avoir, &facture.currency, &liberations, &paiements).await?
    };
    sqlx::query("SELECT finance_recalculer_facture($1, $2)")
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await?;

    let corps = detail(&mut op, id, &perimetre, jour).await?;
    op.auditer(
        "credit_note.issued",
        "credit_note",
        Some(avoir),
        Some(&json!({
            "status": facture.status, "paid_minor": facture.paid_minor,
            "credited_minor": facture.credited_minor, "balance_minor": facture.balance_minor,
        })),
        Some(&json!({
            "number": numero, "invoice_id": id, "invoice_number": facture.number,
            "amount_minor": saisie.amount_minor, "released_minor": excedent,
            "currency": facture.currency, "reason": motif, "credits": credits,
            "status": corps["status"], "paid_minor": corps["paid_minor"],
            "credited_minor": corps["credited_minor"], "balance_minor": corps["balance_minor"],
        })),
    )
    .await?;
    let reponse = op
        .memoriser(PORTEE, &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active(facture: i64, paiement: i64) -> Affectation {
        Affectation {
            id: Uuid::now_v7(),
            payment_id: Uuid::now_v7(),
            amount_invoice_minor: facture,
            amount_payment_minor: paiement,
        }
    }

    #[test]
    fn les_dernieres_affectations_sont_liberees_au_taux_d_origine() {
        // 6 000 et 4 000 centimes payés 150 000 et 100 000 francs.
        let actives = [active(6_000, 150_000), active(4_000, 100_000)];
        let liberations = liberer(&actives, 8_000);
        assert_eq!(liberations.len(), 2);
        assert_eq!(
            (liberations[0].conserve, liberations[0].rendu),
            (None, 150_000)
        );
        assert_eq!(
            (liberations[1].conserve, liberations[1].rendu),
            (Some((50_000, 2_000)), 50_000)
        );
        assert!(liberer(&actives, 0).is_empty());
        assert_eq!(liberer(&actives, 6_000).len(), 1);
    }

    #[test]
    fn la_part_gardee_et_la_part_rendue_totalisent_toujours_le_paiement() {
        // Facture en francs payée en dollars : un franc vaut moins d'un centime.
        for (facture, paiement) in [(284_755, 10_000), (3_512, 100_000), (7_000, 7_000)] {
            for excedent in (1..=facture).step_by(97).chain([facture]) {
                let liberation = liberer(&[active(facture, paiement)], excedent)[0];
                let garde = liberation.conserve.map_or(0, |(paye, _)| paye);
                assert_eq!(garde + liberation.rendu, paiement);
                assert!(liberation.rendu >= 0);
                assert_eq!(
                    liberation.conserve.map_or(0, |(_, regle)| regle),
                    facture - excedent
                );
                assert!(liberation.conserve.is_none_or(|(paye, _)| paye > 0));
            }
        }
        assert_eq!(liberer(&[active(284_755, 10_000)], 1)[0].rendu, 0);
    }
}
