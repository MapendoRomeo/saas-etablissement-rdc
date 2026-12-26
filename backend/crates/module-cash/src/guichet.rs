//! Données du guichet en un seul appel : moyens d'encaissement, taux en vigueur
//! et, pour un élève, factures dues, crédits et payeurs habituels. Sur une
//! connexion lente, c'est un aller-retour au lieu de six.

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Resultat};
use uuid::Uuid;

use crate::commun::{Etablissement, TauxEnVigueur, exiger_eleve, nom_personne, taux_en_vigueur};
use crate::credits::credits_disponibles;
use crate::encaissement::ELEVE_INTROUVABLE;

#[derive(Debug, Deserialize)]
pub struct Filtres {
    student_id: Option<Uuid>,
    /// Jour de réception choisi : le taux affiché est celui de ce jour.
    received_on: Option<NaiveDate>,
}

const MOYENS: &str = "SELECT jsonb_build_object(
    'methods', (SELECT coalesce(jsonb_agg(jsonb_build_object('id', m.id, 'name', m.name,
            'kind', m.kind, 'requires_reference', m.requires_reference)
            ORDER BY (m.kind = 'cash') DESC, m.name), '[]'::jsonb)
        FROM payment_methods m WHERE m.tenant_id = $1 AND m.active),
    'registers', (SELECT coalesce(jsonb_agg(jsonb_build_object('id', g.id, 'name', g.name,
            'currency', g.currency, 'session', CASE WHEN s.id IS NOT NULL
                THEN jsonb_build_object('id', s.id, 'opened_at', s.opened_at,
                     'mine', s.cashier_user_id = $2) END)
            ORDER BY g.name), '[]'::jsonb)
        FROM cash_registers g
        LEFT JOIN cash_sessions s ON s.tenant_id = g.tenant_id AND s.cash_register_id = g.id
             AND s.status = 'open'
       WHERE g.tenant_id = $1 AND g.active))";

/// Factures dues triées par échéance : c'est l'ordre d'affectation proposé.
/// Le retard suit la définition du module Factures (échéance dépassée non soldée).
const ELEVE: &str = concat!(
    "SELECT jsonb_build_object(
        'student', jsonb_build_object('id', s.id, 'matricule', s.matricule, 'display_name', ",
    nom_personne!(),
    "),
        'class', (SELECT jsonb_build_object('id', c.id, 'display_name', c.display_name)
            FROM enrollments e JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
           WHERE e.tenant_id = s.tenant_id AND e.student_id = s.id
           ORDER BY (e.status = 'active') DESC, e.enrollment_date DESC LIMIT 1),
        'payers', (SELECT coalesce(jsonb_agg(x.nom ORDER BY x.principal DESC, x.nom), '[]'::jsonb)
            FROM (SELECT ",
    nom_personne!(),
    " AS nom, bool_or(gs.is_primary) AS principal
                    FROM guardian_students gs
                    JOIN guardians g ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id
                    JOIN persons pe ON pe.tenant_id = g.tenant_id AND pe.id = g.person_id
                   WHERE gs.tenant_id = s.tenant_id AND gs.student_id = s.id
                     AND gs.status = 'active' AND g.status = 'active' GROUP BY 1) x),
        'known_payers', (SELECT coalesce(jsonb_agg(jsonb_build_object('type', x.genre,
                'person_id', x.id, 'name', x.nom)
                ORDER BY x.rang, x.nom), '[]'::jsonb)
            FROM (SELECT 'guardian' AS genre, pe.id, ",
    nom_personne!(),
    " AS nom, CASE WHEN bool_or(gs.is_primary) THEN 0 ELSE 1 END AS rang
                    FROM guardian_students gs
                    JOIN guardians g ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id
                    JOIN persons pe ON pe.tenant_id = g.tenant_id AND pe.id = g.person_id
                   WHERE gs.tenant_id = s.tenant_id AND gs.student_id = s.id
                     AND gs.status = 'active' AND g.status = 'active' GROUP BY pe.id, 3
                  UNION ALL
                  SELECT 'student', pe.id, ",
    nom_personne!(),
    ", 2) x),
        'invoices', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'id', i.id, 'number', i.number, 'currency', i.currency, 'status', i.status,
                'issue_date', i.issue_date, 'due_date', coalesce(e.derniere, i.due_date),
                'total_minor', i.total_minor, 'paid_minor', i.paid_minor,
                'credited_minor', i.credited_minor, 'balance_minor', i.balance_minor,
                'next_due_date', coalesce(e.prochaine, i.due_date),
                'overdue_minor', e.retard,
                'label', (SELECT string_agg(l.description, ', ' ORDER BY l.id)
                    FROM invoice_lines l
                   WHERE l.tenant_id = i.tenant_id AND l.invoice_id = i.id))
                ORDER BY coalesce(e.prochaine, i.due_date), i.issue_date, i.number), '[]'::jsonb)
            FROM invoices i
            LEFT JOIN LATERAL (
                SELECT min(n.due_date) FILTER (WHERE n.paid_minor < n.amount_minor) AS prochaine,
                       max(n.due_date) FILTER (WHERE n.paid_minor < n.amount_minor) AS derniere,
                       coalesce(sum(n.amount_minor - n.paid_minor)
                           FILTER (WHERE n.due_date < $3), 0) AS retard
                  FROM echeances_en_vigueur n
                 WHERE n.tenant_id = i.tenant_id AND n.invoice_id = i.id) e ON true
           WHERE i.tenant_id = s.tenant_id AND i.student_id = s.id
             AND i.status IN ('issued', 'partially_paid') AND i.balance_minor > 0),
        'credits', (SELECT coalesce(jsonb_agg(jsonb_build_object('id', x.id,
                'payment', jsonb_build_object('id', p.id, 'number', p.number),
                'currency', x.currency, 'remaining_minor', x.remaining_minor)
                ORDER BY x.created_at), '[]'::jsonb)
            FROM ",
    credits_disponibles!(),
    "
            JOIN payments p ON p.tenant_id = x.tenant_id AND p.id = x.source_payment_id
           WHERE x.tenant_id = s.tenant_id AND x.student_id = s.id))
     FROM students s
     JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
     WHERE s.tenant_id = $1 AND s.id = $2"
);

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.create").await?;
    let etablissement = Etablissement::lire(&mut op).await?;
    let mut corps: Value = sqlx::query_scalar(MOYENS)
        .bind(acteur.tenant_id())
        .bind(acteur.user_id())
        .fetch_one(&mut *op)
        .await?;
    let taux = taux_en_vigueur(&mut op, filtres.received_on).await?;
    corps["base_currency"] = json!(etablissement.devise);
    corps["today"] = json!(etablissement.jour);
    corps["exchange_rate"] = json!(taux.as_ref().map(TauxEnVigueur::json));
    corps["situation"] = match filtres.student_id {
        None => Value::Null,
        Some(eleve) => {
            exiger_eleve(&mut op, "payment.create", eleve, ELEVE_INTROUVABLE).await?;
            sqlx::query_scalar::<_, Value>(ELEVE)
                .bind(acteur.tenant_id())
                .bind(eleve)
                .bind(etablissement.jour)
                .fetch_optional(&mut *op)
                .await?
                .ok_or_else(|| ErreurApi::introuvable(ELEVE_INTROUVABLE))?
        }
    };
    op.valider().await?;
    Ok(Json(corps).into_response())
}
