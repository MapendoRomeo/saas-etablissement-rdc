//! École suspendue ou archivée : la connexion métier reste fermée, mais son propriétaire
//! peut encore demander la copie de ses données, et rien d'autre (FR-SAAS-005,
//! FR-SBS-006, BR-SBS-05).
//!
//! La porte est faite pour rester étroite. `iam_creer_session` et `iam_session_valide`
//! exigent toujours une école active : aucun jeton d'accès n'est émis. La connexion répond
//! `403 TENANT_INACTIVE` comme avant, donc un téléphone déjà installé ne voit aucune
//! différence ; pour le propriétaire seulement, la réponse porte en plus un ticket de
//! trente minutes, d'un type que les autres routes refusent. Il ne sert qu'aux routes
//! `/api/v1/closed-schools/*`, qui relisent en base, à chaque appel, que ce compte possède
//! encore cette école et qu'elle est encore fermée.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use iam::{SchoolExitClaims, sign_school_exit_ticket, verify_school_exit_ticket};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::preuves_inchangees;
use crate::iam::{erreur_interne, reponse_erreur};
use crate::mfa::valider_jeton_step_up;
use crate::observability::RequestContext;
use crate::requete::{Acteur, ErreurApi, contexte_courant};
use crate::session::{ContexteSession, maintenant_unix, valider_bearer};
use crate::state::AppState;

const MESSAGE_ECOLE_FERMEE: &str = "Cette école est fermée. Vous en êtes le propriétaire : vous \
                                    pouvez récupérer ses données sur le site, à la page de \
                                    connexion.";
const MESSAGE_TICKET_EXPIRE: &str =
    "Votre accès aux données de l'école a expiré. Connectez-vous à nouveau.";

/// École suspendue ou archivée dont ce compte est propriétaire.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EcoleFermee {
    pub tenant_id: Uuid,
    pub tenant_nom: String,
    /// `suspended` ou `archived`.
    pub statut: String,
    pub membership_id: Uuid,
    pub email: String,
}

/// Écoles fermées que possède ce compte, la plupart du temps aucune.
pub async fn ecoles_fermees(
    executeur: impl sqlx::PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<EcoleFermee>, sqlx::Error> {
    sqlx::query_as(
        "SELECT tenant_id, tenant_nom, statut, membership_id, email FROM iam_ecoles_fermees($1)",
    )
    .bind(user_id)
    .fetch_all(executeur)
    .await
}

/// Le refus d'une école fermée, avec de quoi en sortir ses données. À n'appeler qu'une
/// fois l'identité prouvée : mot de passe, et second facteur s'il est actif.
pub(crate) fn refus_avec_sortie(
    state: &AppState,
    user_id: Uuid,
    empreinte: &str,
    ecoles: &[EcoleFermee],
) -> Response {
    let maintenant = maintenant_unix();
    let ticket = sign_school_exit_ticket(
        state.auth.secret(),
        &SchoolExitClaims {
            sub: user_id,
            empreinte: empreinte.to_string(),
            iat: maintenant,
            exp: maintenant + iam::SCHOOL_EXIT_TTL_SECONDS,
        },
    );
    let ecoles: Vec<Value> = ecoles
        .iter()
        .map(|ecole| {
            json!({
                "tenant_id": ecole.tenant_id, "tenant_name": ecole.tenant_nom,
                "status": ecole.statut,
            })
        })
        .collect();
    ErreurApi::nouvelle(
        StatusCode::FORBIDDEN,
        "TENANT_INACTIVE",
        MESSAGE_ECOLE_FERMEE,
    )
    .avec_donnees(json!({ "school_exit": {
        "ticket": ticket, "expires_in": iam::SCHOOL_EXIT_TTL_SECONDS, "schools": ecoles,
    }}))
    .into_response()
}

/// Qui appelle `/api/v1/closed-schools/*` : le porteur d'un ticket de sortie, ou une
/// personne connectée à une autre école, encore active.
pub struct Sortant {
    pub user_id: Uuid,
    pub contexte: RequestContext,
    /// Absente avec un ticket : il vient d'être obtenu en prouvant son identité.
    session: Option<ContexteSession>,
}

impl FromRequestParts<AppState> for Sortant {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        etat: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let contexte = parts
            .extensions
            .get::<RequestContext>()
            .cloned()
            .unwrap_or_else(contexte_courant);
        let jeton = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|valeur| valeur.to_str().ok())
            .and_then(|valeur| valeur.strip_prefix("Bearer "))
            .unwrap_or_default()
            .trim();
        let Ok(claims) = verify_school_exit_ticket(etat.auth.secret(), jeton, maintenant_unix())
        else {
            let session = valider_bearer(etat, &contexte, &parts.headers).await?;
            return Ok(Self {
                user_id: session.user_id,
                contexte,
                session: Some(session),
            });
        };
        match preuves_inchangees(etat.pool(), claims.sub, &claims.empreinte).await {
            Ok(true) => Ok(Self {
                user_id: claims.sub,
                contexte,
                session: None,
            }),
            Ok(false) => Err(reponse_erreur(
                &contexte,
                StatusCode::UNAUTHORIZED,
                "SESSION_INVALID",
                MESSAGE_TICKET_EXPIRE,
                vec![],
            )),
            Err(err) => Err(erreur_interne(&contexte, &err)),
        }
    }
}

impl Sortant {
    /// Écoles fermées de cette personne.
    pub async fn ecoles(&self, etat: &AppState) -> Result<Vec<EcoleFermee>, ErreurApi> {
        Ok(ecoles_fermees(etat.pool(), self.user_id).await?)
    }

    /// L'acteur à employer dans l'école fermée `tenant_id`. `404` si elle n'est pas à lui,
    /// n'existe pas ou a rouvert : rien ne distingue ces cas.
    pub async fn dans(&self, etat: &AppState, tenant_id: Uuid) -> Result<Acteur, ErreurApi> {
        let ecole = self
            .ecoles(etat)
            .await?
            .into_iter()
            .find(|ecole| ecole.tenant_id == tenant_id)
            .ok_or_else(|| ErreurApi::introuvable("Cette école est introuvable."))?;
        Ok(Acteur {
            session: ContexteSession {
                user_id: self.user_id,
                session_id: Uuid::nil(),
                tenant_id,
                membership_id: ecole.membership_id,
                tenant_name: ecole.tenant_nom,
                email: ecole.email,
            },
            contexte: self.contexte.clone(),
        })
    }

    /// Exige une identité confirmée à l'instant. Un ticket en est la preuve ; une session
    /// ouverte ailleurs demande le jeton de `POST /auth/step-up`.
    pub fn exiger_confirmation(
        &self,
        etat: &AppState,
        entetes: &HeaderMap,
    ) -> Result<(), ErreurApi> {
        if let Some(session) = &self.session {
            valider_jeton_step_up(etat, &self.contexte, entetes, session)?;
        }
        Ok(())
    }
}
