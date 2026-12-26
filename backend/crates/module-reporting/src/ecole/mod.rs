//! Les données d'une école lui appartiennent (FR-SAAS-005, FR-SBS-006, BR-TEN-05,
//! BR-SBS-05, NFR-020) : son propriétaire en reçoit une copie complète, que l'école soit
//! ouverte, suspendue ou archivée.
//!
//! - [`demandes`] : demander, suivre et télécharger, depuis l'école, depuis une école
//!   fermée ([`socle::sortie`]) ou, pour la plateforme, lancer sans jamais recevoir ;
//! - [`preparation`] : le travail du worker ;
//! - [`inventaire`] : ce qui sort, ce qui ne sort pas et pourquoi ;
//! - [`requete`] : la lecture de chaque tableau.

pub mod demandes;
pub mod inventaire;
mod preparation;
pub mod requete;

pub use preparation::{Bornes, abandonner, effacer_echues, traiter, traiter_avec};

/// Publié avec la demande puis à chaque étape, traité par le worker.
pub const EVENEMENT_COPIE: &str = "school.data_export_requested";

const CONSERVATION_JOURS: i32 = 7;
const LIEN_ECOLE_OUVERTE: &str = "/configuration/donnees";
const LIEN_ECOLE_FERMEE: &str = "/donnees-ecole";

/// Raison d'un échec, en clair ; le détail technique reste dans les journaux.
fn raison(code: &str) -> &'static str {
    match code {
        "EXPORT_FAILED" => {
            "La copie n'a pas pu être préparée après plusieurs essais. Demandez-la de nouveau ; si \
             cela se répète, écrivez à la plateforme."
        }
        _ => "La copie n'est plus disponible.",
    }
}
