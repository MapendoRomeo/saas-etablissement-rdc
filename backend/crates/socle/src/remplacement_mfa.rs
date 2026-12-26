//! Second facteur perdu (US-02-08) : codes de secours renouvelés depuis une session,
//! et remplacement autorisé par le support de la plateforme quand il ne reste ni
//! téléphone ni code.
//!
//! - `POST /api/v1/auth/mfa/recovery-codes` : dix codes neufs, contre un code.
//! - `POST /api/v1/platform/accounts/mfa-replacement` (`saas.support.access`) :
//!   envoie un lien à l'adresse du compte. La plateforme ne retire rien et ne reçoit
//!   rien ; chaque école du compte lit cette autorisation dans son journal.
//! - `POST /api/v1/auth/mfa/replacement` : ouvre ce lien avec le mot de passe du
//!   compte, sous les limites d'essais d'une connexion, et rend le ticket qui mène à
//!   `mfa/enroll` puis `mfa/confirm`.
//!
//! Le lien vaut une heure et un seul remplacement. Seul son hachage est en base
//! (`mfa_replacements`, migration 0063) ; une nouvelle demande, un changement de mot
//! de passe ou une désactivation l'annule.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use iam::{generate_password_reset_token, hash_token, normalize_email};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::alertes_compte::{Alerte, consigner};
use crate::audit_matrice::{ACTION_MFA_RECOVERY_CODES_RENEWED, ACTION_MFA_REPLACEMENT_AUTHORIZED};
use crate::auth::{auditer_evenement, authentifier, charger_appartenances, corps_enrolement};
use crate::email_verification::url_web_publique;
use crate::iam::{masquer_email, reponse_erreur};
use crate::mail::{MessageEmail, expedier};
use crate::mfa::{exiger_code, nouveaux_codes_secours, valider_jeton_step_up};
use crate::observability::RequestContext;
use crate::plateforme::{TAILLE_MOTIF_MAX, TAILLE_MOTIF_MIN, exiger_permission_globale};
use crate::requete::{Acteur, Corps, ErreurApi, Resultat};
use crate::sortie::ecoles_fermees;
use crate::state::AppState;

/// Permission du support, celle de sa page et des accès qu'il demande aux écoles.
const PERMISSION_SUPPORT: &str = "saas.support.access";
const VALIDITE_LIEN_MINUTES: i32 = 60;

/// `POST /api/v1/auth/mfa/recovery-codes` — remplace les codes de secours du compte
/// par dix codes neufs, montrés une seule fois. Exige une identité confirmée par un
/// code : le mot de passe seul ne suffit pas.
pub async fn renouveler_codes(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
) -> Resultat {
    let (session, contexte) = (&acteur.session, &acteur.contexte);
    exiger_code(&etat, contexte, &entetes, session)?;
    let (codes, hashes) = nouveaux_codes_secours(contexte)?;
    let renouveles: bool = sqlx::query_scalar("SELECT iam_renouveler_codes_secours($1, $2)")
        .bind(session.user_id)
        .bind(&hashes)
        .fetch_one(etat.pool())
        .await?;
    if !renouveles {
        return Err(ErreurApi::conflit(
            "MFA_NOT_ENABLED",
            "Aucun second facteur n'est actif sur ce compte.",
        ));
    }

    // Les codes ne se montrent qu'une fois : rien, ensuite, ne doit les faire perdre.
    let metadata = json!({
        "user_id": session.user_id,
        "email_masked": masquer_email(&session.email),
        "recovery_codes_generated": codes.len(),
    });
    consigner(
        &etat,
        contexte,
        session.user_id,
        ACTION_MFA_RECOVERY_CODES_RENEWED,
        &metadata,
        &Alerte::CodesSecoursRenouveles,
    )
    .await;
    Ok(Json(json!({ "recovery_codes": codes })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Autorisation {
    /// Adresse exacte du compte bloqué.
    email: String,
    reason: String,
}

/// Construit le message qui porte le lien `/mfa/remplacement`.
fn message_remplacement(destinataire: &str, jeton: &str) -> MessageEmail {
    let lien = format!("{}/mfa/remplacement?token={jeton}", url_web_publique());
    MessageEmail {
        destinataire: destinataire.to_string(),
        sujet: "Remplacez votre second facteur".to_string(),
        corps_texte: format!(
            "Bonjour,\n\n\
             Vous avez signalé ne plus avoir ni votre téléphone ni vos codes de secours.\n\
             Pour activer un nouveau second facteur, ouvrez ce lien :\n{lien}\n\n\
             Votre mot de passe vous sera demandé. Ce lien est valable \
             {VALIDITE_LIEN_MINUTES} minutes et ne sert qu'une seule fois.\n\
             Si vous n'avez rien demandé, n'ouvrez pas ce lien, changez votre mot de passe \
             et prévenez votre établissement.\n"
        ),
    }
}

/// `POST /api/v1/platform/accounts/mfa-replacement` — autorise un compte bloqué à
/// remplacer son second facteur : un lien part à son adresse, et l'ancien second
/// facteur reste en service tant que la personne n'a pas activé le nouveau.
pub async fn autoriser(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Autorisation>,
) -> Resultat {
    let contexte = &acteur.contexte;
    exiger_permission_globale(
        &etat,
        contexte,
        acteur.user_id(),
        PERMISSION_SUPPORT,
        "Vous n'avez pas la permission de plateforme requise pour débloquer un compte.",
    )
    .await?;

    let mut details = Vec::new();
    let email = normalize_email(&saisie.email)
        .map_err(|erreur| details.push(format!("email : {erreur}")))
        .unwrap_or_default();
    let motif = saisie.reason.trim();
    if !(TAILLE_MOTIF_MIN..=TAILLE_MOTIF_MAX).contains(&motif.chars().count()) {
        details.push(format!(
            "reason : Le motif doit contenir entre {TAILLE_MOTIF_MIN} et {TAILLE_MOTIF_MAX} \
             caractères."
        ));
    }
    if !details.is_empty() {
        return Err(ErreurApi::validation(details));
    }
    valider_jeton_step_up(&etat, contexte, &entetes, &acteur.session)?;

    let (jeton, jeton_hache) = generate_password_reset_token();
    let (statut, compte, expire_le): (String, Option<Uuid>, Option<String>) = sqlx::query_as(
        "SELECT statut, user_id, expire_le FROM iam_autoriser_remplacement_mfa($1, $2, $3, $4)",
    )
    .bind(acteur.user_id())
    .bind(&email)
    .bind(&jeton_hache)
    .bind(VALIDITE_LIEN_MINUTES)
    .fetch_one(etat.pool())
    .await?;
    let compte = match (statut.as_str(), compte) {
        ("ok", Some(compte)) => compte,
        ("permission_refusee", _) => return Err(ErreurApi::interdit()),
        ("introuvable", _) => {
            return Err(ErreurApi::nouvelle(
                StatusCode::NOT_FOUND,
                "ACCOUNT_NOT_FOUND",
                "Aucun compte n'a cette adresse. Vérifiez-la avec la personne.",
            ));
        }
        ("soi_meme", _) => {
            return Err(ErreurApi::conflit(
                "OWN_ACCOUNT",
                "Vous ne pouvez pas débloquer votre propre compte. Demandez à un autre \
                 administrateur de la plateforme.",
            ));
        }
        ("sans_acces", _) => {
            return Err(ErreurApi::conflit(
                "ACCOUNT_WITHOUT_ACCESS",
                "Ce compte est désactivé, ou n'a plus accès à aucun établissement ouvert.",
            ));
        }
        ("sans_second_facteur", _) => {
            return Err(ErreurApi::conflit(
                "MFA_NOT_ENABLED",
                "Ce compte n'a pas de second facteur : la personne peut se connecter avec son \
                 mot de passe.",
            ));
        }
        (autre, _) => return Err(ErreurApi::interne(&format!("statut inattendu : {autre}"))),
    };

    // La trace d'abord : sans elle, le lien ne part pas et personne ne le connaît.
    let metadata = json!({
        "user_id": compte,
        "email_masked": masquer_email(&email),
        "reason": motif,
        "expires_at": expire_le,
        "via": "platform_support",
    });
    let mut ecoles: Vec<Uuid> = charger_appartenances(&etat, compte)
        .await?
        .into_iter()
        .filter(|(_, _, _, statut)| statut == "active")
        .map(|(_, tenant_id, _, _)| tenant_id)
        .collect();
    // Une école fermée la garde aussi, si le compte en est propriétaire : il y revient
    // reprendre les données.
    let fermees = ecoles_fermees(etat.pool(), compte).await?;
    ecoles.extend(fermees.iter().map(|ecole| ecole.tenant_id));
    for tenant_id in ecoles {
        auditer_evenement(
            &etat,
            contexte,
            acteur.user_id(),
            tenant_id,
            ACTION_MFA_REPLACEMENT_AUTHORIZED,
            &metadata.to_string(),
        )
        .await
        .map_err(|erreur| ErreurApi::interne(&erreur))?;
    }

    let envoye = match expedier(&etat.mailer, message_remplacement(&email, &jeton)).await {
        Ok(()) => true,
        Err(erreur) => {
            tracing::warn!(
                request_id = %contexte.request_id,
                error = %erreur,
                "iam_mfa_replacement_send_failed"
            );
            false
        }
    };
    Ok((
        StatusCode::CREATED,
        Json(json!({ "email_sent": envoye, "expires_at": expire_le })),
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
pub struct Ouverture {
    token: String,
    password: String,
}

/// `POST /api/v1/auth/mfa/replacement` — ouvre le lien reçu avec le mot de passe du
/// compte et rend le ticket qui permet d'activer un nouveau second facteur. Rien
/// n'est retiré ici : l'ancien sert jusqu'à la confirmation du nouveau.
pub async fn ouvrir(
    State(etat): State<AppState>,
    Extension(contexte): Extension<RequestContext>,
    Corps(saisie): Corps<Ouverture>,
) -> Response {
    let lien: Result<Option<(Uuid, String, bool)>, sqlx::Error> = sqlx::query_as(
        "SELECT remplacement_id, email, expire FROM iam_lire_lien_remplacement_mfa($1)",
    )
    .bind(hash_token(saisie.token.trim()))
    .fetch_optional(etat.pool())
    .await;
    let (remplacement, email) = match lien {
        Ok(Some((remplacement, email, false))) => (remplacement, email),
        Ok(Some(_)) => {
            return reponse_erreur(
                &contexte,
                StatusCode::GONE,
                "MFA_REPLACEMENT_LINK_EXPIRED",
                "Ce lien a expiré. Demandez-en un nouveau au support.",
                vec![],
            );
        }
        Ok(None) => {
            return reponse_erreur(
                &contexte,
                StatusCode::NOT_FOUND,
                "MFA_REPLACEMENT_LINK_INVALID",
                "Ce lien n'est plus valable ou a déjà servi.",
                vec![],
            );
        }
        Err(erreur) => return ErreurApi::from(erreur).into_response(),
    };
    match authentifier(&etat, &contexte, &email, &saisie.password).await {
        Ok((user_id, empreinte)) => {
            let corps = corps_enrolement(&etat, user_id, &email, empreinte, Some(remplacement));
            (StatusCode::OK, Json(corps)).into_response()
        }
        Err(reponse) => reponse,
    }
}
