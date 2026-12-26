//! Création idempotente du tenant de démonstration et de son compte
//! administrateur (EN-01-01).
//!
//! Aucun mot de passe n'est codé en dur : s'il n'est pas fourni via
//! `DEMO_ADMIN_PASSWORD`, un mot de passe aléatoire est généré et écrit une
//! seule fois dans un fichier local ignoré par Git (jamais dans les journaux).

use anyhow::Context;
use argon2::{Argon2, PasswordHasher};
use kernel::{TenantId, UserId};
use sqlx::PgPool;
use tenant_db::TenantDb;
use uuid::Uuid;

/// Code unique du tenant de démonstration.
pub const DEMO_TENANT_CODE: &str = "demo";
/// Nom affiché du tenant de démonstration.
pub const DEMO_TENANT_NAME: &str = "École de démonstration";
/// E-mail du compte administrateur de démonstration.
pub const DEMO_ADMIN_EMAIL: &str = "admin@demo.rdc";

/// Résultat du seed de démonstration.
#[derive(Debug)]
pub struct DemoSeed {
    /// `true` si au moins une ressource a été créée.
    pub created: bool,
    pub tenant_id: TenantId,
    pub user_id: UserId,
    /// Mot de passe en clair, uniquement lorsque le compte vient d'être créé.
    pub password: Option<String>,
}

/// Crée le tenant de démonstration, le compte administrateur et son
/// appartenance si nécessaire. Rejouable sans effet si tout existe déjà.
pub async fn seed_demo(
    pool: &PgPool,
    requested_password: Option<String>,
) -> anyhow::Result<DemoSeed> {
    let mut tx = pool
        .begin()
        .await
        .context("ouverture de la transaction impossible")?;

    let mut created = false;

    let existing_tenant = sqlx::query_scalar::<_, Uuid>("SELECT id FROM tenants WHERE code = $1")
        .bind(DEMO_TENANT_CODE)
        .fetch_optional(&mut *tx)
        .await
        .context("lecture du tenant de démonstration impossible")?;

    let tenant_id = match existing_tenant {
        Some(id) => TenantId::from_uuid(id),
        None => {
            let id = TenantId::new();
            sqlx::query(
                "INSERT INTO tenants (id, code, name, status, base_currency, timezone, activated_at)
                 VALUES ($1, $2, $3, 'active', 'USD', 'Africa/Kinshasa', now())",
            )
            .bind(id.as_uuid())
            .bind(DEMO_TENANT_CODE)
            .bind(DEMO_TENANT_NAME)
            .execute(&mut *tx)
            .await
            .context("création du tenant de démonstration impossible")?;
            created = true;
            id
        }
    };

    let existing_user =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM users WHERE lower(email) = lower($1)")
            .bind(DEMO_ADMIN_EMAIL)
            .fetch_optional(&mut *tx)
            .await
            .context("lecture du compte de démonstration impossible")?;

    let (user_id, password) = match existing_user {
        Some(id) => (UserId::from_uuid(id), None),
        None => {
            let password = requested_password
                .filter(|p| !p.is_empty())
                .unwrap_or_else(generate_password);
            let password_hash = hash_password(&password)?;
            let id = UserId::new();
            sqlx::query(
                "INSERT INTO users (id, email, password_hash, email_verified_at, status)
                 VALUES ($1, $2, $3, now(), 'active')",
            )
            .bind(id.as_uuid())
            .bind(DEMO_ADMIN_EMAIL)
            .bind(password_hash)
            .execute(&mut *tx)
            .await
            .context("création du compte de démonstration impossible")?;
            created = true;
            (id, Some(password))
        }
    };

    tx.commit()
        .await
        .context("validation de la transaction impossible")?;

    // L'appartenance est une table métier protégée par RLS (US-04-01) : sa
    // lecture et son écriture passent par le wrapper `TenantDb`, qui positionne
    // le contexte tenant localement à la transaction — jamais au niveau session.
    let tenant_db = TenantDb::new(pool.clone());
    let mut ctx = tenant_db
        .begin(tenant_id, Some(user_id))
        .await
        .context("ouverture du contexte tenant impossible")?;
    let result = sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', true, now())
         ON CONFLICT (tenant_id, user_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id.as_uuid())
    .bind(user_id.as_uuid())
    .execute(&mut *ctx)
    .await
    .context("création de l'appartenance de démonstration impossible")?;
    ctx.commit()
        .await
        .context("validation de la transaction impossible")?;

    if result.rows_affected() > 0 {
        created = true;
    }

    Ok(DemoSeed {
        created,
        tenant_id,
        user_id,
        password,
    })
}

pub(crate) fn hash_password(password: &str) -> anyhow::Result<String> {
    // Argon2id avec sel aléatoire généré par la bibliothèque (getrandom).
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|err| anyhow::anyhow!("hachage Argon2id impossible : {err}"))?;
    Ok(hash.to_string())
}

/// Mot de passe aléatoire de 32 caractères hexadécimaux (UUIDv4 sans tirets).
fn generate_password() -> String {
    Uuid::new_v4().simple().to_string()
}
