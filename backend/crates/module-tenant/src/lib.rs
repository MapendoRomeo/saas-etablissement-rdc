//! École, campus, années, périodes et numérotation (E-06).

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod annees;
mod calendrier;
mod campus;
mod ecole;
mod images;
mod mise_en_service;
mod modele;
mod numerotation;
mod periodes;
mod saisie;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/school", get(ecole::lire).put(ecole::enregistrer))
        .route(
            "/api/v1/school/images/{genre}",
            get(images::lire)
                .put(images::enregistrer)
                .delete(images::retirer),
        )
        .route("/api/v1/school/setup", get(mise_en_service::lire))
        .route(
            "/api/v1/school/campuses",
            get(campus::lister).post(campus::creer),
        )
        .route("/api/v1/school/campuses/{id}", put(campus::modifier))
        .route(
            "/api/v1/school/numbering",
            get(numerotation::lister).put(numerotation::enregistrer),
        )
        .route(
            "/api/v1/academics/years",
            get(annees::lister).post(annees::creer),
        )
        .route("/api/v1/academics/years/template", get(modele::proposer))
        .route(
            "/api/v1/academics/years/{id}",
            get(annees::lire).put(annees::modifier),
        )
        .route(
            "/api/v1/academics/years/{id}/activate",
            post(annees::activer),
        )
        .route("/api/v1/academics/years/{id}/close", post(annees::cloturer))
        .route("/api/v1/academics/years/{id}/reopen", post(annees::rouvrir))
        .route(
            "/api/v1/academics/years/{id}/periods",
            post(periodes::creer),
        )
        .route(
            "/api/v1/academics/periods/{id}",
            put(periodes::modifier).delete(periodes::supprimer),
        )
        .route(
            "/api/v1/academics/periods/{id}/status",
            post(periodes::changer_statut),
        )
}
