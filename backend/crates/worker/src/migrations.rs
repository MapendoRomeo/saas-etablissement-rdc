//! Application des migrations de `backend/migrations/` (architecture § 8.4).

use anyhow::Context;
use sqlx::PgPool;
use sqlx::migrate::Migrator;

/// Empreintes de la migration 2 avant sa réédition du 25 décembre 2026 : une ligne
/// y exigeait un superutilisateur, que la base managée d'Amazon n'accorde pas. La
/// seconde est celle d'une copie Windows d'avant `.gitattributes`.
const MIGRATION_2_D_ORIGINE: [&str; 2] = [
    "3969ffdd5c247267b8d83d9fa4ce4db4aaa2fd1970e8b536464bfe865ac61b2e98c9750ddba7350e99b667dff54ea7a9",
    "7b3c777b3581461dbe471454d3b4d3bea6173277b713d269c1048a486707023f2ed76034974c3ee3f4420b0b9876ff79",
];

/// Applique les migrations qui manquent, avec le compte propriétaire des tables.
pub async fn appliquer(pool: &PgPool) -> anyhow::Result<()> {
    let migrations = sqlx::migrate!("../../migrations");
    accepter_la_reedition(pool, &migrations).await?;
    migrations
        .run(pool)
        .await
        .context("échec de l'application des migrations")
}

/// Une base qui a déjà la première version de la migration 2 en a le résultat :
/// seule son empreinte change. SQLx refuse toujours toute autre différence.
async fn accepter_la_reedition(pool: &PgPool, migrations: &Migrator) -> anyhow::Result<()> {
    let deja_migree: bool =
        sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
            .fetch_one(pool)
            .await
            .context("lecture des migrations appliquées impossible")?;
    if !deja_migree {
        return Ok(());
    }
    let reeditee = migrations
        .iter()
        .find(|migration| migration.version == 2)
        .context("migration 2 absente du programme")?;
    sqlx::query(
        "UPDATE _sqlx_migrations SET checksum = $1
          WHERE version = 2 AND encode(checksum, 'hex') = ANY($2)",
    )
    .bind(reeditee.checksum.as_ref())
    .bind(MIGRATION_2_D_ORIGINE.as_slice())
    .execute(pool)
    .await
    .context("mise à jour de l'empreinte de la migration 2 impossible")?;
    Ok(())
}
