//! Vérifier un bulletin imprimé (UX-RCP-03), sans compte.
//!
//! `GET /api/v1/report-card-verifications/{code}` : le code tient dans le code QR d'un
//! bulletin publié. Tiré au sort ([`Uuid::new_v4`]), il ne se devine pas ; un code inconnu
//! et un code mal écrit reçoivent la même réponse. Celle-ci ne dit que ce qu'il faut pour
//! comparer le papier à l'original : l'élève n'y figure que par ses initiales.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use kernel::TenantId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::observability::RequestContext;
use socle::{AppState, ErreurApi, Resultat};
use tenant_db::rate_limit::DecisionDebit;
use uuid::Uuid;

use crate::calcul::arrondir;
use crate::instantane::{Instantane, empreinte};
use crate::pdf::intitule;

/// Une école qui inscrit une classe entière vérifie des dizaines de bulletins d'affilée.
const PAR_ADRESSE_IP: u32 = 120;
const FENETRE_SECONDES: u32 = 3_600;

pub async fn verifier(
    State(etat): State<AppState>,
    Extension(contexte): Extension<RequestContext>,
    Path(code): Path<String>,
) -> Resultat {
    admettre(&etat, &contexte).await?;
    let trouve = match Uuid::try_parse(code.trim()) {
        Ok(code) => chercher(&etat, code).await?,
        Err(_) => None,
    };
    let mut reponse = trouve.map_or_else(
        || {
            ErreurApi::nouvelle(
                StatusCode::NOT_FOUND,
                "REPORT_CARD_UNKNOWN",
                "Aucun bulletin publié ne porte ce code.",
            )
            .into_response()
        },
        |bulletin| Json(bulletin).into_response(),
    );
    proteger(&mut reponse);
    Ok(reponse)
}

/// Ni cache, ni moteur de recherche : la réponse vaut pour cet instant et ce visiteur.
fn proteger(reponse: &mut Response) {
    let entetes = reponse.headers_mut();
    entetes.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    entetes.insert(
        HeaderName::from_static("x-robots-tag"),
        HeaderValue::from_static("noindex, nofollow"),
    );
}

/// Relit le bulletin sous l'isolation de son école et contrôle son empreinte : un contenu
/// altéré n'est jamais dit authentique.
async fn chercher(etat: &AppState, code: Uuid) -> Result<Option<Value>, ErreurApi> {
    let cible: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT * FROM bulletin_a_verifier($1)")
        .bind(code)
        .fetch_optional(etat.pool())
        .await?;
    let Some((tenant, id)) = cible else {
        return Ok(None);
    };
    let mut tx = etat
        .tenant_db
        .begin(TenantId::from_uuid(tenant), None)
        .await?;
    let ligne: Option<(String, Value, String)> = sqlx::query_as(
        "SELECT status, snapshot, checksum FROM report_cards WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    let Some((statut, contenu, attendue)) = ligne else {
        return Ok(None);
    };
    if empreinte(&contenu) != attendue {
        tracing::error!(report_card = %id, "empreinte_bulletin_invalide");
        return Ok(None);
    }
    let bulletin: Instantane =
        serde_json::from_value(contenu).map_err(|err| ErreurApi::interne(&err))?;
    Ok(Some(json!({
        "status": if statut == "published" { "authentic" } else { "amended" },
        "school": bulletin.school.name,
        "year": bulletin.year.name,
        "period": intitule(&bulletin),
        "class": bulletin.class.display_name,
        "number": bulletin.number,
        "issued_on": bulletin.issued_on,
        "percentage": arrondir(bulletin.result.percentage, 1),
        "student_initials": initiales(&bulletin.student.display_name),
    })))
}

/// « KABILA Ilunga Grâce » → « K. I. G. »
fn initiales(nom: &str) -> String {
    nom.split_whitespace()
        .filter_map(|mot| mot.chars().find(|lettre| lettre.is_alphabetic()))
        .map(|lettre| format!("{}.", lettre.to_uppercase()))
        .collect::<Vec<_>>()
        .join(" ")
}

async fn admettre(etat: &AppState, contexte: &RequestContext) -> Result<(), ErreurApi> {
    let ip = contexte.ip.as_deref().unwrap_or("inconnue");
    // L'adresse du visiteur n'est gardée que hachée.
    let empreinte_ip = hex::encode(Sha256::digest(ip));
    let cle = format!("rl:ip:{empreinte_ip}:verifier-bulletin");
    let decision = etat
        .garde_fous
        .limiteur
        .verifier(&cle, PAR_ADRESSE_IP, FENETRE_SECONDES)
        .await;
    match decision {
        Ok(DecisionDebit::Autorise { .. }) => Ok(()),
        Ok(DecisionDebit::Refuse {
            retry_after_secondes,
        }) => {
            let mut refus = ErreurApi::nouvelle(
                StatusCode::TOO_MANY_REQUESTS,
                "TOO_MANY_REQUESTS",
                "Trop de vérifications sont parties de cette connexion. Réessayez dans une heure.",
            )
            .into_response();
            refus.headers_mut().insert(
                header::RETRY_AFTER,
                HeaderValue::from(retry_after_secondes.max(1)),
            );
            proteger(&mut refus);
            Err(refus.into())
        }
        // Redis n'est pas autoritaire (ADR-005) : le code ne se devine pas sans lui.
        Err(erreur) => {
            tracing::warn!(
                request_id = %contexte.request_id,
                error = %erreur,
                "verification_bulletin_limite_indisponible"
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_nom_se_reduit_a_ses_initiales() {
        assert_eq!(initiales("KABILA Ilunga Grâce"), "K. I. G.");
        assert_eq!(initiales("Émile  O'Mbuyi"), "É. O.");
        assert_eq!(initiales(""), "");
    }
}
