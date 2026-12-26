//! Présences (E-10) : appel, correction, verrouillage, justificatifs et
//! assiduité, plus l'application des saisies hors ligne pour `module-sync`.

use axum::routing::{get, post, put};
use axum::{Extension, Router};
use module_document::Services;
use socle::AppState;

mod absences;
mod arbitrage;
mod assiduite;
mod feuilles;
mod journee;
mod justificatifs;
mod pieces;
mod regles;
mod saisie;
mod synchro;

pub use synchro::{TYPE_MUTATION, appliquer_mutation};

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    routes_avec(Services::depuis_env())
}

/// Variante dont le stockage des pièces est fourni (tests).
pub fn routes_avec(services: Services) -> Router<AppState> {
    Router::new()
        .route("/api/v1/attendance/today", get(journee::classes))
        .route("/api/v1/attendance/lessons", get(journee::cours))
        .route(
            "/api/v1/attendance/sessions",
            get(feuilles::lister).post(feuilles::ouvrir),
        )
        .route("/api/v1/attendance/sessions/{id}", get(feuilles::lire))
        .route(
            "/api/v1/attendance/sessions/{id}/records",
            put(saisie::enregistrer),
        )
        .route(
            "/api/v1/attendance/sessions/{id}/conflicts",
            post(arbitrage::trancher),
        )
        .route(
            "/api/v1/attendance/sessions/{id}/submit",
            post(feuilles::valider),
        )
        .route(
            "/api/v1/attendance/sessions/{id}/lock",
            post(feuilles::verrouiller),
        )
        .route(
            "/api/v1/attendance/students/{id}/history",
            get(assiduite::eleve),
        )
        .route(
            "/api/v1/attendance/classes/{id}/summary",
            get(assiduite::classe),
        )
        .route(
            "/api/v1/attendance/justifications",
            get(justificatifs::lister).post(justificatifs::deposer),
        )
        .route(
            "/api/v1/attendance/justifications/{id}/review",
            post(justificatifs::traiter),
        )
        .route(
            "/api/v1/attendance/justifications/{id}/document",
            post(pieces::demander),
        )
        .route(
            "/api/v1/attendance/justifications/{id}/document/{document}/complete",
            post(pieces::finaliser),
        )
        .layer(Extension(services))
}
