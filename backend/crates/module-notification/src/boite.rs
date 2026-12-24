//! Boîte personnelle : liste, compteur et lecture. Aucune permission n'est
//! exigée ; chaque requête est bornée au compte de la session et à son
//! établissement courant.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::catalogue;

#[derive(Debug, Deserialize)]
pub struct Filtres {
    #[serde(default)]
    unread: bool,
    #[serde(rename = "type")]
    type_notification: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    notification_type: String,
    title: String,
    body: String,
    link: Option<String>,
    data: Value,
    read_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
struct NotificationVue {
    id: Uuid,
    notification_type: String,
    type_label: String,
    category: &'static str,
    title: String,
    body: String,
    link: Option<String>,
    data: Value,
    read_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl From<Ligne> for NotificationVue {
    fn from(ligne: Ligne) -> Self {
        let (type_label, category) = catalogue::presenter(&ligne.notification_type);
        Self {
            type_label,
            category,
            id: ligne.id,
            notification_type: ligne.notification_type,
            title: ligne.title,
            body: ligne.body,
            link: ligne.link,
            data: ligne.data,
            read_at: ligne.read_at,
            created_at: ligne.created_at,
        }
    }
}

async fn non_lues(op: &mut Operation<'_>) -> Result<i64, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM notifications
         WHERE tenant_id = $1 AND recipient_user_id = $2 AND read_at IS NULL",
    )
    .bind(tenant_id)
    .bind(user_id)
    .fetch_one(&mut **op)
    .await?)
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications
         WHERE tenant_id = $1 AND recipient_user_id = $2
           AND (NOT $3 OR read_at IS NULL) AND ($4::text IS NULL OR notification_type = $4)",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(filtres.unread)
    .bind(&filtres.type_notification)
    .fetch_one(&mut *op)
    .await?;
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT id, notification_type, title, body, link, data, read_at, created_at
         FROM notifications
         WHERE tenant_id = $1 AND recipient_user_id = $2
           AND (NOT $3 OR read_at IS NULL) AND ($4::text IS NULL OR notification_type = $4)
         ORDER BY created_at DESC, id DESC
         LIMIT $5 OFFSET $6",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(filtres.unread)
    .bind(&filtres.type_notification)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let non_lues = non_lues(&mut op).await?;
    op.valider().await?;

    let items: Vec<NotificationVue> = lignes.into_iter().map(Into::into).collect();
    let mut corps = page(items, total, &pagination);
    corps["unread"] = json!(non_lues);
    Ok(Json(corps).into_response())
}

pub async fn compter(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let non_lues = non_lues(&mut op).await?;
    op.valider().await?;
    Ok(Json(json!({ "unread": non_lues })).into_response())
}

/// Sans effet sur la date de première lecture si la notification est déjà lue.
pub async fn marquer_lue(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let ligne: Ligne = sqlx::query_as(
        "UPDATE notifications SET read_at = coalesce(read_at, now())
         WHERE tenant_id = $1 AND recipient_user_id = $2 AND id = $3
         RETURNING id, notification_type, title, body, link, data, read_at, created_at",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Cette notification est introuvable."))?;
    op.valider().await?;
    Ok(Json(NotificationVue::from(ligne)).into_response())
}

pub async fn tout_lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let lues = sqlx::query(
        "UPDATE notifications SET read_at = now()
         WHERE tenant_id = $1 AND recipient_user_id = $2 AND read_at IS NULL",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?
    .rows_affected();
    // Relu dans la même transaction : une notification déposée entre-temps
    // reste non lue et doit être comptée.
    let non_lues = non_lues(&mut op).await?;
    op.valider().await?;
    Ok(Json(json!({ "updated": lues, "unread": non_lues })).into_response())
}
