//! Racine de composition HTTP (Axum) du monolithe modulaire : configuration
//! par variables d'environnement, connexion PostgreSQL au rôle applicatif,
//! assemblage du socle et des modules métier.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use socle::garde_fous;
use socle::mail::ENVOIS;
use socle::metrics::{Metrics, TransportCompte};
use socle::state::{AppState, AuthConfig, ReadinessConfig};
use sqlx::postgres::PgPoolOptions;
use tenant_db::TenantDb;
use tracing_subscriber::EnvFilter;

/// Connexions simultanées par défaut ; `API_DB_MAX_CONNECTIONS` l'ajuste.
const CONNEXIONS_PAR_DEFAUT: u32 = 20;

/// Attente des messages en cours d'envoi à l'arrêt ; un orchestrateur interrompt
/// de force après trente secondes.
const DELAI_ENVOIS: Duration = Duration::from_secs(20);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Charge `.env` depuis le répertoire courant ou un parent (voir `.env.example`).
    let _ = dotenvy::dotenv();

    // Logs structurés JSON (architecture § 14.1) : aucun en-tête, corps ou
    // secret n'est journalisé par le middleware d'observabilité.
    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_current_span(false)
        .with_span_list(false)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // L'API se connecte exclusivement avec le rôle applicatif `app_rw`
    // (APP_DATABASE_URL), sans SUPERUSER ni BYPASSRLS (US-04-01) : le rôle
    // propriétaire (DATABASE_URL) reste réservé aux migrations et opérations.
    let app_database_url = std::env::var("APP_DATABASE_URL").context(
        "APP_DATABASE_URL doit être défini (rôle applicatif app_rw sans BYPASSRLS — \
         voir .env.example et docs/runbooks/multi-tenant-rls.md)",
    )?;

    let bind_addr: SocketAddr = std::env::var("API_BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8081".to_string())
        .parse()
        .context("API_BIND_ADDR n'est pas une adresse valide (ex. 127.0.0.1:8081)")?;

    let pool = PgPoolOptions::new()
        .max_connections(connexions_max()?)
        .connect(&app_database_url)
        .await
        .context(
            "connexion PostgreSQL impossible — vérifier APP_DATABASE_URL (rôle app_rw) \
             et `docker compose up -d`",
        )?;

    let role = tenant_db::verify_application_role(&pool).await.context(
        "le rôle PostgreSQL applicatif ne respecte pas le moindre privilège \
             (SUPERUSER, BYPASSRLS, CREATEROLE et CREATEDB interdits)",
    )?;
    tracing::info!(role = %role.role, "rôle PostgreSQL applicatif vérifié (sans BYPASSRLS)");

    let redis_url = non_empty_env("REDIS_URL");
    let garde_fous = Arc::new(garde_fous::GardeFous::depuis_env(redis_url.as_deref())?);

    let metrics = Arc::new(Metrics::default());
    let messagerie = module_notification::smtp::transport_depuis_env()
        .context("configuration SMTP invalide (voir .env.example)")?;
    let state = AppState {
        tenant_db: TenantDb::new(pool),
        readiness: ReadinessConfig {
            redis_url,
            s3_endpoint: non_empty_env("S3_ENDPOINT"),
        },
        metrics: metrics.clone(),
        mailer: Arc::new(TransportCompte::nouveau(messagerie, metrics)),
        auth: AuthConfig::depuis_env()?,
        garde_fous,
    };

    let app = api::application(state);

    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("écoute impossible sur {bind_addr}"))?;

    tracing::info!(%bind_addr, "API démarrée");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("erreur du serveur HTTP")?;

    if !ENVOIS.terminer(DELAI_ENVOIS).await {
        tracing::warn!("arrêt de l'API avant la fin des envois en cours");
        // Un envoi encore bloqué retiendrait la fin du processus.
        std::process::exit(0);
    }
    Ok(())
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn connexions_max() -> anyhow::Result<u32> {
    match non_empty_env("API_DB_MAX_CONNECTIONS") {
        None => Ok(CONNEXIONS_PAR_DEFAUT),
        Some(valeur) => valeur
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=200).contains(n))
            .context("API_DB_MAX_CONNECTIONS doit être un entier entre 1 et 200"),
    }
}

async fn shutdown_signal() {
    signal_d_arret().await;
    tracing::info!("arrêt de l'API demandé");
}

/// Interruption au clavier, ou `SIGTERM` d'un orchestrateur.
async fn signal_d_arret() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminaison) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminaison.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
