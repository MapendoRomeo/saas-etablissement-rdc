//! École, campus, années, périodes et numérotation (E-06).

use axum::Router;
use socle::AppState;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
