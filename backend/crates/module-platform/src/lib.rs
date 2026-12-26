//! Offres, abonnements, facturation de la plateforme et accès support (E-05,
//! US-05-03 à US-05-06), puis son pilotage : tableau de bord, dépenses et résultat,
//! fiche d'une école, messages, réglages, comptes et journal (FR-SAAS-006 à 012,
//! FR-AUD-005).
//!
//! Toutes les données vivent dans des tables de plateforme sans privilège pour
//! `app_rw` : les règles et le contrôle de la permission `saas.*` sont dans les
//! fonctions des migrations 0029 et 0066, ce crate valide la saisie, ouvre la
//! transaction dans le contexte de l'établissement concerné, audite et notifie.

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod abonnements;
mod acces;
mod comptes;
mod depenses;
mod echeances;
mod etablissement;
mod factures;
mod fiche;
mod imprimes;
mod journal;
mod messages;
mod modules;
mod parametres;
mod plans;
mod resultat;
mod saisie;
mod support;

pub use echeances::{Bilan, traiter_echeances};
pub use modules::exiger_module_souscrit;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/platform/plans",
            get(plans::lister).post(plans::creer),
        )
        .route("/api/v1/platform/plans/{id}", put(plans::modifier))
        .route(
            "/api/v1/platform/subscriptions",
            get(abonnements::lister).post(abonnements::souscrire),
        )
        .route(
            "/api/v1/platform/subscriptions/unsubscribed",
            get(abonnements::sans_abonnement),
        )
        .route(
            "/api/v1/platform/subscriptions/run-due",
            post(echeances::traiter_a_la_demande),
        )
        .route(
            "/api/v1/platform/subscriptions/{id}",
            get(abonnements::lire),
        )
        .route(
            "/api/v1/platform/subscriptions/{id}/plan",
            put(abonnements::changer_offre),
        )
        .route(
            "/api/v1/platform/subscriptions/{id}/modules",
            put(abonnements::definir_modules),
        )
        .route(
            "/api/v1/platform/subscriptions/{id}/{transition}",
            post(abonnements::transitionner),
        )
        .route(
            "/api/v1/platform/invoices",
            get(factures::lister).post(factures::emettre),
        )
        .route(
            "/api/v1/platform/invoices/exchange-rates",
            get(factures::lister_taux).post(factures::saisir_taux),
        )
        .route("/api/v1/platform/invoices/{id}", get(factures::lire))
        .route(
            "/api/v1/platform/invoices/{id}/payments",
            post(factures::encaisser),
        )
        .route(
            "/api/v1/platform/invoices/{id}/credit-notes",
            post(factures::emettre_avoir),
        )
        .route("/api/v1/platform/invoices/{id}/pdf", get(imprimes::facture))
        .route("/api/v1/platform/receipts/{id}/pdf", get(imprimes::recu))
        .route("/api/v1/platform/overview", get(fiche::vue_ensemble))
        .route(
            "/api/v1/platform/tenants/{tenant_id}",
            get(fiche::etablissement),
        )
        .route(
            "/api/v1/platform/expenses",
            get(depenses::lister).post(depenses::enregistrer),
        )
        .route(
            "/api/v1/platform/expenses/{id}/reverse",
            post(depenses::annuler),
        )
        .route("/api/v1/platform/reports/result", get(resultat::lire))
        .route("/api/v1/platform/reports/result/csv", get(resultat::csv))
        .route("/api/v1/platform/reports/result/pdf", get(resultat::pdf))
        .route(
            "/api/v1/platform/settings",
            get(parametres::lire).put(parametres::enregistrer),
        )
        .route(
            "/api/v1/platform/messages",
            get(messages::lister).post(messages::envoyer),
        )
        .route(
            "/api/v1/platform/messages/{id}/resume",
            post(messages::reprendre),
        )
        .route(
            "/api/v1/platform/accounts",
            get(comptes::lister).post(comptes::donner),
        )
        .route(
            "/api/v1/platform/accounts/{user_id}/revoke",
            post(comptes::retirer),
        )
        .route("/api/v1/platform/audit/events", get(journal::lister))
        .route(
            "/api/v1/platform/support",
            get(support::lister).post(support::demander),
        )
        .route(
            "/api/v1/platform/support/{id}/close",
            post(support::cloturer),
        )
        .route(
            "/api/v1/platform/support/{id}/diagnostic",
            get(support::diagnostiquer),
        )
        .route(
            "/api/v1/subscriptions/current",
            get(etablissement::abonnement),
        )
        .route(
            "/api/v1/subscriptions/modules",
            get(etablissement::modules_ouverts),
        )
        .route(
            "/api/v1/subscriptions/invoices",
            get(etablissement::factures),
        )
        .route(
            "/api/v1/subscriptions/invoices/{id}/pdf",
            get(imprimes::facture_ecole),
        )
        .route(
            "/api/v1/subscriptions/receipts/{id}/pdf",
            get(imprimes::recu_ecole),
        )
        .route(
            "/api/v1/subscriptions/support",
            get(etablissement::acces_support),
        )
        .route(
            "/api/v1/subscriptions/support/{id}/{decision}",
            post(etablissement::decider),
        )
}
