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
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path};
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use iam::{AccessClaims, DownloadClaims, sign_access_token, sign_download_token};
use kernel::TenantId;
use serde_json::{Value, json};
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
    auth_echecs_ip: 1_000_000,
    auth_utilisateur: 1_000_000,
    auth_tenant: 1_000_000,
    export_ip: 1_000_000,
    export_utilisateur: 1_000_000,
    export_tenant: 1_000_000,
    api_ip: 1_000_000,
    api_utilisateur: 1_000_000,
    api_tenant: 1_000_000,
};

/// Un mandataire de confiance : l'adresse de `X-Forwarded-For` est retenue.
fn config(limites: LimitesDebit) -> ConfigGardeFous {
    ConfigGardeFous {
        limites,
        mandataires_de_confiance: 1,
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
        garde_fous: Arc::new(GardeFous::nouveau(config, limiteur)),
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

/// Un corps « faux » tient lieu de mauvais mot de passe.
async fn connexion(corps: Bytes) -> StatusCode {
    tokio::time::sleep(Duration::from_millis(2)).await;
    if corps.as_ref() == b"faux" {
        StatusCode::UNAUTHORIZED
    } else {
        StatusCode::OK
    }
}

async fn politique_de_cache(Path(politique): Path<String>) -> impl IntoResponse {
    (
        [(header::CACHE_CONTROL, politique.replace('_', " "))],
        "corps",
    )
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
        .route("/api/v1/auth/login", post(connexion))
        .route("/api/v1/auth/refresh", post(ok))
        .route("/api/v1/test/cache/{politique}", get(politique_de_cache))
        .route("/api/v1/audit/events/export", get(ok))
        .route("/api/v1/users", get(ok))
        .route("/api/v1/downloads/{token}", get(ok))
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

/// Lecture reçue d'un pair TCP, avec les en-têtes d'adresse fournis.
fn requete_du_pair(pair: &str, entetes: &[(&str, &str)]) -> Request<Body> {
    let mut builder = Request::builder().uri("/api/v1/users");
    for (nom, valeur) in entetes {
        builder = builder.header(*nom, *valeur);
    }
    let mut requete = builder.body(Body::empty()).expect("requête");
    let pair: SocketAddr = format!("{pair}:40000").parse().expect("pair TCP");
    requete.extensions_mut().insert(ConnectInfo(pair));
    requete
}

async fn statut(app: &Router, requete: Request<Body>) -> StatusCode {
    app.clone()
        .oneshot(requete)
        .await
        .expect("réponse")
        .status()
}

/// Une seule requête par minute et par adresse.
fn app_a_une_requete(mandataires_de_confiance: usize) -> Router {
    app_de_test(etat_de_test(
        ConfigGardeFous {
            mandataires_de_confiance,
            ..config(LimitesDebit {
                api_ip: 1,
                ..TOUTES_LIMITES_ELEVEES
            })
        },
        LimiteurDebit::Memoire(LimiteurMemoire::new()),
    ))
}

#[tokio::test]
async fn sans_mandataire_de_confiance_l_adresse_est_celle_du_pair_tcp() {
    let app = app_a_une_requete(0);
    let premiere = requete_du_pair("198.51.100.7", &[("x-forwarded-for", "203.0.113.1")]);
    assert_eq!(statut(&app, premiere).await, StatusCode::OK);
    for entete in [
        ("x-forwarded-for", "203.0.113.2"),
        ("x-real-ip", "203.0.113.3"),
    ] {
        assert_eq!(
            statut(&app, requete_du_pair("198.51.100.7", &[entete])).await,
            StatusCode::TOO_MANY_REQUESTS,
            "{entete:?}"
        );
    }
    let voisin = requete_du_pair("198.51.100.8", &[("x-forwarded-for", "203.0.113.1")]);
    assert_eq!(statut(&app, voisin).await, StatusCode::OK);
}

#[tokio::test]
async fn l_adresse_retenue_est_ecrite_par_le_dernier_mandataire_de_confiance() {
    const REPARTITEUR: &str = "10.0.0.1";
    let app = app_a_une_requete(1);
    let depuis = |chaines: &[&'static str]| {
        let entetes: Vec<_> = chaines.iter().map(|c| ("x-forwarded-for", *c)).collect();
        requete_du_pair(REPARTITEUR, &entetes)
    };
    for (chaines, attendu) in [
        (&["198.51.100.7"][..], StatusCode::OK),
        (
            &["203.0.113.1, 198.51.100.7"][..],
            StatusCode::TOO_MANY_REQUESTS,
        ),
        (
            &["203.0.113.2", "198.51.100.7"][..],
            StatusCode::TOO_MANY_REQUESTS,
        ),
        (&["198.51.100.7, 198.51.100.8"][..], StatusCode::OK),
        // Aucune adresse attestée : celle du pair TCP.
        (&["203.0.113.3, inconnue"][..], StatusCode::OK),
        (&[][..], StatusCode::TOO_MANY_REQUESTS),
    ] {
        assert_eq!(statut(&app, depuis(chaines)).await, attendu, "{chaines:?}");
    }
    let real_ip = requete_du_pair(REPARTITEUR, &[("x-real-ip", "203.0.113.4")]);
    assert_eq!(statut(&app, real_ip).await, StatusCode::TOO_MANY_REQUESTS);

    // Deux mandataires : l'adresse du visiteur est l'avant-dernière.
    let app = app_a_une_requete(2);
    for (chaine, attendu) in [
        ("198.51.100.7, 10.0.0.2", StatusCode::OK),
        (
            "203.0.113.1, 198.51.100.7, 10.0.0.3",
            StatusCode::TOO_MANY_REQUESTS,
        ),
    ] {
        let requete = requete_du_pair(REPARTITEUR, &[("x-forwarded-for", chaine)]);
        assert_eq!(statut(&app, requete).await, attendu, "{chaine}");
    }
}

#[tokio::test]
async fn avec_une_session_on_compte_par_personne_et_jamais_par_adresse() {
    let limites = LimitesDebit {
        api_ip: 1,
        auth_ip: 1,
        api_utilisateur: 2,
        ..TOUTES_LIMITES_ELEVEES
    };
    let secret = AuthConfig::pour_tests().secret().to_vec();
    let app = app_de_test(etat_memoire(limites));
    let adresse = "203.0.113.90";
    for _ in 0..5 {
        let jeton = jeton_acces(&secret, Uuid::now_v7(), Uuid::now_v7());
        let lire = async |chemin, methode| {
            statut(&app, requete(methode, chemin, adresse, Some(&jeton), None)).await
        };
        assert_eq!(lire("/api/v1/users", "GET").await, StatusCode::OK);
        assert_eq!(lire("/api/v1/users", "GET").await, StatusCode::OK);
        assert_eq!(
            lire("/api/v1/users", "GET").await,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(lire("/api/v1/auth/login", "POST").await, StatusCode::OK);
    }
}

/// Un téléphone ouvre un lien signé sans en-tête d'autorisation : les familles qui
/// partagent une adresse ne partagent pas leur limite.
#[tokio::test]
async fn un_lien_signe_compte_pour_la_personne_qu_il_nomme() {
    let app = app_de_test(etat_memoire(LimitesDebit {
        api_ip: 1,
        api_utilisateur: 2,
        ..TOUTES_LIMITES_ELEVEES
    }));
    let maintenant = chrono::Utc::now().timestamp();
    let ouvrir = async |personne: Uuid, exp: i64| {
        let lien = sign_download_token(
            AuthConfig::pour_tests().secret(),
            &DownloadClaims {
                sub: personne,
                sid: Uuid::now_v7(),
                tenant_id: TenantId::new(),
                ver: 0,
                path: format!("/api/v1/report-cards/{}/pdf", Uuid::now_v7()),
                iat: exp - 300,
                exp,
            },
        );
        let chemin = format!("/api/v1/downloads/{lien}");
        statut(&app, requete("GET", &chemin, "203.0.113.91", None, None)).await
    };
    for _ in 0..3 {
        let parent = Uuid::now_v7();
        assert_eq!(ouvrir(parent, maintenant + 200).await, StatusCode::OK);
        assert_eq!(ouvrir(parent, maintenant + 200).await, StatusCode::OK);
        assert_eq!(
            ouvrir(parent, maintenant + 200).await,
            StatusCode::TOO_MANY_REQUESTS
        );
    }
    // Un lien périmé ne nomme personne : il compte pour l'adresse.
    assert_eq!(ouvrir(Uuid::now_v7(), maintenant - 1).await, StatusCode::OK);
    assert_eq!(
        ouvrir(Uuid::now_v7(), maintenant - 1).await,
        StatusCode::TOO_MANY_REQUESTS
    );
}

fn connecter(adresse: &str, mot_de_passe: &'static str) -> Request<Body> {
    requete(
        "POST",
        "/api/v1/auth/login",
        adresse,
        None,
        Some(Body::from(mot_de_passe)),
    )
}

#[tokio::test]
async fn cent_connexions_reussies_depuis_une_meme_adresse_passent() {
    let app = app_de_test(etat_memoire(LimitesDebit::default()));
    for rang in 1..=100 {
        assert_eq!(
            statut(&app, connecter("203.0.113.91", "juste")).await,
            StatusCode::OK,
            "connexion {rang}"
        );
    }
}

#[tokio::test]
async fn le_trente_et_unieme_echec_d_une_adresse_est_refuse() {
    let app = app_de_test(etat_memoire(LimitesDebit::default()));
    let adresse = "203.0.113.92";
    for rang in 1..=30 {
        assert_eq!(
            statut(&app, connecter(adresse, "faux")).await,
            StatusCode::UNAUTHORIZED,
            "échec {rang}"
        );
    }
    let refus = app
        .clone()
        .oneshot(connecter(adresse, "faux"))
        .await
        .expect("réponse");
    let (statut_refus, corps, entetes) = lire_json(refus).await;
    assert_eq!(statut_refus, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(corps["code"], "TOO_MANY_REQUESTS");
    let delai = entetes
        .get(header::RETRY_AFTER)
        .and_then(|valeur| valeur.to_str().ok()?.parse::<u64>().ok());
    assert!(delai.is_some_and(|secondes| (1..=60).contains(&secondes)));
    // Un essai juste attend aussi ; une session ouverte se prolonge toujours.
    assert_eq!(
        statut(&app, connecter(adresse, "juste")).await,
        StatusCode::TOO_MANY_REQUESTS
    );
    let prolonger = requete("POST", "/api/v1/auth/refresh", adresse, None, None);
    assert_eq!(statut(&app, prolonger).await, StatusCode::OK);
    assert_eq!(
        statut(&app, connecter("203.0.113.93", "faux")).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn des_echecs_simultanes_suivent_la_meme_limite() {
    let app = app_de_test(etat_memoire(LimitesDebit::default()));
    let mut essais = tokio::task::JoinSet::new();
    for _ in 0..80 {
        let app = app.clone();
        essais.spawn(async move { statut(&app, connecter("203.0.113.94", "faux")).await });
    }
    let recus = essais.join_all().await;
    let evalues = recus
        .iter()
        .filter(|statut| **statut == StatusCode::UNAUTHORIZED)
        .count();
    assert_eq!(evalues, 30, "{recus:?}");
}

#[tokio::test]
async fn seule_une_reponse_a_reverifier_se_garde() {
    let app = app_de_test(etat_memoire(TOUTES_LIMITES_ELEVEES));
    for (politique, attendue) in [
        ("private,_no-cache", "private, no-cache"),
        ("private,_max-age=60", "no-store"),
        ("public", "no-store"),
        ("no-cache", "no-store"),
    ] {
        let chemin = format!("/api/v1/test/cache/{politique}");
        let reponse = app
            .clone()
            .oneshot(requete("GET", &chemin, "203.0.113.95", None, None))
            .await
            .expect("réponse");
        assert_eq!(
            reponse.headers()[header::CACHE_CONTROL],
            attendue,
            "{politique}"
        );
    }
}

/// Les statuts tenus pour un secret faux sont bien ceux des routes réelles.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_route_qui_essaie_un_secret_compte_ses_refus() {
    let banc = crate::banc::Banc::nouveau(Router::new()).await;
    let mut etat = banc.etat.clone();
    etat.garde_fous = Arc::new(GardeFous::nouveau(
        config(LimitesDebit {
            auth_echecs_ip: 1,
            ..TOUTES_LIMITES_ELEVEES
        }),
        LimiteurDebit::Memoire(LimiteurMemoire::new()),
    ));
    let app = crate::build_app(etat);
    let (inconnu, mot_de_passe) = ("0".repeat(64), "MotDePasseEssai2026");
    for (rang, (chemin, corps, refus)) in [
        (
            "/api/v1/auth/login",
            json!({ "email": "inconnu@exemple.cd", "password": mot_de_passe }),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "/api/v1/auth/mfa/verify",
            json!({ "mfa_ticket": inconnu, "code": "000000" }),
            StatusCode::UNAUTHORIZED,
        ),
        (
            "/api/v1/auth/reset-password",
            json!({ "token": inconnu, "password": mot_de_passe }),
            StatusCode::NOT_FOUND,
        ),
        (
            "/api/v1/invitations/accept",
            json!({ "token": inconnu, "password": mot_de_passe }),
            StatusCode::NOT_FOUND,
        ),
        (
            "/api/v1/auth/mfa/replacement",
            json!({ "token": inconnu, "password": mot_de_passe }),
            StatusCode::NOT_FOUND,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let adresse = format!("203.0.113.{}", 100 + rang);
        for attendu in [refus, StatusCode::TOO_MANY_REQUESTS] {
            let corps = Body::from(corps.to_string());
            let mut essai = requete("POST", chemin, &adresse, None, Some(corps));
            essai.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            assert_eq!(statut(&app, essai).await, attendu, "{chemin}");
        }
    }
}
