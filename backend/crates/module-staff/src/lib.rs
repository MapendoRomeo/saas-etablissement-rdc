//! Personnel, enseignants, contrats et affectations (E-08).

mod acces;
mod affectations;
mod annees;
mod avis;
mod charge;
mod commun;
mod comptes;
mod contrats;
mod coordonnees;
mod echeances;
mod employes;
mod enseignants;
mod historique;
mod personnes;
mod remplacements;
mod revisions;
mod simultanes;
mod statuts;
mod types_contrat;

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

pub use echeances::{accorder_affectations, signaler_contrats};

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/staff/employees",
            get(employes::lister).post(employes::creer),
        )
        .route(
            "/api/v1/staff/employees/{id}",
            get(employes::lire).put(employes::modifier),
        )
        .route(
            "/api/v1/staff/employees/{id}/status",
            post(statuts::changer),
        )
        .route(
            "/api/v1/staff/employees/{id}/status-impact",
            get(statuts::prevoir),
        )
        .route(
            "/api/v1/staff/employees/{id}/account",
            post(comptes::rattacher).delete(comptes::detacher),
        )
        .route(
            "/api/v1/staff/employees/{id}/contracts",
            get(contrats::lister).post(contrats::creer),
        )
        .route("/api/v1/staff/functions", get(employes::lister_fonctions))
        .route("/api/v1/staff/accounts", get(comptes::lister))
        .route(
            "/api/v1/staff/teachers",
            get(enseignants::lister).post(enseignants::creer),
        )
        .route(
            "/api/v1/staff/teachers/{id}",
            get(enseignants::lire).put(enseignants::modifier),
        )
        .route("/api/v1/staff/teachers/{id}/workload", get(charge::lire))
        .route("/api/v1/staff/teachers/{id}/history", get(historique::lire))
        .route(
            "/api/v1/staff/teachers/{id}/account",
            post(comptes::rattacher_enseignant).delete(comptes::detacher_enseignant),
        )
        .route(
            "/api/v1/staff/teachers/{id}/invitation",
            post(comptes::inviter_enseignant),
        )
        .route("/api/v1/staff/me/workload", get(charge::lire_la_mienne))
        .route(
            "/api/v1/staff/me/contact",
            get(coordonnees::lire).put(coordonnees::modifier),
        )
        .route(
            "/api/v1/staff/contract-types",
            get(types_contrat::lister).post(types_contrat::creer),
        )
        .route(
            "/api/v1/staff/contract-types/{id}",
            put(types_contrat::modifier),
        )
        .route(
            "/api/v1/staff/contracts/{id}",
            get(contrats::lire).put(contrats::modifier),
        )
        .route(
            "/api/v1/staff/contracts/{id}/activate",
            post(contrats::activer),
        )
        .route("/api/v1/staff/contracts/{id}/end", post(contrats::terminer))
        .route(
            "/api/v1/staff/contracts/{id}/salary-revisions",
            get(revisions::lister).post(revisions::creer),
        )
        .route(
            "/api/v1/staff/assignments/overview",
            get(affectations::vue_par_classe),
        )
        .route(
            "/api/v1/staff/assignments/homeroom",
            get(affectations::lister_titulariats).post(affectations::designer_titulaire),
        )
        .route(
            "/api/v1/staff/assignments/homeroom/{id}",
            put(affectations::corriger_titulariat),
        )
        .route(
            "/api/v1/staff/assignments/homeroom/{id}/end",
            post(affectations::terminer_titulariat),
        )
        .route(
            "/api/v1/staff/assignments/courses",
            get(affectations::lister_cours).post(affectations::affecter_cours),
        )
        .route(
            "/api/v1/staff/assignments/courses/{id}",
            put(affectations::corriger_cours),
        )
        .route(
            "/api/v1/staff/assignments/courses/{id}/end",
            post(affectations::terminer_cours),
        )
        .route(
            "/api/v1/staff/replacements",
            get(remplacements::lister).post(remplacements::creer),
        )
        .route(
            "/api/v1/staff/replacements/{id}/cancel",
            post(remplacements::annuler),
        )
}
