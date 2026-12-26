//! Cycle inverse (US-14-07) : annuler une paie approuvée ou versée.
//!
//! La demande crée un cycle aux montants opposés. Rien ne change tant qu'une
//! autre personne ne l'a pas approuvé. Approuvé, il annule l'original dans la
//! même transaction : avances rétablies, absences et heures rendues au mois, et
//! chaque salaire déjà versé devient une somme à récupérer.

use serde_json::json;
use socle::notifier::Notification;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::commun::Etablissement;
use crate::cycles::{Cycle, verrouiller};
use crate::variables;
use crate::versements::{self, Suite};

/// Demande d'annulation d'un cycle déjà verrouillé. Rend le cycle inverse.
pub(crate) async fn demander(
    op: &mut Operation<'_>,
    cycle: &Cycle,
    motif: &str,
) -> Result<Uuid, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    exiger_annulable(op, cycle).await?;
    let inverse = Uuid::now_v7();
    let libelle = format!("{}, annulation", cycle.period_label);
    sqlx::query(
        "INSERT INTO payroll_runs
             (id, tenant_id, period_label, period_start, period_end, base_currency,
              exchange_rate_id, working_days, status, total_gross_base_minor, total_net_base_minor,
              reverses_run_id, correction_reason, created_by, calculated_at)
         SELECT $3, tenant_id, $4, period_start, period_end, base_currency, exchange_rate_id,
                working_days, 'calculated', -total_gross_base_minor, -total_net_base_minor, id, $5,
                $6, now()
         FROM payroll_runs WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(inverse)
    .bind(&libelle)
    .bind(motif)
    .bind(user_id)
    .execute(&mut **op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "payroll_runs_inverse_unique",
                "PAYROLL_REVERSAL_PENDING",
                DEMANDE_EN_COURS,
            )],
        )
    })?;
    sqlx::query(
        "INSERT INTO payroll_items
             (id, tenant_id, payroll_run_id, employee_id, contract_id, currency, days_covered,
              days_in_period, base_salary_minor, gross_minor, deductions_minor, advances_minor,
              employer_minor, already_settled_minor, overpaid_minor, net_minor, base_net_minor)
         SELECT gen_random_uuid(), tenant_id, $3, employee_id, contract_id, currency, days_covered,
                days_in_period, -base_salary_minor, -gross_minor, -deductions_minor,
                -advances_minor, -employer_minor, -already_settled_minor, -overpaid_minor,
                -net_minor, -base_net_minor
         FROM payroll_items WHERE tenant_id = $1 AND payroll_run_id = $2",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(inverse)
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "INSERT INTO payroll_item_details
             (id, tenant_id, payroll_item_id, component_id, advance_id, label, kind, percentage,
              quantity, base_amount_minor, amount_minor, note, sequence)
         SELECT gen_random_uuid(), d.tenant_id, n.id, d.component_id, d.advance_id, d.label, d.kind,
                d.percentage, d.quantity, d.base_amount_minor, -d.amount_minor, d.note, d.sequence
         FROM payroll_item_details d
         JOIN payroll_items i ON i.tenant_id = d.tenant_id AND i.id = d.payroll_item_id
         JOIN payroll_items n ON n.tenant_id = i.tenant_id AND n.payroll_run_id = $3
              AND n.employee_id = i.employee_id
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .bind(inverse)
    .execute(&mut **op)
    .await?;
    op.auditer(
        "payroll.run_created",
        "payroll_run",
        Some(inverse),
        None,
        Some(&json!({
            "period_label": libelle,
            "status": "calculated",
            "reverses_run_id": cycle.id,
            "reason": motif,
        })),
    )
    .await?;
    Ok(inverse)
}

const DEMANDE_EN_COURS: &str =
    "L'annulation de ce cycle est demandée et attend une décision : approuvez-la ou retirez-la.";

/// Refuse un versement ou un correctif tant qu'une annulation est demandée.
pub(crate) async fn exiger_aucune_demande(
    op: &mut Operation<'_>,
    cycle: &Cycle,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let demandee: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payroll_runs
                         WHERE tenant_id = $1 AND reverses_run_id = $2 AND status = 'calculated')",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .fetch_one(&mut **op)
    .await?;
    if demandee {
        return Err(ErreurApi::conflit(
            "PAYROLL_REVERSAL_PENDING",
            DEMANDE_EN_COURS,
        ));
    }
    Ok(())
}

/// Un correctif part de ce que ce cycle a réglé, et une dette entamée a déjà
/// changé une autre paie : dans ces deux cas, l'annuler laisserait un écart.
async fn exiger_annulable(op: &mut Operation<'_>, cycle: &Cycle) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let suite: Option<String> = sqlx::query_scalar(
        "SELECT period_label FROM payroll_runs
         WHERE tenant_id = $1 AND corrects_run_id = $2 AND id <> $3 AND created_at > $4
           AND status <> 'cancelled'
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(tenant_id)
    .bind(cycle.corrects_run_id.unwrap_or(cycle.id))
    .bind(cycle.id)
    .bind(cycle.created_at)
    .fetch_optional(&mut **op)
    .await?;
    if let Some(suite) = suite {
        return Err(ErreurApi::conflit(
            "PAYROLL_HAS_CORRECTION",
            format!("Le cycle « {suite} » part de celui-ci : annulez-le d'abord."),
        ));
    }
    let entamee: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employee_advances a
                         WHERE a.tenant_id = $1 AND a.origin_run_id = $2
                           AND a.status <> 'cancelled'
                           AND (a.remaining_minor < a.amount_minor
                                OR EXISTS (SELECT 1 FROM employee_advance_reservations r
                                            WHERE r.tenant_id = a.tenant_id
                                              AND r.advance_id = a.id)))",
    )
    .bind(tenant_id)
    .bind(cycle.id)
    .fetch_one(&mut **op)
    .await?;
    if entamee {
        return Err(ErreurApi::conflit(
            "PAYROLL_DEBT_STARTED",
            "Un trop-perçu constaté par ce correctif est déjà retenu ou remboursé, au moins en \
             partie : ouvrez un nouveau correctif depuis le cycle d'origine.",
        ));
    }
    Ok(())
}

/// Le cycle inverse est approuvé : il s'applique aussitôt à l'original.
pub(crate) async fn appliquer(
    op: &mut Operation<'_>,
    inverse: &Cycle,
    origine: Uuid,
    derogation: Option<String>,
) -> Result<(), ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let cycle = verrouiller(op, origine).await?;
    exiger_annulable(op, &cycle).await?;
    let motif = inverse.correction_reason.as_deref().unwrap_or_default();
    let versees: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i.id FROM payroll_items i
         JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
         JOIN payslip_payments v ON v.tenant_id = f.tenant_id AND v.payslip_id = f.id
              AND v.status = 'paid'
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2 ORDER BY i.id",
    )
    .bind(tenant_id)
    .bind(origine)
    .fetch_all(&mut **op)
    .await?;
    versements::retablir_avances(op, &versees).await?;
    // Trop-perçus constatés par un correctif : il n'existe plus, eux non plus.
    sqlx::query(
        "UPDATE employee_advances
         SET status = 'cancelled', cancel_reason = $3, updated_at = now()
         WHERE tenant_id = $1 AND origin_run_id = $2 AND status <> 'cancelled'",
    )
    .bind(tenant_id)
    .bind(origine)
    .bind(format!("Correctif annulé : {motif}"))
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "UPDATE payroll_runs
         SET status = 'applied', approved_by = $3, approved_at = now(),
             approval_exception_reason = $4, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(inverse.id)
    .bind(user_id)
    .bind(&derogation)
    .execute(&mut **op)
    .await?;
    let a_recuperer = creer_dettes(op, inverse, &cycle, &versees).await?;
    sqlx::query(
        "UPDATE payroll_runs
         SET status = 'cancelled', cancel_reason = $3, cancelled_by = $4, cancelled_at = now(),
             updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(origine)
    .bind(motif)
    .bind(user_id)
    .execute(&mut **op)
    .await?;
    variables::liberer(op, &cycle).await?;
    op.auditer(
        "payroll.run_approved",
        "payroll_run",
        Some(inverse.id),
        Some(&json!({ "status": inverse.status })),
        Some(&json!({
            "status": "applied",
            "reverses_run_id": origine,
            "exception_reason": derogation,
            "debt_count": a_recuperer,
        })),
    )
    .await?;
    op.auditer(
        "payroll.run_cancelled",
        "payroll_run",
        Some(origine),
        Some(&json!({ "status": cycle.status })),
        Some(&json!({
            "status": "cancelled", "reason": motif, "reversed_by_run_id": inverse.id,
        })),
    )
    .await?;
    // Approuvée mais jamais versée, une paie n'a encore donné aucune fiche.
    let emises: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i.id FROM payroll_items i
         JOIN payslips f ON f.tenant_id = i.tenant_id AND f.payroll_item_id = i.id
         WHERE i.tenant_id = $1 AND i.payroll_run_id = $2",
    )
    .bind(tenant_id)
    .bind(origine)
    .fetch_all(&mut **op)
    .await?;
    versements::prevenir_employes(op, &cycle, &emises, Suite::Annulee).await?;
    op.notifier(
        &[inverse.created_by],
        &Notification {
            type_code: "payroll.run_reversed",
            titre: "Paie annulée",
            corps: &format!(
                "L'annulation du cycle « {} » est approuvée.",
                cycle.period_label
            ),
            lien: Some(&format!("/personnel/paie/{}", inverse.id)),
            donnees: json!({ "run_id": inverse.id }),
        },
    )
    .await?;
    Ok(())
}

/// Chaque net déjà versé devient une avance, retenue ensuite comme les autres ou
/// remboursée. Datée dans le mois annulé, elle se retient dès le cycle qui le
/// remplace : le salarié ne reçoit alors que la différence.
async fn creer_dettes(
    op: &mut Operation<'_>,
    inverse: &Cycle,
    cycle: &Cycle,
    versees: &[Uuid],
) -> Result<u64, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let jour = Etablissement::lire(op).await?.jour;
    Ok(sqlx::query(
        "INSERT INTO employee_advances
             (id, tenant_id, employee_id, amount_minor, currency, remaining_minor, request_date,
              reason, status, requested_by, approved_by, approved_at, origin_run_id)
         SELECT gen_random_uuid(), i.tenant_id, i.employee_id, i.net_minor, i.currency,
                i.net_minor, $3, $4, 'approved', $5, $6, now(), $7
         FROM payroll_items i
         WHERE i.tenant_id = $1 AND i.id = ANY($2) AND i.net_minor > 0",
    )
    .bind(tenant_id)
    .bind(versees)
    .bind(jour.min(cycle.period_end))
    .bind(format!(
        "Paie annulée : {}",
        cycle.period_label.to_lowercase()
    ))
    .bind(inverse.created_by)
    .bind(user_id)
    .bind(inverse.id)
    .execute(&mut **op)
    .await?
    .rows_affected())
}
