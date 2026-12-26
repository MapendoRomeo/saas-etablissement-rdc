//! Journal de la plateforme (FR-AUD-005) : écoles, demandes, abonnements, factures,
//! accès du support, comptes, dépenses et réglages. Chaque acte reste écrit au journal
//! de l'école qu'il concerne ; `saas_journal` (migration 0066) les réunit et n'y lit
//! aucune action d'une école sur elle-même.

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::Deserialize;
use socle::{Acteur, AppState, Pagination, Resultat};
use uuid::Uuid;

use crate::abonnements::{non_vide, paginer};
use crate::acces::OperationPlateforme;
use crate::saisie::Anomalies;

const PERMISSION: &[&str] = &["saas.admin.manage"];
const RESULTATS: &[&str] = &["success", "failure", "refused"];

/// Mêmes filtres que `GET /audit/events`, plus l'école concernée.
#[derive(Debug, Deserialize)]
pub struct Filtres {
    action: Option<String>,
    actor_user_id: Option<Uuid>,
    resource_type: Option<String>,
    resource_id: Option<Uuid>,
    /// Compte visé par l'acte.
    target_user_id: Option<Uuid>,
    tenant_id: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    result: Option<String>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    let resultat = non_vide(filtres.result.as_deref());
    anomalies.exiger(
        resultat.is_none_or(|resultat| RESULTATS.contains(&resultat)),
        "result",
        "le résultat doit être « success », « failure » ou « refused ».",
    );
    if let (Some(du), Some(au)) = (filtres.from, filtres.to) {
        anomalies.exiger(du <= au, "to", "la fin doit suivre le début.");
    }
    anomalies.verifier()?;
    let mut corps = op
        .appeler(
            sqlx::query_scalar(
                "SELECT saas_journal($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(acteur.user_id())
            .bind(non_vide(filtres.action.as_deref()))
            .bind(filtres.actor_user_id)
            .bind(non_vide(filtres.resource_type.as_deref()))
            .bind(filtres.resource_id)
            .bind(filtres.target_user_id)
            .bind(filtres.tenant_id)
            .bind(filtres.from)
            .bind(filtres.to)
            .bind(resultat)
            .bind(pagination.limite())
            .bind(pagination.decalage()),
        )
        .await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}
