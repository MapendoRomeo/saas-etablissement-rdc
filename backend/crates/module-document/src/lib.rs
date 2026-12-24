//! Documents et fichiers sécurisés (E-15).

use axum::Router;
use socle::AppState;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
