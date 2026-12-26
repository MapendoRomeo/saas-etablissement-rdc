//! Téléphones inscrits aux notifications (US-16-03, US-21-07, US-22-07).
//!
//! Un téléphone est lié à la session qui l'inscrit : quand elle se ferme, son jeton
//! est effacé par la base (migration 0062). Le jeton n'est jamais rendu, journalisé
//! ni audité.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Resultat};
use uuid::Uuid;

use crate::push::{JetonTelephone, Plateforme};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Environnement {
    #[default]
    Production,
    /// Application installée depuis Xcode : Apple la sert à part.
    Sandbox,
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    platform: Plateforme,
    token: JetonTelephone,
    device_name: Option<String>,
    environment: Option<Environnement>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct TelephoneVu {
    id: Uuid,
    platform: String,
    device_name: Option<String>,
    registered_at: DateTime<Utc>,
}

/// Jeton et nom prêts à enregistrer, ou les défauts de la saisie.
fn valider(saisie: &Saisie) -> Result<(String, Option<String>), Vec<String>> {
    let mut erreurs = Vec::new();
    let mut jeton = saisie.token.lire().trim().to_string();
    if saisie.platform == Plateforme::Ios {
        // Le même jeton écrit en majuscules n'est pas un autre téléphone.
        jeton.make_ascii_lowercase();
    }
    if !saisie.platform.jeton_valide(&jeton) {
        erreurs.push("token : ce jeton n'a pas la forme attendue.".to_string());
    }
    if saisie.platform == Plateforme::Android && saisie.environment == Some(Environnement::Sandbox)
    {
        erreurs.push("environment : « sandbox » n'existe que pour iPhone.".to_string());
    }
    let nom = saisie.device_name.as_deref().map(str::trim).unwrap_or("");
    if nom.chars().count() > 100 || nom.chars().any(char::is_control) {
        erreurs.push("device_name : 100 caractères au plus, sur une ligne.".to_string());
    }
    if erreurs.is_empty() {
        Ok((jeton, (!nom.is_empty()).then(|| nom.to_string())))
    } else {
        Err(erreurs)
    }
}

/// Inscrit le téléphone de la session, ou met à jour son inscription. Un jeton déjà
/// connu ailleurs quitte l'autre compte ou l'autre école.
pub async fn inscrire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let (jeton, nom) = valider(&saisie).map_err(ErreurApi::validation)?;
    let empreinte: String = digest(&SHA256, jeton.as_bytes())
        .as_ref()
        .iter()
        .map(|octet| format!("{octet:02x}"))
        .collect();
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let session_id = acteur.session.session_id;
    let ouverte: bool = sqlx::query_scalar("SELECT telephone_preparer($1, $2)")
        .bind(session_id)
        .bind(&empreinte)
        .fetch_one(&mut *op)
        .await?;
    if !ouverte {
        return Err(ErreurApi::nouvelle(
            StatusCode::UNAUTHORIZED,
            "SESSION_INVALID",
            "Votre session n'est pas valide. Connectez-vous à nouveau.",
        ));
    }
    // Un nouveau jeton remplace celui que le téléphone avait dans cette session.
    sqlx::query(
        "UPDATE device_tokens SET token = NULL, disabled_at = now(), disabled_reason = 'replaced'
         WHERE tenant_id = $1 AND session_id = $2 AND token_hash <> $3 AND disabled_at IS NULL",
    )
    .bind(acteur.tenant_id())
    .bind(session_id)
    .bind(&empreinte)
    .execute(&mut *op)
    .await?;
    let deja_inscrit: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM device_tokens
                         WHERE tenant_id = $1 AND user_id = $2 AND token_hash = $3
                           AND disabled_at IS NULL)",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(&empreinte)
    .fetch_one(&mut *op)
    .await?;
    let telephone: TelephoneVu = sqlx::query_as(
        "INSERT INTO device_tokens
             (id, tenant_id, user_id, session_id, platform, environment, token, token_hash,
              device_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         ON CONFLICT (tenant_id, user_id, token_hash)
         DO UPDATE SET session_id = excluded.session_id, platform = excluded.platform,
                       environment = excluded.environment, token = excluded.token,
                       device_name = coalesce(excluded.device_name, device_tokens.device_name),
                       registered_at = now(), disabled_at = NULL, disabled_reason = NULL
         RETURNING id, platform, device_name, registered_at",
    )
    .bind(Uuid::now_v7())
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(session_id)
    .bind(saisie.platform.code())
    .bind(match saisie.environment.unwrap_or_default() {
        Environnement::Production => "production",
        Environnement::Sandbox => "sandbox",
    })
    .bind(&jeton)
    .bind(&empreinte)
    .bind(&nom)
    .fetch_one(&mut *op)
    .await?;
    if !deja_inscrit {
        op.auditer(
            "notification.device_registered",
            "device_token",
            Some(telephone.id),
            None,
            Some(&json!({ "platform": telephone.platform })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(telephone).into_response())
}

/// Retire un de ses téléphones ; le refaire est sans effet.
pub async fn retirer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let (plateforme, actif): (String, bool) = sqlx::query_as(
        "SELECT platform, disabled_at IS NULL FROM device_tokens
         WHERE tenant_id = $1 AND user_id = $2 AND id = $3 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Ce téléphone est introuvable."))?;
    if actif {
        sqlx::query(
            "UPDATE device_tokens
                SET token = NULL, disabled_at = now(), disabled_reason = 'removed'
              WHERE tenant_id = $1 AND id = $2",
        )
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await?;
        op.auditer(
            "notification.device_removed",
            "device_token",
            Some(id),
            Some(&json!({ "platform": plateforme })),
            None,
        )
        .await?;
    }
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie(corps: serde_json::Value) -> Saisie {
        serde_json::from_value(corps).expect("saisie")
    }

    #[test]
    fn un_jeton_mal_forme_est_refuse_sans_etre_cite() {
        let jeton = "../../3/device/abc";
        for corps in [
            json!({ "platform": "ios", "token": jeton }),
            json!({ "platform": "ios", "token": "zz".repeat(32) }),
            json!({ "platform": "ios", "token": "a".repeat(65) }),
            json!({ "platform": "android", "token": "court" }),
            json!({ "platform": "android", "token": format!("{} espace", "a".repeat(80)) }),
        ] {
            let erreurs = valider(&saisie(corps)).expect_err("refus");
            assert_eq!(erreurs.len(), 1);
            assert!(erreurs[0].starts_with("token : ") && !erreurs[0].contains(jeton));
        }
    }

    #[test]
    fn un_jeton_d_iphone_ne_depend_pas_de_la_casse() {
        let (jeton, nom) = valider(&saisie(json!({
            "platform": "ios", "token": "AB".repeat(32), "device_name": "  iPhone  ",
            "environment": "sandbox",
        })))
        .expect("valide");
        assert_eq!(jeton, "ab".repeat(32));
        assert_eq!(nom.as_deref(), Some("iPhone"));
    }

    #[test]
    fn l_environnement_d_essai_n_existe_que_pour_iphone() {
        let erreurs = valider(&saisie(json!({
            "platform": "android", "token": "a".repeat(100), "environment": "sandbox",
        })))
        .expect_err("refus");
        assert!(erreurs[0].starts_with("environment : "));
    }

    #[test]
    fn une_saisie_affichee_ne_montre_pas_le_jeton() {
        let saisie = saisie(json!({ "platform": "android", "token": "secret-d-appareil" }));
        assert!(!format!("{saisie:?}").contains("secret-d-appareil"));
    }
}
