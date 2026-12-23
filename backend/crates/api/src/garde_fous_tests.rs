//! Tests HTTP des garde-fous réseau et sécurité (US-04-05, FR-API-006,
//! architecture § 9.5, § 13.1) : limitation de débit par IP, utilisateur et
//! tenant, en-têtes de sécurité, taille maximale de requête, délai maximal de
//! traitement, observabilité des dépassements et échec ouvert si Redis est
//! indisponible.
//!
//! Les tests hors ligne utilisent un routeur de test monté avec les mêmes
//! couches (taille de corps, garde-fous, observabilité) que `build_app`. Le
//! test Redis réel est ignoré par défaut (`--include-ignored` en CI).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::DefaultBodyLimit;
use axum::http::{Request, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use iam::{AccessClaims, sign_access_token};
use kernel::TenantId;
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use tenant_db::TenantDb;
use tenant_db::rate_limit::LimiteurRedis;
use tower::ServiceExt;
use uuid::Uuid;

use crate::garde_fous::{ConfigGardeFous, GardeFous, LimitesDebit, LimiteurDebit, LimiteurMemoire};
use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const TOUTES_LIMITES_ELEVEES: LimitesDebit = LimitesDebit {
    auth_ip: 1_000_000,
    auth_utilisateur: 1_000_000,
    auth_tenant: 1_000_000,
    export_ip: 1_000_000,
    export_utilisateur: 1_000_000,
    export_tenant: 1_000_000,
    api_ip: 1_000_000,
    api_utilisateur: 1_000_000,
    api_tenant: 1_000_000,
};

fn config(limites: LimitesDebit) -> ConfigGardeFous {
    ConfigGardeFous {
        limites,
        ..ConfigGardeFous::default()
    }
}

fn etat_de_test(config: ConfigGardeFous, limiteur: LimiteurDebit) -> AppState {
    AppState {
        tenant_db: TenantDb::new(
            PgPoolOptions::new()
                .max_connections(1)
                .connect_lazy("postgres://saas:saas@127.0.0.1:1/saas")
                .expect("pool paresseux"),
        ),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer: Arc::new(crate::mail::TransportJournal),
        auth: AuthConfig::pour_tests(),
        garde_fous: Arc::new(GardeFous { config, limiteur }),
    }
}

fn etat_memoire(limites: LimitesDebit) -> AppState {
    etat_de_test(
        config(limites),
        LimiteurDebit::Memoire(LimiteurMemoire::new()),
    )
}

async fn ok() -> impl IntoResponse {
    StatusCode::OK
}

async fn accepter_corps(corps: Bytes) -> impl IntoResponse {
    (StatusCode::OK, corps.len().to_string())
}

async fn lent() -> impl IntoResponse {
    tokio::time::sleep(Duration::from_secs(5)).await;
    StatusCode::OK
}

fn app_de_test(state: AppState) -> Router {
    let taille_max_corps = state.garde_fous.config.taille_max_corps;
    Router::new()
        .route("/health/live", get(ok))
        .route("/api/v1/auth/login", post(ok))
        .route("/api/v1/audit/events/export", get(ok))
        .route("/api/v1/users", get(ok))
        .route("/api/v1/test/corps", post(accepter_corps))
        .route("/api/v1/test/lent", get(lent))
        .layer(DefaultBodyLimit::max(taille_max_corps))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::garde_fous::middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::observability::observe,
        ))
        .with_state(state)
}

fn requete(
    method: &str,
    uri: &str,
    ip: &str,
    jeton: Option<&str>,
    corps: Option<Body>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", ip);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    builder
        .body(corps.unwrap_or_else(Body::empty))
        .expect("requête")
}

fn verifier_entetes_securite(response: &Response, hsts_attendu: bool) {
    let headers = response.headers();
    assert_eq!(
        headers
            .get("x-content-type-options")
            .and_then(|valeur| valeur.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        headers
            .get("x-frame-options")
            .and_then(|valeur| valeur.to_str().ok()),
        Some("DENY")
    );
    assert_eq!(
        headers
            .get("referrer-policy")
            .and_then(|valeur| valeur.to_str().ok()),
        Some("no-referrer")
    );
    let csp = headers
        .get("content-security-policy")
        .and_then(|valeur| valeur.to_str().ok())
        .expect("content-security-policy");
    assert!(csp.contains("default-src 'none'"));
    assert!(csp.contains("frame-ancestors 'none'"));
    assert!(
        headers
            .get("permissions-policy")
            .and_then(|valeur| valeur.to_str().ok())
            .is_some_and(|valeur| valeur.contains("camera=()"))
    );
    assert_eq!(
        headers
            .get(header::CACHE_CONTROL)
            .and_then(|valeur| valeur.to_str().ok()),
        Some("no-store")
    );
    let hsts = headers.get(header::STRICT_TRANSPORT_SECURITY);
    if hsts_attendu {
        let hsts = hsts
            .and_then(|valeur| valeur.to_str().ok())
            .expect("strict-transport-security en HTTPS");
        assert!(hsts.contains("max-age=31536000"));
    } else {
        assert!(hsts.is_none(), "HSTS ne doit pas être posé hors HTTPS");
    }
}

async fn lire_json(response: Response) -> (StatusCode, Value, axum::http::HeaderMap) {
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse");
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, json, headers)
}

fn jeton_acces(secret: &[u8], sub: Uuid, tenant: Uuid) -> String {
    let maintenant = crate::session::maintenant_unix();
    let claims = AccessClaims {
        sub,
        sid: Uuid::now_v7(),
        tenant_id: TenantId::from_uuid(tenant),
        ver: 1,
        jti: Uuid::now_v7(),
        iat: maintenant,
        exp: maintenant + 600,
    };
    sign_access_token(secret, &claims)
}

#[tokio::test]
async fn les_entetes_de_securite_sont_presents_et_hsts_seulement_en_https() {
    let state = etat_memoire(TOUTES_LIMITES_ELEVEES);
    let app = app_de_test(state);

    let response = app
        .clone()
        .oneshot(requete("GET", "/api/v1/users", "203.0.113.10", None, None))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
    verifier_entetes_securite(&response, false);
    assert!(
        response
            .headers()
            .get(crate::observability::HEADER_REQUEST_ID)
            .is_some(),
        "les en-têtes de corrélation restent présents"
    );

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users")
                .header("x-forwarded-for", "203.0.113.10")
                .header("x-forwarded-proto", "https")
                .body(Body::empty())
                .expect("requête"),
        )
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
    verifier_entetes_securite(&response, true);

    // Les réponses d'erreur (route inconnue comprise) portent aussi les
    // en-têtes de sécurité.
    let response = app
        .oneshot(requete("GET", "/inconnu", "203.0.113.10", None, None))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    verifier_entetes_securite(&response, false);
}

#[tokio::test]
async fn le_depassement_renvoie_429_avec_retry_after_et_est_observe() {
    let limites = LimitesDebit {
        api_ip: 2,
        ..TOUTES_LIMITES_ELEVEES
    };
    let state = etat_memoire(limites);
    let metrics = state.metrics.clone();
    let app = app_de_test(state);

    for _ in 0..2 {
        let response = app
            .clone()
            .oneshot(requete("GET", "/api/v1/users", "203.0.113.20", None, None))
            .await
            .expect("réponse");
        assert_eq!(response.status(), StatusCode::OK);
    }

    let response = app
        .clone()
        .oneshot(requete("GET", "/api/v1/users", "203.0.113.20", None, None))
        .await
        .expect("réponse");
    let (status, json, headers) = lire_json(response).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(json["code"], "TOO_MANY_REQUESTS");
    assert!(
        json["request_id"]
            .as_str()
            .is_some_and(|id| id.starts_with("req_"))
    );
    let retry_after = headers
        .get(header::RETRY_AFTER)
        .and_then(|valeur| valeur.to_str().ok())
        .and_then(|valeur| valeur.parse::<u64>().ok())
        .expect("Retry-After numérique");
    assert!(
        (1..=crate::garde_fous::FENETRE_DEBIT_SECONDES as u64).contains(&retry_after),
        "Retry-After hors fenêtre : {retry_after}"
    );

    let rendered = metrics.render_prometheus();
    assert!(
        rendered.contains("rate_limit_exceeded_total{dimension=\"ip\",route=\"/api/v1/users\"} 1"),
        "métrique de dépassement absente : {rendered}"
    );

    // Une autre IP n'est pas affectée par le refus.
    let response = app
        .oneshot(requete("GET", "/api/v1/users", "203.0.113.21", None, None))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn les_dimensions_utilisateur_et_tenant_sont_limitees() {
    let secret = AuthConfig::pour_tests().secret().to_vec();
    let tenant = Uuid::now_v7();
    let utilisateur_a = Uuid::now_v7();
    let utilisateur_b = Uuid::now_v7();
    let jeton_a = jeton_acces(&secret, utilisateur_a, tenant);
    let jeton_b = jeton_acces(&secret, utilisateur_b, tenant);

    // Limite utilisateur : 1 requête par minute.
    let limites = LimitesDebit {
        api_utilisateur: 1,
        api_tenant: 1_000_000,
        ..TOUTES_LIMITES_ELEVEES
    };
    let state = etat_memoire(limites);
    let metrics = state.metrics.clone();
    let app = app_de_test(state);

    let response = app
        .clone()
        .oneshot(requete(
            "GET",
            "/api/v1/users",
            "203.0.113.30",
            Some(&jeton_a),
            None,
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .clone()
        .oneshot(requete(
            "GET",
            "/api/v1/users",
            "203.0.113.30",
            Some(&jeton_a),
            None,
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(
        metrics
            .render_prometheus()
            .contains("rate_limit_exceeded_total{dimension=\"user\",route=\"/api/v1/users\"} 1")
    );
    // Un autre utilisateur du même tenant n'est pas bloqué par la dimension
    // utilisateur (limite tenant élevée dans ce cas).
    let response = app
        .oneshot(requete(
            "GET",
            "/api/v1/users",
            "203.0.113.30",
            Some(&jeton_b),
            None,
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);

    // Limite tenant : 1 requête par minute pour tout le tenant, deux
    // utilisateurs distincts partagent le compteur.
    let limites = LimitesDebit {
        api_utilisateur: 1_000_000,
        api_tenant: 1,
        ..TOUTES_LIMITES_ELEVEES
    };
    let state = etat_memoire(limites);
    let metrics = state.metrics.clone();
    let app = app_de_test(state);
    let response = app
        .clone()
        .oneshot(requete(
            "GET",
            "/api/v1/users",
            "203.0.113.31",
            Some(&jeton_a),
            None,
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .oneshot(requete(
            "GET",
            "/api/v1/users",
            "203.0.113.32",
            Some(&jeton_b),
            None,
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(
        metrics
            .render_prometheus()
            .contains("rate_limit_exceeded_total{dimension=\"tenant\",route=\"/api/v1/users\"} 1")
    );
}

#[tokio::test]
async fn les_routes_de_sante_ne_sont_pas_limitees() {
    let limites = LimitesDebit {
        auth_ip: 1,
        export_ip: 1,
        api_ip: 1,
        ..TOUTES_LIMITES_ELEVEES
    };
    let state = etat_memoire(limites);
    let app = crate::build_app(state);

    for _ in 0..5 {
        let response = app
            .clone()
            .oneshot(requete("GET", "/health/live", "203.0.113.40", None, None))
            .await
            .expect("réponse");
        assert_eq!(response.status(), StatusCode::OK);
        verifier_entetes_securite(&response, false);
    }
}

#[tokio::test]
async fn la_taille_maximale_de_requete_est_appliquee() {
    let state = etat_de_test(
        ConfigGardeFous {
            taille_max_corps: 32,
            ..config(TOUTES_LIMITES_ELEVEES)
        },
        LimiteurDebit::Memoire(LimiteurMemoire::new()),
    );
    let app = app_de_test(state);

    let response = app
        .clone()
        .oneshot(requete(
            "POST",
            "/api/v1/test/corps",
            "203.0.113.50",
            None,
            Some(Body::from(vec![b'a'; 64])),
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    verifier_entetes_securite(&response, false);

    let response = app
        .oneshot(requete(
            "POST",
            "/api/v1/test/corps",
            "203.0.113.50",
            None,
            Some(Body::from("corps-accepte")),
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn un_traitement_trop_long_est_interrompu_en_504_et_observe() {
    let state = etat_de_test(
        ConfigGardeFous {
            timeout_requete: Duration::from_millis(40),
            ..config(TOUTES_LIMITES_ELEVEES)
        },
        LimiteurDebit::Memoire(LimiteurMemoire::new()),
    );
    let metrics = state.metrics.clone();
    let app = app_de_test(state);

    let response = app
        .oneshot(requete(
            "GET",
            "/api/v1/test/lent",
            "203.0.113.60",
            None,
            None,
        ))
        .await
        .expect("réponse");
    let status = response.status();
    let entetes = response.headers().clone();
    let (_, json, _) = lire_json(response).await;
    assert_eq!(status, StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(json["code"], "REQUEST_TIMEOUT");
    assert!(
        json["request_id"]
            .as_str()
            .is_some_and(|id| id.starts_with("req_"))
    );
    assert_eq!(
        entetes
            .get("x-frame-options")
            .and_then(|valeur| valeur.to_str().ok()),
        Some("DENY")
    );
    assert!(
        metrics
            .render_prometheus()
            .contains("request_timeouts_total{route=\"/api/v1/test/lent\"} 1")
    );
}

#[tokio::test]
async fn une_indisponibilite_du_limiteur_echoue_ouvert_et_est_observee() {
    // Port fermé garanti : on ouvre puis referme un port local.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("port local");
    let adresse: SocketAddr = listener.local_addr().expect("adresse locale");
    drop(listener);

    let limiteur = LimiteurRedis::depuis_url(&format!("redis://{adresse}"))
        .expect("configuration Redis valide");
    let state = etat_de_test(
        config(LimitesDebit {
            api_ip: 1,
            ..TOUTES_LIMITES_ELEVEES
        }),
        LimiteurDebit::Redis(limiteur),
    );
    let metrics = state.metrics.clone();
    let app = app_de_test(state);

    for _ in 0..2 {
        let response = app
            .clone()
            .oneshot(requete("GET", "/api/v1/users", "203.0.113.70", None, None))
            .await
            .expect("réponse");
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "Redis indisponible : la requête doit passer (échec ouvert)"
        );
    }
    assert!(
        metrics
            .render_prometheus()
            .contains("rate_limit_unavailable_total{classe=\"api\"} 2")
    );
}

#[tokio::test]
async fn la_limite_par_classe_de_route_est_plus_stricte_sur_auth() {
    // Limite auth IP = 1, limite API IP élevée : /auth/* est refusé, une route
    // API ordinaire ne l'est pas.
    let limites = LimitesDebit {
        auth_ip: 1,
        ..TOUTES_LIMITES_ELEVEES
    };
    let state = etat_memoire(limites);
    let metrics = state.metrics.clone();
    let app = app_de_test(state);

    let response = app
        .clone()
        .oneshot(requete(
            "POST",
            "/api/v1/auth/login",
            "203.0.113.80",
            None,
            Some(Body::from("{}")),
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .clone()
        .oneshot(requete(
            "POST",
            "/api/v1/auth/login",
            "203.0.113.80",
            None,
            Some(Body::from("{}")),
        ))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(
        metrics
            .render_prometheus()
            .contains("rate_limit_exceeded_total{dimension=\"ip\",route=\"/api/v1/auth/login\"} 1")
    );

    let response = app
        .oneshot(requete("GET", "/api/v1/users", "203.0.113.80", None, None))
        .await
        .expect("réponse");
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
#[ignore = "requiert Redis (REDIS_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_limiteur_redis_applique_le_quota_et_emet_429_avec_retry_after() {
    let redis_url =
        std::env::var("REDIS_URL").expect("REDIS_URL doit être défini pour le test Redis");
    let limiteur = LimiteurRedis::depuis_url(&redis_url).expect("limiteur Redis");
    let state = etat_de_test(
        config(LimitesDebit {
            api_ip: 2,
            ..TOUTES_LIMITES_ELEVEES
        }),
        LimiteurDebit::Redis(limiteur),
    );
    let metrics = state.metrics.clone();
    let app = app_de_test(state);

    // IP unique par exécution pour isoler la clé de débit Redis.
    let octets = Uuid::now_v7().into_bytes();
    let ip = format!("10.{}.{}.{}", octets[0], octets[1], octets[2]);

    for _ in 0..2 {
        let response = app
            .clone()
            .oneshot(requete("GET", "/api/v1/users", &ip, None, None))
            .await
            .expect("réponse");
        assert_eq!(response.status(), StatusCode::OK);
    }
    let response = app
        .oneshot(requete("GET", "/api/v1/users", &ip, None, None))
        .await
        .expect("réponse");
    let status = response.status();
    let retry_after = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|valeur| valeur.to_str().ok())
        .and_then(|valeur| valeur.parse::<u64>().ok());
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(
        retry_after.is_some_and(|secondes| (1..=60).contains(&secondes)),
        "Retry-After attendu dans la fenêtre : {retry_after:?}"
    );
    assert!(
        metrics
            .render_prometheus()
            .contains("rate_limit_exceeded_total{dimension=\"ip\",route=\"/api/v1/users\"} 1")
    );
}
