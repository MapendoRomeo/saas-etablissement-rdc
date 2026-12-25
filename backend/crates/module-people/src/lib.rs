//! Élèves, tuteurs, inscriptions et données médicales (E-07, US-18-04).

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod annonces;
mod classes;
mod commun;
mod comptes;
mod eleves;
mod inscriptions;
mod lots;
mod medical;
mod mouvements;
mod tuteurs;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/students", get(eleves::lister).post(eleves::creer))
        .route(
            "/api/v1/students/categories",
            get(eleves::lister_categories).post(eleves::creer_categorie),
        )
        .route(
            "/api/v1/students/{id}",
            get(eleves::lire).put(eleves::modifier),
        )
        .route("/api/v1/students/{id}/archive", post(eleves::archiver))
        .route("/api/v1/students/{id}/restore", post(eleves::restaurer))
        .route(
            "/api/v1/students/{id}/medical",
            get(medical::lire).put(medical::enregistrer),
        )
        .route("/api/v1/students/{id}/guardians", post(tuteurs::ajouter))
        .route(
            "/api/v1/students/{id}/account",
            post(comptes::ouvrir_acces_eleve),
        )
        .route("/api/v1/guardians", get(tuteurs::lister))
        .route(
            "/api/v1/guardians/{id}",
            get(tuteurs::lire).put(tuteurs::modifier),
        )
        .route(
            "/api/v1/guardians/{id}/account",
            post(comptes::ouvrir_acces_tuteur),
        )
        .route(
            "/api/v1/guardians/links/{id}",
            put(tuteurs::modifier_lien).delete(tuteurs::terminer_lien),
        )
        .route(
            "/api/v1/guardians/links/{id}/verify",
            post(tuteurs::verifier_lien),
        )
        .route(
            "/api/v1/enrollments",
            get(inscriptions::lister).post(inscriptions::creer),
        )
        .route("/api/v1/enrollments/batch", post(lots::creer_lot))
        .route(
            "/api/v1/enrollments/batch/change-class",
            post(lots::changer_classe_lot),
        )
        .route(
            "/api/v1/enrollments/batch/complete",
            post(lots::terminer_lot),
        )
        .route(
            "/api/v1/enrollments/{id}/change-class",
            post(mouvements::changer_classe),
        )
        .route(
            "/api/v1/enrollments/{id}/transfer",
            post(mouvements::transferer),
        )
        .route(
            "/api/v1/enrollments/{id}/withdraw",
            post(mouvements::retirer),
        )
        .route(
            "/api/v1/enrollments/{id}/complete",
            post(mouvements::terminer),
        )
        .route(
            "/api/v1/enrollments/{id}/fees",
            get(inscriptions::frais_applicables),
        )
}
