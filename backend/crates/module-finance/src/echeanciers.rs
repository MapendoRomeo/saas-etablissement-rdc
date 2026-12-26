//! Échéancier accordé à une famille (US-13-06) : le solde d'une facture émise,
//! réparti sur des dates choisies avec elle.
//!
//! Il remplace les échéances des frais sans modifier la facture. La vue
//! `echeances_en_vigueur` (migration 0061) dit lesquelles comptent : retards,
//! rappels, soldes, guichet et familles la lisent.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Days, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_des_tuteurs};
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Perimetre, Resultat};
use uuid::Uuid;

use crate::commun::{aujourdhui, exiger_annee_ouverte, texte};
use crate::factures::{Verrouillee, detail, verrouiller};

const PORTEE: &str = "finance.payment_plan.grant";
const ECHEANCES_MIN: usize = 2;
const ECHEANCES_MAX: usize = 24;

/// Échéancier en vigueur sur une facture.
#[derive(Debug, sqlx::FromRow)]
pub struct Echeancier {
    amount_minor: i64,
    reason: String,
    pub granted_by: Uuid,
    granted_at: DateTime<Utc>,
}

impl Echeancier {
    /// Le motif se montre à la famille ; l'auteur s'ajoute pour l'école.
    pub fn json(&self) -> Value {
        json!({
            "amount_minor": self.amount_minor, "reason": self.reason, "granted_at": self.granted_at,
        })
    }
}

pub async fn en_vigueur(
    op: &mut Operation<'_>,
    facture: Uuid,
) -> Result<Option<Echeancier>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT amount_minor, reason, granted_by, granted_at FROM payment_plans
         WHERE tenant_id = $1 AND invoice_id = $2 AND ended_at IS NULL",
    )
    .bind(tenant_id)
    .bind(facture)
    .fetch_optional(&mut **op)
    .await?)
}

/// Clôt l'échéancier en vigueur, s'il y en a un, et rend son identifiant. Sa
/// ligne reste, avec qui l'a clos et pourquoi.
pub async fn clore(
    op: &mut Operation<'_>,
    facture: Uuid,
    motif: &str,
) -> Result<Option<Uuid>, ErreurApi> {
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "UPDATE payment_plans SET ended_by = $3, ended_at = now(), end_reason = $4
         WHERE tenant_id = $1 AND invoice_id = $2 AND ended_at IS NULL RETURNING id",
    )
    .bind(tenant_id)
    .bind(facture)
    .bind(auteur)
    .bind(motif)
    .fetch_optional(&mut **op)
    .await?)
}

#[derive(Debug, Deserialize, Serialize)]
struct Echeance {
    due_date: NaiveDate,
    amount_minor: i64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Saisie {
    reason: String,
    installments: Vec<Echeance>,
    version: i64,
}

fn verifier_echeances(echeances: &[Echeance], jour: NaiveDate, erreurs: &mut Vec<String>) {
    if !(ECHEANCES_MIN..=ECHEANCES_MAX).contains(&echeances.len()) {
        erreurs.push(format!(
            "installments : prévoyez de {ECHEANCES_MIN} à {ECHEANCES_MAX} échéances."
        ));
    }
    if echeances.iter().any(|echeance| echeance.amount_minor <= 0) {
        erreurs.push("installments : chaque échéance doit être supérieure à zéro.".into());
    }
    if echeances
        .windows(2)
        .any(|deux| deux[0].due_date >= deux[1].due_date)
    {
        erreurs.push("installments : chaque date doit suivre la précédente.".into());
    }
    if echeances
        .first()
        .is_some_and(|premiere| premiere.due_date < jour)
    {
        erreurs.push("installments : la première date est déjà passée.".into());
    }
    // Filtre une faute de frappe sur l'année : elle repousserait la dette pour
    // toujours, sans retard ni rappel.
    if echeances
        .iter()
        .any(|echeance| echeance.due_date > jour + Days::new(3 * 366))
    {
        erreurs.push("installments : une date est trop éloignée.".into());
    }
}

/// Seul un solde encore dû s'échelonne.
fn exiger_solde(facture: &Verrouillee) -> Result<(), ErreurApi> {
    match facture.status.as_str() {
        "draft" | "void" => Err(ErreurApi::conflit(
            "INVOICE_NOT_ISSUED",
            "Un échéancier porte sur une facture émise. Celle-ci est un brouillon ou une facture annulée.",
        )),
        "paid" => Err(ErreurApi::conflit(
            "INVOICE_ALREADY_PAID",
            "Cette facture est soldée : il ne reste rien à échelonner.",
        )),
        _ => Ok(()),
    }
}

/// Verrouille la facture et contrôle qu'elle est celle que l'écran montrait.
async fn ouvrir(
    op: &mut Operation<'_>,
    id: Uuid,
    perimetre: &Perimetre,
    version: i64,
) -> Result<Verrouillee, ErreurApi> {
    let facture = verrouiller(op, id, perimetre).await?;
    exiger_solde(&facture)?;
    exiger_annee_ouverte(op, facture.academic_year_id).await?;
    if facture.version != version {
        return Err(ErreurApi::version_perimee());
    }
    Ok(facture)
}

/// Une décision sur les échéances périme la facture lue par les autres écrans.
async fn noter_le_changement(op: &mut Operation<'_>, facture: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "UPDATE invoices SET version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(facture)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Échéances d'une facture telles que l'audit les garde, et leur motif.
fn photo(facture: &Value) -> Value {
    let echeances: Vec<Value> = facture["installments"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            json!({
                "due_date": e["due_date"], "amount_minor": e["amount_minor"],
                "paid_minor": e["paid_minor"],
            })
        })
        .collect();
    json!({
        "invoice_id": facture["id"], "invoice_number": facture["number"],
        "currency": facture["currency"], "balance_minor": facture["balance_minor"],
        "reason": facture["payment_plan"]["reason"], "installments": echeances,
    })
}

async fn prevenir(
    op: &mut Operation<'_>,
    facture: Uuid,
    eleve: Uuid,
    titre: &str,
    corps: &str,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let tuteurs: Vec<Uuid> = comptes_des_tuteurs(&mut *op, tenant_id, &[eleve])
        .await?
        .into_iter()
        .map(|(compte, _)| compte)
        .collect();
    op.notifier(
        &tuteurs,
        &Notification {
            type_code: "invoice.payment_plan",
            titre,
            corps,
            lien: Some(&format!("/famille/{eleve}?onglet=paiements")),
            donnees: json!({ "invoice_id": facture, "student_id": eleve }),
        },
    )
    .await?;
    Ok(())
}

pub async fn accorder(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "fee.manage").await?;
    let perimetre = op.perimetre("fee.manage").await?;
    // Avant le contrôle des dates : un renvoi après minuit rejoue la réponse.
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &(id, &saisie)).await? {
        return Ok(reponse);
    }
    let facture = ouvrir(&mut op, id, &perimetre, saisie.version).await?;
    let jour = aujourdhui(&mut op).await?;
    let mut erreurs = Vec::new();
    let motif = texte("reason", &saisie.reason, 5, 500, &mut erreurs);
    verifier_echeances(&saisie.installments, jour, &mut erreurs);
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    let reparti: i128 = saisie
        .installments
        .iter()
        .map(|echeance| i128::from(echeance.amount_minor))
        .sum();
    if reparti != i128::from(facture.balance_minor) {
        return Err(ErreurApi::regle(
            "PAYMENT_PLAN_AMOUNT",
            "Le total des échéances doit être égal au reste à payer de la facture.",
        )
        .avec_details(vec![
            "installments : total différent du reste à payer.".into(),
        ])
        .avec_donnees(json!({
            "balance_minor": facture.balance_minor, "currency": facture.currency,
        })));
    }

    let avant = detail(&mut op, id, &perimetre, jour).await?;
    let remplace = clore(&mut op, id, "Remplacé par un nouvel échéancier.").await?;
    let echeancier = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO payment_plans
             (id, tenant_id, invoice_id, amount_minor, credited_minor, reason, granted_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(echeancier)
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(facture.balance_minor)
    .bind(facture.credited_minor)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    let (dates, montants): (Vec<NaiveDate>, Vec<i64>) = saisie
        .installments
        .iter()
        .map(|echeance| (echeance.due_date, echeance.amount_minor))
        .unzip();
    sqlx::query(
        "INSERT INTO payment_plan_installments
             (id, tenant_id, plan_id, sequence, due_date, amount_minor, before_minor)
         SELECT gen_random_uuid(), $1, $2, v.rang::int, v.jour, v.montant,
                (sum(v.montant) OVER (ORDER BY v.rang) - v.montant)::bigint
         FROM unnest($3::date[], $4::bigint[]) WITH ORDINALITY AS v(jour, montant, rang)",
    )
    .bind(acteur.tenant_id())
    .bind(echeancier)
    .bind(&dates)
    .bind(&montants)
    .execute(&mut *op)
    .await?;
    noter_le_changement(&mut op, id).await?;

    let corps = detail(&mut op, id, &perimetre, jour).await?;
    op.auditer(
        "payment_plan.granted",
        "payment_plan",
        Some(echeancier),
        Some(&photo(&avant)),
        Some(&photo(&corps)),
    )
    .await?;
    prevenir(
        &mut op,
        id,
        facture.student_id,
        if remplace.is_some() {
            "Échéancier modifié"
        } else {
            "Échéancier accordé"
        },
        &format!(
            "La facture {} se règle désormais en {} échéances. Ouvrez l'application pour voir les \
             dates et les montants.",
            facture.number.as_deref().unwrap_or_default(),
            dates.len()
        ),
    )
    .await?;
    let reponse = op
        .memoriser(PORTEE, &cle, StatusCode::CREATED, corps)
        .await?;
    op.valider().await?;
    Ok(reponse)
}

#[derive(Debug, Deserialize)]
pub struct Retrait {
    reason: String,
    version: i64,
}

/// Retour aux échéances des frais.
pub async fn retirer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Retrait>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "fee.manage").await?;
    let perimetre = op.perimetre("fee.manage").await?;
    let mut erreurs = Vec::new();
    let motif = texte("reason", &saisie.reason, 5, 500, &mut erreurs);
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    let facture = ouvrir(&mut op, id, &perimetre, saisie.version).await?;
    let jour = aujourdhui(&mut op).await?;
    let avant = detail(&mut op, id, &perimetre, jour).await?;
    let Some(echeancier) = clore(&mut op, id, &motif).await? else {
        return Err(ErreurApi::introuvable(
            "Cette facture n'a pas d'échéancier.",
        ));
    };
    noter_le_changement(&mut op, id).await?;
    let corps = detail(&mut op, id, &perimetre, jour).await?;
    let mut apres = photo(&corps);
    apres["reason"] = json!(motif);
    op.auditer(
        "payment_plan.removed",
        "payment_plan",
        Some(echeancier),
        Some(&photo(&avant)),
        Some(&apres),
    )
    .await?;
    prevenir(
        &mut op,
        id,
        facture.student_id,
        "Échéancier retiré",
        &format!(
            "La facture {} se règle de nouveau aux dates prévues à son émission. Ouvrez \
             l'application pour les voir.",
            facture.number.as_deref().unwrap_or_default()
        ),
    )
    .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn erreurs(echeances: &[(&str, i64)]) -> Vec<String> {
        let echeances: Vec<Echeance> = echeances
            .iter()
            .map(|(jour, montant)| Echeance {
                due_date: jour.parse().expect("date"),
                amount_minor: *montant,
            })
            .collect();
        let mut erreurs = Vec::new();
        let jour = "2026-12-25".parse().expect("date");
        verifier_echeances(&echeances, jour, &mut erreurs);
        erreurs
    }

    #[test]
    fn un_echeancier_a_deux_dates_croissantes_a_partir_d_aujourd_hui() {
        assert!(erreurs(&[("2026-12-25", 1), ("2026-12-26", 1)]).is_empty());
        for (saisie, attendu) in [
            (vec![("2027-01-15", 10)], "de 2 à 24"),
            (vec![("2026-12-24", 5), ("2027-01-15", 5)], "déjà passée"),
            (
                vec![("2027-01-15", 5), ("2027-01-15", 5)],
                "suivre la précédente",
            ),
            (
                vec![("2027-02-15", 5), ("2027-01-15", 5)],
                "suivre la précédente",
            ),
            (
                vec![("2027-01-15", 0), ("2027-02-15", 10)],
                "supérieure à zéro",
            ),
            (vec![("2027-01-15", 5), ("2207-02-15", 5)], "trop éloignée"),
        ] {
            let relevees = erreurs(&saisie);
            assert_eq!(relevees.len(), 1, "{relevees:?}");
            assert!(
                relevees[0].starts_with("installments : ") && relevees[0].contains(attendu),
                "{relevees:?}"
            );
        }
        let vingt_cinq: Vec<(String, i64)> =
            (1..=25).map(|n| (format!("2027-01-{n:02}"), 1)).collect();
        let saisie: Vec<(&str, i64)> = vingt_cinq.iter().map(|(j, m)| (j.as_str(), *m)).collect();
        assert_eq!(erreurs(&saisie).len(), 1);
        assert!(erreurs(&saisie[..24]).is_empty());
    }
}
