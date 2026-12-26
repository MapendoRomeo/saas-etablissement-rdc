//! Tests d'intégration du provisionnement et du cycle de vie d'un tenant par
//! la plateforme (US-05-01, US-05-02, FR-SAAS-001..005, FR-SAAS-011,
//! architecture § 6.5).
//!
//! Exécutés par la CI contre PostgreSQL 17 éphémère (`--include-ignored`).
//! Couvre les critères d'acceptation :
//! - création exigeant nom, type d'établissement, pays et domaine unique
//!   (401 sans session, 403 sans permission globale `saas.tenant.approve`,
//!   422 champs manquants ou invalides, 409 domaine déjà utilisé sans tenant
//!   partiel) ;
//! - administrateur initial invité par une invitation expirante (rôle
//!   `PROMOTEUR`, marqueur `is_initial_admin`, jeton haché en base, lien
//!   d'activation envoyé par e-mail, jamais journalisé ni audité) ;
//! - tenant créé à l'état « en configuration » ;
//! - isolation : aucune donnée métier d'un autre tenant lue ni écrite ; les
//!   invitations et événements d'audit sont dans le seul tenant créé, RLS
//!   vérifiée sous `app_rw`, zéro privilège direct sur les tables de
//!   plateforme ;
//! - audit `tenant.provisioned` et `iam.invitation_created` ;
//! - acceptation de l'invitation initiale : compte actif, appartenance
//!   propriétaire (`is_owner = true`), rôle attribué, tenant toujours en
//!   configuration ; une invitation ordinaire reste non propriétaire.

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

use crate::mail::{TransportCapture, TransportEmail};
use crate::metrics::Metrics;
use crate::session::JetonsSession;
use crate::state::{AppState, ReadinessConfig};

const APP_ROLE: &str = "app_rw";
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";
const CHEMIN_PLATEFORME: &str = "/api/v1/platform/tenants";
const CHEMIN_INVITATIONS: &str = "/api/v1/invitations";
const CHEMIN_ACTIVATION: &str = "/api/v1/invitations/accept";
const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission de plateforme requise pour créer un établissement.";
const MESSAGE_DOMAINE_UTILISE: &str = "Ce domaine est déjà utilisé par un autre établissement.";

struct Contexte {
    admin: sqlx::PgPool,
    state: AppState,
    app: axum::Router,
    capture: Arc<TransportCapture>,
}

async fn preparer_contexte() -> anyhow::Result<Contexte> {
    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL");
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connexion PostgreSQL (rôle admin)");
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
        tenant_db: TenantDb::new(app_pool),
        readiness: ReadinessConfig::default(),
        metrics: Arc::new(Metrics::default()),
        mailer,
        auth: crate::state::AuthConfig::pour_tests(),
        garde_fous: std::sync::Arc::new(crate::garde_fous::GardeFous::pour_tests()),
    };
    let app = crate::build_app(state.clone());
    Ok(Contexte {
        admin,
        state,
        app,
        capture,
    })
}

async fn lire_reponse(reponse: Response) -> (StatusCode, Option<Value>) {
    let status = reponse.status();
    let bytes = axum::body::to_bytes(reponse.into_body(), usize::MAX)
        .await
        .expect("corps de réponse lisible");
    if bytes.is_empty() {
        return (status, None);
    }
    let json: Value = serde_json::from_slice(&bytes).expect("corps JSON valide");
    (status, Some(json))
}

async fn envoyer(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Option<Value>) {
    let corps = crate::test_support::avec_version_lue(app, methode, uri, jeton, corps).await;
    let mut builder = Request::builder().method(methode).uri(uri);
    if let Some(jeton) = jeton {
        builder = builder.header(header::AUTHORIZATION, jeton);
    }
    let body = match corps {
        Some(valeur) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(valeur.to_string())
        }
        None => Body::empty(),
    };
    let requete = builder.body(body).expect("requête de test valide");
    let reponse = app.clone().oneshot(requete).await.expect("réponse");
    lire_reponse(reponse).await
}

async fn creer_tenant(admin: &sqlx::PgPool, prefixe: &str) -> anyhow::Result<TenantId> {
    let tenant = TenantId::new();
    let suffixe = tenant.as_uuid().simple().to_string();
    sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
        .bind(tenant.as_uuid())
        .bind(format!("{prefixe}-{suffixe}"))
        .bind(format!("Établissement {prefixe}"))
        .execute(admin)
        .await?;
    Ok(tenant)
}

async fn creer_utilisateur(
    admin: &sqlx::PgPool,
    prefixe: &str,
    mot_de_passe: &str,
) -> anyhow::Result<(Uuid, String)> {
    let user_id = Uuid::now_v7();
    let email = format!("{prefixe}-{}@example.rdc", user_id.simple());
    let hash = hash_password(mot_de_passe).map_err(anyhow::Error::msg)?;
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, 'active')",
    )
    .bind(user_id)
    .bind(&email)
    .bind(hash)
    .execute(admin)
    .await?;
    Ok((user_id, email))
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

async fn attribuer_role_global(
    admin: &sqlx::PgPool,
    user_id: Uuid,
    role_code: &str,
    accorde_par: Uuid,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO global_role_assignments (user_id, role_code, granted_by)
         VALUES ($1, $2, $3)",
    )
    .bind(user_id)
    .bind(role_code)
    .bind(accorde_par)
    .execute(admin)
    .await?;
    Ok(())
}

async fn ouvrir_session(
    state: &AppState,
    user_id: Uuid,
    tenant_id: TenantId,
    membership_id: Uuid,
) -> anyhow::Result<JetonsSession> {
    crate::session::creer_session(
        state,
        user_id,
        tenant_id.as_uuid(),
        membership_id,
        None,
        Some("test"),
    )
    .await
    .map_err(|_| anyhow::anyhow!("création de session refusée pour {user_id}"))
}

fn porteur(jetons: &JetonsSession) -> String {
    format!("Bearer {}", jetons.access_token)
}

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

fn charge_valide(email_admin: &str, domaine: &str) -> Value {
    json!({
        "name": "École Saint-Joseph Kinshasa",
        "establishment_type": "secondaire",
        "country": "cd",
        "domain": domaine,
        "initial_admin_email": email_admin,
        "expires_in_hours": 48,
    })
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn provisionnement_tenant_et_administrateur_initial_audites_et_isoles() -> anyhow::Result<()>
{
    let Contexte {
        admin,
        state,
        app,
        capture,
    } = preparer_contexte().await?;
    let mot_de_passe = "MotDePassePlateforme2026";

    // Tenant de rattachement de l'administrateur de plateforme (session
    // existante requise par le modèle de sessions actuel).
    let tenant_support = creer_tenant(&admin, "support-plateforme").await?;
    let (acteur, _email_acteur) = creer_utilisateur(&admin, "super-admin", mot_de_passe).await?;
    let membership_acteur = creer_appartenance(&admin, tenant_support, acteur, true).await?;
    let (simple_owner, _email_simple) =
        creer_utilisateur(&admin, "owner-sans-droit", mot_de_passe).await?;
    let membership_simple = creer_appartenance(&admin, tenant_support, simple_owner, true).await?;
    let (comptable, _email_comptable) =
        creer_utilisateur(&admin, "super-comptable", mot_de_passe).await?;
    let membership_comptable = creer_appartenance(&admin, tenant_support, comptable, false).await?;

    attribuer_role_global(&admin, acteur, "SUPER_ADMIN", acteur).await?;
    attribuer_role_global(&admin, comptable, "SUPER_COMPTABLE", acteur).await?;

    // Données existantes d'un autre tenant : elles ne doivent jamais être
    // lues ni modifiées pendant le provisionnement.
    let invitation_support_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at)
         VALUES ($1, $2, $3, 'ENSEIGNANT', $4, 'pending', $5, now() + interval '24 hours')",
    )
    .bind(invitation_support_id)
    .bind(tenant_support.as_uuid())
    .bind("existant-support@example.rdc")
    .bind(hash_token(&format!(
        "{}.{}",
        tenant_support.as_uuid(),
        "a".repeat(64)
    )))
    .bind(acteur)
    .execute(&admin)
    .await?;

    let session_acteur = ouvrir_session(&state, acteur, tenant_support, membership_acteur).await?;
    let bearer_acteur = porteur(&session_acteur);
    let session_simple =
        ouvrir_session(&state, simple_owner, tenant_support, membership_simple).await?;
    let bearer_simple = porteur(&session_simple);
    let session_comptable =
        ouvrir_session(&state, comptable, tenant_support, membership_comptable).await?;
    let bearer_comptable = porteur(&session_comptable);

    // Zéro privilège direct de `app_rw` sur les tables de plateforme (dont les
    // rôles globaux utilisés par le contrôle de permission).
    for table in [
        "global_role_assignments",
        "saas_role_permissions",
        "tenants",
    ] {
        let acces = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table}"
        )))
        .fetch_one(state.pool())
        .await
        .expect_err("app_rw ne doit pas lire directement une table de plateforme");
        assert_eq!(
            code_sqlstate(&acces).as_deref(),
            Some("42501"),
            "privilège direct inattendu sur {table} : {acces:?}"
        );
    }

    let suffixe_domaine = Uuid::now_v7().simple().to_string();
    let domaine = format!("ecole-saint-joseph-{}.cd", &suffixe_domaine[..8]);

    // 1. Sans session : 401 générique.
    let (status, _) = envoyer(
        &app,
        "POST",
        CHEMIN_PLATEFORME,
        None,
        Some(charge_valide("admin.initial@example.rdc", &domaine)),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 2. Session d'un propriétaire d'établissement sans rôle global : 403.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_PLATEFORME,
        Some(&bearer_simple),
        Some(charge_valide("admin.initial@example.rdc", &domaine)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let corps = corps.expect("corps 403");
    assert_eq!(corps["code"], "FORBIDDEN");
    assert_eq!(corps["message"], MESSAGE_PERMISSION_REFUSEE);

    // 3. Rôle global SUPER_COMPTABLE sans `saas.tenant.approve` : 403.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_PLATEFORME,
        Some(&bearer_comptable),
        Some(charge_valide("admin.initial@example.rdc", &domaine)),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(corps.expect("corps 403")["code"], "FORBIDDEN");

    // Défense en profondeur côté base : la fonction refuse un acteur sans
    // permission globale, même appelée directement par `app_rw`.
    let intrus = Uuid::now_v7();
    let refus_direct: bool =
        sqlx::query_scalar("SELECT iam_creer_tenant_plateforme($1, $2, $3, $4, $5, $6, $7)")
            .bind(intrus)
            .bind("tenant-intrus")
            .bind("Tenant intrus")
            .bind("primaire")
            .bind("CD")
            .bind("intrus.example.cd")
            .bind(simple_owner)
            .fetch_one(state.pool())
            .await?;
    assert!(!refus_direct, "création directe sans droit global refusée");
    let intrus_existe: i64 = sqlx::query_scalar("SELECT count(*) FROM tenants WHERE id = $1")
        .bind(intrus)
        .fetch_one(&admin)
        .await?;
    assert_eq!(intrus_existe, 0);

    // 4. Validation : 422 et aucun tenant créé.
    let tenants_avant: i64 = sqlx::query_scalar("SELECT count(*) FROM tenants")
        .fetch_one(&admin)
        .await?;
    let charges_invalides = [
        json!({
            "establishment_type": "secondaire",
            "country": "CD",
            "domain": domaine,
            "initial_admin_email": "admin.initial@example.rdc",
        }),
        json!({
            "name": "École",
            "establishment_type": "universite",
            "country": "CD",
            "domain": domaine,
            "initial_admin_email": "admin.initial@example.rdc",
        }),
        json!({
            "name": "École",
            "establishment_type": "primaire",
            "country": "RDC",
            "domain": domaine,
            "initial_admin_email": "admin.initial@example.rdc",
        }),
        json!({
            "name": "École",
            "establishment_type": "primaire",
            "country": "CD",
            "domain": "https://ecole.cd",
            "initial_admin_email": "admin.initial@example.rdc",
        }),
        json!({
            "name": "École",
            "establishment_type": "primaire",
            "country": "CD",
            "domain": domaine,
            "initial_admin_email": "pas-un-email",
        }),
        json!({
            "name": "École",
            "establishment_type": "primaire",
            "country": "CD",
            "domain": domaine,
            "initial_admin_email": "admin.initial@example.rdc",
            "expires_in_hours": 0,
        }),
    ];
    for charge in charges_invalides {
        let (status, corps) = envoyer(
            &app,
            "POST",
            CHEMIN_PLATEFORME,
            Some(&bearer_acteur),
            Some(charge),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
        assert_eq!(corps.expect("corps 422")["code"], "VALIDATION_ERROR");
    }
    let tenants_apres: i64 = sqlx::query_scalar("SELECT count(*) FROM tenants")
        .fetch_one(&admin)
        .await?;
    assert_eq!(
        tenants_apres, tenants_avant,
        "aucun tenant sur validation refusée"
    );

    // 5. Provisionnement valide.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_PLATEFORME,
        Some(&bearer_acteur),
        Some(charge_valide(
            "Admin.Initial@Example.RDC",
            &domaine.to_uppercase(),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{corps:?}");
    let corps = corps.expect("corps création");

    let nouvel_tenant =
        TenantId::from_str(corps["tenant"]["id"].as_str().expect("identifiant tenant"))?;
    assert_ne!(nouvel_tenant, tenant_support);
    let code = corps["tenant"]["code"].as_str().expect("code tenant");
    assert!(
        code.len() >= 2 && code.len() <= 63,
        "code tenant borné : {code}"
    );
    assert!(
        code.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    );
    assert_eq!(corps["tenant"]["name"], "École Saint-Joseph Kinshasa");
    assert_eq!(corps["tenant"]["status"], "configuration");
    assert_eq!(corps["tenant"]["establishment_type"], "secondaire");
    assert_eq!(corps["tenant"]["country"], "CD");
    assert_eq!(corps["tenant"]["domain"], domaine);

    let invitation_id = Uuid::parse_str(
        corps["invitation"]["id"]
            .as_str()
            .expect("identifiant invitation"),
    )?;
    assert_eq!(corps["invitation"]["tenant_id"], nouvel_tenant.to_string());
    assert_eq!(corps["invitation"]["email"], "admin.initial@example.rdc");
    assert_eq!(corps["invitation"]["role_code"], "PROMOTEUR");
    assert_eq!(corps["invitation"]["status"], "pending");
    assert_eq!(corps["invitation"]["is_initial_admin"], true);
    let expires_at = corps["invitation"]["expires_at"]
        .as_str()
        .expect("expiration invitation");
    assert!(!expires_at.is_empty());
    assert_eq!(corps["invitation_email_sent"], true);
    let jeton_initial = corps["invitation_token"]
        .as_str()
        .expect("jeton invitation initiale")
        .to_string();
    assert!(jeton_initial.starts_with(&format!("{nouvel_tenant}.")));
    assert_eq!(
        iam::token_tenant(&jeton_initial),
        Some(nouvel_tenant),
        "le jeton porte le tenant créé"
    );

    // Le lien d'activation est remis par e-mail uniquement.
    let messages = capture.messages();
    assert_eq!(messages.len(), 1, "un seul e-mail d'invitation");
    assert_eq!(messages[0].destinataire, "admin.initial@example.rdc");
    assert!(
        messages[0]
            .corps_texte
            .contains(&format!("/activation?token={jeton_initial}")),
        "lien d'activation avec jeton dans l'e-mail"
    );
    assert!(messages[0].corps_texte.contains("48 heures"));

    // Base : tenant en configuration complet, aucun tenant partiel.
    let (statut, nom, type_etab, pays, domaine_db): (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT status, name, establishment_type, country, domain
         FROM tenants WHERE id = $1",
    )
    .bind(nouvel_tenant.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(statut, "configuration");
    assert_eq!(nom, "École Saint-Joseph Kinshasa");
    assert_eq!(type_etab.as_deref(), Some("secondaire"));
    assert_eq!(pays.as_deref(), Some("CD"));
    assert_eq!(domaine_db.as_deref(), Some(domaine.as_str()));

    let (email_db, role_db, statut_inv, initial_admin, hash_db, expiration_secondes): (
        String,
        String,
        String,
        bool,
        String,
        f64,
    ) = sqlx::query_as(
        "SELECT email, role_code, status, is_initial_admin, token_hash,
                extract(epoch from (expires_at - now()))::double precision
         FROM tenant_invitations
         WHERE id = $1 AND tenant_id = $2",
    )
    .bind(invitation_id)
    .bind(nouvel_tenant.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(email_db, "admin.initial@example.rdc");
    assert_eq!(role_db, "PROMOTEUR");
    assert_eq!(statut_inv, "pending");
    assert!(initial_admin, "invitation marquée administrateur initial");
    assert_eq!(hash_db, hash_token(&jeton_initial));
    assert_ne!(hash_db, jeton_initial);
    assert!(
        (47.5 * 3600.0..=48.5 * 3600.0).contains(&expiration_secondes),
        "expiration à environ 48 h : {expiration_secondes}"
    );

    // Audit : deux événements dans le seul nouveau tenant, sans jeton ni
    // e-mail complet.
    struct LigneAudit {
        action: String,
        resource_type: String,
        resource_id: Option<Uuid>,
        actor_user_id: Option<Uuid>,
        tenant_id: Uuid,
        avant: Option<Value>,
        apres: Option<Value>,
        metadata: Value,
    }
    let audits: Vec<LigneAudit> = sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<Uuid>,
            Option<Uuid>,
            Uuid,
            Option<Value>,
            Option<Value>,
            Value,
        ),
    >(
        "SELECT action, resource_type, resource_id, actor_user_id, tenant_id,
                before_data, after_data, metadata
         FROM audit_events
         WHERE tenant_id = $1
         ORDER BY created_at, id",
    )
    .bind(nouvel_tenant.as_uuid())
    .fetch_all(&admin)
    .await?
    .into_iter()
    .map(|ligne| LigneAudit {
        action: ligne.0,
        resource_type: ligne.1,
        resource_id: ligne.2,
        actor_user_id: ligne.3,
        tenant_id: ligne.4,
        avant: ligne.5,
        apres: ligne.6,
        metadata: ligne.7,
    })
    .collect();
    assert_eq!(audits.len(), 2, "deux événements d'audit attendus");
    assert_eq!(audits[0].action, "tenant.provisioned");
    assert_eq!(audits[0].resource_type, "tenant");
    assert_eq!(audits[0].resource_id, Some(nouvel_tenant.as_uuid()));
    assert_eq!(audits[0].actor_user_id, Some(acteur));
    assert_eq!(audits[0].tenant_id, nouvel_tenant.as_uuid());
    assert!(audits[0].avant.is_none());
    let apres_creation = audits[0]
        .apres
        .as_ref()
        .expect("after_data tenant.provisioned");
    assert_eq!(apres_creation["status"], "configuration");
    assert_eq!(apres_creation["establishment_type"], "secondaire");
    assert_eq!(apres_creation["country"], "CD");
    assert_eq!(apres_creation["domain"], domaine.as_str());
    assert_eq!(apres_creation["code"], code);
    assert_eq!(
        audits[0].metadata["initial_admin_email_masked"],
        "a***@example.rdc"
    );
    assert_eq!(audits[0].metadata["initial_admin_role_code"], "PROMOTEUR");
    assert_eq!(audits[0].metadata["invitation_expires_at"], expires_at);

    assert_eq!(audits[1].action, "iam.invitation_created");
    assert_eq!(audits[1].resource_type, "tenant_invitation");
    assert_eq!(audits[1].resource_id, Some(invitation_id));
    assert_eq!(audits[1].actor_user_id, Some(acteur));
    assert_eq!(audits[1].tenant_id, nouvel_tenant.as_uuid());
    assert!(audits[1].avant.is_none());
    let apres_invitation = audits[1].apres.as_ref().expect("after_data invitation");
    assert_eq!(apres_invitation["status"], "pending");
    assert_eq!(apres_invitation["role_code"], "PROMOTEUR");
    assert_eq!(apres_invitation["is_initial_admin"], true);
    assert_eq!(audits[1].metadata["email_masked"], "a***@example.rdc");
    assert_eq!(audits[1].metadata["is_initial_admin"], true);

    for audit in &audits {
        let texte = format!(
            "{} {} {}",
            audit
                .avant
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_default(),
            audit
                .apres
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_default(),
            audit.metadata
        );
        assert!(!texte.contains(&jeton_initial), "jeton absent de l'audit");
        assert!(!texte.contains(&hash_db), "hachage absent de l'audit");
        assert!(
            !texte.contains("admin.initial@example.rdc"),
            "e-mail administrateur non exposé en clair dans l'audit"
        );
    }

    // Isolation : aucune donnée d'un autre tenant (audit ou invitation) n'est
    // visible dans le contexte du nouveau tenant, et aucune donnée du nouveau
    // tenant n'a fui dans le tenant de la session de l'acteur.
    let mut tx_nouveau = state
        .tenant_db
        .begin(nouvel_tenant, Some(kernel::UserId::from_uuid(acteur)))
        .await?;
    let invitations_visibles: i64 = sqlx::query_scalar("SELECT count(*) FROM tenant_invitations")
        .fetch_one(&mut *tx_nouveau)
        .await?;
    assert_eq!(
        invitations_visibles, 1,
        "seule l'invitation du nouveau tenant est visible"
    );
    let invitations_autres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_invitations WHERE tenant_id = $1")
            .bind(tenant_support.as_uuid())
            .fetch_one(&mut *tx_nouveau)
            .await?;
    assert_eq!(
        invitations_autres, 0,
        "invitation d'un autre tenant invisible"
    );
    let audits_visibles: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(&mut *tx_nouveau)
        .await?;
    assert_eq!(audits_visibles, 2, "audits du seul nouveau tenant");
    let audits_autres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE tenant_id = $1")
            .bind(tenant_support.as_uuid())
            .fetch_one(&mut *tx_nouveau)
            .await?;
    assert_eq!(audits_autres, 0, "audits d'un autre tenant invisibles");
    tx_nouveau.rollback().await?;

    let audits_support_provisionnement: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE tenant_id = $1 AND action = 'tenant.provisioned'",
    )
    .bind(tenant_support.as_uuid())
    .fetch_one(&admin)
    .await?;
    assert_eq!(
        audits_support_provisionnement, 0,
        "aucun audit de provisionnement dans le tenant de la session"
    );
    let invitations_support: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_invitations WHERE tenant_id = $1")
            .bind(tenant_support.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        invitations_support, 1,
        "seule l'invitation préexistante du tenant support subsiste"
    );

    // 6. Domaine déjà utilisé : 409 générique, aucun tenant partiel, aucun
    // e-mail ni audit supplémentaire.
    let (status, corps) = envoyer(
        &app,
        "POST",
        CHEMIN_PLATEFORME,
        Some(&bearer_acteur),
        Some(
            Charge {
                name: "Autre établissement",
                domain: format!("{domaine}.").to_uppercase(),
                initial_admin_email: "autre.admin@example.rdc".to_string(),
                ..Charge::defaut(domaine.clone())
            }
            .en_json(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{corps:?}");
    let corps = corps.expect("corps 409");
    assert_eq!(corps["code"], "DOMAIN_ALREADY_USED");
    assert_eq!(corps["message"], MESSAGE_DOMAINE_UTILISE);
    let tenants_meme_domaine: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenants WHERE domain = $1")
            .bind(&domaine)
            .fetch_one(&admin)
            .await?;
    assert_eq!(tenants_meme_domaine, 1);
    let invitations_nouveau: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_invitations WHERE tenant_id = $1")
            .bind(nouvel_tenant.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(invitations_nouveau, 1, "aucune invitation partielle");
    let audits_nouveau: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE tenant_id = $1")
            .bind(nouvel_tenant.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(audits_nouveau, 2, "aucun audit partiel");
    assert_eq!(capture.messages().len(), 1, "aucun e-mail supplémentaire");

    // 7. Acceptation de l'invitation de l'administrateur initial : compte actif,
    // appartenance propriétaire, rôle PROMOTEUR attribué, tenant toujours en
    // configuration (l'activation de l'établissement relève d'une autre story).
    let (status, acceptation) = envoyer(
        &app,
        "POST",
        CHEMIN_ACTIVATION,
        None,
        Some(json!({
            "token": jeton_initial,
            "password": format!("MotDePasse{}", "AdminInitial2026"),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{acceptation:?}");
    let acceptation = acceptation.expect("corps acceptation");
    assert_eq!(acceptation["tenant_id"], nouvel_tenant.to_string());
    assert_eq!(acceptation["account_created"], true);
    assert_eq!(acceptation["role_code"], "PROMOTEUR");
    assert_eq!(acceptation["role_assigned"], true);
    // L'école n'est pas encore ouverte : la connexion serait refusée.
    assert_eq!(acceptation["tenant_active"], false);
    let admin_initial = Uuid::parse_str(
        acceptation["user_id"]
            .as_str()
            .expect("identifiant administrateur initial"),
    )?;
    let membership_admin_initial = Uuid::parse_str(
        acceptation["membership_id"]
            .as_str()
            .expect("identifiant appartenance"),
    )?;

    let (email_initial, statut_user, is_owner, statut_membership): (String, String, bool, String) =
        sqlx::query_as(
            "SELECT u.email, u.status, m.is_owner, m.status
             FROM users u
             JOIN tenant_memberships m ON m.user_id = u.id
             WHERE u.id = $1 AND m.id = $2 AND m.tenant_id = $3",
        )
        .bind(admin_initial)
        .bind(membership_admin_initial)
        .bind(nouvel_tenant.as_uuid())
        .fetch_one(&admin)
        .await?;
    assert_eq!(email_initial, "admin.initial@example.rdc");
    assert_eq!(statut_user, "active");
    assert!(is_owner, "l'administrateur initial est propriétaire");
    assert_eq!(statut_membership, "active");

    let role_attribue: String = sqlx::query_scalar(
        "SELECT role_code FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2 AND role_kind = 'system'",
    )
    .bind(nouvel_tenant.as_uuid())
    .bind(membership_admin_initial)
    .fetch_one(&admin)
    .await?;
    assert_eq!(role_attribue, "PROMOTEUR");

    let statut_tenant_apres: String =
        sqlx::query_scalar("SELECT status FROM tenants WHERE id = $1")
            .bind(nouvel_tenant.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        statut_tenant_apres, "configuration",
        "l'acceptation n'active pas l'établissement"
    );

    let audit_acceptation: (String, Value) = sqlx::query_as(
        "SELECT after_data::text, metadata
         FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.invitation_accepted' AND resource_id = $2",
    )
    .bind(nouvel_tenant.as_uuid())
    .bind(invitation_id)
    .fetch_one(&admin)
    .await?;
    let apres_acceptation: Value =
        serde_json::from_str(&audit_acceptation.0).expect("after_data JSON valide");
    assert_eq!(
        apres_acceptation["is_initial_admin"], true,
        "audit d'acceptation marque l'administrateur initial : {}",
        audit_acceptation.0
    );
    assert_eq!(audit_acceptation.1["is_initial_admin"], true);

    // 8. Une invitation ordinaire reste non propriétaire (non-régression).
    let email_ordinaire = format!("enseignant-{}@example.rdc", Uuid::now_v7().simple());
    let (status, invitation_ordinaire) = envoyer(
        &app,
        "POST",
        CHEMIN_INVITATIONS,
        Some(&bearer_acteur),
        Some(json!({ "email": email_ordinaire, "role_code": "ENSEIGNANT" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{invitation_ordinaire:?}");
    let invitation_ordinaire = invitation_ordinaire.expect("corps invitation");
    let jeton_ordinaire = invitation_ordinaire["invitation_token"]
        .as_str()
        .expect("jeton invitation ordinaire")
        .to_string();
    let (status, acceptation_ordinaire) = envoyer(
        &app,
        "POST",
        CHEMIN_ACTIVATION,
        None,
        Some(json!({
            "token": jeton_ordinaire,
            "password": format!("MotDePasse{}", "Enseignant2026"),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{acceptation_ordinaire:?}");
    let acceptation_ordinaire = acceptation_ordinaire.expect("corps acceptation ordinaire");
    let membership_ordinaire = Uuid::parse_str(
        acceptation_ordinaire["membership_id"]
            .as_str()
            .expect("id appartenance ordinaire"),
    )?;
    let proprietaire_ordinaire: bool =
        sqlx::query_scalar("SELECT is_owner FROM tenant_memberships WHERE id = $1")
            .bind(membership_ordinaire)
            .fetch_one(&admin)
            .await?;
    assert!(
        !proprietaire_ordinaire,
        "une invitation ordinaire reste non propriétaire"
    );
    let invitation_ordinaire_id = Uuid::parse_str(
        invitation_ordinaire["invitation"]["id"]
            .as_str()
            .expect("id invitation ordinaire"),
    )?;
    let marqueur_ordinaire: bool =
        sqlx::query_scalar("SELECT is_initial_admin FROM tenant_invitations WHERE id = $1")
            .bind(invitation_ordinaire_id)
            .fetch_one(&admin)
            .await?;
    assert!(!marqueur_ordinaire, "invitation ordinaire non initiale");

    Ok(())
}

const CHEMIN_CONNEXION: &str = "/api/v1/auth/login";
const CHEMIN_RAFRAICHISSEMENT: &str = "/api/v1/auth/refresh";
const CHEMIN_SESSION: &str = "/api/v1/auth/session";
const CHEMIN_NIVEAUX: &str = "/api/v1/tenant/education-levels";
const MESSAGE_PERMISSION_REFUSEE_CYCLE_VIE: &str = "Vous n'avez pas la permission de plateforme requise pour gérer le cycle de vie de cet établissement.";
const MESSAGE_TRANSITION_INVALIDE: &str =
    "Cet établissement ne peut pas passer à cet état depuis son état actuel.";

async fn connecter_et_extraits(
    app: &axum::Router,
    email: &str,
    mot_de_passe: &str,
) -> anyhow::Result<(StatusCode, Option<Value>)> {
    Ok(envoyer(
        app,
        "POST",
        CHEMIN_CONNEXION,
        None,
        Some(json!({ "email": email, "password": mot_de_passe })),
    )
    .await)
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn cycle_de_vie_tenant_suspend_reactivation_archivage_audites() -> anyhow::Result<()> {
    let Contexte {
        admin,
        state,
        app,
        capture: _,
    } = preparer_contexte().await?;
    let mot_de_passe = format!("MotDePasse{}", "CycleVie2026");

    // Tenant de rattachement de l'administrateur de plateforme et acteurs de
    // contrôle des permissions.
    let support = creer_tenant(&admin, "support-cycle-vie").await?;
    let (acteur, _) = creer_utilisateur(&admin, "super-admin-cycle", &mot_de_passe).await?;
    let membership_acteur = creer_appartenance(&admin, support, acteur, true).await?;
    let (simple_owner, _) = creer_utilisateur(&admin, "simple-owner-cycle", &mot_de_passe).await?;
    let membership_simple = creer_appartenance(&admin, support, simple_owner, true).await?;
    let (comptable, _) = creer_utilisateur(&admin, "comptable-cycle", &mot_de_passe).await?;
    let membership_comptable = creer_appartenance(&admin, support, comptable, false).await?;
    attribuer_role_global(&admin, acteur, "SUPER_ADMIN", acteur).await?;
    attribuer_role_global(&admin, comptable, "SUPER_COMPTABLE", acteur).await?;

    let bearer_acteur = porteur(&ouvrir_session(&state, acteur, support, membership_acteur).await?);
    let bearer_simple =
        porteur(&ouvrir_session(&state, simple_owner, support, membership_simple).await?);
    let bearer_comptable =
        porteur(&ouvrir_session(&state, comptable, support, membership_comptable).await?);

    // Établissement cible en état « en configuration », avec son propriétaire.
    let cible = Uuid::now_v7();
    let suffixe = cible.simple().to_string();
    let domaine = format!("cycle-vie-{}.cd", &suffixe[..8]);
    sqlx::query(
        "INSERT INTO tenants
             (id, code, name, status, establishment_type, country, domain)
         VALUES ($1, $2, $3, 'configuration', 'secondaire', 'CD', $4)",
    )
    .bind(cible)
    .bind(format!("cible-cycle-{suffixe}"))
    .bind("École Cycle de Vie Kinshasa")
    .bind(&domaine)
    .execute(&admin)
    .await?;
    let (owner_cible, _email_cible) =
        creer_utilisateur(&admin, "owner-cycle-cible", &mot_de_passe).await?;
    let membership_cible =
        creer_appartenance(&admin, TenantId::from_uuid(cible), owner_cible, true).await?;
    // Membre ordinaire de l'établissement cible : la connexion par mot de
    // passe est testée avec lui (le propriétaire est soumis à l'enrôlement
    // MFA obligatoire, hors périmètre de ce scénario).
    let (membre_cible, email_membre) =
        creer_utilisateur(&admin, "membre-cycle-cible", &mot_de_passe).await?;
    creer_appartenance(&admin, TenantId::from_uuid(cible), membre_cible, false).await?;

    // 1. Liste des établissements : session et permission globale requises.
    let (status, _) = envoyer(&app, "GET", CHEMIN_PLATEFORME, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for bearer in [&bearer_simple, &bearer_comptable] {
        let (status, corps) = envoyer(&app, "GET", CHEMIN_PLATEFORME, Some(bearer), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{corps:?}");
        let corps = corps.expect("corps 403");
        assert_eq!(corps["code"], "FORBIDDEN");
        assert_eq!(corps["message"], MESSAGE_PERMISSION_REFUSEE_CYCLE_VIE);
    }
    let (status, liste) = envoyer(&app, "GET", CHEMIN_PLATEFORME, Some(&bearer_acteur), None).await;
    assert_eq!(status, StatusCode::OK, "{liste:?}");
    let liste = liste.expect("corps liste");
    let tenants = liste["items"].as_array().expect("tableau items");
    let entree = tenants
        .iter()
        .find(|tenant| tenant["id"] == json!(cible.to_string()))
        .expect("établissement cible listé");
    assert_eq!(entree["code"], json!(format!("cible-cycle-{suffixe}")));
    assert_eq!(entree["name"], "École Cycle de Vie Kinshasa");
    assert_eq!(entree["status"], "configuration");
    assert_eq!(entree["establishment_type"], "secondaire");
    assert_eq!(entree["country"], "CD");
    assert_eq!(entree["domain"], json!(domaine));
    assert!(entree["activated_at"].is_null());
    assert!(entree["suspended_at"].is_null());
    assert!(entree["archived_at"].is_null());
    assert!(entree["created_at"].is_string());
    assert!(entree["updated_at"].is_string());

    // Fonction de liste directe sous app_rw : zéro ligne sans permission.
    let visibles_sans_droit: i64 =
        sqlx::query_scalar("SELECT count(*) FROM iam_lister_tenants_plateforme($1)")
            .bind(simple_owner)
            .fetch_one(state.pool())
            .await?;
    assert_eq!(visibles_sans_droit, 0);
    let visibles_avec_droit: i64 =
        sqlx::query_scalar("SELECT count(*) FROM iam_lister_tenants_plateforme($1)")
            .bind(acteur)
            .fetch_one(state.pool())
            .await?;
    assert!(visibles_avec_droit >= 1);

    // 2. Permissions, validation du motif et matrice des transitions.
    let chemin_activation = format!("{CHEMIN_PLATEFORME}/{cible}/activate");
    let (status, _) = envoyer(
        &app,
        "POST",
        &chemin_activation,
        None,
        Some(json!({ "reason": "Ouverture officielle" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for bearer in [&bearer_simple, &bearer_comptable] {
        let (status, corps) = envoyer(
            &app,
            "POST",
            &chemin_activation,
            Some(bearer),
            Some(json!({ "reason": "Ouverture officielle" })),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{corps:?}");
        let corps = corps.expect("corps 403");
        assert_eq!(corps["code"], "FORBIDDEN");
        assert_eq!(corps["message"], MESSAGE_PERMISSION_REFUSEE_CYCLE_VIE);
    }
    for (corps, attendu_details) in [
        (json!({}), "Le motif du changement d'état est obligatoire."),
        (json!({ "reason": "ok" }), "entre 5 et 500 caractères"),
        (
            json!({ "reason": "a".repeat(501) }),
            "entre 5 et 500 caractères",
        ),
        (
            json!({ "reason": 12345 }),
            "Le motif du changement d'état est obligatoire.",
        ),
    ] {
        let (status, reponse) = envoyer(
            &app,
            "POST",
            &chemin_activation,
            Some(&bearer_acteur),
            Some(corps),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reponse:?}");
        let reponse = reponse.expect("corps 422");
        assert_eq!(reponse["code"], "VALIDATION_ERROR");
        assert!(
            reponse["details"]
                .as_array()
                .expect("details")
                .iter()
                .any(|detail| detail
                    .as_str()
                    .unwrap_or_default()
                    .contains(attendu_details))
        );
    }
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_PLATEFORME}/pas-un-uuid/activate"),
        Some(&bearer_acteur),
        Some(json!({ "reason": "Ouverture officielle" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(corps.expect("corps 404")["code"], "TENANT_NOT_FOUND");
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_PLATEFORME}/{cible}/suspend"),
        Some(&bearer_acteur),
        Some(json!({ "reason": "Suspension impossible à cet état" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let corps = corps.expect("corps 409");
    assert_eq!(corps["code"], "TENANT_STATE_INVALID");
    assert_eq!(corps["message"], MESSAGE_TRANSITION_INVALIDE);

    // La session de l'acteur passe par l'établissement support : il ne le ferme pas.
    let etat_support = async || {
        sqlx::query_scalar::<_, String>("SELECT status FROM tenants WHERE id = $1")
            .bind(support.as_uuid())
            .fetch_one(&admin)
            .await
    };
    let etat_avant = etat_support().await?;
    for action in ["suspend", "archive"] {
        let (status, corps) = envoyer(
            &app,
            "POST",
            &format!("{CHEMIN_PLATEFORME}/{}/{action}", support.as_uuid()),
            Some(&bearer_acteur),
            Some(json!({ "reason": "Fermeture de mon propre établissement" })),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{action} : {corps:?}");
        assert_eq!(corps.expect("corps 409")["code"], "OWN_TENANT");
    }
    assert_eq!(etat_support().await?, etat_avant);

    // Fonction de transition directe sous app_rw sans permission : refus et
    // aucun changement d'état.
    let resultat_direct: String = sqlx::query_scalar(
        "SELECT resultat FROM iam_transitionner_tenant_plateforme($1, $2, $3, $4)",
    )
    .bind(cible)
    .bind("activate")
    .bind("Ouverture officielle")
    .bind(simple_owner)
    .fetch_one(state.pool())
    .await?;
    assert_eq!(resultat_direct, "permission_refusee");

    // 3. Activation motivée : statut actif, horodatage, audit.
    let (status, reponse) = envoyer(
        &app,
        "POST",
        &chemin_activation,
        Some(&bearer_acteur),
        Some(json!({ "reason": "Ouverture officielle de l'établissement" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps activation");
    assert_eq!(reponse["tenant"]["id"], json!(cible.to_string()));
    assert_eq!(reponse["tenant"]["status"], "active");
    assert_eq!(reponse["previous_status"], "configuration");
    assert_eq!(reponse["sessions_revoked"], 0);
    let activated_at_initial = reponse["tenant"]["activated_at"]
        .as_str()
        .expect("activated_at renseigné")
        .to_string();
    let (statut_db, active_db, version_apres_activation): (String, bool, i64) = sqlx::query_as(
        "SELECT status, activated_at IS NOT NULL, version FROM tenants WHERE id = $1",
    )
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(statut_db, "active");
    assert!(active_db);
    assert_eq!(version_apres_activation, 2);
    let audit_activation: (String, Value, Option<Value>) = sqlx::query_as(
        "SELECT after_data->>'status', metadata, before_data
         FROM audit_events
         WHERE tenant_id = $1 AND action = 'tenant.activated' AND resource_id = $2",
    )
    .bind(cible)
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(audit_activation.0, "active");
    assert_eq!(
        audit_activation.1["reason"],
        "Ouverture officielle de l'établissement"
    );
    assert_eq!(audit_activation.1["previous_status"], "configuration");
    assert_eq!(audit_activation.1["new_status"], "active");
    assert_eq!(
        audit_activation.2.expect("avant")["status"],
        "configuration"
    );

    // 4. Connexions et donnée métier avant suspension (deux sessions actives).
    // Le membre ordinaire se connecte par mot de passe (MFA non requis).
    let (status, connexion) = connecter_et_extraits(&app, &email_membre, &mot_de_passe).await?;
    assert_eq!(status, StatusCode::OK, "{connexion:?}");
    let connexion = connexion.expect("corps connexion");
    assert_eq!(connexion["selection_required"], false);
    assert!(connexion["access_token"].is_string());
    assert!(connexion["refresh_token"].is_string());

    // Deux sessions du propriétaire pour vérifier la révocation en masse.
    let session_1 = ouvrir_session(
        &state,
        owner_cible,
        TenantId::from_uuid(cible),
        membership_cible,
    )
    .await?;
    let bearer_1 = porteur(&session_1);
    let refresh_1 = session_1.refresh_token.clone();
    let session_2 = ouvrir_session(
        &state,
        owner_cible,
        TenantId::from_uuid(cible),
        membership_cible,
    )
    .await?;
    let bearer_2 = porteur(&session_2);
    let refresh_2 = session_2.refresh_token.clone();

    let (status, courant) = envoyer(&app, "GET", CHEMIN_SESSION, Some(&bearer_1), None).await;
    assert_eq!(status, StatusCode::OK, "{courant:?}");
    let (status, niveaux) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_1),
        Some(json!({ "levels": ["maternelle"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{niveaux:?}");
    assert_eq!(niveaux.expect("niveaux")["levels"], json!(["maternelle"]));
    let sessions_actives: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(sessions_actives, 3);

    // 5. Suspension : motif validé, sessions révoquées, accès bloqués, audit.
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_PLATEFORME}/{cible}/suspend"),
        Some(&bearer_acteur),
        Some(json!({ "reason": "abc" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{corps:?}");
    let (status, reponse) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_PLATEFORME}/{cible}/suspend"),
        Some(&bearer_acteur),
        Some(json!({ "reason": "Suspension pour impayés" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps suspension");
    assert_eq!(reponse["tenant"]["status"], "suspended");
    assert_eq!(reponse["previous_status"], "active");
    assert!(reponse["tenant"]["suspended_at"].is_string());
    assert!(reponse["tenant"]["activated_at"].is_string());
    assert!(reponse["sessions_revoked"].as_i64().unwrap_or(0) >= 3);
    let (statut_db, suspended_db): (String, bool) =
        sqlx::query_as("SELECT status, suspended_at IS NOT NULL FROM tenants WHERE id = $1")
            .bind(cible)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_db, "suspended");
    assert!(suspended_db);
    let sessions_revoquees_db: Vec<(String, Option<String>, bool)> = sqlx::query_as(
        "SELECT status, revoked_reason, revoked_at IS NOT NULL
         FROM sessions WHERE tenant_id = $1",
    )
    .bind(cible)
    .fetch_all(&admin)
    .await?;
    assert_eq!(sessions_revoquees_db.len(), 3);
    for (statut, raison, revoquee_le) in &sessions_revoquees_db {
        assert_eq!(statut, "revoked");
        assert_eq!(raison.as_deref(), Some("tenant_suspended"));
        assert!(revoquee_le);
    }

    // Jetons existants refusés, rafraîchissement refusé, connexion refusée.
    for bearer in [&bearer_1, &bearer_2] {
        let (status, corps) = envoyer(&app, "GET", CHEMIN_SESSION, Some(bearer), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(corps.expect("corps 401")["code"], "SESSION_INVALID");
        let (status, _) = envoyer(
            &app,
            "PUT",
            CHEMIN_NIVEAUX,
            Some(bearer),
            Some(json!({ "levels": ["primaire"] })),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    for refresh in [&refresh_1, &refresh_2] {
        let (status, corps) = envoyer(
            &app,
            "POST",
            CHEMIN_RAFRAICHISSEMENT,
            None,
            Some(json!({ "refresh_token": refresh })),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{corps:?}");
        assert_eq!(corps.expect("corps 401")["code"], "SESSION_INVALID");
    }
    let (status, refus) = connecter_et_extraits(&app, &email_membre, &mot_de_passe).await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refus:?}");
    let refus = refus.expect("corps 403");
    assert_eq!(refus["code"], "TENANT_INACTIVE");

    let audit_suspension: (Value, Option<Value>) = sqlx::query_as(
        "SELECT metadata, after_data
         FROM audit_events
         WHERE tenant_id = $1 AND action = 'tenant.suspended' AND resource_id = $2",
    )
    .bind(cible)
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(audit_suspension.0["reason"], "Suspension pour impayés");
    assert_eq!(audit_suspension.0["previous_status"], "active");
    assert_eq!(audit_suspension.0["new_status"], "suspended");
    assert!(audit_suspension.0["sessions_revoked"].as_i64().unwrap_or(0) >= 2);
    assert_eq!(audit_suspension.1.expect("apres")["status"], "suspended");
    let audits_hors_tenant: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE tenant_id <> $1 AND action = 'tenant.suspended' AND resource_id = $1",
    )
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(audits_hors_tenant, 0);

    // 6. Réactivation : accès restauré, données conservées, audit.
    let (status, corps) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_PLATEFORME}/{cible}/activate"),
        Some(&bearer_acteur),
        Some(json!({ "reason": "Activation impossible depuis une suspension" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{corps:?}");
    let (status, reponse) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_PLATEFORME}/{cible}/reactivate"),
        Some(&bearer_acteur),
        Some(json!({ "reason": "Régularisation effectuée" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps réactivation");
    assert_eq!(reponse["tenant"]["status"], "active");
    assert_eq!(reponse["previous_status"], "suspended");
    assert!(reponse["tenant"]["suspended_at"].is_null());
    assert_eq!(
        reponse["tenant"]["activated_at"],
        json!(activated_at_initial)
    );
    assert_eq!(reponse["sessions_revoked"], 0);
    let (statut_db, suspended_db): (String, bool) =
        sqlx::query_as("SELECT status, suspended_at IS NOT NULL FROM tenants WHERE id = $1")
            .bind(cible)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_db, "active");
    assert!(!suspended_db);

    // Anciens jetons toujours révoqués ; nouvelle connexion possible et donnée
    // métier conservée.
    let (status, _) = envoyer(&app, "GET", CHEMIN_SESSION, Some(&bearer_1), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = envoyer(
        &app,
        "POST",
        CHEMIN_RAFRAICHISSEMENT,
        None,
        Some(json!({ "refresh_token": refresh_1 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Nouvelle connexion par mot de passe rétablie et nouvelle session émise.
    let (status, connexion_retablie) =
        connecter_et_extraits(&app, &email_membre, &mot_de_passe).await?;
    assert_eq!(status, StatusCode::OK, "{connexion_retablie:?}");
    assert_eq!(
        connexion_retablie.expect("connexion rétablie")["selection_required"],
        false
    );
    let session_3 = ouvrir_session(
        &state,
        owner_cible,
        TenantId::from_uuid(cible),
        membership_cible,
    )
    .await?;
    let bearer_3 = porteur(&session_3);
    let refresh_3 = session_3.refresh_token.clone();
    let (status, niveaux) = envoyer(&app, "GET", CHEMIN_NIVEAUX, Some(&bearer_3), None).await;
    assert_eq!(status, StatusCode::OK, "{niveaux:?}");
    assert_eq!(
        niveaux.expect("niveaux conservés")["levels"],
        json!(["maternelle"])
    );
    let membership_preservee: (String, bool) =
        sqlx::query_as("SELECT status, is_owner FROM tenant_memberships WHERE id = $1")
            .bind(membership_cible)
            .fetch_one(&admin)
            .await?;
    assert_eq!(membership_preservee, ("active".to_string(), true));
    let audit_reactivation: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events
         WHERE tenant_id = $1 AND action = 'tenant.reactivated' AND resource_id = $2",
    )
    .bind(cible)
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(audit_reactivation["reason"], "Régularisation effectuée");
    assert_eq!(audit_reactivation["previous_status"], "suspended");
    assert_eq!(audit_reactivation["new_status"], "active");
    assert_eq!(audit_reactivation["sessions_revoked"], 0);

    // 7. Archivage : écritures interdites, données conservées, état terminal.
    let (status, reponse) = envoyer(
        &app,
        "POST",
        &format!("{CHEMIN_PLATEFORME}/{cible}/archive"),
        Some(&bearer_acteur),
        Some(json!({ "reason": "Fermeture définitive de l'établissement" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reponse:?}");
    let reponse = reponse.expect("corps archivage");
    assert_eq!(reponse["tenant"]["status"], "archived");
    assert_eq!(reponse["previous_status"], "active");
    assert!(reponse["tenant"]["archived_at"].is_string());
    assert!(reponse["sessions_revoked"].as_i64().unwrap_or(0) >= 1);
    let (statut_db, archived_db): (String, bool) =
        sqlx::query_as("SELECT status, archived_at IS NOT NULL FROM tenants WHERE id = $1")
            .bind(cible)
            .fetch_one(&admin)
            .await?;
    assert_eq!(statut_db, "archived");
    assert!(archived_db);
    let sessions_actives_apres_archivage: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(sessions_actives_apres_archivage, 0);

    let (status, _) = envoyer(&app, "GET", CHEMIN_SESSION, Some(&bearer_3), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = envoyer(
        &app,
        "PUT",
        CHEMIN_NIVEAUX,
        Some(&bearer_3),
        Some(json!({ "levels": ["primaire"] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = envoyer(
        &app,
        "POST",
        CHEMIN_RAFRAICHISSEMENT,
        None,
        Some(json!({ "refresh_token": refresh_3 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, refus) = connecter_et_extraits(&app, &email_membre, &mot_de_passe).await?;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refus:?}");
    assert_eq!(refus.expect("corps 403")["code"], "TENANT_INACTIVE");

    // Données conservées (aucune suppression) et audit d'archivage.
    let niveaux_conserves: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_education_levels WHERE tenant_id = $1 AND level_code = 'maternelle'")
            .bind(cible)
            .fetch_one(&admin)
            .await?;
    assert_eq!(niveaux_conserves, 1);
    let utilisateur_conserve: String = sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
        .bind(owner_cible)
        .fetch_one(&admin)
        .await?;
    assert_eq!(utilisateur_conserve, "active");
    let audit_archivage: (Value, Option<Value>) = sqlx::query_as(
        "SELECT metadata, after_data
         FROM audit_events
         WHERE tenant_id = $1 AND action = 'tenant.archived' AND resource_id = $2",
    )
    .bind(cible)
    .bind(cible)
    .fetch_one(&admin)
    .await?;
    assert_eq!(
        audit_archivage.0["reason"],
        "Fermeture définitive de l'établissement"
    );
    assert_eq!(audit_archivage.0["previous_status"], "active");
    assert_eq!(audit_archivage.0["new_status"], "archived");
    assert_eq!(audit_archivage.1.expect("apres")["status"], "archived");

    // État terminal : aucune transition sortante depuis archived.
    for transition in ["activate", "suspend", "reactivate", "archive"] {
        let (status, corps) = envoyer(
            &app,
            "POST",
            &format!("{CHEMIN_PLATEFORME}/{cible}/{transition}"),
            Some(&bearer_acteur),
            Some(json!({ "reason": "Transition impossible depuis l'archivage" })),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{transition} : {corps:?}");
        assert_eq!(corps.expect("corps 409")["code"], "TENANT_STATE_INVALID");
    }

    // Les quatre transitions sont motivées et auditées dans le seul tenant cible.
    let audits_transitions: Vec<(String, Option<String>, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT action, metadata->>'reason', resource_type, actor_user_id
         FROM audit_events
         WHERE tenant_id = $1 AND resource_id = $2
           AND action IN ('tenant.activated', 'tenant.suspended', 'tenant.reactivated', 'tenant.archived')
         ORDER BY created_at, id",
    )
    .bind(cible)
    .bind(cible)
    .fetch_all(&admin)
    .await?;
    assert_eq!(audits_transitions.len(), 4);
    for (action, raison, type_ressource, acteur_audit) in &audits_transitions {
        assert!(
            raison
                .as_deref()
                .is_some_and(|valeur| valeur.chars().count() >= 5),
            "motif absent pour {action}"
        );
        assert_eq!(type_ressource, "tenant");
        assert_eq!(*acteur_audit, Some(acteur));
    }
    let actions_auditees: Vec<&str> = audits_transitions
        .iter()
        .map(|(action, _, _, _)| action.as_str())
        .collect();
    for attendue in [
        "tenant.activated",
        "tenant.suspended",
        "tenant.reactivated",
        "tenant.archived",
    ] {
        assert!(
            actions_auditees.contains(&attendue),
            "audit {attendue} manquant : {actions_auditees:?}"
        );
    }

    Ok(())
}

/// Charge utile de provisionnement paramétrable pour le cas de conflit.
struct Charge {
    name: &'static str,
    establishment_type: &'static str,
    country: &'static str,
    domain: String,
    initial_admin_email: String,
    expires_in_hours: i64,
}

impl Charge {
    fn defaut(domain: String) -> Self {
        Self {
            name: "École Saint-Joseph Kinshasa",
            establishment_type: "secondaire",
            country: "CD",
            domain,
            initial_admin_email: "admin.initial@example.rdc".to_string(),
            expires_in_hours: 48,
        }
    }

    fn en_json(&self) -> Value {
        json!({
            "name": self.name,
            "establishment_type": self.establishment_type,
            "country": self.country,
            "domain": self.domain,
            "initial_admin_email": self.initial_admin_email,
            "expires_in_hours": self.expires_in_hours,
        })
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_etablissements_se_lisent_page_par_page_et_se_cherchent_sans_accents() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let agent = &banc.directeur;
    attribuer_role_global(&banc.admin, agent.user_id, "SUPER_ADMIN", agent.user_id)
        .await
        .expect("rôle de plateforme");
    // Les autres tests créent aussi des établissements : un mot propre à celui-ci
    // isole ses cent un. Tous créés au même instant.
    let mot = TenantId::new().as_uuid().simple().to_string();
    sqlx::query(
        "INSERT INTO tenants (id, code, name, status)
         SELECT gen_random_uuid(), 'soeurs-' || n || '-' || $1,
                'Lycée des Sœurs no' || n || 'z ' || $1,
                CASE WHEN n = 7 THEN 'suspended' ELSE 'active' END
           FROM generate_series(1, 101) n",
    )
    .bind(&mot)
    .execute(&banc.admin)
    .await
    .expect("établissements");
    let chemin = format!("{CHEMIN_PLATEFORME}?q={mot}");
    let tenants = banc.parcourir(&chemin, agent, 101).await;
    assert!(tenants.iter().all(|tenant| tenant["code"].is_string()));

    let trouves = banc
        .parcourir(&format!("{chemin}%20NO42Z%20lycee%20soeurs"), agent, 1)
        .await;
    assert_eq!(trouves[0]["name"], format!("Lycée des Sœurs no42z {mot}"));
    let suspendus = banc
        .parcourir(&format!("{chemin}&status=suspended"), agent, 1)
        .await;
    assert_eq!(suspendus[0]["name"], format!("Lycée des Sœurs no7z {mot}"));
    // Trois écoles, dont une plus ancienne : le nom, puis la date, dans les deux sens.
    sqlx::query(
        "INSERT INTO tenants (id, code, name, status, created_at)
         SELECT gen_random_uuid(), 'tri-' || jours || '-' || $1, nom || ' tri' || $1, 'active',
                now() - make_interval(days => jours)
           FROM (VALUES ('Baobab', 3), ('acacia', 2), ('Cèdre', 1)) v (nom, jours)",
    )
    .bind(&mot)
    .execute(&banc.admin)
    .await
    .expect("établissements à trier");
    for (tri, attendu) in [
        ("", ["Cèdre", "acacia", "Baobab"]),
        ("name", ["acacia", "Baobab", "Cèdre"]),
        ("-name", ["Cèdre", "Baobab", "acacia"]),
        ("created_at", ["Baobab", "acacia", "Cèdre"]),
    ] {
        let (_, corps) = banc
            .appeler(
                "GET",
                &format!("{CHEMIN_PLATEFORME}?q=tri{mot}&sort={tri}"),
                agent,
                None,
            )
            .await;
        let noms: Vec<&str> = corps["items"]
            .as_array()
            .expect("établissements")
            .iter()
            .filter_map(|tenant| tenant["name"].as_str()?.split(' ').next())
            .collect();
        assert_eq!(noms, attendu, "{tri}");
    }
    for invalide in ["status=ferme", "sort=domain"] {
        let (statut, corps) = banc
            .appeler("GET", &format!("{chemin}&{invalide}"), agent, None)
            .await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!("VALIDATION_ERROR")),
            "{invalide}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_premiere_invitation_se_renvoie_tant_que_l_ecole_n_a_pas_de_proprietaire() {
    let banc = crate::banc::Banc::nouveau(axum::Router::new()).await;
    let agent = banc.compte("ENSEIGNANT").await;
    attribuer_role_global(&banc.admin, agent.user_id, "SUPER_ADMIN", agent.user_id)
        .await
        .expect("rôle de plateforme");
    let mot = TenantId::new().as_uuid().simple().to_string();
    let creation = json!({
        "name": format!("École {mot}"),
        "establishment_type": "primaire",
        "country": "CD",
        "domain": format!("e{mot}.cd"),
        "initial_admin_email": format!("faute.{mot}@example.rdc"),
    });
    let (statut, cree) = banc
        .appeler("POST", CHEMIN_PLATEFORME, &agent, Some(creation))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{cree}");
    let ecole: Uuid = cree["tenant"]["id"].as_str().unwrap().parse().unwrap();
    let chemin = format!("{CHEMIN_PLATEFORME}/{ecole}/invitation");
    let renvoyer = async |compte: &crate::banc::Compte, saisie: Value| {
        banc.appeler("POST", &chemin, compte, Some(saisie)).await
    };
    let etat = async || {
        let recherche = format!("{CHEMIN_PLATEFORME}?q={mot}");
        banc.parcourir(&recherche, &agent, 1).await[0]["first_invitation"].clone()
    };
    let accepter = async |jeton: &Value| {
        let saisie = json!({ "token": jeton, "password": "FleuveCongo2026" });
        let (statut, _, octets) = banc
            .appeler_brut(
                "POST",
                "/api/v1/invitations/accept",
                None,
                Some(saisie),
                &[],
            )
            .await;
        let corps: Value = serde_json::from_slice(&octets).expect("corps JSON");
        (statut, corps)
    };

    let attente = etat().await;
    assert_eq!(attente["status"], "pending");
    assert_eq!(attente["email"], format!("faute.{mot}@example.rdc"));
    assert_eq!(attente["owner_active"], false);
    let (statut, _) = renvoyer(&banc.directeur, json!({})).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, corps) = renvoyer(&agent, json!({ "email": "sans-arobase" })).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");

    // Expirée : elle repart à la même adresse, et l'ancien lien ne vaut plus rien.
    sqlx::query(
        "UPDATE tenant_invitations SET created_at = now() - interval '4 days',
                expires_at = now() - interval '1 day' WHERE tenant_id = $1",
    )
    .bind(ecole)
    .execute(&banc.admin)
    .await
    .expect("invitation expirée");
    assert_eq!(etat().await["status"], "expired");
    let deja = banc.emails.messages().len();
    let (statut, renvoi) = renvoyer(&agent, json!({})).await;
    assert_eq!(statut, StatusCode::CREATED, "{renvoi}");
    assert_eq!(renvoi["invitation_email_sent"], true);
    assert_eq!(
        banc.emails.messages()[deja].destinataire,
        format!("faute.{mot}@example.rdc")
    );
    assert_eq!(etat().await["status"], "pending");
    let (statut, corps) = accepter(&cree["invitation_token"]).await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");

    // Adresse corrigée : celle d'avant est révoquée elle aussi.
    let juste = format!("juste.{mot}@example.rdc");
    let (statut, corrige) = renvoyer(&agent, json!({ "email": juste })).await;
    assert_eq!(statut, StatusCode::CREATED, "{corrige}");
    assert_eq!(etat().await["email"], juste);
    let (statut, _) = accepter(&renvoi["invitation_token"]).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let en_attente: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tenant_invitations WHERE tenant_id = $1 AND status = 'pending'",
    )
    .bind(ecole)
    .fetch_one(&banc.admin)
    .await
    .expect("invitations");
    assert_eq!(en_attente, 1);
    let traces: Vec<Value> = sqlx::query_scalar(
        "SELECT metadata FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.invitation_created' ORDER BY created_at",
    )
    .bind(ecole)
    .fetch_all(&banc.admin)
    .await
    .expect("traces");
    assert_eq!(traces.len(), 3);
    assert_eq!(traces[2]["invitations_revoked"], 1);
    assert!(!format!("{traces:?}").contains(&juste), "{traces:?}");

    // Une fois l'école à quelqu'un, la plateforme n'invite plus.
    let (statut, corps) = accepter(&corrige["invitation_token"]).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let fini = etat().await;
    assert_eq!(fini["status"], "accepted");
    assert_eq!(fini["owner_active"], true);
    assert_eq!(fini["email"], Value::Null, "plus rien à corriger");
    let (statut, corps) = renvoyer(&agent, json!({})).await;
    assert_eq!(statut, StatusCode::CONFLICT, "{corps}");
    assert_eq!(corps["code"], "OWNER_ALREADY_ACTIVE");

    // Son départ rouvre la voie, tant que l'école n'est pas fermée.
    for (changement, code) in [
        (
            "UPDATE tenant_memberships SET status = 'revoked' WHERE tenant_id = $1",
            None,
        ),
        (
            "UPDATE tenants SET status = 'archived', archived_at = now() WHERE id = $1",
            Some("TENANT_STATE_INVALID"),
        ),
    ] {
        sqlx::query(changement)
            .bind(ecole)
            .execute(&banc.admin)
            .await
            .expect("changement");
        let (statut, corps) = renvoyer(&agent, json!({})).await;
        match code {
            None => assert_eq!(statut, StatusCode::CREATED, "{corps}"),
            Some(code) => assert_eq!(
                (statut, &corps["code"]),
                (StatusCode::CONFLICT, &json!(code))
            ),
        }
    }
    let inconnue = format!("{CHEMIN_PLATEFORME}/{}/invitation", Uuid::now_v7());
    let (statut, corps) = banc
        .appeler("POST", &inconnue, &agent, Some(json!({})))
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");
}
