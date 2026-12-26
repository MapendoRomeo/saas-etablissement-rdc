//! Socle commun du worker : chargement de configuration, accès PostgreSQL
//! et opérations d'exploitation (migrations, données de démonstration).

pub mod boucle;
pub mod compte_plateforme;
pub mod migrations;
pub mod seed;

use std::sync::Arc;

use anyhow::Context;
use socle::AppState;
use socle::garde_fous::GardeFous;
use socle::mail::TransportJournal;
use socle::metrics::Metrics;
use socle::state::{AuthConfig, ReadinessConfig};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tenant_db::TenantDb;
use uuid::Uuid;

/// Charge `.env` depuis le répertoire courant ou un parent (voir `.env.example`).
pub fn load_env() {
    let _ = dotenvy::dotenv();
}

/// Lit `DATABASE_URL` (rôle propriétaire : migrations, seed, opérations
/// d'exploitation) depuis l'environnement.
pub fn database_url() -> anyhow::Result<String> {
    std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini (copier .env.example vers .env)")
}

/// Lit `APP_DATABASE_URL` (rôle applicatif `app_rw`, sans BYPASSRLS) depuis
/// l'environnement.
pub fn app_database_url() -> anyhow::Result<String> {
    std::env::var("APP_DATABASE_URL").context(
        "APP_DATABASE_URL doit être défini (rôle applicatif app_rw sans BYPASSRLS — \
         voir .env.example et docs/runbooks/multi-tenant-rls.md)",
    )
}

/// Ouvre une connexion PostgreSQL à partir de `DATABASE_URL` (rôle admin/ops).
pub async fn connect() -> anyhow::Result<PgPool> {
    let url = database_url()?;
    PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .context(
            "connexion PostgreSQL impossible — vérifier DATABASE_URL et `docker compose up -d`",
        )
}

/// Ouvre une connexion PostgreSQL avec le rôle applicatif (`APP_DATABASE_URL`)
/// et vérifie qu'il ne peut pas contourner la RLS (US-04-01).
pub async fn connect_app() -> anyhow::Result<PgPool> {
    let url = app_database_url()?;
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .context(
            "connexion PostgreSQL impossible — vérifier APP_DATABASE_URL (rôle app_rw) \
             et `docker compose up -d`",
        )?;
    let attributes = tenant_db::verify_application_role(&pool).await.context(
        "le rôle PostgreSQL applicatif ne respecte pas le moindre privilège \
             (SUPERUSER, BYPASSRLS, CREATEROLE et CREATEDB interdits)",
    )?;
    tracing::info!(
        role = %attributes.role,
        "rôle PostgreSQL applicatif vérifié (sans BYPASSRLS)"
    );
    Ok(pool)
}

/// État applicatif du worker, pour rejouer une lecture avec les droits d'un
/// compte. Il ne sert aucune requête : le secret de session, tiré au hasard,
/// n'ouvre rien et disparaît avec le processus.
pub fn etat_applicatif(db: TenantDb) -> anyhow::Result<AppState> {
    let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    Ok(AppState {
        tenant_db: db,
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer: Arc::new(TransportJournal),
        auth: AuthConfig::nouveau(&secret)?,
        garde_fous: Arc::new(GardeFous::depuis_env(None)?),
    })
}
