//! Tableaux de bord, rapports et exports (E-17).
//!
//! Le module lit les tables des autres domaines et n'écrit que `export_jobs`, ainsi que
//! `school_exports` et ses fichiers pour la copie complète d'une école ([`ecole`]).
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
mod change;
mod contexte;
mod csv;
pub mod ecole;
mod ecritures;
mod effectifs;
mod excel;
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
        .route(
            "/api/v1/school/data-exports",
            get(ecole::demandes::lister).post(ecole::demandes::demander),
        )
        .route(
            "/api/v1/school/data-exports/{id}/files/{sequence}/download",
            get(ecole::demandes::telecharger),
        )
        .route(
            "/api/v1/closed-schools",
            get(ecole::demandes::ecoles_fermees),
        )
        .route(
            "/api/v1/closed-schools/{tenant_id}/data-exports",
            get(ecole::demandes::lister_fermee).post(ecole::demandes::demander_fermee),
        )
        .route(
            "/api/v1/closed-schools/{tenant_id}/data-exports/{id}/files/{sequence}/download",
            get(ecole::demandes::telecharger_fermee),
        )
        .route(
            "/api/v1/platform/tenants/{tenant_id}/data-exports",
            get(ecole::demandes::suivre_plateforme).post(ecole::demandes::lancer_plateforme),
        )
        .layer(Extension(fichiers))
}
