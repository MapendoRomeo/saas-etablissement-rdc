//! Socle HTTP du monolithe modulaire (architecture § 5) : session, droits,
//! audit, erreurs, garde-fous et observabilité partagés par tous les modules
//! métier, ainsi que les endpoints d'identité, de rôles, d'audit et de
//! plateforme.
//!
//! Le binaire `api` est la racine de composition : il assemble ces routes et
//! celles des crates `module-*` avec [`composer`]. Un module ne dépend que du
//! socle, jamais d'un autre module métier.

use axum::extract::{DefaultBodyLimit, Extension, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::{Router, middleware};

pub mod alertes_compte;
pub mod attributions_roles;
pub mod audit;
pub mod audit_matrice;
pub mod audit_modules;
pub mod auth;
#[cfg(any(test, feature = "banc-essai"))]
pub mod banc;
pub mod demandes;
pub mod echeances;
pub mod email_verification;
pub mod etablissement;
pub mod exploitation;
pub mod garde_fous;
pub mod health;
pub mod iam;
pub mod idempotence;
pub mod journal_audit;
pub mod liens_signes;
pub mod mail;
pub mod metrics;
pub mod mfa;
pub mod moi;
pub mod notifier;
pub mod observability;
pub mod password_reset;
pub mod perimetre;
pub mod plateforme;
pub mod remplacement_mfa;
pub mod requete;
pub mod roles;
pub mod roles_personnalises;
pub mod session;
pub mod sortie;
pub mod state;
pub mod synchro;
pub mod utilisateurs;
pub mod version;

pub use idempotence::CleIdempotence;
pub use perimetre::Perimetre;
pub use requete::{
    Acteur, Corps, ErreurApi, Operation, Pagination, PaginationLarge, Resultat, mots_recherche,
    page,
};
pub use state::AppState;

#[cfg(test)]
mod alertes_compte_tests;
#[cfg(test)]
mod attributions_portees_tests;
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
mod demandes_tests;
#[cfg(test)]
mod email_verification_tests;
#[cfg(test)]
mod exploitation_tests;
#[cfg(test)]
mod garde_fous_tests;
#[cfg(test)]
mod iam_tests;
#[cfg(test)]
mod invitations_tests;
#[cfg(test)]
mod isolation_modules_tests;
#[cfg(test)]
mod isolation_tests;
#[cfg(test)]
mod liens_signes_tests;
#[cfg(test)]
mod mfa_tests;
#[cfg(test)]
mod notifier_tests;
#[cfg(test)]
mod password_reset_tests;
#[cfg(test)]
mod perimetre_tests;
#[cfg(test)]
mod plateforme_tests;
#[cfg(test)]
mod reactivation_tests;
#[cfg(test)]
mod remplacement_mfa_tests;
#[cfg(test)]
mod roles_personnalises_tests;
#[cfg(test)]
mod roles_tests;
#[cfg(test)]
mod session_tests;
#[cfg(test)]
mod sortie_tests;
#[cfg(any(test, feature = "banc-essai"))]
pub mod test_support;
#[cfg(test)]
mod utilisateurs_tests;

/// Assemble les routes du socle et des modules métier, puis applique les
/// couches transverses de l'intérieur vers l'extérieur :
/// 1. taille maximale de corps (`413`),
/// 2. garde-fous (débit `429`, délai `504`, en-têtes de sécurité),
/// 3. observabilité (`request_id`/`trace_id`, métriques, journal JSON),
///    toujours la plus externe pour corréler y compris les refus.
pub fn composer(state: AppState, modules: Router<AppState>) -> Router {
    let taille_max_corps = state.garde_fous.config.taille_max_corps;
    // Un lien signé rejoue sa demande sur ces routes, contrôle de l'abonnement compris.
    let documents = liens_signes::Documents(modules.clone().with_state(state.clone()));
    let app = routes()
        .merge(modules)
        .layer(Extension(documents))
        .layer(DefaultBodyLimit::max(taille_max_corps))
        .layer(middleware::map_response(requete::envelopper_refus))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            garde_fous::middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            observability::observe,
        ))
        .with_state(state);
    // Tests seulement : leurs réponses suivent la documentation de l'API.
    #[cfg(any(test, feature = "banc-essai"))]
    let app = banc::observer(app);
    app
}

/// Application réduite aux routes du socle.
pub fn build_app(state: AppState) -> Router {
    composer(state, Router::new())
}

fn routes() -> Router<AppState> {
    Router::new()
        .route("/health/live", get(health::live))
        .route("/health/live/db", get(health::live_with_db))
        .route("/health/ready", get(health::ready))
        .route("/version", get(version::endpoint))
        .route("/api/v1/me", get(moi::lire))
        .route("/api/v1/downloads", post(liens_signes::creer))
        .route("/api/v1/downloads/{token}", get(liens_signes::telecharger))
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
        .route(
            "/api/v1/auth/mfa/recovery-codes",
            post(remplacement_mfa::renouveler_codes),
        )
        .route(
            "/api/v1/auth/mfa/replacement",
            post(remplacement_mfa::ouvrir),
        )
        .route(
            "/api/v1/auth/change-password",
            post(password_reset::changer),
        )
        .route("/api/v1/auth/step-up", post(mfa::step_up))
        .route(
            "/api/v1/invitations",
            get(utilisateurs::lister_invitations).post(iam::creer_invitation),
        )
        .route("/api/v1/invitations/accept", post(iam::accepter_invitation))
        .route(
            "/api/v1/invitations/{invitation_id}",
            delete(iam::annuler_invitation),
        )
        .route(
            "/api/v1/invitations/{invitation_id}/resend",
            post(iam::renvoyer_invitation),
        )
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
            "/api/v1/users/{user_id}/reactivate",
            post(utilisateurs::reactiver_utilisateur),
        )
        .route(
            "/api/v1/users/{user_id}/password-reset",
            post(utilisateurs::envoyer_reinitialisation),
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
            "/api/v1/users/{user_id}/sessions/{session_id}",
            delete(utilisateurs::revoquer_session_membre),
        )
        .route(
            "/api/v1/users/{user_id}/roles",
            get(attributions_roles::lister_roles_membre)
                .post(attributions_roles::attribuer_role_membre),
        )
        .route(
            "/api/v1/users/{user_id}/roles/{assignment_id}",
            put(attributions_roles::changer_portee_role_membre)
                .delete(attributions_roles::retirer_role_membre),
        )
        .route(
            "/api/v1/tenant/education-levels",
            get(etablissement::lire_niveaux_enseignement)
                .put(etablissement::mettre_a_jour_niveaux_enseignement),
        )
        .route(
            "/api/v1/tenant/ownership",
            get(etablissement::lire_statut_ecole).put(etablissement::enregistrer_statut_ecole),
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
            "/api/v1/platform/accounts/mfa-replacement",
            post(remplacement_mfa::autoriser),
        )
        .route(
            "/api/v1/platform/tenants/{tenant_id}/invitation",
            post(plateforme::renvoyer_premiere_invitation),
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
        .route("/api/v1/school-applications", post(demandes::deposer))
        .route(
            "/api/v1/school-applications/resend",
            post(demandes::renvoyer_lien),
        )
        .route("/api/v1/school-applications/{token}", get(demandes::suivre))
        .route(
            "/api/v1/school-applications/{token}/reply",
            post(demandes::repondre),
        )
        .route("/api/v1/platform/applications", get(demandes::lister))
        .route(
            "/api/v1/platform/applications/{application_id}",
            get(demandes::lire),
        )
        .route(
            "/api/v1/platform/applications/{application_id}/accept",
            post(demandes::accepter),
        )
        .route(
            "/api/v1/platform/applications/{application_id}/refuse",
            post(demandes::refuser),
        )
        .route(
            "/api/v1/platform/applications/{application_id}/hold",
            post(demandes::mettre_en_attente),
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
        state.metrics.render_prometheus() + &exploitation::exposer(&state),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::metrics::Metrics;
    use crate::state::{AuthConfig, ReadinessConfig};
    use tenant_db::TenantDb;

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
