//! Racine de composition HTTP (Axum) du monolithe modulaire.
//!
//! Sprint S1 : serveur minimal, configuration par variables d'environnement,
//! connexion PostgreSQL, observabilité transversale (`request_id`, `trace_id`,
//! logs JSON, métriques Prometheus, `/health/ready`). Les endpoints métier et
//! les modules sont livrés par les stories suivantes.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Context;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Router, middleware};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

mod attributions_roles;
mod audit;
mod audit_matrice;
mod auth;
mod email_verification;
mod etablissement;
mod garde_fous;
mod health;
mod iam;
mod journal_audit;
mod mail;
mod metrics;
mod mfa;
mod observability;
mod password_reset;
mod plateforme;
mod roles;
mod roles_personnalises;
mod session;
mod state;
mod utilisateurs;
mod version;

#[cfg(test)]
mod attributions_roles_tests;
#[cfg(test)]
mod audit_tests;
#[cfg(test)]
mod auth_refresh_tests;
#[cfg(test)]
mod auth_session_tests;
#[cfg(test)]
mod auth_sessions_tests;
#[cfg(test)]
mod auth_tests;
#[cfg(test)]
mod email_verification_tests;
#[cfg(test)]
mod garde_fous_tests;
#[cfg(test)]
mod iam_tests;
#[cfg(test)]
mod isolation_tests;
#[cfg(test)]
mod mfa_tests;
#[cfg(test)]
mod password_reset_tests;
#[cfg(test)]
mod plateforme_tests;
#[cfg(test)]
mod roles_personnalises_tests;
#[cfg(test)]
mod roles_tests;
#[cfg(test)]
mod session_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod utilisateurs_tests;

use metrics::Metrics;
use state::{AppState, AuthConfig, ReadinessConfig};
use tenant_db::TenantDb;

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
        .max_connections(5)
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

    let state = AppState {
        tenant_db: TenantDb::new(pool),
        readiness: ReadinessConfig {
            redis_url,
            s3_endpoint: non_empty_env("S3_ENDPOINT"),
        },
        metrics: Arc::new(Metrics::default()),
        mailer: mail::transport_depuis_env(),
        auth: AuthConfig::depuis_env()?,
        garde_fous,
    };

    let app = build_app(state);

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

    Ok(())
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn build_app(state: AppState) -> Router {
    let taille_max_corps = state.garde_fous.config.taille_max_corps;
    // Couches appliquées de l'intérieur vers l'extérieur :
    // 1. taille maximale de corps (`413`),
    // 2. garde-fous (débit `429`, délai `504`, en-têtes de sécurité),
    // 3. observabilité (`request_id`/`trace_id`, métriques, journal JSON),
    //    toujours la plus externe pour corréler y compris les refus.
    routes()
        .layer(DefaultBodyLimit::max(taille_max_corps))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            garde_fous::middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            observability::observe,
        ))
        .with_state(state)
}

fn routes() -> Router<AppState> {
    Router::new()
        .route("/health/live", get(health::live))
        .route("/health/live/db", get(health::live_with_db))
        .route("/health/ready", get(health::ready))
        .route("/version", get(version::endpoint))
        .route("/api/v1/auth/login", post(auth::connecter))
        .route(
            "/api/v1/auth/select-tenant",
            post(session::selectionner_etablissement),
        )
        .route(
            "/api/v1/auth/switch-tenant",
            post(session::basculer_etablissement),
        )
        .route("/api/v1/auth/session", get(session::session_courante))
        .route("/api/v1/auth/sessions", get(session::lister_sessions))
        .route(
            "/api/v1/auth/sessions/revoke-others",
            post(session::revoquer_autres_sessions),
        )
        .route(
            "/api/v1/auth/sessions/{session_id}",
            delete(session::revoquer_session_utilisateur),
        )
        .route("/api/v1/auth/refresh", post(session::rafraichir_session))
        .route("/api/v1/auth/logout", post(session::deconnexion))
        .route(
            "/api/v1/auth/verify-email",
            post(email_verification::verifier),
        )
        .route(
            "/api/v1/auth/resend-verification",
            post(email_verification::renvoyer),
        )
        .route(
            "/api/v1/auth/request-password-reset",
            post(password_reset::demander_reinitialisation),
        )
        .route(
            "/api/v1/auth/reset-password",
            post(password_reset::reinitialiser),
        )
        .route("/api/v1/auth/mfa", get(mfa::etat_mfa))
        .route("/api/v1/auth/mfa/enroll", post(mfa::demarrer_enrolement))
        .route("/api/v1/auth/mfa/confirm", post(mfa::confirmer_enrolement))
        .route("/api/v1/auth/mfa/verify", post(mfa::verifier_mfa))
        .route("/api/v1/auth/step-up", post(mfa::step_up))
        .route("/api/v1/invitations", post(iam::creer_invitation))
        .route("/api/v1/invitations/accept", post(iam::accepter_invitation))
        .route("/api/v1/users", get(utilisateurs::lister_utilisateurs))
        .route(
            "/api/v1/users/{user_id}",
            get(utilisateurs::lire_utilisateur),
        )
        .route(
            "/api/v1/users/{user_id}/deactivate",
            post(utilisateurs::desactiver_utilisateur),
        )
        .route(
            "/api/v1/users/{user_id}/archive",
            post(utilisateurs::archiver_utilisateur),
        )
        .route(
            "/api/v1/users/{user_id}/sessions",
            get(utilisateurs::lister_sessions_membre),
        )
        .route(
            "/api/v1/users/{user_id}/sessions/revoke",
            post(utilisateurs::revoquer_sessions_membre),
        )
        .route(
            "/api/v1/users/{user_id}/roles",
            get(attributions_roles::lister_roles_membre)
                .post(attributions_roles::attribuer_role_membre),
        )
        .route(
            "/api/v1/users/{user_id}/roles/{assignment_id}",
            delete(attributions_roles::retirer_role_membre),
        )
        .route(
            "/api/v1/tenant/education-levels",
            get(etablissement::lire_niveaux_enseignement)
                .put(etablissement::mettre_a_jour_niveaux_enseignement),
        )
        .route("/api/v1/roles", get(roles::lister_roles_systeme))
        .route("/api/v1/permissions", get(roles::lister_permissions_tenant))
        .route(
            "/api/v1/roles/custom",
            get(roles_personnalises::lister_roles_personnalises)
                .post(roles_personnalises::creer_role_personnalise),
        )
        .route(
            "/api/v1/roles/custom/{role_id}",
            get(roles_personnalises::lire_role_personnalise)
                .put(roles_personnalises::modifier_role_personnalise)
                .delete(roles_personnalises::supprimer_role_personnalise),
        )
        .route(
            "/api/v1/roles/custom/{role_id}/activate",
            post(roles_personnalises::activer_role_personnalise),
        )
        .route(
            "/api/v1/roles/custom/{role_id}/deactivate",
            post(roles_personnalises::desactiver_role_personnalise),
        )
        .route(
            "/api/v1/platform/tenants",
            get(plateforme::lister_tenants).post(plateforme::creer_tenant),
        )
        .route(
            "/api/v1/platform/tenants/{tenant_id}/activate",
            post(plateforme::activer_tenant),
        )
        .route(
            "/api/v1/platform/tenants/{tenant_id}/suspend",
            post(plateforme::suspendre_tenant),
        )
        .route(
            "/api/v1/platform/tenants/{tenant_id}/reactivate",
            post(plateforme::reactiver_tenant),
        )
        .route(
            "/api/v1/platform/tenants/{tenant_id}/archive",
            post(plateforme::archiver_tenant),
        )
        .route("/api/v1/audit/events", get(audit::lister_evenements))
        .route(
            "/api/v1/audit/events/export",
            get(audit::exporter_evenements),
        )
        .route("/metrics", get(metrics_endpoint))
}

async fn metrics_endpoint(State(state): State<AppState>) -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        state.metrics.render_prometheus(),
    )
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("arrêt de l'API demandé");
}

#[cfg(test)]
mod tests {
    use super::*;

    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use serde_json::Value;
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    fn test_state() -> AppState {
        AppState {
            tenant_db: TenantDb::new(
                PgPoolOptions::new()
                    .max_connections(1)
                    .connect_lazy("postgres://saas:saas@127.0.0.1:1/saas")
                    .expect("pool paresseux"),
            ),
            readiness: ReadinessConfig::default(),
            metrics: Arc::new(Metrics::default()),
            mailer: Arc::new(mail::TransportJournal),
            auth: AuthConfig::pour_tests(),
            garde_fous: Arc::new(garde_fous::GardeFous::pour_tests()),
        }
    }

    #[tokio::test]
    async fn chaque_requete_porte_request_id_et_trace_id() {
        let app = build_app(test_state());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/health/live")
                    .body(Body::empty())
                    .expect("requête"),
            )
            .await
            .expect("réponse");
        assert_eq!(response.status(), StatusCode::OK);

        let request_id = response
            .headers()
            .get(observability::HEADER_REQUEST_ID)
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id")
            .to_string();
        let trace_id = response
            .headers()
            .get(observability::HEADER_TRACE_ID)
            .and_then(|value| value.to_str().ok())
            .expect("x-trace-id")
            .to_string();
        assert!(request_id.starts_with("req_"));
        assert_eq!(trace_id.len(), 32);

        let traceparent = response
            .headers()
            .get(observability::HEADER_TRACEPARENT)
            .and_then(|value| value.to_str().ok())
            .expect("traceparent");
        assert!(traceparent.starts_with(&format!("00-{trace_id}-")));
        assert!(traceparent.ends_with("-01"));

        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("corps");
        let json: Value = serde_json::from_slice(&body).expect("JSON");
        assert_eq!(json["status"], "ok");
    }

    #[tokio::test]
    async fn le_traceparent_entrant_est_propage_et_les_metriques_sont_exposees() {
        let app = build_app(test_state());
        let trace_id = "4bf92f3577b34da6a3ce929d0e0e4736";
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health/live")
                    .header(
                        observability::HEADER_TRACEPARENT,
                        format!("00-{trace_id}-00f067aa0ba902b7-01"),
                    )
                    .header(observability::HEADER_REQUEST_ID, "req_client_123")
                    .body(Body::empty())
                    .expect("requête"),
            )
            .await
            .expect("réponse");
        assert_eq!(
            response
                .headers()
                .get(observability::HEADER_TRACE_ID)
                .and_then(|value| value.to_str().ok()),
            Some(trace_id)
        );
        assert_eq!(
            response
                .headers()
                .get(observability::HEADER_REQUEST_ID)
                .and_then(|value| value.to_str().ok()),
            Some("req_client_123")
        );

        let metrics_response = app
            .oneshot(
                Request::builder()
                    .uri("/metrics")
                    .body(Body::empty())
                    .expect("requête"),
            )
            .await
            .expect("réponse");
        assert_eq!(metrics_response.status(), StatusCode::OK);
        let body = to_bytes(metrics_response.into_body(), usize::MAX)
            .await
            .expect("corps");
        let body = String::from_utf8(body.to_vec()).expect("UTF-8");
        assert!(body.contains(
            "http_requests_total{method=\"GET\",route=\"/health/live\",status=\"200\"} 1"
        ));
        assert!(body.contains("http_request_duration_seconds_count"));
        assert!(!body.contains("route=\"/metrics\""));
    }

    #[tokio::test]
    async fn un_404_est_compte_sans_route_dynamique() {
        let app = build_app(test_state());
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/inconnu/123")
                    .body(Body::empty())
                    .expect("requête"),
            )
            .await
            .expect("réponse");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let metrics_response = app
            .oneshot(
                Request::builder()
                    .uri("/metrics")
                    .body(Body::empty())
                    .expect("requête"),
            )
            .await
            .expect("réponse");
        let body = to_bytes(metrics_response.into_body(), usize::MAX)
            .await
            .expect("corps");
        let body = String::from_utf8(body.to_vec()).expect("UTF-8");
        assert!(
            body.contains("http_errors_total{method=\"GET\",route=\"other\",status=\"404\"} 1")
        );
    }

    struct SharedBuffer(Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[derive(Clone)]
    struct SharedBufferWriter(Arc<std::sync::Mutex<Vec<u8>>>);

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for SharedBufferWriter {
        type Writer = SharedBuffer;

        fn make_writer(&'a self) -> Self::Writer {
            SharedBuffer(self.0.clone())
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn les_logs_json_excluent_secrets_et_pii() {
        let buffer = Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let subscriber = tracing_subscriber::fmt()
            .json()
            .flatten_event(true)
            .with_current_span(false)
            .with_span_list(false)
            .with_writer(SharedBufferWriter(buffer.clone()))
            .finish();
        // Subscriber global : le cache d'intérêt des callsites tracing n'est
        // reconstruit de façon fiable que pour le dispatcher global, ce qui rend
        // le test déterministe même exécuté en parallèle des autres tests.
        tracing::subscriber::set_global_default(subscriber)
            .expect("subscriber global non déjà défini");

        let app = build_app(test_state());
        let response = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/health/live?token=query_secret_123&email=eleve@example.rdc")
                    .header("authorization", "Bearer header_secret_token")
                    .header("x-request-id", "req_log_test")
                    .body(Body::from(r#"{"password":"body_secret_password"}"#))
                    .expect("requête"),
            )
            .await
            .expect("réponse");
        assert_eq!(response.status(), StatusCode::OK);

        let raw = {
            let bytes = buffer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            String::from_utf8(bytes).expect("UTF-8")
        };
        let line = raw
            .lines()
            .find(|line| line.contains("http_request") && line.contains("req_log_test"))
            .expect("événement http_request journalisé");
        let event: Value = serde_json::from_str(line).expect("log JSON valide");
        assert_eq!(event["message"], "http_request");
        assert_eq!(event["request_id"], "req_log_test");
        assert_eq!(event["method"], "GET");
        assert_eq!(event["route"], "/health/live");
        assert_eq!(event["status"], 200);
        assert!(
            event["trace_id"]
                .as_str()
                .is_some_and(|trace_id| trace_id.len() == 32)
        );
        assert!(event["duration_ms"].is_number());

        for secret in [
            "query_secret_123",
            "header_secret_token",
            "body_secret_password",
            "eleve@example.rdc",
        ] {
            assert!(
                !raw.contains(secret),
                "secret ou PII journalisé dans les logs : {secret}"
            );
        }
    }

    #[test]
    fn une_erreur_serveur_est_reliee_a_la_trace() {
        let context = observability::RequestContext {
            request_id: "req_test".to_string(),
            trace_id: "4bf92f3577b34da6a3ce929d0e0e4736".to_string(),
            ip: None,
            appareil: None,
        };
        let body = observability::internal_error_body(&context);
        assert_eq!(body["code"], "INTERNAL_ERROR");
        assert_eq!(body["message"], "Une erreur interne est survenue.");
        assert_eq!(body["request_id"], "req_test");
        assert_eq!(body["trace_id"], "4bf92f3577b34da6a3ce929d0e0e4736");
    }
}
