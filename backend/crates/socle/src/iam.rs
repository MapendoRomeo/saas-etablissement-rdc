//! Endpoints IAM — invitations et activation de compte (US-02-01, US-03-05,
//! US-03-06, FR-IAM-001, FR-IAM-002, FR-IAM-007, FR-IAM-009, UX-AUTH-07,
//! UX-IAM-02).
//!
//! - `POST /api/v1/invitations` : crée une invitation (tenant, e-mail, rôle
//!   prévu, expiration) en session authentifiée valide (`valider_bearer`) et
//!   sous la permission `user.create` (US-03-05) ; le lien d'activation est
//!   remis par e-mail après le commit (jeton brut jamais journalisé). La
//!   réponse est identique que l'e-mail corresponde ou non à un compte existant
//!   (aucune énumération de comptes) ; seul le hachage SHA-256 du jeton est
//!   stocké et le jeton brut ne part que dans l'e-mail. Le rôle prévu
//!   doit exister (rôle système ou rôle personnalisé du tenant), être actif et
//!   applicable (`422 VALIDATION_ERROR` : code inconnu, rôle désactivé, rôle
//!   `secondary_only` sans niveau `secondaire` activé — FR-IAM-007), et ne pas
//!   dépasser les droits de l'acteur (`403 PRIVILEGE_ESCALATION` audité,
//!   FR-IAM-006). Un rôle sensible demande une identité confirmée à l'instant
//!   (`401 STEP_UP_REQUIRED`, architecture § 7.4).
//! - `POST /api/v1/invitations/accept` : active l'invitation, crée ou réactive
//!   le compte global avec un mot de passe conforme (Argon2id), tient l'adresse
//!   pour vérifiée (le lien n'est parti que là, migration 0055) et crée ou
//!   réactive l'appartenance au tenant, puis attribue le rôle prévu en portée
//!   Établissement (US-03-06 ; auteur = inviteur, repli : le nouvel
//!   utilisateur) si le rôle est encore résolvable et applicable. Un
//!   utilisateur global peut cumuler plusieurs appartenances (un tenant
//!   différent par appartenance) ; deux appartenances actives identiques sont
//!   refusées (`409`). Un membre désactivé ou archivé revient avec ce seul rôle,
//!   et jamais par une invitation antérieure au retrait de son accès.
//!
//! Toutes les écritures métier passent par `TenantDb` (RLS, US-04-01) ; les
//! tables de plateforme `users` et `tenants` ne sont atteintes que par les
//! fonctions `SECURITY DEFINER` explicites `iam_*` (migration 0004).

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    DEFAULT_EXPIRATION_HOURS, EcartEscalade, MAX_EXPIRATION_HOURS, MIN_EXPIRATION_HOURS,
    est_role_saas_reserve, generate_invitation_token, hash_password, hash_token, normalize_email,
    token_tenant, validate_password, validate_role_code, verifier_attribution,
};
use kernel::TenantId;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::attributions_roles::{
    RoleResolu, charger_droits_acteur, confirmer_octroi, resoudre_role_par_code,
    tenant_a_secondaire,
};
use crate::mail::MessageEmail;
use crate::observability::RequestContext;
use crate::session::valider_bearer;
use crate::state::AppState;
use crate::utilisateurs::{PERMISSION_USER_CREATE, acteur_detient};

/// Ligne d'invitation verrouillée par `SELECT … FOR UPDATE` :
/// `(id, email, role_code, invited_by, statut, expirée, administrateur initial)`.
type InvitationVerrouillee = (Uuid, String, String, Option<Uuid>, String, bool, bool);

const MESSAGE_INVITATION_INVALIDE: &str =
    "Cette invitation est invalide, expirée ou a déjà été utilisée.";
const MESSAGE_ESCALADE: &str =
    "Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.";

/// Détails génériques d'un refus d'escalade sur une invitation : seuls les
/// champs en cause sont signalés, sans détailler les droits détenus.
fn details_escalade_invitation(ecart: &EcartEscalade) -> Vec<String> {
    let mut details = Vec::new();
    if !ecart.permissions_manquantes.is_empty() {
        details.push(
            "role_code : Ce rôle contient des permissions que vous ne détenez pas.".to_string(),
        );
    }
    if ecart.portee_depassee {
        details.push(
            "role_code : Ce rôle est de portée Établissement, au-delà de la portée qui vous est \
             attribuée."
                .to_string(),
        );
    }
    details
}

pub fn reponse_erreur(
    context: &RequestContext,
    status: StatusCode,
    code: &'static str,
    message: &'static str,
    details: Vec<String>,
) -> Response {
    (
        status,
        Json(json!({
            "code": code,
            "message": message,
            "details": details,
            "request_id": context.request_id,
            "trace_id": context.trace_id,
        })),
    )
        .into_response()
}

pub fn erreur_interne(context: &RequestContext, cause: &dyn std::fmt::Display) -> Response {
    tracing::error!(
        request_id = %context.request_id,
        trace_id = %context.trace_id,
        error = %cause,
        "iam_internal_error"
    );
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(crate::observability::internal_error_body(context)),
    )
        .into_response()
}

/// Masque une adresse e-mail pour le journal d'audit (`a***@ecole.rdc`).
pub fn masquer_email(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domaine)) => {
            let initiale = local.chars().next().map(String::from).unwrap_or_default();
            format!("{initiale}***@{domaine}")
        }
        None => "***".to_string(),
    }
}

pub fn est_violation_unique(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505")
    )
}

pub fn texte_obligatoire(payload: &Value, cle: &str) -> Option<String> {
    payload
        .get(cle)
        .and_then(Value::as_str)
        .map(|valeur| valeur.to_string())
}

/// `POST /api/v1/invitations` — crée une invitation pour le tenant de
/// l'appelant (session valide, permission `user.create`), remet le lien
/// d'activation par e-mail et renvoie le jeton brut une seule fois.
pub async fn creer_invitation(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let tenant = TenantId::from_uuid(session.tenant_id);
    let acteur = session.user_id;

    let mut details = Vec::new();
    let email = match texte_obligatoire(&payload, "email") {
        Some(brut) => match normalize_email(&brut) {
            Ok(email) => Some(email),
            Err(err) => {
                details.push(format!("email : {err}"));
                None
            }
        },
        None => {
            details.push("email : L'adresse e-mail est obligatoire.".to_string());
            None
        }
    };
    let role_code = match texte_obligatoire(&payload, "role_code") {
        Some(role) if !validate_role_code(&role) => {
            details.push(
                "role_code : Le code de rôle prévu est invalide (majuscules, chiffres et \
                 underscore, 2 à 64 caractères)."
                    .to_string(),
            );
            None
        }
        Some(role) if est_role_saas_reserve(&role) => {
            // FR-IAM-012 : les rôles globaux SaaS ne sont jamais des rôles de
            // tenant et ne peuvent pas être accordés par invitation.
            details
                .push("role_code : Ce code de rôle est réservé à la plateforme SaaS.".to_string());
            None
        }
        Some(role) => Some(role),
        None => {
            details.push("role_code : Le code de rôle prévu est obligatoire.".to_string());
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
            "Les données de l'invitation sont invalides.",
            details,
        );
    }
    let (Some(email), Some(role_code), Some(expires_in_hours)) =
        (email, role_code, expires_in_hours)
    else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les données de l'invitation sont invalides.",
            vec![],
        );
    };

    let mut tx = match state
        .tenant_db
        .begin(tenant, Some(kernel::UserId::from_uuid(acteur)))
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };

    // Le contexte de session (valider_bearer → iam_session_valide) garantit
    // déjà compte, tenant et appartenance actifs ; la permission `user.create`
    // (US-03-05, US-03-01) est vérifiée sur les droits effectifs de l'acteur.
    match acteur_detient(&mut tx, &session, PERMISSION_USER_CREATE).await {
        Ok(true) => {}
        Ok(false) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "Vous n'avez pas la permission requise pour inviter des utilisateurs de cet \
                 établissement.",
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }

    // US-03-06 : le rôle prévu doit exister (rôle système ou rôle
    // personnalisé du tenant), être actif et applicable (niveau `secondaire`
    // activé pour un rôle secondaire-only, FR-IAM-007), et ne pas dépasser
    // les droits de l'acteur (anti-escalade, FR-IAM-006).
    let role = match resoudre_role_par_code(&mut tx, &role_code).await {
        Ok(Some(role)) => role,
        Ok(None) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                "Les données de l'invitation sont invalides.",
                vec![
                    "role_code : Ce code ne correspond à aucun rôle système ni à un rôle \
                     personnalisé de l'établissement."
                        .to_string(),
                ],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if !role.est_actif() {
        let _ = tx.rollback().await;
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les données de l'invitation sont invalides.",
            vec![
                "role_code : Ce rôle personnalisé est désactivé et ne peut pas être attribué."
                    .to_string(),
            ],
        );
    }
    if role.secondaire_only() {
        match tenant_a_secondaire(&mut tx, tenant.as_uuid()).await {
            Ok(true) => {}
            Ok(false) => {
                let _ = tx.rollback().await;
                return reponse_erreur(
                    &context,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "VALIDATION_ERROR",
                    "Les données de l'invitation sont invalides.",
                    vec![
                        "role_code : Ce rôle est réservé au secondaire, or l'établissement n'a \
                         pas de niveau secondaire activé."
                            .to_string(),
                    ],
                );
            }
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        }
    }
    let droits = match charger_droits_acteur(&mut tx, session.tenant_id, session.user_id).await {
        Ok(droits) => droits,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(ecart) = verifier_attribution(&droits, role.code_systeme(), role.permissions(), &[])
    {
        let details = details_escalade_invitation(&ecart);
        let metadata = json!({
            "email_masked": masquer_email(&email),
            "role_code": role_code,
            "role_name": role.name(),
            "permissions_not_held": ecart.permissions_manquantes,
            "scope_exceeded": ecart.portee_depassee,
        });
        let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
            tenant.as_uuid(),
            Some(acteur),
            &context,
        );
        let audit = crate::journal_audit::ecrire_evenement(
            &mut tx,
            &contexte_audit,
            crate::journal_audit::EntreeAudit {
                action: crate::audit_matrice::ACTION_PRIVILEGE_ESCALATION_REFUSED,
                ressource_type: "tenant_invitation",
                ressource_id: None,
                avant: None,
                apres: None,
                metadata: &metadata,
            },
        )
        .await;
        if let Err(err) = audit {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
        if let Err(err) = tx.commit().await {
            return erreur_interne(&context, &err);
        }
        return reponse_erreur(
            &context,
            StatusCode::FORBIDDEN,
            "PRIVILEGE_ESCALATION",
            MESSAGE_ESCALADE,
            details,
        );
    }
    if let Err(reponse) = confirmer_octroi(&state, &context, &headers, &session, role.permissions())
    {
        let _ = tx.rollback().await;
        return reponse;
    }

    // Une seule invitation active par e-mail et par tenant : les invitations
    // actives précédentes sont révoquées.
    if let Err(err) = sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'revoked', revoked_at = now(), updated_at = now(), version = version + 1
         WHERE email = $1 AND status = 'pending'",
    )
    .bind(&email)
    .execute(&mut *tx)
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let (jeton, jeton_hache) = generate_invitation_token(tenant);
    let invitation_id = Uuid::now_v7();
    let insertion: Result<(Uuid, String), sqlx::Error> = sqlx::query_as(
        "INSERT INTO tenant_invitations
             (id, tenant_id, email, role_code, token_hash, status, invited_by, expires_at)
         VALUES ($1, $2, $3, $4, $5, 'pending', $6, now() + make_interval(hours => $7::int))
         RETURNING id,
                   to_char(expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(invitation_id)
    .bind(tenant.as_uuid())
    .bind(&email)
    .bind(&role_code)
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

    // Audit (FR-AUD-002) : e-mail masqué, jamais le jeton ni son hachage.
    let metadata = json!({
        "email_masked": masquer_email(&email),
        "role_code": role_code,
        "expires_at": expires_at,
    });
    let apres_invitation = json!({
        "status": "pending",
        "role_code": role_code,
        "expires_at": expires_at,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        tenant.as_uuid(),
        Some(acteur),
        &context,
    );
    let audit = crate::journal_audit::ecrire_evenement(
        &mut tx,
        &contexte_audit,
        crate::journal_audit::EntreeAudit {
            action: crate::audit_matrice::ACTION_INVITATION_CREATED,
            ressource_type: "tenant_invitation",
            ressource_id: Some(invitation_id),
            avant: None,
            apres: Some(&apres_invitation),
            metadata: &metadata,
        },
    )
    .await;
    if let Err(err) = audit {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    // US-03-05 : remise du lien d'activation par e-mail après le commit
    // (aucun appel externe dans une transaction ouverte, architecture § 4.3).
    // Un échec d'envoi n'annule pas l'invitation : elle reste en attente et
    // l'administration peut la remplacer par une nouvelle invitation.
    let message =
        construire_message_invitation(&email, &session.tenant_name, &jeton, expires_in_hours);
    let invitation_email_sent = match state.mailer.envoyer(&message) {
        Ok(()) => true,
        Err(err) => {
            tracing::warn!(
                request_id = %context.request_id,
                error = %err,
                "iam_invitation_email_send_failed"
            );
            false
        }
    };

    let corps = json!({
        "invitation": {
            "id": invitation_id,
            "tenant_id": tenant,
            "email": email,
            "role_code": role_code,
            "expires_at": expires_at,
            "status": "pending",
        },
        "invitation_email_sent": invitation_email_sent,
    });
    (StatusCode::CREATED, Json(avec_jeton_de_test(corps, &jeton))).into_response()
}

async fn auditer_adresse_prouvee(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    metadata: &Value,
) -> Result<(), String> {
    let appartenances = crate::auth::charger_appartenances(state, user_id)
        .await
        .map_err(|err| err.to_string())?;
    crate::email_verification::auditer_dans_tenants_actifs(
        state,
        context,
        user_id,
        &appartenances,
        crate::audit_matrice::ACTION_EMAIL_VERIFIED,
        metadata,
    )
    .await
}

/// Le jeton d'une invitation ne part que par e-mail. Seuls les tests, qui n'ont
/// pas de boîte à relever, le reçoivent aussi dans la réponse.
#[cfg(any(test, feature = "banc-essai"))]
pub(crate) fn avec_jeton_de_test(mut corps: Value, jeton: &str) -> Value {
    corps["invitation_token"] = json!(jeton);
    corps
}

#[cfg(not(any(test, feature = "banc-essai")))]
pub(crate) fn avec_jeton_de_test(corps: Value, _: &str) -> Value {
    corps
}

/// Construit le message e-mail d'invitation (lien `/activation?token=…`).
/// Le jeton n'apparaît que dans le lien envoyé au destinataire, jamais dans
/// les journaux ni dans l'audit.
pub fn construire_message_invitation(
    destinataire: &str,
    tenant_nom: &str,
    jeton: &str,
    expires_in_hours: i64,
) -> MessageEmail {
    let lien = format!(
        "{}/activation?token={jeton}",
        crate::email_verification::url_web_publique()
    );
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: format!("Invitation à rejoindre {tenant_nom}"),
        corps_texte: format!(
            "Bonjour,\n\n\
             {tenant_nom} vous invite à créer votre compte sur la plateforme.\n\
             Pour activer votre invitation, ouvrez ce lien :\n{lien}\n\n\
             Ce lien est valable {expires_in_hours} heures et ne peut être utilisé qu'une seule fois.\n\
             Si vous ne vous attendiez pas à cette invitation, ignorez ce message.\n"
        ),
    }
}

/// `POST /api/v1/invitations/accept` — active une invitation et l'appartenance.
pub async fn accepter_invitation(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Response {
    let mut details = Vec::new();
    let jeton = match texte_obligatoire(&payload, "token") {
        Some(valeur) if !valeur.trim().is_empty() => Some(valeur),
        _ => {
            details.push("token : Le jeton d'invitation est obligatoire.".to_string());
            None
        }
    };
    let mot_de_passe = match texte_obligatoire(&payload, "password") {
        Some(valeur) if !valeur.is_empty() => Some(valeur),
        _ => {
            details.push("password : Le mot de passe est obligatoire.".to_string());
            None
        }
    };
    if !details.is_empty() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les données d'activation sont invalides.",
            details,
        );
    }
    let (Some(jeton), Some(mot_de_passe)) = (jeton, mot_de_passe) else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les données d'activation sont invalides.",
            vec![],
        );
    };

    let Some(tenant) = token_tenant(&jeton) else {
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "INVITATION_INVALID",
            MESSAGE_INVITATION_INVALIDE,
            vec![],
        );
    };
    let jeton_hache = hash_token(jeton.trim());

    let mut tx = match state.tenant_db.begin(tenant, None).await {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };

    let invitation: Result<Option<InvitationVerrouillee>, sqlx::Error> = sqlx::query_as(
        "SELECT id, email, role_code, invited_by, status, (expires_at <= now()),
                is_initial_admin
         FROM tenant_invitations
         WHERE token_hash = $1
         FOR UPDATE",
    )
    .bind(&jeton_hache)
    .fetch_optional(&mut *tx)
    .await;
    let (invitation_id, email, role_code, invited_by, statut, expiree, administrateur_initial) =
        match invitation {
            Ok(Some(ligne)) => ligne,
            Ok(None) => {
                let _ = tx.rollback().await;
                return reponse_erreur(
                    &context,
                    StatusCode::NOT_FOUND,
                    "INVITATION_INVALID",
                    MESSAGE_INVITATION_INVALIDE,
                    vec![],
                );
            }
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        };
    if statut != "pending" {
        let _ = tx.rollback().await;
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "INVITATION_INVALID",
            MESSAGE_INVITATION_INVALIDE,
            vec![],
        );
    }
    if expiree {
        // Transition de domaine : l'invitation en retard passe à `expired`.
        let _ = sqlx::query(
            "UPDATE tenant_invitations
             SET status = 'expired', updated_at = now(), version = version + 1
             WHERE id = $1",
        )
        .bind(invitation_id)
        .execute(&mut *tx)
        .await;
        let _ = tx.commit().await;
        return reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "INVITATION_INVALID",
            MESSAGE_INVITATION_INVALIDE,
            vec![],
        );
    }

    if let Err(violations) = validate_password(&mot_de_passe) {
        let _ = tx.rollback().await;
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "PASSWORD_POLICY_VIOLATION",
            "Le mot de passe ne respecte pas la politique de sécurité.",
            violations.iter().map(ToString::to_string).collect(),
        );
    }
    let mot_de_passe_hache = match hash_password(&mot_de_passe) {
        Ok(hache) => hache,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Un tenant en configuration accepte l'activation de son administrateur
    // initial (US-05-01) ; un tenant suspendu, archivé ou en attente refuse
    // toute nouvelle activation.
    let etat_tenant: Result<Option<String>, sqlx::Error> =
        sqlx::query_scalar("SELECT iam_etat_tenant($1)")
            .bind(tenant.as_uuid())
            .fetch_one(&mut *tx)
            .await;
    let etablissement_ouvert = match etat_tenant {
        Ok(Some(etat)) if etat == "active" || etat == "configuration" => etat == "active",
        Ok(_) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::FORBIDDEN,
                "TENANT_INACTIVE",
                "Cet établissement n'est pas actif.",
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Compte global : création (nouvel e-mail), activation (statut `invited`)
    // ou réutilisation d'un compte actif existant — un utilisateur global peut
    // cumuler plusieurs appartenances.
    let utilisateur_existant: Result<Option<(Uuid, String)>, sqlx::Error> =
        sqlx::query_as("SELECT user_id, statut FROM iam_trouver_utilisateur($1)")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await;
    let (user_id, account_created) = match utilisateur_existant {
        Ok(Some((user_id, statut))) if statut == "active" => (user_id, false),
        Ok(Some((user_id, statut))) if statut == "invited" => {
            let active: Result<bool, sqlx::Error> =
                sqlx::query_scalar("SELECT iam_activer_utilisateur($1, $2)")
                    .bind(user_id)
                    .bind(&mot_de_passe_hache)
                    .fetch_one(&mut *tx)
                    .await;
            match active {
                Ok(true) => (user_id, true),
                Ok(false) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &"activation d'un compte invité refusée");
                }
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        }
        Ok(Some(_)) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::FORBIDDEN,
                "ACCOUNT_DISABLED",
                "Ce compte est désactivé. Contactez votre administrateur.",
                vec![],
            );
        }
        Ok(None) => {
            let nouvel_id = Uuid::now_v7();
            if let Err(err) = sqlx::query("SAVEPOINT compte").execute(&mut *tx).await {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
            let creation = sqlx::query("SELECT iam_creer_utilisateur($1, $2, $3)")
                .bind(nouvel_id)
                .bind(&email)
                .bind(&mot_de_passe_hache)
                .execute(&mut *tx)
                .await;
            match creation {
                Ok(_) => (nouvel_id, true),
                Err(err) if est_violation_unique(&err) => {
                    // Course entre deux invitations du même e-mail : le compte
                    // vient d'être créé par l'autre transaction. Sans ce retour,
                    // la base refuserait toute autre requête de celle-ci.
                    let retour = sqlx::query("ROLLBACK TO SAVEPOINT compte")
                        .execute(&mut *tx)
                        .await;
                    if let Err(err) = retour {
                        let _ = tx.rollback().await;
                        return erreur_interne(&context, &err);
                    }
                    let relu: Result<Option<(Uuid, String)>, sqlx::Error> =
                        sqlx::query_as("SELECT user_id, statut FROM iam_trouver_utilisateur($1)")
                            .bind(&email)
                            .fetch_optional(&mut *tx)
                            .await;
                    match relu {
                        Ok(Some((user_id, statut))) if statut == "active" => (user_id, false),
                        _ => {
                            let _ = tx.rollback().await;
                            return erreur_interne(&context, &err);
                        }
                    }
                }
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Le lien n'est parti qu'à cette adresse : la voici prouvée. À la première
    // preuve, le compte repart sur le mot de passe choisi ici ; un compte déjà
    // vérifié ne change en rien.
    let preuve: Result<Option<(bool, i32, bool)>, sqlx::Error> = sqlx::query_as(
        "SELECT premiere_preuve, sessions_fermees, second_facteur_retire
         FROM iam_prouver_adresse_par_invitation($1, $2)",
    )
    .bind(&jeton_hache)
    .bind(&mot_de_passe_hache)
    .fetch_optional(&mut *tx)
    .await;
    let (premiere_preuve, sessions_fermees, second_facteur_retire) = match preuve {
        Ok(Some(preuve)) => preuve,
        Ok(None) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &"adresse d'une invitation valable non prouvée");
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // Appartenance : un utilisateur ne peut pas avoir deux appartenances
    // actives identiques (contrainte unique (tenant_id, user_id) + contrôle).
    let appartenance: Result<Option<(Uuid, String, bool)>, sqlx::Error> = sqlx::query_as(
        "SELECT m.id, m.status,
                m.updated_at > (SELECT i.created_at FROM tenant_invitations i
                                WHERE i.tenant_id = m.tenant_id AND i.id = $3)
         FROM tenant_memberships m
         WHERE m.tenant_id = $1 AND m.user_id = $2
         FOR UPDATE",
    )
    .bind(tenant.as_uuid())
    .bind(user_id)
    .bind(invitation_id)
    .fetch_optional(&mut *tx)
    .await;
    let mut roles_retires: Vec<String> = Vec::new();
    let membership_id = match appartenance {
        Ok(Some((_, statut_, _))) if statut_ == "active" => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::CONFLICT,
                "MEMBERSHIP_ALREADY_ACTIVE",
                "Vous êtes déjà membre actif de cet établissement.",
                vec![],
            );
        }
        // L'accès a été retiré après cette invitation : la garder de côté ne
        // permet pas de se le rendre. Il en faut une nouvelle.
        Ok(Some((_, _, true))) => {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::NOT_FOUND,
                "INVITATION_INVALID",
                MESSAGE_INVITATION_INVALIDE,
                vec![],
            );
        }
        Ok(Some((id, _, _))) => {
            // L'accès rendu est celui que l'invitation annonce : ses droits ont
            // été contrôlés, pas ceux que la personne avait avant son départ.
            let retrait: Result<Vec<String>, sqlx::Error> = sqlx::query_scalar(
                "DELETE FROM membership_role_assignments
                 WHERE tenant_id = $1 AND membership_id = $2
                 RETURNING coalesce(role_code, custom_role_id::text)",
            )
            .bind(tenant.as_uuid())
            .bind(id)
            .fetch_all(&mut *tx)
            .await;
            roles_retires = match retrait {
                Ok(roles) => roles,
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            };
            let maj: Result<Uuid, sqlx::Error> = sqlx::query_scalar(
                "UPDATE tenant_memberships
                 SET status = 'active',
                     is_owner = $2,
                     joined_at = COALESCE(joined_at, now()),
                     updated_at = now(),
                     version = version + 1
                 WHERE id = $1
                 RETURNING id",
            )
            .bind(id)
            .bind(administrateur_initial)
            .fetch_one(&mut *tx)
            .await;
            match maj {
                Ok(id) => id,
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        }
        Ok(None) => {
            let id = Uuid::now_v7();
            let insertion = sqlx::query(
                "INSERT INTO tenant_memberships
                     (id, tenant_id, user_id, status, is_owner, invited_by, joined_at)
                 VALUES ($1, $2, $3, 'active', $5, $4, now())",
            )
            .bind(id)
            .bind(tenant.as_uuid())
            .bind(user_id)
            .bind(invited_by)
            .bind(administrateur_initial)
            .execute(&mut *tx)
            .await;
            if let Err(err) = insertion {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
            id
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };

    // US-03-06 : attribution du rôle prévu par l'invitation, en portée
    // Établissement (aucune ligne de `membership_role_scopes`), avec pour
    // auteur l'inviteur — repli sur le nouvel utilisateur si l'invitation
    // n'en porte pas. Si le rôle n'est plus résolvable ou applicable à
    // l'acceptation (rôle personnalisé supprimé ou désactivé, secondaire
    // désactivé), l'activation reste valide et aucune attribution n'est
    // créée.
    let role = match resoudre_role_par_code(&mut tx, &role_code).await {
        Ok(role) => role,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let mut role_assignment_id: Option<Uuid> = None;
    if let Some(role) = role {
        let applicable = if role.secondaire_only() {
            match tenant_a_secondaire(&mut tx, tenant.as_uuid()).await {
                Ok(a_secondaire) => a_secondaire,
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        } else {
            true
        };
        if role.est_actif() && applicable {
            let assignment_id = Uuid::now_v7();
            let (role_kind, role_code_col, custom_role_id_col) = match &role {
                RoleResolu::Systeme { code, .. } => ("system", Some(code.as_str()), None),
                RoleResolu::Personnalise { id, .. } => ("custom", None, Some(*id)),
            };
            let auteur_attribution = invited_by.unwrap_or(user_id);
            let insertion = sqlx::query(
                "INSERT INTO membership_role_assignments
                     (id, tenant_id, membership_id, role_kind, role_code, custom_role_id, assigned_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(assignment_id)
            .bind(tenant.as_uuid())
            .bind(membership_id)
            .bind(role_kind)
            .bind(role_code_col)
            .bind(custom_role_id_col)
            .bind(auteur_attribution)
            .execute(&mut *tx)
            .await;
            match insertion {
                Ok(_) => role_assignment_id = Some(assignment_id),
                Err(err) => {
                    let _ = tx.rollback().await;
                    return erreur_interne(&context, &err);
                }
            }
        }
    }

    let acceptation = sqlx::query(
        "UPDATE tenant_invitations
         SET status = 'accepted', accepted_at = now(), accepted_by = $1,
             updated_at = now(), version = version + 1
         WHERE id = $2",
    )
    .bind(user_id)
    .bind(invitation_id)
    .execute(&mut *tx)
    .await;
    if let Err(err) = acceptation {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    let metadata = json!({
        "user_id": user_id,
        "membership_id": membership_id,
        "role_code": role_code,
        "account_created": account_created,
        "password_set": premiere_preuve,
        "sessions_revoked": sessions_fermees,
        "mfa_removed": second_facteur_retire,
        "role_assigned": role_assignment_id.is_some(),
        "role_assignment_id": role_assignment_id,
        "roles_removed": roles_retires,
        "is_initial_admin": administrateur_initial,
    });
    let avant_invitation = json!({ "status": "pending" });
    let apres_invitation = json!({
        "status": "accepted",
        "role_code": role_code,
        "user_id": user_id,
        "membership_id": membership_id,
        "account_created": account_created,
        "role_assigned": role_assignment_id.is_some(),
        "is_initial_admin": administrateur_initial,
    });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        tenant.as_uuid(),
        Some(user_id),
        &context,
    );
    let audit = crate::journal_audit::ecrire_evenement(
        &mut tx,
        &contexte_audit,
        crate::journal_audit::EntreeAudit {
            action: crate::audit_matrice::ACTION_INVITATION_ACCEPTED,
            ressource_type: "tenant_invitation",
            ressource_id: Some(invitation_id),
            avant: Some(&avant_invitation),
            apres: Some(&apres_invitation),
            metadata: &metadata,
        },
    )
    .await;
    if let Err(err) = audit {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }

    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    // Un compte est commun à toutes ses écoles : chacune en garde la trace. Un
    // échec du journal n'annule pas une activation déjà enregistrée.
    if premiere_preuve {
        let metadata = json!({
            "user_id": user_id,
            "email_masked": masquer_email(&email),
            "method": "invitation",
            "sessions_revoked": sessions_fermees,
            "mfa_removed": second_facteur_retire,
        });
        if let Err(err) = auditer_adresse_prouvee(&state, &context, user_id, &metadata).await {
            tracing::error!(
                request_id = %context.request_id,
                error = %err,
                "iam_invitation_email_verified_audit_failed"
            );
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "user_id": user_id,
            "tenant_id": tenant,
            "membership_id": membership_id,
            "role_code": role_code,
            "role_assigned": role_assignment_id.is_some(),
            "account_created": account_created,
            // Faux : le compte existait déjà et garde son mot de passe.
            "password_set": premiere_preuve,
            // Faux : la plateforme n'a pas encore ouvert l'établissement, et la
            // connexion y serait refusée.
            "tenant_active": etablissement_ouvert,
        })),
    )
        .into_response()
}
