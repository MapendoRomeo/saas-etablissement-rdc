//! Synchronisation hors ligne Android et iOS (E-20, architecture § 10) :
//! `POST /sync/push` applique les saisies faites sans réseau, `GET /sync/pull`
//! livre ce qui a changé dans le périmètre de l'enseignant.
//!
//! Le module n'écrit aucune donnée métier lui-même : chaque type de saisie est
//! appliqué par le module qui en porte les règles.

use axum::Router;
use axum::routing::{get, post};
use socle::AppState;

mod conflits;
mod curseur;
mod pull;
mod push;

use sqlx::PgConnection;

/// Modules ouverts à l'établissement. La synchronisation porte les saisies de
/// deux modules facultatifs : la garde des routes ne les distingue pas.
struct Modules(Vec<String>);

impl Modules {
    async fn charger(connexion: &mut PgConnection) -> Result<Self, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT array(SELECT jsonb_array_elements_text(
                              saas_modules_etablissement() -> 'modules'))",
        )
        .fetch_one(connexion)
        .await
        .map(Self)
    }

    fn ouvert(&self, module: &str) -> bool {
        self.0.iter().any(|code| code == module)
    }
}

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/sync/push", post(push::recevoir))
        .route("/api/v1/sync/pull", get(pull::livrer))
}
