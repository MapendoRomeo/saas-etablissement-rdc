//! Factures d'abonnement, règlements, avoirs et taux de la plateforme
//! (US-05-05). Une facture émise ne change plus : elle se règle ou se corrige
//! par un avoir.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Pagination, Resultat};
use uuid::Uuid;

use crate::abonnements::{non_vide, paginer};
use crate::acces::{Cible, OperationPlateforme, traduire};
use crate::echeances::consigner;
use crate::saisie::Anomalies;

pub const LECTURE: &[&str] = &["saas.billing.read", "saas.billing.manage"];
const GESTION: &[&str] = &["saas.billing.manage"];
const STATUTS: &[&str] = &["issued", "partially_paid", "paid", "void"];
const MODES: &[&str] = &["transfer", "mobile_money", "card", "cash", "other"];
const TRIS: &[&str] = &["number", "tenant", "due_date", "amount", "balance"];

#[derive(Debug, Deserialize)]
pub struct Filtres {
    status: Option<String>,
    #[serde(default)]
    overdue: bool,
    tenant_id: Option<Uuid>,
    q: Option<String>,
    sort: Option<String>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, LECTURE).await?;
    let statut = non_vide(filtres.status.as_deref());
    let mut anomalies = Anomalies::default();
    anomalies.exiger(
        statut.is_none_or(|statut| STATUTS.contains(&statut)),
        "status",
        "statut de facture inconnu.",
    );
    let tri = anomalies.tri(filtres.sort.as_deref(), TRIS);
    anomalies.verifier()?;
    let mut corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_lister_factures($1, $2, $3, $4, $5, $6, $7, $8)")
                .bind(acteur.user_id())
                .bind(statut)
                .bind(filtres.overdue)
                .bind(filtres.tenant_id)
                .bind(non_vide(filtres.q.as_deref()))
                .bind(tri)
                .bind(pagination.limite())
                .bind(pagination.decalage()),
        )
        .await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, LECTURE).await?;
    let corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_lire_facture($1, $2)")
                .bind(acteur.user_id())
                .bind(id),
        )
        .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Emission {
    subscription_id: Uuid,
}

/// Facture de la période en cours, au prix de l'abonnement : le montant n'est
/// jamais saisi. Une période ne porte qu'une facture non annulée.
pub async fn emettre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Emission>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_pour(
        &etat,
        &acteur,
        GESTION,
        Cible::Abonnement(saisie.subscription_id),
    )
    .await?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_emettre_facture($1, $2)")
                .bind(acteur.user_id())
                .bind(saisie.subscription_id),
        )
        .await?;
    consigner(&mut op, &resultat["events"]).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(&resultat["invoice"])).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Reglement {
    amount_minor: i64,
    currency: String,
    /// Obligatoire si la devise diffère de celle de la facture : le taux vu par
    /// la personne qui encaisse, refusé s'il a été remplacé entre-temps.
    exchange_rate_id: Option<Uuid>,
    method: String,
    reference: Option<String>,
    paid_on: NaiveDate,
}

pub async fn encaisser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Reglement>,
) -> Resultat {
    let mut op =
        OperationPlateforme::ouvrir_pour(&etat, &acteur, GESTION, Cible::Facture(id)).await?;
    let mut anomalies = Anomalies::default();
    anomalies.exiger(
        saisie.amount_minor > 0,
        "amount_minor",
        "le montant doit être supérieur à zéro.",
    );
    anomalies.devise("currency", &saisie.currency);
    anomalies.exiger(
        MODES.contains(&saisie.method.as_str()),
        "method",
        "mode de règlement inconnu.",
    );
    let reference = anomalies.texte_facultatif("reference", saisie.reference.as_deref(), 120);
    anomalies.exiger(
        saisie.method == "cash" || reference.is_some(),
        "reference",
        "indiquez la référence de l'opération.",
    );
    anomalies.verifier()?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_encaisser($1, $2, $3, $4, $5, $6, $7, $8, $9)")
                .bind(acteur.user_id())
                .bind(id)
                .bind(saisie.amount_minor)
                .bind(saisie.currency)
                .bind(saisie.exchange_rate_id)
                .bind(saisie.method)
                .bind(reference)
                .bind(saisie.paid_on)
                .bind(cle.0),
        )
        .await?;
    cloturer(op, resultat, "payment", "saas_invoice.paid").await
}

#[derive(Debug, Deserialize)]
pub struct Avoir {
    amount_minor: i64,
    reason: String,
}

pub async fn emettre_avoir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Avoir>,
) -> Resultat {
    let mut op =
        OperationPlateforme::ouvrir_pour(&etat, &acteur, GESTION, Cible::Facture(id)).await?;
    let mut anomalies = Anomalies::default();
    anomalies.exiger(
        saisie.amount_minor > 0,
        "amount_minor",
        "le montant doit être supérieur à zéro.",
    );
    let motif = anomalies.texte("reason", &saisie.reason, 5, 500);
    anomalies.verifier()?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_emettre_avoir($1, $2, $3, $4, $5)")
                .bind(acteur.user_id())
                .bind(id)
                .bind(saisie.amount_minor)
                .bind(motif)
                .bind(cle.0),
        )
        .await?;
    cloturer(op, resultat, "credit_note", "saas_invoice.credited").await
}

/// Audite l'écriture et ses effets sur l'abonnement, sauf si la clé
/// d'idempotence rejoue une opération déjà faite.
async fn cloturer(
    mut op: OperationPlateforme<'_>,
    resultat: Value,
    piece: &str,
    action: &str,
) -> Result<Response, ErreurApi> {
    let facture = &resultat["invoice"];
    let corps = serde_json::json!({ piece: resultat[piece], "invoice": facture });
    if resultat["replayed"] == true {
        op.valider().await?;
        return Ok((
            StatusCode::CREATED,
            [("idempotency-replayed", "true")],
            Json(corps),
        )
            .into_response());
    }
    let identifiant = facture["id"].as_str().and_then(|id| id.parse().ok());
    let apres = serde_json::json!({
        "number": facture["number"],
        "status": facture["status"],
        "balance_minor": facture["balance_minor"],
        "currency": facture["currency"],
        piece: resultat[piece],
    });
    op.auditer(action, "saas_invoice", identifiant, None, Some(&apres))
        .await?;
    consigner(&mut op, &resultat["events"]).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// Ce que rend `saas_lister_taux` au plus (migration 0029).
const TAUX_RENDUS: usize = 50;

/// `current` : taux en vigueur (nul si aucun) ; `items` : les derniers, `limit`
/// au plus. Un règlement garde le sien : aucun taux plus ancien n'est perdu.
pub async fn lister_taux(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, LECTURE).await?;
    let mut corps = op
        .appeler(sqlx::query_scalar("SELECT saas_lister_taux($1)").bind(acteur.user_id()))
        .await?;
    op.valider().await?;
    corps["limit"] = TAUX_RENDUS.into();
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieTaux {
    /// Francs congolais pour un dollar.
    rate: Decimal,
    /// Maintenant par défaut.
    effective_at: Option<DateTime<Utc>>,
    source: String,
}

pub async fn saisir_taux(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieTaux>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, GESTION).await?;
    let mut anomalies = Anomalies::default();
    anomalies.exiger(
        saisie.rate > Decimal::ZERO
            && saisie.rate < Decimal::from(10_000_000)
            && saisie.rate.normalize().scale() <= 8,
        "rate",
        "le taux doit être positif, avec huit décimales au plus.",
    );
    let source = anomalies.texte("source", &saisie.source, 2, 120);
    anomalies.verifier()?;
    let taux: Value = sqlx::query_scalar("SELECT saas_saisir_taux($1, $2, $3, $4)")
        .bind(acteur.user_id())
        .bind(saisie.rate)
        .bind(saisie.effective_at)
        .bind(source)
        .fetch_one(op.connexion())
        .await
        .map_err(|erreur| {
            let doublon = erreur
                .as_database_error()
                .is_some_and(|bd| bd.constraint() == Some("saas_exchange_rates_effective_unique"));
            if doublon {
                ErreurApi::conflit(
                    "RATE_ALREADY_ENTERED",
                    "Un taux existe déjà pour cette date d'effet.",
                )
            } else {
                traduire(erreur)
            }
        })?;
    let identifiant = taux["id"].as_str().and_then(|id| id.parse().ok());
    op.auditer(
        "saas_rate.entered",
        "saas_exchange_rate",
        identifiant,
        None,
        Some(&taux),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(taux)).into_response())
}
