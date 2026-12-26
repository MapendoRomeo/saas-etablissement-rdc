//! Suite de tests d'isolation croisée — vecteurs HTTP `path` et `payload`
//! (US-04-03, architecture § 6.6, PRD § 10).
//!
//! Aucun endpoint métier n'existe encore dans l'API (seuls `/health/*`,
//! `/version` et `/metrics`). Ce module monte un module HTTP **de test**
//! représentatif (`/isolation-test/memberships`) adossé à la table métier
//! réelle `tenant_memberships` et au wrapper `TenantDb`, et vérifie que :
//!
//! - un accès à l'identifiant d'une appartenance d'un autre tenant (chemin ou
//!   paramètre) retourne `404` avec un corps générique sans données ;
//! - un `tenant_id` forgé dans le payload (`POST`) retourne `403` sans créer de
//!   ligne ;
//! - un chemin forgé (traversée `..`, préfixe d'un autre tenant) retourne `404`
//!   sans données ;
//! - aucune réponse d'erreur ne contient d'identifiant, d'utilisateur ou de
//!   statut d'un autre tenant.
//!
//! Le module de test n'est compilé que pour les tests (`#[cfg(test)]`) et n'est
//! jamais monté dans `build_app`. Le rapport d'exécution est écrit dans le
//! répertoire désigné par `ISOLATION_REPORT_DIR` lorsqu'il est défini.

use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::metrics::Metrics;
use crate::state::{AppState, ReadinessConfig};

/// En-tête de test tenant lieu de session authentifiée : il porte le tenant du
/// contexte courant (jamais un tenant fourni dans le chemin ou le payload).
const HEADER_TENANT: &str = "x-test-tenant-id";

const APP_ROLE: &str = "app_rw";
/// Mot de passe éphémère du rôle applicatif pour les tests (jamais utilisé hors
/// base de test/CI par défaut).
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

fn tenant_du_contexte(headers: &HeaderMap) -> Option<TenantId> {
    headers
        .get(HEADER_TENANT)
        .and_then(|value| value.to_str().ok())?
        .trim()
        .parse::<TenantId>()
        .ok()
}

fn erreur_generique(status: StatusCode, code: &'static str) -> Response {
    (status, Json(json!({ "error": code }))).into_response()
}

fn erreur_interne() -> Response {
    erreur_generique(StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
}

/// `GET /isolation-test/memberships/{id}` : lecture d'une appartenance sous le
/// contexte du tenant courant uniquement.
async fn appartenance_par_id(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let Some(tenant) = tenant_du_contexte(&headers) else {
        return erreur_generique(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    let Ok(id) = Uuid::parse_str(&id) else {
        return erreur_generique(StatusCode::NOT_FOUND, "not_found");
    };
    let mut tx = match state.tenant_db.begin(tenant, None).await {
        Ok(tx) => tx,
        Err(_) => return erreur_interne(),
    };
    let resultat: Result<Option<(Uuid, Uuid, String)>, sqlx::Error> =
        sqlx::query_as("SELECT id, user_id, status FROM tenant_memberships WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await;
    let _ = tx.rollback().await;
    match resultat {
        Ok(Some((id, user_id, status))) => (
            StatusCode::OK,
            Json(json!({ "id": id, "user_id": user_id, "status": status })),
        )
            .into_response(),
        Ok(None) => erreur_generique(StatusCode::NOT_FOUND, "not_found"),
        Err(_) => erreur_interne(),
    }
}

/// `POST /isolation-test/memberships` : création dans le tenant du contexte ;
/// un `tenant_id` différent dans le payload est refusé (`403`).
async fn creer_appartenance(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let Some(tenant) = tenant_du_contexte(&headers) else {
        return erreur_generique(StatusCode::UNAUTHORIZED, "unauthorized");
    };
    let Some(tenant_payload) = payload
        .get("tenant_id")
        .and_then(Value::as_str)
        .and_then(|raw| raw.parse::<TenantId>().ok())
    else {
        return erreur_generique(StatusCode::BAD_REQUEST, "bad_request");
    };
    let Some(user_id) = payload
        .get("user_id")
        .and_then(Value::as_str)
        .and_then(|raw| raw.parse::<Uuid>().ok())
    else {
        return erreur_generique(StatusCode::BAD_REQUEST, "bad_request");
    };
    // Un tenant_id forgé dans le payload ne fait jamais autorité.
    if tenant_payload != tenant {
        return erreur_generique(StatusCode::FORBIDDEN, "forbidden");
    }
    let mut tx = match state.tenant_db.begin(tenant, None).await {
        Ok(tx) => tx,
        Err(_) => return erreur_interne(),
    };
    let id = Uuid::now_v7();
    let insertion = sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
         VALUES ($1, $2, $3, 'invited')",
    )
    .bind(id)
    .bind(tenant.as_uuid())
    .bind(user_id)
    .execute(&mut *tx)
    .await;
    match insertion {
        Ok(_) => {
            if tx.commit().await.is_err() {
                return erreur_interne();
            }
            (StatusCode::CREATED, Json(json!({ "id": id }))).into_response()
        }
        Err(_) => {
            let _ = tx.rollback().await;
            erreur_interne()
        }
    }
}

/// Routeur de test représentatif d'un module métier exposé.
fn route_isolation(state: AppState) -> Router {
    Router::new()
        .route("/isolation-test/memberships/{id}", get(appartenance_par_id))
        .route("/isolation-test/memberships", post(creer_appartenance))
        .with_state(state)
}

fn ecrire_rapport(nom_fichier: &str, contenu: &str) {
    let Ok(dir) = std::env::var("ISOLATION_REPORT_DIR") else {
        return;
    };
    let dir = dir.trim();
    if dir.is_empty() {
        return;
    }
    let chemin = Path::new(dir).join(nom_fichier);
    let resultat = chemin
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&chemin, contenu));
    if let Err(err) = resultat {
        eprintln!(
            "avertissement : rapport d'isolation non écrit dans {} : {err}",
            chemin.display()
        );
    }
}

async fn corps_texte(response: Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    String::from_utf8(bytes.to_vec()).expect("corps UTF-8")
}

fn requete(
    method: &str,
    uri: &str,
    tenant: &str,
    body: Option<Value>,
) -> Request<axum::body::Body> {
    let mut builder = axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header(HEADER_TENANT, tenant);
    let body = match body {
        Some(json) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            axum::body::Body::from(json.to_string())
        }
        None => axum::body::Body::empty(),
    };
    builder.body(body).expect("requête de test valide")
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_routes_exposees_ne_fuient_pas_entre_tenants() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL");

    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("connexion PostgreSQL (rôle admin)");
    // Sérialise migrations et `ALTER ROLE app_rw` avec les autres tests
    // PostgreSQL du binaire (voir `crate::test_support`).
    let garde_provisionnement = crate::test_support::verrouiller_provisionnement().await;
    sqlx::migrate!("../../migrations")
        .run(&admin)
        .await
        .expect("application des migrations");
    sqlx::query("ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_test_password'")
        .execute(&admin)
        .await
        .expect("provisionnement du mot de passe de test de app_rw");

    let options = PgConnectOptions::from_str(&database_url)
        .expect("DATABASE_URL invalide")
        .username(APP_ROLE)
        .password(APP_ROLE_TEST_PASSWORD);
    let app_pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .expect("connexion PostgreSQL avec le rôle applicatif app_rw");
    drop(garde_provisionnement);
    let state = AppState {
        tenant_db: TenantDb::new(app_pool),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer: Arc::new(crate::mail::TransportJournal),
        auth: crate::state::AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    let app = crate::build_app(state.clone()).merge(route_isolation(state));

    // Jeu de données : deux tenants, trois utilisateurs, deux appartenances.
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let user_a = Uuid::now_v7();
    let user_b = Uuid::now_v7();
    let user_c = Uuid::now_v7();
    let membership_a = Uuid::now_v7();
    let membership_b = Uuid::now_v7();
    for (tenant, suffix) in [(tenant_a, "a"), (tenant_b, "b")] {
        sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
            .bind(tenant.as_uuid())
            .bind(format!("http-{suffix}-{}", tenant.as_uuid().simple()))
            .bind(format!("Tenant HTTP {suffix}"))
            .execute(&admin)
            .await?;
    }
    for (user, suffix) in [(user_a, "a"), (user_b, "b"), (user_c, "c")] {
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, status)
             VALUES ($1, $2, 'test-hash', 'active')",
        )
        .bind(user)
        .bind(format!(
            "http-{suffix}-{}@example.rdc",
            Uuid::now_v7().simple()
        ))
        .execute(&admin)
        .await?;
    }
    for (membership, tenant, user, user_status) in [
        (membership_a, tenant_a, user_a, "active"),
        (membership_b, tenant_b, user_b, "active"),
    ] {
        sqlx::query(
            "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(membership)
        .bind(tenant.as_uuid())
        .bind(user)
        .bind(user_status)
        .execute(&admin)
        .await?;
    }

    let tenant_a_texte = tenant_a.to_string();
    let tenant_b_texte = tenant_b.to_string();
    let mut preuves: Vec<(&str, String)> = Vec::new();

    // 1. Sans contexte tenant : 401 sans données.
    let sans_contexte = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/isolation-test/memberships/{membership_a}"))
                .body(axum::body::Body::empty())?,
        )
        .await?;
    assert_eq!(sans_contexte.status(), StatusCode::UNAUTHORIZED);
    let corps = corps_texte(sans_contexte).await;
    assert_eq!(corps, r#"{"error":"unauthorized"}"#);
    preuves.push((
        "path",
        "GET sans en-tête de tenant → 401 `unauthorized` sans données".to_string(),
    ));

    // 2. Son propre identifiant : 200 avec les données du tenant courant.
    let propre = app
        .clone()
        .oneshot(requete(
            "GET",
            &format!("/isolation-test/memberships/{membership_a}"),
            &tenant_a_texte,
            None,
        ))
        .await?;
    assert_eq!(propre.status(), StatusCode::OK);
    let json: Value = serde_json::from_str(&corps_texte(propre).await)?;
    assert_eq!(json["id"], membership_a.to_string());
    assert_eq!(json["user_id"], user_a.to_string());

    // 3. `path` : identifiant d'un autre tenant → 404 générique, aucune donnée
    //    de l'autre tenant dans la réponse.
    let croise = app
        .clone()
        .oneshot(requete(
            "GET",
            &format!("/isolation-test/memberships/{membership_b}"),
            &tenant_a_texte,
            None,
        ))
        .await?;
    assert_eq!(croise.status(), StatusCode::NOT_FOUND);
    let corps = corps_texte(croise).await;
    assert_eq!(corps, r#"{"error":"not_found"}"#);
    for interdit in [
        membership_b.to_string(),
        user_b.to_string(),
        "active".to_string(),
        tenant_b_texte.clone(),
    ] {
        assert!(
            !corps.contains(&interdit),
            "la réponse 404 divulgue une donnée du tenant B : {interdit}"
        );
    }
    preuves.push((
        "path",
        "GET id du tenant B sous contexte A → 404 `not_found` sans données".to_string(),
    ));

    // 4. `path` forgé : traversée ou préfixe d'un autre tenant → 404 ou 401,
    //    jamais de données.
    for chemin in [
        format!("/isolation-test/memberships/..%2f..%2ftenants%2f{tenant_b_texte}"),
        format!("/isolation-test/memberships/tenants%2f{tenant_b_texte}%2f{membership_b}"),
        format!("/isolation-test/tenants/{tenant_b_texte}/memberships/{membership_b}"),
        "/isolation-test/memberships/".to_string(),
    ] {
        let reponse = app
            .clone()
            .oneshot(requete("GET", &chemin, &tenant_a_texte, None))
            .await?;
        let status = reponse.status();
        let corps = corps_texte(reponse).await;
        assert!(
            status == StatusCode::NOT_FOUND || status == StatusCode::UNAUTHORIZED,
            "chemin forgé {chemin} → statut inattendu {status}"
        );
        for interdit in [membership_b.to_string(), user_b.to_string()] {
            assert!(
                !corps.contains(&interdit),
                "le chemin forgé {chemin} divulgue une donnée du tenant B : {interdit}"
            );
        }
    }
    preuves.push((
        "path",
        "chemins forgés (traversée `..`, préfixe d'un autre tenant, segment vide) → 404/401 sans données"
            .to_string(),
    ));

    // 5. `payload` : tenant_id d'un autre tenant → 403 générique, aucune ligne
    //    créée.
    let forge = app
        .clone()
        .oneshot(requete(
            "POST",
            "/isolation-test/memberships",
            &tenant_a_texte,
            Some(json!({
                "tenant_id": tenant_b_texte,
                "user_id": user_c.to_string(),
            })),
        ))
        .await?;
    assert_eq!(forge.status(), StatusCode::FORBIDDEN);
    let corps = corps_texte(forge).await;
    assert_eq!(corps, r#"{"error":"forbidden"}"#);
    for interdit in [membership_b.to_string(), user_b.to_string()] {
        assert!(!corps.contains(&interdit), "réponse 403 : {corps}");
    }
    let lignes_forgees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_memberships WHERE user_id = $1")
            .bind(user_c)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        lignes_forgees, 0,
        "aucune ligne ne doit être créée pour un tenant_id forgé"
    );
    preuves.push((
        "payload",
        "POST avec tenant_id du tenant B sous contexte A → 403 `forbidden`, aucune ligne créée"
            .to_string(),
    ));

    // 6. Payload sans tenant_id ou avec un UUID invalide → 400 ; payload
    //    conforme → 201 dans le tenant courant.
    for payload in [
        json!({ "user_id": user_c.to_string() }),
        json!({ "tenant_id": "tenant-forge", "user_id": user_c.to_string() }),
        json!({ "tenant_id": tenant_a_texte, "user_id": "pas-un-uuid" }),
    ] {
        let invalide = app
            .clone()
            .oneshot(requete(
                "POST",
                "/isolation-test/memberships",
                &tenant_a_texte,
                Some(payload),
            ))
            .await?;
        assert_eq!(invalide.status(), StatusCode::BAD_REQUEST);
    }
    let valide = app
        .clone()
        .oneshot(requete(
            "POST",
            "/isolation-test/memberships",
            &tenant_a_texte,
            Some(json!({
                "tenant_id": tenant_a_texte,
                "user_id": user_c.to_string(),
            })),
        ))
        .await?;
    assert_eq!(valide.status(), StatusCode::CREATED);
    let json: Value = serde_json::from_str(&corps_texte(valide).await)?;
    let creee = Uuid::parse_str(json["id"].as_str().expect("id créé"))?;
    let tenant_cree: (Uuid,) =
        sqlx::query_as("SELECT tenant_id FROM tenant_memberships WHERE id = $1")
            .bind(creee)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        tenant_cree.0,
        tenant_a.as_uuid(),
        "la ligne créée appartient au tenant du contexte"
    );
    // Invisible depuis le tenant B.
    let invisible_b = app
        .clone()
        .oneshot(requete(
            "GET",
            &format!("/isolation-test/memberships/{creee}"),
            &tenant_b_texte,
            None,
        ))
        .await?;
    assert_eq!(invisible_b.status(), StatusCode::NOT_FOUND);
    preuves.push((
        "payload",
        "payload sans tenant_id/tenant invalide → 400 ; payload conforme → 201 dans le tenant courant, invisible du tenant B"
            .to_string(),
    ));

    // Rapport d'exécution lisible (artefact CI).
    let mut rapport = String::from(
        "# Rapport d'exécution — isolation croisée (HTTP : path, payload, 404/403)\n\n\
         | Code vecteur | Preuve |\n|---|---|\n",
    );
    for (vecteur, preuve) in &preuves {
        rapport.push_str(&format!("| `{vecteur}` | {preuve} |\n"));
    }
    ecrire_rapport("cross-tenant-isolation-http.md", &rapport);

    Ok(())
}
