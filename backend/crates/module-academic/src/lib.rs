//! Cycles, grades, sections, classes, matières et cours de classe (E-06).

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod classes;
mod commun;
mod cours;
mod matieres;
mod modeles;
mod offres;
mod regles_classes;
mod structure;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/academics/structure", get(structure::lire))
        .route(
            "/api/v1/academics/structure/initialize",
            post(structure::initialiser),
        )
        .route("/api/v1/academics/cycles", post(structure::creer_cycle))
        .route(
            "/api/v1/academics/cycles/{id}",
            put(structure::modifier_cycle),
        )
        .route("/api/v1/academics/grades", post(structure::creer_grade))
        .route(
            "/api/v1/academics/grades/{id}",
            put(structure::modifier_grade),
        )
        .route("/api/v1/academics/sections", post(structure::creer_section))
        .route(
            "/api/v1/academics/sections/{id}",
            put(structure::modifier_section),
        )
        .route(
            "/api/v1/academics/class-settings",
            get(regles_classes::lire).put(regles_classes::enregistrer),
        )
        .route(
            "/api/v1/academics/class-settings/preview",
            get(regles_classes::apercu),
        )
        .route(
            "/api/v1/academics/classes",
            get(classes::lister).post(classes::creer),
        )
        .route(
            "/api/v1/academics/classes/{id}",
            get(classes::lire).put(classes::modifier),
        )
        .route(
            "/api/v1/academics/classes/{id}/archive",
            post(classes::archiver),
        )
        .route(
            "/api/v1/academics/classes/{id}/students",
            get(classes::lister_eleves),
        )
        .route(
            "/api/v1/academics/classes/{id}/subjects",
            get(cours::lister).post(cours::ajouter),
        )
        .route(
            "/api/v1/academics/classes/{id}/subjects/apply-offering",
            post(cours::appliquer_offre_a_la_classe),
        )
        .route(
            "/api/v1/academics/class-subjects/{id}",
            put(cours::modifier),
        )
        .route(
            "/api/v1/academics/class-subjects/{id}/deactivate",
            post(cours::desactiver),
        )
        .route(
            "/api/v1/academics/subjects",
            get(matieres::lister).post(matieres::creer),
        )
        .route("/api/v1/academics/subjects/{id}", put(matieres::modifier))
        .route(
            "/api/v1/academics/offerings",
            get(offres::lister).put(offres::remplacer),
        )
        .route("/api/v1/academics/offerings/copy", post(offres::reprendre))
}
