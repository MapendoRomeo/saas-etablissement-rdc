//! File d'événements `outbox_events` (architecture § 5.5) : réclamation par lot
//! avec `FOR UPDATE SKIP LOCKED`, reprise à délai croissant et abandon après
//! [`TENTATIVES_MAX`] essais. L'accès passe par les fonctions `SECURITY
//! DEFINER` des migrations 0020 et 0042 : `app_rw` ne lit pas la table.

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// Seuil d'abandon porté par `outbox_terminer`.
pub const TENTATIVES_MAX: i32 = 8;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Evenement {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub event_type: String,
    pub payload: Value,
    /// Tentative en cours, celle-ci comprise.
    pub attempts: i32,
}

impl Evenement {
    /// Aucune reprise ne suivra un échec de cette tentative.
    pub fn derniere_tentative(&self) -> bool {
        self.attempts >= TENTATIVES_MAX
    }

    /// Identifiant porté par `payload[cle]`.
    pub fn identifiant(&self, cle: &str) -> Option<Uuid> {
        self.payload.get(cle)?.as_str()?.parse().ok()
    }
}

/// Issue d'un traitement qui n'a pas échoué.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    Termine,
    /// Dépendance absente : à représenter plus tard, sans compter un échec.
    Reporte {
        delai_secondes: i32,
        motif: String,
    },
}

pub async fn reclamer(pool: &PgPool, limite: i32) -> Result<Vec<Evenement>, sqlx::Error> {
    sqlx::query_as("SELECT id, tenant_id, event_type, payload, attempts FROM outbox_reclamer($1)")
        .bind(limite)
        .fetch_all(pool)
        .await
}

/// Clôt l'événement ; une erreur le remet en attente, ou l'abandonne si
/// c'était la dernière tentative.
pub async fn terminer(pool: &PgPool, id: Uuid, erreur: Option<&str>) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT outbox_terminer($1, $2)")
        .bind(id)
        .bind(erreur)
        .execute(pool)
        .await
        .map(|_| ())
}

pub async fn reporter(
    pool: &PgPool,
    id: Uuid,
    delai_secondes: i32,
    motif: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT outbox_reporter($1, $2, $3)")
        .bind(id)
        .bind(delai_secondes)
        .bind(motif)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Supprime par lots les événements traités depuis plus de `jours`.
pub async fn purger(pool: &PgPool, jours: i32) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT outbox_purger($1)")
        .bind(jours)
        .fetch_one(pool)
        .await
}
