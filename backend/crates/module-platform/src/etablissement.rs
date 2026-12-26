//! Côté établissement : lecture de son abonnement et de ses factures, décision
//! sur les accès support. Tout se passe dans le contexte de la session.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::mfa::exiger_confirmation;
use socle::{Acteur, AppState, Corps, ErreurApi, Pagination, Resultat};
use uuid::Uuid;

use crate::abonnements::paginer;
use crate::acces::traduire;
use crate::saisie::Anomalies;
use crate::support::trace;

pub const LECTURE: &str = "tenant.subscription.read";
/// Ouvrir ses données à un tiers relève de la direction.
const DECISION: &str = "tenant.settings.update";

/// `{ "subscription": … | null, "support_email": … | null }` : l'abonnement en cours,
/// sinon le dernier, et où écrire à la plateforme.
pub async fn abonnement(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let (abonnement, contact): (Option<Value>, Option<String>) = sqlx::query_as(
        "SELECT saas_abonnement_etablissement(), saas_parametres() ->> 'support_email'",
    )
    .fetch_one(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "subscription": abonnement, "support_email": contact })).into_response())
}

/// Modules ouverts, pour tout membre : la navigation masque les autres.
pub async fn modules_ouverts(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let modules: Value = sqlx::query_scalar("SELECT saas_modules_etablissement()")
        .fetch_one(&mut *op)
        .await?;
    op.valider().await?;
    Ok(Json(modules).into_response())
}

pub async fn factures(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let mut corps: Value = sqlx::query_scalar("SELECT saas_factures_etablissement($1, $2)")
        .bind(pagination.limite())
        .bind(pagination.decalage())
        .fetch_one(&mut *op)
        .await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

/// Ce que rend `support_acces_etablissement` au plus (migration 0029).
const ACCES_RENDUS: usize = 100;

/// Les dernières demandes du support, `limit` au plus. Aucune n'est perdue : le
/// journal d'audit de l'école les garde toutes.
pub async fn acces_support(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let mut corps: Value = sqlx::query_scalar("SELECT support_acces_etablissement()")
        .fetch_one(&mut *op)
        .await?;
    op.valider().await?;
    corps["limit"] = ACCES_RENDUS.into();
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Decision {
    /// Facultative pour autoriser, obligatoire pour refuser ou révoquer.
    note: Option<String>,
}

/// `approve`, `refuse` ou `revoke`. Seule l'ouverture demande de confirmer son
/// identité : fermer l'accès doit rester immédiat.
pub async fn decider(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path((id, decision)): Path<(Uuid, String)>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Decision>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, DECISION).await?;
    let mut anomalies = Anomalies::default();
    let note = anomalies.texte_facultatif("note", saisie.note.as_deref(), 500);
    let autoriser = match decision.as_str() {
        "approve" => true,
        "refuse" | "revoke" => {
            anomalies.exiger(
                note.as_ref().is_some_and(|note| note.chars().count() >= 5),
                "note",
                "indiquez le motif (5 caractères au moins).",
            );
            false
        }
        _ => return Err(ErreurApi::introuvable("Cette action n'existe pas.")),
    };
    anomalies.verifier()?;
    if autoriser {
        exiger_confirmation(&op, &etat, &entetes)?;
    }
    let requete = if decision == "revoke" {
        sqlx::query_scalar("SELECT support_revoquer_acces($1, $2, $3)")
            .bind(acteur.user_id())
            .bind(id)
            .bind(note)
    } else {
        sqlx::query_scalar("SELECT support_decider_acces($1, $2, $3, $4)")
            .bind(acteur.user_id())
            .bind(id)
            .bind(autoriser)
            .bind(note)
    };
    let acces: Value = requete.fetch_one(&mut *op).await.map_err(traduire)?;
    let apres = Some(trace(&acces));
    let (type_ressource, id) = ("support_access", Some(id));
    match decision.as_str() {
        "approve" => {
            op.auditer(
                "support.access_granted",
                type_ressource,
                id,
                None,
                apres.as_ref(),
            )
            .await?;
        }
        "refuse" => {
            op.auditer(
                "support.access_refused",
                type_ressource,
                id,
                None,
                apres.as_ref(),
            )
            .await?;
        }
        _ => {
            op.auditer(
                "support.access_revoked",
                type_ressource,
                id,
                None,
                apres.as_ref(),
            )
            .await?;
        }
    }
    op.valider().await?;
    Ok(Json(acces).into_response())
}
