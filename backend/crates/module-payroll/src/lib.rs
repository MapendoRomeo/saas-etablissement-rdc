//! Rubriques, avances, cycles de paie et fiches (E-14).
//!
//! Les règles congolaises de cotisations et d'impôt (question Q28) ne sont pas
//! tranchées : aucun taux ni barème n'est codé. Le moteur (`calcul`) applique
//! les rubriques saisies par l'établissement et signale un cycle sans retenue.

use axum::Router;
use axum::routing::{delete, get, post, put};
use socle::AppState;

mod annulation;
mod avances;
pub mod calcul;
#[cfg(test)]
mod calcul_tests;
mod commun;
mod contrats;
mod cycles;
mod decision;
mod fiche_pdf;
mod fiches;
mod format;
mod historique;
mod preparation;
mod remise;
mod rubriques;
mod variables;
mod versements;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/payroll/components",
            get(rubriques::lister).post(rubriques::creer),
        )
        .route("/api/v1/payroll/components/{id}", put(rubriques::modifier))
        .route(
            "/api/v1/payroll/components/{id}/apply",
            post(rubriques::appliquer),
        )
        .route("/api/v1/payroll/employees", get(contrats::employes))
        .route(
            "/api/v1/payroll/employees/{id}/payslips",
            get(fiches::d_un_employe),
        )
        .route(
            "/api/v1/payroll/employees/{id}/history",
            get(historique::lire),
        )
        .route(
            "/api/v1/payroll/contracts/{id}/components",
            get(contrats::rubriques).post(contrats::rattacher),
        )
        .route(
            "/api/v1/payroll/contracts/{id}/components/{rattachement}",
            delete(contrats::detacher),
        )
        .route(
            "/api/v1/payroll/contracts/{id}/components/{rattachement}/end",
            post(contrats::terminer),
        )
        .route(
            "/api/v1/payroll/advances",
            get(avances::lister).post(avances::demander),
        )
        .route(
            "/api/v1/payroll/advances/{id}/approve",
            post(avances::approuver),
        )
        .route(
            "/api/v1/payroll/advances/{id}/cancel",
            post(avances::annuler),
        )
        .route(
            "/api/v1/payroll/advances/{id}/repay",
            post(avances::rembourser),
        )
        .route(
            "/api/v1/payroll/variables",
            get(variables::lister).post(variables::creer),
        )
        .route(
            "/api/v1/payroll/variables/{id}",
            put(variables::modifier).delete(variables::supprimer),
        )
        .route(
            "/api/v1/payroll/runs",
            get(cycles::lister).post(cycles::creer),
        )
        .route("/api/v1/payroll/runs/{id}", get(cycles::lire))
        .route("/api/v1/payroll/runs/{id}/items", get(cycles::lignes))
        .route(
            "/api/v1/payroll/runs/{id}/calculate",
            post(preparation::calculer_cycle),
        )
        .route(
            "/api/v1/payroll/runs/{id}/approve",
            post(decision::approuver),
        )
        .route("/api/v1/payroll/runs/{id}/pay", post(decision::verser))
        .route(
            "/api/v1/payroll/runs/{id}/payout",
            get(remise::apercu_du_cycle),
        )
        .route(
            "/api/v1/payroll/runs/{id}/payslips/pdf",
            get(fiches::pdf_du_cycle),
        )
        .route("/api/v1/payroll/runs/{id}/close", post(decision::cloturer))
        .route("/api/v1/payroll/runs/{id}/cancel", post(cycles::annuler))
        .route("/api/v1/payroll/runs/{id}/correct", post(cycles::corriger))
        .route("/api/v1/payroll/me/payslips", get(fiches::miennes))
        .route("/api/v1/payroll/payslips/{id}", get(fiches::lire))
        .route("/api/v1/payroll/payslips/{id}/pdf", get(fiches::pdf))
        .route(
            "/api/v1/payroll/payslips/{id}/payout",
            get(remise::apercu_de_la_fiche),
        )
        .route(
            "/api/v1/payroll/payslips/{id}/payment",
            post(versements::verser),
        )
        .route(
            "/api/v1/payroll/payslips/{id}/payment/fail",
            post(versements::signaler_retour),
        )
}
