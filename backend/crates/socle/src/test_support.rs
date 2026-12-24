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
