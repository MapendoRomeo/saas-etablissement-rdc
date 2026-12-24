//! Provisionnement d'un tenant et de son administrateur initial par la
//! plateforme (US-05-01, FR-SAAS-001..003, FR-SAAS-011, architecture § 6.5).
//!
//! - `POST /api/v1/platform/tenants` : crée un établissement en état
//!   « en configuration » (`configuration`) avec son nom, son type, son pays et
//!   un domaine unique, puis émet l'invitation expirante de l'administrateur
//!   initial (`role_code = PROMOTEUR`, marqueur `is_initial_admin`).
//! - Authentification : jeton de session valide (`valider_bearer`) et
//!   permission globale `saas.tenant.approve` vérifiée dans les rôles SaaS du
//!   compte actif (`iam_permissions_globales_utilisateur`), jamais dans les
//!   rôles du tenant de la session. La fonction `iam_creer_tenant_plateforme`
//!   revérifie ce droit côté base avant insertion.
//! - Isolation : toutes les écritures (tenant via la fonction SECURITY
//!   DEFINER, invitation et audit sous RLS) sont faites dans une seule
//!   transaction `TenantDb` portant le contexte du *nouveau* tenant ; aucune
//!   donnée métier d'un autre établissement n'est lue ni écrite.
//! - Audit : `tenant.provisioned` (création du tenant) et
//!   `iam.invitation_created` (invitation de l'administrateur initial), sans
//!   jeton brut, sans hachage et avec e-mail masqué.
//! - Limite connue : les sessions actuelles sont scopées à un tenant actif
//!   (`sessions.tenant_id NOT NULL`) ; l'administrateur de plateforme exerce
//!   donc depuis une session de son établissement de rattachement. Le
//!   back-office et les sessions de plateforme dédiées relèvent de
//!   FR-SAAS-011.
//!
//! Toute l'opération est atomique : en cas d'échec (domaine déjà utilisé,
//! erreur d'audit…), aucun tenant partiel n'est visible.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    DEFAULT_EXPIRATION_HOURS, MAX_EXPIRATION_HOURS, MIN_EXPIRATION_HOURS,
    generate_invitation_token, normalize_email,
};
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::iam::{
    construire_message_invitation, erreur_interne, est_violation_unique, masquer_email,
    reponse_erreur, texte_obligatoire,
};
use crate::observability::RequestContext;
use crate::session::valider_bearer;
use crate::state::AppState;

const PERMISSION_PLATEFORME_CREER_TENANT: &str = "saas.tenant.approve";
const ROLE_ADMIN_INITIAL: &str = "PROMOTEUR";
const TYPES_ETABLISSEMENT: [&str; 4] = ["maternelle", "primaire", "secondaire", "mixte"];

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission de plateforme requise pour créer un établissement.";
const MESSAGE_VALIDATION: &str = "Les données de création de l'établissement sont invalides.";
const MESSAGE_DOMAINE_UTILISE: &str = "Ce domaine est déjà utilisé par un autre établissement.";

/// Normalise un domaine saisi (espaces, casse, point final) sans accepter de
/// schéma, de chemin ni de port. Retourne `None` si le format reste invalide.
fn normaliser_domaine(brut: &str) -> Option<String> {
    let domaine = brut.trim().trim_end_matches('.').to_ascii_lowercase();
    if !(4..=253).contains(&domaine.len()) || !domaine.is_ascii() {
        return None;
    }
    let labels: Vec<&str> = domaine.split('.').collect();
    if labels.len() < 2 {
        return None;
    }
    let (tld, autres) = labels.split_last()?;
    if !(2..=63).contains(&tld.len()) || !tld.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let labels_valides = autres.iter().all(|label| {
        let octets = label.as_bytes();
        !octets.is_empty()
            && octets.len() <= 63
            && octets
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
            && octets[0] != b'-'
            && octets[octets.len() - 1] != b'-'
    });
    labels_valides.then_some(domaine)
}

/// Translittère les caractères accentués courants en ASCII pour le code
/// technique du tenant.
fn replier_caractere(caractere: char) -> Option<&'static str> {
    match caractere {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => Some("a"),
        'ç' => Some("c"),
        'è' | 'é' | 'ê' | 'ë' => Some("e"),
        'ì' | 'í' | 'î' | 'ï' => Some("i"),
        'ñ' => Some("n"),
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' => Some("o"),
        'ù' | 'ú' | 'û' | 'ü' => Some("u"),
        'ý' | 'ÿ' => Some("y"),
        'æ' => Some("ae"),
        'œ' => Some("oe"),
        _ => None,
    }
}

/// Construit un code tenant unique et conforme (`^[a-z0-9][a-z0-9-]*[a-z0-9]$`,
/// 2 à 63 caractères) à partir du nom et d'un suffixe aléatoire de l'UUIDv7.
fn code_tenant_depuis_nom(nom: &str, tenant_id: Uuid) -> String {
    let mut slug = String::new();
    let mut dernier_tiret = false;
    for original in nom.chars() {
        for caractere in original.to_lowercase() {
            if let Some(remplacement) = replier_caractere(caractere) {
                slug.push_str(remplacement);
                dernier_tiret = false;
            } else if caractere.is_ascii_alphanumeric() {
                slug.push(caractere);
                dernier_tiret = false;
            } else if !dernier_tiret && !slug.is_empty() {
                slug.push('-');
                dernier_tiret = true;
            }
        }
        if slug.len() >= 50 {
            break;
        }
    }
    let base = slug.trim_matches('-');
    let base = if base.is_empty() {
        "etablissement"
    } else {
        base
    };
    let identifiant = tenant_id.simple().to_string();
    let suffixe = &identifiant[identifiant.len() - 12..];
    format!("{base}-{suffixe}")
}

async fn charge_permissions_globales(
    state: &AppState,
    user_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT permission_code FROM iam_permissions_globales_utilisateur($1)")
        .bind(user_id)
        .fetch_all(state.pool())
        .await
}

/// `POST /api/v1/platform/tenants` — provisionne un tenant en état
/// « en configuration » et invite son administrateur initial.
pub async fn creer_tenant(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let acteur = session.user_id;

    // Permission globale SaaS : lue dans les rôles globaux du compte actif,
    // jamais dans les rôles de tenant de la session.
    let permissions = match charge_permissions_globales(&state, acteur).await {
        Ok(permissions) => permissions,
        Err(err) => return erreur_interne(&context, &err),
    };
    if !permissions
        .iter()
        .any(|permission| permission == PERMISSION_PLATEFORME_CREER_TENANT)
    {
        return reponse_erreur(
            &context,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            MESSAGE_PERMISSION_REFUSEE,
            vec![],
        );
    }

    let mut details = Vec::new();
    let nom = match texte_obligatoire(&payload, "name") {
        Some(brut) => {
            let valeur = brut.trim().to_string();
            if (2..=200).contains(&valeur.chars().count()) {
                Some(valeur)
            } else {
                details.push(
                    "name : Le nom de l'établissement doit contenir entre 2 et 200 caractères."
                        .to_string(),
                );
                None
            }
        }
        None => {
            details.push("name : Le nom de l'établissement est obligatoire.".to_string());
            None
        }
    };
    let type_etablissement = match texte_obligatoire(&payload, "establishment_type") {
        Some(brut) => {
            let valeur = brut.trim().to_ascii_lowercase();
            if TYPES_ETABLISSEMENT.contains(&valeur.as_str()) {
                Some(valeur)
            } else {
                details.push(
                    "establishment_type : Le type d'établissement doit être maternelle, primaire, \
                     secondaire ou mixte."
                        .to_string(),
                );
                None
            }
        }
        None => {
            details
                .push("establishment_type : Le type d'établissement est obligatoire.".to_string());
            None
        }
    };
    let pays = match texte_obligatoire(&payload, "country") {
        Some(brut) => {
            let valeur = brut.trim().to_ascii_uppercase();
            if valeur.len() == 2 && valeur.bytes().all(|b| b.is_ascii_uppercase()) {
                Some(valeur)
            } else {
                details.push(
                    "country : Le pays doit être un code ISO à deux lettres (par exemple CD)."
                        .to_string(),
                );
                None
            }
        }
        None => {
            details.push("country : Le pays est obligatoire.".to_string());
            None
        }
    };
    let domaine = match texte_obligatoire(&payload, "domain") {
        Some(brut) => match normaliser_domaine(&brut) {
            Some(domaine) => Some(domaine),
            None => {
                details.push(
                    "domain : Le domaine doit être un nom de domaine valide (par exemple \
                     ecole-exemple.cd)."
                        .to_string(),
                );
                None
            }
        },
        None => {
            details.push("domain : Le domaine est obligatoire.".to_string());
            None
        }
    };
    let email_admin = match texte_obligatoire(&payload, "initial_admin_email") {
        Some(brut) => match normalize_email(&brut) {
            Ok(email) => Some(email),
            Err(err) => {
                details.push(format!("initial_admin_email : {err}"));
                None
            }
        },
        None => {
            details.push(
                "initial_admin_email : L'adresse e-mail de l'administrateur initial est \
                 obligatoire."
                    .to_string(),
            );
            None
        }
    };
    let expires_in_hours = match payload.get("expires_in_hours") {
        None | Some(Value::Null) => Some(DEFAULT_EXPIRATION_HOURS),
        Some(valeur) => match valeur.as_i64() {
            Some(heures) if (MIN_EXPIRATION_HOURS..=MAX_EXPIRATION_HOURS).contains(&heures) => {
                Some(heures)
            }
            _ => {
                details.push(format!(
                    "expires_in_hours : La durée de validité doit être un entier entre \
                     {MIN_EXPIRATION_HOURS} et {MAX_EXPIRATION_HOURS} heures."
                ));
                None
            }
        },
    };
    if !details.is_empty() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            MESSAGE_VALIDATION,
            details,
        );
    }
    let (
        Some(nom),
        Some(type_etablissement),
        Some(pays),
        Some(domaine),
        Some(email_admin),
        Some(expires_in_hours),
    ) = (
        nom,
        type_etablissement,
        pays,
        domaine,
        email_admin,
        expires_in_hours,
    )
    else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            MESSAGE_VALIDATION,
            vec![],
        );
    };

    let tenant = TenantId::new();
    let code = code_tenant_depuis_nom(&nom, tenant.as_uuid());
    let mut tx = match state
        .tenant_db
        .begin(tenant, Some(UserId::from_uuid(acteur)))
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };

    let creation: Result<bool, sqlx::Error> =
        sqlx::query_scalar("SELECT iam_creer_tenant_plateforme($1, $2, $3, $4, $5, $6, $7)")
            .bind(tenant.as_uuid())
            .bind(&code)
            .bind(&nom)
            .bind(&type_etablissement)
            .bind(&pays)
            .bind(&domaine)
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await;
    match creation {
        Ok(true) => {}
        Ok(false) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                MESSAGE_PERMISSION_REFUSEE,
                vec![],
            );
        }
        Err(err) if est_violation_unique(&err) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::CONFLICT,
                "DOMAIN_ALREADY_USED",
                MESSAGE_DOMAINE_UTILISE,
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    let (jeton, jeton_hache) = generate_invitation_token(tenant);
    let invitation_id = Uuid::now_v7();
    let insertion: Result<(Uuid, String), sqlx::Error> = sqlx::query_as(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at,
              is_initial_admin)
         VALUES ($1, $2, $3, $4, $5, 'pending', $6,
                 now() + make_interval(hours => $7::int), true)
         RETURNING id,
                   to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(invitation_id)
    .bind(tenant.as_uuid())
    .bind(&email_admin)
    .bind(ROLE_ADMIN_INITIAL)
    .bind(&jeton_hache)
    .bind(acteur)
    .bind(expires_in_hours)
    .fetch_one(&mut *tx)
    .await;
    let (invitation_id, expires_at) = match insertion {
        Ok(ligne) => ligne,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Audit de la création du tenant : aucune donnée métier d'un autre tenant,
    // e-mail administrateur masqué, jamais de jeton.
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        tenant.as_uuid(),
        Some(acteur),
        &context,
    );
    let metadata_creation = json!({
        "establishment_type": type_etablissement,
        "country": pays,
        "domain": domaine,
        "initial_admin_email_masked": masquer_email(&email_admin),
        "initial_admin_role_code": ROLE_ADMIN_INITIAL,
        "invitation_expires_at": expires_at,
    });
    let apres_creation = json!({
        "code": code,
        "name": nom,
        "status": "configuration",
        "establishment_type": type_etablissement,
        "country": pays,
        "domain": domaine,
    });
    let audit_creation = crate::journal_audit::ecrire_evenement(
        &mut tx,
        &contexte_audit,
        crate::journal_audit::EntreeAudit {
            action: crate::audit_matrice::ACTION_TENANT_PROVISIONED,
            ressource_type: "tenant",
            ressource_id: Some(tenant.as_uuid()),
            avant: None,
            apres: Some(&apres_creation),
            metadata: &metadata_creation,
        },
    )
    .await;
    if let Err(err) = audit_creation {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let metadata_invitation = json!({
        "email_masked": masquer_email(&email_admin),
        "role_code": ROLE_ADMIN_INITIAL,
        "expires_at": expires_at,
        "is_initial_admin": true,
    });
    let apres_invitation = json!({
        "status": "pending",
        "role_code": ROLE_ADMIN_INITIAL,
        "expires_at": expires_at,
        "is_initial_admin": true,
    });
    let audit_invitation = crate::journal_audit::ecrire_evenement(
        &mut tx,
        &contexte_audit,
        crate::journal_audit::EntreeAudit {
            action: crate::audit_matrice::ACTION_INVITATION_CREATED,
            ressource_type: "tenant_invitation",
            ressource_id: Some(invitation_id),
            avant: None,
            apres: Some(&apres_invitation),
            metadata: &metadata_invitation,
        },
    )
    .await;
    if let Err(err) = audit_invitation {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    // Envoi de l'invitation après le commit : un échec d'envoi n'annule pas le
    // provisionnement ; l'invitation reste en attente et peut être renvoyée.
    let message = construire_message_invitation(&email_admin, &nom, &jeton, expires_in_hours);
    let invitation_email_sent = match state.mailer.envoyer(&message) {
        Ok(()) => true,
        Err(err) => {
            tracing::warn!(
                request_id = %context.request_id,
                error = %err,
                "plateforme_invitation_admin_email_send_failed"
            );
            false
        }
    };

    (
        StatusCode::CREATED,
        Json(json!({
            "tenant": {
                "id": tenant,
                "code": code,
                "name": nom,
                "status": "configuration",
                "establishment_type": type_etablissement,
                "country": pays,
                "domain": domaine,
            },
            "invitation": {
                "id": invitation_id,
                "tenant_id": tenant,
                "email": email_admin,
                "role_code": ROLE_ADMIN_INITIAL,
                "expires_at": expires_at,
                "status": "pending",
                "is_initial_admin": true,
            },
            // Conservé côté API (tests, administration) ; le BFF web ne relaie
            // jamais le jeton — le lien d'activation part uniquement par e-mail.
            "invitation_token": jeton,
            "invitation_email_sent": invitation_email_sent,
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domaine_est_normalise_et_valide() {
        assert_eq!(
            normaliser_domaine("  Ecole-Exemple.CD. ").as_deref(),
            Some("ecole-exemple.cd")
        );
        assert_eq!(
            normaliser_domaine("lycee.saint-joseph.rdc").as_deref(),
            Some("lycee.saint-joseph.rdc")
        );
        for invalide in [
            "",
            "localhost",
            "https://ecole.cd",
            "ecole..cd",
            "-ecole.cd",
            "ecole-.cd",
            "ecole.c",
            "ecole.cd/path",
            "ecole.cd:443",
            "ecole.123",
            "école.cd",
        ] {
            assert!(
                normaliser_domaine(invalide).is_none(),
                "domaine invalide accepté : {invalide}"
            );
        }
    }

    #[test]
    fn code_tenant_est_unique_conforme_et_sans_accents() {
        let id = Uuid::now_v7();
        let code = code_tenant_depuis_nom("École Saint-Joseph / Kinshasa", id);
        assert!(code.starts_with("ecole-saint-joseph-kinshasa-"));
        assert!(code.len() <= 63);
        assert!(
            code.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
        assert!(!code.starts_with('-') && !code.ends_with('-'));

        let autre = code_tenant_depuis_nom("École Saint-Joseph / Kinshasa", Uuid::now_v7());
        assert_ne!(code, autre, "le suffixe rend le code unique");

        let vide = code_tenant_depuis_nom("!!!", id);
        assert!(vide.starts_with("etablissement-"));
    }
}
