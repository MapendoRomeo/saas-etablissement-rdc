//! Encaissements, reçus, caisse, remboursements et dépenses (E-13).

use axum::Router;
use axum::routing::{get, post, put};
use socle::AppState;

mod caisses;
mod categories;
mod commun;
mod credits;
mod depenses;
mod encaissement;
mod guichet;
mod lettres;
mod modes;
mod paiements;
mod recu_pdf;
mod recu_remboursement;
mod recus;
mod remboursements;
mod repartition;
mod sessions;
mod versement;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/finance/payment-methods",
            get(modes::lister).post(modes::creer),
        )
        .route("/api/v1/finance/payment-methods/{id}", put(modes::modifier))
        .route(
            "/api/v1/finance/cash-registers",
            get(caisses::lister).post(caisses::creer),
        )
        .route(
            "/api/v1/finance/cash-registers/cashiers",
            get(caisses::caissiers_possibles),
        )
        .route(
            "/api/v1/finance/cash-registers/{id}",
            put(caisses::modifier),
        )
        .route("/api/v1/finance/cash-sessions", get(sessions::lister))
        .route("/api/v1/finance/cash-sessions/open", post(sessions::ouvrir))
        .route(
            "/api/v1/finance/cash-sessions/current",
            get(sessions::courantes),
        )
        .route("/api/v1/finance/cash-sessions/{id}", get(sessions::lire))
        .route(
            "/api/v1/finance/cash-sessions/{id}/close",
            post(sessions::cloturer),
        )
        .route(
            "/api/v1/finance/payments",
            get(paiements::lister).post(encaissement::creer),
        )
        .route("/api/v1/finance/payments/counter", get(guichet::lire))
        .route("/api/v1/finance/payments/credits", get(credits::lister))
        .route("/api/v1/finance/payments/{id}", get(paiements::lire))
        .route(
            "/api/v1/finance/payments/{id}/allocations",
            post(credits::affecter),
        )
        .route(
            "/api/v1/finance/payments/{id}/reverse",
            post(paiements::annuler),
        )
        .route("/api/v1/finance/receipts/{id}", get(recus::lire))
        .route("/api/v1/finance/receipts/{id}/pdf", get(recus::pdf))
        .route(
            "/api/v1/finance/refunds",
            get(remboursements::lister).post(remboursements::demander),
        )
        .route("/api/v1/finance/refunds/{id}", get(remboursements::lire))
        .route(
            "/api/v1/finance/refunds/{id}/pdf",
            get(recu_remboursement::pdf),
        )
        .route(
            "/api/v1/finance/refunds/{id}/approve",
            post(remboursements::approuver),
        )
        .route(
            "/api/v1/finance/refunds/{id}/reject",
            post(remboursements::refuser),
        )
        .route(
            "/api/v1/finance/refunds/{id}/pay",
            post(remboursements::verser),
        )
        .route(
            "/api/v1/finance/expense-categories",
            get(categories::lister).post(categories::creer),
        )
        .route(
            "/api/v1/finance/expense-categories/{id}",
            put(categories::modifier),
        )
        .route(
            "/api/v1/finance/expenses",
            get(depenses::lister).post(depenses::creer),
        )
        .route(
            "/api/v1/finance/expenses/{id}",
            get(depenses::lire).put(depenses::modifier),
        )
        .route(
            "/api/v1/finance/expenses/{id}/submit",
            post(depenses::soumettre),
        )
        .route(
            "/api/v1/finance/expenses/{id}/approve",
            post(depenses::approuver),
        )
        .route(
            "/api/v1/finance/expenses/{id}/reject",
            post(depenses::refuser),
        )
        .route("/api/v1/finance/expenses/{id}/pay", post(depenses::payer))
        .route(
            "/api/v1/finance/expenses/{id}/reverse",
            post(depenses::contre_passer),
        )
}
