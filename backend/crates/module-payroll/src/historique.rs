//! Historique de paie d'un employé (FR-PAY-007, UC-HR-004) : mois par mois, ce qu'il a
//! touché et ce qui a changé dans ses contrats et son salaire. Un changement au premier
//! du mois, invisible sur la fiche de paie, s'y lit comme les autres.
//!
//! Mêmes droits que les salaires : `payroll.read` et `salary.read`, pour toute l'école.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Pagination, Resultat, page};

use crate::commun::{Filtres, Identifiant, exiger_partout, introuvable};

/// Mois où l'employé `$2` a été payé ou dont son contrat a changé. Un cycle inverse n'y
/// figure pas : la paie qu'il annule le dit déjà. Rien de ce qui est encore à venir.
macro_rules! sql_historique {
    ($suite:literal) => {
        concat!(
            "WITH paies AS (
                 SELECT r.period_start AS mois, r.created_at AS rang, jsonb_build_object(
                            'run_id', r.id, 'period_label', r.period_label,
                            'correction', r.corrects_run_id IS NOT NULL,
                            'payslip_id', f.id, 'number', f.number,
                            'payment_status', ",
            crate::etat_de_fiche!(),
            ", 'payment_date', v.payment_date,
                            'contract_type', y.name, 'contract_start', c.start_date,
                            'currency', i.currency, 'base_salary_minor', i.base_salary_minor,
                            'gross_minor', i.gross_minor, 'deductions_minor', i.deductions_minor,
                            'advances_minor', i.advances_minor,
                            'already_settled_minor', i.already_settled_minor,
                            'overpaid_minor', i.overpaid_minor, 'net_minor', i.net_minor,
                            'paid_currency', coalesce(v.currency, i.currency),
                            'paid_minor', coalesce(v.amount_minor, i.net_minor)) AS paie
                   FROM payroll_items i
                   JOIN payroll_runs r ON r.tenant_id = i.tenant_id AND r.id = i.payroll_run_id
                   LEFT JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
                   LEFT JOIN payslip_payments v ON v.tenant_id = f.tenant_id
                        AND v.payslip_id = f.id AND v.status = 'paid'
                   LEFT JOIN contracts c ON c.tenant_id = i.tenant_id AND c.id = i.contract_id
                   LEFT JOIN contract_types y ON y.tenant_id = c.tenant_id
                        AND y.id = c.contract_type_id
                  WHERE i.tenant_id = $1 AND i.employee_id = $2 AND r.reverses_run_id IS NULL
                    AND (r.status IN ('approved', 'paid')
                         OR (r.status = 'cancelled' AND f.id IS NOT NULL))),
             contrats AS (
                 SELECT c.id, c.start_date, c.end_date, c.currency, c.base_salary_minor,
                        y.name AS nature
                   FROM contracts c
                   JOIN contract_types y ON y.tenant_id = c.tenant_id AND y.id = c.contract_type_id
                  WHERE c.tenant_id = $1 AND c.employee_id = $2
                    AND c.status IN ('active', 'suspended', 'ended', 'terminated')),
             changements AS (
                 SELECT c.start_date AS jour, 2 AS rang, jsonb_build_object(
                            'kind', 'contract_started', 'date', c.start_date,
                            'contract_type', c.nature, 'currency', c.currency,
                            'from_minor', NULL, 'to_minor', c.base_salary_minor,
                            'reason', NULL) AS changement
                   FROM contrats c
                  UNION ALL
                 SELECT c.end_date, 1, jsonb_build_object(
                            'kind', 'contract_ended', 'date', c.end_date,
                            'contract_type', c.nature, 'currency', c.currency,
                            'from_minor', NULL, 'to_minor', NULL, 'reason', NULL)
                   FROM contrats c WHERE c.end_date IS NOT NULL
                  UNION ALL
                 SELECT s.effective_date, 3, jsonb_build_object(
                            'kind', 'salary_changed', 'date', s.effective_date,
                            'contract_type', c.nature, 'currency', s.currency,
                            'from_minor', coalesce(lag(s.base_salary_minor) OVER (
                                PARTITION BY s.contract_id
                                ORDER BY s.effective_date, s.created_at), c.base_salary_minor),
                            'to_minor', s.base_salary_minor, 'reason', s.reason)
                   FROM salary_revisions s JOIN contrats c ON c.id = s.contract_id
                  WHERE s.tenant_id = $1),
             passes AS (
                 SELECT date_trunc('month', jour)::date AS mois, jour, rang, changement
                   FROM changements
                  WHERE jour <= (now() AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date),
             mois AS (SELECT mois FROM paies UNION SELECT mois FROM passes)",
            $suite
        )
    };
}

/// `GET /payroll/employees/{id}/history`, du mois le plus récent au plus ancien.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(pagination): Filtres<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "payroll.read").await?;
    exiger_partout(&mut op, "salary.read").await?;
    let connu: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employees WHERE tenant_id = $1 AND id = $2)",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if !connu {
        return Err(introuvable());
    }
    let total: i64 = sqlx::query_scalar(sql_historique!(" SELECT count(*) FROM mois"))
        .bind(acteur.tenant_id())
        .bind(id)
        .fetch_one(&mut *op)
        .await?;
    let lignes: Vec<(NaiveDate, Value, Value)> = sqlx::query_as(sql_historique!(
        " SELECT m.mois,
                 coalesce((SELECT jsonb_agg(p.paie ORDER BY p.rang) FROM paies p
                            WHERE p.mois = m.mois), '[]'::jsonb),
                 coalesce((SELECT jsonb_agg(c.changement ORDER BY c.jour, c.rang) FROM passes c
                            WHERE c.mois = m.mois), '[]'::jsonb)
            FROM mois m ORDER BY m.mois DESC LIMIT $3 OFFSET $4"
    ))
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items = lignes
        .into_iter()
        .map(|(mois, paies, changements)| {
            json!({
                "month": mois.format("%Y-%m").to_string(),
                "pays": paies,
                "changes": changements,
            })
        })
        .collect();
    Ok(Json(page::<Value>(items, total, &pagination)).into_response())
}
