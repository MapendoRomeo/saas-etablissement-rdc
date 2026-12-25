//! Endpoints de réinitialisation de mot de passe oublié (US-02-07,
//! FR-AUTH-004, UX-AUTH-05, architecture § 7.2).
//!
//! - `POST /api/v1/auth/request-password-reset` : émet un jeton à usage unique
//!   (haché SHA-256 en base, expirant au bout de 60 minutes) pour un compte
//!   actif et envoie l'e-mail de réinitialisation. La réponse est toujours
//!   identique (202, message générique) et rendue dans le même délai, que
//!   l'adresse corresponde ou non à un compte ; le message part après elle. Dans
//!   les deux minutes, une nouvelle demande n'envoie rien et laisse valable le
//!   lien déjà parti.
//! - `POST /api/v1/auth/reset-password` : consomme le jeton de façon atomique,
//!   applique la politique de mot de passe (Argon2id), révoque toutes les
//!   sessions actives du compte (raison « password_reset », toutes
//!   appartenances), lève l'attente due aux essais manqués et audite
//!   `iam.password_reset_completed` ainsi que `iam.session_revoked` dans les
//!   établissements concernés.
//!
//! Aucune écriture dans une transaction ouverte côté API : l'émission et la
//! consommation sont portées par les fonctions `SECURITY DEFINER` des migrations
//! 0010 et 0054 ; un échec d'envoi ou d'audit après émission est journalisé et ne
//! révèle rien au client.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use iam::{
    PASSWORD_RESET_EXPIRATION_MINUTES, generate_password_reset_token, hash_password, hash_token,
    login_throttle_key, normalize_email, validate_password,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use crate::alertes_compte::{Alerte, alerter};
use crate::auth::{auditer_evenement, charger_appartenances};
use crate::email_verification::{auditer_dans_tenants_actifs, url_web_publique};
use crate::iam::{erreur_interne, masquer_email, reponse_erreur, texte_obligatoire};
use crate::mail::{DELAI_REPONSE, ENVOIS, MessageEmail, expedier};
use crate::observability::RequestContext;
use crate::state::AppState;

const MESSAGE_JETON_INVALIDE: &str =
    "Ce lien de réinitialisation est invalide ou a déjà été utilisé.";
const MESSAGE_JETON_EXPIRE: &str =
    "Ce lien de réinitialisation a expiré. Demandez un nouveau lien.";
const MESSAGE_DEMANDE_GENERIQUE: &str =
    "Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé.";
const RAISON_REVOCATION_REINITIALISATION: &str = "password_reset";

/// Session révoquée renvoyée par `iam_consommer_reinitialisation_mot_de_passe`
/// (agrégée en JSON par la fonction SQL) pour l'audit par tenant.
#[derive(Deserialize)]
struct SessionRevoquee {
    session_id: Uuid,
    tenant_id: Uuid,
    membership_id: Uuid,
}

/// Construit le message e-mail de réinitialisation (lien
/// `/reinitialiser-mot-de-passe`).
pub fn construire_message_reinitialisation(destinataire: &str, jeton: &str) -> MessageEmail {
    let lien = format!(
        "{}/reinitialiser-mot-de-passe?token={jeton}",
        url_web_publique()
    );
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: "Réinitialisez votre mot de passe".to_string(),
        corps_texte: format!(
            "Bonjour,\n\n\
             Pour réinitialiser votre mot de passe, ouvrez ce lien :\n{lien}\n\n\
             Ce lien est valable {PASSWORD_RESET_EXPIRATION_MINUTES} minutes et ne peut \
             être utilisé qu'une seule fois.\n\
             Si vous n'êtes pas à l'origine de cette demande, ignorez ce message : \
             votre mot de passe reste inchangé.\n"
        ),
    }
}

/// Émet un jeton de réinitialisation pour un compte actif, envoie l'e-mail et
/// audite `iam.password_reset_requested` dans les établissements actifs. Ne fait
/// rien si un lien vient de partir. À appeler hors transaction ouverte.
async fn emettre_reinitialisation(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    email: &str,
) -> Result<(), String> {
    let (jeton, jeton_hache) = generate_password_reset_token();
    let prepare: bool =
        sqlx::query_scalar("SELECT iam_preparer_reinitialisation_mot_de_passe($1, $2, $3)")
            .bind(user_id)
            .bind(&jeton_hache)
            .bind(PASSWORD_RESET_EXPIRATION_MINUTES as i32)
            .fetch_one(state.pool())
            .await
            .map_err(|err| err.to_string())?;
    if !prepare {
        return Ok(());
    }

    let message = construire_message_reinitialisation(email, &jeton);
    if let Err(err) = expedier(&state.mailer, message).await {
        tracing::warn!(
            request_id = %context.request_id,
            error = %err,
            "iam_password_reset_send_failed"
        );
        return Ok(());
    }

    let memberships = charger_appartenances(state, user_id)
        .await
        .map_err(|err| err.to_string())?;
    let metadata = json!({
        "user_id": user_id,
        "email_masked": masquer_email(email),
        "reason": "forgot_password",
    });
    if let Err(err) = auditer_dans_tenants_actifs(
        state,
        context,
        user_id,
        &memberships,
        crate::audit_matrice::ACTION_PASSWORD_RESET_REQUESTED,
        &metadata,
    )
    .await
    {
        // L'e-mail est déjà remis au transport : l'échec d'audit est
        // journalisé sans faire échouer la réponse générique.
        tracing::error!(
            request_id = %context.request_id,
            error = %err,
            "iam_password_reset_audit_failed"
        );
    }
    Ok(())
}

/// Réponse générique 202 de la demande de réinitialisation (identique que
/// l'adresse corresponde à un compte actif, inconnu, désactivé ou sans e-mail
/// émis).
fn reponse_demande_generique() -> Response {
    (
        StatusCode::ACCEPTED,
        Json(json!({ "message": MESSAGE_DEMANDE_GENERIQUE })),
    )
        .into_response()
}

/// `POST /api/v1/auth/request-password-reset` — demande d'envoi d'un lien de
/// réinitialisation. Même réponse (202), dans le même délai, pour toute adresse ;
/// le message part après elle.
pub async fn demander_reinitialisation(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Response {
    let debut = Instant::now();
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
    if !details.is_empty() {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "L'adresse e-mail est invalide.",
            details,
        );
    }
    let Some(email) = email else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "L'adresse e-mail est invalide.",
            vec![],
        );
    };

    let utilisateur: Result<Option<(Uuid, String)>, sqlx::Error> =
        sqlx::query_as("SELECT user_id, statut FROM iam_trouver_utilisateur($1)")
            .bind(&email)
            .fetch_optional(state.pool())
            .await;
    match utilisateur {
        Ok(Some((user_id, statut))) if statut == "active" => {
            let request_id = context.request_id.clone();
            let confie = ENVOIS.confier(async move {
                if let Err(err) = emettre_reinitialisation(&state, &context, user_id, &email).await
                {
                    tracing::error!(
                        request_id = %context.request_id,
                        error = %err,
                        "iam_password_reset_emission_failed"
                    );
                }
            });
            if !confie {
                tracing::error!(%request_id, "iam_password_reset_envois_satures");
            }
        }
        Ok(_) => tracing::info!(
            request_id = %context.request_id,
            "iam_password_reset_demande_sans_compte"
        ),
        Err(err) => return erreur_interne(&context, &err),
    }

    sleep_until(debut + DELAI_REPONSE).await;
    reponse_demande_generique()
}

/// `POST /api/v1/auth/reset-password` — réinitialise le mot de passe au moyen
/// du jeton reçu par e-mail (usage unique, haché, expirant en 60 minutes).
pub async fn reinitialiser(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Response {
    let mut details = Vec::new();
    let jeton = match texte_obligatoire(&payload, "token") {
        Some(valeur) if !valeur.trim().is_empty() => Some(valeur.trim().to_string()),
        _ => {
            details.push("token : Le jeton de réinitialisation est obligatoire.".to_string());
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
            "Les données de réinitialisation sont invalides.",
            details,
        );
    }
    let (Some(jeton), Some(mot_de_passe)) = (jeton, mot_de_passe) else {
        return reponse_erreur(
            &context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
            "Les données de réinitialisation sont invalides.",
            vec![],
        );
    };

    if let Err(violations) = validate_password(&mot_de_passe) {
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
        Err(err) => return erreur_interne(&context, &err),
    };
    let jeton_hache = hash_token(&jeton);

    type LigneReinitialisation = (String, Option<Uuid>, Option<String>, Option<String>);
    let resultat: Result<LigneReinitialisation, sqlx::Error> = sqlx::query_as(
        "SELECT statut, user_id, email, sessions_revoquees::text
         FROM iam_consommer_reinitialisation_mot_de_passe($1, $2)",
    )
    .bind(&jeton_hache)
    .bind(&mot_de_passe_hache)
    .fetch_one(state.pool())
    .await;
    let (statut, user_id, email, sessions_json) = match resultat {
        Ok(ligne) => ligne,
        Err(err) => return erreur_interne(&context, &err),
    };

    match statut.as_str() {
        "reinitialise" => {
            let (Some(user_id), Some(email)) = (user_id, email) else {
                return erreur_interne(&context, &"réponse de réinitialisation incomplète");
            };
            let sessions: Vec<SessionRevoquee> = match sessions_json
                .as_deref()
                .map(serde_json::from_str::<Vec<SessionRevoquee>>)
            {
                Some(Ok(sessions)) => sessions,
                Some(Err(err)) => return erreur_interne(&context, &err),
                None => Vec::new(),
            };
            // Qui a oublié son mot de passe vient de l'essayer trop de fois : sans
            // cela, le nouveau serait refusé jusqu'à cinq minutes.
            if let Err(err) = sqlx::query("SELECT iam_reinitialiser_throttle_connexion($1)")
                .bind(login_throttle_key(&email))
                .execute(state.pool())
                .await
            {
                return erreur_interne(&context, &err);
            }
            let memberships = match charger_appartenances(&state, user_id).await {
                Ok(memberships) => memberships,
                Err(err) => return erreur_interne(&context, &err),
            };
            let metadata = json!({
                "user_id": user_id,
                "email_masked": masquer_email(&email),
                "method": "token",
                "sessions_revoked": sessions.len(),
            });
            if let Err(err) = auditer_dans_tenants_actifs(
                &state,
                &context,
                user_id,
                &memberships,
                crate::audit_matrice::ACTION_PASSWORD_RESET_COMPLETED,
                &metadata,
            )
            .await
            {
                // Le mot de passe est déjà changé et les sessions révoquées en
                // base ; l'échec d'audit est signalé (même règle que
                // `verifier` d'US-02-03).
                return erreur_interne(&context, &err);
            }

            for session in &sessions {
                tracing::info!(
                    request_id = %context.request_id,
                    user_id = %user_id,
                    session_id = %session.session_id,
                    "iam_session_revoked"
                );
                let metadata_session = json!({
                    "user_id": user_id,
                    "session_id": session.session_id,
                    "membership_id": session.membership_id,
                    "reason": RAISON_REVOCATION_REINITIALISATION,
                    "via": "password_reset",
                });
                let metadata_session_json =
                    serde_json::to_string(&metadata_session).unwrap_or_else(|_| "{}".to_string());
                if let Err(err) = auditer_evenement(
                    &state,
                    &context,
                    user_id,
                    session.tenant_id,
                    crate::audit_matrice::ACTION_SESSION_REVOKED,
                    &metadata_session_json,
                )
                .await
                {
                    // Les sessions sont déjà révoquées en base : l'échec
                    // d'audit est journalisé sans empêcher la réinitialisation.
                    tracing::error!(
                        request_id = %context.request_id,
                        error = %err,
                        "iam_session_revocation_audit_failed"
                    );
                }
            }
            alerter(&state, &context, user_id, &memberships, &Alerte::MotDePasse).await;

            (StatusCode::OK, Json(json!({ "reset": true }))).into_response()
        }
        "expire" => reponse_erreur(
            &context,
            StatusCode::GONE,
            "PASSWORD_RESET_TOKEN_EXPIRED",
            MESSAGE_JETON_EXPIRE,
            vec![],
        ),
        _ => reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "PASSWORD_RESET_TOKEN_INVALID",
            MESSAGE_JETON_INVALIDE,
            vec![],
        ),
    }
}
