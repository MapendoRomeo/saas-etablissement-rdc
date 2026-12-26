//! Documents et fichiers sécurisés (E-15, architecture § 9.6).
//!
//! Le contenu ne traverse jamais l'API : le client dépose et télécharge par URL
//! présignée courte. Un dépôt arrive sous `depot/`, seul emplacement ouvert au
//! client en écriture. Le worker ([`analyse`]) contrôle le contenu, le fait
//! analyser par l'antivirus, puis en écrit une copie sous `documents/`, seul
//! emplacement ouvert en lecture : un fichier déposé de nouveau après l'analyse
//! n'atteint aucun lecteur.

use std::sync::Arc;

use axum::routing::{get, post};
use axum::{Extension, Router};
use socle::AppState;

pub mod acces;
pub mod analyse;
pub mod antivirus;
pub mod conservation;
pub mod fichier;
pub mod gestion;
pub mod stockage;
pub mod televersement;

use antivirus::Analyseur;
use stockage::Stockage;

/// Dépendances externes du module ; chacune peut manquer.
#[derive(Clone, Default)]
pub struct Services {
    pub stockage: Option<Arc<Stockage>>,
    pub analyseur: Option<Arc<Analyseur>>,
}

impl Services {
    /// Lit `S3_*` et `CLAMAV_ADDR`. Une configuration absente ou invalide
    /// désactive le service concerné et le signale au démarrage.
    pub fn depuis_env() -> Self {
        Self {
            stockage: Stockage::depuis_env().map(Arc::new),
            analyseur: Analyseur::depuis_env().map(Arc::new),
        }
    }
}

/// Routes du module, assemblées par le binaire `api`.
pub fn routes() -> Router<AppState> {
    routes_avec(Services::depuis_env())
}

/// Variante dont les services externes sont fournis (tests).
pub fn routes_avec(services: Services) -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/documents",
            get(gestion::lister).post(televersement::demander),
        )
        .route("/api/v1/documents/settings", get(gestion::reglages))
        .route(
            "/api/v1/documents/{id}",
            get(gestion::lire).delete(gestion::supprimer),
        )
        .route(
            "/api/v1/documents/{id}/complete",
            post(televersement::finaliser),
        )
        .route("/api/v1/documents/{id}/scan", post(gestion::relancer))
        .route("/api/v1/documents/{id}/download", get(gestion::telecharger))
        .layer(Extension(services))
}
