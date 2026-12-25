//! Révisions salariales, en ajout seul (FR-HR-006). Le salaire en vigueur à une
//! date est la dernière révision dont la date d'effet est atteinte, à défaut
//! celui du contrat ; une correction est une nouvelle ligne de même date.
//!
//! Revenir sur une période déjà versée se demande explicitement : la paie faite
//! ne change pas, un cycle correctif relit cet historique et verse l'écart.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Auteurs, Controle, Identifiant, conflit_champ, jour, partout, regle_champ};

#[derive(sqlx::FromRow)]
struct Revision {
    id: Option<Uuid>,
    effective_date: NaiveDate,
    base_salary_minor: i64,
    currency: String,
    reason: Option<String>,
    approved_by: Uuid,
    created_at: DateTime<Utc>,
}

/// `GET /staff/contracts/{id}/salary-revisions` (`salary.read`) : historique du
/// plus récent au plus ancien, salaire d'origine compris (`id` nul).
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(contrat): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.read").await?;
    let revisions: Vec<Revision> = sqlx::query_as(
        "SELECT id, effective_date, base_salary_minor, currency, reason, approved_by, created_at
         FROM salary_revisions WHERE tenant_id = $1 AND contract_id = $2
         UNION ALL
         SELECT NULL, start_date, base_salary_minor, currency, NULL, created_by, created_at
         FROM contracts WHERE tenant_id = $1 AND id = $2
         ORDER BY effective_date DESC, created_at DESC",
    )
    .bind(acteur.tenant_id())
    .bind(contrat)
    .fetch_all(&mut *op)
    .await?;
    if revisions.is_empty() {
        return Err(ErreurApi::introuvable("Contrat introuvable."));
    }
    let comptes: Vec<Uuid> = revisions.iter().map(|ligne| ligne.approved_by).collect();
    let auteurs = Auteurs::charger(&mut op, &comptes).await?;
    op.valider().await?;
    let items: Vec<Value> = revisions
        .iter()
        .map(|ligne| {
            json!({
                "id": ligne.id,
                "effective_date": ligne.effective_date,
                "salary": { "amount_minor": ligne.base_salary_minor, "currency": ligne.currency },
                "reason": ligne.reason,
                "approved_by": auteurs.en_json(ligne.approved_by),
                "created_at": ligne.created_at,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct NouvelleRevision {
    effective_date: Option<NaiveDate>,
    base_salary_minor: Option<i64>,
    /// Facultative : le salaire reste dans la devise du contrat.
    currency: Option<String>,
    reason: Option<String>,
    /// La date d'effet tombe volontairement dans une période déjà versée.
    #[serde(default)]
    retroactive: bool,
}

#[derive(sqlx::FromRow)]
struct Contrat {
    status: String,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    currency: String,
    beneficiaire: Option<Uuid>,
    derniere: Option<NaiveDate>,
}

/// Cycle de paie approuvé ou versé qui couvre la date d'effet ou la suit.
#[derive(sqlx::FromRow)]
struct CyclePaie {
    id: Uuid,
    period_label: String,
    period_end: NaiveDate,
    status: String,
}

impl CyclePaie {
    fn en_json(&self) -> Value {
        json!({ "id": self.id, "period_label": self.period_label })
    }
}

async fn cycles_touches(
    op: &mut Operation<'_>,
    contrat: Uuid,
    date: NaiveDate,
) -> Result<Vec<CyclePaie>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT r.id, r.period_label, r.period_end, r.status
         FROM payroll_items i
         JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
         WHERE i.tenant_id = $1 AND i.contract_id = $2 AND r.period_end >= $3
           AND r.status IN ('approved', 'paid')
         ORDER BY r.period_end, r.id",
    )
    .bind(tenant_id)
    .bind(contrat)
    .bind(date)
    .fetch_all(&mut **op)
    .await?)
}

/// Une paie approuvée attend son versement : son calcul ne doit plus bouger.
/// Une paie versée n'admet qu'une révision rétroactive demandée comme telle.
fn regler_avec_la_paie(cycles: &[CyclePaie], retroactive: bool) -> Result<(), ErreurApi> {
    let en_json = |cycles: &[&CyclePaie]| -> Vec<Value> {
        cycles.iter().map(|cycle| cycle.en_json()).collect()
    };
    let (approuves, verses): (Vec<&CyclePaie>, Vec<&CyclePaie>) =
        cycles.iter().partition(|cycle| cycle.status == "approved");
    if let Some(dernier) = approuves.last() {
        return Err(conflit_champ(
            "SALARY_PERIOD_APPROVED",
            "effective_date",
            &format!(
                "La paie « {} » est approuvée et attend son versement. Versez-la ou annulez-la avant de réviser le salaire à cette date.",
                dernier.period_label
            ),
        )
        .avec_donnees(json!({ "runs": en_json(&approuves) })));
    }
    match verses.last() {
        Some(dernier) if !retroactive => Err(conflit_champ(
            "SALARY_PERIOD_PAID",
            "effective_date",
            &format!(
                "La paie est déjà versée jusqu'au {}. Confirmez une révision rétroactive : un cycle de paie correctif versera l'écart.",
                jour(dernier.period_end)
            ),
        )
        .avec_donnees(json!({
            "paid_until": dernier.period_end, "runs": en_json(&verses),
        }))),
        _ => Ok(()),
    }
}

/// `POST /staff/contracts/{id}/salary-revisions` (`salary.manage`).
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<NouvelleRevision>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "salary.manage").await?;
    let contrat: Contrat = sqlx::query_as(
        "SELECT c.status, c.start_date, c.end_date, c.currency, p.user_id AS beneficiaire,
                (SELECT max(r.effective_date) FROM salary_revisions r
                  WHERE r.tenant_id = c.tenant_id AND r.contract_id = c.id) AS derniere
         FROM contracts c
         JOIN employees e ON e.tenant_id = c.tenant_id AND e.id = c.employee_id
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE c.tenant_id = $1 AND c.id = $2
         FOR UPDATE OF c",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Contrat introuvable."))?;
    if contrat.beneficiaire == Some(acteur.user_id()) && !est_proprietaire(&mut op).await? {
        return Err(ErreurApi::conflit(
            "SELF_SALARY_REVISION",
            "Vous ne pouvez pas réviser votre propre salaire.",
        ));
    }
    if !matches!(contrat.status.as_str(), "active" | "suspended") {
        return Err(ErreurApi::conflit(
            "CONTRACT_NOT_ACTIVE",
            "Le salaire ne se révise que sur un contrat en vigueur.",
        ));
    }

    let mut controle = Controle::default();
    let date = controle.present(
        "effective_date",
        saisie.effective_date,
        "Indiquez la date d'effet.",
    );
    let montant = controle.present(
        "base_salary_minor",
        saisie.base_salary_minor,
        "Indiquez le nouveau salaire de base.",
    );
    if montant.is_some_and(|montant| montant < 0) {
        controle.refuser("base_salary_minor", "Le salaire ne peut pas être négatif.");
    }
    if saisie
        .currency
        .as_deref()
        .is_some_and(|devise| devise != contrat.currency)
    {
        controle.refuser(
            "currency",
            "Le salaire reste dans la devise du contrat. Pour en changer, créez un nouveau contrat.",
        );
    }
    let motif = controle.requis(
        "reason",
        saisie.reason.as_deref(),
        300,
        "Indiquez le motif.",
    );
    controle.verifier()?;
    let (Some(date), Some(montant)) = (date, montant) else {
        return Err(ErreurApi::validation(Vec::new()));
    };
    if date < contrat.start_date || contrat.end_date.is_some_and(|fin| date > fin) {
        return Err(regle_champ(
            "REVISION_OUTSIDE_CONTRACT",
            "effective_date",
            match contrat.end_date {
                Some(fin) => format!(
                    "La date d'effet va du {} au {}.",
                    jour(contrat.start_date),
                    jour(fin)
                ),
                None => format!("Le contrat commence le {}.", jour(contrat.start_date)),
            },
        ));
    }
    if let Some(derniere) = contrat.derniere
        && date < derniere
        && !saisie.retroactive
    {
        return Err(regle_champ(
            "REVISION_ORDER",
            "effective_date",
            format!("Une révision prend déjà effet le {}.", jour(derniere)),
        ));
    }
    let cycles = cycles_touches(&mut op, id, date).await?;
    regler_avec_la_paie(&cycles, saisie.retroactive)?;
    let versee_jusqu_au = cycles.last().map(|cycle| cycle.period_end);

    let revision = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO salary_revisions
             (id, tenant_id, contract_id, effective_date, base_salary_minor, currency, reason,
              approved_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(revision)
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(date)
    .bind(montant)
    .bind(&contrat.currency)
    .bind(&motif)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    // Le journal d'audit se lit sans `salary.read` : il renvoie à la ligne
    // d'historique, sans le montant ni le motif, qui peut le citer.
    op.auditer(
        "salary.revised",
        "salary_revision",
        Some(revision),
        None,
        Some(&json!({
            "contract_id": id,
            "effective_date": date,
            "retroactive": saisie.retroactive,
            "paid_until": versee_jusqu_au,
        })),
    )
    .await?;
    let montants = partout(&mut op, "salary.read").await?;
    let mut corps = json!({
        "id": revision,
        "contract_id": id,
        "effective_date": date,
        "reason": motif,
        "retroactive": saisie.retroactive,
        "runs_to_correct": cycles.iter().map(CyclePaie::en_json).collect::<Vec<_>>(),
        "salary_visible": montants,
    });
    if montants {
        corps["salary"] = json!({ "amount_minor": montant, "currency": contrat.currency });
    }
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

async fn est_proprietaire(op: &mut Operation<'_>) -> Result<bool, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "SELECT is_owner FROM tenant_memberships WHERE tenant_id = $1 AND user_id = $2",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_one(&mut **op)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cycle(status: &str, fin: &str) -> CyclePaie {
        CyclePaie {
            id: Uuid::nil(),
            period_label: format!("Paie au {fin}"),
            period_end: fin.parse().expect("date"),
            status: status.into(),
        }
    }

    #[test]
    fn une_paie_approuvee_bloque_une_paie_versee_demande_confirmation() {
        let code = |cycles: &[CyclePaie], retroactive| {
            regler_avec_la_paie(cycles, retroactive)
                .err()
                .map(|erreur| erreur.code().to_string())
        };
        let versee = [cycle("paid", "2026-10-31"), cycle("paid", "2026-11-30")];
        assert_eq!(code(&[], false), None);
        assert_eq!(code(&versee, false).as_deref(), Some("SALARY_PERIOD_PAID"));
        assert_eq!(code(&versee, true), None);
        let approuvee = [cycle("paid", "2026-10-31"), cycle("approved", "2026-11-30")];
        assert_eq!(
            code(&approuvee, true).as_deref(),
            Some("SALARY_PERIOD_APPROVED")
        );
    }
}
