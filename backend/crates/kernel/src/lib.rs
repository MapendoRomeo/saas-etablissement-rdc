//! Noyau partagé du monolithe modulaire.
//!
//! Contient uniquement des types techniques et value objects stables,
//! sans règle métier propre à un module (architecture § 5.2).

pub mod argent;
pub mod ids;
pub mod jpeg;
pub mod texte;

pub use argent::{Devise, Taux};
pub use ids::{TenantId, UserId};
