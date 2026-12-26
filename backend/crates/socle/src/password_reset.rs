//! Mot de passe oublié (US-02-07, FR-AUTH-004, UX-AUTH-05, architecture § 7.2) et
//! mot de passe changé depuis une session (FR-AUTH-005).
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
//! - `POST /api/v1/auth/change-password` : la personne donne son mot de passe actuel
//!   et le nouveau, plus un code si elle a un second facteur. Mêmes règles et mêmes
//!   limites d'essais que la connexion ; seules ses autres sessions se ferment. Audit
//!   `iam.password_changed`.
//!
//! Un administrateur envoie le même lien à un membre par
//! [`crate::utilisateurs::envoyer_reinitialisation`].
//!
//! Aucune écriture dans une transaction ouverte côté API : l'émission, la
//! consommation et le changement sont portés par les fonctions `SECURITY DEFINER` des
//! migrations 0010, 0054 et 0063 ; un échec d'envoi ou d'audit après émission est
//! journalisé et ne révèle rien au client.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{
    PASSWORD_RESET_EXPIRATION_MINUTES, generate_password_reset_token, hash_password, hash_token,
    login_throttle_key, normalize_email, validate_password,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::types::Json as JsonSql;
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use crate::alertes_compte::{Alerte, alerter, consigner};
use crate::auth::{authentifier, charger_appartenances, reponse_trop_de_tentatives};
use crate::email_verification::{auditer_dans_tenants_actifs, url_web_publique};
use crate::iam::{erreur_interne, masquer_email, reponse_erreur, texte_obligatoire};
use crate::mail::{DELAI_REPONSE, ENVOIS, MessageEmail, expedier};
use crate::mfa::{Verification, charger_etat_mfa, exiger_code};
use crate::observability::RequestContext;
use crate::requete::{Acteur, Corps, ErreurApi, Resultat};
use crate::session::{SessionFermee, auditer_sessions_fermees};
use crate::state::AppState;

const MESSAGE_JETON_INVALIDE: &str =
    "Ce lien de réinitialisation est invalide ou a déjà été utilisé.";
const MESSAGE_JETON_EXPIRE: &str =
    "Ce lien de réinitialisation a expiré. Demandez un nouveau lien.";
const MESSAGE_DEMANDE_GENERIQUE: &str =
    "Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé.";
const RAISON_REVOCATION_REINITIALISATION: &str = "password_reset";
const RAISON_REVOCATION_CHANGEMENT: &str = "password_changed";

/// Construit le message e-mail de réinitialisation (lien
/// `/reinitialiser-mot-de-passe`). `ecole` : l'établissement dont un administrateur
/// envoie ce lien ; absent quand la personne l'a demandé elle-même.
pub fn construire_message_reinitialisation(
    destinataire: &str,
    jeton: &str,
    ecole: Option<&str>,
) -> MessageEmail {
    let lien = format!(
        "{}/reinitialiser-mot-de-passe?token={jeton}",
        url_web_publique()
    );
    let envoi = ecole.map_or_else(String::new, |nom| {
        format!("Un administrateur de votre établissement ({nom}) vous envoie ce message.\n")
    });
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: "Réinitialisez votre mot de passe".to_string(),
        corps_texte: format!(
            "Bonjour,\n\n\
             {envoi}Pour réinitialiser votre mot de passe, ouvrez ce lien :\n{lien}\n\n\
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

    let message = construire_message_reinitialisation(email, &jeton, None);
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

/// Refuse un mot de passe qui ne suit pas les règles, les mêmes partout.
fn exiger_regles(context: &RequestContext, mot_de_passe: &str) -> Result<(), Response> {
    validate_password(mot_de_passe).map_err(|violations| {
        reponse_erreur(
            context,
            StatusCode::UNPROCESSABLE_ENTITY,
            "PASSWORD_POLICY_VIOLATION",
            "Le mot de passe ne respecte pas la politique de sécurité.",
            violations.iter().map(ToString::to_string).collect(),
        )
    })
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

    if let Err(reponse) = exiger_regles(&context, &mot_de_passe) {
        return reponse;
    }
    let mot_de_passe_hache = match hash_password(&mot_de_passe) {
        Ok(hache) => hache,
        Err(err) => return erreur_interne(&context, &err),
    };
    let jeton_hache = hash_token(&jeton);

    type LigneReinitialisation = (
        String,
        Option<Uuid>,
        Option<String>,
        JsonSql<Vec<SessionFermee>>,
    );
    let resultat: Result<LigneReinitialisation, sqlx::Error> = sqlx::query_as(
        "SELECT statut, user_id, email, sessions_revoquees
         FROM iam_consommer_reinitialisation_mot_de_passe($1, $2)",
    )
    .bind(&jeton_hache)
    .bind(&mot_de_passe_hache)
    .fetch_one(state.pool())
    .await;
    let (statut, user_id, email, JsonSql(sessions)) = match resultat {
        Ok(ligne) => ligne,
        Err(err) => return erreur_interne(&context, &err),
    };

    match statut.as_str() {
        "reinitialise" => {
            let (Some(user_id), Some(email)) = (user_id, email) else {
                return erreur_interne(&context, &"réponse de réinitialisation incomplète");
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

            auditer_sessions_fermees(
                &state,
                &context,
                user_id,
                &sessions,
                RAISON_REVOCATION_REINITIALISATION,
            )
            .await;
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

#[derive(Debug, Deserialize)]
pub struct Changement {
    current_password: String,
    new_password: String,
}

/// `422` et non `401` : la session n'est pas en cause, et un client la croirait finie.
fn mot_de_passe_actuel_refuse() -> ErreurApi {
    ErreurApi::regle(
        "CURRENT_PASSWORD_INVALID",
        "Votre mot de passe actuel est incorrect.",
    )
}

/// `POST /api/v1/auth/change-password` — change son mot de passe depuis sa session. Le
/// mot de passe actuel se vérifie comme à la connexion : mêmes limites d'essais, même
/// trace d'un échec. Les autres sessions du compte se ferment, celle-ci continue.
pub async fn changer(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Changement>,
) -> Resultat {
    let (session, contexte) = (&acteur.session, &acteur.contexte);
    exiger_regles(contexte, &saisie.new_password)?;
    if saisie.new_password == saisie.current_password {
        return Err(ErreurApi::regle(
            "PASSWORD_UNCHANGED",
            "Choisissez un mot de passe différent de l'actuel.",
        ));
    }
    let second_facteur = charger_etat_mfa(&etat, contexte, session.user_id).await?;
    if second_facteur.is_some_and(|mfa| mfa.mfa_active) {
        exiger_code(&etat, contexte, &entetes, session)?;
    }
    let Some(_verification) = Verification::commencer(session.user_id) else {
        return Err(reponse_trop_de_tentatives(contexte, 1).into());
    };
    let (_, empreinte) =
        match authentifier(&etat, contexte, &session.email, &saisie.current_password).await {
            Ok(compte) => compte,
            Err(refus) if refus.status() == StatusCode::UNAUTHORIZED => {
                return Err(mot_de_passe_actuel_refuse());
            }
            Err(refus) => return Err(refus.into()),
        };
    // Comme une connexion réussie : le nouveau mot de passe n'hérite pas des essais
    // manqués avant lui.
    sqlx::query("SELECT iam_reinitialiser_throttle_connexion($1)")
        .bind(login_throttle_key(&session.email))
        .execute(etat.pool())
        .await?;

    let hache = hash_password(&saisie.new_password).map_err(|err| ErreurApi::interne(&err))?;
    let fermees: Option<JsonSql<Vec<SessionFermee>>> =
        sqlx::query_scalar("SELECT iam_changer_mot_de_passe($1, $2, $3, $4)")
            .bind(session.user_id)
            .bind(session.session_id)
            .bind(&empreinte)
            .bind(&hache)
            .fetch_one(etat.pool())
            .await?;
    // Un autre changement est passé entre-temps : celui qu'on a donné n'est plus l'actuel.
    let JsonSql(fermees) = fermees.ok_or_else(mot_de_passe_actuel_refuse)?;

    let metadata = json!({
        "user_id": session.user_id,
        "email_masked": masquer_email(&session.email),
        "sessions_revoked": fermees.len(),
    });
    consigner(
        &etat,
        contexte,
        session.user_id,
        crate::audit_matrice::ACTION_PASSWORD_CHANGED,
        &metadata,
        &Alerte::MotDePasse,
    )
    .await;
    auditer_sessions_fermees(
        &etat,
        contexte,
        session.user_id,
        &fermees,
        RAISON_REVOCATION_CHANGEMENT,
    )
    .await;
    Ok(Json(json!({ "changed": true, "sessions_revoked": fermees.len() })).into_response())
}
