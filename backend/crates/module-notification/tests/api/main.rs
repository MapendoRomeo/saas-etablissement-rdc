//! Tests d'intégration du module Notifications (E-16).

mod annonces;
mod appareils;
mod boite;
mod envois;
mod faux_fournisseurs;
mod preferences;
mod push;
mod smtp;
mod telephones;

use axum::http::StatusCode;
use kernel::TenantId;
use module_notification::evenements::Evenement;
use module_notification::{Canaux, routes_avec};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use socle::notifier::Notification;
use uuid::Uuid;

pub async fn banc() -> Banc {
    Banc::nouveau(routes_avec(Canaux::nouveau(true, &[]))).await
}

pub fn jeton_android() -> String {
    format!(
        "{}:APA91b{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    )
}

pub fn jeton_iphone() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub async fn inscrire(banc: &Banc, compte: &Compte, saisie: Value) -> (StatusCode, Value) {
    let chemin = "/api/v1/notifications/devices";
    banc.appeler("POST", chemin, compte, Some(saisie)).await
}

/// Événements publiés pour l'établissement, sans les réclamer.
pub async fn evenements_du_banc(banc: &Banc) -> Vec<Evenement> {
    sqlx::query_as(
        "SELECT id, tenant_id, event_type, payload, attempts + 1 AS attempts
         FROM outbox_events WHERE tenant_id = $1 ORDER BY occurred_at",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("événements")
}

/// Dépose une notification comme le ferait un autre module.
pub async fn deposer(banc: &Banc, comptes: &[Uuid], type_code: &str, titre: &str) -> u64 {
    let mut tx = banc
        .etat
        .tenant_db
        .begin(TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let deposees = socle::notifier::notifier(
        &mut tx,
        banc.tenant,
        comptes,
        &Notification {
            type_code,
            titre,
            corps: "Le détail est disponible dans l'application.",
            lien: Some("/famille"),
            donnees: json!({}),
        },
    )
    .await
    .expect("dépôt");
    tx.commit().await.expect("validation");
    deposees
}
