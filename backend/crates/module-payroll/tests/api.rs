//! Tests d'intégration de la paie : rubriques, absences et heures, avances,
//! cycles, fiches.
//! Exigent PostgreSQL (`DATABASE_URL`, rôle propriétaire). Les pourcentages
//! employés sont des nombres d'essai, pas des taux légaux.

#[path = "api/correctifs.rs"]
mod correctifs;
#[path = "api/cycles.rs"]
mod cycles;
#[path = "api/droits.rs"]
mod droits;
#[path = "api/fiches.rs"]
mod fiches;
#[path = "api/outils.rs"]
mod outils;
#[path = "api/rubriques.rs"]
mod rubriques;
#[path = "api/variables.rs"]
mod variables;
