//! Bulletins RDC-REF-V1 (E-12).
//!
//! Chaîne : [`dossier`] lit les données d'une classe, [`composition`] en tire
//! les instantanés (sans base), [`generation`] les écrit, [`publication`] les
//! fige, [`pdf`] les imprime, [`verification`] dit au public si un papier est
//! authentique. Tout ce qu'un bulletin affiche est dans son instantané
//! ([`instantane`]).

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod acces;
mod appreciations;
pub mod calcul;
mod composition;
mod controles;
mod dossier;
mod generation;
pub mod instantane;
mod lecture;
mod modele;
pub mod pdf;
mod publication;
mod qr;
mod verification;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/report-cards", get(lecture::lister))
        .route("/api/v1/report-cards/checks", get(controles::verifier))
        .route("/api/v1/report-cards/generate", post(generation::generer))
        .route("/api/v1/report-cards/review", post(publication::relire))
        .route("/api/v1/report-cards/publish", post(publication::publier))
        .route("/api/v1/report-cards/annual", get(publication::synthese))
        .route("/api/v1/report-cards/pdf", get(pdf::imprimer_classe))
        .route(
            "/api/v1/report-cards/template",
            get(modele::lire).put(modele::enregistrer),
        )
        .route(
            "/api/v1/report-cards/appraisals",
            get(appreciations::lire_classe).put(appreciations::saisir_classe),
        )
        .route(
            "/api/v1/report-card-verifications/{code}",
            get(verification::verifier),
        )
        .route("/api/v1/report-cards/{id}", get(lecture::lire))
        .route("/api/v1/report-cards/{id}/pdf", get(pdf::imprimer))
        .route(
            "/api/v1/report-cards/{id}/appraisal",
            put(appreciations::saisir),
        )
        .route(
            "/api/v1/report-cards/{id}/amend",
            post(publication::amender),
        )
}
