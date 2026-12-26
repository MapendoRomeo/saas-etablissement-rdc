//! Tests des endpoints MFA TOTP et step-up (US-02-08, FR-AUTH-006,
//! UX-AUTH-03, UX-AUTH-04, UX-AUTH-09, architecture § 7.2 et § 7.4).
//!
//! - Tests unitaires sans base : validation des corps avant accès PostgreSQL,
//!   refus `401` des routes protégées, liaison du jeton de step-up à
//!   l'utilisateur, la session et l'établissement.
//! - Tests d'intégration (`#[ignore]`, exécutés en CI contre PostgreSQL 17
//!   éphémère via `--include-ignored`) : enrôlement (clé manuelle Base32, URI
//!   `otpauth://`, secret chiffré AES-256-GCM, confirmation par code TOTP),
//!   codes de secours hachés affichés une seule fois et à usage unique,
//!   connexion avec MFA (défi serveur à usage unique, anti-rejeu, expiration),
//!   MFA obligatoire pour les rôles sensibles (promoteur `is_owner`,
//!   `SUPER_ADMIN`), limitation progressive des tentatives (`429` +
//!   `Retry-After`), refus `503 MFA_UNAVAILABLE` sans clé de chiffrement,
//!   step-up par mot de passe, code TOTP ou code de secours, audit
//!   `iam.mfa_*` / `iam.step_up_*` sans secret ni code, et zéro privilège
//!   direct de `app_rw` sur les tables MFA.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use iam::{
    ACCESS_TOKEN_TTL_SECONDS, AccessClaims, MFA_ISSUER, MFA_RECOVERY_CODE_COUNT,
    MFA_TOTP_PERIOD_SECONDS, MfaTicketClaims, StepUpClaims, generer_code_totp, hacher_code_secours,
    hash_password, hash_token, sign_access_token, sign_mfa_challenge_ticket, sign_step_up_token,
    verify_step_up_token,
};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::banc::{Banc, Compte};
use crate::metrics::Metrics;
use crate::observability::RequestContext;
use crate::session::ContexteSession;
use crate::state::{AppState, AuthConfig, ReadinessConfig};

const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_MFA: &str = "/api/v1/auth/mfa";
const CHEMIN_ENROLEMENT: &str = "/api/v1/auth/mfa/enroll";
const CHEMIN_CONFIRMATION: &str = "/api/v1/auth/mfa/confirm";
const CHEMIN_VERIFICATION: &str = "/api/v1/auth/mfa/verify";
const CHEMIN_STEP_UP: &str = "/api/v1/auth/step-up";
const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

struct Contexte {
    admin: sqlx::PgPool,
    app_pool: sqlx::PgPool,
    state: AppState,
    app: axum::Router,
}

async fn preparer_contexte(auth: AuthConfig) -> anyhow::Result<Contexte> {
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
        auth,
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    Ok(Contexte {
        admin,
        app_pool,
        app: crate::build_app(state.clone()),
        state,
    })
}

fn etat_de_test(auth: AuthConfig) -> AppState {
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
        auth,
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    }
}

fn requete_json(
    method: &str,
    uri: &str,
    bearer: Option<&str>,
    corps: Option<Value>,
) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(jeton) = bearer {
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

async fn envoyer(app: &axum::Router, requete: Request<Body>) -> (StatusCode, Value, HeaderMap) {
    let reponse = app.clone().oneshot(requete).await.expect("réponse");
    let status = reponse.status();
    let headers = reponse.headers().clone();
    let bytes = axum::body::to_bytes(reponse.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json, headers)
}

async fn appel(
    app: &axum::Router,
    method: &str,
    uri: &str,
    bearer: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value, HeaderMap) {
    envoyer(app, requete_json(method, uri, bearer, corps)).await
}

/// Confirme par mot de passe l'identité de cette session et rend le jeton remis.
async fn confirmer_identite(app: &axum::Router, session: &str, mot_de_passe: &str) -> String {
    let (status, corps, _) = appel(
        app,
        "POST",
        CHEMIN_STEP_UP,
        Some(session),
        Some(json!({ "password": mot_de_passe })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "confirmation d'identité : {corps}");
    corps["step_up_token"]
        .as_str()
        .expect("step_up_token")
        .to_string()
}

/// Appel d'une session dont l'identité vient d'être confirmée.
async fn appel_confirme(
    app: &axum::Router,
    uri: &str,
    session: &str,
    confirmation: &str,
    corps: Value,
) -> (StatusCode, Value, HeaderMap) {
    let mut requete = requete_json("POST", uri, Some(session), Some(corps));
    requete.headers_mut().extend(entetes_step_up(confirmation));
    envoyer(app, requete).await
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

/// Code TOTP pour le pas courant décalé de `decalage_pas` périodes de 30 s.
fn code_totp(secret: &str, decalage_pas: i64) -> String {
    let step = crate::session::maintenant_unix().div_euclid(MFA_TOTP_PERIOD_SECONDS) + decalage_pas;
    generer_code_totp(secret, step).expect("code TOTP")
}

async fn connexion(app: &axum::Router, email: &str, mot_de_passe: &str) -> (StatusCode, Value) {
    let (status, corps, _) = appel(
        app,
        "POST",
        CHEMIN_CONNEXION,
        None,
        Some(json!({ "email": email, "password": mot_de_passe })),
    )
    .await;
    (status, corps)
}

/// Active le MFA d'un compte sans MFA requis : connexion, enrôlement, puis
/// confirmation par un code TOTP courant. Retourne la clé manuelle et les
/// codes de secours.
async fn activer_mfa(
    app: &axum::Router,
    email: &str,
    mot_de_passe: &str,
) -> anyhow::Result<(String, Vec<String>)> {
    let (status, connexion) = connexion(app, email, mot_de_passe).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "connexion avant activation : {connexion}"
    );
    let access_token = connexion["access_token"]
        .as_str()
        .expect("access_token avant activation")
        .to_string();
    let confirmation = confirmer_identite(app, &access_token, mot_de_passe).await;
    let (status, enrolement, _) = appel_confirme(
        app,
        CHEMIN_ENROLEMENT,
        &access_token,
        &confirmation,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "enrôlement : {enrolement}");
    let manual_key = enrolement["manual_key"]
        .as_str()
        .expect("manual_key")
        .to_string();
    let (status, confirmation, _) = appel_confirme(
        app,
        CHEMIN_CONFIRMATION,
        &access_token,
        &confirmation,
        json!({ "code": code_totp(&manual_key, 0) }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "confirmation : {confirmation}");
    assert_eq!(confirmation["enabled"], true);
    let codes: Vec<String> = confirmation["recovery_codes"]
        .as_array()
        .expect("recovery_codes")
        .iter()
        .map(|valeur| valeur.as_str().expect("code de secours").to_string())
        .collect();
    Ok((manual_key, codes))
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
    password: &str,
    statut: &str,
) -> anyhow::Result<Uuid> {
    let user_id = Uuid::now_v7();
    let hash = hash_password(password).expect("hachage Argon2id");
    sqlx::query("INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(email)
        .bind(hash)
        .bind(statut)
        .execute(admin)
        .await?;
    Ok(user_id)
}

async fn creer_appartenance(
    admin: &sqlx::PgPool,
    tenant: TenantId,
    user_id: Uuid,
    proprietaire: bool,
) -> anyhow::Result<Uuid> {
    let membership_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships
             (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', $4, now())",
    )
    .bind(membership_id)
    .bind(tenant.as_uuid())
    .bind(user_id)
    .bind(proprietaire)
    .execute(admin)
    .await?;
    Ok(membership_id)
}

fn contexte_session(
    user_id: Uuid,
    session_id: Uuid,
    tenant_id: Uuid,
    membership_id: Uuid,
    email: &str,
) -> ContexteSession {
    ContexteSession {
        user_id,
        session_id,
        tenant_id,
        membership_id,
        tenant_name: "Établissement Test".to_string(),
        email: email.to_string(),
    }
}

fn entetes_step_up(jeton: &str) -> HeaderMap {
    let mut entetes = HeaderMap::new();
    entetes.insert(
        "x-step-up-token",
        header::HeaderValue::from_str(jeton).expect("en-tête valide"),
    );
    entetes
}

fn contexte_requete() -> RequestContext {
    RequestContext {
        request_id: "req_mfa_test".to_string(),
        trace_id: "a".repeat(32),
        ip: None,
        appareil: None,
    }
}

// ---------------------------------------------------------------------------
// Tests unitaires sans base de données
// ---------------------------------------------------------------------------

#[tokio::test]
async fn les_requetes_mfa_invalides_sont_refusees_avant_la_base() {
    let app = crate::build_app(etat_de_test(AuthConfig::pour_tests()));

    // Routes protégées par un jeton de session : 401 générique avant la base.
    for (method, uri, corps) in [
        ("GET", CHEMIN_MFA, None),
        ("POST", CHEMIN_STEP_UP, Some(json!({ "password": "x" }))),
    ] {
        let (status, corps_json, _) = appel(&app, method, uri, None, corps).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{method} {uri} sans jeton : {corps_json}"
        );
    }
    for jeton in ["pas-un-jeton", "a.b.c"] {
        let (status, _, _) = appel(&app, "GET", CHEMIN_MFA, Some(jeton), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "jeton invalide {jeton}");
    }

    // Enrôlement / confirmation sans session ni ticket : 422 avant la base.
    for uri in [CHEMIN_ENROLEMENT, CHEMIN_CONFIRMATION] {
        let (status, corps, _) = appel(&app, "POST", uri, None, Some(json!({}))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(corps["code"], "VALIDATION_ERROR");
    }

    // Vérification MFA : validation du corps avant la base.
    let (status, corps, _) = appel(
        &app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "code": "123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    assert!(
        corps["details"].as_array().is_some_and(|details| details
            .iter()
            .any(|detail| detail.as_str().is_some_and(|t| t.starts_with("mfa_ticket")))),
        "détail mfa_ticket attendu : {corps}"
    );
    let (status, _, _) = appel(
        &app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, _) = appel(
        &app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({
            "mfa_ticket": "x",
            "code": "123456",
            "recovery_code": "AAAAA-AAAAA"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Tickets invalides : 401 dédiés avant la base.
    let (status, corps, _) = appel(
        &app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": "pas-un-ticket", "code": "123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_TICKET_INVALID");
    let (status, corps, _) = appel(
        &app,
        "POST",
        CHEMIN_ENROLEMENT,
        None,
        Some(json!({ "enrollment_ticket": "pas-un-ticket" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_ENROLLMENT_TICKET_INVALID");
}

#[tokio::test]
async fn le_jeton_de_step_up_est_lie_a_la_session_a_l_utilisateur_et_a_l_etablissement() {
    let state = etat_de_test(AuthConfig::pour_tests());
    let contexte = contexte_requete();
    let utilisateur = Uuid::now_v7();
    let session_id = Uuid::now_v7();
    let tenant = TenantId::new();
    let session = contexte_session(
        utilisateur,
        session_id,
        tenant.as_uuid(),
        Uuid::now_v7(),
        "unite-step-up@example.rdc",
    );
    let maintenant = crate::session::maintenant_unix();
    let claims = StepUpClaims {
        sub: utilisateur,
        sid: session_id,
        tenant_id: tenant,
        par_code: false,
        jti: Uuid::now_v7(),
        iat: maintenant,
        exp: maintenant + 300,
    };
    let jeton = sign_step_up_token(state.auth.secret(), &claims);

    let valide =
        crate::mfa::valider_jeton_step_up(&state, &contexte, &entetes_step_up(&jeton), &session)
            .expect("jeton de step-up valide");
    assert_eq!(valide.sub, utilisateur);
    assert_eq!(valide.sid, session_id);
    assert_eq!(valide.tenant_id.as_uuid(), tenant.as_uuid());

    // En-tête absent : 401 STEP_UP_REQUIRED.
    let err = crate::mfa::valider_jeton_step_up(&state, &contexte, &HeaderMap::new(), &session)
        .expect_err("en-tête absent refusé");
    assert_eq!(err.status(), StatusCode::UNAUTHORIZED);
    let corps = axum::body::to_bytes(err.into_body(), usize::MAX)
        .await
        .expect("corps lisible");
    let corps: Value = serde_json::from_slice(&corps).expect("JSON");
    assert_eq!(corps["code"], "STEP_UP_REQUIRED");

    // Signature d'un autre service, jeton expiré, jeton d'accès (mauvais type).
    let autre_secret = b"secret-d-un-autre-service-totalement-different-0123456789";
    let forge = sign_step_up_token(autre_secret, &claims);
    let expire = sign_step_up_token(
        state.auth.secret(),
        &StepUpClaims {
            sub: utilisateur,
            sid: session_id,
            tenant_id: tenant,
            par_code: false,
            jti: Uuid::now_v7(),
            iat: maintenant - 600,
            exp: maintenant - 300,
        },
    );
    let jeton_acces = sign_access_token(
        state.auth.secret(),
        &AccessClaims {
            sub: utilisateur,
            sid: session_id,
            tenant_id: tenant,
            ver: 1,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 900,
        },
    );
    // Autre utilisateur, autre session, autre établissement (même signature).
    let autre_utilisateur = sign_step_up_token(
        state.auth.secret(),
        &StepUpClaims {
            sub: Uuid::now_v7(),
            ..claims_clone(&claims)
        },
    );
    let autre_session = sign_step_up_token(
        state.auth.secret(),
        &StepUpClaims {
            sid: Uuid::now_v7(),
            ..claims_clone(&claims)
        },
    );
    let autre_tenant = sign_step_up_token(
        state.auth.secret(),
        &StepUpClaims {
            tenant_id: TenantId::new(),
            ..claims_clone(&claims)
        },
    );
    for jeton_refuse in [
        forge.as_str(),
        expire.as_str(),
        jeton_acces.as_str(),
        autre_utilisateur.as_str(),
        autre_session.as_str(),
        autre_tenant.as_str(),
        "pas-un-jeton",
    ] {
        let err = crate::mfa::valider_jeton_step_up(
            &state,
            &contexte,
            &entetes_step_up(jeton_refuse),
            &session,
        )
        .err();
        assert!(
            err.is_some_and(|reponse| reponse.status() == StatusCode::UNAUTHORIZED),
            "jeton refusé attendu : {}",
            jeton_refuse.len()
        );
    }
}

fn claims_clone(claims: &StepUpClaims) -> StepUpClaims {
    StepUpClaims {
        sub: claims.sub,
        sid: claims.sid,
        tenant_id: claims.tenant_id,
        par_code: claims.par_code,
        jti: claims.jti,
        iat: claims.iat,
        exp: claims.exp,
    }
}

// ---------------------------------------------------------------------------
// Tests d'intégration PostgreSQL
// ---------------------------------------------------------------------------

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn enrolement_active_le_mfa_affiche_les_codes_de_secours_une_seule_fois_et_bloque_le_rejeu()
-> anyhow::Result<()> {
    let ctx = preparer_contexte(AuthConfig::pour_tests_avec_cle_mfa()).await?;

    // 0. `app_rw` n'a aucun accès direct aux tables MFA ni aux rôles globaux.
    for (table, requete) in [
        ("mfa_credentials", "SELECT count(*) FROM mfa_credentials"),
        (
            "mfa_recovery_codes",
            "SELECT count(*) FROM mfa_recovery_codes",
        ),
        ("mfa_challenges", "SELECT count(*) FROM mfa_challenges"),
        (
            "global_role_assignments",
            "SELECT count(*) FROM global_role_assignments",
        ),
    ] {
        let acces = sqlx::query_scalar::<_, i64>(requete)
            .fetch_one(&ctx.app_pool)
            .await
            .expect_err("app_rw ne doit pas lire directement une table MFA");
        assert_eq!(
            code_sqlstate(&acces).as_deref(),
            Some("42501"),
            "privilège direct refusé sur {table}"
        );
    }

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &ctx.admin,
        format!("mfa-{suffixe}"),
        "Tenant MFA Enrôlement",
        "active",
    )
    .await?;
    let email = format!("mfa-{suffixe}@example.rdc");
    let mot_de_passe = "MotDePasseMfa2026";
    let user_id = creer_utilisateur(&ctx.admin, &email, mot_de_passe, "active").await?;
    creer_appartenance(&ctx.admin, tenant, user_id, false).await?;

    // 1. Connexion sans MFA : session directe, état MFA inactif.
    let (status, connexion_corps) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK, "connexion : {connexion_corps}");
    let access_token = connexion_corps["access_token"]
        .as_str()
        .expect("access_token")
        .to_string();
    let (status, etat, _) = appel(&ctx.app, "GET", CHEMIN_MFA, Some(&access_token), None).await;
    assert_eq!(status, StatusCode::OK, "état MFA : {etat}");
    assert_eq!(
        etat,
        json!({
            "mfa_enabled": false,
            "mfa_required": false,
            "recovery_codes_remaining": 0
        })
    );

    // 2. Enrôlement : clé manuelle Base32 de 32 caractères + URI otpauth complète.
    let confirmee = confirmer_identite(&ctx.app, &access_token, mot_de_passe).await;
    let (status, enrolement, _) = appel_confirme(
        &ctx.app,
        CHEMIN_ENROLEMENT,
        &access_token,
        &confirmee,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "enrôlement : {enrolement}");
    let manual_key = enrolement["manual_key"]
        .as_str()
        .expect("manual_key")
        .to_string();
    assert_eq!(manual_key.len(), 32, "clé manuelle Base32 : {manual_key}");
    assert!(
        manual_key
            .chars()
            .all(|caractere| caractere.is_ascii_uppercase() || ('2'..='7').contains(&caractere)),
        "alphabet Base32 attendu : {manual_key}"
    );
    assert_eq!(enrolement["issuer"], MFA_ISSUER);
    assert_eq!(enrolement["account_name"], email);
    let uri = enrolement["otpauth_uri"].as_str().expect("otpauth_uri");
    assert!(uri.starts_with("otpauth://totp/"), "{uri}");
    assert!(
        uri.contains(&format!("secret={manual_key}")),
        "secret dans l'URI : {uri}"
    );
    assert!(
        uri.contains(&format!("issuer={}", MFA_ISSUER.replace(' ', "%20"))),
        "émetteur dans l'URI : {uri}"
    );
    assert!(
        uri.contains("algorithm=SHA1&digits=6&period=30"),
        "paramètres TOTP dans l'URI : {uri}"
    );
    assert!(
        uri.contains(&format!(":{}?", email.replace('@', "%40"))),
        "compte dans l'URI : {uri}"
    );

    // Secret chiffré AES-256-GCM au repos, non activé, jamais en clair.
    let (secret_chiffre, active): (String, bool) = sqlx::query_as(
        "SELECT secret_encrypted, enabled_at IS NOT NULL
         FROM mfa_credentials WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(&ctx.admin)
    .await?;
    assert!(secret_chiffre.starts_with("v1:"), "format chiffré v1");
    assert!(!secret_chiffre.contains(&manual_key));
    assert!(!active, "enrôlement non confirmé");

    // 3. Confirmation refusée : code mal formé puis code hors fenêtre (±1 pas).
    let (status, corps, _) = appel_confirme(
        &ctx.app,
        CHEMIN_CONFIRMATION,
        &access_token,
        &confirmee,
        json!({ "code": "12ab" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "code mal formé : {corps}");
    assert_eq!(corps["code"], "MFA_CODE_INVALID");
    let code_hors_fenetre = code_totp(&manual_key, 10);
    let (status, corps, _) = appel_confirme(
        &ctx.app,
        CHEMIN_CONFIRMATION,
        &access_token,
        &confirmee,
        json!({ "code": code_hors_fenetre }),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "code expiré : {corps}");
    assert_eq!(corps["code"], "MFA_CODE_INVALID");
    let (mfa_enabled, nb_codes): (bool, i64) = sqlx::query_as(
        "SELECT u.mfa_enabled,
                (SELECT count(*) FROM mfa_recovery_codes rc WHERE rc.user_id = u.id)
         FROM users u WHERE u.id = $1",
    )
    .bind(user_id)
    .fetch_one(&ctx.admin)
    .await?;
    assert!(
        !mfa_enabled,
        "le MFA reste inactif après un échec de confirmation"
    );
    assert_eq!(nb_codes, 0, "aucun code de secours avant confirmation");

    // 4. Confirmation valide : MFA activé, codes de secours affichés une fois.
    let code_confirme = code_totp(&manual_key, 0);
    let (status, confirmation, _) = appel_confirme(
        &ctx.app,
        CHEMIN_CONFIRMATION,
        &access_token,
        &confirmee,
        json!({ "code": code_confirme }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "confirmation : {confirmation}");
    assert_eq!(confirmation["enabled"], true);
    assert!(
        confirmation.get("access_token").is_none(),
        "confirmation par session : pas de nouvelle session"
    );
    let codes: Vec<String> = confirmation["recovery_codes"]
        .as_array()
        .expect("recovery_codes")
        .iter()
        .map(|valeur| valeur.as_str().expect("code de secours").to_string())
        .collect();
    assert_eq!(codes.len(), MFA_RECOVERY_CODE_COUNT);
    let mut uniques = codes.clone();
    uniques.sort();
    uniques.dedup();
    assert_eq!(uniques.len(), codes.len(), "codes de secours distincts");
    for code in &codes {
        assert_eq!(code.len(), 11, "format XXXXX-XXXXX : {code}");
        assert_eq!(&code[5..6], "-");
    }

    let (mfa_enabled, actif, secret_apres, nb_codes, nb_inutilises, dernier_step): (
        bool,
        bool,
        String,
        i64,
        i64,
        Option<i64>,
    ) = sqlx::query_as(
        "SELECT u.mfa_enabled,
                (SELECT mc.enabled_at IS NOT NULL FROM mfa_credentials mc WHERE mc.user_id = u.id),
                (SELECT mc.secret_encrypted FROM mfa_credentials mc WHERE mc.user_id = u.id),
                (SELECT count(*) FROM mfa_recovery_codes rc WHERE rc.user_id = u.id),
                (SELECT count(*) FROM mfa_recovery_codes rc
                  WHERE rc.user_id = u.id AND rc.used_at IS NULL),
                (SELECT mc.last_used_step FROM mfa_credentials mc WHERE mc.user_id = u.id)
         FROM users u WHERE u.id = $1",
    )
    .bind(user_id)
    .fetch_one(&ctx.admin)
    .await?;
    assert!(mfa_enabled, "users.mfa_enabled activé");
    assert!(actif, "mfa_credentials.enabled_at renseigné");
    assert_eq!(
        secret_apres, secret_chiffre,
        "le secret chiffré n'est pas réécrit à la confirmation"
    );
    assert_eq!(nb_codes, MFA_RECOVERY_CODE_COUNT as i64);
    assert_eq!(nb_inutilises, MFA_RECOVERY_CODE_COUNT as i64);
    assert!(
        dernier_step.is_some(),
        "le pas TOTP de confirmation est consommé (anti-rejeu)"
    );

    // Seuls les hachages SHA-256 normalisés des codes de secours sont stockés.
    for code in &codes {
        let hash_attendu = hacher_code_secours(code).expect("hachage du code de secours");
        assert_eq!(hash_attendu.len(), 64);
        let hash: Option<String> = sqlx::query_scalar(
            "SELECT code_hash FROM mfa_recovery_codes WHERE user_id = $1 AND code_hash = $2",
        )
        .bind(user_id)
        .bind(&hash_attendu)
        .fetch_optional(&ctx.admin)
        .await?;
        assert!(hash.is_some(), "hachage attendu pour un code de secours");
    }
    let stockes: Vec<String> =
        sqlx::query_scalar("SELECT code_hash FROM mfa_recovery_codes WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(&ctx.admin)
            .await?;
    for stocke in &stockes {
        assert_eq!(stocke.len(), 64);
        assert!(
            stocke
                .chars()
                .all(|caractere| caractere.is_ascii_hexdigit()),
            "hachage hexadécimal attendu : {stocke}"
        );
    }

    // Audits d'enrôlement : par tenant actif, sans secret ni codes de secours.
    let evenements = evenements_audit(&ctx.admin, tenant.as_uuid(), user_id).await?;
    let debut = evenements
        .iter()
        .find(|(action, _)| action == "iam.mfa_enrollment_started")
        .expect("audit iam.mfa_enrollment_started");
    assert_eq!(debut.1["context"], "session");
    assert_eq!(debut.1["email_masked"], "m***@example.rdc");
    let actif_event = evenements
        .iter()
        .find(|(action, _)| action == "iam.mfa_enabled")
        .expect("audit iam.mfa_enabled");
    assert_eq!(actif_event.1["method"], "totp");
    assert_eq!(actif_event.1["context"], "session");
    assert_eq!(
        actif_event.1["recovery_codes_generated"],
        MFA_RECOVERY_CODE_COUNT
    );
    let audite = format!("{evenements:?}");
    assert!(
        !audite.contains(&manual_key),
        "le secret TOTP n'est jamais audité"
    );
    for code in &codes {
        assert!(
            !audite.contains(code),
            "un code de secours n'est jamais audité"
        );
    }

    // 5. État à jour ; second enrôlement et seconde confirmation refusés (409).
    let (status, etat, _) = appel(&ctx.app, "GET", CHEMIN_MFA, Some(&access_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        etat,
        json!({
            "mfa_enabled": true,
            "mfa_required": false,
            "recovery_codes_remaining": MFA_RECOVERY_CODE_COUNT
        })
    );
    let (status, corps, _) = appel_confirme(
        &ctx.app,
        CHEMIN_ENROLEMENT,
        &access_token,
        &confirmee,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "MFA_ALREADY_ENABLED");
    let (status, corps, _) = appel_confirme(
        &ctx.app,
        CHEMIN_CONFIRMATION,
        &access_token,
        &confirmee,
        json!({ "code": code_totp(&manual_key, 0) }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "MFA_ALREADY_ENABLED");

    // 6. MFA actif : la connexion exige le second facteur et le code TOTP déjà
    //    utilisé pour la confirmation est refusé (anti-rejeu).
    let (status, connexion_mfa) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK, "connexion MFA : {connexion_mfa}");
    assert_eq!(connexion_mfa["mfa_required"], true);
    assert!(connexion_mfa.get("access_token").is_none());
    let ticket = connexion_mfa["mfa_ticket"]
        .as_str()
        .expect("mfa_ticket")
        .to_string();
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "code": code_confirme })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "rejeu du code de confirmation : {corps}"
    );
    assert_eq!(corps["code"], "MFA_CODE_INVALID");

    // Un pas TOTP non consommé ouvre la session.
    let (status, session, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "code": code_totp(&manual_key, 1) })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "vérification MFA : {session}");
    assert_eq!(session["selection_required"], false);
    assert!(
        session["access_token"]
            .as_str()
            .is_some_and(|jeton| !jeton.is_empty())
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi()
-> anyhow::Result<()> {
    let ctx = preparer_contexte(AuthConfig::pour_tests_avec_cle_mfa()).await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &ctx.admin,
        format!("mfa-login-{suffixe}"),
        "Tenant MFA Connexion",
        "active",
    )
    .await?;
    let email = format!("mfa-login-{suffixe}@example.rdc");
    let mot_de_passe = "MotDePasseMfaLogin2026";
    let user_id = creer_utilisateur(&ctx.admin, &email, mot_de_passe, "active").await?;
    let membership_id = creer_appartenance(&ctx.admin, tenant, user_id, false).await?;
    let (manual_key, codes) = activer_mfa(&ctx.app, &email, mot_de_passe).await?;

    // 1. Connexion : le mot de passe seul n'émet aucun jeton ; un défi serveur
    //    (hachage SHA-256 du ticket, 5 minutes) est créé.
    let (status, corps) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK, "connexion : {corps}");
    assert_eq!(corps["mfa_required"], true);
    assert_eq!(corps["mfa_expires_in"], 300);
    assert_eq!(corps["user_id"], user_id.to_string());
    assert_eq!(corps["email"], email);
    assert!(corps.get("access_token").is_none());
    assert!(corps.get("refresh_token").is_none());
    assert!(corps.get("selection_ticket").is_none());
    let ticket = corps["mfa_ticket"]
        .as_str()
        .expect("mfa_ticket")
        .to_string();

    let (hache, consomme, expire_dans): (String, bool, i64) = sqlx::query_as(
        "SELECT ticket_hash, consumed_at IS NOT NULL,
                EXTRACT(EPOCH FROM (expires_at - now()))::bigint
         FROM mfa_challenges
         WHERE user_id = $1
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind(user_id)
    .fetch_one(&ctx.admin)
    .await?;
    assert_eq!(hache, hash_token(&ticket));
    assert_ne!(hache, ticket);
    assert!(!consomme, "défi non consommé avant vérification");
    assert!(
        (240..=300).contains(&expire_dans),
        "expiration attendue à ~5 minutes : {expire_dans}"
    );

    // 2. Validation des corps et des tickets avant toute vérification de code.
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "code": "123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    let (status, _, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({
            "mfa_ticket": ticket,
            "code": "123456",
            "recovery_code": codes[0]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": "pas-un-ticket", "code": "123456" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_TICKET_INVALID");

    // Ticket signé du bon secret mais sans défi serveur pour le compte visé.
    let maintenant = crate::session::maintenant_unix();
    let forge = sign_mfa_challenge_ticket(
        ctx.state.auth.secret(),
        &MfaTicketClaims {
            sub: Uuid::now_v7(),
            empreinte: "0123456789abcdef".to_string(),
            remplacement: None,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + 300,
        },
    );
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": forge, "code": code_totp(&manual_key, 1) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_TICKET_INVALID");

    // 3. Code mal formé puis code hors fenêtre : 401 générique, audité sans le code.
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "code": "12ab34" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_CODE_INVALID");
    let mauvais_code = code_totp(&manual_key, 10);
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "code": mauvais_code })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_CODE_INVALID");

    let evenements = evenements_audit(&ctx.admin, tenant.as_uuid(), user_id).await?;
    let echec = evenements
        .iter()
        .find(|(action, metadata)| {
            action == "iam.mfa_failed"
                && metadata["reason"] == "invalid_code"
                && metadata["context"] == "login"
        })
        .expect("audit iam.mfa_failed");
    assert_eq!(echec.1["method"], "totp");
    assert_eq!(echec.1["email_masked"], "m***@example.rdc");
    assert!(!echec.1.to_string().contains(&mauvais_code));
    assert!(!format!("{evenements:?}").contains(&ticket));

    // 4. Code TOTP valide (pas suivant non consommé) : session ouverte, défi
    //    consommé, pas TOTP enregistré, audits avec méthode MFA.
    let step_avant: Option<i64> =
        sqlx::query_scalar("SELECT last_used_step FROM mfa_credentials WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&ctx.admin)
            .await?;
    let code_valide = code_totp(&manual_key, 1);
    let (status, session, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "code": code_valide })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "vérification MFA : {session}");
    assert_eq!(session["selection_required"], false);
    assert_eq!(session["user_id"], user_id.to_string());
    assert_eq!(session["email"], email);
    assert_eq!(session["tenant"]["tenant_id"], tenant.as_uuid().to_string());
    assert_eq!(
        session["tenant"]["membership_id"],
        membership_id.to_string()
    );
    assert_eq!(session["token_type"], "Bearer");
    assert_eq!(session["expires_in"], ACCESS_TOKEN_TTL_SECONDS);
    assert!(
        session["access_token"]
            .as_str()
            .is_some_and(|jeton| !jeton.is_empty())
    );
    assert!(
        session["refresh_token"]
            .as_str()
            .is_some_and(|jeton| !jeton.is_empty())
    );

    let consomme: bool = sqlx::query_scalar(
        "SELECT consumed_at IS NOT NULL FROM mfa_challenges WHERE ticket_hash = $1",
    )
    .bind(hash_token(&ticket))
    .fetch_one(&ctx.admin)
    .await?;
    assert!(consomme, "défi consommé après succès");
    let step_apres: Option<i64> =
        sqlx::query_scalar("SELECT last_used_step FROM mfa_credentials WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&ctx.admin)
            .await?;
    assert!(
        step_apres.is_some_and(|apres| step_avant.is_none_or(|avant| apres > avant)),
        "pas TOTP consommé : {step_avant:?} → {step_apres:?}"
    );

    let evenements = evenements_audit(&ctx.admin, tenant.as_uuid(), user_id).await?;
    let verifie = evenements
        .iter()
        .find(|(action, _)| action == "iam.mfa_verified")
        .expect("audit iam.mfa_verified");
    assert_eq!(verifie.1["method"], "totp");
    assert_eq!(verifie.1["context"], "login");
    let succes = evenements
        .iter()
        .find(|(action, metadata)| action == "iam.login_succeeded" && metadata["mfa"] == "totp")
        .expect("audit iam.login_succeeded avec méthode MFA");
    assert_eq!(succes.1["email_masked"], "m***@example.rdc");
    let session_event = evenements
        .iter()
        .find(|(action, metadata)| action == "iam.session_created" && metadata["mfa"] == "totp")
        .expect("audit iam.session_created avec méthode MFA");
    assert_eq!(session_event.1["method"], "password");
    assert!(!format!("{evenements:?}").contains(&code_valide));

    // 5. Rejeu : le défi consommé est refusé avant toute vérification de code ;
    //    un même pas TOTP ne peut pas servir deux fois.
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "code": code_valide })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        corps["code"], "MFA_TICKET_INVALID",
        "défi déjà consommé : {corps}"
    );

    let (status, connexion2) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK);
    let ticket2 = connexion2["mfa_ticket"]
        .as_str()
        .expect("mfa_ticket 2")
        .to_string();
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket2, "code": code_valide })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "anti-rejeu TOTP : {corps}"
    );
    assert_eq!(corps["code"], "MFA_CODE_INVALID");

    // 6. Code de secours (saisie normalisée : minuscules, espace au lieu du
    //    tiret) : session ouverte, code consommé, audité sans le code.
    let code_secours_saisi = codes[0].to_lowercase().replace('-', " ");
    let (status, session_secours, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket2, "recovery_code": code_secours_saisi })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "vérification par code de secours : {session_secours}"
    );
    assert_eq!(session_secours["selection_required"], false);
    assert!(
        session_secours["access_token"]
            .as_str()
            .is_some_and(|jeton| !jeton.is_empty())
    );
    let utilise: bool = sqlx::query_scalar(
        "SELECT used_at IS NOT NULL FROM mfa_recovery_codes
         WHERE user_id = $1 AND code_hash = $2",
    )
    .bind(user_id)
    .bind(hacher_code_secours(&codes[0]).expect("hachage"))
    .fetch_one(&ctx.admin)
    .await?;
    assert!(utilise, "code de secours consommé définitivement");

    let evenements = evenements_audit(&ctx.admin, tenant.as_uuid(), user_id).await?;
    let verifie_secours = evenements
        .iter()
        .find(|(action, metadata)| {
            action == "iam.mfa_verified" && metadata["method"] == "recovery_code"
        })
        .expect("audit iam.mfa_verified recovery_code");
    assert_eq!(verifie_secours.1["context"], "login");
    assert!(
        evenements
            .iter()
            .any(|(action, metadata)| action == "iam.login_succeeded"
                && metadata["mfa"] == "recovery_code"),
        "audit iam.login_succeeded avec mfa recovery_code"
    );
    assert!(!format!("{evenements:?}").contains(&codes[0]));

    // 7. Usage unique : le même code de secours est refusé à la connexion suivante.
    let (status, connexion3) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK);
    let ticket3 = connexion3["mfa_ticket"]
        .as_str()
        .expect("mfa_ticket 3")
        .to_string();
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket3, "recovery_code": codes[0] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_CODE_INVALID");
    let restants: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM mfa_recovery_codes WHERE user_id = $1 AND used_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(&ctx.admin)
    .await?;
    assert_eq!(restants, MFA_RECOVERY_CODE_COUNT as i64 - 1);

    // 8. Défi expiré côté serveur : 401 MFA_TICKET_INVALID même avec un code
    //    TOTP valide et un jeton JWT encore non expiré.
    sqlx::query(
        "UPDATE mfa_challenges
         SET created_at = now() - interval '10 minutes',
             expires_at = now() - interval '5 minutes'
         WHERE ticket_hash = $1",
    )
    .bind(hash_token(&ticket3))
    .execute(&ctx.admin)
    .await?;
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket3, "code": code_totp(&manual_key, 1) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_TICKET_INVALID");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_roles_sensibles_sans_mfa_imposent_l_enrolement_et_la_connexion_se_poursuit()
-> anyhow::Result<()> {
    let ctx = preparer_contexte(AuthConfig::pour_tests_avec_cle_mfa()).await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let mot_de_passe = "MotDePasseRoleSensible2026";

    // 1. Promoteur (propriétaire d'un établissement actif, is_owner = true).
    let tenant = creer_tenant(
        &ctx.admin,
        format!("mfa-owner-{suffixe}"),
        "Tenant Promoteur",
        "active",
    )
    .await?;
    let email = format!("owner-{suffixe}@example.rdc");
    let user_id = creer_utilisateur(&ctx.admin, &email, mot_de_passe, "active").await?;
    let membership_id = creer_appartenance(&ctx.admin, tenant, user_id, true).await?;

    let (status, corps) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK, "connexion promoteur : {corps}");
    assert_eq!(corps["mfa_enrollment_required"], true);
    assert_eq!(corps["mfa_enrollment_expires_in"], 600);
    assert_eq!(corps["user_id"], user_id.to_string());
    assert_eq!(corps["email"], email);
    assert!(corps.get("access_token").is_none());
    assert!(corps.get("selection_ticket").is_none());
    let ticket = corps["mfa_enrollment_ticket"]
        .as_str()
        .expect("mfa_enrollment_ticket")
        .to_string();

    // Ticket d'enrôlement invalide ou absent : refusé avant tout enrôlement.
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_ENROLEMENT,
        None,
        Some(json!({ "enrollment_ticket": "pas-un-ticket" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "MFA_ENROLLMENT_TICKET_INVALID");
    let (status, corps, _) =
        appel(&ctx.app, "POST", CHEMIN_ENROLEMENT, None, Some(json!({}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    let mfa_active_avant: bool = sqlx::query_scalar("SELECT mfa_enabled FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&ctx.admin)
        .await?;
    assert!(!mfa_active_avant, "aucun enrôlement sans ticket valide");

    // 2. Enrôlement puis confirmation depuis le ticket : la session scopée est
    //    émise dans la même réponse que les codes de secours.
    let (status, enrolement, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_ENROLEMENT,
        None,
        Some(json!({ "enrollment_ticket": ticket })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "enrôlement via ticket : {enrolement}"
    );
    let manual_key = enrolement["manual_key"]
        .as_str()
        .expect("manual_key")
        .to_string();
    assert_eq!(enrolement["account_name"], email);
    assert_eq!(enrolement["issuer"], MFA_ISSUER);
    let (status, confirmation, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_CONFIRMATION,
        None,
        Some(json!({
            "enrollment_ticket": ticket,
            "code": code_totp(&manual_key, 0)
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "confirmation via ticket : {confirmation}"
    );
    assert_eq!(confirmation["enabled"], true);
    assert_eq!(
        confirmation["recovery_codes"].as_array().map(Vec::len),
        Some(MFA_RECOVERY_CODE_COUNT)
    );
    assert_eq!(confirmation["selection_required"], false);
    assert_eq!(confirmation["user_id"], user_id.to_string());
    assert_eq!(confirmation["email"], email);
    assert_eq!(
        confirmation["tenant"]["tenant_id"],
        tenant.as_uuid().to_string()
    );
    assert_eq!(
        confirmation["tenant"]["membership_id"],
        membership_id.to_string()
    );
    assert!(
        confirmation["access_token"]
            .as_str()
            .is_some_and(|jeton| !jeton.is_empty()),
        "session ouverte à la confirmation : {confirmation}"
    );
    assert!(
        confirmation["refresh_token"]
            .as_str()
            .is_some_and(|jeton| !jeton.is_empty()),
        "jeton de rafraîchissement émis : {confirmation}"
    );

    let evenements = evenements_audit(&ctx.admin, tenant.as_uuid(), user_id).await?;
    let debut = evenements
        .iter()
        .find(|(action, _)| action == "iam.mfa_enrollment_started")
        .expect("audit iam.mfa_enrollment_started");
    assert_eq!(debut.1["context"], "login");
    let actif = evenements
        .iter()
        .find(|(action, _)| action == "iam.mfa_enabled")
        .expect("audit iam.mfa_enabled");
    assert_eq!(actif.1["context"], "login");
    assert!(
        evenements
            .iter()
            .any(|(action, metadata)| action == "iam.login_succeeded" && metadata["mfa"] == "totp"),
        "audit iam.login_succeeded avec mfa totp"
    );
    assert!(
        evenements
            .iter()
            .any(|(action, metadata)| action == "iam.session_created" && metadata["mfa"] == "totp"),
        "audit iam.session_created avec mfa totp"
    );

    // 3. Rôle global SUPER_ADMIN : MFA exigé même sans appartenance propriétaire.
    let email_admin = format!("super-admin-{suffixe}@example.rdc");
    let user_admin = creer_utilisateur(&ctx.admin, &email_admin, mot_de_passe, "active").await?;
    creer_appartenance(&ctx.admin, tenant, user_admin, false).await?;
    sqlx::query(
        "INSERT INTO global_role_assignments (user_id, role_code) VALUES ($1, 'SUPER_ADMIN')",
    )
    .bind(user_admin)
    .execute(&ctx.admin)
    .await?;
    let (status, corps) = connexion(&ctx.app, &email_admin, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        corps["mfa_enrollment_required"], true,
        "rôle sensible sans MFA : {corps}"
    );
    assert!(corps.get("access_token").is_none());

    // 4. Promoteur multi-établissements : la confirmation renvoie la sélection
    //    d'établissement (aucun jeton de session avant le choix).
    let tenant_b = creer_tenant(
        &ctx.admin,
        format!("mfa-owner-b-{suffixe}"),
        "Tenant Promoteur B",
        "active",
    )
    .await?;
    let email_multi = format!("owner-multi-{suffixe}@example.rdc");
    let user_multi = creer_utilisateur(&ctx.admin, &email_multi, mot_de_passe, "active").await?;
    creer_appartenance(&ctx.admin, tenant, user_multi, true).await?;
    creer_appartenance(&ctx.admin, tenant_b, user_multi, true).await?;
    let (status, corps) = connexion(&ctx.app, &email_multi, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(corps["mfa_enrollment_required"], true);
    let ticket_multi = corps["mfa_enrollment_ticket"]
        .as_str()
        .expect("ticket multi")
        .to_string();
    let (status, enrolement, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_ENROLEMENT,
        None,
        Some(json!({ "enrollment_ticket": ticket_multi })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cle_multi = enrolement["manual_key"]
        .as_str()
        .expect("manual_key multi")
        .to_string();
    let (status, confirmation, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_CONFIRMATION,
        None,
        Some(json!({
            "enrollment_ticket": ticket_multi,
            "code": code_totp(&cle_multi, 0)
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "confirmation multi : {confirmation}"
    );
    assert_eq!(confirmation["enabled"], true);
    assert_eq!(
        confirmation["recovery_codes"].as_array().map(Vec::len),
        Some(MFA_RECOVERY_CODE_COUNT)
    );
    assert_eq!(confirmation["selection_required"], true);
    assert!(
        confirmation["selection_ticket"]
            .as_str()
            .is_some_and(|jeton| !jeton.is_empty()),
        "ticket de sélection émis : {confirmation}"
    );
    assert!(
        confirmation["access_token"].is_null(),
        "aucun jeton de session avant la sélection d'établissement"
    );
    assert_eq!(
        confirmation["memberships"].as_array().map(Vec::len),
        Some(2)
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn limitation_des_tentatives_mfa_et_refus_sans_cle_de_chiffrement() -> anyhow::Result<()> {
    let ctx = preparer_contexte(AuthConfig::pour_tests_avec_cle_mfa()).await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &ctx.admin,
        format!("mfa-throttle-{suffixe}"),
        "Tenant MFA Limite",
        "active",
    )
    .await?;
    let email = format!("mfa-throttle-{suffixe}@example.rdc");
    let mot_de_passe = "MotDePasseMfaLimite2026";
    let user_id = creer_utilisateur(&ctx.admin, &email, mot_de_passe, "active").await?;
    creer_appartenance(&ctx.admin, tenant, user_id, false).await?;
    let (manual_key, _codes) = activer_mfa(&ctx.app, &email, mot_de_passe).await?;

    // 1. Vérification MFA : les 4 premiers échecs sont des 401 génériques, le
    //    5e déclenche 429 TOO_MANY_ATTEMPTS avec Retry-After.
    let (status, reponse_connexion) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK);
    let ticket = reponse_connexion["mfa_ticket"]
        .as_str()
        .expect("mfa_ticket")
        .to_string();
    let mauvais_code = code_totp(&manual_key, 10);
    let mut secondes_verrou: Option<i64> = None;
    for tentative in 1..=6 {
        let (status, corps, headers) = appel(
            &ctx.app,
            "POST",
            CHEMIN_VERIFICATION,
            None,
            Some(json!({ "mfa_ticket": ticket, "code": mauvais_code })),
        )
        .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
            assert_eq!(
                tentative, 5,
                "le verrouillage démarre au 5e échec, pas au {tentative}e"
            );
            secondes_verrou = headers
                .get(header::RETRY_AFTER)
                .and_then(|valeur| valeur.to_str().ok())
                .and_then(|valeur| valeur.parse::<i64>().ok());
            break;
        }
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "tentative {tentative} : {corps}"
        );
        assert_eq!(corps["code"], "MFA_CODE_INVALID");
    }
    let secondes = secondes_verrou.expect("429 et Retry-After attendus au 5e échec");
    assert!(secondes >= 1, "Retry-After positif : {secondes}");

    // Pendant le verrou, même un code TOTP valide est refusé (429).
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "code": code_totp(&manual_key, 1) })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "verrou actif : {corps}"
    );
    assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
    let evenements = evenements_audit(&ctx.admin, tenant.as_uuid(), user_id).await?;
    let limite = evenements
        .iter()
        .find(|(action, metadata)| {
            action == "iam.mfa_failed" && metadata["reason"] == "rate_limited"
        })
        .expect("audit iam.mfa_failed rate_limited");
    assert_eq!(limite.1["context"], "login");
    assert!(!limite.1.to_string().contains(&mauvais_code));

    // 2. Confirmation d'enrôlement : même limitation progressive par compte,
    //    clé distincte du verrou de vérification (5e échec → 429).
    sqlx::query("DELETE FROM login_throttles WHERE key_hash = $1")
        .bind(iam::login_throttle_key(&email))
        .execute(&ctx.admin)
        .await?;
    let email2 = format!("mfa-confirm-{suffixe}@example.rdc");
    let user2 = creer_utilisateur(&ctx.admin, &email2, mot_de_passe, "active").await?;
    creer_appartenance(&ctx.admin, tenant, user2, false).await?;
    let (status, connexion2) = connexion(&ctx.app, &email2, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK);
    let access_token2 = connexion2["access_token"]
        .as_str()
        .expect("access_token")
        .to_string();
    let confirmee2 = confirmer_identite(&ctx.app, &access_token2, mot_de_passe).await;
    let (status, _, _) = appel_confirme(
        &ctx.app,
        CHEMIN_ENROLEMENT,
        &access_token2,
        &confirmee2,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let mut confirme_verrou = false;
    for tentative in 1..=6 {
        let (status, corps, headers) = appel_confirme(
            &ctx.app,
            CHEMIN_CONFIRMATION,
            &access_token2,
            &confirmee2,
            json!({ "code": "12ab" }),
        )
        .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            assert_eq!(corps["code"], "TOO_MANY_ATTEMPTS");
            assert_eq!(tentative, 5);
            assert!(
                headers
                    .get(header::RETRY_AFTER)
                    .and_then(|valeur| valeur.to_str().ok())
                    .is_some(),
                "Retry-After présent"
            );
            confirme_verrou = true;
            break;
        }
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "confirmation {tentative} : {corps}"
        );
        assert_eq!(corps["code"], "MFA_CODE_INVALID");
    }
    assert!(confirme_verrou, "limitation progressive à la confirmation");

    // 3. Sans AUTH_MFA_ENCRYPTION_KEY : l'état reste lisible mais l'enrôlement
    //    et la confirmation répondent 503 MFA_UNAVAILABLE.
    let mut etat_sans_cle = ctx.state.clone();
    etat_sans_cle.auth = AuthConfig::pour_tests_sans_cle_mfa();
    let app_sans_cle = crate::build_app(etat_sans_cle);
    let email3 = format!("mfa-sans-cle-{suffixe}@example.rdc");
    creer_utilisateur(&ctx.admin, &email3, mot_de_passe, "active").await?;
    let user3 = sqlx::query_scalar::<_, Uuid>("SELECT id FROM users WHERE email = $1")
        .bind(&email3)
        .fetch_one(&ctx.admin)
        .await?;
    creer_appartenance(&ctx.admin, tenant, user3, false).await?;
    let (status, connexion3) = connexion(&app_sans_cle, &email3, mot_de_passe).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "connexion sans clé MFA : {connexion3}"
    );
    let access_token3 = connexion3["access_token"]
        .as_str()
        .expect("access_token sans clé")
        .to_string();
    let (status, etat, _) =
        appel(&app_sans_cle, "GET", CHEMIN_MFA, Some(&access_token3), None).await;
    assert_eq!(status, StatusCode::OK, "état MFA lisible sans clé : {etat}");
    let confirmee3 = confirmer_identite(&app_sans_cle, &access_token3, mot_de_passe).await;
    let (status, corps, _) = appel_confirme(
        &app_sans_cle,
        CHEMIN_ENROLEMENT,
        &access_token3,
        &confirmee3,
        json!({}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "enrôlement sans clé : {corps}"
    );
    assert_eq!(corps["code"], "MFA_UNAVAILABLE");
    assert!(
        !corps.to_string().contains("manual_key"),
        "aucun secret émis sans clé"
    );
    let (status, corps, _) = appel_confirme(
        &ctx.app,
        CHEMIN_ENROLEMENT,
        &access_token3,
        &confirmee3,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cle3 = corps["manual_key"]
        .as_str()
        .expect("manual_key")
        .to_string();
    let (status, corps, _) = appel_confirme(
        &app_sans_cle,
        CHEMIN_CONFIRMATION,
        &access_token3,
        &confirmee3,
        json!({ "code": code_totp(&cle3, 0) }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "confirmation sans clé : {corps}"
    );
    assert_eq!(corps["code"], "MFA_UNAVAILABLE");
    let toujours_inactif: bool =
        sqlx::query_scalar("SELECT NOT mfa_enabled FROM users WHERE id = $1")
            .bind(user3)
            .fetch_one(&ctx.admin)
            .await?;
    assert!(
        toujours_inactif,
        "le MFA n'est pas activé sans clé de chiffrement"
    );

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn step_up_accepte_mot_de_passe_totp_ou_code_de_secours_et_audite() -> anyhow::Result<()> {
    let ctx = preparer_contexte(AuthConfig::pour_tests_avec_cle_mfa()).await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &ctx.admin,
        format!("mfa-stepup-{suffixe}"),
        "Tenant Step-Up",
        "active",
    )
    .await?;
    let email = format!("mfa-stepup-{suffixe}@example.rdc");
    let mot_de_passe = "MotDePasseStepUp2026";
    let user_id = creer_utilisateur(&ctx.admin, &email, mot_de_passe, "active").await?;
    let membership_id = creer_appartenance(&ctx.admin, tenant, user_id, false).await?;
    let (manual_key, codes) = activer_mfa(&ctx.app, &email, mot_de_passe).await?;

    // Session ouverte par code de secours : le pas TOTP n'est pas consommé par
    // la connexion, ce qui laisse des pas disponibles pour le step-up TOTP.
    let (status, reponse_connexion) = connexion(&ctx.app, &email, mot_de_passe).await;
    assert_eq!(status, StatusCode::OK);
    let ticket = reponse_connexion["mfa_ticket"]
        .as_str()
        .expect("mfa_ticket")
        .to_string();
    let (status, session, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": ticket, "recovery_code": codes[0] })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "connexion via code de secours : {session}"
    );
    let access_token = session["access_token"]
        .as_str()
        .expect("access_token")
        .to_string();
    let session_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM sessions
         WHERE user_id = $1 AND status = 'active'
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(user_id)
    .fetch_one(&ctx.admin)
    .await?;

    // 1. Validation du corps : exactement un moyen, action bornée.
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({})),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "aucun moyen : {corps}"
    );
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    let (status, _, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "password": mot_de_passe, "code": code_totp(&manual_key, 1) })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "deux moyens refusés"
    );
    let (status, _, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "password": mot_de_passe, "action": "a".repeat(65) })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "action trop longue refusée"
    );

    // 2. Mot de passe incorrect : 401 STEP_UP_FAILED audité.
    let mauvais_mot_de_passe = "MauvaisMotDePasse2026";
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "password": mauvais_mot_de_passe, "action": "factures.annuler" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "mot de passe incorrect : {corps}"
    );
    assert_eq!(corps["code"], "STEP_UP_FAILED");

    // 3. Mot de passe correct : jeton de step-up lié à la session (5 minutes).
    let (status, reauth, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "password": mot_de_passe, "action": "factures.annuler" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "step-up mot de passe : {reauth}");
    assert_eq!(reauth["expires_in"], 300);
    let jeton = reauth["step_up_token"]
        .as_str()
        .expect("step_up_token")
        .to_string();
    let claims = verify_step_up_token(
        ctx.state.auth.secret(),
        &jeton,
        crate::session::maintenant_unix(),
    )
    .expect("jeton de step-up valide");
    assert_eq!(claims.sub, user_id);
    assert_eq!(claims.sid, session_id);
    assert_eq!(claims.tenant_id.as_uuid(), tenant.as_uuid());

    // Garde partagée des futurs endpoints sensibles : session courante acceptée,
    // autre utilisateur / session / établissement refusés.
    let contexte = contexte_requete();
    let session_courante =
        contexte_session(user_id, session_id, tenant.as_uuid(), membership_id, &email);
    assert!(
        crate::mfa::valider_jeton_step_up(
            &ctx.state,
            &contexte,
            &entetes_step_up(&jeton),
            &session_courante
        )
        .is_ok(),
        "jeton valide pour la session courante"
    );
    assert!(
        crate::mfa::valider_jeton_step_up(
            &ctx.state,
            &contexte,
            &entetes_step_up(&jeton),
            &contexte_session(
                Uuid::now_v7(),
                session_id,
                tenant.as_uuid(),
                membership_id,
                &email
            )
        )
        .is_err(),
        "autre utilisateur refusé"
    );

    // 4. Step-up TOTP (pas suivant non consommé), puis rejeu du même pas refusé.
    let code_totp_step_up = code_totp(&manual_key, 1);
    let (status, reauth_totp, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "code": code_totp_step_up, "action": "notes.verrouiller" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "step-up TOTP : {reauth_totp}");
    assert!(
        reauth_totp["step_up_token"]
            .as_str()
            .is_some_and(|valeur| !valeur.is_empty())
    );
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "code": code_totp_step_up })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "rejeu TOTP step-up : {corps}"
    );
    assert_eq!(corps["code"], "STEP_UP_FAILED");

    // 5. Step-up par code de secours (usage unique) puis rejeu refusé.
    let (status, reauth_secours, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "recovery_code": codes[1], "action": "bulletins.publier" })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "step-up code de secours : {reauth_secours}"
    );
    let utilise: bool = sqlx::query_scalar(
        "SELECT used_at IS NOT NULL FROM mfa_recovery_codes
         WHERE user_id = $1 AND code_hash = $2",
    )
    .bind(user_id)
    .bind(hacher_code_secours(&codes[1]).expect("hachage"))
    .fetch_one(&ctx.admin)
    .await?;
    assert!(utilise, "code de secours consommé par le step-up");
    let (status, corps, _) = appel(
        &ctx.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(&access_token),
        Some(json!({ "recovery_code": codes[1] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "STEP_UP_FAILED");

    // 6. Audits step-up dans l'établissement de la session, sans codes ni jetons.
    let evenements = evenements_audit(&ctx.admin, tenant.as_uuid(), user_id).await?;
    let echec = evenements
        .iter()
        .find(|(action, metadata)| {
            action == "iam.step_up_failed" && metadata["reason"] == "invalid_password"
        })
        .expect("audit iam.step_up_failed invalid_password");
    assert_eq!(echec.1["method"], "password");
    assert_eq!(echec.1["action"], "factures.annuler");
    assert_eq!(echec.1["session_id"], session_id.to_string());
    for (methode, action) in [
        ("password", "factures.annuler"),
        ("totp", "notes.verrouiller"),
        ("recovery_code", "bulletins.publier"),
    ] {
        let accorde = evenements
            .iter()
            .find(|(evenement, metadata)| {
                evenement == "iam.step_up_granted"
                    && metadata["method"] == methode
                    && metadata["action"] == action
            })
            .unwrap_or_else(|| {
                panic!("audit iam.step_up_granted method={methode} action={action} absent")
            });
        assert_eq!(accorde.1["user_id"], user_id.to_string());
        assert_eq!(accorde.1["session_id"], session_id.to_string());
    }
    let audite = format!("{evenements:?}");
    assert!(
        !audite.contains(&jeton),
        "le jeton de step-up n'est jamais audité"
    );
    assert!(!audite.contains(&code_totp_step_up));
    assert!(!audite.contains(&codes[1]));
    assert!(!audite.contains(&manual_key));

    Ok(())
}

const MOT_DE_PASSE_BANC: &str = "MotDePasseBanc2026";

/// Compte du banc portant `role`, avec un mot de passe connu.
async fn compte_du_banc(banc: &Banc, role: &str) -> Compte {
    let compte = banc.compte(role).await;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(compte.user_id)
        .bind(hash_password(MOT_DE_PASSE_BANC).expect("hachage Argon2id"))
        .execute(&banc.admin)
        .await
        .expect("mot de passe");
    compte
}

async fn second_facteur_prepare(banc: &Banc, compte: &Compte) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mfa_credentials WHERE user_id = $1)")
        .bind(compte.user_id)
        .fetch_one(&banc.admin)
        .await
        .expect("lecture du second facteur")
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn ajouter_un_second_facteur_depuis_une_session_demande_de_confirmer_son_identite() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let compte = compte_du_banc(&banc, "DIRECTEUR").await;
    let session = compte.jeton.trim_start_matches("Bearer ");
    let etrangere = banc.confirmation(&banc.directeur);
    let confirmee = confirmer_identite(&banc.app, session, MOT_DE_PASSE_BANC).await;

    let refuser = async |chemin: &str, corps: Value| {
        let (sans, reponse, _) = appel(
            &banc.app,
            "POST",
            chemin,
            Some(session),
            Some(corps.clone()),
        )
        .await;
        assert_eq!(sans, StatusCode::UNAUTHORIZED, "{chemin} : {reponse}");
        assert_eq!(reponse["code"], "STEP_UP_REQUIRED");
        let (dun_autre, reponse, _) =
            appel_confirme(&banc.app, chemin, session, &etrangere, corps).await;
        assert_eq!(dun_autre, StatusCode::UNAUTHORIZED, "{chemin} : {reponse}");
        assert_eq!(reponse["code"], "STEP_UP_REQUIRED");
    };

    refuser(CHEMIN_ENROLEMENT, json!({})).await;
    assert!(!second_facteur_prepare(&banc, &compte).await);
    let (status, enrolement, _) =
        appel_confirme(&banc.app, CHEMIN_ENROLEMENT, session, &confirmee, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{enrolement}");

    // Un second facteur préparé mais pas encore activé ne confirme rien.
    let code = code_totp(enrolement["manual_key"].as_str().expect("clé"), 0);
    let (status, reponse, _) = appel(
        &banc.app,
        "POST",
        CHEMIN_STEP_UP,
        Some(session),
        Some(json!({ "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(reponse["code"], "MFA_NOT_ENABLED");

    refuser(CHEMIN_CONFIRMATION, json!({ "code": code })).await;
    let (_, etat) = banc.appeler("GET", CHEMIN_MFA, &compte, None).await;
    assert_eq!(etat["mfa_enabled"], false);
    let (status, reponse, _) = appel_confirme(
        &banc.app,
        CHEMIN_CONFIRMATION,
        session,
        &confirmee,
        json!({ "code": code }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse}");
    assert_eq!(reponse["enabled"], true);
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_second_facteur_confirme_une_identite_des_la_connexion_qui_l_a_utilise() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let compte = compte_du_banc(&banc, "DIRECTEUR").await;
    let session = compte.jeton.trim_start_matches("Bearer ");
    let (cle, codes) = activer_mfa(&banc.app, &compte.email, MOT_DE_PASSE_BANC)
        .await
        .expect("second facteur");
    let confirmer = async |session: &str, moyen: Value| {
        let (status, corps, _) = appel(
            &banc.app,
            "POST",
            CHEMIN_STEP_UP,
            Some(session),
            Some(moyen),
        )
        .await;
        (status, corps["code"].as_str().unwrap_or("").to_string())
    };

    // Activé depuis une session ouverte, il n'a encore servi à aucune connexion.
    let refus = (StatusCode::CONFLICT, "MFA_FIRST_LOGIN_REQUIRED".to_string());
    assert_eq!(
        confirmer(session, json!({ "code": code_totp(&cle, 1) })).await,
        refus
    );
    assert_eq!(
        confirmer(session, json!({ "recovery_code": codes[0] })).await,
        refus
    );
    let accord = (StatusCode::OK, String::new());
    assert_eq!(
        confirmer(session, json!({ "password": MOT_DE_PASSE_BANC })).await,
        accord
    );

    // Le refus n'a consommé ni le code de secours ni le code à six chiffres.
    let (_, reponse) = connexion(&banc.app, &compte.email, MOT_DE_PASSE_BANC).await;
    let (status, ouverte, _) = appel(
        &banc.app,
        "POST",
        CHEMIN_VERIFICATION,
        None,
        Some(json!({ "mfa_ticket": reponse["mfa_ticket"], "recovery_code": codes[0] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ouverte}");
    let nouvelle = ouverte["access_token"].as_str().expect("session");
    assert_eq!(
        confirmer(nouvelle, json!({ "code": code_totp(&cle, 1) })).await,
        accord
    );
    assert_eq!(
        confirmer(session, json!({ "recovery_code": codes[1] })).await,
        accord
    );
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_comptable_active_son_second_facteur_a_sa_prochaine_connexion() {
    let banc = Banc::nouveau(axum::Router::new()).await;
    let comptable = compte_du_banc(&banc, "COMPTABLE").await;
    let exige = async |compte: &Compte| {
        let (_, etat) = banc.appeler("GET", CHEMIN_MFA, compte, None).await;
        etat["mfa_required"].as_bool().expect("mfa_required")
    };

    let (status, reponse) = connexion(&banc.app, &comptable.email, MOT_DE_PASSE_BANC).await;
    assert_eq!(status, StatusCode::OK, "{reponse}");
    assert_eq!(reponse["mfa_enrollment_required"], true, "{reponse}");
    assert!(reponse.get("access_token").is_none());

    // La session déjà ouverte reste valable.
    assert!(exige(&comptable).await);
    let (status, _) = banc
        .appeler("GET", "/api/v1/auth/session", &comptable, None)
        .await;
    assert_eq!(status, StatusCode::OK);

    // Le ticket de la connexion suffit : le mot de passe vient d'être donné.
    let ticket = &reponse["mfa_enrollment_ticket"];
    let (status, enrolement, _) = appel(
        &banc.app,
        "POST",
        CHEMIN_ENROLEMENT,
        None,
        Some(json!({ "enrollment_ticket": ticket })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{enrolement}");
    let cle = enrolement["manual_key"].as_str().expect("clé");
    let (status, ouverte, _) = appel(
        &banc.app,
        "POST",
        CHEMIN_CONFIRMATION,
        None,
        Some(json!({ "enrollment_ticket": ticket, "code": code_totp(cle, 0) })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ouverte}");
    let (status, _, _) = appel(
        &banc.app,
        "POST",
        CHEMIN_STEP_UP,
        ouverte["access_token"].as_str(),
        Some(json!({ "code": code_totp(cle, 1) })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "cette connexion l'a déjà utilisé");

    // Le promoteur aussi, même s'il ne possède pas l'école. Ni les autres rôles,
    // ni un rôle de comptable qui n'a plus cours.
    assert!(exige(&banc.compte("PROMOTEUR").await).await);
    assert!(!exige(&banc.compte("DIRECTEUR").await).await);
    let (autre, _) = banc.autre_etablissement().await;
    let ailleurs = compte_du_banc(&banc, "ENSEIGNANT").await;
    sqlx::query(
        "WITH appartenance AS (
             INSERT INTO tenant_memberships (id, tenant_id, user_id, status, joined_at)
             VALUES (gen_random_uuid(), $1, $2, 'active', now()) RETURNING id)
         INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         SELECT gen_random_uuid(), $1, id, 'system', 'COMPTABLE', $2 FROM appartenance",
    )
    .bind(autre)
    .bind(ailleurs.user_id)
    .execute(&banc.admin)
    .await
    .expect("comptable d'une autre école");
    assert!(exige(&ailleurs).await);
    for (changement, encore) in [
        (
            "UPDATE tenants SET status = 'suspended' WHERE id = $1",
            false,
        ),
        ("UPDATE tenants SET status = 'active' WHERE id = $1", true),
        (
            "UPDATE tenant_memberships SET status = 'suspended' WHERE tenant_id = $1",
            false,
        ),
    ] {
        sqlx::query(changement)
            .bind(autre)
            .execute(&banc.admin)
            .await
            .expect("changement de statut");
        assert_eq!(exige(&ailleurs).await, encore, "{changement}");
    }
}
