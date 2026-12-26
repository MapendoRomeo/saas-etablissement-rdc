//! Liens signés vers les PDF (US-12-06, US-14-06, US-21-06, US-21-08).
//!
//! Un lien ouvre un seul document, pour la session qui l'a demandé, pendant cinq
//! minutes. Il n'accorde aucun droit : à l'usage, la demande est rejouée sur la
//! route directe avec un accès interne à cette session. Abonnement, session,
//! droit, périmètre et journal d'audit sont donc ceux de l'instant, et leurs
//! contrôles ne s'écrivent qu'une fois.

use axum::body::Body;
use axum::extract::{Extension, Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::{Json, Router};
use chrono::DateTime;
use iam::{
    AccessClaims, DOWNLOAD_LINK_TTL_SECONDS, DownloadClaims, sign_access_token,
    sign_download_token, verify_access_token, verify_download_token,
};
use serde::Deserialize;
use serde_json::json;
use tower::ServiceExt;
use uuid::Uuid;

use crate::observability::RequestContext;
use crate::requete::{Corps, ErreurApi, Resultat};
use crate::session::{maintenant_unix, valider_bearer};
use crate::state::AppState;

/// Documents qu'un lien peut ouvrir, et aucun autre : `<famille>/<uuid>/pdf`.
const FAMILLES: [&str; 10] = [
    "/api/v1/report-cards",
    "/api/v1/payroll/payslips",
    "/api/v1/finance/receipts",
    "/api/v1/finance/invoices",
    "/api/v1/finance/credit-notes",
    "/api/v1/finance/refunds",
    // Factures et reçus de l'abonnement, vus de l'école puis de la plateforme.
    "/api/v1/subscriptions/invoices",
    "/api/v1/subscriptions/receipts",
    "/api/v1/platform/invoices",
    "/api/v1/platform/receipts",
];

/// L'accès interne est présenté aussitôt signé, et n'est jamais rendu au client.
const DUREE_ACCES_INTERNE: i64 = 60;

/// Routes des modules, telles que [`crate::composer`] les sert.
#[derive(Clone)]
pub struct Documents(pub Router);

#[derive(Deserialize)]
pub struct Demande {
    path: String,
}

fn chemin_admis(chemin: &str) -> bool {
    let Some((famille, id)) = chemin
        .strip_suffix("/pdf")
        .and_then(|debut| debut.rsplit_once('/'))
    else {
        return false;
    };
    // `parse_str` accepte d'autres écritures : seule celle de l'API fait 36 signes.
    FAMILLES.contains(&famille) && id.len() == 36 && Uuid::parse_str(id).is_ok()
}

/// Même réponse dans tous les cas : elle ne dit pas ce qui a manqué.
fn lien_perime() -> ErreurApi {
    ErreurApi::nouvelle(
        StatusCode::UNAUTHORIZED,
        "DOWNLOAD_LINK_EXPIRED",
        "Ce lien de téléchargement n'est plus valable. Rouvrez le document pour en obtenir un \
         nouveau.",
    )
}

/// Jeton d'accès de l'en-tête : le lien reprend sa session et la version de celle-ci.
fn acces_presente(secret: &[u8], entetes: &HeaderMap, maintenant: i64) -> Option<AccessClaims> {
    let entete = entetes.get(header::AUTHORIZATION)?.to_str().ok()?;
    verify_access_token(secret, entete.strip_prefix("Bearer ")?.trim(), maintenant).ok()
}

/// `POST /api/v1/downloads` : lien vers un document, sans vérifier qu'il existe ni
/// que la personne y a droit. La réponse le dira à l'ouverture.
pub async fn creer(
    State(etat): State<AppState>,
    Extension(contexte): Extension<RequestContext>,
    entetes: HeaderMap,
    Corps(demande): Corps<Demande>,
) -> Resultat {
    let maintenant = maintenant_unix();
    valider_bearer(&etat, &contexte, &entetes).await?;
    if !chemin_admis(&demande.path) {
        return Err(ErreurApi::validation(vec![
            "path : aucun lien ne peut ouvrir ce chemin.".into(),
        ]));
    }
    let secret = etat.auth.secret();
    let acces = acces_presente(secret, &entetes, maintenant)
        .ok_or_else(|| ErreurApi::interne(&"jeton d'accès validé puis illisible"))?;
    let exp = maintenant + DOWNLOAD_LINK_TTL_SECONDS;
    let jeton = sign_download_token(
        secret,
        &DownloadClaims {
            sub: acces.sub,
            sid: acces.sid,
            tenant_id: acces.tenant_id,
            ver: acces.ver,
            path: demande.path,
            iat: maintenant,
            exp,
        },
    );
    let corps = json!({
        "url": format!("/api/v1/downloads/{jeton}"),
        "expires_at": DateTime::from_timestamp(exp, 0),
    });
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// `GET /api/v1/downloads/{token}` : le document, ou le refus de sa route directe.
pub async fn telecharger(
    State(etat): State<AppState>,
    Extension(contexte): Extension<RequestContext>,
    Extension(Documents(documents)): Extension<Documents>,
    Path(jeton): Path<String>,
) -> Resultat {
    let maintenant = maintenant_unix();
    let secret = etat.auth.secret();
    let lien = verify_download_token(secret, &jeton, maintenant).map_err(|_| lien_perime())?;
    let acces = sign_access_token(
        secret,
        &AccessClaims {
            sub: lien.sub,
            sid: lien.sid,
            tenant_id: lien.tenant_id,
            ver: lien.ver,
            jti: Uuid::now_v7(),
            iat: maintenant,
            exp: maintenant + DUREE_ACCES_INTERNE,
        },
    );
    let mut requete = Request::get(lien.path)
        .header(header::AUTHORIZATION, format!("Bearer {acces}"))
        .body(Body::empty())
        .map_err(|err| ErreurApi::interne(&err))?;
    requete.extensions_mut().insert(contexte);
    let Ok(reponse) = documents.oneshot(requete).await;
    // La route directe refuse ainsi une session fermée depuis l'émission du lien.
    if reponse.status() == StatusCode::UNAUTHORIZED {
        return Err(lien_perime());
    }
    Ok(reponse)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0192f0c1-1c1d-7cc0-9a3e-0f3b9f0f4a11";

    #[test]
    fn chaque_famille_de_pdf_est_admise() {
        for famille in FAMILLES {
            assert!(chemin_admis(&format!("{famille}/{ID}/pdf")), "{famille}");
        }
        // Un téléphone peut écrire l'identifiant en capitales.
        let capitales = ID.to_uppercase();
        assert!(chemin_admis(&format!(
            "/api/v1/report-cards/{capitales}/pdf"
        )));
    }

    #[test]
    fn aucun_autre_chemin_n_est_admis() {
        for chemin in [
            String::new(),
            "/pdf".into(),
            "/api/v1/report-cards/pdf".into(),
            format!("/api/v1/report-cards/{ID}"),
            format!("/api/v1/report-cards/{ID}/pdf/"),
            format!("/api/v1/report-cards/{ID}/pdf?copie=1"),
            format!("/api/v1/report-cards/{ID}/pdf?x=/{ID}/pdf"),
            format!("/api/v1/report-cards/{ID}/pdf#/pdf"),
            format!("/api/v1/report-cards/{ID}/appraisal/pdf"),
            format!("/api/v1/report-cards//{ID}/pdf"),
            format!("/api/v1/report-cards/../report-cards/{ID}/pdf"),
            "/api/v1/report-cards/toutes/pdf".into(),
            format!("/api/v1/report-cards/{}/pdf", ID.replace('-', "")),
            format!("/api/v1/report-cards/{{{ID}}}/pdf"),
            format!("api/v1/report-cards/{ID}/pdf"),
            format!("https://pirate.example/api/v1/report-cards/{ID}/pdf"),
            format!("/api/v1/finance/payments/{ID}/pdf"),
            format!("/api/v1/documents/{ID}/pdf"),
            format!("/api/v1/downloads/{ID}/pdf"),
            format!("/api/v1/auth/sessions/{ID}/pdf"),
        ] {
            assert!(!chemin_admis(&chemin), "{chemin}");
        }
    }
}
