//! Tests d'intégration du provisionnement d'un tenant et de son
//! administrateur initial par la plateforme (US-05-01, FR-SAAS-001..003,
//! FR-SAAS-011, architecture § 6.5).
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
