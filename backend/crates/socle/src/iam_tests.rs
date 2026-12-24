//! Test d'intégration HTTP des invitations et de l'activation (US-02-01,
//! US-03-05, FR-IAM-001, FR-IAM-002, UX-AUTH-07).
//!
//! Exécuté par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre :
//! - création d'invitation : session Bearer exigée (401 SESSION_INVALID),
//!   permission `user.create` (403 FORBIDDEN pour un membre sans permission),
//!   validation (422), réponse identique que l'e-mail corresponde ou non à un
//!   compte existant (non-énumération), jeton brut haché SHA-256 en base,
//!   remise du lien d'activation par e-mail (`invitation_email_sent`), audit
//!   `iam.invitation_created` sans jeton ni e-mail complet ;
//! - activation : politique de mot de passe (422), Argon2id, compte créé ou
//!   existant réutilisé (`account_created`), appartenance créée/réactivée,
//!   invitation à usage unique (rejeu → 404), expiration, révocation par une
//!   nouvelle invitation, refus des comptes désactivés et des tenants inactifs ;
//! - unicité des appartenances actives (409 + contrainte SQLSTATE 23505) ;
//! - jeton d'un autre tenant modifié → 404 générique sans donnée ;
//! - `app_rw` conserve zéro privilège direct sur `users` et `tenants`.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use iam::{hash_password, hash_token, token_tenant, verify_password};
use kernel::TenantId;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::TenantDb;
use tower::ServiceExt;
use uuid::Uuid;

use crate::mail::{TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::state::{AppState, ReadinessConfig};

const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

const CHEMIN_INVITATIONS: &str = "/api/v1/invitations";
const CHEMIN_ACTIVATION: &str = "/api/v1/invitations/accept";

/// En-tête `Authorization` porteur du jeton d'accès d'une session de test.
fn porteur(jetons: &crate::session::JetonsSession) -> (header::HeaderName, String) {
    (
        header::AUTHORIZATION,
        format!("Bearer {}", jetons.access_token),
    )
}

/// Crée une session directement en base (`session::creer_session`) : les
/// propriétaires sont soumis à l'enrôlement MFA au login (US-02-08).
async fn ouvrir_session(
    state: &AppState,
    user_id: Uuid,
    tenant_id: uuid::Uuid,
    membership_id: uuid::Uuid,
) -> crate::session::JetonsSession {
    crate::session::creer_session(state, user_id, tenant_id, membership_id, None, Some("test"))
        .await
        .unwrap_or_else(|_| panic!("création de session pour {user_id}"))
}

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

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn invitation_et_activation_respectent_les_regles_iam() -> anyhow::Result<()> {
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
    let app = crate::build_app(state.clone());

    // `app_rw` n'a aucun privilège direct sur les tables de plateforme : les
    // seuls chemins sont les fonctions `iam_*` (migrations 0004 et 0005).
    for table in ["users", "tenants", "login_throttles"] {
        let acces = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table}"
        )))
        .fetch_one(&app_pool)
        .await
        .expect_err("app_rw ne doit pas lire directement une table de plateforme");
        assert_eq!(
            code_sqlstate(&acces).as_deref(),
            Some("42501"),
            "privilège direct inattendu sur {table} : {acces:?}"
        );
    }

    let suffixe = Uuid::now_v7().simple().to_string();
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let tenant_c = TenantId::new();
    let owner_a = Uuid::now_v7();
    let propr_c = Uuid::now_v7();
    let outsider = Uuid::now_v7();
    let existant = Uuid::now_v7();
    let desactive = Uuid::now_v7();
    let hash_existant = hash_password("MotDePasseExistant2026").expect("hachage existant");
    let hash_desactive = hash_password("MotDePasseDesactive2026").expect("hachage désactivé");

    // Le tenant C est créé actif pour ouvrir une session, puis suspendu afin
    // de vérifier qu'une session devient immédiatement invalide (401).
    for (tenant, nom, statut) in [
        (tenant_a, "a", "active"),
        (tenant_b, "b", "active"),
        (tenant_c, "c", "active"),
    ] {
        sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, $4)")
            .bind(tenant.as_uuid())
            .bind(format!("iam-{nom}-{}", tenant.as_uuid().simple()))
            .bind(format!("Tenant IAM {nom}"))
            .bind(statut)
            .execute(&admin)
            .await?;
    }
    for (user, email, hash, statut) in [
        (
            owner_a,
            format!("owner-a-{suffixe}@example.rdc"),
            hash_existant.clone(),
            "active",
        ),
        (
            propr_c,
            format!("owner-c-{suffixe}@example.rdc"),
            hash_existant.clone(),
            "active",
        ),
        (
            outsider,
            format!("outsider-{suffixe}@example.rdc"),
            hash_existant.clone(),
            "active",
        ),
        (
            existant,
            format!("existant-{suffixe}@example.rdc"),
            hash_existant.clone(),
            "active",
        ),
        (
            desactive,
            format!("desactive-{suffixe}@example.rdc"),
            hash_desactive.clone(),
            "disabled",
        ),
    ] {
        sqlx::query("INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, $4)")
            .bind(user)
            .bind(email)
            .bind(hash)
            .bind(statut)
            .execute(&admin)
            .await?;
    }
    // owner_a est membre actif du tenant A ; propr_c du tenant C ;
    // existant est membre actif du tenant A (compte global déjà actif,
    // non propriétaire : aucune permission tant que US-03-06 n'est pas livrée).
    let membership_owner_a = Uuid::now_v7();
    let membership_propr_c = Uuid::now_v7();
    let membership_existant = Uuid::now_v7();
    for (membership_owner, tenant, user, is_owner) in [
        (membership_owner_a, tenant_a, owner_a, true),
        (membership_propr_c, tenant_c, propr_c, true),
        (membership_existant, tenant_a, existant, false),
    ] {
        sqlx::query(
            "INSERT INTO tenant_memberships
                 (id, tenant_id, user_id, status, is_owner, joined_at)
             VALUES ($1, $2, $3, 'active', $4, now())",
        )
        .bind(membership_owner)
        .bind(tenant.as_uuid())
        .bind(user)
        .bind(is_owner)
        .execute(&admin)
        .await?;
    }

    // Sessions ouvertes directement en base (propriétaires soumis au MFA au
    // login). Le tenant C est suspendu après ouverture de la session de propr_c.
    let session_owner_a =
        ouvrir_session(&state, owner_a, tenant_a.as_uuid(), membership_owner_a).await;
    let session_propr_c =
        ouvrir_session(&state, propr_c, tenant_c.as_uuid(), membership_propr_c).await;
    let session_existant_a =
        ouvrir_session(&state, existant, tenant_a.as_uuid(), membership_existant).await;
    sqlx::query("UPDATE tenants SET status = 'suspended' WHERE id = $1")
        .bind(tenant_c.as_uuid())
        .execute(&admin)
        .await?;

    let (_, bearer_owner_a) = porteur(&session_owner_a);
    let (_, bearer_propr_c) = porteur(&session_propr_c);
    let (_, bearer_existant_a) = porteur(&session_existant_a);
    let tenant_a_txt = tenant_a.to_string();
    let tenant_b_txt = tenant_b.to_string();
    let existant_email = format!("existant-{suffixe}@example.rdc");
    let desactive_email = format!("desactive-{suffixe}@example.rdc");

    // 1. Sans jeton de session → 401 SESSION_INVALID.
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[],
                json!({ "email": "x@example.rdc", "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "SESSION_INVALID");
    assert!(
        corps["request_id"]
            .as_str()
            .is_some_and(|id| id.starts_with("req_"))
    );
    assert_eq!(corps["details"], json!([]));

    // 2. Membre actif sans la permission `user.create` → 403 FORBIDDEN
    //    (US-03-05 : droits effectifs, un non-propriétaire n'en détient
    //    aucune tant que US-03-06 n'est pas livrée).
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_existant_a)],
                json!({ "email": "x@example.rdc", "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "corps : {corps}");
    assert_eq!(corps["code"], "FORBIDDEN");

    // 3. Tenant suspendu après ouverture de session → 401 SESSION_INVALID
    //    (même pour son propriétaire).
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_propr_c)],
                json!({ "email": "x@example.rdc", "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "SESSION_INVALID");

    // 4. Validation de la création → 422 VALIDATION_ERROR avec détails.
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_a)],
                json!({ "email": "pas-un-email", "role_code": "enseignant", "expires_in_hours": 0 }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    assert_eq!(
        corps["details"].as_array().map(Vec::len),
        Some(3),
        "trois violations attendues : {corps}"
    );

    // 5. Création valide d'une invitation (e-mail normalisé, jeton haché,
    //    lien remis par e-mail, audit sans jeton ni e-mail complet).
    let nouvel_email = format!("Nouvel.Utilisateur-{suffixe}@Ecole.Rdc");
    let nouvel_email_normalise = nouvel_email.to_lowercase();
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_a)],
                json!({ "email": nouvel_email, "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "corps : {corps}");
    assert_eq!(corps["invitation"]["tenant_id"], tenant_a_txt);
    assert_eq!(corps["invitation"]["email"], nouvel_email_normalise);
    assert_eq!(corps["invitation"]["role_code"], "ENSEIGNANT");
    assert_eq!(corps["invitation"]["status"], "pending");
    assert_eq!(corps["invitation_email_sent"], true);
    let expires_at = corps["invitation"]["expires_at"]
        .as_str()
        .expect("expires_at présent")
        .to_string();
    assert!(
        expires_at.ends_with('Z'),
        "expiration ISO-8601 UTC : {expires_at}"
    );
    let jeton_nouvel = corps["invitation_token"]
        .as_str()
        .expect("jeton d'invitation renvoyé une fois")
        .to_string();
    assert_eq!(token_tenant(&jeton_nouvel), Some(tenant_a));
    let invitation_nouvel_id =
        Uuid::parse_str(corps["invitation"]["id"].as_str().expect("id invitation"))?;

    // E-mail d'invitation : destinataire, lien `/activation?token=…`, jamais
    // le hachage. Le jeton n'apparaît que dans le corps du message.
    let messages = capture.messages();
    let message_invitation = messages
        .iter()
        .find(|message| message.destinataire == nouvel_email_normalise)
        .expect("e-mail d'invitation envoyé");
    assert!(
        message_invitation.sujet.contains("Invitation"),
        "sujet d'invitation : {}",
        message_invitation.sujet
    );
    assert!(
        message_invitation
            .corps_texte
            .contains(&format!("/activation?token={jeton_nouvel}")),
        "lien d'activation attendu dans l'e-mail : {}",
        message_invitation.corps_texte
    );
    assert!(
        !message_invitation
            .corps_texte
            .contains(&hash_token(&jeton_nouvel))
    );

    let ligne: (String, String, String, Option<Uuid>, String) = sqlx::query_as(
        "SELECT email, role_code, status, invited_by, token_hash
         FROM tenant_invitations WHERE id = $1",
    )
    .bind(invitation_nouvel_id)
    .fetch_one(&admin)
    .await?;
    assert_eq!(ligne.0, nouvel_email_normalise);
    assert_eq!(ligne.1, "ENSEIGNANT");
    assert_eq!(ligne.2, "pending");
    assert_eq!(ligne.3, Some(owner_a));
    assert_eq!(ligne.4, hash_token(&jeton_nouvel));
    assert_ne!(ligne.4, jeton_nouvel, "le jeton brut n'est jamais stocké");
    assert_eq!(ligne.4.len(), 64);

    let (metadata_audit, audit_acteur, audit_request_id): (String, Option<Uuid>, Option<String>) =
        sqlx::query_as(
            "SELECT metadata::text, actor_user_id, request_id
             FROM audit_events
             WHERE tenant_id = $1 AND action = 'iam.invitation_created' AND resource_id = $2",
        )
        .bind(tenant_a.as_uuid())
        .bind(invitation_nouvel_id)
        .fetch_one(&admin)
        .await?;
    assert_eq!(audit_acteur, Some(owner_a));
    assert!(audit_request_id.is_some());
    assert!(
        metadata_audit.contains("n***@ecole.rdc"),
        "e-mail masqué attendu : {metadata_audit}"
    );
    assert!(
        !metadata_audit.contains(&nouvel_email_normalise),
        "le journal d'audit ne doit pas contenir l'e-mail complet"
    );
    assert!(!metadata_audit.contains(&jeton_nouvel));
    assert!(!metadata_audit.contains(&hash_token(&jeton_nouvel)));

    // 6. Politique de mot de passe : 422 PASSWORD_POLICY_VIOLATION, invitation
    //    toujours active, aucun compte créé.
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_nouvel, "password": "court" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "PASSWORD_POLICY_VIOLATION");
    assert!(
        corps["details"].as_array().is_some_and(|d| d.len() >= 2),
        "longueur minimale et chiffre attendus : {corps}"
    );
    let comptes_crees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE lower(email) = $1")
            .bind(&nouvel_email_normalise)
            .fetch_one(&admin)
            .await?;
    assert_eq!(comptes_crees, 0);
    let statut_invitation: (String,) =
        sqlx::query_as("SELECT status FROM tenant_invitations WHERE id = $1")
            .bind(invitation_nouvel_id)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_invitation.0, "pending");

    // 7. Activation valide : compte créé (Argon2id), appartenance active,
    //    invitation acceptée, audit, rejeu refusé.
    let mot_de_passe_nouvel = "NouveauMotDePasse2026!";
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_nouvel, "password": mot_de_passe_nouvel }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {corps}");
    assert_eq!(corps["account_created"], true);
    assert_eq!(corps["tenant_id"], tenant_a_txt);
    assert_eq!(corps["role_code"], "ENSEIGNANT");
    let user_nouvel = Uuid::parse_str(corps["user_id"].as_str().expect("user_id"))?;
    let membership_nouvel =
        Uuid::parse_str(corps["membership_id"].as_str().expect("membership_id"))?;

    let (hash_stocke, statut_user): (String, String) =
        sqlx::query_as("SELECT password_hash, status FROM users WHERE id = $1")
            .bind(user_nouvel)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_user, "active");
    assert!(hash_stocke.starts_with("$argon2id$"));
    assert!(verify_password(mot_de_passe_nouvel, &hash_stocke));
    assert!(!hash_stocke.contains(mot_de_passe_nouvel));

    let (tenant_membership, statut_membership, is_owner, invited_by): (
        Uuid,
        String,
        bool,
        Option<Uuid>,
    ) = sqlx::query_as(
        "SELECT tenant_id, status, is_owner, invited_by FROM tenant_memberships WHERE id = $1",
    )
    .bind(membership_nouvel)
    .fetch_one(&admin)
    .await?;
    assert_eq!(tenant_membership, tenant_a.as_uuid());
    assert_eq!(statut_membership, "active");
    assert!(!is_owner);
    assert_eq!(invited_by, Some(owner_a));

    let (statut_invitation, accepted_by, accepted_at_present): (String, Option<Uuid>, bool) =
        sqlx::query_as(
            "SELECT status, accepted_by, accepted_at IS NOT NULL
             FROM tenant_invitations WHERE id = $1",
        )
        .bind(invitation_nouvel_id)
        .fetch_one(&admin)
        .await?;
    assert_eq!(statut_invitation, "accepted");
    assert_eq!(accepted_by, Some(user_nouvel));
    assert!(accepted_at_present);

    let (audit_accepte, metadata_accepte): (String, String) = sqlx::query_as(
        "SELECT action, metadata::text
         FROM audit_events
         WHERE tenant_id = $1 AND resource_id = $2 AND action = 'iam.invitation_accepted'",
    )
    .bind(tenant_a.as_uuid())
    .bind(invitation_nouvel_id)
    .fetch_one(&admin)
    .await?;
    assert_eq!(audit_accepte, "iam.invitation_accepted");
    let metadata_accepte_json: Value = serde_json::from_str(&metadata_accepte)?;
    assert_eq!(metadata_accepte_json["account_created"], true);
    assert_eq!(
        metadata_accepte_json["membership_id"],
        membership_nouvel.to_string()
    );
    assert_eq!(metadata_accepte_json["user_id"], user_nouvel.to_string());

    // Rejeu du jeton → 404 générique.
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_nouvel, "password": "AutreMotDePasse2026!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "INVITATION_INVALID");

    // 8. Non-énumération : invitation d'un compte existant et d'un inconnu
    //    → même statut et même structure de réponse, sans identifiant de compte.
    let inconnu_email = format!("inconnu-{suffixe}@example.rdc");
    let mut corps_comparaison = Vec::new();
    for email in [&existant_email, &inconnu_email] {
        let (status, corps) = lire_json(
            app.clone()
                .oneshot(requete_json(
                    CHEMIN_INVITATIONS,
                    &[("authorization", &bearer_existant_a)],
                    json!({ "email": email, "role_code": "COMPTABLE", "expires_in_hours": 24 }),
                ))
                .await?,
        )
        .await;
        // Membre sans permission `user.create` : 403 identique pour les deux.
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(corps["code"], "FORBIDDEN");
        corps_comparaison.push(corps);
    }
    assert_eq!(
        corps_comparaison[0]["details"],
        corps_comparaison[1]["details"]
    );

    // Création réelle dans le tenant B par un propriétaire actif de B : on
    // seede directement l'appartenance et la session (propriétaire = MFA).
    let owner_b = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, 'active')",
    )
    .bind(owner_b)
    .bind(format!("owner-b-{suffixe}@example.rdc"))
    .bind(&hash_existant)
    .execute(&admin)
    .await?;
    let membership_owner_b = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', true, now())",
    )
    .bind(membership_owner_b)
    .bind(tenant_b.as_uuid())
    .bind(owner_b)
    .execute(&admin)
    .await?;
    let session_owner_b =
        ouvrir_session(&state, owner_b, tenant_b.as_uuid(), membership_owner_b).await;
    let (_, bearer_owner_b) = porteur(&session_owner_b);

    let mut reponses_creation = Vec::new();
    let mut jetons_creation = Vec::new();
    for email in [&existant_email, &inconnu_email] {
        let (status, corps) = lire_json(
            app.clone()
                .oneshot(requete_json(
                    CHEMIN_INVITATIONS,
                    &[("authorization", &bearer_owner_b)],
                    json!({ "email": email, "role_code": "COMPTABLE" }),
                ))
                .await?,
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "corps : {corps}");
        jetons_creation.push(
            corps["invitation_token"]
                .as_str()
                .expect("jeton présent")
                .to_string(),
        );
        reponses_creation.push(corps);
    }
    // Même structure de réponse (mêmes clés, mêmes types) et aucun identifiant
    // d'utilisateur existant dans l'une ou l'autre réponse.
    let cles = |valeur: &Value| {
        let mut cles: Vec<String> = valeur["invitation"]
            .as_object()
            .expect("objet invitation")
            .keys()
            .cloned()
            .collect();
        cles.sort();
        cles
    };
    assert_eq!(cles(&reponses_creation[0]), cles(&reponses_creation[1]));
    for reponse in &reponses_creation {
        let texte = reponse.to_string();
        assert!(
            !texte.contains(&existant.to_string()),
            "la réponse d'invitation ne doit pas révéler l'identifiant d'un compte existant"
        );
    }

    // 9. Utilisateur global existant : acceptation dans un second tenant
    //    (tenant B) → `account_created=false`, mot de passe inchangé, deux
    //    appartenances actives.
    let jeton_existant_b = jetons_creation[0].clone();
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_existant_b, "password": "MotDePasseTente2026!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "corps : {corps}");
    assert_eq!(corps["account_created"], false);
    assert_eq!(corps["tenant_id"], tenant_b_txt);
    assert_eq!(corps["user_id"], existant.to_string());

    let hash_apres: (String,) = sqlx::query_as("SELECT password_hash FROM users WHERE id = $1")
        .bind(existant)
        .fetch_one(&admin)
        .await?;
    assert_eq!(
        hash_apres.0, hash_existant,
        "le mot de passe d'un compte existant ne doit jamais être modifié par une invitation"
    );
    let appartenances_actives: Vec<Uuid> = sqlx::query_scalar(
        "SELECT tenant_id FROM tenant_memberships
         WHERE user_id = $1 AND status = 'active'
         ORDER BY tenant_id",
    )
    .bind(existant)
    .fetch_all(&admin)
    .await?;
    assert_eq!(
        appartenances_actives.len(),
        2,
        "un utilisateur global peut avoir plusieurs appartenances"
    );
    assert!(appartenances_actives.contains(&tenant_a.as_uuid()));
    assert!(appartenances_actives.contains(&tenant_b.as_uuid()));

    // 10. Deux appartenances actives identiques : refus 409 au parcours
    //     d'acceptation (le parcours de création d'invitation reste ouvert).
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_b)],
                json!({ "email": existant_email, "role_code": "COMPTABLE" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "corps : {corps}");
    let jeton_doublon = corps["invitation_token"]
        .as_str()
        .expect("jeton présent")
        .to_string();
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_doublon, "password": "MotDePasseDoublon2026!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "MEMBERSHIP_ALREADY_ACTIVE");
    // La contrainte SQL rattrape aussi un doublon direct : la contrainte
    // unique (tenant_id, user_id) rend deux lignes d'appartenance impossibles.
    let doublon_sql = sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, joined_at)
         VALUES ($1, $2, $3, 'active', now())",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(existant)
    .execute(&admin)
    .await
    .expect_err("doublon d'appartenance refusé par la contrainte unique");
    assert_eq!(code_sqlstate(&doublon_sql).as_deref(), Some("23505"));

    // 11. Révocation par ré-invitation : une nouvelle invitation pour le même
    //     e-mail/tenant révoque l'invitation active précédente.
    let remplace_email = format!("remplace-{suffixe}@example.rdc");
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_a)],
                json!({ "email": remplace_email, "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let jeton_remplace_1 = corps["invitation_token"]
        .as_str()
        .expect("jeton 1")
        .to_string();
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_a)],
                json!({ "email": remplace_email, "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let jeton_remplace_2 = corps["invitation_token"]
        .as_str()
        .expect("jeton 2")
        .to_string();
    let (pending, revoked): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE status = 'pending'),
                count(*) FILTER (WHERE status = 'revoked' AND revoked_at IS NOT NULL)
         FROM tenant_invitations WHERE email = $1",
    )
    .bind(&remplace_email)
    .fetch_one(&admin)
    .await?;
    assert_eq!(
        (pending, revoked),
        (1, 1),
        "une seule invitation active par e-mail/tenant"
    );
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_remplace_1, "password": "Remplace2026MotDePasse!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "INVITATION_INVALID");
    let (status, _) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_remplace_2, "password": "Remplace2026MotDePasse!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 12. Invitation expirée → 404 générique et statut `expired` en base.
    let expiree_email = format!("expiree-{suffixe}@example.rdc");
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_a)],
                json!({ "email": expiree_email, "role_code": "ENSEIGNANT", "expires_in_hours": 1 }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let jeton_expire = corps["invitation_token"]
        .as_str()
        .expect("jeton présent")
        .to_string();
    let invitation_expire_id = Uuid::parse_str(corps["invitation"]["id"].as_str().expect("id"))?;
    sqlx::query(
        "UPDATE tenant_invitations
         SET created_at = now() - interval '2 hours',
             expires_at = now() - interval '1 hour'
         WHERE id = $1",
    )
    .bind(invitation_expire_id)
    .execute(&admin)
    .await?;
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_expire, "password": "Expiree2026MotDePasse!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps["code"], "INVITATION_INVALID");
    let statut_expire: (String,) =
        sqlx::query_as("SELECT status FROM tenant_invitations WHERE id = $1")
            .bind(invitation_expire_id)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_expire.0, "expired");

    // 13. Jeton d'un autre tenant (préfixe modifié) → 404 générique sans
    //     donnée ; le jeton original reste valide.
    let croise_email = format!("croise-{suffixe}@example.rdc");
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_b)],
                json!({ "email": croise_email, "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let jeton_croise = corps["invitation_token"]
        .as_str()
        .expect("jeton présent")
        .to_string();
    let secret_croise = jeton_croise
        .split_once('.')
        .map(|(_, secret)| secret)
        .expect("format jeton");
    let jeton_prefixe_a = format!("{tenant_a_txt}.{secret_croise}");
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_prefixe_a, "password": "Croise2026MotDePasse!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let texte = corps.to_string();
    assert_eq!(corps["code"], "INVITATION_INVALID");
    for interdit in [tenant_b_txt.clone(), croise_email.clone()] {
        assert!(
            !texte.contains(&interdit),
            "la réponse 404 divulgue une donnée : {interdit}"
        );
    }
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_croise, "password": "Croise2026MotDePasse!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "jeton original toujours valide : {corps}"
    );
    assert_eq!(corps["tenant_id"], tenant_b_txt);

    // 14. Compte désactivé : refus 403 ACCOUNT_DISABLED, invitation intacte.
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_INVITATIONS,
                &[("authorization", &bearer_owner_a)],
                json!({ "email": desactive_email, "role_code": "ENSEIGNANT" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let jeton_desactive = corps["invitation_token"]
        .as_str()
        .expect("jeton présent")
        .to_string();
    let (status, corps) = lire_json(
        app.clone()
            .oneshot(requete_json(
                CHEMIN_ACTIVATION,
                &[],
                json!({ "token": jeton_desactive, "password": "Desactive2026MotDePasse!" }),
            ))
            .await?,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(corps["code"], "ACCOUNT_DISABLED");
    let (hash_desactive_apres,): (String,) =
        sqlx::query_as("SELECT password_hash FROM users WHERE id = $1")
            .bind(desactive)
            .fetch_one(&admin)
            .await?;
    assert_eq!(hash_desactive_apres, hash_desactive);

    Ok(())
}
