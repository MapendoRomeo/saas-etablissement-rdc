//! Parcours PostgreSQL du module Évaluations, avec le jeu scolaire du banc.
//!
//! `DATABASE_URL=postgres://saas@127.0.0.1:5544/m_assessment cargo test -p
//! module-assessment -- --include-ignored`

#[path = "api/commun.rs"]
mod commun;
#[path = "api/configuration.rs"]
mod configuration;
#[path = "api/evaluations.rs"]
mod evaluations;
#[path = "api/listes.rs"]
mod listes;
#[path = "api/publication.rs"]
mod publication;
#[path = "api/resultats.rs"]
mod resultats;
#[path = "api/saisie.rs"]
mod saisie;
#[path = "api/synchronisation.rs"]
mod synchronisation;
