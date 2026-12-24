//! Boîte de notifications, préférences et envois asynchrones (E-16).

use axum::Router;
use socle::AppState;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
}
