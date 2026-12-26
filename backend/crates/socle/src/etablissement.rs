//! Niveaux d'enseignement activés par l'établissement (US-03-06, FR-TNT-002,
//! FR-IAM-007, BR-IAM-04).
//!
//! Représentation minimale en attendant les entités scolaires (US-06-04) :
//! l'établissement active un sous-ensemble non vide de `maternelle`,
//! `primaire` et `secondaire`. Le niveau `secondaire` conditionne l'attribution
//! des rôles système `secondary_only` (FR-IAM-007) : sans lui, ces rôles sont
//! refusés (`422 ROLE_NOT_APPLICABLE` côté attribution).
//!
//! Endpoints, en session authentifiée valide (`valider_bearer`) :
//! - `GET /api/v1/tenant/education-levels` (`tenant.settings.read`) : niveaux
//!   actifs, triés dans l'ordre canonique maternelle, primaire, secondaire ;
//! - `PUT /api/v1/tenant/education-levels` (`tenant.settings.update`, tenue
//!   d'un rôle qui vaut pour toute l'école) :
//!   remplace l'ensemble des niveaux (au moins un, sans doublon). `version` est celle
//!   qu'a rendue la lecture, sinon `409 VERSION_CONFLICT`. Retirer
//!   `secondaire` alors qu'un rôle secondaire-only est attribué à un membre est
//!   refusé (`409 EDUCATION_LEVEL_IN_USE`) ;
//! - `GET` et `PUT /api/v1/tenant/ownership` : école privée, conventionnée ou
//!   publique (FR-IAM-007). Le rôle de promoteur ne se donne que dans une école privée ;
//!   qui le porte déjà le garde, et une école qui n'a rien dit garde tous ses rôles.
//!
//! Toute modification effective est auditée (`tenant.education_levels_updated`,
//! `tenant.ownership_updated`, `resource_type = tenant`, `resource_id = tenant_id`)
//! avec les valeurs avant et après. Par défaut, aucun niveau n'est activé : les rôles secondaire-only
//! sont refusés tant que l'établissement n'a pas activé le secondaire (échec
//! fermé). Limite : les entités scolaires (`education_levels` par école,
//! US-06-04) remplaceront cette table d'activation simplifiée ; le niveau
//! `education_level` reste un type de portée reconnu (`iam::portee`).

use std::collections::HashSet;

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use kernel::{TenantId, UserId};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::attributions_roles::{charger_catalogue_roles_systeme, exiger_permission_partout};
use crate::iam::{erreur_interne, reponse_erreur};
use crate::observability::RequestContext;
use crate::requete::{Acteur, Corps, ErreurApi, Resultat};
use crate::session::{ContexteSession, valider_bearer};
use crate::state::AppState;
use crate::utilisateurs::acteur_detient;

/// Permission requise pour lire les niveaux d'enseignement activés.
const PERMISSION_TENANT_SETTINGS_READ: &str = "tenant.settings.read";
/// Permission requise pour modifier les niveaux d'enseignement activés.
const PERMISSION_TENANT_SETTINGS_UPDATE: &str = "tenant.settings.update";

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission requise pour gérer les paramètres de cet établissement.";
const MESSAGE_VALIDATION: &str = "Les niveaux d'enseignement sont invalides.";
const MESSAGE_NIVEAU_UTILISE: &str = "Impossible de désactiver le secondaire : un rôle réservé au secondaire est attribué à un membre.";
const MESSAGE_NIVEAU_STRUCTURE: &str =
    "Impossible de retirer ce niveau : des cycles ou des sections y sont rattachés.";
const ACTION_NIVEAUX_MODIFIES: &str = crate::audit_matrice::ACTION_EDUCATION_LEVELS_UPDATED;

/// Niveaux reconnus, dans l'ordre canonique d'affichage.
const NIVEAUX_VALIDES: [&str; 3] = ["maternelle", "primaire", "secondaire"];

/// Classe les niveaux dans l'ordre canonique et ignore les valeurs inconnues
/// (impossible grâce au CHECK de la migration 0016).
fn trier_niveaux(niveaux: Vec<String>) -> Vec<String> {
    let presents: HashSet<String> = niveaux.into_iter().collect();
    NIVEAUX_VALIDES
        .iter()
        .filter(|code| presents.contains(**code))
        .map(|code| (*code).to_string())
        .collect()
}

/// Valide la liste `levels` : liste non vide de codes connus, sans doublon.
/// Renvoie les niveaux triés dans l'ordre canonique.
fn extraire_niveaux(payload: &Value) -> Result<Vec<String>, Vec<String>> {
    let Some(valeur) = payload.get("levels") else {
        return Err(vec![
            "levels : La liste des niveaux d'enseignement est obligatoire.".to_string(),
        ]);
    };
    let Some(elements) = valeur.as_array() else {
        return Err(vec![
            "levels : Les niveaux d'enseignement doivent être une liste.".to_string(),
        ]);
    };
    if elements.is_empty() {
        return Err(vec![
            "levels : L'établissement doit activer au moins un niveau d'enseignement.".to_string(),
        ]);
    }
    let mut details = Vec::new();
    let mut vus: HashSet<String> = HashSet::new();
    for element in elements {
        let Some(brut) = element.as_str() else {
            details.push(
                "levels : Chaque niveau doit être une chaîne (maternelle, primaire ou secondaire)."
                    .to_string(),
            );
            continue;
        };
        let code = brut.trim();
        if !NIVEAUX_VALIDES.contains(&code) {
            details.push(format!(
                "levels : Le niveau « {code} » est invalide (maternelle, primaire ou secondaire)."
            ));
            continue;
        }
        if !vus.insert(code.to_string()) {
            details.push(format!(
                "levels : Le niveau « {code} » figure plusieurs fois."
            ));
        }
    }
    if !details.is_empty() {
        return Err(details);
    }
    Ok(trier_niveaux(vus.into_iter().collect()))
}

async fn charger_niveaux(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    let niveaux: Vec<String> = sqlx::query_scalar(
        "SELECT level_code
         FROM tenant_education_levels
         WHERE tenant_id = $1",
    )
    .bind(tenant_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(trier_niveaux(niveaux))
}

async fn exiger_permission(
    conn: &mut PgConnection,
    context: &RequestContext,
    session: &ContexteSession,
    permission: &str,
) -> Result<(), Response> {
    match acteur_detient(conn, session, permission).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(reponse_erreur(
            context,
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            MESSAGE_PERMISSION_REFUSEE,
            vec![],
        )),
        Err(err) => Err(erreur_interne(context, &err)),
    }
}

async fn ecrire_audit(
    conn: &mut PgConnection,
    contexte: &crate::journal_audit::ContexteAudit<'_>,
    avant: Option<&Value>,
    apres: Option<&Value>,
    metadata: &Value,
) -> Result<(), sqlx::Error> {
    crate::journal_audit::ecrire_evenement(
        conn,
        contexte,
        crate::journal_audit::EntreeAudit {
            action: ACTION_NIVEAUX_MODIFIES,
            ressource_type: "tenant",
            ressource_id: Some(contexte.tenant_id),
            avant,
            apres,
            metadata,
        },
    )
    .await
}

/// Version d'un ensemble de niveaux, tirée de son contenu : un bit par niveau. Deux
/// lectures qui rendent la même version ont vu les mêmes niveaux.
fn version_des_niveaux(niveaux: &[String]) -> i64 {
    NIVEAUX_VALIDES
        .iter()
        .enumerate()
        .filter(|(_, code)| niveaux.iter().any(|niveau| niveau == *code))
        .map(|(rang, _)| 1 << rang)
        .sum()
}

fn reponse_niveaux(niveaux: &[String]) -> Response {
    (
        StatusCode::OK,
        Json(json!({ "levels": niveaux, "version": version_des_niveaux(niveaux) })),
    )
        .into_response()
}

/// Indique si un rôle système secondaire-only est attribué à un membre de
/// l'établissement courant.
async fn secondaire_utilise(conn: &mut PgConnection, tenant_id: Uuid) -> Result<bool, sqlx::Error> {
    let catalogue = charger_catalogue_roles_systeme(&mut *conn).await?;
    let codes_attribues: Vec<String> = sqlx::query_scalar(
        "SELECT role_code
         FROM membership_role_assignments
         WHERE tenant_id = $1 AND role_kind = 'system' AND role_code IS NOT NULL",
    )
    .bind(tenant_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(codes_attribues
        .iter()
        .any(|code| catalogue.get(code).is_some_and(|role| role.secondary_only)))
}

/// `GET /api/v1/tenant/education-levels` — niveaux activés par l'établissement.
pub async fn lire_niveaux_enseignement(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };
    if let Err(reponse) =
        exiger_permission(&mut tx, &context, &session, PERMISSION_TENANT_SETTINGS_READ).await
    {
        let _ = tx.rollback().await;
        return reponse;
    }
    let niveaux = match charger_niveaux(&mut tx, session.tenant_id).await {
        Ok(niveaux) => niveaux,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }
    reponse_niveaux(&niveaux)
}

/// `PUT /api/v1/tenant/education-levels` — remplacer les niveaux activés.
pub async fn mettre_a_jour_niveaux_enseignement(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let version = payload
        .get("version")
        .and_then(Value::as_i64)
        .ok_or_else(|| vec!["version : valeur manquante ou invalide.".to_string()]);
    let saisie = extraire_niveaux(&payload).and_then(|niveaux| Ok((niveaux, version?)));
    let (niveaux, version) = match saisie {
        Ok(saisie) => saisie,
        Err(details) => {
            return reponse_erreur(
                &context,
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                MESSAGE_VALIDATION,
                details,
            );
        }
    };
    let mut tx = match state
        .tenant_db
        .begin(
            TenantId::from_uuid(session.tenant_id),
            Some(UserId::from_uuid(session.user_id)),
        )
        .await
    {
        Ok(tx) => tx,
        Err(err) => return erreur_interne(&context, &err),
    };
    if let Err(reponse) = exiger_permission_partout(
        &mut tx,
        &context,
        &session,
        PERMISSION_TENANT_SETTINGS_UPDATE,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }
    // Un ensemble n'a pas de ligne à verrouiller : deux changements au même instant se
    // suivent, et le second relit ce que le premier a écrit.
    if let Err(err) =
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('niveaux:' || $1::text, 0))")
            .bind(session.tenant_id)
            .execute(&mut *tx)
            .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    let precedent = match charger_niveaux(&mut tx, session.tenant_id).await {
        Ok(niveaux) => niveaux,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if version_des_niveaux(&precedent) != version {
        let _ = tx.rollback().await;
        return ErreurApi::version_perimee().into_response();
    }
    if precedent == niveaux {
        if let Err(err) = tx.commit().await {
            return erreur_interne(&context, &err);
        }
        return reponse_niveaux(&niveaux);
    }
    if precedent.iter().any(|code| code == "secondaire")
        && !niveaux.iter().any(|code| code == "secondaire")
    {
        match secondaire_utilise(&mut tx, session.tenant_id).await {
            Ok(true) => {
                let _ = tx.rollback().await;
                return reponse_erreur(
                    &context,
                    StatusCode::CONFLICT,
                    "EDUCATION_LEVEL_IN_USE",
                    MESSAGE_NIVEAU_UTILISE,
                    vec![],
                );
            }
            Ok(false) => {}
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        }
    }
    // Les cycles et sections référencent ces lignes : on ne retire que les
    // niveaux abandonnés, et on conserve l'identifiant des autres.
    match sqlx::query(
        "DELETE FROM tenant_education_levels WHERE tenant_id = $1 AND level_code <> ALL($2)",
    )
    .bind(session.tenant_id)
    .bind(&niveaux)
    .execute(&mut *tx)
    .await
    {
        Ok(_) => {}
        Err(err)
            if err
                .as_database_error()
                .is_some_and(|bd| bd.is_foreign_key_violation()) =>
        {
            let _ = tx.rollback().await;
            return reponse_erreur(
                &context,
                StatusCode::CONFLICT,
                "EDUCATION_LEVEL_IN_USE",
                MESSAGE_NIVEAU_STRUCTURE,
                vec![],
            );
        }
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }
    for code in niveaux.iter().filter(|code| !precedent.contains(code)) {
        if let Err(err) = sqlx::query(
            "INSERT INTO tenant_education_levels (id, tenant_id, level_code)
             VALUES ($1, $2, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(session.tenant_id)
        .bind(code)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    }
    let metadata = json!({
        "previous_levels": precedent,
        "levels": niveaux,
    });
    let avant_niveaux = json!({ "levels": precedent });
    let apres_niveaux = json!({ "levels": niveaux });
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) = ecrire_audit(
        &mut tx,
        &contexte_audit,
        Some(&avant_niveaux),
        Some(&apres_niveaux),
        &metadata,
    )
    .await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }
    reponse_niveaux(&niveaux)
}

/// Statuts reconnus d'une école : privée, conventionnée, publique.
const STATUTS_ECOLE: [&str; 3] = ["private", "subsidized", "public"];

/// `GET /api/v1/tenant/ownership` — ce que l'école a dit de son statut.
pub async fn lire_statut_ecole(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur
        .ouvrir(&etat, PERMISSION_TENANT_SETTINGS_READ)
        .await?;
    let statut = charger_statut(&mut op, acteur.tenant_id()).await?;
    op.valider().await?;
    Ok(Json(json!({ "ownership": statut })).into_response())
}

async fn charger_statut(
    conn: &mut PgConnection,
    tenant_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    let statut: Option<Option<String>> =
        sqlx::query_scalar("SELECT ownership FROM schools WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_optional(conn)
            .await?;
    Ok(statut.flatten())
}

#[derive(Debug, Deserialize)]
pub struct SaisieStatut {
    ownership: String,
    /// Statut lu avant de choisir : deux personnes ne s'écrasent pas.
    previous: Option<String>,
}

/// `PUT /api/v1/tenant/ownership` — dire si l'école est privée, conventionnée ou publique
/// (`tenant.settings.update`, pour toute l'école).
pub async fn enregistrer_statut_ecole(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieStatut>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur
        .ouvrir_etablissement(&etat, PERMISSION_TENANT_SETTINGS_UPDATE)
        .await?;
    if !STATUTS_ECOLE.contains(&saisie.ownership.as_str()) {
        return Err(ErreurApi::validation(vec![
            "ownership : Choisissez école privée, conventionnée ou publique.".to_string(),
        ]));
    }
    // Une école sans identité enregistrée n'a pas encore de ligne : son nom vient alors
    // du compte ouvert par la plateforme.
    sqlx::query(
        "INSERT INTO schools (id, tenant_id, name)
         SELECT $2, t.id, t.name FROM tenant_courant() t WHERE t.id = $1
         ON CONFLICT (tenant_id) DO UPDATE SET updated_at = schools.updated_at",
    )
    .bind(tenant_id)
    .bind(Uuid::now_v7())
    .execute(&mut *op)
    .await?;
    let precedent = charger_statut(&mut op, tenant_id).await?;
    if precedent != saisie.previous {
        return Err(ErreurApi::version_perimee());
    }
    if precedent.as_deref() != Some(saisie.ownership.as_str()) {
        sqlx::query("UPDATE schools SET ownership = $2, updated_at = now() WHERE tenant_id = $1")
            .bind(tenant_id)
            .bind(&saisie.ownership)
            .execute(&mut *op)
            .await?;
        op.auditer(
            crate::audit_matrice::ACTION_OWNERSHIP_UPDATED,
            "tenant",
            Some(tenant_id),
            Some(&json!({ "ownership": precedent })),
            Some(&json!({ "ownership": saisie.ownership })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "ownership": saisie.ownership })).into_response())
}
