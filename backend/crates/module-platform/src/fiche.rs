//! Tableau de bord de la plateforme (FR-SAAS-008 et 012) et fiche d'une école
//! (UX-PLT-04) : ce que la plateforme gère, jamais une donnée d'élève.

use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use socle::{Acteur, AppState, Resultat};
use uuid::Uuid;

use crate::acces::{Cible, OperationPlateforme};

/// Écoles, effectifs, abonnements, échéances, impayés et incidents : des totaux, et les
/// seuls noms que la plateforme gère déjà.
pub async fn vue_ensemble(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, &["saas.stats.read"]).await?;
    let corps = op
        .appeler(sqlx::query_scalar("SELECT saas_vue_d_ensemble($1)").bind(acteur.user_id()))
        .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Identité, responsables, effectif, abonnement, dernières factures et suite des états,
/// avec leur motif et leur auteur.
pub async fn etablissement(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(tenant_id): Path<Uuid>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_pour(
        &etat,
        &acteur,
        &["saas.tenant.read"],
        Cible::Etablissement(tenant_id),
    )
    .await?;
    let corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_fiche_etablissement($1, $2)")
                .bind(acteur.user_id())
                .bind(tenant_id),
        )
        .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}
