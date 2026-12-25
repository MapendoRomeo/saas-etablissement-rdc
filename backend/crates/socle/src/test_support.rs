//! Verrou de provisionnement des tests d'intégration PostgreSQL.
//!
//! Migrations et `ALTER ROLE app_rw` lancés simultanément provoquent
//! `XX000 "tuple concurrently updated"` : le rôle est commun à toute la
//! grappe. Un verrou local sérialise les tests d'un même processus, un verrou
//! consultatif sur la base `postgres` sérialise les processus entre eux (les
//! suites des modules tournent en parallèle, chacune sur sa base).

use std::str::FromStr;

use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, PgConnection};
use tokio::sync::Mutex;

static VERROU_PROVISIONNEMENT: Mutex<()> = Mutex::const_new(());
const CLE_VERROU_GRAPPE: i64 = 7_203_685;

/// Garde du provisionnement ; tout est libéré au `drop`.
pub struct GardeProvisionnement {
    _local: tokio::sync::MutexGuard<'static, ()>,
    _grappe: Option<PgConnection>,
}

pub async fn verrouiller_provisionnement() -> GardeProvisionnement {
    let local = VERROU_PROVISIONNEMENT.lock().await;
    let mut grappe = None;
    if let Ok(url) = std::env::var("DATABASE_URL")
        && let Ok(options) = PgConnectOptions::from_str(&url)
        && let Ok(mut connexion) = options.database("postgres").connect().await
        && sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(CLE_VERROU_GRAPPE)
            .execute(&mut connexion)
            .await
            .is_ok()
    {
        grappe = Some(connexion);
    }
    GardeProvisionnement {
        _local: local,
        _grappe: grappe,
    }
}

/// Relit `lecture` jusqu'à ce qu'elle rende une valeur, cinq secondes au plus :
/// les messages de compte partent après la réponse, et leur trace au journal
/// après eux.
pub async fn attendre<T>(mut lecture: impl AsyncFnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(valeur) = lecture().await {
            return valeur;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("toujours rien au bout de cinq secondes");
}

/// Attend qu'une requête contenant `extrait` soit arrêtée par le verrou d'une
/// autre transaction : le moment exact où deux gestes se croisent.
#[cfg(test)]
pub async fn attendre_un_verrou(admin: &sqlx::PgPool, extrait: &str) {
    attendre(async || {
        sqlx::query_scalar::<_, bool>(
            "SELECT true FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'
               AND position($1 IN query) > 0
             LIMIT 1",
        )
        .bind(extrait)
        .fetch_optional(admin)
        .await
        .expect("activité de la base")
    })
    .await;
}
