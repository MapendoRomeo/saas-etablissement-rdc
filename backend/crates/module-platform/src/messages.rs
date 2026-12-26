//! Messages de la plateforme aux écoles (FR-SAAS-010) : un incident ou une
//! interruption, à toutes les écoles ou à quelques-unes. La direction de chacune le
//! reçoit dans sa boîte et par e-mail.
//!
//! Chaque école est servie dans sa propre transaction, qui note aussi que c'est fait :
//! un envoi interrompu se reprend avec la même clé, sans écrire deux fois à personne.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::Notification;
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Pagination, Resultat};
use uuid::Uuid;

use crate::abonnements::paginer;
use crate::acces::OperationPlateforme;
use crate::saisie::Anomalies;

const PERMISSION: &[&str] = &["saas.settings.manage"];
/// Écoles choisies une par une ; au-delà, c'est à toutes qu'on écrit.
const CHOISIES_MAX: usize = 200;

/// Messages envoyés, les plus récents d'abord.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut corps = lire(&mut op, &acteur, None, &pagination).await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

async fn lire(
    op: &mut OperationPlateforme<'_>,
    acteur: &Acteur,
    message: Option<Uuid>,
    pagination: &Pagination,
) -> Result<Value, ErreurApi> {
    op.appeler(
        sqlx::query_scalar("SELECT saas_lister_messages($1, $2, $3, $4)")
            .bind(acteur.user_id())
            .bind(message)
            .bind(pagination.limite())
            .bind(pagination.decalage()),
    )
    .await
}

#[derive(Debug, Deserialize)]
pub struct Envoi {
    title: String,
    body: String,
    /// Absent : toutes les écoles ouvertes ou suspendues.
    tenant_ids: Option<Vec<Uuid>>,
}

pub async fn envoyer(
    acteur: Acteur,
    State(etat): State<AppState>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Envoi>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    let titre = anomalies.texte("title", &saisie.title, 3, 120);
    let corps = anomalies.texte("body", &saisie.body, 5, 1000);
    if let Some(choisies) = &saisie.tenant_ids {
        anomalies.exiger(
            (1..=CHOISIES_MAX).contains(&choisies.len()),
            "tenant_ids",
            &format!("choisissez de 1 à {CHOISIES_MAX} écoles."),
        );
    }
    anomalies.verifier()?;
    let preparation = op
        .appeler(
            sqlx::query_scalar("SELECT saas_preparer_message($1, $2, $3, $4, $5)")
                .bind(acteur.user_id())
                .bind(&titre)
                .bind(&corps)
                .bind(&saisie.tenant_ids)
                .bind(cle.0),
        )
        .await?;
    op.valider().await?;
    let message = distribuer(&etat, &acteur, &preparation).await?;
    let mut reponse = (StatusCode::CREATED, Json(message)).into_response();
    if preparation["replayed"] == true {
        reponse.headers_mut().insert(
            "idempotency-replayed",
            axum::http::HeaderValue::from_static("true"),
        );
    }
    Ok(reponse)
}

/// Termine un envoi interrompu : seules les écoles pas encore atteintes le reçoivent.
pub async fn reprendre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let reste = op
        .appeler(
            sqlx::query_scalar("SELECT saas_reprendre_message($1, $2)")
                .bind(acteur.user_id())
                .bind(id),
        )
        .await?;
    op.valider().await?;
    Ok(Json(distribuer(&etat, &acteur, &reste).await?).into_response())
}

/// Sert les écoles qui restent et rend le message, avec ce qui n'a pas pu partir.
async fn distribuer(etat: &AppState, acteur: &Acteur, envoi: &Value) -> Result<Value, ErreurApi> {
    let message = identifiant(&envoi["id"])?;
    let texte = |cle: &str| envoi[cle].as_str().unwrap_or_default();
    for ecole in envoi["pending"].as_array().into_iter().flatten() {
        let ecole = identifiant(ecole)?;
        // Une école en échec ne prive pas les autres ; elle reste à servir, et la réponse
        // le dit.
        let remis = remettre(etat, acteur, ecole, message, texte("title"), texte("body")).await;
        if let Err(erreur) = remis {
            tracing::error!(
                request_id = %acteur.contexte.request_id,
                tenant_id = %ecole,
                code = erreur.code(),
                "message_plateforme_non_remis"
            );
        }
    }
    let mut op = OperationPlateforme::ouvrir_espace(etat, acteur, PERMISSION).await?;
    let une_page = Pagination {
        page: 1,
        page_size: 1,
    };
    let mut lus = lire(&mut op, acteur, Some(message), &une_page).await?;
    op.valider().await?;
    Ok(lus["items"][0].take())
}

fn identifiant(valeur: &Value) -> Result<Uuid, ErreurApi> {
    valeur
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .ok_or_else(|| ErreurApi::interne(&"identifiant de message illisible"))
}

/// Dépose le message chez une école, l'inscrit à son journal et note que c'est fait.
async fn remettre(
    etat: &AppState,
    acteur: &Acteur,
    ecole: Uuid,
    message: Uuid,
    titre: &str,
    corps: &str,
) -> Result<(), ErreurApi> {
    let mut op = OperationPlateforme::commencer(
        &etat.tenant_db,
        ecole,
        Some(acteur.user_id()),
        acteur.contexte.clone(),
    )
    .await?;
    let prevenus = op
        .notifier(&Notification {
            type_code: "platform.message",
            titre,
            corps,
            lien: None,
            donnees: json!({ "message_id": message }),
        })
        .await?;
    let a_moi: bool = sqlx::query_scalar("SELECT saas_message_remis($1, $2, $3)")
        .bind(acteur.user_id())
        .bind(message)
        .bind(i32::try_from(prevenus).unwrap_or(i32::MAX))
        .fetch_one(op.connexion())
        .await
        .map_err(crate::acces::traduire)?;
    if !a_moi {
        // Un second envoi de la même clé est passé avant : rien ne se dépose ici.
        return Ok(());
    }
    op.auditer(
        "saas_message.sent",
        "saas_message",
        Some(message),
        None,
        Some(&json!({ "title": titre, "recipients": prevenus })),
    )
    .await?;
    op.valider().await
}
