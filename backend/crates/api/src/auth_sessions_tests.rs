//! Tests d'intégration HTTP de la liste et de la révocation des appareils
//! (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre les critères d'acceptation :
//! - la liste affiche date, appareil, agent, adresse IP et dernière activité
//!   des sessions actives de l'utilisateur connecté (et de lui seul, même avec
//!   un autre utilisateur dans le même établissement) ;
//! - la révocation d'une session ou de toutes les autres prend effet
//!   immédiatement (jeton d'accès et jeton de rafraîchissement refusés) ;
//! - une session d'un autre utilisateur n'est jamais révoquée par erreur et
//!   son existence n'est pas révélée (`204`) ;
//! - chaque révocation est auditée (`iam.session_revoked`) sans jeton brut ;
//! - l'agent utilisateur est borné à 512 caractères et l'adresse IP invalide
//!   est ignorée sans bloquer la connexion.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{hash_password, hash_token};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::metrics::Metrics;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_SESSION: &str = "/api/v1/auth/session";
const CHEMIN_SESSIONS: &str = "/api/v1/auth/sessions";
const CHEMIN_REVOQUER_AUTRES: &str = "/api/v1/auth/sessions/revoke-others";
const CHEMIN_RAFRAICHISSEMENT: &str = "/api/v1/auth/refresh";
const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

const AGENT_CHROME_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const AGENT_SAFARI_IOS: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) \
     AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const AGENT_FIREFOX_LINUX: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:130.0) Gecko/20100101 Firefox/130.0";

struct Contexte {
    admin: sqlx::PgPool,
    app: axum::Router,
}

async fn preparer_contexte() -> anyhow::Result<Contexte> {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL");
    let admin = PgPoolOptions::new()
        .max_connections(2)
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
        auth: AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    Ok(Contexte {
        admin,
        app: crate::build_app(state),
    })
}

async fn lire_json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, json)
}

async fn executer(app: &axum::Router, requete: Request<Body>) -> Response {
    app.clone().oneshot(requete).await.expect("réponse")
}

async fn post_json(
    app: &axum::Router,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method("POST").uri(uri);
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
    let reponse = executer(app, builder.body(body).expect("requête de test valide")).await;
    lire_json(reponse).await
}

async fn get_json(app: &axum::Router, uri: &str, jeton: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method("GET").uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    let reponse = executer(
        app,
        builder.body(Body::empty()).expect("requête de test valide"),
    )
    .await;
    lire_json(reponse).await
}

async fn supprimer(app: &axum::Router, uri: &str, jeton: Option<&str>) -> StatusCode {
    let mut builder = Request::builder().method("DELETE").uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    executer(
        app,
        builder.body(Body::empty()).expect("requête de test valide"),
    )
    .await
    .status()
}

async fn tenter_connexion_avec_entetes(
    app: &axum::Router,
    email: &str,
    mot_de_passe: &str,
    agent: Option<&str>,
    x_forwarded_for: Option<&str>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(CHEMIN_CONNEXION)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(agent) = agent {
        builder = builder.header(header::USER_AGENT, agent);
    }
    if let Some(xff) = x_forwarded_for {
        builder = builder.header("x-forwarded-for", xff);
    }
    let corps = json!({ "email": email, "password": mot_de_passe });
    let reponse = executer(
        app,
        builder
            .body(Body::from(corps.to_string()))
            .expect("requête de test valide"),
    )
    .await;
    lire_json(reponse).await
}

async fn creer_tenant(admin: &sqlx::PgPool, code: String, nom: &str) -> anyhow::Result<TenantId> {
    let tenant = TenantId::new();
    sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
        .bind(tenant.as_uuid())
        .bind(code)
        .bind(nom)
        .execute(admin)
        .await?;
    Ok(tenant)
}

async fn creer_utilisateur(
    admin: &sqlx::PgPool,
    email: &str,
    mot_de_passe: &str,
) -> anyhow::Result<Uuid> {
    let user_id = Uuid::now_v7();
    let hash = hash_password(mot_de_passe).map_err(anyhow::Error::msg)?;
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, 'active')",
    )
    .bind(user_id)
    .bind(email)
    .bind(hash)
    .execute(admin)
    .await?;
    Ok(user_id)
}

async fn creer_appartenance(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    user_id: Uuid,
) -> anyhow::Result<Uuid> {
    let membership_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships
             (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', false, now())",
    )
    .bind(membership_id)
    .bind(tenant.as_uuid())
    .bind(user_id)
    .execute(admin)
    .await?;
    Ok(membership_id)
}

async fn evenements_audit(
    admin: &sqlx::PgPool,
    tenant_id: Uuid,
    user_id: Uuid,
) -> anyhow::Result<Vec<(String, Value)>> {
    let lignes: Vec<(String, String)> = sqlx::query_as(
        "SELECT action, metadata::text
         FROM audit_events
         WHERE tenant_id = $1 AND metadata->>'user_id' = $2
         ORDER BY created_at, id",
    )
    .bind(tenant_id)
    .bind(user_id.to_string())
    .fetch_all(admin)
    .await?;
    Ok(lignes
        .into_iter()
        .map(|(action, metadata)| {
            let json = serde_json::from_str(&metadata).expect("métadonnées JSON valides");
            (action, json)
        })
        .collect())
}

async fn liste_sessions(app: &axum::Router, jeton: &str) -> Vec<Value> {
    let (status, corps) = get_json(app, CHEMIN_SESSIONS, Some(jeton)).await;
    assert_eq!(status, StatusCode::OK, "corps : {corps}");
    corps["sessions"]
        .as_array()
        .expect("sessions doit être un tableau")
        .clone()
}

fn session_par_id<'a>(sessions: &'a [Value], id: &str) -> &'a Value {
    sessions
        .iter()
        .find(|session| session["id"] == id)
        .unwrap_or_else(|| panic!("session {id} absente de la liste : {sessions:?}"))
}

async fn session_refusee(app: &axum::Router, jeton: &str) {
    let (status, corps) = get_json(app, CHEMIN_SESSION, Some(jeton)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "corps : {corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");
}

async fn rafraichissement_refuse(app: &axum::Router, refresh_token: &str) {
    let (status, corps) = post_json(
        app,
        CHEMIN_RAFRAICHISSEMENT,
        None,
        Some(json!({ "refresh_token": refresh_token })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "corps : {corps}");
    assert_eq!(corps["code"], "SESSION_INVALID");
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_liste_affiche_les_sessions_de_l_utilisateur_avec_appareil_et_activite()
-> anyhow::Result<()> {
    let Contexte { admin, app } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(&admin, format!("appareils-a-{suffixe}"), "Alpha Appareils").await?;
    let mot_de_passe = "MotDePasseAppareils2026";
    let email_a = format!("appareils-a-{suffixe}@example.rdc");
    let email_b = format!("appareils-b-{suffixe}@example.rdc");
    let user_a = creer_utilisateur(&admin, &email_a, mot_de_passe).await?;
    let user_b = creer_utilisateur(&admin, &email_b, mot_de_passe).await?;
    creer_appartenance(&admin, tenant, user_a).await?;
    creer_appartenance(&admin, tenant, user_b).await?;

    // Deux connexions de A sur des appareils distincts, une connexion de B.
    let (status, connexion_a1) = tenter_connexion_avec_entetes(
        &app,
        &email_a,
        mot_de_passe,
        Some(AGENT_CHROME_WINDOWS),
        Some("203.0.113.10, 10.0.0.1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {connexion_a1}");
    let token_a1 = connexion_a1["access_token"]
        .as_str()
        .expect("jeton")
        .to_string();
    let refresh_a1 = connexion_a1["refresh_token"]
        .as_str()
        .expect("jeton")
        .to_string();

    let (status, connexion_a2) = tenter_connexion_avec_entetes(
        &app,
        &email_a,
        mot_de_passe,
        Some(AGENT_SAFARI_IOS),
        Some("198.51.100.23"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {connexion_a2}");
    let token_a2 = connexion_a2["access_token"]
        .as_str()
        .expect("jeton")
        .to_string();

    let (status, connexion_b) = tenter_connexion_avec_entetes(
        &app,
        &email_b,
        mot_de_passe,
        Some(AGENT_FIREFOX_LINUX),
        Some("192.0.2.50"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {connexion_b}");
    let token_b = connexion_b["access_token"]
        .as_str()
        .expect("jeton")
        .to_string();

    // La liste de A ne contient que ses deux sessions, avec tous les champs.
    let sessions_a = liste_sessions(&app, &token_a1).await;
    assert_eq!(sessions_a.len(), 2, "sessions : {sessions_a:?}");
    for session in &sessions_a {
        assert!(session["id"].as_str().is_some());
        assert!(session["current"].is_boolean());
        assert!(
            session["device"]
                .as_str()
                .is_some_and(|valeur| !valeur.is_empty())
        );
        assert!(session["agent"].is_string());
        for champ in ["created_at", "last_activity_at", "expires_at"] {
            let valeur = session[champ].as_str().expect("horodatage texte");
            assert!(
                valeur.len() == 20 && valeur.ends_with('Z'),
                "{champ} : {valeur}"
            );
        }
        assert_eq!(session["tenant"]["tenant_id"], tenant.as_uuid().to_string());
        assert_eq!(session["tenant"]["tenant_name"], "Alpha Appareils");
        assert!(session["tenant"]["membership_id"].is_string());
    }

    let session_chrome = sessions_a
        .iter()
        .find(|session| session["device"] == "Chrome · Windows")
        .expect("session Chrome · Windows");
    assert_eq!(session_chrome["current"], true);
    assert_eq!(session_chrome["agent"], AGENT_CHROME_WINDOWS);
    assert_eq!(session_chrome["ip_address"], "203.0.113.10");
    let id_chrome = session_chrome["id"].as_str().expect("id").to_string();

    let session_safari = sessions_a
        .iter()
        .find(|session| session["device"] == "Safari · iOS")
        .expect("session Safari · iOS");
    assert_eq!(session_safari["current"], false);
    assert_eq!(session_safari["agent"], AGENT_SAFARI_IOS);
    assert_eq!(session_safari["ip_address"], "198.51.100.23");
    let id_safari = session_safari["id"].as_str().expect("id").to_string();

    // Aucune session de B (Firefox · Linux) ni jeton brut dans la réponse.
    assert!(
        sessions_a
            .iter()
            .all(|session| session["device"] != "Firefox · Linux")
    );
    let texte_liste = serde_json::to_string(&sessions_a).expect("sérialisation");
    assert!(!texte_liste.contains(&token_a1));
    assert!(!texte_liste.contains(&token_a2));
    assert!(!texte_liste.contains(&token_b));
    assert!(!texte_liste.contains(&refresh_a1));

    // Depuis l'autre session, l'indicateur « courante » suit le jeton utilisé.
    let sessions_a2 = liste_sessions(&app, &token_a2).await;
    assert_eq!(session_par_id(&sessions_a2, &id_safari)["current"], true);
    assert_eq!(session_par_id(&sessions_a2, &id_chrome)["current"], false);

    // La liste de B ne montre que sa session.
    let sessions_b = liste_sessions(&app, &token_b).await;
    assert_eq!(sessions_b.len(), 1, "sessions B : {sessions_b:?}");
    assert_eq!(sessions_b[0]["device"], "Firefox · Linux");
    assert_eq!(sessions_b[0]["ip_address"], "192.0.2.50");
    assert_eq!(sessions_b[0]["current"], true);

    // Colonnes stockées en base : IP validée, agent, hachage du jeton.
    let (ip_stockee, agent_stocke, hash_stocke): (Option<String>, Option<String>, String) =
        sqlx::query_as(
            "SELECT host(ip_address), user_agent, refresh_token_hash
             FROM sessions WHERE id = $1",
        )
        .bind(Uuid::parse_str(&id_chrome).expect("uuid"))
        .fetch_one(&admin)
        .await?;
    assert_eq!(ip_stockee.as_deref(), Some("203.0.113.10"));
    assert_eq!(agent_stocke.as_deref(), Some(AGENT_CHROME_WINDOWS));
    assert_eq!(hash_stocke, hash_token(&refresh_a1));

    // Les espaces internes de l'agent exemple sont conservés tels quels : la
    // valeur affichée correspond à l'en-tête normalisé.
    assert_eq!(
        agent_stocke.as_deref().map(str::trim),
        Some(AGENT_CHROME_WINDOWS)
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_revocation_prend_effet_immediatement_et_est_auditee() -> anyhow::Result<()> {
    let Contexte { admin, app } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("appareils-r-{suffixe}"),
        "Révocation Appareils",
    )
    .await?;
    let mot_de_passe = "MotDePasseRevocation2026";
    let email_a = format!("revocation-a-{suffixe}@example.rdc");
    let email_b = format!("revocation-b-{suffixe}@example.rdc");
    let user_a = creer_utilisateur(&admin, &email_a, mot_de_passe).await?;
    let user_b = creer_utilisateur(&admin, &email_b, mot_de_passe).await?;
    creer_appartenance(&admin, tenant, user_a).await?;
    creer_appartenance(&admin, tenant, user_b).await?;

    let (status, c1) = tenter_connexion_avec_entetes(
        &app,
        &email_a,
        mot_de_passe,
        Some(AGENT_CHROME_WINDOWS),
        Some("203.0.113.10"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {c1}");
    let token_1 = c1["access_token"].as_str().expect("jeton").to_string();
    let refresh_1 = c1["refresh_token"].as_str().expect("jeton").to_string();

    let (status, c2) = tenter_connexion_avec_entetes(
        &app,
        &email_a,
        mot_de_passe,
        Some(AGENT_SAFARI_IOS),
        Some("198.51.100.23"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {c2}");
    let token_2 = c2["access_token"].as_str().expect("jeton").to_string();
    let refresh_2 = c2["refresh_token"].as_str().expect("jeton").to_string();

    let (status, cb) = tenter_connexion_avec_entetes(
        &app,
        &email_b,
        mot_de_passe,
        Some(AGENT_FIREFOX_LINUX),
        Some("192.0.2.50"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {cb}");
    let token_b = cb["access_token"].as_str().expect("jeton").to_string();
    let id_b = liste_sessions(&app, &token_b).await[0]["id"]
        .as_str()
        .expect("id session B")
        .to_string();

    let sessions = liste_sessions(&app, &token_1).await;
    let id_1 = sessions
        .iter()
        .find(|session| session["current"] == true)
        .expect("session courante")
        .get("id")
        .and_then(Value::as_str)
        .expect("id")
        .to_string();
    let id_2 = sessions
        .iter()
        .find(|session| session["current"] == false)
        .expect("session non courante")
        .get("id")
        .and_then(Value::as_str)
        .expect("id")
        .to_string();

    // 1. Révocation d'une session précise : 204 puis effet immédiat.
    let statut = supprimer(&app, &format!("{CHEMIN_SESSIONS}/{id_2}"), Some(&token_1)).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);

    let (statut_db, raison_db, version_db): (String, Option<String>, i64) =
        sqlx::query_as("SELECT status, revoked_reason, version FROM sessions WHERE id = $1")
            .bind(Uuid::parse_str(&id_2).expect("uuid"))
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_db, "revoked");
    assert_eq!(raison_db.as_deref(), Some("user_revoked"));
    assert_eq!(version_db, 2);

    session_refusee(&app, &token_2).await;
    rafraichissement_refuse(&app, &refresh_2).await;
    let (statut_liste, _) = get_json(&app, CHEMIN_SESSIONS, Some(&token_2)).await;
    assert_eq!(statut_liste, StatusCode::UNAUTHORIZED);

    let sessions_restantes = liste_sessions(&app, &token_1).await;
    assert_eq!(
        sessions_restantes.len(),
        1,
        "sessions : {sessions_restantes:?}"
    );
    assert_eq!(sessions_restantes[0]["id"], id_1.as_str());
    assert_eq!(sessions_restantes[0]["current"], true);

    let audit_apres_revocation = evenements_audit(&admin, tenant.as_uuid(), user_a).await?;
    let evenements_revocation: Vec<&Value> = audit_apres_revocation
        .iter()
        .filter(|(action, metadata)| {
            action == "iam.session_revoked" && metadata["session_id"] == id_2.as_str()
        })
        .map(|(_, metadata)| metadata)
        .collect();
    assert_eq!(
        evenements_revocation.len(),
        1,
        "audit : {audit_apres_revocation:?}"
    );
    assert_eq!(evenements_revocation[0]["reason"], "user_revoked");
    assert_eq!(evenements_revocation[0]["via"], "account_sessions");
    assert_eq!(evenements_revocation[0]["user_id"], user_a.to_string());

    // Idempotence : une seconde révocation de la même session ne ré-audite pas.
    let statut = supprimer(&app, &format!("{CHEMIN_SESSIONS}/{id_2}"), Some(&token_1)).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let audit_idempotent = evenements_audit(&admin, tenant.as_uuid(), user_a).await?;
    let nombre_audits = audit_idempotent
        .iter()
        .filter(|(action, metadata)| {
            action == "iam.session_revoked" && metadata["session_id"] == id_2.as_str()
        })
        .count();
    assert_eq!(nombre_audits, 1);

    // 2. Tentative de A contre la session de B : 204 sans effet sur B.
    let statut = supprimer(&app, &format!("{CHEMIN_SESSIONS}/{id_b}"), Some(&token_1)).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let (statut_b, _) = get_json(&app, CHEMIN_SESSION, Some(&token_b)).await;
    assert_eq!(statut_b, StatusCode::OK);
    let statut_db_b: String = sqlx::query_scalar("SELECT status FROM sessions WHERE id = $1")
        .bind(Uuid::parse_str(&id_b).expect("uuid"))
        .fetch_one(&admin)
        .await?;
    assert_eq!(statut_db_b, "active");
    assert_eq!(liste_sessions(&app, &token_b).await.len(), 1);

    // 3. Identifiant malformé : 404 SESSION_NOT_FOUND.
    let (statut, corps) = {
        let requete = Request::builder()
            .method("DELETE")
            .uri(format!("{CHEMIN_SESSIONS}/pas-un-uuid"))
            .header(header::AUTHORIZATION, format!("Bearer {token_1}"))
            .body(Body::empty())
            .expect("requête de test valide");
        lire_json(executer(&app, requete).await).await
    };
    assert_eq!(statut, StatusCode::NOT_FOUND, "corps : {corps}");
    assert_eq!(corps["code"], "SESSION_NOT_FOUND");

    // 4. « Toutes les autres sessions » : une troisième connexion de A est
    // révoquée tandis que la session courante reste active.
    let (status, c3) = tenter_connexion_avec_entetes(
        &app,
        &email_a,
        mot_de_passe,
        Some(AGENT_FIREFOX_LINUX),
        Some("192.0.2.77"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {c3}");
    let token_3 = c3["access_token"].as_str().expect("jeton").to_string();
    let refresh_3 = c3["refresh_token"].as_str().expect("jeton").to_string();

    let (statut, corps) = post_json(&app, CHEMIN_REVOQUER_AUTRES, Some(&token_1), None).await;
    assert_eq!(statut, StatusCode::OK, "corps : {corps}");
    assert_eq!(corps["revoked_count"], 1);

    let (statut_db, raison_db, version_db): (String, Option<String>, i64) = sqlx::query_as(
        "SELECT status, revoked_reason, version FROM sessions
         WHERE user_id = $1 AND revoked_reason = 'user_revoked_others'
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(user_a)
    .fetch_one(&admin)
    .await?;
    assert_eq!(statut_db, "revoked");
    assert_eq!(raison_db.as_deref(), Some("user_revoked_others"));
    assert_eq!(version_db, 2);

    session_refusee(&app, &token_3).await;
    rafraichissement_refuse(&app, &refresh_3).await;
    let (statut_courante, _) = get_json(&app, CHEMIN_SESSION, Some(&token_1)).await;
    assert_eq!(statut_courante, StatusCode::OK);

    let audit_apres_autres = evenements_audit(&admin, tenant.as_uuid(), user_a).await?;
    let evenement_autres = audit_apres_autres
        .iter()
        .find(|(action, metadata)| {
            action == "iam.session_revoked"
                && metadata["reason"] == "user_revoked_others"
                && metadata["user_id"] == json!(user_a.to_string())
        })
        .unwrap_or_else(|| panic!("audit révocation des autres absent : {audit_apres_autres:?}"));
    assert_eq!(evenement_autres.1["current_session_id"], id_1.as_str());
    assert_eq!(evenement_autres.1["via"], "account_sessions");

    // Seconde invocation : plus rien à révoquer.
    let (statut, corps) = post_json(&app, CHEMIN_REVOQUER_AUTRES, Some(&token_1), None).await;
    assert_eq!(statut, StatusCode::OK, "corps : {corps}");
    assert_eq!(corps["revoked_count"], 0);

    // 5. Révocation de la session courante elle-même : prise en compte immédiate.
    let statut = supprimer(&app, &format!("{CHEMIN_SESSIONS}/{id_1}"), Some(&token_1)).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    session_refusee(&app, &token_1).await;

    // Une nouvelle connexion repart d'une liste ne contenant que la nouvelle session.
    let (status, c4) = tenter_connexion_avec_entetes(
        &app,
        &email_a,
        mot_de_passe,
        Some(AGENT_CHROME_WINDOWS),
        Some("203.0.113.10"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {c4}");
    let token_4 = c4["access_token"].as_str().expect("jeton").to_string();
    let sessions_finales = liste_sessions(&app, &token_4).await;
    assert_eq!(sessions_finales.len(), 1, "sessions : {sessions_finales:?}");
    assert_eq!(sessions_finales[0]["current"], true);

    // Aucun événement d'audit ni réponse ne contient de jeton brut.
    let tous_audits = evenements_audit(&admin, tenant.as_uuid(), user_a).await?;
    let texte_audits = serde_json::to_string(&tous_audits).expect("sérialisation");
    for jeton in [
        &token_1, &token_2, &token_3, &token_4, &refresh_1, &refresh_2, &refresh_3,
    ] {
        assert!(!texte_audits.contains(jeton.as_str()));
    }

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_entetes_d_appareil_sont_bornes_et_les_valeurs_invalides_ignorees() -> anyhow::Result<()>
{
    let Contexte { admin, app } = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(&admin, format!("appareils-b-{suffixe}"), "Bornes Appareils").await?;
    let mot_de_passe = "MotDePasseBornes2026";
    let email = format!("bornes-{suffixe}@example.rdc");
    let user = creer_utilisateur(&admin, &email, mot_de_passe).await?;
    creer_appartenance(&admin, tenant, user).await?;

    // Agent très long (1000 caractères) et X-Forwarded-For invalide.
    let agent_long = format!("Chrome/131.0 {}", "x".repeat(1000));
    let (status, connexion) = tenter_connexion_avec_entetes(
        &app,
        &email,
        mot_de_passe,
        Some(&agent_long),
        Some("pas-une-ip"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {connexion}");
    let token = connexion["access_token"]
        .as_str()
        .expect("jeton")
        .to_string();

    let sessions = liste_sessions(&app, &token).await;
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["ip_address"], Value::Null);
    assert_eq!(sessions[0]["device"], "Chrome");
    let agent_liste = sessions[0]["agent"].as_str().expect("agent tronqué");
    assert_eq!(agent_liste.chars().count(), 512);

    // Sans User-Agent ni en-tête de proxy : session créée, appareil inconnu.
    let (status, connexion_2) =
        tenter_connexion_avec_entetes(&app, &email, mot_de_passe, None, None).await;
    assert_eq!(status, StatusCode::OK, "corps : {connexion_2}");
    let token_2 = connexion_2["access_token"]
        .as_str()
        .expect("jeton")
        .to_string();
    let sessions_2 = liste_sessions(&app, &token_2).await;
    let inconnue = sessions_2
        .iter()
        .find(|session| session["current"] == true)
        .expect("session courante");
    assert_eq!(inconnue["device"], "Appareil inconnu");
    assert_eq!(inconnue["agent"], Value::Null);
    assert_eq!(inconnue["ip_address"], Value::Null);

    // Un X-Real-IP valide sert de repli quand X-Forwarded-For est absent.
    let builder = Request::builder()
        .method("POST")
        .uri(CHEMIN_CONNEXION)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-real-ip", "198.51.100.44");
    let corps = json!({ "email": email, "password": mot_de_passe });
    let reponse = executer(
        &app,
        builder
            .body(Body::from(corps.to_string()))
            .expect("requête de test valide"),
    )
    .await;
    let (status, connexion_3) = lire_json(reponse).await;
    assert_eq!(status, StatusCode::OK, "corps : {connexion_3}");
    let token_3 = connexion_3["access_token"]
        .as_str()
        .expect("jeton")
        .to_string();
    let sessions_3 = liste_sessions(&app, &token_3).await;
    let courante = sessions_3
        .iter()
        .find(|session| session["current"] == true)
        .expect("session courante");
    assert_eq!(courante["ip_address"], "198.51.100.44");

    Ok(())
}
