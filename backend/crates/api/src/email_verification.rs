//! Endpoints de vérification d'adresse e-mail (US-02-03, FR-AUTH-005,
//! UX-AUTH-06).
//!
//! - `POST /api/v1/auth/verify-email` : consomme un jeton à usage unique
//!   (haché SHA-256 en base, expirant au bout de 24 heures), marque
//!   `users.email_verified_at` et audite `iam.email_verified` dans chaque
//!   établissement actif de l'utilisateur.
//! - `POST /api/v1/auth/resend-verification` : réémet un jeton pour un compte
//!   actif non vérifié et renvoie l'e-mail de vérification. La réponse est
//!   toujours identique (202, message générique) que l'adresse corresponde ou
//!   non à un compte : aucune énumération de comptes.
//!
//! L'e-mail de vérification est aussi émis à l'activation d'une invitation
//! (voir `iam::accepter_invitation` → `emettre_verification_email`) lorsque le
//! compte n'est pas encore vérifié. Aucune écriture dans une transaction
//! ouverte : l'émission et l'envoi ont lieu après le commit (architecture
//! § 4.3) ; un échec d'envoi est journalisé et n'annule pas l'activation.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use iam::{
    EMAIL_VERIFICATION_EXPIRATION_HOURS, generate_email_verification_token, hash_token,
    normalize_email,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::{AppartenanceActive, auditer_evenement, charger_appartenances};
use crate::iam::{erreur_interne, masquer_email, reponse_erreur, texte_obligatoire};
use crate::mail::MessageEmail;
use crate::observability::RequestContext;
use crate::state::AppState;

const URL_WEB_PAR_DEFAUT: &str = "http://localhost:3000";
const MESSAGE_JETON_INVALIDE: &str = "Ce lien de vérification est invalide ou a déjà été utilisé.";
const MESSAGE_JETON_EXPIRE: &str =
    "Ce lien de vérification a expiré. Demandez un nouvel e-mail de vérification.";
const MESSAGE_RENVOI_GENERIQUE: &str =
    "Si un compte non vérifié correspond à cette adresse, un e-mail de vérification a été envoyé.";

/// Base publique du frontend utilisée dans les liens envoyés par e-mail
/// (`WEB_PUBLIC_URL`, ex. `https://app.exemple.rdc` ; défaut développement).
pub(crate) fn url_web_publique() -> String {
    std::env::var("WEB_PUBLIC_URL")
        .ok()
        .map(|valeur| valeur.trim().to_string())
        .filter(|valeur| !valeur.is_empty())
        .unwrap_or_else(|| URL_WEB_PAR_DEFAUT.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// Construit le message e-mail de vérification (lien `/verifier-email`).
pub(crate) fn construire_message_verification(destinataire: &str, jeton: &str) -> MessageEmail {
    let lien = format!("{}/verifier-email?token={jeton}", url_web_publique());
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: "Vérifiez votre adresse e-mail".to_string(),
        corps_texte: format!(
            "Bonjour,\n\n\
             Pour vérifier votre adresse e-mail, ouvrez ce lien :\n{lien}\n\n\
             Ce lien est valable {EMAIL_VERIFICATION_EXPIRATION_HOURS} heures et ne peut \
             être utilisé qu'une seule fois.\n\
             Si vous n'êtes pas à l'origine de cette demande, ignorez ce message.\n"
        ),
    }
}

/// Audite un événement de compte global (vérification d'e-mail,
/// réinitialisation de mot de passe) dans chaque établissement actif de
/// l'utilisateur (même règle que `iam.login_succeeded` : les tenants inactifs
/// ne sont pas audités). Sans établissement actif, journal structuré sans PII.
pub(crate) async fn auditer_dans_tenants_actifs(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    memberships: &[AppartenanceActive],
    action: &'static str,
    metadata: &Value,
) -> Result<(), String> {
    let actives: Vec<&AppartenanceActive> = memberships
        .iter()
        .filter(|(_, _, _, statut_tenant)| statut_tenant == "active")
        .collect();
    if actives.is_empty() {
        tracing::warn!(
            request_id = %context.request_id,
            action,
            user_id = %user_id,
            "iam_audit_sans_tenant"
        );
        return Ok(());
    }
    let metadata_json = serde_json::to_string(metadata).map_err(|err| err.to_string())?;
    for (_, tenant_id, _, _) in actives {
        auditer_evenement(state, context, user_id, *tenant_id, action, &metadata_json).await?;
    }
    Ok(())
}

/// Émet un jeton de vérification (si l'utilisateur est actif et non vérifié),
/// envoie l'e-mail et audite `iam.email_verification_sent` dans les
/// établissements actifs. Retourne `true` si le message a été remis au
/// transport. À appeler hors transaction ouverte.
pub(crate) async fn emettre_verification_email(
    state: &AppState,
    context: &RequestContext,
    user_id: Uuid,
    email: &str,
    raison: &'static str,
) -> Result<bool, String> {
    let (jeton, jeton_hache) = generate_email_verification_token();
    let prepare: bool = sqlx::query_scalar("SELECT iam_preparer_verification_email($1, $2, $3)")
        .bind(user_id)
        .bind(&jeton_hache)
        .bind(EMAIL_VERIFICATION_EXPIRATION_HOURS as i32)
        .fetch_one(state.pool())
        .await
        .map_err(|err| err.to_string())?;
    if !prepare {
        return Ok(false);
    }

    let message = construire_message_verification(email, &jeton);
    if let Err(err) = state.mailer.envoyer(&message) {
        tracing::warn!(
            request_id = %context.request_id,
            raison,
            error = %err,
            "iam_email_verification_send_failed"
        );
        return Ok(false);
    }

    let memberships = charger_appartenances(state, user_id)
        .await
        .map_err(|err| err.to_string())?;
    let metadata = json!({
        "user_id": user_id,
        "email_masked": masquer_email(email),
        "reason": raison,
    });
    if let Err(err) = auditer_dans_tenants_actifs(
        state,
        context,
        user_id,
        &memberships,
        crate::audit_matrice::ACTION_EMAIL_VERIFICATION_SENT,
        &metadata,
    )
    .await
    {
        // L'e-mail est déjà remis au transport : l'échec d'audit est
        // journalisé sans faire échouer la réponse (activation déjà commitée
        // ou renvoi générique).
        tracing::error!(
            request_id = %context.request_id,
            error = %err,
            "iam_email_verification_audit_failed"
        );
    }
    Ok(true)
}

/// `POST /api/v1/auth/verify-email` — vérifie l'adresse e-mail au moyen du
/// jeton reçu par e-mail (usage unique, haché, expirant).
pub async fn verifier(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Response {
    let jeton = match texte_obligatoire(&payload, "token") {
        Some(valeur) if !valeur.trim().is_empty() => valeur.trim().to_string(),
        _ => {
            return reponse_erreur(
                &context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                "Le jeton de vérification est obligatoire.",
                vec!["token : Le jeton de vérification est obligatoire.".to_string()],
            );
        }
    };
    let jeton_hache = hash_token(&jeton);

    let resultat: Result<(String, Option<Uuid>, Option<String>), sqlx::Error> = sqlx::query_as(
        "SELECT statut, user_id, email
         FROM iam_consommer_verification_email($1)",
    )
    .bind(&jeton_hache)
    .fetch_one(state.pool())
    .await;
    let (statut, user_id, email) = match resultat {
        Ok(ligne) => ligne,
        Err(err) => return erreur_interne(&context, &err),
    };

    match statut.as_str() {
        "verifie" => {
            let (Some(user_id), Some(email)) = (user_id, email) else {
                return erreur_interne(&context, &"réponse de vérification incomplète");
            };
            let memberships = match charger_appartenances(&state, user_id).await {
                Ok(memberships) => memberships,
                Err(err) => return erreur_interne(&context, &err),
            };
            let metadata = json!({
                "user_id": user_id,
                "email_masked": masquer_email(&email),
                "method": "token",
            });
            if let Err(err) = auditer_dans_tenants_actifs(
                &state,
                &context,
                user_id,
                &memberships,
                crate::audit_matrice::ACTION_EMAIL_VERIFIED,
                &metadata,
            )
            .await
            {
                return erreur_interne(&context, &err);
            }
            (StatusCode::OK, Json(json!({ "verified": true }))).into_response()
        }
        "expire" => reponse_erreur(
            &context,
            StatusCode::GONE,
            "EMAIL_VERIFICATION_TOKEN_EXPIRED",
            MESSAGE_JETON_EXPIRE,
            vec![],
        ),
        _ => reponse_erreur(
            &context,
            StatusCode::NOT_FOUND,
            "EMAIL_VERIFICATION_TOKEN_INVALID",
            MESSAGE_JETON_INVALIDE,
            vec![],
        ),
    }
}

/// `POST /api/v1/auth/resend-verification` — renvoie l'e-mail de vérification
/// à une adresse non vérifiée. Réponse toujours identique (202) : aucune
/// énumération de comptes.
pub async fn renvoyer(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    Json(payload): Json<Value>,
) -> Response {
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
    let (user_id, statut) = match utilisateur {
        Ok(Some((user_id, statut))) => (user_id, statut),
        Ok(None) => {
            tracing::info!(
                request_id = %context.request_id,
                "iam_email_verification_renvoi_sans_compte"
            );
            return (
                StatusCode::ACCEPTED,
                Json(json!({ "message": MESSAGE_RENVOI_GENERIQUE })),
            )
                .into_response();
        }
        Err(err) => return erreur_interne(&context, &err),
    };
    if statut != "active" {
        tracing::info!(
            request_id = %context.request_id,
            "iam_email_verification_renvoi_sans_compte"
        );
        return (
            StatusCode::ACCEPTED,
            Json(json!({ "message": MESSAGE_RENVOI_GENERIQUE })),
        )
            .into_response();
    }

    if let Err(err) = emettre_verification_email(&state, &context, user_id, &email, "resend").await
    {
        return erreur_interne(&context, &err);
    }

    (
        StatusCode::ACCEPTED,
        Json(json!({ "message": MESSAGE_RENVOI_GENERIQUE })),
    )
        .into_response()
}
