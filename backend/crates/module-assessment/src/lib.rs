//! Barèmes, évaluations, notes et résultats (E-11).

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod acces;
mod annee;
mod appreciations;
mod bareme;
mod baremes;
pub mod calcul;
mod carnet;
mod configuration;
mod cours;
mod decisions;
mod dossier;
mod erreurs;
mod evaluations;
mod manquantes;
mod mutation;
mod notes;
mod publication;
mod resultats;
mod saisie;
mod visibilite;

pub use mutation::{TYPE_MUTATION, appliquer_mutation};

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/assessment/categories",
            get(configuration::lister_categories).post(configuration::creer_categorie),
        )
        .route(
            "/api/v1/assessment/categories/{id}",
            put(configuration::modifier_categorie),
        )
        .route(
            "/api/v1/assessment/schemes",
            get(baremes::lister).post(baremes::creer),
        )
        .route("/api/v1/assessment/schemes/{id}", put(baremes::modifier))
        .route(
            "/api/v1/assessment/schemes/{id}/duplicate",
            post(baremes::dupliquer),
        )
        .route(
            "/api/v1/assessment/appreciations",
            get(appreciations::lire).put(appreciations::remplacer),
        )
        .route(
            "/api/v1/assessment/decision-rules",
            get(decisions::lister).post(decisions::creer),
        )
        .route(
            "/api/v1/assessment/decision-rules/{id}",
            put(decisions::modifier),
        )
        .route("/api/v1/assessment/courses", get(cours::lister))
        .route("/api/v1/assessment/courses/{id}", get(cours::lire))
        .route(
            "/api/v1/assessment/courses/{id}/gradebook",
            get(carnet::lire),
        )
        .route("/api/v1/assessment/missing-marks", get(manquantes::lister))
        .route(
            "/api/v1/assessment/missing-marks/remind",
            post(manquantes::relancer),
        )
        .route(
            "/api/v1/assessment/evaluations",
            get(evaluations::lister).post(evaluations::creer),
        )
        .route(
            "/api/v1/assessment/evaluations/{id}",
            get(evaluations::lire)
                .put(evaluations::modifier)
                .delete(evaluations::supprimer),
        )
        .route(
            "/api/v1/assessment/evaluations/{id}/publish",
            post(publication::publier),
        )
        .route(
            "/api/v1/assessment/evaluations/{id}/hide",
            post(visibilite::masquer),
        )
        .route(
            "/api/v1/assessment/evaluations/{id}/show",
            post(visibilite::montrer),
        )
        .route(
            "/api/v1/assessment/evaluations/{id}/marks",
            get(notes::lire).put(notes::enregistrer),
        )
        .route(
            "/api/v1/assessment/marks/{id}/correct",
            post(notes::corriger),
        )
        .route(
            "/api/v1/assessment/marks/{id}/history",
            get(notes::historique),
        )
        .route("/api/v1/assessment/results", get(resultats::lire))
        .route(
            "/api/v1/assessment/results/compute",
            post(resultats::calculer),
        )
}
