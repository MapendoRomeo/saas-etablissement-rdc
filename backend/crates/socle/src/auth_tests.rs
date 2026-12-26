//! Tests d'intégration HTTP de la connexion e-mail + mot de passe (US-02-02,
//! FR-AUTH-001, FR-AUTH-009, UX-AUTH-01).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre : validation (422), non-énumération (réponse identique e-mail inconnu
//! / mot de passe erroné), hachage Argon2id + hachage factice, refus des
//! comptes désactivés et des tenants suspendus (sans révéler le statut avant
//! preuve du mot de passe), appartenances actives uniquement, audit
//! `iam.login_succeeded`/`iam.login_failed` sans PII, limitation progressive
//! (5 s, 10 s, 20 s…) avec `Retry-After`, réinitialisation au succès et après
//! une heure d'inactivité, comportement identique pour un e-mail inconnu, et
//! zéro privilège direct de `app_rw` sur `login_throttles`.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{hash_password, login_throttle_key};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::metrics::Metrics;
use crate::state::{AppState, ReadinessConfig};

const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

fn requete_json(uri: &str, corps: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(corps.to_string()))
        .expect("requête de test valide")
}

async fn lire_json(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, json)
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

async fn preparer_contexte() -> anyhow::Result<(sqlx::PgPool, sqlx::PgPool, axum::Router)> {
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
        tenant_db: TenantDb::new(app_pool.clone()),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer: Arc::new(crate::mail::TransportJournal),
        auth: crate::state::AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    Ok((admin, app_pool, crate::build_app(state)))
}

async fn tenter_connexion(
    app: &axum::Router,
    email: &str,
    password: &str,
) -> (StatusCode, Value, Option<String>) {
    let reponse = app
        .clone()
        .oneshot(requete_json(
            CHEMIN_CONNEXION,
            json!({ "email": email, "password": password }),
        ))
        .await
        .expect("réponse");
    let retry_after = reponse
        .headers()
        .get("retry-after")
        .and_then(|valeur| valeur.to_str().ok())
        .map(str::to_string);
    let (status, corps) = lire_json(reponse).await;
    (status, corps, retry_after)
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

async fn creer_tenant(
    admin: &sqlx::PgPool,
    code: String,
    nom: &str,
    statut: &str,
) -> anyhow::Result<TenantId> {
    let tenant = TenantId::new();
    sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, $4)")
        .bind(tenant.as_uuid())
        .bind(code)
        .bind(nom)
        .bind(statut)
        .execute(admin)
        .await?;
    Ok(tenant)
}

async fn creer_utilisateur(
    admin: &sqlx::PgPool,
    email: &str,
    password_hash: &str,
    statut: &str,
) -> anyhow::Result<Uuid> {
    let user_id = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(email)
        .bind(password_hash)
        .bind(statut)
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

async fn remettre_en_etat(admin: &sqlx::PgPool, cle: &str) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE login_throttles
         SET locked_until = now() - interval '1 second'
         WHERE key_hash = $1",
    )
    .bind(cle)
    .execute(admin)
    .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn connexion_verifie_identifiants_et_audite_les_evenements() -> anyhow::Result<()> {
    let (admin, app_pool, app) = preparer_contexte().await?;

    // `app_rw` n'a aucun accès direct à la table de plateforme login_throttles.
    let acces = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM login_throttles")
        .fetch_one(&app_pool)
        .await
        .expect_err("app_rw ne doit pas lire directement login_throttles");
    assert_eq!(code_sqlstate(&acces).as_deref(), Some("42501"));

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant_a = creer_tenant(
        &admin,
        format!("auth-a-{suffixe}"),
        "Active Alpha",
        "active",
    )
    .await?;
    let tenant_b =
        creer_tenant(&admin, format!("auth-b-{suffixe}"), "Active Beta", "active").await?;
    let tenant_s = creer_tenant(
        &admin,
        format!("auth-s-{suffixe}"),
        "Suspendu Gamma",
        "suspended",
    )
    .await?;

    let multi = creer_utilisateur(
        &admin,
        &format!("multi-{suffixe}@example.rdc"),
        &hash_password("MotDePasseMulti2026").expect("hachage"),
        "active",
    )
    .await?;
    let simple = creer_utilisateur(
        &admin,
        &format!("simple-{suffixe}@example.rdc"),
        &hash_password("MotDePasseSimple2026").expect("hachage"),
        "active",
    )
    .await?;
    let desactive = creer_utilisateur(
        &admin,
        &format!("desactive-{suffixe}@example.rdc"),
        &hash_password("MotDePasseDesactive2026").expect("hachage"),
        "disabled",
    )
    .await?;
    let suspendu = creer_utilisateur(
        &admin,
        &format!("suspendu-{suffixe}@example.rdc"),
        &hash_password("MotDePasseSuspendu2026").expect("hachage"),
        "active",
    )
    .await?;
    let sans_tenant = creer_utilisateur(
        &admin,
        &format!("sans-{suffixe}@example.rdc"),
        &hash_password("MotDePasseSansTenant2026").expect("hachage"),
        "active",
    )
    .await?;

    let membership_multi_a = creer_appartenance(&admin, tenant_a, multi).await?;
    let membership_multi_b = creer_appartenance(&admin, tenant_b, multi).await?;
    // Appartenance active dans un tenant suspendu : ignorée à la connexion.
    creer_appartenance(&admin, tenant_s, multi).await?;
    creer_appartenance(&admin, tenant_a, simple).await?;
    creer_appartenance(&admin, tenant_a, desactive).await?;
    creer_appartenance(&admin, tenant_s, suspendu).await?;

    let email_multi = format!("multi-{suffixe}@example.rdc");
    let email_simple = format!("simple-{suffixe}@example.rdc");
    let email_desactive = format!("desactive-{suffixe}@example.rdc");
    let email_suspendu = format!("suspendu-{suffixe}@example.rdc");
    let email_sans_tenant = format!("sans-{suffixe}@example.rdc");
    let email_inconnu = format!("inconnu-{suffixe}@example.rdc");

    // 1. Validation → 422 VALIDATION_ERROR avec un détail par champ.
    let (status, corps, retry_after) = tenter_connexion(&app, "pas-un-email", "").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    assert_eq!(
        corps["details"].as_array().map(Vec::len),
        Some(2),
        "deux violations attendues : {corps}"
    );
    assert!(corps["details"].to_string().contains("email"));
    assert!(corps["details"].to_string().contains("password"));
    assert!(retry_after.is_none());

    // 2. E-mail inconnu et mot de passe erroné → réponse indiscernable
    //    (non-énumération), e-mail normalisé (espaces/casse) pour la recherche.
    let (status_inconnu, corps_inconnu, _) =
        tenter_connexion(&app, &email_inconnu, "MotDePasseQuelconque2026").await;
    assert_eq!(status_inconnu, StatusCode::UNAUTHORIZED);
    assert_eq!(corps_inconnu["code"], "INVALID_CREDENTIALS");
    assert_eq!(
        corps_inconnu["message"],
        "Adresse e-mail ou mot de passe incorrect."
    );

    let (status_mauvais, corps_mauvais, _) = tenter_connexion(
        &app,
        &format!("  Simple-{suffixe}@Example.Rdc  "),
        "MauvaisMotDePasse2026",
    )
    .await;
    assert_eq!(status_mauvais, StatusCode::UNAUTHORIZED);
    assert_eq!(corps_mauvais["code"], corps_inconnu["code"]);
    assert_eq!(corps_mauvais["message"], corps_inconnu["message"]);
    assert_eq!(corps_mauvais["details"], json!([]));

    // Audit de l'échec pour un compte connu : raison, e-mail masqué, aucune PII.
    let evenements = evenements_audit(&admin, tenant_a.as_uuid(), simple).await?;
    assert_eq!(evenements.len(), 1, "audit simple : {evenements:?}");
    assert_eq!(evenements[0].0, "iam.login_failed");
    assert_eq!(evenements[0].1["reason"], "invalid_credentials");
    assert_eq!(evenements[0].1["email_masked"], "s***@example.rdc");
    let metadata_brut = evenements[0].1.to_string();
    assert!(!metadata_brut.contains(&email_simple));
    assert!(!metadata_brut.contains("MauvaisMotDePasse2026"));

    // Compteur de tentatives : clé hachée SHA-256, jamais l'e-mail en clair.
    let cle_simple = login_throttle_key(&email_simple);
    let (tentatives, cle_stockee): (i32, String) =
        sqlx::query_as("SELECT failed_attempts, key_hash FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_simple)
            .fetch_one(&admin)
            .await?;
    assert_eq!(tentatives, 1);
    assert_eq!(cle_stockee, cle_simple);
    assert_eq!(cle_stockee.len(), 64);
    assert!(!cle_stockee.contains("simple"));

    // 3. Compte désactivé : mauvais mot de passe → 401 générique (le statut
    //    n'est jamais révélé avant preuve du mot de passe) ; bon mot de passe
    //    → 403 ACCOUNT_DISABLED audité, dernière connexion non mise à jour.
    let (status, corps, _) =
        tenter_connexion(&app, &email_desactive, "MauvaisMotDePasse2026").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "INVALID_CREDENTIALS");

    let (status, corps, _) =
        tenter_connexion(&app, &email_desactive, "MotDePasseDesactive2026").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(corps["code"], "ACCOUNT_DISABLED");

    let evenements = evenements_audit(&admin, tenant_a.as_uuid(), desactive).await?;
    assert_eq!(evenements.len(), 2, "audit désactivé : {evenements:?}");
    let raisons: Vec<&str> = evenements
        .iter()
        .map(|(_, metadata)| metadata["reason"].as_str().unwrap_or(""))
        .collect();
    assert!(raisons.contains(&"invalid_credentials"));
    assert!(raisons.contains(&"account_disabled"));
    let jamais_connecte: bool =
        sqlx::query_scalar("SELECT last_login_at IS NULL FROM users WHERE id = $1")
            .bind(desactive)
            .fetch_one(&admin)
            .await?;
    assert!(jamais_connecte);

    // 4. Tenant suspendu → 403 TENANT_INACTIVE et audit dans ce tenant.
    let (status, corps, _) =
        tenter_connexion(&app, &email_suspendu, "MotDePasseSuspendu2026").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(corps["code"], "TENANT_INACTIVE");
    let evenements = evenements_audit(&admin, tenant_s.as_uuid(), suspendu).await?;
    assert_eq!(evenements.len(), 1, "audit suspendu : {evenements:?}");
    assert_eq!(evenements[0].0, "iam.login_failed");
    assert_eq!(evenements[0].1["reason"], "tenant_inactive");

    // 5. Aucune appartenance active → 403 NO_ACTIVE_MEMBERSHIP ; aucun tenant
    //    attribuable : pas de ligne audit_events (journalisé en log structuré).
    let (status, corps, _) =
        tenter_connexion(&app, &email_sans_tenant, "MotDePasseSansTenant2026").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(corps["code"], "NO_ACTIVE_MEMBERSHIP");
    let total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE metadata->>'user_id' = $1")
            .bind(sans_tenant.to_string())
            .fetch_one(&admin)
            .await?;
    assert_eq!(total, 0);

    // 6. Succès multi-tenant : seules les appartenances des tenants actifs
    //    sont renvoyées (triées par nom) et auditées ; aucun jeton ni hachage.
    let (status, corps, retry_after) = tenter_connexion(
        &app,
        &format!("  MULTI-{suffixe}@example.rdc "),
        "MotDePasseMulti2026",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {corps}");
    assert!(retry_after.is_none());
    // US-02-04 : plusieurs appartenances → ticket de sélection court, aucun
    // jeton de session tant que l'établissement n'est pas choisi.
    assert_eq!(corps["selection_required"], true);
    assert_eq!(corps["selection_expires_in"], 300);
    assert!(corps["selection_ticket"].is_string());
    assert!(corps.get("access_token").is_none());
    assert!(corps.get("refresh_token").is_none());
    let sessions_multi: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1")
            .bind(multi)
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        sessions_multi, 0,
        "aucune session créée avant le choix d'établissement"
    );
    assert_eq!(corps["user_id"], multi.to_string());
    assert_eq!(corps["email"], email_multi);
    let appartenances = corps["memberships"].as_array().expect("memberships");
    assert_eq!(appartenances.len(), 2, "seuls les tenants actifs : {corps}");
    assert_eq!(
        appartenances[0]["membership_id"],
        membership_multi_a.to_string()
    );
    assert_eq!(appartenances[0]["tenant_id"], tenant_a.to_string());
    assert_eq!(appartenances[0]["tenant_name"], "Active Alpha");
    assert_eq!(
        appartenances[1]["membership_id"],
        membership_multi_b.to_string()
    );
    assert_eq!(appartenances[1]["tenant_id"], tenant_b.to_string());
    assert_eq!(appartenances[1]["tenant_name"], "Active Beta");
    let corps_texte = corps.to_string();
    assert!(!corps_texte.contains(&tenant_s.to_string()));
    assert!(!corps_texte.contains("Suspendu Gamma"));
    assert!(!corps_texte.contains("$argon2id$"));
    assert!(!corps_texte.contains("token"));

    let evenements_a = evenements_audit(&admin, tenant_a.as_uuid(), multi).await?;
    assert_eq!(evenements_a.len(), 1, "audit multi A : {evenements_a:?}");
    assert_eq!(evenements_a[0].0, "iam.login_succeeded");
    assert_eq!(
        evenements_a[0].1["membership_id"],
        membership_multi_a.to_string()
    );
    assert_eq!(evenements_a[0].1["method"], "password");
    assert_eq!(evenements_a[0].1["email_masked"], "m***@example.rdc");
    let evenements_b = evenements_audit(&admin, tenant_b.as_uuid(), multi).await?;
    assert_eq!(evenements_b.len(), 1, "audit multi B : {evenements_b:?}");
    assert_eq!(evenements_b[0].0, "iam.login_succeeded");
    assert_eq!(
        evenements_b[0].1["membership_id"],
        membership_multi_b.to_string()
    );
    let evenements_s = evenements_audit(&admin, tenant_s.as_uuid(), multi).await?;
    assert!(
        evenements_s.is_empty(),
        "le tenant suspendu n'est pas audité : {evenements_s:?}"
    );

    let connecte: bool =
        sqlx::query_scalar("SELECT last_login_at IS NOT NULL FROM users WHERE id = $1")
            .bind(multi)
            .fetch_one(&admin)
            .await?;
    assert!(connecte, "last_login_at mis à jour au succès");
    let cle_multi = login_throttle_key(&email_multi);
    let lignes_multi: i64 =
        sqlx::query_scalar("SELECT count(*) FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_multi)
            .fetch_one(&admin)
            .await?;
    assert_eq!(lignes_multi, 0, "aucun compteur résiduel après succès");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn connexion_limite_les_tentatives_avec_un_delai_progressif() -> anyhow::Result<()> {
    let (admin, _app_pool, app) = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("auth-throttle-{suffixe}"),
        "Tenant Throttle",
        "active",
    )
    .await?;

    let email_victime = format!("victime-{suffixe}@example.rdc");
    let email_oubli = format!("oubli-{suffixe}@example.rdc");
    let email_inconnu = format!("inconnu-throttle-{suffixe}@example.rdc");

    let victime = creer_utilisateur(
        &admin,
        &email_victime,
        &hash_password("MotDePasseVictime2026").expect("hachage"),
        "active",
    )
    .await?;
    creer_appartenance(&admin, tenant, victime).await?;
    let oubli = creer_utilisateur(
        &admin,
        &email_oubli,
        &hash_password("MotDePasseOubli2026").expect("hachage"),
        "active",
    )
    .await?;
    creer_appartenance(&admin, tenant, oubli).await?;

    let cle_victime = login_throttle_key(&email_victime);
    let cle_inconnu = login_throttle_key(&email_inconnu);
    let cle_oubli = login_throttle_key(&email_oubli);

    // Quatre échecs : réponse générique 401, aucun verrou.
    for _ in 0..4 {
        let (status, corps, retry_after) =
            tenter_connexion(&app, &email_victime, "MauvaisMotDePasse2026").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(corps["code"], "INVALID_CREDENTIALS");
        assert!(retry_after.is_none());
    }
    let (tentatives, verrou): (i32, bool) = sqlx::query_as(
        "SELECT failed_attempts, locked_until IS NOT NULL
         FROM login_throttles WHERE key_hash = $1",
    )
    .bind(&cle_victime)
    .fetch_one(&admin)
    .await?;
    assert_eq!(tentatives, 4);
    assert!(!verrou);

    // 5e échec : 429 TOO_MANY_ATTEMPTS avec Retry-After ~5 s et verrou actif.
    let (status, corps, retry_after) =
        tenter_connexion(&app, &email_victime, "MauvaisMotDePasse2026").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
    assert_eq!(
        corps["message"],
        "Trop de tentatives de connexion. Réessayez dans quelques instants."
    );
    let secondes = retry_after.expect("en-tête Retry-After").parse::<u64>()?;
    assert!(
        (1..=5).contains(&secondes),
        "Retry-After au 5e échec : {secondes} s"
    );
    let (tentatives, verrou_actif): (i32, bool) = sqlx::query_as(
        "SELECT failed_attempts, locked_until > now()
         FROM login_throttles WHERE key_hash = $1",
    )
    .bind(&cle_victime)
    .fetch_one(&admin)
    .await?;
    assert_eq!(tentatives, 5);
    assert!(verrou_actif);

    // Pendant le verrou, même le bon mot de passe est refusé sans incrémenter
    // le compteur, sans connecter l'utilisateur, et l'échec est audité.
    let (status, corps, retry_after) =
        tenter_connexion(&app, &email_victime, "MotDePasseVictime2026").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
    assert!(retry_after.is_some());
    let tentatives: i32 =
        sqlx::query_scalar("SELECT failed_attempts FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_victime)
            .fetch_one(&admin)
            .await?;
    assert_eq!(tentatives, 5);
    let connecte: bool =
        sqlx::query_scalar("SELECT last_login_at IS NOT NULL FROM users WHERE id = $1")
            .bind(victime)
            .fetch_one(&admin)
            .await?;
    assert!(!connecte);
    let evenements = evenements_audit(&admin, tenant.as_uuid(), victime).await?;
    assert!(
        evenements
            .iter()
            .any(|(action, metadata)| action == "iam.login_failed"
                && metadata["reason"] == "rate_limited"),
        "échec rate_limited audité : {evenements:?}"
    );

    // Délai progressif : 6e échec → ~10 s, 7e échec → ~20 s.
    remettre_en_etat(&admin, &cle_victime).await?;
    let (status, corps, retry_after) =
        tenter_connexion(&app, &email_victime, "MauvaisMotDePasse2026").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
    let secondes = retry_after.expect("Retry-After").parse::<u64>()?;
    assert!(
        (6..=10).contains(&secondes),
        "délai doublé au 6e échec : {secondes} s"
    );
    let tentatives: i32 =
        sqlx::query_scalar("SELECT failed_attempts FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_victime)
            .fetch_one(&admin)
            .await?;
    assert_eq!(tentatives, 6);

    remettre_en_etat(&admin, &cle_victime).await?;
    let (status, corps, retry_after) =
        tenter_connexion(&app, &email_victime, "MauvaisMotDePasse2026").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
    let secondes = retry_after.expect("Retry-After").parse::<u64>()?;
    assert!(
        (11..=20).contains(&secondes),
        "délai doublé au 7e échec : {secondes} s"
    );
    let tentatives: i32 =
        sqlx::query_scalar("SELECT failed_attempts FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_victime)
            .fetch_one(&admin)
            .await?;
    assert_eq!(tentatives, 7);

    // Après expiration du verrou, un succès réinitialise le compteur.
    remettre_en_etat(&admin, &cle_victime).await?;
    let (status, corps, retry_after) =
        tenter_connexion(&app, &email_victime, "MotDePasseVictime2026").await;
    assert_eq!(status, StatusCode::OK, "corps : {corps}");
    assert!(retry_after.is_none());
    let lignes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_victime)
            .fetch_one(&admin)
            .await?;
    assert_eq!(lignes, 0, "succès : compteur supprimé");

    // E-mail inconnu : même verrouillage progressif, clé sans e-mail en clair.
    for _ in 0..4 {
        let (status, corps, _) =
            tenter_connexion(&app, &email_inconnu, "MotDePasseQuelconque2026").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(corps["code"], "INVALID_CREDENTIALS");
    }
    let (status, corps, retry_after) =
        tenter_connexion(&app, &email_inconnu, "MotDePasseQuelconque2026").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
    assert!(retry_after.is_some());
    let cle_stockee: String =
        sqlx::query_scalar("SELECT key_hash FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_inconnu)
            .fetch_one(&admin)
            .await?;
    assert_eq!(cle_stockee, cle_inconnu);
    assert_eq!(cle_stockee.len(), 64);
    assert!(!cle_stockee.contains("inconnu"));

    // Après une heure sans échec, le compteur repart de zéro (pas de verrou
    // au 5e échec suivant puisqu'il est compté comme premier).
    for _ in 0..4 {
        let (status, _, _) = tenter_connexion(&app, &email_oubli, "MauvaisMotDePasse2026").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    sqlx::query(
        "UPDATE login_throttles
         SET last_attempt_at = now() - interval '2 hours'
         WHERE key_hash = $1",
    )
    .bind(&cle_oubli)
    .execute(&admin)
    .await?;
    let (status, corps, retry_after) =
        tenter_connexion(&app, &email_oubli, "MauvaisMotDePasse2026").await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "compteur réinitialisé après une heure d'inactivité : {corps}"
    );
    assert!(retry_after.is_none());
    let tentatives: i32 =
        sqlx::query_scalar("SELECT failed_attempts FROM login_throttles WHERE key_hash = $1")
            .bind(&cle_oubli)
            .fetch_one(&admin)
            .await?;
    assert_eq!(tentatives, 1);

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_refus_de_connexion_ne_se_distingue_pas_par_sa_duree() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let connue = banc.compte("ENSEIGNANT").await.email;
    let inconnue = format!("jamais-inscrit-{}@example.rdc", Uuid::now_v7().simple());
    // Verrou posé d'avance : sans vérification du mot de passe, seul le journal
    // d'un compte existant pourrait faire la différence.
    let mut reponses = Vec::new();
    for email in [&connue, &inconnue] {
        sqlx::query(
            "INSERT INTO login_throttles (key_hash, failed_attempts, locked_until)
             VALUES ($1, 9, now() + interval '80 seconds')",
        )
        .bind(login_throttle_key(email))
        .execute(&banc.admin)
        .await
        .expect("verrou");
        let debut = std::time::Instant::now();
        let requete = requete_json(
            CHEMIN_CONNEXION,
            json!({ "email": email, "password": "MotDePasseFaux2026" }),
        );
        let (statut, corps) =
            lire_json(banc.app.clone().oneshot(requete).await.expect("réponse")).await;
        let duree = debut.elapsed();
        assert!(duree >= crate::mail::DELAI_REPONSE, "{email} : {duree:?}");
        reponses.push((statut, corps["code"].clone(), corps["message"].clone()));
    }
    assert_eq!(reponses[0].0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(reponses[0], reponses[1]);
}
