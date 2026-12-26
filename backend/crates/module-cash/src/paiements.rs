//! Journal des paiements, fiche et annulation (US-13-04, US-13-08). Un paiement
//! validé ne se modifie ni ne se supprime : l'annulation motivée libère ses
//! affectations et recalcule les factures.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{Controle, annee_close, exiger_eleve, motif, nom_personne, vue_familiale};
use crate::encaissement::{prevenir_famille, recalculer_factures};
use crate::sessions::solde_attendu;

pub const PAIEMENT_INTROUVABLE: &str = "Paiement introuvable.";

/// Champs communs au journal et à la fiche. Alias : `p` paiement, `m` mode,
/// `s` élève, `pe` personne, `r` reçu, `o` auteur. Une famille lit le nom du
/// caissier, qui figure sur son reçu, mais ni son compte ni l'adresse e-mail qui
/// lui sert de libellé à défaut de nom ; `$familiale` est ce paramètre.
macro_rules! resume {
    ($familiale:literal) => {
        concat!(
            "jsonb_build_object(
                'id', p.id, 'number', p.number, 'status', p.status, 'paid_at', p.paid_at,
                'received_on', (p.paid_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date,
                'recorded_at', p.created_at,
                'student', jsonb_build_object('id', s.id, 'matricule', s.matricule,
                    'display_name', ",
            nom_personne!(),
            "),
                'class', (SELECT jsonb_build_object('id', c.id, 'display_name', c.display_name)
                    FROM enrollments e
                    JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
                   WHERE e.tenant_id = p.tenant_id AND e.student_id = p.student_id
                     AND e.academic_year_id = p.academic_year_id
                   ORDER BY (e.status = 'active') DESC, e.enrollment_date DESC LIMIT 1),
                'payer_name', p.payer_name, 'payer_type', p.payer_type,
                'amount_minor', p.amount_minor, 'currency', p.currency,
                'base_amount_minor', p.base_amount_minor, 'base_currency', p.base_currency,
                'method', jsonb_build_object('id', m.id, 'name', m.name, 'kind', m.kind),
                'reference', p.reference,
                'cashier', CASE WHEN ",
            $familiale,
            " THEN (SELECT jsonb_build_object('label', concat_ws(' ', q.first_name, q.last_name))
                              FROM persons q
                             WHERE q.tenant_id = p.tenant_id AND q.user_id = p.cashier_user_id)
                    WHEN o.user_id IS NOT NULL
                    THEN jsonb_build_object('user_id', o.user_id, 'label', o.label) END,
                'receipt', CASE WHEN r.id IS NOT NULL
                    THEN jsonb_build_object('id', r.id, 'number', r.number) END,
                'refunded_minor', (SELECT coalesce(sum(f.amount_minor), 0) FROM refunds f
                    WHERE f.tenant_id = p.tenant_id AND f.payment_id = p.id AND f.status = 'paid'))"
        )
    };
}

macro_rules! jointures {
    () => {
        " JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
          JOIN students s ON s.tenant_id = p.tenant_id AND s.id = p.student_id
          JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
          LEFT JOIN receipts r ON r.tenant_id = p.tenant_id AND r.payment_id = p.id "
    };
}

/// Paramètres : établissement, paiement, vue familiale (sans donnée interne).
const FICHE: &str = concat!(
    "SELECT ",
    resume!("$3"),
    " || jsonb_build_object(
        'year', jsonb_build_object('id', y.id, 'name', y.name, 'status', y.status),
        'cash_register', CASE WHEN g.id IS NOT NULL
            THEN jsonb_build_object('id', g.id, 'name', g.name) END,
        'cash_session', CASE WHEN k.id IS NOT NULL AND NOT $3
            THEN jsonb_build_object('id', k.id, 'status', k.status) END,
        'exchange_rate', (SELECT jsonb_build_object('id', t.id, 'from_currency', t.from_currency,
                'to_currency', t.to_currency, 'rate', t.rate::text, 'effective_at', t.effective_at)
            FROM exchange_rates t WHERE t.tenant_id = p.tenant_id AND t.id = p.exchange_rate_id),
        'reversed_at', p.reversed_at,
        'reversal_reason', p.reversal_reason,
        'reversed_by', CASE WHEN p.reversed_by IS NOT NULL AND NOT $3
            THEN (SELECT jsonb_build_object('user_id', l.user_id, 'label', l.label)
                    FROM libelles_comptes(ARRAY[p.reversed_by]) l) END,
        'allocations', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'id', a.id,
                'invoice', jsonb_build_object('id', i.id, 'number', i.number),
                'invoice_currency', i.currency,
                'amount_invoice_minor', a.amount_invoice_minor,
                'amount_payment_minor', a.amount_payment_minor,
                'amount_base_minor', a.amount_base_minor,
                'created_at', a.created_at) ORDER BY a.created_at, a.id), '[]'::jsonb)
            FROM payment_allocations a
            JOIN invoices i ON i.tenant_id = a.tenant_id AND i.id = a.invoice_id
           WHERE a.tenant_id = p.tenant_id AND a.payment_id = p.id
             AND (a.reversed_at IS NULL OR (p.status = 'reversed' AND a.reversed_at = p.reversed_at))),
        'credit', (SELECT jsonb_build_object('id', (array_agg(x.id ORDER BY x.created_at, x.id))[1],
                'amount_minor', sum(x.amount_minor)::bigint,
                'remaining_minor', sum(x.remaining_minor)::bigint, 'currency', p.currency,
                'status', CASE WHEN bool_or(x.status = 'available') THEN 'available'
                    ELSE (array_agg(x.status ORDER BY x.updated_at DESC, x.id DESC))[1] END)
            FROM student_credits x
           WHERE x.tenant_id = p.tenant_id AND x.source_payment_id = p.id HAVING count(*) > 0),
        'refunds', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'id', f.id, 'number', f.number, 'amount_minor', f.amount_minor,
                'currency', f.currency, 'status', f.status, 'reason', f.reason,
                'created_at', f.created_at, 'paid_at', f.paid_at) ORDER BY f.created_at), '[]'::jsonb)
            FROM refunds f
           WHERE f.tenant_id = p.tenant_id AND f.payment_id = p.id
             AND (NOT $3 OR f.status = 'paid')),
        'refundable_minor', CASE WHEN p.status <> 'validated' THEN 0
            WHEN y.status IN ('closed', 'archived') THEN greatest(0, d.credit - d.en_cours)
            ELSE p.amount_minor - d.demande END,
        'reversible', p.status = 'validated' AND y.status NOT IN ('closed', 'archived')
            AND NOT EXISTS (SELECT 1 FROM refunds f WHERE f.tenant_id = p.tenant_id
                             AND f.payment_id = p.id AND f.status <> 'rejected')
            AND (m.kind <> 'cash' OR k.status = 'open'))
     FROM payments p",
    jointures!(),
    " JOIN academic_years y ON y.tenant_id = p.tenant_id AND y.id = p.academic_year_id
      CROSS JOIN LATERAL (
          SELECT coalesce(sum(f.amount_minor) FILTER (WHERE f.status <> 'rejected'), 0) AS demande,
                 coalesce(sum(f.amount_minor) FILTER (WHERE f.status IN ('requested', 'approved')), 0)
                     AS en_cours,
                 (SELECT coalesce(sum(x.remaining_minor), 0) FROM student_credits x
                   WHERE x.tenant_id = p.tenant_id AND x.source_payment_id = p.id) AS credit
            FROM refunds f WHERE f.tenant_id = p.tenant_id AND f.payment_id = p.id) d
      LEFT JOIN cash_registers g ON g.tenant_id = p.tenant_id AND g.id = p.cash_register_id
      LEFT JOIN cash_sessions k ON k.tenant_id = p.tenant_id AND k.id = p.cash_session_id
      LEFT JOIN LATERAL libelles_comptes(ARRAY[p.cashier_user_id]) o ON true
     WHERE p.tenant_id = $1 AND p.id = $2"
);

pub async fn fiche(op: &mut Operation<'_>, id: Uuid, familiale: bool) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_scalar(FICHE)
        .bind(tenant_id)
        .bind(id)
        .bind(familiale)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable(PAIEMENT_INTROUVABLE))
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.read").await?;
    let eleve = eleve_du_paiement(&mut op, id).await?;
    exiger_eleve(&mut op, "payment.read", eleve, PAIEMENT_INTROUVABLE).await?;
    let familiale = vue_familiale(&op.perimetre("payment.read").await?);
    let corps = fiche(&mut op, id, familiale).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub async fn eleve_du_paiement(op: &mut Operation<'_>, id: Uuid) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_scalar("SELECT student_id FROM payments WHERE tenant_id = $1 AND id = $2")
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable(PAIEMENT_INTROUVABLE))
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    q: Option<String>,
    student_id: Option<Uuid>,
    payment_method_id: Option<Uuid>,
    cash_session_id: Option<Uuid>,
    currency: Option<String>,
    status: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    sort: Option<String>,
}

/// Paramètres 1 à 13, partagés par la page et les totaux.
macro_rules! conditions {
    () => {
        "p.tenant_id = $1
         AND ($2::boolean OR p.student_id = ANY($3) OR EXISTS (
              SELECT 1 FROM enrollments e WHERE e.tenant_id = p.tenant_id
                 AND e.student_id = p.student_id AND e.status = 'active' AND e.class_id = ANY($4)))
         AND ($5::uuid IS NULL OR p.student_id = $5)
         AND ($6::uuid IS NULL OR p.payment_method_id = $6)
         AND ($7::uuid IS NULL OR p.cash_session_id = $7)
         AND ($8::text IS NULL OR p.currency = $8)
         AND ($9::text IS NULL OR p.status = $9)
         AND ($10::date IS NULL OR (p.paid_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date >= $10)
         AND ($11::date IS NULL OR (p.paid_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date <= $11)
         AND ($12::text IS NULL OR pe.search_name LIKE $12 OR s.matricule ILIKE $13
              OR p.number ILIKE $13 OR r.number ILIKE $13 OR p.payer_name ILIKE $13
              OR p.reference ILIKE $13)"
    };
}

/// Ordre de la page. Deux devises ne se comparent pas : les montants se rangent
/// dans la leur.
macro_rules! ordre {
    () => {
        " ORDER BY
            CASE WHEN $17 = 'student' THEN pe.search_name END ASC,
            CASE WHEN $17 = '-student' THEN pe.search_name END DESC,
            CASE WHEN $17 IN ('amount_minor', '-amount_minor') THEN p.currency END DESC,
            CASE WHEN $17 = 'amount_minor' THEN p.amount_minor END ASC,
            CASE WHEN $17 = '-amount_minor' THEN p.amount_minor END DESC,
            CASE WHEN $17 = 'paid_at' THEN p.paid_at END ASC,
            p.paid_at DESC, p.id DESC"
    };
}

/// `$14` et `$15` : limite et décalage ; `$16` : vue familiale ; `$17` : tri.
const PAGE: &str = concat!(
    "WITH retenus AS (
        SELECT p.id FROM payments p",
    jointures!(),
    " WHERE ",
    conditions!(),
    ordre!(),
    " LIMIT $14 OFFSET $15),
     auteurs AS (SELECT * FROM libelles_comptes(ARRAY(
        SELECT DISTINCT p.cashier_user_id FROM payments p JOIN retenus x ON x.id = p.id
         WHERE p.tenant_id = $1)))
     SELECT ",
    resume!("$16"),
    " FROM retenus x JOIN payments p ON p.tenant_id = $1 AND p.id = x.id",
    jointures!(),
    " LEFT JOIN auteurs o ON o.user_id = p.cashier_user_id",
    ordre!()
);

/// Totaux du filtre, par devise, mode et statut. USD et CDF ne s'additionnent
/// jamais ; les paiements annulés restent comptés à part.
const TOTAUX: &str = concat!(
    "SELECT p.currency, m.id, m.name, m.kind, p.status, count(*), sum(p.amount_minor)::bigint
     FROM payments p",
    jointures!(),
    " WHERE ",
    conditions!(),
    " GROUP BY p.currency, m.id, m.name, m.kind, p.status ORDER BY p.currency, m.name, p.status"
);

type LigneTotal = (String, Uuid, String, String, String, i64, i64);

macro_rules! lier {
    ($requete:expr, $tenant:expr, $perimetre:expr, $filtres:expr, $texte:expr, $brut:expr) => {
        $requete
            .bind($tenant)
            .bind($perimetre.complet)
            .bind(&$perimetre.eleves)
            .bind($perimetre.classes_visibles())
            .bind($filtres.student_id)
            .bind($filtres.payment_method_id)
            .bind($filtres.cash_session_id)
            .bind(&$filtres.currency)
            .bind(&$filtres.status)
            .bind($filtres.from)
            .bind($filtres.to)
            .bind(&$texte)
            .bind(&$brut)
    };
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.read").await?;
    let perimetre = op.perimetre("payment.read").await?;
    let recherche = filtres
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty());
    let texte = recherche.map(|q| motif(&kernel::texte::normaliser(q)));
    let brut = recherche.map(motif);

    let totaux: Vec<LigneTotal> = lier!(
        sqlx::query_as(TOTAUX),
        acteur.tenant_id(),
        perimetre,
        filtres,
        texte,
        brut
    )
    .fetch_all(&mut *op)
    .await?;
    let items: Vec<Value> = lier!(
        sqlx::query_scalar(PAGE),
        acteur.tenant_id(),
        perimetre,
        filtres,
        texte,
        brut
    )
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .bind(vue_familiale(&perimetre))
    .bind(filtres.sort.as_deref().unwrap_or_default())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    let total = totaux.iter().map(|ligne| ligne.5).sum();
    let mut corps = page(items, total, &pagination);
    corps["totals"] = totaux
        .iter()
        .map(|(currency, id, name, kind, status, count, montant)| {
            json!({
                "currency": currency,
                "method": { "id": id, "name": name, "kind": kind },
                "status": status, "count": count, "amount_minor": montant,
            })
        })
        .collect();
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Motif {
    reason: String,
}

impl Motif {
    pub fn verifier(&self) -> Result<String, ErreurApi> {
        let mut controle = Controle::default();
        let motif = controle.texte("reason", &self.reason, 5, 500);
        controle.conclure()?;
        Ok(motif)
    }
}

#[derive(Debug, sqlx::FromRow)]
struct AAnnuler {
    student_id: Uuid,
    academic_year_id: Uuid,
    amount_minor: i64,
    currency: String,
    status: String,
    especes: bool,
    cash_session_id: Option<Uuid>,
}

pub async fn annuler(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Motif>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.update").await?;
    let eleve = eleve_du_paiement(&mut op, id).await?;
    exiger_eleve(&mut op, "payment.update", eleve, PAIEMENT_INTROUVABLE).await?;
    exiger_confirmation(&op, &etat, &entetes)?;
    let motif = saisie.verifier()?;

    let paiement: AAnnuler = sqlx::query_as(
        "SELECT p.student_id, p.academic_year_id, p.amount_minor, p.currency, p.status,
                m.kind = 'cash' AS especes, p.cash_session_id
         FROM payments p
         JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
         WHERE p.tenant_id = $1 AND p.id = $2 FOR UPDATE OF p",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if paiement.status != "validated" {
        return Err(ErreurApi::conflit(
            "PAYMENT_ALREADY_REVERSED",
            "Ce paiement est déjà annulé.",
        ));
    }
    if annee_close(&mut op, paiement.academic_year_id).await? {
        return Err(ErreurApi::conflit(
            "YEAR_CLOSED",
            "L'année scolaire de ce paiement est clôturée : il ne s'annule plus.",
        ));
    }
    let remboursements: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM refunds
          WHERE tenant_id = $1 AND payment_id = $2 AND status <> 'rejected')",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if remboursements {
        return Err(ErreurApi::conflit(
            "PAYMENT_HAS_REFUNDS",
            "Un remboursement est en cours ou versé sur ce paiement : il ne peut plus être annulé.",
        ));
    }
    if paiement.especes {
        rendre_especes(&mut op, &paiement).await?;
    }

    let avant = fiche(&mut op, id, false).await?;
    let factures: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i.id FROM invoices i
         WHERE i.tenant_id = $1 AND i.id IN (SELECT a.invoice_id FROM payment_allocations a
               WHERE a.tenant_id = $1 AND a.payment_id = $2 AND a.reversed_at IS NULL)
         ORDER BY i.id FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    // `now()` est fixe dans la transaction : les affectations libérées portent
    // exactement la date d'annulation du paiement.
    sqlx::query(
        "UPDATE payment_allocations SET reversed_at = now()
         WHERE tenant_id = $1 AND payment_id = $2 AND reversed_at IS NULL",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE student_credits SET remaining_minor = 0, status = 'cancelled', updated_at = now()
         WHERE tenant_id = $1 AND source_payment_id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    recalculer_factures(&mut op, &factures).await?;
    sqlx::query(
        "UPDATE payments
            SET status = 'reversed', reversed_at = now(), reversed_by = $3, reversal_reason = $4
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(&motif)
    .execute(&mut *op)
    .await?;

    let apres = fiche(&mut op, id, false).await?;
    op.auditer(
        "payment.reversed",
        "payment",
        Some(id),
        Some(&json!({
            "number": avant["number"],
            "status": avant["status"],
            "amount_minor": avant["amount_minor"],
            "currency": avant["currency"],
            "allocations": avant["allocations"],
            "credit": avant["credit"],
        })),
        Some(&json!({ "status": "reversed", "reason": motif })),
    )
    .await?;
    prevenir_famille(
        &mut op,
        paiement.student_id,
        "payment.reversed",
        "Paiement annulé",
        "Un paiement a été annulé pour",
        id,
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}

/// Annuler des espèces suppose de les rendre : la session d'origine doit être
/// ouverte et les contenir. Après la clôture, le comptage est figé et la
/// correction passe par un remboursement.
async fn rendre_especes(op: &mut Operation<'_>, paiement: &AAnnuler) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let statut: Option<String> = sqlx::query_scalar(
        "SELECT status FROM cash_sessions WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(paiement.cash_session_id)
    .fetch_optional(&mut **op)
    .await?;
    let Some(session) = paiement
        .cash_session_id
        .filter(|_| statut.as_deref() == Some("open"))
    else {
        return Err(ErreurApi::conflit(
            "CASH_SESSION_CLOSED",
            "La caisse de ce paiement est clôturée. Demandez un remboursement.",
        ));
    };
    let disponible = solde_attendu(op, session).await?;
    if disponible < paiement.amount_minor {
        return Err(ErreurApi::regle(
            "CASH_BALANCE_INSUFFICIENT",
            "La caisse ne contient plus assez d'espèces pour rendre ce paiement.",
        )
        .avec_donnees(json!({
            "available_minor": disponible,
            "currency": paiement.currency,
        })));
    }
    Ok(())
}
