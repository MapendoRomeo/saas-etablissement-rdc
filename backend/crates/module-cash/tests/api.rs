//! Tests d'intégration de la caisse : modes, sessions, encaissements, reçus,
//! remboursements, crédits et dépenses. Exigent PostgreSQL (`DATABASE_URL`,
//! rôle propriétaire).

#[path = "api/avoirs.rs"]
mod avoirs;
#[path = "api/caisse.rs"]
mod caisse;
#[path = "api/caissiers.rs"]
mod caissiers;
#[path = "api/commun.rs"]
mod commun;
#[path = "api/concurrence.rs"]
mod concurrence;
#[path = "api/configuration.rs"]
mod configuration;
#[path = "api/credits.rs"]
mod credits;
#[path = "api/depenses.rs"]
mod depenses;
#[path = "api/droits.rs"]
mod droits;
#[path = "api/paiements.rs"]
mod paiements;
#[path = "api/payeurs.rs"]
mod payeurs;
#[path = "api/recus.rs"]
mod recus;
#[path = "api/remboursements.rs"]
mod remboursements;
