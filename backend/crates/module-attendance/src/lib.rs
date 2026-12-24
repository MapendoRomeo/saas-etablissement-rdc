//! Présences (E-10) : appel, correction, verrouillage, justificatifs et
//! assiduité, plus l'application des saisies hors ligne pour `module-sync`.

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod absences;
mod assiduite;
mod feuilles;
mod justificatifs;
mod regles;
mod saisie;
mod synchro;

pub use synchro::{TYPE_MUTATION, appliquer_mutation};

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/attendance/today", get(feuilles::journee))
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
}
