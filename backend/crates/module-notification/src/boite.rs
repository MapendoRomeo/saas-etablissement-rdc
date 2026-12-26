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

/// Une notification, pour son seul destinataire : ce qu'ouvre un message reçu sur
/// un téléphone. Son `link` mène à la page concernée, qui revérifie les droits.
pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let ligne: Option<Ligne> = sqlx::query_as(
        "SELECT id, notification_type, title, body, link, data, read_at, created_at
         FROM notifications
         WHERE tenant_id = $1 AND recipient_user_id = $2 AND id = $3",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?;
    let Some(ligne) = ligne else {
        return Err(absente(&mut op, id).await?);
    };
    op.valider().await?;
    Ok(Json(NotificationVue::from(ligne)).into_response())
}

/// Une personne membre de deux écoles garde sur son téléphone des messages de
/// l'autre : on lui dit laquelle. Pour toute autre personne, la notification
/// n'existe pas.
async fn absente(op: &mut Operation<'_>, id: Uuid) -> Result<ErreurApi, ErreurApi> {
    let user_id = op.acteur.user_id();
    let ailleurs: Option<(Uuid, String)> =
        sqlx::query_as("SELECT tenant_id, name FROM notification_autre_ecole($1, $2)")
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut **op)
            .await?;
    Ok(match ailleurs {
        Some((tenant_id, nom)) => ErreurApi::conflit(
            "NOTIFICATION_OTHER_SCHOOL",
            format!("Ce message vient de « {nom} ». Changez d'établissement pour le lire."),
        )
        .avec_donnees(json!({ "tenant_id": tenant_id, "tenant_name": nom })),
        None => ErreurApi::introuvable("Cette notification est introuvable."),
    })
}

#[derive(Debug, Deserialize)]
pub struct Lecture {
    /// `push` quand la notification est ouverte depuis un message du téléphone.
    source: Option<String>,
}

/// Sans effet sur la date de première lecture si la notification est déjà lue.
pub async fn marquer_lue(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(lecture): Query<Lecture>,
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
    if lecture.source.as_deref() == Some("push") {
        // Comptée une fois, seulement si un message est parti, et pour le téléphone de
        // cette session : une même personne peut en avoir un de chaque plateforme.
        sqlx::query(
            "UPDATE push_deliveries SET opened_at = now()
             WHERE tenant_id = $1 AND id = (
                 SELECT l.id FROM push_deliveries l
                 JOIN device_tokens d ON d.tenant_id = l.tenant_id AND d.id = l.device_id
                 WHERE l.tenant_id = $1 AND l.notification_id = $2 AND l.status = 'sent'
                 ORDER BY d.session_id = $3 DESC, l.sent_at, l.id LIMIT 1)
               AND opened_at IS NULL",
        )
        .bind(acteur.tenant_id())
        .bind(id)
        .bind(acteur.session.session_id)
        .execute(&mut *op)
        .await?;
    }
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
