//! Tests d'intégration HTTP de la vérification d'adresse e-mail (US-02-03,
//! FR-AUTH-005, UX-AUTH-06).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre : adresse vérifiée par l'acceptation d'une invitation, sans second
//! message, jeton à usage unique haché SHA-256 et expirant (24 h), y compris
//! expiration (410), rejeu et jeton invalide (404 génériques), renvoi sans
//! énumération de comptes (202 identique e-mail inconnu / vérifié / non
//! vérifié), invalidation du jeton précédent lors d'un renvoi, audit
//! `iam.email_verification_sent` / `iam.email_verified` par tenant actif sans
//! jeton ni e-mail complet, et zéro privilège direct de `app_rw` sur
//! `email_verifications`.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{
    EMAIL_VERIFICATION_EXPIRATION_HOURS, generate_invitation_token, hash_password, hash_token,
};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::mail::{MessageEmail, TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::state::{AppState, ReadinessConfig};
use crate::test_support::attendre;

const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

const CHEMIN_INVITATIONS: &str = "/api/v1/invitations";
const CHEMIN_ACTIVATION: &str = "/api/v1/invitations/accept";
const CHEMIN_VERIFIER: &str = "/api/v1/auth/verify-email";
const CHEMIN_RENVOI: &str = "/api/v1/auth/resend-verification";

const MESSAGE_RENVOI_GENERIQUE: &str =
    "Si un compte non vérifié correspond à cette adresse, un e-mail de vérification a été envoyé.";

fn requete_json(uri: &str, headers: &[(&str, &str)], corps: Value) -> Request<Body> {
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    for (nom, valeur) in headers {
        builder = builder.header(*nom, *valeur);
    }
    builder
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

/// Extrait le jeton du lien `/verifier-email?token=…` présent dans un e-mail.
fn extraire_jeton(corps: &str) -> String {
    let marqueur = "/verifier-email?token=";
    let debut = corps
        .find(marqueur)
        .map(|position| position + marqueur.len())
        .expect("lien /verifier-email dans le corps de l'e-mail");
    let jeton: String = corps[debut..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    assert_eq!(jeton.len(), 64, "jeton de 64 caractères hexadécimaux");
    jeton
}

async fn preparer_contexte() -> anyhow::Result<(
    sqlx::PgPool,
    sqlx::PgPool,
    Arc<TransportCapture>,
    AppState,
    axum::Router,
)> {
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

    let capture = Arc::new(TransportCapture::default());
    let mailer: Arc<dyn TransportEmail> = capture.clone();
    let state = AppState {
        tenant_db: TenantDb::new(app_pool.clone()),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer,
        auth: crate::state::AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    Ok((
        admin,
        app_pool,
        capture,
        state.clone(),
        crate::build_app(state),
    ))
}

/// Messages de vérification d'adresse uniquement (les invitations émettent
/// désormais leur propre e-mail depuis US-03-05).
fn messages_verification(capture: &TransportCapture) -> Vec<MessageEmail> {
    capture
        .messages()
        .into_iter()
        .filter(|message| message.sujet == "Vérifiez votre adresse e-mail")
        .collect()
}

/// Ces mêmes messages, dès qu'il y en a `nombre` : ils partent après la réponse.
async fn attendre_verifications(capture: &TransportCapture, nombre: usize) -> Vec<MessageEmail> {
    attendre(async || Some(messages_verification(capture)).filter(|recus| recus.len() >= nombre))
        .await
}

/// Recule de deux minutes l'émission des liens déjà envoyés à ce compte.
async fn vieillir_les_liens(admin: &sqlx::PgPool, user_id: Uuid) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE email_verifications SET created_at = created_at - interval '2 minutes'
         WHERE user_id = $1",
    )
    .bind(user_id)
    .execute(admin)
    .await?;
    Ok(())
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

/// Crée une invitation via l'API (session propriétaire, permission
/// `user.create`, US-03-05) et retourne le jeton brut.
async fn inviter(
    state: &AppState,
    app: &axum::Router,
    tenant: TenantId,
    owner: Uuid,
    membership_id: Uuid,
    email: &str,
) -> anyhow::Result<String> {
    let jetons =
        crate::session::creer_session(state, owner, tenant.as_uuid(), membership_id, None, None)
            .await
            .map_err(|_| anyhow::anyhow!("création de la session propriétaire refusée"))?;
    let bearer = format!("Bearer {}", jetons.access_token);
    let reponse = app
        .clone()
        .oneshot(requete_json(
            CHEMIN_INVITATIONS,
            &[("authorization", &bearer)],
            json!({ "email": email, "role_code": "ENSEIGNANT" }),
        ))
        .await
        .expect("réponse");
    let (status, corps) = lire_json(reponse).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "création d'invitation : {corps}"
    );
    Ok(corps["invitation_token"]
        .as_str()
        .expect("jeton d'invitation")
        .to_string())
}

async fn activer_compte(
    app: &axum::Router,
    jeton_invitation: &str,
    mot_de_passe: &str,
) -> (StatusCode, Value) {
    let reponse = app
        .clone()
        .oneshot(requete_json(
            CHEMIN_ACTIVATION,
            &[],
            json!({ "token": jeton_invitation, "password": mot_de_passe }),
        ))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn verifier_jeton(app: &axum::Router, jeton: &str) -> (StatusCode, Value) {
    let reponse = app
        .clone()
        .oneshot(requete_json(
            CHEMIN_VERIFIER,
            &[],
            json!({ "token": jeton }),
        ))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

async fn renvoyer_email(app: &axum::Router, email: &str) -> (StatusCode, Value) {
    let reponse = app
        .clone()
        .oneshot(requete_json(CHEMIN_RENVOI, &[], json!({ "email": email })))
        .await
        .expect("réponse");
    lire_json(reponse).await
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn accepter_une_invitation_verifie_l_adresse_sans_second_message() -> anyhow::Result<()> {
    let (admin, _, capture, state, app) = preparer_contexte().await?;
    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("preuve-{suffixe}"),
        "Tenant Preuve",
        "active",
    )
    .await?;
    let owner_email = format!("owner-preuve-{suffixe}@example.rdc");
    let owner = creer_utilisateur(&admin, &owner_email, "MotDePasseOwner2026", "active").await?;
    let membership_owner = creer_appartenance(&admin, tenant, owner, true).await?;

    let email = format!("invite-preuve-{suffixe}@example.rdc");
    let jeton = inviter(&state, &app, tenant, owner, membership_owner, &email).await?;
    let (status, corps) = activer_compte(&app, &jeton, "MotDePasseNouveau2026").await;
    assert_eq!(status, StatusCode::OK, "activation : {corps}");
    assert_eq!(corps["account_created"], true);
    assert_eq!(corps["password_set"], true);
    let user_id = Uuid::parse_str(corps["user_id"].as_str().expect("user_id"))?;

    let verifie: bool =
        sqlx::query_scalar("SELECT email_verified_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&admin)
            .await?;
    assert!(verifie);
    assert!(messages_verification(&capture).is_empty());
    let evenements = evenements_audit(&admin, tenant.as_uuid(), user_id).await?;
    let preuves: Vec<&Value> = evenements
        .iter()
        .filter(|(action, _)| action == "iam.email_verified")
        .map(|(_, metadata)| metadata)
        .collect();
    assert_eq!(preuves.len(), 1, "{evenements:?}");
    assert_eq!(preuves[0]["method"], "invitation");
    assert_eq!(preuves[0]["email_masked"], "i***@example.rdc");
    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_lien_de_verification_est_a_usage_unique_hashe_et_expirant() -> anyhow::Result<()> {
    let (admin, app_pool, capture, _, app) = preparer_contexte().await?;

    // `app_rw` n'a aucun accès direct à la table de plateforme.
    let acces = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM email_verifications")
        .fetch_one(&app_pool)
        .await
        .expect_err("app_rw ne doit pas lire directement email_verifications");
    assert_eq!(code_sqlstate(&acces).as_deref(), Some("42501"));

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("verif-{suffixe}"),
        "Tenant Vérification",
        "active",
    )
    .await?;

    // 1. Un compte à l'adresse non vérifiée demande son lien.
    let email_cree = format!("nouveau-verif-{suffixe}@example.rdc");
    let user_id = creer_utilisateur(&admin, &email_cree, "MotDePasseNouveau2026", "active").await?;
    creer_appartenance(&admin, tenant, user_id, false).await?;
    let (status, corps) = renvoyer_email(&app, &email_cree).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{corps}");

    let messages = attendre_verifications(&capture, 1).await;
    assert_eq!(messages.len(), 1, "un e-mail de vérification");
    let message = &messages[0];
    assert_eq!(message.destinataire, email_cree);
    assert_eq!(message.sujet, "Vérifiez votre adresse e-mail");
    let jeton = extraire_jeton(&message.corps_texte);

    // 2. Seul le hachage SHA-256 du jeton est stocké, avec expiration 24 h.
    let (hache_stocke, non_consomme, expiration_ok): (String, bool, bool) = sqlx::query_as(
        "SELECT token_hash,
                consumed_at IS NULL,
                expires_at BETWEEN now() + interval '23 hours' AND now() + interval '25 hours'
         FROM email_verifications
         WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(&admin)
    .await?;
    assert_eq!(hache_stocke, hash_token(&jeton));
    assert_ne!(hache_stocke, jeton);
    assert_eq!(hache_stocke.len(), 64);
    assert!(non_consomme);
    assert!(
        expiration_ok,
        "expiration attendue à ~{EMAIL_VERIFICATION_EXPIRATION_HOURS} h"
    );
    assert!(!message.corps_texte.contains(&hache_stocke));

    let verifie: bool =
        sqlx::query_scalar("SELECT email_verified_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&admin)
            .await?;
    assert!(!verifie, "l'adresse n'est pas vérifiée avant consommation");

    // Audit de l'émission : sans jeton ni e-mail en clair.
    let enfoui = attendre(async || {
        evenements_audit(&admin, tenant.as_uuid(), user_id)
            .await
            .expect("journal")
            .into_iter()
            .find(|(action, metadata)| {
                action == "iam.email_verification_sent" && metadata["reason"] == "resend"
            })
    })
    .await;
    assert_eq!(enfoui.1["email_masked"], "n***@example.rdc");
    assert!(!enfoui.1.to_string().contains(&jeton));
    assert!(!enfoui.1.to_string().contains(&email_cree));

    // 3. Jeton manquant → 422 ; inconnu → 404 générique.
    let reponse = app
        .clone()
        .oneshot(requete_json(CHEMIN_VERIFIER, &[], json!({ "token": "  " })))
        .await
        .expect("réponse");
    let (status, corps) = lire_json(reponse).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");

    let (status, corps) = verifier_jeton(&app, &"a".repeat(64)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "EMAIL_VERIFICATION_TOKEN_INVALID");

    // 4. Jeton valide → 200, email vérifié, jeton consommé, audité.
    let (status, corps) = verifier_jeton(&app, &jeton).await;
    assert_eq!(status, StatusCode::OK, "vérification : {corps}");
    assert_eq!(corps, json!({ "verified": true }));
    assert!(!corps.to_string().contains(&email_cree));

    let (verifie, consomme): (bool, bool) = sqlx::query_as(
        "SELECT u.email_verified_at IS NOT NULL, ev.consumed_at IS NOT NULL
         FROM users u
         JOIN email_verifications ev ON ev.user_id = u.id
         WHERE u.id = $1 AND ev.token_hash = $2",
    )
    .bind(user_id)
    .bind(hash_token(&jeton))
    .fetch_one(&admin)
    .await?;
    assert!(verifie);
    assert!(consomme);

    let evenements = evenements_audit(&admin, tenant.as_uuid(), user_id).await?;
    let verif_event = evenements
        .iter()
        .find(|(action, _)| action == "iam.email_verified")
        .expect("audit iam.email_verified");
    assert_eq!(verif_event.1["method"], "token");
    assert_eq!(verif_event.1["email_masked"], "n***@example.rdc");
    assert!(!verif_event.1.to_string().contains(&jeton));
    assert!(!verif_event.1.to_string().contains(&email_cree));

    // 5. Usage unique : le rejeu du même jeton est refusé (404 générique).
    let (status, corps) = verifier_jeton(&app, &jeton).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "EMAIL_VERIFICATION_TOKEN_INVALID");

    // 6. Jeton expiré → 410, adresse non vérifiée, jeton consommé (non rejouable).
    let email_expire = format!("expire-verif-{suffixe}@example.rdc");
    let user_expire =
        creer_utilisateur(&admin, &email_expire, "MotDePasseExpire2026", "active").await?;
    let (status, corps) = renvoyer_email(&app, &email_expire).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{corps}");
    let messages = attendre_verifications(&capture, 2).await;
    assert_eq!(messages.len(), 2);
    let jeton_expire = extraire_jeton(&messages[1].corps_texte);

    sqlx::query(
        "UPDATE email_verifications
         SET created_at = now() - interval '2 hours', expires_at = now() - interval '1 hour'
         WHERE token_hash = $1",
    )
    .bind(hash_token(&jeton_expire))
    .execute(&admin)
    .await?;

    let (status, corps) = verifier_jeton(&app, &jeton_expire).await;
    assert_eq!(status, StatusCode::GONE);
    assert_eq!(corps["code"], "EMAIL_VERIFICATION_TOKEN_EXPIRED");
    let verifie: bool =
        sqlx::query_scalar("SELECT email_verified_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_expire)
            .fetch_one(&admin)
            .await?;
    assert!(!verifie);
    let (status, corps) = verifier_jeton(&app, &jeton_expire).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "EMAIL_VERIFICATION_TOKEN_INVALID");

    Ok(())
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn renvoi_sans_enumeration_et_invalidation_du_jeton_precedent() -> anyhow::Result<()> {
    let (admin, _app_pool, capture, _, app) = preparer_contexte().await?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant = creer_tenant(
        &admin,
        format!("renvoi-{suffixe}"),
        "Tenant Renvoi",
        "active",
    )
    .await?;
    let owner_email = format!("owner-renvoi-{suffixe}@example.rdc");
    let owner = creer_utilisateur(&admin, &owner_email, "MotDePasseOwner2026", "active").await?;

    let email_non_verifie = format!("non-verifie-{suffixe}@example.rdc");
    let user_non_verifie = creer_utilisateur(
        &admin,
        &email_non_verifie,
        "MotDePasseNonVerifie2026",
        "active",
    )
    .await?;
    creer_appartenance(&admin, tenant, user_non_verifie, false).await?;

    // 1. Renvoi pour un compte actif non vérifié : 202 générique, nouvel
    //    e-mail, e-mail normalisé (espaces/casse).
    let (status, corps) =
        renvoyer_email(&app, &format!("  NON-VERIFIE-{suffixe}@Example.Rdc ")).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(corps["message"], MESSAGE_RENVOI_GENERIQUE);
    let messages = attendre_verifications(&capture, 1).await;
    assert_eq!(messages.len(), 1, "nouvel e-mail après renvoi");
    assert_eq!(messages[0].destinataire, email_non_verifie);
    let jeton_renvoye = extraire_jeton(&messages[0].corps_texte);

    attendre(async || {
        evenements_audit(&admin, tenant.as_uuid(), user_non_verifie)
            .await
            .expect("journal")
            .into_iter()
            .find(|(action, metadata)| {
                action == "iam.email_verification_sent" && metadata["reason"] == "resend"
            })
    })
    .await;

    // 2. Dans les deux minutes, un autre renvoi répond pareil, n'envoie rien et
    //    laisse ce lien valable.
    let (status, corps) = renvoyer_email(&app, &email_non_verifie).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(corps["message"], MESSAGE_RENVOI_GENERIQUE);
    assert_eq!(messages_verification(&capture).len(), 1, "aucun doublon");
    let liens: (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE consumed_at IS NULL)
         FROM email_verifications WHERE user_id = $1",
    )
    .bind(user_non_verifie)
    .fetch_one(&admin)
    .await?;
    assert_eq!(liens, (1, 1), "le premier lien reste le bon");

    // Passé ce délai, un renvoi invalide le jeton non consommé précédent : seul
    // le dernier jeton émis est valide.
    vieillir_les_liens(&admin, user_non_verifie).await?;
    let (status, _) = renvoyer_email(&app, &email_non_verifie).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let messages = attendre_verifications(&capture, 2).await;
    assert_eq!(messages.len(), 2);
    let dernier_jeton = extraire_jeton(&messages[1].corps_texte);
    assert_ne!(dernier_jeton, jeton_renvoye);

    let (status, corps) = verifier_jeton(&app, &jeton_renvoye).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "jeton précédent invalidé : {corps}"
    );
    assert_eq!(corps["code"], "EMAIL_VERIFICATION_TOKEN_INVALID");

    let (status, corps) = verifier_jeton(&app, &dernier_jeton).await;
    assert_eq!(status, StatusCode::OK, "dernier jeton valide : {corps}");
    assert_eq!(corps, json!({ "verified": true }));

    // 3. Non-énumération : e-mail inconnu, compte déjà vérifié ou désactivé
    //    → même réponse 202, aucun e-mail émis.
    let nombre_avant = messages_verification(&capture).len();
    for adresse in [
        format!("inconnu-{suffixe}@example.rdc"),
        email_non_verifie.clone(),
    ] {
        let (status, corps) = renvoyer_email(&app, &adresse).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(corps["message"], MESSAGE_RENVOI_GENERIQUE);
    }

    let email_desactive = format!("desactive-renvoi-{suffixe}@example.rdc");
    creer_utilisateur(
        &admin,
        &email_desactive,
        "MotDePasseDesactive2026",
        "disabled",
    )
    .await?;
    let (status, corps) = renvoyer_email(&app, &email_desactive).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(corps["message"], MESSAGE_RENVOI_GENERIQUE);

    assert_eq!(
        messages_verification(&capture).len(),
        nombre_avant,
        "aucun e-mail émis pour un compte inconnu, vérifié ou désactivé"
    );

    // 4. Validation de l'adresse : 422.
    for invalide in ["pas-un-email", ""] {
        let (status, corps) = renvoyer_email(&app, invalide).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(corps["code"], "VALIDATION_ERROR");
    }

    // 5. Un compte déjà actif et vérifié qui accepte une invitation d'un
    //    autre tenant n'émet pas de nouvel e-mail de vérification.
    let tenant_b = creer_tenant(
        &admin,
        format!("renvoi-b-{suffixe}"),
        "Tenant Renvoi B",
        "active",
    )
    .await?;
    let (jeton_invitation, hash_invitation) = generate_invitation_token(tenant_b);
    sqlx::query(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at)
         VALUES ($1, $2, $3, 'ENSEIGNANT', $4, 'pending', $5, now() + interval '1 hour')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(&email_non_verifie)
    .bind(&hash_invitation)
    .bind(owner)
    .execute(&admin)
    .await?;
    let nombre_avant = messages_verification(&capture).len();
    let (status, corps) = activer_compte(&app, &jeton_invitation, "MotDePasseIgnore2026").await;
    assert_eq!(status, StatusCode::OK, "seconde activation : {corps}");
    assert_eq!(corps["account_created"], false);
    assert_eq!(corps["password_set"], false);
    assert_eq!(
        messages_verification(&capture).len(),
        nombre_avant,
        "compte déjà vérifié : aucun nouvel e-mail de vérification"
    );

    Ok(())
}
