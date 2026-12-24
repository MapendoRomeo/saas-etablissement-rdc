//! Tableaux de bord, rapports et exports (E-17).
//!
//! Le module lit les tables des autres domaines et n'écrit que `export_jobs`.
//! Les mêmes définitions servent au tableau de bord, aux rapports et aux
//! exports : un indicateur ne peut pas contredire le rapport qui le détaille.

use axum::Router;
use axum::routing::get;
use socle::AppState;

mod accueil;
mod assiduite;
mod contexte;
mod csv;
mod effectifs;
mod export;
mod finances;
mod options;
mod paie;
mod pdf;
mod personnel;
mod rapport;
mod resultats;

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/reports/dashboard", get(accueil::lire))
        .route("/api/v1/reports/exports", get(export::historique))
        .route("/api/v1/reports/{report}", get(export::lire))
        .route("/api/v1/reports/{report}/export", get(export::exporter))
}
