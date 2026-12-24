//! Espace famille, en lecture seule : ce qu'un parent voit de ses enfants et
//! un élève de lui-même (contrats-modules § 4.12, UX-PAR, US-21-06, 21-08,
//! 21-09).
//!
//! Chaque lecture passe par [`acces`] puis ne rend que des données publiées ou
//! émises. Un membre du personnel n'y voit que ses propres enfants.

use axum::Router;
use axum::routing::get;
use socle::AppState;

mod acces;
mod bulletins;
mod emploi_du_temps;
mod enfants;
mod finances;
mod notes;
mod presences;
mod regles;
mod reponse;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/family/children", get(enfants::lister))
        .route("/api/v1/family/children/{id}/marks", get(notes::lire))
        .route(
            "/api/v1/family/children/{id}/report-cards",
            get(bulletins::lister),
        )
        .route(
            "/api/v1/family/children/{id}/attendance",
            get(presences::lire),
        )
        .route(
            "/api/v1/family/children/{id}/timetable",
            get(emploi_du_temps::lire),
        )
        .route("/api/v1/family/children/{id}/finance", get(finances::lire))
}
