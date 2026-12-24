//! Tests d'intégration du module Notifications (E-16).

mod annonces;
mod boite;
mod envois;
mod preferences;
mod smtp;

use kernel::TenantId;
use module_notification::{Canaux, routes_avec};
use serde_json::json;
use socle::banc::Banc;
use socle::notifier::Notification;
use uuid::Uuid;

pub async fn banc() -> Banc {
    Banc::nouveau(routes_avec(Canaux::nouveau(true, false))).await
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
