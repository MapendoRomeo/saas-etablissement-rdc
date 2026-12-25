//! Sessions de caisse (US-13-09) : ouverture, situation, clôture. Le solde
//! attendu se calcule toujours depuis les mouvements ; il est figé à la clôture.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::caisses;
use crate::commun::{Controle, LECTURE_TRESORERIE, pour_audit};

/// Espèces entrées et sorties d'une session `s`. Une dépense contre-passée est
/// bien sortie de sa caisse d'origine, puis rentrée dans celle du retour.
macro_rules! mouvements {
    () => {
        "LATERAL (SELECT coalesce(sum(p.amount_minor), 0)::bigint AS encaisse
            FROM payments p
            JOIN payment_methods m ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
           WHERE p.tenant_id = s.tenant_id AND p.cash_session_id = s.id
             AND p.status = 'validated' AND m.kind = 'cash') e,
         LATERAL (SELECT coalesce(sum(f.amount_minor), 0)::bigint AS rembourse
            FROM refunds f
           WHERE f.tenant_id = s.tenant_id AND f.cash_session_id = s.id AND f.status = 'paid') r,
         LATERAL (SELECT coalesce(sum(d.amount_minor), 0)::bigint AS depense
            FROM expenses d
           WHERE d.tenant_id = s.tenant_id AND d.cash_session_id = s.id
             AND d.status IN ('paid', 'reversed')) d,
         LATERAL (SELECT coalesce(sum(d.amount_minor), 0)::bigint AS rendu
            FROM expenses d
           WHERE d.tenant_id = s.tenant_id AND d.reversal_session_id = s.id
             AND d.status = 'reversed') t"
    };
}

/// Sessions filtrées ; mêmes paramètres pour la fiche, la situation et
/// l'historique : établissement, session, caisse, statut, du, au, limite, décalage.
const LIRE: &str = concat!(
    "WITH s AS (
        SELECT c.* FROM cash_sessions c
         WHERE c.tenant_id = $1 AND ($2::uuid IS NULL OR c.id = $2)
           AND ($3::uuid IS NULL OR c.cash_register_id = $3)
           AND ($4::text IS NULL OR c.status = $4)
           AND ($5::date IS NULL OR (c.opened_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date >= $5)
           AND ($6::date IS NULL OR (c.opened_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date <= $6)
         ORDER BY c.opened_at DESC, c.id LIMIT $7 OFFSET $8),
     auteurs AS (SELECT * FROM libelles_comptes(ARRAY(
        SELECT cashier_user_id FROM s UNION SELECT closed_by FROM s WHERE closed_by IS NOT NULL)))
     SELECT jsonb_build_object(
        'id', s.id, 'status', s.status, 'currency', g.currency,
        'register', jsonb_build_object('id', g.id, 'code', g.code, 'name', g.name),
        'cashier', jsonb_build_object('user_id', s.cashier_user_id, 'label', o.label),
        'opened_at', s.opened_at, 'closed_at', s.closed_at,
        'closed_by', CASE WHEN s.closed_by IS NOT NULL
                          THEN jsonb_build_object('user_id', s.closed_by, 'label', f.label) END,
        'opening_balance_minor', s.opening_balance_minor,
        'cash_payments_minor', e.encaisse,
        'cash_refunds_minor', r.rembourse,
        'cash_expenses_minor', d.depense,
        'cash_expense_returns_minor', t.rendu,
        'expected_balance_minor', coalesce(s.expected_balance_minor,
            s.opening_balance_minor + e.encaisse - r.rembourse - d.depense + t.rendu),
        'closing_balance_minor', s.closing_balance_minor,
        'difference_minor', s.difference_minor, 'notes', s.notes,
        'by_method', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'method', jsonb_build_object('id', x.id, 'name', x.name, 'kind', x.kind),
                'count', x.nombre, 'amount_minor', x.total) ORDER BY x.name), '[]'::jsonb)
            FROM (SELECT m.id, m.name, m.kind, count(*) AS nombre, sum(p.amount_minor) AS total
                    FROM payments p
                    JOIN payment_methods m
                      ON m.tenant_id = p.tenant_id AND m.id = p.payment_method_id
                   WHERE p.tenant_id = s.tenant_id AND p.cash_session_id = s.id
                     AND p.status = 'validated'
                   GROUP BY m.id, m.name, m.kind) x),
        'reversed_count', (SELECT count(*) FROM payments p
            WHERE p.tenant_id = s.tenant_id AND p.cash_session_id = s.id AND p.status = 'reversed'))
     FROM s
     JOIN cash_registers g ON g.tenant_id = s.tenant_id AND g.id = s.cash_register_id
     LEFT JOIN auteurs o ON o.user_id = s.cashier_user_id
     LEFT JOIN auteurs f ON f.user_id = s.closed_by, ",
    mouvements!(),
    " ORDER BY s.opened_at DESC, s.id"
);

/// Solde d'espèces théorique d'une session, dans la transaction de l'appelant.
pub async fn solde_attendu(op: &mut Operation<'_>, session: Uuid) -> Result<i64, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(concat!(
        "SELECT s.opening_balance_minor + e.encaisse - r.rembourse - d.depense + t.rendu
           FROM cash_sessions s, ",
        mouvements!(),
        " WHERE s.tenant_id = $1 AND s.id = $2"
    ))
    .bind(tenant_id)
    .bind(session)
    .fetch_one(&mut **op)
    .await?)
}

#[derive(Debug, Default, Deserialize)]
pub struct Filtres {
    cash_register_id: Option<Uuid>,
    status: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

async fn charger(
    op: &mut Operation<'_>,
    session: Option<Uuid>,
    filtres: &Filtres,
    limite: i64,
    decalage: i64,
) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(LIRE)
        .bind(tenant_id)
        .bind(session)
        .bind(filtres.cash_register_id)
        .bind(&filtres.status)
        .bind(filtres.from)
        .bind(filtres.to)
        .bind(limite)
        .bind(decalage)
        .fetch_all(&mut **op)
        .await?)
}

async fn fiche(op: &mut Operation<'_>, session: Uuid) -> Result<Value, ErreurApi> {
    charger(op, Some(session), &Filtres::default(), 1, 0)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Session de caisse introuvable."))
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE_TRESORERIE).await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cash_sessions c
         WHERE c.tenant_id = $1 AND ($2::uuid IS NULL OR c.cash_register_id = $2)
           AND ($3::text IS NULL OR c.status = $3)
           AND ($4::date IS NULL OR (c.opened_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date >= $4)
           AND ($5::date IS NULL OR (c.opened_at AT TIME ZONE (SELECT timezone FROM tenant_courant()))::date <= $5)",
    )
    .bind(acteur.tenant_id())
    .bind(filtres.cash_register_id)
    .bind(&filtres.status)
    .bind(filtres.from)
    .bind(filtres.to)
    .fetch_one(&mut *op)
    .await?;
    let items = charger(
        &mut op,
        None,
        &filtres,
        pagination.limite(),
        pagination.decalage(),
    )
    .await?;
    op.valider().await?;
    Ok(Json(page(items, total, &pagination)).into_response())
}

/// Sessions ouvertes, avec leur situation calculée à l'instant.
pub async fn courantes(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE_TRESORERIE).await?;
    let filtres = Filtres {
        cash_register_id: filtres.cash_register_id,
        status: Some("open".to_string()),
        ..Filtres::default()
    };
    let items = charger(&mut op, None, &filtres, 100, 0).await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE_TRESORERIE).await?;
    let session = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(session).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Ouverture {
    cash_register_id: Uuid,
    opening_balance_minor: i64,
}

const NON_AUDITES: &[&str] = &["cashier", "closed_by", "by_method", "reversed_count"];

pub async fn ouvrir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Ouverture>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.create").await?;
    let mut controle = Controle::default();
    controle.montant("opening_balance_minor", saisie.opening_balance_minor, 0);
    controle.conclure()?;
    // Le verrou partagé empêche une désactivation simultanée de la caisse.
    let (nom, active): (String, bool) = sqlx::query_as(
        "SELECT name, active FROM cash_registers WHERE tenant_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(acteur.tenant_id())
    .bind(saisie.cash_register_id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Caisse introuvable."))?;
    if !active {
        return Err(ErreurApi::regle(
            "CASH_REGISTER_INACTIVE",
            format!("La caisse « {nom} » est désactivée."),
        ));
    }
    // Relue sous le verrou : un caissier que l'on vient de retirer n'entre plus.
    let caisse = caisses::lire(&mut op, saisie.cash_register_id).await?;
    if caisse["can_open"] != json!(true) {
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "CASHIER_NOT_ALLOWED",
            format!(
                "La caisse « {nom} » est réservée à d'autres caissiers. Pour l'ouvrir, adressez-vous à la personne qui configure les caisses."
            ),
        ));
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO cash_sessions
             (id, tenant_id, cash_register_id, cashier_user_id, opening_balance_minor)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(saisie.cash_register_id)
    .bind(acteur.user_id())
    .bind(saisie.opening_balance_minor)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "cash_sessions_ouverte_unique",
                "CASH_SESSION_ALREADY_OPEN",
                "Cette caisse est déjà ouverte.",
            )],
        )
    })?;
    let session = fiche(&mut op, id).await?;
    op.auditer(
        "cash_session.opened",
        "cash_session",
        Some(id),
        None,
        Some(&pour_audit(&session, NON_AUDITES)),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(session)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Cloture {
    closing_balance_minor: i64,
    notes: Option<String>,
}

/// L'écart se calcule côté serveur, après les derniers encaissements : le verrou
/// exclusif attend ceux qui sont en cours et bloque les suivants.
pub async fn cloturer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Cloture>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "payment.create").await?;
    let mut controle = Controle::default();
    controle.montant("closing_balance_minor", saisie.closing_balance_minor, 0);
    let notes = controle.facultatif("notes", saisie.notes.as_deref(), 500);
    controle.conclure()?;
    let statut: String = sqlx::query_scalar(
        "SELECT status FROM cash_sessions WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Session de caisse introuvable."))?;
    if statut != "open" {
        return Err(ErreurApi::conflit(
            "CASH_SESSION_CLOSED",
            "Cette session de caisse est déjà clôturée.",
        ));
    }
    let attendu = solde_attendu(&mut op, id).await?;
    let ecart = saisie.closing_balance_minor - attendu;
    if ecart != 0 && notes.as_ref().is_none_or(|note| note.chars().count() < 5) {
        return Err(ErreurApi::regle(
            "CASH_DIFFERENCE_UNEXPLAINED",
            "Le montant compté diffère du montant attendu : expliquez l'écart.",
        )
        .avec_details(vec![
            "notes : expliquez l'écart en quelques mots (5 caractères au moins).".to_string(),
        ])
        .avec_donnees(json!({
            "expected_balance_minor": attendu,
            "difference_minor": ecart,
        })));
    }
    let avant = fiche(&mut op, id).await?;
    sqlx::query(
        "UPDATE cash_sessions
            SET status = 'closed', closed_at = now(), closed_by = $3, expected_balance_minor = $4,
                closing_balance_minor = $5, difference_minor = $6, notes = $7
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(attendu)
    .bind(saisie.closing_balance_minor)
    .bind(ecart)
    .bind(&notes)
    .execute(&mut *op)
    .await?;
    let session = fiche(&mut op, id).await?;
    op.auditer(
        "cash_session.closed",
        "cash_session",
        Some(id),
        Some(&pour_audit(&avant, NON_AUDITES)),
        Some(&pour_audit(&session, NON_AUDITES)),
    )
    .await?;
    op.valider().await?;
    Ok(Json(session).into_response())
}
