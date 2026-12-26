//! Élèves, tuteurs, inscriptions et données médicales (E-07, US-18-04).

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod annonces;
mod categories;
mod classes;
mod commun;
mod comptes;
mod doublons;
mod eleves;
mod import;
mod inscriptions;
mod lots;
mod medical;
mod mouvements;
mod photos;
mod tuteurs;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/students", get(eleves::lister).post(eleves::creer))
        .route(
            "/api/v1/students/categories",
            get(categories::lister).post(categories::creer),
        )
        .route(
            "/api/v1/students/categories/{id}",
            put(categories::modifier),
        )
        .route("/api/v1/students/duplicates", get(doublons::lister))
        .route(
            "/api/v1/students/duplicates/dismiss",
            post(doublons::ecarter),
        )
        .route(
            "/api/v1/students/duplicates/restore",
            post(doublons::reprendre),
        )
        .route(
            "/api/v1/students/imports",
            get(import::lister).post(import::deposer),
        )
        .route("/api/v1/students/imports/template", get(import::modele))
        .route(
            "/api/v1/students/imports/{id}",
            get(import::lire).delete(import::abandonner),
        )
        .route(
            "/api/v1/students/imports/{id}/rows",
            get(import::lignes).put(import::corriger),
        )
        .route(
            "/api/v1/students/imports/{id}/classes",
            put(import::associer_classe),
        )
        .route("/api/v1/students/imports/{id}/file", get(import::annote))
        .route(
            "/api/v1/students/imports/{id}/confirm",
            post(import::confirmer),
        )
        .route(
            "/api/v1/students/imports/{id}/cancel",
            post(import::annuler),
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
        .route("/api/v1/students/photos", get(photos::de_la_classe))
        .route(
            "/api/v1/students/{id}/photo",
            get(photos::lire)
                .put(photos::enregistrer)
                .delete(photos::retirer),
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
            "/api/v1/enrollments/{id}/confirm",
            post(inscriptions::confirmer),
        )
        .route(
            "/api/v1/enrollments/{id}/abandon",
            post(inscriptions::abandonner),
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
