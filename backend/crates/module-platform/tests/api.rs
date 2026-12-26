//! Tests d'intégration de la plateforme SaaS (E-05, US-05-03 à US-05-06, et son pilotage).
//!
//! Les clients sont des établissements distincts de celui des administrateurs
//! de la plateforme. Les tests partagent la base et `run-due` traite tous les
//! abonnements : chacun vérifie l'état de ses propres données, jamais un total.

mod abonnements;
mod commun;
mod comptes;
mod factures;
mod offres;
mod pilotage;
mod support;
