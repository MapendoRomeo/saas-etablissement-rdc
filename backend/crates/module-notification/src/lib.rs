//! Boîte de notifications, préférences, annonces et envois asynchrones (E-16).
//!
//! Les autres modules déposent leurs notifications avec `socle::notifier` ; ce
//! crate les expose à leur destinataire et envoie les e-mails correspondants
//! depuis le worker ([`envoi`]).

use axum::routing::{get, post};
use axum::{Extension, Router};
use socle::AppState;

pub mod annonces;
pub mod boite;
pub mod catalogue;
pub mod envoi;
pub mod evenements;
pub mod preferences;
pub mod push;
pub mod smtp;

pub use catalogue::Canaux;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    routes_avec(Canaux::depuis_env())
}

/// Variante dont les canaux disponibles sont fournis (tests).
pub fn routes_avec(canaux: Canaux) -> Router<AppState> {
    Router::new()
        .route("/api/v1/notifications", get(boite::lister))
        .route("/api/v1/notifications/count", get(boite::compter))
        .route("/api/v1/notifications/read-all", post(boite::tout_lire))
        .route("/api/v1/notifications/{id}/read", post(boite::marquer_lue))
        .route(
            "/api/v1/notifications/preferences",
            get(preferences::lire).put(preferences::enregistrer),
        )
        .route(
            "/api/v1/notifications/announcements",
            get(annonces::lister).post(annonces::envoyer),
        )
        .route(
            "/api/v1/notifications/announcements/targets",
            get(annonces::cibles),
        )
        .route(
            "/api/v1/notifications/announcements/preview",
            post(annonces::previsualiser),
        )
        .layer(Extension(canaux))
}
