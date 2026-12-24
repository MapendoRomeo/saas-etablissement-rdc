//! Lecture parent et élève (UX-PAR, US-21-06, 21-08, 21-09).

use axum::Router;
use socle::AppState;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
