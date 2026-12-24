//! Contrat de la synchronisation hors ligne (architecture § 10), partagé par
//! `module-sync` et les modules qui appliquent les mutations.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// Mutation saisie hors ligne. `client_mutation_id` identifie la saisie : son
/// rejeu renvoie le même résultat sans doublon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mutation {
    pub client_mutation_id: Uuid,
    #[serde(rename = "type")]
    pub type_mutation: String,
    /// Version serveur connue du client ; absente pour une première saisie.
    pub base_version: Option<i64>,
    /// Heure de saisie sur l'appareil, conservée à titre indicatif : l'ordre
    /// est celui de la réception par le serveur.
    pub recorded_at: DateTime<Utc>,
    pub payload: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatutMutation {
    /// Écrite.
    Applied,
    /// Déjà écrite à l'identique.
    Duplicate,
    /// Le serveur porte une autre valeur, renvoyée dans `server`.
    Conflict,
    /// Refusée (droits, période verrouillée, saisie invalide).
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultatMutation {
    pub client_mutation_id: Uuid,
    pub status: StatutMutation,
    pub version: Option<i64>,
    pub code: Option<String>,
    pub message: Option<String>,
    pub server: Option<Value>,
}
