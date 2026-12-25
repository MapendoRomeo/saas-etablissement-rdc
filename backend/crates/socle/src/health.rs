//! Sondes de santé et dépendances (EN-01-04, architecture § 14.4).
//!
//! `/health/live` vérifie que le processus répond. `/health/ready` vérifie
//! PostgreSQL, l'état des migrations SQLx, Redis et la joignabilité du
//! stockage objet. Les réponses ne contiennent aucun secret ni détail de
//! configuration ; les identifiants de corrélation sont inclus pour relier un
//! échec à sa trace.

use std::time::Duration;

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::net::TcpStream;

use crate::observability::RequestContext;
use crate::state::AppState;

const DEPENDENCY_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Pending,
    Error,
    NotConfigured,
}

impl CheckStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Pending => "pending",
            Self::Error => "error",
            Self::NotConfigured => "not_configured",
        }
    }

    fn is_failure(self) -> bool {
        matches!(self, Self::Pending | Self::Error)
    }
}

/// Sonde de vie : le processus HTTP répond.
pub async fn live() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

/// Sonde technique S1 conservée pour compatibilité locale.
pub async fn live_with_db(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    match check_database(state.pool()).await {
        CheckStatus::Ok => (
            StatusCode::OK,
            Json(json!({ "status": "ok", "database": "ok" })),
        ),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "status": "error", "database": "unavailable" })),
        ),
    }
}

/// Sonde de readiness : dépendances et migrations à jour.
pub async fn ready(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
) -> (StatusCode, Json<Value>) {
    let database = check_database(state.pool()).await;
    let migrations = check_migrations(state.pool()).await;

    let redis = match &state.readiness.redis_url {
        Some(url) => check_redis(url).await,
        None => CheckStatus::NotConfigured,
    };
    let storage = match &state.readiness.s3_endpoint {
        Some(endpoint) => check_storage(endpoint).await,
        None => CheckStatus::NotConfigured,
    };

    if database.is_failure() {
        log_failed_check(&context, "database");
    }
    if migrations.is_failure() {
        log_failed_check(&context, "migrations");
    }
    if redis.is_failure() {
        log_failed_check(&context, "redis");
    }
    if storage.is_failure() {
        log_failed_check(&context, "storage");
    }

    readiness_response(database, migrations, redis, storage, &context)
}

fn log_failed_check(context: &RequestContext, check: &str) {
    tracing::error!(
        request_id = %context.request_id,
        trace_id = %context.trace_id,
        check,
        "readiness_check_failed"
    );
}

fn readiness_response(
    database: CheckStatus,
    migrations: CheckStatus,
    redis: CheckStatus,
    storage: CheckStatus,
    context: &RequestContext,
) -> (StatusCode, Json<Value>) {
    let ready = !database.is_failure()
        && !migrations.is_failure()
        && !redis.is_failure()
        && !storage.is_failure();

    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let body = json!({
        "status": if ready { "ok" } else { "unavailable" },
        "checks": {
            "database": database.as_str(),
            "migrations": migrations.as_str(),
            "redis": redis.as_str(),
            "storage": storage.as_str(),
        },
        "request_id": context.request_id,
        "trace_id": context.trace_id,
    });
    (status, Json(body))
}

async fn check_database(pool: &PgPool) -> CheckStatus {
    let query = sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool);
    match tokio::time::timeout(DEPENDENCY_TIMEOUT, query).await {
        Ok(Ok(_)) => CheckStatus::Ok,
        _ => CheckStatus::Error,
    }
}

async fn check_migrations(pool: &PgPool) -> CheckStatus {
    let migrator = sqlx::migrate!("../../migrations");
    let expected = migrator.migrations.len() as i64;
    if expected == 0 {
        return CheckStatus::Pending;
    }
    let query =
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM _sqlx_migrations WHERE success = true")
            .fetch_one(pool);
    match tokio::time::timeout(DEPENDENCY_TIMEOUT, query).await {
        Ok(Ok(applied)) if applied >= expected => CheckStatus::Ok,
        Ok(Ok(_)) => CheckStatus::Pending,
        _ => CheckStatus::Error,
    }
}

/// Extrait `hôte:port` d'une URL de type `schéma://[user:pass@]hôte[:port][/chemin]`.
fn parse_endpoint(url: &str, default_port: u16) -> Option<String> {
    let rest = url
        .trim()
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(url.trim());
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    if host_port.is_empty() {
        return None;
    }
    if host_port.starts_with('[') {
        // IPv6 littéral : [::1]:6379
        let closing = host_port.find(']')?;
        let host = &host_port[..=closing];
        let remainder = &host_port[closing + 1..];
        if let Some(port) = remainder.strip_prefix(':') {
            return (!port.is_empty()).then(|| format!("{host}:{port}"));
        }
        return Some(format!("{host}:{default_port}"));
    }
    if host_port.contains(':') {
        Some(host_port.to_string())
    } else {
        Some(format!("{host_port}:{default_port}"))
    }
}

fn parse_storage_endpoint(endpoint: &str) -> Option<String> {
    let default_port = if endpoint.trim().starts_with("https://") {
        443
    } else {
        80
    };
    parse_endpoint(endpoint, default_port)
}

async fn check_redis(url: &str) -> CheckStatus {
    match tokio::time::timeout(DEPENDENCY_TIMEOUT, tenant_db::verifier_redis(url)).await {
        Ok(Ok(())) => CheckStatus::Ok,
        _ => CheckStatus::Error,
    }
}

async fn check_storage(endpoint: &str) -> CheckStatus {
    let Some(address) = parse_storage_endpoint(endpoint) else {
        return CheckStatus::Error;
    };
    match tokio::time::timeout(DEPENDENCY_TIMEOUT, TcpStream::connect(&address)).await {
        Ok(Ok(_)) => CheckStatus::Ok,
        _ => CheckStatus::Error,
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    fn context() -> RequestContext {
        RequestContext {
            request_id: "req_test".to_string(),
            trace_id: "4bf92f3577b34da6a3ce929d0e0e4736".to_string(),
            ip: None,
            appareil: None,
        }
    }

    #[test]
    fn les_urls_redis_et_stockage_sont_analysees() {
        assert_eq!(
            parse_endpoint("redis://localhost:6379/0", 6379).as_deref(),
            Some("localhost:6379")
        );
        assert_eq!(
            parse_endpoint("redis://:secret@redis.local", 6379).as_deref(),
            Some("redis.local:6379")
        );
        assert_eq!(
            parse_endpoint("redis://[::1]:6380", 6379).as_deref(),
            Some("[::1]:6380")
        );
        assert_eq!(
            parse_storage_endpoint("http://localhost:9000/bucket").as_deref(),
            Some("localhost:9000")
        );
        assert_eq!(
            parse_storage_endpoint("https://s3.af-south-1.amazonaws.com").as_deref(),
            Some("s3.af-south-1.amazonaws.com:443")
        );
        assert!(parse_endpoint("", 6379).is_none());
    }

    #[test]
    fn la_readiness_exige_les_dependances_configurees() {
        let ctx = context();
        let (status, body) = readiness_response(
            CheckStatus::Ok,
            CheckStatus::Ok,
            CheckStatus::Ok,
            CheckStatus::Ok,
            &ctx,
        );
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["status"], "ok");
        assert_eq!(body["checks"]["database"], "ok");
        assert_eq!(body["request_id"], "req_test");
        assert_eq!(body["trace_id"], "4bf92f3577b34da6a3ce929d0e0e4736");

        let (status, body) = readiness_response(
            CheckStatus::Ok,
            CheckStatus::Pending,
            CheckStatus::Ok,
            CheckStatus::Ok,
            &ctx,
        );
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["status"], "unavailable");
        assert_eq!(body["checks"]["migrations"], "pending");

        let (status, body) = readiness_response(
            CheckStatus::Ok,
            CheckStatus::Ok,
            CheckStatus::Error,
            CheckStatus::NotConfigured,
            &ctx,
        );
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["checks"]["redis"], "error");
        assert_eq!(body["checks"]["storage"], "not_configured");

        let (status, body) = readiness_response(
            CheckStatus::Ok,
            CheckStatus::Ok,
            CheckStatus::NotConfigured,
            CheckStatus::NotConfigured,
            &ctx,
        );
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["checks"]["redis"], "not_configured");
    }

    #[tokio::test]
    async fn la_verification_redis_attend_pong() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("adresse locale");
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buffer = [0u8; 64];
            let _ = socket.read(&mut buffer).await;
            let _ = socket.write_all(b"+PONG\r\n").await;
        });
        assert_eq!(
            check_redis(&format!("redis://{address}")).await,
            CheckStatus::Ok
        );
        server.await.expect("serveur de test");
    }

    #[tokio::test]
    async fn la_verification_redis_s_authentifie_comme_l_api() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("adresse locale");
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buffer = [0u8; 128];
            let lus = socket.read(&mut buffer).await.expect("commande");
            let premiere = String::from_utf8_lossy(&buffer[..lus]).into_owned();
            if premiere.contains("AUTH") && premiere.contains("mot-de-passe-de-test") {
                let _ = socket.write_all(b"+OK\r\n").await;
                let _ = socket.read(&mut buffer).await;
                let _ = socket.write_all(b"+PONG\r\n").await;
            } else {
                let _ = socket.write_all(b"-NOAUTH requis\r\n").await;
            }
        });
        assert_eq!(
            check_redis(&format!("redis://:mot-de-passe-de-test@{address}")).await,
            CheckStatus::Ok
        );
        server.await.expect("serveur de test");
    }

    #[tokio::test]
    async fn la_verification_stockage_detecte_un_port_ouvert() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("adresse locale");
        let server = tokio::spawn(async move {
            let _ = listener.accept().await;
        });
        assert_eq!(
            check_storage(&format!("http://{address}")).await,
            CheckStatus::Ok
        );
        server.await.expect("serveur de test");
    }

    #[test]
    fn une_url_invalide_echoue_sans_paniquer() {
        assert_eq!(parse_storage_endpoint(":::,"), parse_endpoint(":::,", 443));
    }

    #[tokio::test]
    #[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
    async fn la_readiness_est_verte_avec_postgres_et_migrations() {
        let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL requis");
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&database_url)
            .await
            .expect("connexion PostgreSQL");
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("migrations");
        let state = AppState {
            tenant_db: tenant_db::TenantDb::new(pool),
            readiness: Default::default(),
            metrics: Default::default(),
            mailer: std::sync::Arc::new(crate::mail::TransportJournal),
            auth: crate::state::AuthConfig::pour_tests(),
            garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
        };
        let (status, body) = ready(State(state), Extension(context())).await;
        assert_eq!(status, StatusCode::OK, "corps : {body:?}");
        assert_eq!(body["checks"]["database"], "ok");
        assert_eq!(body["checks"]["migrations"], "ok");
    }
}
