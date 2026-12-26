//! Salles, créneaux et emploi du temps (E-09).
//!
//! - `salles`, `creneaux`, `journees` : le cadre de la semaine (US-09-01) ;
//! - `brouillon` : planification d'une classe (US-09-02) ;
//! - `conflits`, `reglages`, `publication` : contrôle et publication (US-09-03) ;
//! - `lecture` : vues par classe, enseignant et salle (FR-TTB-007).

use axum::Router;
use axum::routing::{delete, get, post, put};
use socle::AppState;

mod brouillon;
mod commun;
pub mod conflits;
mod creneaux;
mod journees;
mod lecture;
mod publication;
mod reglages;
mod salles;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/timetable/rooms",
            get(salles::lister).post(salles::creer),
        )
        .route("/api/v1/timetable/rooms/{id}", put(salles::modifier))
        .route("/api/v1/timetable/rooms/{id}/week", get(lecture::salle))
        .route(
            "/api/v1/timetable/slots",
            get(creneaux::lister).post(creneaux::creer),
        )
        .route("/api/v1/timetable/slots/day", put(journees::composer))
        .route(
            "/api/v1/timetable/slots/duplicate",
            post(journees::dupliquer),
        )
        .route(
            "/api/v1/timetable/slots/{id}",
            put(creneaux::modifier).delete(creneaux::supprimer),
        )
        .route(
            "/api/v1/timetable/settings",
            get(reglages::lire).put(reglages::enregistrer),
        )
        .route("/api/v1/timetable/overview", get(lecture::vue_d_ensemble))
        .route("/api/v1/timetable/me", get(lecture::moi))
        .route("/api/v1/timetable/teachers/{id}", get(lecture::enseignant))
        .route("/api/v1/timetable/classes/{id}", get(lecture::classe))
        .route(
            "/api/v1/timetable/classes/{id}/history",
            get(lecture::historique),
        )
        .route(
            "/api/v1/timetable/classes/{id}/options",
            get(brouillon::options),
        )
        .route(
            "/api/v1/timetable/classes/{id}/entries",
            put(brouillon::planifier),
        )
        .route(
            "/api/v1/timetable/classes/{id}/draft",
            post(brouillon::copier).delete(brouillon::abandonner),
        )
        .route(
            "/api/v1/timetable/classes/{id}/review",
            get(publication::verifier),
        )
        .route(
            "/api/v1/timetable/classes/{id}/publish",
            post(publication::publier),
        )
        .route("/api/v1/timetable/entries/{id}", delete(brouillon::retirer))
}
