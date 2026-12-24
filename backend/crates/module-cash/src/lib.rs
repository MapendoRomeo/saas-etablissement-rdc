//! Encaissements, reçus, caisse, remboursements et dépenses (E-13).

use axum::Router;
use socle::AppState;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
