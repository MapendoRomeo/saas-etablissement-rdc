//! Comptes de la plateforme (FR-SAAS-011) : qui est super-administrateur ou
//! super-comptable. Donner ou retirer un rôle demande une identité confirmée et un
//! motif ; la personne concernée est prévenue par e-mail. Personne n'agit sur soi, et
//! le dernier super-administrateur ne se retire pas.
//!
//! Le tout premier accès reste l'affaire de l'exploitation (`compte-plateforme`) : au
//! premier jour, personne ne pourrait donner ce rôle à personne.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use iam::{
    PASSWORD_RESET_EXPIRATION_MINUTES, ROLES_SAAS, generate_password_reset_token, hash_password,
    normalize_email,
};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::email_verification::url_web_publique;
use socle::iam::masquer_email;
use socle::mail::{MessageEmail, expedier};
use socle::mfa::valider_jeton_step_up;
use socle::{Acteur, AppState, Corps, ErreurApi, Pagination, Resultat};
use uuid::Uuid;

use crate::abonnements::paginer;
use crate::acces::OperationPlateforme;
use crate::saisie::Anomalies;

const PERMISSION: &[&str] = &["saas.admin.manage"];

/// Personnes qui ont un rôle de plateforme, par adresse.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_lister_comptes($1, $2, $3)")
                .bind(acteur.user_id())
                .bind(pagination.limite())
                .bind(pagination.decalage()),
        )
        .await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

fn nom_du_role(role: &str) -> &'static str {
    match role {
        "SUPER_ADMIN" => "super-administrateur",
        _ => "super-comptable",
    }
}

#[derive(Debug, Deserialize)]
pub struct Octroi {
    /// Compte existant ou nouvelle adresse.
    email: String,
    /// `SUPER_ADMIN` ou `SUPER_COMPTABLE`.
    role: String,
    reason: String,
}

pub async fn donner(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Octroi>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    let adresse = normalize_email(&saisie.email)
        .map_err(|erreur| anomalies.ajouter("email", &erreur.to_string()))
        .unwrap_or_default();
    let role = saisie.role.as_str();
    anomalies.exiger(ROLES_SAAS.contains(&role), "role", "rôle inconnu.");
    let motif = anomalies.texte("reason", &saisie.reason, 5, 500);
    anomalies.verifier()?;
    valider_jeton_step_up(&etat, &acteur.contexte, &entetes, &acteur.session)?;

    // Un mot de passe que personne ne connaît, en attendant celui de la personne.
    let introuvable = format!("{}{}", Uuid::new_v4(), Uuid::new_v4());
    let empreinte = hash_password(&introuvable).map_err(|erreur| ErreurApi::interne(&erreur))?;
    let mut compte = op
        .appeler(
            sqlx::query_scalar("SELECT saas_donner_role($1, $2, $3, $4)")
                .bind(acteur.user_id())
                .bind(&adresse)
                .bind(role)
                .bind(empreinte),
        )
        .await?;
    let cible: Option<Uuid> = compte["user_id"].as_str().and_then(|id| id.parse().ok());
    let nouveau = compte["created"] == true;
    if let Some(champs) = compte.as_object_mut() {
        champs.remove("created");
    }
    tracer(
        &mut op,
        "iam.platform_access_granted",
        cible,
        &adresse,
        role,
        &motif,
    )
    .await?;
    let jeton = if nouveau {
        let (jeton, hache) = generate_password_reset_token();
        let prepare: bool =
            sqlx::query_scalar("SELECT iam_preparer_reinitialisation_mot_de_passe($1, $2, $3)")
                .bind(cible)
                .bind(hache)
                .bind(PASSWORD_RESET_EXPIRATION_MINUTES as i32)
                .fetch_one(op.connexion())
                .await?;
        prepare.then_some(jeton)
    } else {
        None
    };
    op.valider().await?;
    let envoye = prevenir(
        &etat,
        &acteur,
        message_octroi(&adresse, role, nouveau, jeton),
    )
    .await;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "account": compte, "email_sent": envoye })),
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
pub struct Retrait {
    role: String,
    reason: String,
}

pub async fn retirer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(user_id): Path<Uuid>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Retrait>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    let role = saisie.role.as_str();
    anomalies.exiger(ROLES_SAAS.contains(&role), "role", "rôle inconnu.");
    let motif = anomalies.texte("reason", &saisie.reason, 5, 500);
    anomalies.verifier()?;
    valider_jeton_step_up(&etat, &acteur.contexte, &entetes, &acteur.session)?;
    let compte = op
        .appeler(
            sqlx::query_scalar("SELECT saas_retirer_role($1, $2, $3)")
                .bind(acteur.user_id())
                .bind(user_id)
                .bind(role),
        )
        .await?;
    let adresse = compte["email"].as_str().unwrap_or_default().to_string();
    tracer(
        &mut op,
        "iam.platform_access_revoked",
        Some(user_id),
        &adresse,
        role,
        &motif,
    )
    .await?;
    op.valider().await?;
    let reste = compte["roles"]
        .as_array()
        .is_some_and(|roles| !roles.is_empty());
    let envoye = prevenir(&etat, &acteur, message_retrait(&adresse, role, reste)).await;
    Ok(Json(json!({ "account": compte, "email_sent": envoye })).into_response())
}

async fn tracer(
    op: &mut OperationPlateforme<'_>,
    action: &str,
    cible: Option<Uuid>,
    adresse: &str,
    role: &str,
    motif: &str,
) -> Result<(), ErreurApi> {
    let apres: Value = json!({
        "user_id": cible,
        "email_masked": masquer_email(adresse),
        "role_code": role,
        "reason": motif,
    });
    op.auditer(action, "user", cible, None, Some(&apres)).await
}

/// Le changement est déjà enregistré : un envoi manqué ne l'annule pas, la réponse le dit.
async fn prevenir(etat: &AppState, acteur: &Acteur, message: MessageEmail) -> bool {
    match expedier(&etat.mailer, message).await {
        Ok(()) => true,
        Err(erreur) => {
            tracing::warn!(
                request_id = %acteur.contexte.request_id,
                error = %erreur,
                "compte_plateforme_email_non_envoye"
            );
            false
        }
    }
}

fn message_octroi(
    destinataire: &str,
    role: &str,
    nouveau: bool,
    jeton: Option<String>,
) -> MessageEmail {
    let site = url_web_publique();
    let suite = match jeton {
        Some(jeton) => format!(
            "Choisissez votre mot de passe en ouvrant ce lien :\n\
             {site}/reinitialiser-mot-de-passe?token={jeton}\n\n\
             Il est valable {PASSWORD_RESET_EXPIRATION_MINUTES} minutes et ne sert qu'une fois. \
             Ensuite, choisissez « Mot de passe oublié » sur l'écran de connexion :\n\
             {site}/connexion"
        ),
        None if nouveau => format!(
            "Pour choisir votre mot de passe, choisissez « Mot de passe oublié » sur l'écran de \
             connexion :\n{site}/connexion"
        ),
        None => format!(
            "Vos sessions ouvertes sont fermées. Reconnectez-vous avec votre mot de passe \
             habituel :\n{site}/connexion"
        ),
    };
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: "Votre accès à l'administration de la plateforme".to_string(),
        corps_texte: format!(
            "Bonjour,\n\n\
             Vous êtes maintenant {} de la plateforme.\n\n\
             {suite}\n\n\
             Un second facteur vous sera demandé à la connexion.\n\
             Si vous ne vous attendiez pas à ce message, n'ouvrez aucun lien et répondez à la \
             personne qui administre la plateforme.\n",
            nom_du_role(role)
        ),
    }
}

fn message_retrait(destinataire: &str, role: &str, reste: bool) -> MessageEmail {
    let suite = if reste {
        "Vos autres accès ne changent pas."
    } else {
        "Vos sessions sont fermées. Si votre compte sert aussi dans une école, il y reste valable."
    };
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: "Votre accès à l'administration de la plateforme est retiré".to_string(),
        corps_texte: format!(
            "Bonjour,\n\n\
             Vous n'êtes plus {} de la plateforme. {suite}\n",
            nom_du_role(role)
        ),
    }
}
