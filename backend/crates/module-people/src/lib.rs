//! Élèves, tuteurs, inscriptions et données médicales (E-07, US-18-04).

use axum::Router;
use socle::AppState;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
