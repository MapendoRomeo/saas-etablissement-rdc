//! Tests d'intégration de la paie : rubriques, absences et heures, avances,
//! cycles, versements, devises, clôture, annulations, fiches, historique.
//! Exigent PostgreSQL (`DATABASE_URL`, rôle propriétaire). Les pourcentages
//! employés sont des nombres d'essai, pas des taux légaux.

#[path = "api/annulation.rs"]
mod annulation;
#[path = "api/cloture.rs"]
mod cloture;
#[path = "api/correctifs.rs"]
mod correctifs;
#[path = "api/cycles.rs"]
mod cycles;
#[path = "api/devises.rs"]
mod devises;
#[path = "api/droits.rs"]
mod droits;
#[path = "api/exceptionnels.rs"]
mod exceptionnels;
#[path = "api/fiches.rs"]
mod fiches;
#[path = "api/historique.rs"]
mod historique;
#[path = "api/outils.rs"]
mod outils;
#[path = "api/petite_ecole.rs"]
mod petite_ecole;
#[path = "api/pieces.rs"]
mod pieces;
#[path = "api/rubriques.rs"]
mod rubriques;
#[path = "api/variables.rs"]
mod variables;
#[path = "api/versements.rs"]
mod versements;
