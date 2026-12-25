//! Tableaux de bord, rapports et exports (E-17).
//!
//! Le module lit les tables des autres domaines et n'écrit que `export_jobs`.
//! Les fichiers préparés en arrière-plan sont rangés dans le stockage des
//! documents.
//! Les mêmes définitions servent au tableau de bord, aux rapports et aux
//! exports : un indicateur ne peut pas contredire le rapport qui le détaille.

use std::sync::Arc;

use arriere_plan::Fichiers;
use axum::routing::{get, post};
use axum::{Extension, Router};
use module_document::stockage::Stockage;
use socle::AppState;

mod accueil;
pub mod arriere_plan;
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
    routes_avec(Stockage::depuis_env().map(Arc::new))
}

/// Variante dont le stockage est fourni (tests).
pub fn routes_avec(fichiers: Fichiers) -> Router<AppState> {
    Router::new()
        .route("/api/v1/reports/dashboard", get(accueil::lire))
        .route("/api/v1/reports/exports", get(arriere_plan::lister))
        .route(
            "/api/v1/reports/exports/{id}/download",
            get(arriere_plan::telecharger),
        )
        .route("/api/v1/reports/{report}", get(export::lire))
        .route("/api/v1/reports/{report}/export", get(export::exporter))
        .route(
            "/api/v1/reports/{report}/exports",
            post(arriere_plan::demander),
        )
        .layer(Extension(fichiers))
}
