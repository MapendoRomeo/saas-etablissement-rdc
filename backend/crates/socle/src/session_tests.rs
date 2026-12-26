//! Tests unitaires HTTP de la validation des jetons de session, sans base de
//! données (US-02-04, US-02-05, FR-AUTH-008, FR-AUTH-002, architecture § 7.2).
//!
//! Vérifie ce qui doit être refusé avant tout accès PostgreSQL : absence ou
//! altération du jeton `Bearer`, forge de jeton, confusion jeton d'accès /
//! ticket de sélection, validation des corps de requête, format du jeton de
//! rafraîchissement et idempotence de la déconnexion sans session valide. Les
//! scénarios complets avec PostgreSQL (sessions, sélection, bascule,
//! rafraîchissement rotatif, réutilisation, révocation immédiate) sont dans
//! `auth_session_tests.rs` et `auth_refresh_tests.rs`.

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{AccessClaims, SelectionClaims, sign_access_token, sign_selection_ticket};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::state::{AppState, AuthConfig, ReadinessConfig};

fn etat_de_test() -> AppState {
    AppState {
        tenant_db: TenantDb::new(
            PgPoolOptions::new()
                .max_connections(1)
                // Échoue vite même si le port est filtré (sinon 504 du garde-fou).
                .acquire_timeout(Duration::from_millis(250))
                .connect_lazy("postgres://saas:saas@127.0.0.1:1/saas")
                .expect("pool paresseux"),
        ),
        readiness: ReadinessConfig::default(),
        metrics: std::sync::Arc::new(crate::metrics::Metrics::default()),
        mailer: std::sync::Arc::new(crate::mail::TransportJournal),
        auth: AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    }
}

async fn lire_json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, json)
}

fn requete(method: &str, uri: &str, jeton: Option<&str>, corps: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    let body = match corps {
        Some(corps) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(corps.to_string())
        }
        None => Body::empty(),
    };
    builder.body(body).expect("requête de test valide")
}

#[tokio::test]
async fn sans_jeton_valide_les_endpoints_proteges_refusent_401_generique() {
    let app = crate::build_app(etat_de_test());
    let maintenant = crate::session::maintenant_unix();
    let secret = AuthConfig::pour_tests().secret().to_vec();

    // Jeton d'accès bien signé mais avec un autre secret : refusé avant la base.
    let autre_secret = b"secret-d-un-autre-service-totalement-different-0123456789";
    let forge = sign_access_token(
        autre_secret,
        &AccessClaims {
            sub: Uuid::now_v7(),
            sid: Uuid::now_v7(),
            tenant_id: TenantId::new(),
            ver: 1,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 900,
        },
    );
    // Ticket de sélection utilisé comme jeton d'accès (type incorrect).
    let ticket = sign_selection_ticket(
        &secret,
        &SelectionClaims {
            sub: Uuid::now_v7(),
            empreinte: "0123456789abcdef".to_string(),
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 300,
        },
    );
    // Jeton d'accès expiré.
    let expire = sign_access_token(
        &secret,
        &AccessClaims {
            sub: Uuid::now_v7(),
            sid: Uuid::now_v7(),
            tenant_id: TenantId::new(),
            ver: 1,
            jti: Uuid::now_v7(),
            iat: maintenant - 3600,
            exp: maintenant - 1800,
        },
    );

    for jeton in [
        None,
        Some("pas-un-jeton"),
        Some("a.b.c"),
        Some(forge.as_str()),
        Some(ticket.as_str()),
        Some(expire.as_str()),
    ] {
        let route_revocation = format!("/api/v1/auth/sessions/{}", Uuid::now_v7());
        for (method, uri, corps) in [
            ("GET", "/api/v1/auth/session", None),
            ("GET", "/api/v1/auth/sessions", None),
            ("DELETE", route_revocation.as_str(), None),
            ("POST", "/api/v1/auth/sessions/revoke-others", None),
            (
                "POST",
                "/api/v1/auth/switch-tenant",
                Some(json!({ "tenant_id": Uuid::now_v7().to_string() })),
            ),
        ] {
            let reponse = app
                .clone()
                .oneshot(requete(method, uri, jeton, corps))
                .await
                .expect("réponse");
            let (status, json) = lire_json(reponse).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {uri} jeton {jeton:?} : {json}"
            );
            assert_eq!(json["code"], "SESSION_INVALID");
            assert_eq!(
                json["message"],
                "Votre session n'est pas valide. Connectez-vous à nouveau."
            );
            assert_eq!(json["details"], json!([]));
        }
    }
}

#[tokio::test]
async fn la_validation_des_corps_precede_toute_base_et_les_tickets_invalides_sont_refuses() {
    let app = crate::build_app(etat_de_test());
    let maintenant = crate::session::maintenant_unix();
    let secret = AuthConfig::pour_tests().secret().to_vec();

    // select-tenant : champs obligatoires et UUID invalide → 422.
    for (corps, details_attendus) in [
        (json!({}), 2),
        (json!({ "selection_ticket": "abc" }), 1),
        (json!({ "tenant_id": Uuid::now_v7().to_string() }), 1),
        (
            json!({ "selection_ticket": "abc", "tenant_id": "pas-un-uuid" }),
            1,
        ),
    ] {
        let reponse = app
            .clone()
            .oneshot(requete(
                "POST",
                "/api/v1/auth/select-tenant",
                None,
                Some(corps),
            ))
            .await
            .expect("réponse");
        let (status, json) = lire_json(reponse).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "corps : {json}");
        assert_eq!(json["code"], "VALIDATION_ERROR");
        assert_eq!(
            json["details"].as_array().map(Vec::len),
            Some(details_attendus),
            "corps : {json}"
        );
    }

    // Ticket malformé, signé avec un autre secret, expiré ou de type
    // access : 401 SELECTION_TICKET_INVALID avant toute requête en base.
    let autre_secret = b"secret-d-un-autre-service-totalement-different-0123456789";
    let ticket_autre_secret = sign_selection_ticket(
        autre_secret,
        &SelectionClaims {
            sub: Uuid::now_v7(),
            empreinte: "0123456789abcdef".to_string(),
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 300,
        },
    );
    let ticket_expire = sign_selection_ticket(
        &secret,
        &SelectionClaims {
            sub: Uuid::now_v7(),
            empreinte: "0123456789abcdef".to_string(),
            jti: Uuid::now_v7(),
            iat: maintenant - 600,
            exp: maintenant - 300,
        },
    );
    let jeton_acces = sign_access_token(
        &secret,
        &AccessClaims {
            sub: Uuid::now_v7(),
            sid: Uuid::now_v7(),
            tenant_id: TenantId::new(),
            ver: 1,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 900,
        },
    );
    for ticket in [
        "pas-un-ticket".to_string(),
        ticket_autre_secret,
        ticket_expire,
        jeton_acces,
    ] {
        let reponse = app
            .clone()
            .oneshot(requete(
                "POST",
                "/api/v1/auth/select-tenant",
                None,
                Some(json!({
                    "selection_ticket": ticket,
                    "tenant_id": Uuid::now_v7().to_string(),
                })),
            ))
            .await
            .expect("réponse");
        let (status, json) = lire_json(reponse).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(json["code"], "SELECTION_TICKET_INVALID");
        assert_eq!(
            json["message"],
            "Votre sélection a expiré. Reconnectez-vous."
        );
    }

    // switch-tenant : tenant_id manquant/invalide avec un jeton valide exige
    // la base pour valider la session ; le corps est ici testé sans jeton
    // (401) — la validation 422 est couverte avec PostgreSQL.
    let reponse = app
        .clone()
        .oneshot(requete(
            "POST",
            "/api/v1/auth/switch-tenant",
            None,
            Some(json!({})),
        ))
        .await
        .expect("réponse");
    assert_eq!(reponse.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn la_deconnexion_est_idempotente_sans_session_valide() {
    let app = crate::build_app(etat_de_test());
    let maintenant = crate::session::maintenant_unix();
    let autre_secret = b"secret-d-un-autre-service-totalement-different-0123456789";
    let forge = sign_access_token(
        autre_secret,
        &AccessClaims {
            sub: Uuid::now_v7(),
            sid: Uuid::now_v7(),
            tenant_id: TenantId::new(),
            ver: 1,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 900,
        },
    );

    for jeton in [None, Some("pas-un-jeton"), Some(forge.as_str())] {
        let reponse = app
            .clone()
            .oneshot(requete("POST", "/api/v1/auth/logout", jeton, None))
            .await
            .expect("réponse");
        assert_eq!(reponse.status(), StatusCode::NO_CONTENT);
    }
}

#[tokio::test]
async fn le_rafraichissement_valide_le_corps_et_le_format_avant_toute_base() {
    let app = crate::build_app(etat_de_test());

    // Champ obligatoire manquant ou vide → 422 VALIDATION_ERROR.
    for corps in [
        json!({}),
        json!({ "refresh_token": "" }),
        json!({ "refresh_token": "   " }),
        json!({ "refresh_token": 12345 }),
    ] {
        let reponse = app
            .clone()
            .oneshot(requete("POST", "/api/v1/auth/refresh", None, Some(corps)))
            .await
            .expect("réponse");
        let (status, json) = lire_json(reponse).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "corps : {json}");
        assert_eq!(json["code"], "VALIDATION_ERROR");
        assert_eq!(
            json["details"].as_array().map(Vec::len),
            Some(1),
            "corps : {json}"
        );
    }

    // Format invalide (mauvaise longueur, majuscules, non hexadécimal, JWT
    // utilisé comme jeton opaque) → 401 générique avant toute requête base.
    for jeton in [
        "trop-court".to_string(),
        "a".repeat(63),
        "a".repeat(65),
        "A".repeat(64),
        format!("{}z", "0".repeat(63)),
        sign_access_token(
            AuthConfig::pour_tests().secret(),
            &AccessClaims {
                sub: Uuid::now_v7(),
                sid: Uuid::now_v7(),
                tenant_id: TenantId::new(),
                ver: 1,
                jti: Uuid::now_v7(),
                iat: crate::session::maintenant_unix(),
                exp: crate::session::maintenant_unix() + 900,
            },
        ),
    ] {
        let reponse = app
            .clone()
            .oneshot(requete(
                "POST",
                "/api/v1/auth/refresh",
                None,
                Some(json!({ "refresh_token": jeton })),
            ))
            .await
            .expect("réponse");
        let (status, json) = lire_json(reponse).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "jeton : {json}");
        assert_eq!(json["code"], "SESSION_INVALID");
        assert_eq!(
            json["message"],
            "Votre session n'est pas valide. Connectez-vous à nouveau."
        );
        assert_eq!(json["details"], json!([]));
    }

    // Format valide : la requête atteint la base (pool de test injoignable,
    // donc erreur interne générique sans fuite).
    let reponse = app
        .oneshot(requete(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refresh_token": "a".repeat(64) })),
        ))
        .await
        .expect("réponse");
    let (status, json) = lire_json(reponse).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(json["code"], "INTERNAL_ERROR");
    assert_eq!(json["message"], "Une erreur interne est survenue.");
}
