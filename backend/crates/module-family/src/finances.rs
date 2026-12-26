//! `GET /family/children/{id}/finance` : factures émises, paiements reçus et
//! soldes par devise, calculés par le serveur (US-21-08) : facturé − avoirs −
//! payé. Les reçus se lisent sur `GET /finance/receipts/{id}/pdf`.

use std::collections::BTreeMap;

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Resultat};
use uuid::Uuid;

use crate::acces;
use crate::enfants::finances_visibles;
use crate::regles::{jour_local, montant_en_retard};
use crate::reponse::json_validable;

#[derive(sqlx::FromRow)]
struct Facture {
    id: Uuid,
    number: String,
    issue_date: Option<NaiveDate>,
    due_date: Option<NaiveDate>,
    currency: String,
    subtotal_minor: i64,
    discount_minor: i64,
    total_minor: i64,
    paid_minor: i64,
    credited_minor: i64,
    balance_minor: i64,
    status: String,
    overdue_minor: i64,
    next_due_date: Option<NaiveDate>,
    version: i64,
    class_id: Uuid,
    class_name: String,
    year_id: Uuid,
    year_name: String,
    /// Échéances en vigueur : celles de l'échéancier accordé, sinon des frais.
    installments: Value,
    /// Échéancier accordé et son motif, sans son auteur.
    payment_plan: Option<Value>,
    /// Avoirs et leur motif, sans leur auteur.
    credit_notes: Value,
    /// Frais facturés, remise déduite.
    lines: Value,
}

#[derive(Default)]
struct Total {
    facture: i64,
    avoir: i64,
    paye: i64,
    solde: i64,
    retard: i64,
    credit: i64,
}

type Paiement = (
    Uuid,
    String,
    DateTime<Utc>,
    i64,
    String,
    Uuid,
    String,
    Option<Uuid>,
    Option<String>,
);

/// Argent rendu. Son reçu se lit sur `GET /finance/refunds/{id}/pdf`.
#[derive(Serialize, sqlx::FromRow)]
struct Remboursement {
    id: Uuid,
    number: String,
    paid_at: Option<DateTime<Utc>>,
    amount_minor: i64,
    currency: String,
    reason: String,
    /// Numéro du paiement d'origine.
    payment: String,
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(eleve): Path<String>,
    entetes: HeaderMap,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let dossier = acces::exiger(&mut op, &eleve).await?;
    if !finances_visibles(&dossier, op.peut("invoice.read")) {
        return Err(ErreurApi::interdit());
    }
    let tenant_id = acteur.tenant_id();

    // Une facture sans numéro n'a jamais été émise, même annulée ensuite.
    let factures: Vec<Facture> = sqlx::query_as(concat!(
        "SELECT f.id, f.number, f.issue_date, f.currency, f.subtotal_minor,
                f.discount_minor, f.total_minor, f.paid_minor, f.credited_minor, f.balance_minor,
                f.status, f.version,
                c.id AS class_id, c.display_name AS class_name, y.id AS year_id,
                y.name AS year_name, ",
        montant_en_retard!(),
        " AS overdue_minor,
                CASE WHEN f.status IN ('issued', 'partially_paid')
                     THEN coalesce(tranches.prochaine, f.due_date) END AS next_due_date,
                coalesce(tranches.derniere, (
                    SELECT max(u.due_date) FROM payment_plans q
                    JOIN payment_plan_installments u ON u.tenant_id = q.tenant_id AND u.plan_id = q.id
                    WHERE q.tenant_id = f.tenant_id AND q.invoice_id = f.id AND q.ended_at IS NULL),
                    f.due_date) AS due_date,
                coalesce((SELECT jsonb_agg(jsonb_build_object(
                        'id', l.id, 'description', l.description,
                        'unit_amount_minor', l.unit_amount_minor, 'quantity', l.quantity,
                        'discount_minor', l.discount_minor, 'total_minor', l.total_minor)
                        ORDER BY l.id)
                    FROM invoice_lines l
                    WHERE l.tenant_id = f.tenant_id AND l.invoice_id = f.id), '[]') AS lines,
                coalesce(tranches.liste, '[]') AS installments,
                (SELECT jsonb_build_object('amount_minor', q.amount_minor, 'reason', q.reason,
                                           'granted_at', q.granted_at)
                   FROM payment_plans q
                  WHERE q.tenant_id = f.tenant_id AND q.invoice_id = f.id
                    AND q.ended_at IS NULL) AS payment_plan,
                coalesce((SELECT jsonb_agg(jsonb_build_object(
                        'id', n.id, 'number', n.number, 'amount_minor', n.amount_minor,
                        'released_minor', n.released_minor, 'reason', n.reason,
                        'issued_at', n.issued_at) ORDER BY n.issued_at, n.id)
                    FROM credit_notes n
                    WHERE n.tenant_id = f.tenant_id AND n.invoice_id = f.id), '[]') AS credit_notes
         FROM invoices f
         JOIN enrollments e ON e.tenant_id = f.tenant_id AND e.id = f.enrollment_id
         JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
         JOIN academic_years y ON y.tenant_id = f.tenant_id AND y.id = f.academic_year_id
         CROSS JOIN ",
        jour_local!(),
        "
         LEFT JOIN LATERAL (
             SELECT min(t.due_date) FILTER (WHERE t.paid_minor < t.amount_minor) AS prochaine,
                    max(t.due_date) FILTER (WHERE t.paid_minor < t.amount_minor) AS derniere,
                    jsonb_agg(jsonb_build_object(
                        'sequence', t.sequence, 'label', t.label, 'due_date', t.due_date,
                        'amount_minor', t.amount_minor, 'paid_minor', t.paid_minor,
                        'overdue', f.status IN ('issued', 'partially_paid')
                                   AND t.paid_minor < t.amount_minor AND t.due_date < j.jour)
                    ORDER BY t.sequence) AS liste
             FROM echeances_en_vigueur t
             WHERE t.tenant_id = f.tenant_id AND t.invoice_id = f.id) tranches ON true
         WHERE f.tenant_id = $1 AND f.student_id = $2 AND f.status <> 'draft'
           AND f.number IS NOT NULL
         ORDER BY f.issue_date DESC, f.number DESC",
    ))
    .bind(tenant_id)
    .bind(dossier.eleve)
    .fetch_all(&mut *op)
    .await?;
    let paiements: Vec<Paiement> = sqlx::query_as(
        "SELECT p.id, p.number, p.paid_at, p.amount_minor, p.currency, m.id, m.name, r.id, r.number
         FROM payments p
         JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
         LEFT JOIN receipts r ON r.tenant_id = p.tenant_id AND r.payment_id = p.id
         WHERE p.tenant_id = $1 AND p.student_id = $2 AND p.status = 'validated'
         ORDER BY p.paid_at DESC, p.number DESC",
    )
    .bind(tenant_id)
    .bind(dossier.eleve)
    .fetch_all(&mut *op)
    .await?;
    let remboursements: Vec<Remboursement> = sqlx::query_as(
        "SELECT r.id, r.number, r.paid_at, r.amount_minor, r.currency, r.reason, p.number AS payment
         FROM refunds r
         JOIN payments p ON p.tenant_id = r.tenant_id AND p.id = r.payment_id
         WHERE r.tenant_id = $1 AND p.student_id = $2 AND r.status = 'paid'
         ORDER BY r.paid_at DESC, r.number DESC",
    )
    .bind(tenant_id)
    .bind(dossier.eleve)
    .fetch_all(&mut *op)
    .await?;
    let credits: Vec<(String, i64)> = sqlx::query_as(
        "SELECT currency, sum(remaining_minor)::bigint FROM student_credits
         WHERE tenant_id = $1 AND student_id = $2 AND status = 'available'
           AND remaining_minor > 0
         GROUP BY currency",
    )
    .bind(tenant_id)
    .bind(dossier.eleve)
    .fetch_all(&mut *op)
    .await?;
    op.auditer(
        "family.finance_read",
        "student",
        Some(dossier.eleve),
        None,
        None,
    )
    .await?;
    op.valider().await?;

    let mut totaux: BTreeMap<&str, Total> = BTreeMap::new();
    for facture in factures.iter().filter(|facture| facture.status != "void") {
        let total = totaux.entry(&facture.currency).or_default();
        total.facture += facture.total_minor;
        total.avoir += facture.credited_minor;
        total.paye += facture.paid_minor;
        total.solde += facture.balance_minor;
        total.retard += facture.overdue_minor;
    }
    for (devise, credit) in &credits {
        totaux.entry(devise).or_default().credit = *credit;
    }

    let eleve = dossier.ref_eleve();
    json_validable(
        &entetes,
        &json!({
            "currency_totals": totaux.iter().map(|(devise, total)| json!({
                "currency": devise,
                "invoiced_minor": total.facture,
                "credited_minor": total.avoir,
                "paid_minor": total.paye,
                "balance_minor": total.solde,
                "overdue_minor": total.retard,
                "credit_minor": total.credit,
            })).collect::<Vec<_>>(),
            "invoices": factures.iter().map(|facture| json!({
                "id": facture.id,
                "number": facture.number,
                "student": eleve,
                "class": { "id": facture.class_id, "display_name": facture.class_name },
                "year": { "id": facture.year_id, "name": facture.year_name },
                "issue_date": facture.issue_date,
                "due_date": facture.due_date,
                "next_due_date": facture.next_due_date,
                "currency": facture.currency,
                "subtotal_minor": facture.subtotal_minor,
                "discount_minor": facture.discount_minor,
                "total_minor": facture.total_minor,
                "paid_minor": facture.paid_minor,
                "credited_minor": facture.credited_minor,
                "balance_minor": facture.balance_minor,
                "status": facture.status,
                "overdue": facture.overdue_minor > 0,
                "overdue_minor": facture.overdue_minor,
                "installments": facture.installments,
                "payment_plan": facture.payment_plan,
                "credit_notes": facture.credit_notes,
                "lines": facture.lines,
                "version": facture.version,
            })).collect::<Vec<_>>(),
            "payments": paiements.iter()
                .map(|(id, numero, paye_le, montant, devise, moyen, nom, recu, numero_recu)| json!({
                    "id": id,
                    "number": numero,
                    "paid_at": paye_le,
                    "amount_minor": montant,
                    "currency": devise,
                    "method": { "id": moyen, "name": nom },
                    "receipt_id": recu,
                    "receipt_number": numero_recu,
                }))
                .collect::<Vec<_>>(),
            "refunds": remboursements,
        }),
    )
}
