//! Frais, taux de change, remises et factures (E-13).
//!
//! Les encaissements appartiennent à `module-cash` : ce module n'écrit jamais
//! `paid_minor`, que seule `finance_recalculer_facture` met à jour. Un avoir
//! supérieur au solde libère des affectations, qui deviennent un crédit.

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod avoir_pdf;
mod avoirs;
mod calcul;
mod commun;
mod echeanciers;
mod facturation;
mod facture_pdf;
mod factures;
mod frais;
mod impayes;
mod reglages;
mod relances;
mod remises;
mod retards;
mod soldes;
mod taux;

pub use retards::signaler_retards;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/finance/exchange-rates",
            get(taux::lister).post(taux::saisir),
        )
        .route("/api/v1/finance/exchange-rates/current", get(taux::courant))
        .route("/api/v1/finance/exchange-rates/{id}", put(taux::corriger))
        .route(
            "/api/v1/finance/exchange-rates/{id}/validate",
            post(taux::valider),
        )
        .route(
            "/api/v1/finance/fees",
            get(frais::lister).post(frais::creer),
        )
        .route("/api/v1/finance/fees/{id}", put(frais::modifier))
        .route("/api/v1/finance/fees/{id}/archive", post(frais::archiver))
        .route("/api/v1/finance/fees/{id}/versions", get(frais::versions))
        .route(
            "/api/v1/finance/discounts",
            get(remises::lister).post(remises::demander),
        )
        .route(
            "/api/v1/finance/discounts/{id}/approve",
            post(remises::approuver),
        )
        .route(
            "/api/v1/finance/discounts/{id}/reject",
            post(remises::refuser),
        )
        .route(
            "/api/v1/finance/invoices",
            get(factures::lister).post(facturation::creer),
        )
        .route(
            "/api/v1/finance/invoices/batch",
            post(facturation::facturer_lot),
        )
        .route(
            "/api/v1/finance/invoices/batch/preview",
            post(facturation::apercu),
        )
        .route(
            "/api/v1/finance/invoices/batch/issue",
            post(factures::emettre_des_brouillons),
        )
        .route(
            "/api/v1/finance/invoices/reminders",
            post(relances::relancer),
        )
        .route("/api/v1/finance/invoices/{id}", get(factures::lire))
        .route(
            "/api/v1/finance/invoices/{id}/pdf",
            get(facture_pdf::telecharger),
        )
        .route(
            "/api/v1/finance/invoices/{id}/issue",
            post(factures::emettre_une),
        )
        .route(
            "/api/v1/finance/invoices/{id}/void",
            post(factures::annuler),
        )
        .route(
            "/api/v1/finance/invoices/{id}/credit-notes",
            post(avoirs::emettre),
        )
        .route(
            "/api/v1/finance/invoices/{id}/payment-plan",
            post(echeanciers::accorder).delete(echeanciers::retirer),
        )
        .route(
            "/api/v1/finance/invoices/{id}/rebill",
            post(facturation::refaire),
        )
        .route(
            "/api/v1/finance/credit-notes/{id}/pdf",
            get(avoir_pdf::telecharger),
        )
        .route("/api/v1/finance/settings", get(reglages::lire))
        .route(
            "/api/v1/finance/settings/mentions",
            put(reglages::enregistrer_mentions),
        )
        .route(
            "/api/v1/finance/settings/expense-approval",
            put(reglages::enregistrer_circuit),
        )
        .route("/api/v1/finance/balances", get(impayes::lister))
        .route("/api/v1/finance/balances/export", get(impayes::exporter))
        .route("/api/v1/finance/balances/overview", get(soldes::synthese))
        .route("/api/v1/finance/balances/students/{id}", get(soldes::eleve))
}
