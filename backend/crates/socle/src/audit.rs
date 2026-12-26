//! Consultation du journal d'audit des changements d'accès (US-03-07,
//! FR-AUD-001..004, UC-AUD-001, UX-IAM-07).
//!
//! Endpoints, tous en session authentifiée valide (`valider_bearer`) et
//! soumis à la permission `audit.read` :
//! - `GET /api/v1/audit/events` : événements d'audit du tenant courant, du plus
//!   récent au plus ancien, avec filtres facultatifs (`action`,
//!   `actor_user_id`, `resource_type`, `resource_id`, `target_user_id`,
//!   `from`, `to`, `result`) et pagination (`page`, `page_size`). Chaque
//!   événement expose acteur (identifiant et e-mail résolu), action, résultat
//!   (`success`, `failure` ou `refused`), ressource, cible, rôle, portée, date,
//!   métadonnées, valeurs avant/après, adresse IP et appareil (FR-AUD-001,
//!   US-18-03) ;
//! - `GET /api/v1/audit/events/export?format=csv|xlsx` : export des événements
//!   filtrés (mêmes filtres, sans pagination, plafonné à 5 000 entrées), en CSV
//!   par défaut ou en classeur Excel. L'export exige `audit.read` (FR-AUD-004)
//!   et est lui-même audité (`audit.exported`, architecture § 13.4).
//!
//! Bornage tenant : la transaction `TenantDb` active la RLS de `audit_events`
//! (US-04-01) et la requête filtre explicitement `tenant_id = $1` — aucun
//! événement d'un autre établissement n'est visible (UC-AUD-001, AC2).
//!
//! Lecture seule (FR-AUD-002, AC3) : aucun endpoint de modification ou de
//! suppression n'est exposé ; en base `app_rw` ne dispose que de `SELECT` et
//! `INSERT` sur `audit_events` (migration 0004), donc toute altération échoue.
//!
//! Chaque événement expose aussi, depuis US-18-01, l'adresse IP cliente
//! (`ip_address`), le libellé d'appareil (`device`) et les valeurs
//! avant/après (`before_data`, `after_data`, données sensibles masquées à
//! l'écriture).
//!
//! Les filtres exposés couvrent période, acteur, action, ressource, cible et
//! résultat (dérivé du code d'action : suffixe `_failed` → `failure`,
//! `_refused` → `refused`, sinon `success`). Le CSV inclut le résultat, l'IP,
//! l'appareil et les valeurs avant/après (déjà masquées à l'écriture). Le
//! catalogue
//! ne contient pas de permission `audit.export` dédiée : l'export exige
//! `audit.read`. L'export est synchrone et plafonné à 5 000 entrées. L'e-mail
//! de l'acteur est résolu via `iam_lire_membre` ; un acteur qui n'est plus
//! membre de l'établissement apparaît par son identifiant (`actor_email`
//! nul).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDateTime;
use edition::{Classeur, Entete, TYPE_CLASSEUR, Valeur};
use kernel::texte::champ_csv;
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::attributions_roles::exiger_permission_partout;
use crate::audit_matrice::ACTIONS_AUDIT;
use crate::audit_modules::ACTIONS_MODULES;
use crate::iam::{erreur_interne, reponse_erreur};
use crate::observability::RequestContext;
use crate::session::valider_bearer;
use crate::state::AppState;

/// Permission requise pour consulter et exporter le journal d'audit.
pub const PERMISSION_AUDIT_READ: &str = "audit.read";

const MESSAGE_PERMISSION_REFUSEE: &str =
    "Vous n'avez pas la permission requise pour consulter le journal d'audit de cet établissement.";
const MESSAGE_VALIDATION: &str = "Les filtres du journal d'audit sont invalides.";
const MESSAGE_EXPORT_TROP_VOLUMINEUX: &str =
    "L'export est limité à 5 000 entrées ; affinez les filtres.";

const TAILLE_PAGE_DEFAUT: i64 = 20;
const TAILLE_PAGE_MAX: i64 = 100;
const EXPORT_MAX_LIGNES: i64 = 5_000;

const ACTION_EXPORT_AUDIT: &str = crate::audit_matrice::ACTION_AUDIT_EXPORTED;
const TYPE_RESSOURCE_JOURNAL_AUDIT: &str = "audit_journal";

const ENTETE_CSV: &str = "date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees";

/// Mêmes colonnes dans le classeur, avec leur nom en clair.
const COLONNES_CLASSEUR: [&str; 15] = [
    "Date et heure",
    "Acteur",
    "Action",
    "Résultat",
    "Type de ressource",
    "Ressource",
    "Cible",
    "Rôle",
    "Portée",
    "Adresse IP",
    "Appareil",
    "Avant",
    "Après",
    "Requête",
    "Détails",
];

/// Valeurs admises pour le filtre `result` et pour le champ `result` exposé.
const RESULTATS_AUDIT_VALIDES: [&str; 3] = ["success", "failure", "refused"];

// Requêtes statiques (liste, export, comptage) : bornage tenant et filtres
// facultatifs par paramètres liés, jamais interpolés. Un jour commence à minuit à
// l'heure de l'école, comme les dates qu'affiche l'écran.
const REQUETE_LISTE: &str = "SELECT id,
        to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
        actor_user_id, action, resource_type, resource_id, request_id, metadata::text,
        before_data::text, after_data::text, host(ip_address) AS ip_address, device
 FROM audit_events
 WHERE tenant_id = $1
   AND ($2::text IS NULL OR action = $2)
   AND ($3::uuid IS NULL OR actor_user_id = $3)
   AND ($4::text IS NULL OR resource_type = $4)
   AND ($5::uuid IS NULL OR resource_id = $5)
   AND ($6::uuid IS NULL OR metadata->>'user_id' = $6::text)
   AND ($7::text IS NULL OR created_at >= ((($7::text)::date)::timestamp AT TIME ZONE (SELECT timezone FROM tenant_courant())))
   AND ($8::text IS NULL OR created_at < ((($8::text)::date + interval '1 day')::timestamp AT TIME ZONE (SELECT timezone FROM tenant_courant())))
   AND ($9::text IS NULL OR (CASE WHEN right(action, 8) = '_refused' THEN 'refused' WHEN right(action, 7) = '_failed' THEN 'failure' ELSE 'success' END) = $9)
 ORDER BY created_at DESC, id DESC
 LIMIT $10 OFFSET $11";

const REQUETE_EXPORT: &str = "SELECT id,
        to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
        actor_user_id, action, resource_type, resource_id, request_id, metadata::text,
        before_data::text, after_data::text, host(ip_address) AS ip_address, device
 FROM audit_events
 WHERE tenant_id = $1
   AND ($2::text IS NULL OR action = $2)
   AND ($3::uuid IS NULL OR actor_user_id = $3)
   AND ($4::text IS NULL OR resource_type = $4)
   AND ($5::uuid IS NULL OR resource_id = $5)
   AND ($6::uuid IS NULL OR metadata->>'user_id' = $6::text)
   AND ($7::text IS NULL OR created_at >= ((($7::text)::date)::timestamp AT TIME ZONE (SELECT timezone FROM tenant_courant())))
   AND ($8::text IS NULL OR created_at < ((($8::text)::date + interval '1 day')::timestamp AT TIME ZONE (SELECT timezone FROM tenant_courant())))
   AND ($9::text IS NULL OR (CASE WHEN right(action, 8) = '_refused' THEN 'refused' WHEN right(action, 7) = '_failed' THEN 'failure' ELSE 'success' END) = $9)
 ORDER BY created_at DESC, id DESC
 LIMIT $10";

const REQUETE_COMPTE: &str = "SELECT count(*)
 FROM audit_events
 WHERE tenant_id = $1
   AND ($2::text IS NULL OR action = $2)
   AND ($3::uuid IS NULL OR actor_user_id = $3)
   AND ($4::text IS NULL OR resource_type = $4)
   AND ($5::uuid IS NULL OR resource_id = $5)
   AND ($6::uuid IS NULL OR metadata->>'user_id' = $6::text)
   AND ($7::text IS NULL OR created_at >= ((($7::text)::date)::timestamp AT TIME ZONE (SELECT timezone FROM tenant_courant())))
   AND ($8::text IS NULL OR created_at < ((($8::text)::date + interval '1 day')::timestamp AT TIME ZONE (SELECT timezone FROM tenant_courant())))
   AND ($9::text IS NULL OR (CASE WHEN right(action, 8) = '_refused' THEN 'refused' WHEN right(action, 7) = '_failed' THEN 'failure' ELSE 'success' END) = $9)";

/// Ligne d'événement : `(id, created_at, actor_user_id, action,
/// resource_type, resource_id, request_id, metadata_texte, before_texte,
/// after_texte, ip_address, device)`.
type LigneEvenement = (
    Uuid,
    String,
    Option<Uuid>,
    String,
    String,
    Option<Uuid>,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Filtres facultatifs du journal d'audit (paramètres de requête validés).
#[derive(Default)]
struct FiltresAudit {
    action: Option<String>,
    actor_user_id: Option<Uuid>,
    resource_type: Option<String>,
    resource_id: Option<Uuid>,
    target_user_id: Option<Uuid>,
    from: Option<String>,
    to: Option<String>,
    result: Option<String>,
}

struct Pagination {
    page: i64,
    page_size: i64,
}

fn texte_non_vide(requete: &HashMap<String, String>, cle: &str) -> Option<String> {
    requete
        .get(cle)
        .map(|valeur| valeur.trim())
        .filter(|valeur| !valeur.is_empty())
        .map(str::to_string)
}

fn identifiant_filtre(
    requete: &HashMap<String, String>,
    cle: &str,
    details: &mut Vec<String>,
) -> Option<Uuid> {
    let brut = texte_non_vide(requete, cle)?;
    match Uuid::parse_str(&brut) {
        Ok(id) => Some(id),
        Err(_) => {
            details.push(format!(
                "{cle} : L'identifiant fourni n'est pas un identifiant valide."
            ));
            None
        }
    }
}

/// Valide un code d'action (`iam.role_assigned`) ou de type de ressource
/// (`tenant_membership`) selon les contraintes de `audit_events`.
fn code_valide(brut: &str, segments_min: usize) -> bool {
    let segments: Vec<&str> = brut.split('.').collect();
    if segments.len() < segments_min {
        return false;
    }
    segments.iter().all(|segment| {
        let mut caracteres = segment.chars();
        let Some(premier) = caracteres.next() else {
            return false;
        };
        premier.is_ascii_lowercase()
            && caracteres.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    })
}

/// Valide une date calendaire `AAAA-MM-JJ`.
fn date_valide(brut: &str) -> bool {
    let octets = brut.as_bytes();
    if octets.len() != 10 || octets[4] != b'-' || octets[7] != b'-' {
        return false;
    }
    let lire_nombre = |debut: usize, fin: usize| -> Option<u32> {
        let texte = brut.get(debut..fin)?;
        if !texte.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        texte.parse::<u32>().ok()
    };
    let (Some(annee), Some(mois), Some(jour)) =
        (lire_nombre(0, 4), lire_nombre(5, 7), lire_nombre(8, 10))
    else {
        return false;
    };
    if !(1..=12).contains(&mois) || jour == 0 {
        return false;
    }
    let bissextile = (annee % 4 == 0 && annee % 100 != 0) || annee % 400 == 0;
    let jours_du_mois = match mois {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if bissextile {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    jour <= jours_du_mois
}

fn extraire_filtres_et_pagination(
    requete: &HashMap<String, String>,
) -> Result<(FiltresAudit, Pagination), Vec<String>> {
    let mut details = Vec::new();

    let action = texte_non_vide(requete, "action");
    if let Some(action) = action.as_deref()
        && !code_valide(action, 2)
    {
        details.push(
            "action : L'action doit être un code valide (exemple : iam.role_assigned).".to_string(),
        );
    }
    let resource_type = texte_non_vide(requete, "resource_type");
    if let Some(resource_type) = resource_type.as_deref()
        && !code_valide(resource_type, 1)
    {
        details.push(
            "resource_type : Le type de ressource doit être un code valide (exemple : \
             tenant_membership)."
                .to_string(),
        );
    }
    let actor_user_id = identifiant_filtre(requete, "actor_user_id", &mut details);
    let resource_id = identifiant_filtre(requete, "resource_id", &mut details);
    let target_user_id = identifiant_filtre(requete, "target_user_id", &mut details);

    let from = texte_non_vide(requete, "from");
    if let Some(from) = from.as_deref()
        && !date_valide(from)
    {
        details.push("from : La date de début doit être au format AAAA-MM-JJ.".to_string());
    }
    let to = texte_non_vide(requete, "to");
    if let Some(to) = to.as_deref()
        && !date_valide(to)
    {
        details.push("to : La date de fin doit être au format AAAA-MM-JJ.".to_string());
    }
    if details.is_empty()
        && let (Some(from), Some(to)) = (from.as_deref(), to.as_deref())
        && from > to
    {
        details.push(
            "to : La date de fin doit être postérieure ou égale à la date de début.".to_string(),
        );
    }

    let result = texte_non_vide(requete, "result");
    if let Some(result) = result.as_deref()
        && !RESULTATS_AUDIT_VALIDES.contains(&result)
    {
        details.push(
            "result : Le résultat doit être « success », « failure » ou « refused ».".to_string(),
        );
    }

    let page = match texte_non_vide(requete, "page") {
        None => 1,
        Some(brut) => match brut.parse::<i64>() {
            Ok(valeur) if valeur >= 1 => valeur,
            _ => {
                details.push(
                    "page : Le numéro de page doit être un entier supérieur ou égal à 1."
                        .to_string(),
                );
                1
            }
        },
    };
    let page_size = match texte_non_vide(requete, "page_size") {
        None => TAILLE_PAGE_DEFAUT,
        Some(brut) => match brut.parse::<i64>() {
            Ok(valeur) if (1..=TAILLE_PAGE_MAX).contains(&valeur) => valeur,
            _ => {
                details.push(format!(
                    "page_size : La taille de page doit être un entier compris entre 1 et \
                     {TAILLE_PAGE_MAX}."
                ));
                TAILLE_PAGE_DEFAUT
            }
        },
    };

    if !details.is_empty() {
        return Err(details);
    }
    Ok((
        FiltresAudit {
            action,
            actor_user_id,
            resource_type,
            resource_id,
            target_user_id,
            from,
            to,
            result,
        },
        Pagination { page, page_size },
    ))
}

fn reponse_donnees_invalides(context: &RequestContext, details: Vec<String>) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
        MESSAGE_VALIDATION,
        details,
    )
}

fn reponse_export_trop_volumineux(context: &RequestContext) -> Response {
    reponse_erreur(
        context,
        StatusCode::UNPROCESSABLE_ENTITY,
        "EXPORT_TOO_LARGE",
        MESSAGE_EXPORT_TROP_VOLUMINEUX,
        vec![],
    )
}

fn requete_comptage<'q>(
    sql: &'static str,
    tenant_id: Uuid,
    filtres: &'q FiltresAudit,
) -> sqlx::query::QueryScalar<'q, sqlx::Postgres, i64, sqlx::postgres::PgArguments> {
    sqlx::query_scalar::<_, i64>(sql)
        .bind(tenant_id)
        .bind(filtres.action.as_deref())
        .bind(filtres.actor_user_id)
        .bind(filtres.resource_type.as_deref())
        .bind(filtres.resource_id)
        .bind(filtres.target_user_id)
        .bind(filtres.from.as_deref())
        .bind(filtres.to.as_deref())
        .bind(filtres.result.as_deref())
}

fn requete_evenements<'q>(
    sql: &'static str,
    tenant_id: Uuid,
    filtres: &'q FiltresAudit,
    limite: i64,
    offset: Option<i64>,
) -> sqlx::query::QueryAs<'q, sqlx::Postgres, LigneEvenement, sqlx::postgres::PgArguments> {
    let mut requete = sqlx::query_as::<_, LigneEvenement>(sql)
        .bind(tenant_id)
        .bind(filtres.action.as_deref())
        .bind(filtres.actor_user_id)
        .bind(filtres.resource_type.as_deref())
        .bind(filtres.resource_id)
        .bind(filtres.target_user_id)
        .bind(filtres.from.as_deref())
        .bind(filtres.to.as_deref())
        .bind(filtres.result.as_deref())
        .bind(limite);
    if let Some(offset) = offset {
        requete = requete.bind(offset);
    }
    requete
}

/// Résout l'e-mail des acteurs via `iam_lire_membre` (fonction `SECURITY
/// DEFINER` bornée au tenant), avec cache par identifiant unique.
async fn resoudre_emails_acteurs(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    lignes: &[LigneEvenement],
) -> Result<HashMap<Uuid, Option<String>>, sqlx::Error> {
    let mut emails: HashMap<Uuid, Option<String>> = HashMap::new();
    for acteur in lignes.iter().filter_map(|ligne| ligne.2) {
        if emails.contains_key(&acteur) {
            continue;
        }
        let email: Option<String> = sqlx::query_scalar("SELECT email FROM iam_lire_membre($1, $2)")
            .bind(tenant_id)
            .bind(acteur)
            .fetch_optional(&mut *conn)
            .await?;
        emails.insert(acteur, email);
    }
    Ok(emails)
}

fn evenement_en_json(ligne: LigneEvenement, emails: &HashMap<Uuid, Option<String>>) -> Value {
    let (
        id,
        created_at,
        actor_user_id,
        action,
        resource_type,
        resource_id,
        request_id,
        metadata_texte,
        before_texte,
        after_texte,
        ip_address,
        device,
    ) = ligne;
    let metadata: Value = serde_json::from_str(&metadata_texte).unwrap_or_else(|_| json!({}));
    let before_data = before_texte
        .map(|texte| serde_json::from_str::<Value>(&texte).unwrap_or_else(|_| json!({})));
    let after_data = after_texte
        .map(|texte| serde_json::from_str::<Value>(&texte).unwrap_or_else(|_| json!({})));
    let actor_email = actor_user_id.and_then(|acteur| emails.get(&acteur).cloned().flatten());
    json!({
        "id": id,
        "created_at": created_at,
        "actor_user_id": actor_user_id,
        "actor_email": actor_email,
        "action": action,
        "result": resultat_action(&action),
        "resource_type": resource_type,
        "resource_id": resource_id,
        "request_id": request_id,
        "ip_address": ip_address,
        "device": device,
        "before_data": before_data,
        "after_data": after_data,
        "metadata": metadata,
    })
}

/// `GET /api/v1/audit/events` — journal d'audit du tenant courant, filtré et
/// paginé (`audit.read`).
pub async fn lister_evenements(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Query(requete): Query<HashMap<String, String>>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let (filtres, pagination) = match extraire_filtres_et_pagination(&requete) {
        Ok(valeurs) => valeurs,
        Err(details) => return reponse_donnees_invalides(&context, details),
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
        PERMISSION_AUDIT_READ,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }

    let total: i64 = match requete_comptage(REQUETE_COMPTE, session.tenant_id, &filtres)
        .fetch_one(&mut *tx)
        .await
    {
        Ok(total) => total,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let offset = pagination
        .page
        .saturating_sub(1)
        .saturating_mul(pagination.page_size);
    let lignes = match requete_evenements(
        REQUETE_LISTE,
        session.tenant_id,
        &filtres,
        pagination.page_size,
        Some(offset),
    )
    .fetch_all(&mut *tx)
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let emails = match resoudre_emails_acteurs(&mut tx, session.tenant_id, &lignes).await {
        Ok(emails) => emails,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    let evenements: Vec<Value> = lignes
        .into_iter()
        .map(|ligne| evenement_en_json(ligne, &emails))
        .collect();
    let total_pages = if total == 0 {
        0
    } else {
        (total + pagination.page_size - 1) / pagination.page_size
    };
    (
        StatusCode::OK,
        Json(json!({
            "events": evenements,
            "pagination": {
                "page": pagination.page,
                "page_size": pagination.page_size,
                "total": total,
                "total_pages": total_pages,
            },
        })),
    )
        .into_response()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormatJournal {
    Csv,
    Excel,
}

impl FormatJournal {
    fn lire(requete: &HashMap<String, String>) -> Result<Self, Vec<String>> {
        match requete.get("format").map(String::as_str) {
            None | Some("" | "csv") => Ok(Self::Csv),
            Some("xlsx") => Ok(Self::Excel),
            Some(_) => Err(vec!["format : choisissez xlsx ou csv.".to_string()]),
        }
    }

    const fn code(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Excel => "xlsx",
        }
    }

    const fn type_mime(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Excel => TYPE_CLASSEUR,
        }
    }
}

/// `GET /api/v1/audit/events/export` — export des événements filtrés
/// (`audit.read`), audité (`audit.exported`).
pub async fn exporter_evenements(
    State(state): State<AppState>,
    Extension(context): Extension<RequestContext>,
    headers: HeaderMap,
    Query(requete): Query<HashMap<String, String>>,
) -> Response {
    let session = match valider_bearer(&state, &context, &headers).await {
        Ok(session) => session,
        Err(reponse) => return reponse,
    };
    let (filtres, _pagination) = match extraire_filtres_et_pagination(&requete) {
        Ok(valeurs) => valeurs,
        Err(details) => return reponse_donnees_invalides(&context, details),
    };
    let format = match FormatJournal::lire(&requete) {
        Ok(format) => format,
        Err(details) => return reponse_donnees_invalides(&context, details),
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
        PERMISSION_AUDIT_READ,
        MESSAGE_PERMISSION_REFUSEE,
    )
    .await
    {
        let _ = tx.rollback().await;
        return reponse;
    }

    let total: i64 = match requete_comptage(REQUETE_COMPTE, session.tenant_id, &filtres)
        .fetch_one(&mut *tx)
        .await
    {
        Ok(total) => total,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    if total > EXPORT_MAX_LIGNES {
        let _ = tx.rollback().await;
        return reponse_export_trop_volumineux(&context);
    }
    let lignes = match requete_evenements(
        REQUETE_EXPORT,
        session.tenant_id,
        &filtres,
        EXPORT_MAX_LIGNES,
        None,
    )
    .fetch_all(&mut *tx)
    .await
    {
        Ok(lignes) => lignes,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let emails = match resoudre_emails_acteurs(&mut tx, session.tenant_id, &lignes).await {
        Ok(emails) => emails,
        Err(err) => {
            let _ = tx.rollback().await;
            return erreur_interne(&context, &err);
        }
    };
    let nombre_lignes = lignes.len() as i64;
    let contenu = match format {
        FormatJournal::Csv => construire_csv(&lignes, &emails).into_bytes(),
        FormatJournal::Excel => match dates_locales(&mut tx, &lignes).await {
            Ok((fuseau, dates)) => {
                let titre = format!("{} · Journal d'audit", session.tenant_name);
                let rappel = rappel_des_filtres(&filtres, &fuseau);
                construire_classeur(&titre, &rappel, &lignes, &dates, &emails)
            }
            Err(err) => {
                let _ = tx.rollback().await;
                return erreur_interne(&context, &err);
            }
        },
    };
    let contexte_audit = crate::journal_audit::ContexteAudit::depuis_requete(
        session.tenant_id,
        Some(session.user_id),
        &context,
    );
    if let Err(err) =
        ecrire_audit_export(&mut tx, &contexte_audit, format, &filtres, nombre_lignes).await
    {
        let _ = tx.rollback().await;
        return erreur_interne(&context, &err);
    }
    if let Err(err) = tx.commit().await {
        return erreur_interne(&context, &err);
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, format.type_mime().to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"journal-audit.{}\"", format.code()),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        contenu,
    )
        .into_response()
}

async fn ecrire_audit_export(
    conn: &mut PgConnection,
    contexte: &crate::journal_audit::ContexteAudit<'_>,
    format: FormatJournal,
    filtres: &FiltresAudit,
    lignes: i64,
) -> Result<(), sqlx::Error> {
    let metadata = json!({
        "format": format.code(),
        "rows": lignes,
        "filters": {
            "action": filtres.action,
            "actor_user_id": filtres.actor_user_id,
            "resource_type": filtres.resource_type,
            "resource_id": filtres.resource_id,
            "target_user_id": filtres.target_user_id,
            "from": filtres.from,
            "to": filtres.to,
            "result": filtres.result,
        },
    });
    crate::journal_audit::ecrire_evenement(
        conn,
        contexte,
        crate::journal_audit::EntreeAudit {
            action: ACTION_EXPORT_AUDIT,
            ressource_type: TYPE_RESSOURCE_JOURNAL_AUDIT,
            ressource_id: None,
            avant: None,
            apres: None,
            metadata: &metadata,
        },
    )
    .await
}

/// Classe un code d'action en résultat stable (`success`, `failure`,
/// `refused`) : les échecs portent le suffixe `_failed`, les refus `_refused`.
fn resultat_action(action: &str) -> &'static str {
    if action.ends_with("_refused") {
        "refused"
    } else if action.ends_with("_failed") {
        "failure"
    } else {
        "success"
    }
}

fn json_compact(texte: &str) -> String {
    serde_json::from_str::<Value>(texte)
        .map(|valeur| valeur.to_string())
        .unwrap_or_default()
}

fn chaine_metadata(metadata: &Value, cle: &str) -> Option<String> {
    metadata
        .get(cle)
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Champs d'un événement exporté, dans l'ordre de [`ENTETE_CSV`] : acteur, cible,
/// rôle et portée viennent de l'événement et de ses métadonnées.
fn champs_exportes(ligne: &LigneEvenement, emails: &HashMap<Uuid, Option<String>>) -> [String; 15] {
    let (
        _id,
        created_at,
        actor_user_id,
        action,
        resource_type,
        resource_id,
        request_id,
        metadata_texte,
        before_texte,
        after_texte,
        ip_address,
        device,
    ) = ligne;
    let metadata: Value = serde_json::from_str(metadata_texte).unwrap_or_else(|_| json!({}));
    let acteur = match (*actor_user_id).and_then(|acteur| emails.get(&acteur).cloned().flatten()) {
        Some(email) => email,
        None => match actor_user_id {
            Some(acteur) => acteur.to_string(),
            None => "Système".to_string(),
        },
    };
    let cible = chaine_metadata(&metadata, "email_masked")
        .or_else(|| chaine_metadata(&metadata, "user_id"))
        .unwrap_or_default();
    let role = chaine_metadata(&metadata, "role_name")
        .or_else(|| chaine_metadata(&metadata, "role_code"))
        .unwrap_or_default();
    let portee = chaine_metadata(&metadata, "scope")
        .or_else(|| {
            metadata
                .get("scopes")
                .filter(|scopes| scopes.as_array().is_some_and(|liste| !liste.is_empty()))
                .map(Value::to_string)
        })
        .unwrap_or_default();
    let avant = before_texte
        .as_deref()
        .map(json_compact)
        .unwrap_or_default();
    let apres = after_texte.as_deref().map(json_compact).unwrap_or_default();
    [
        created_at.clone(),
        acteur,
        action.clone(),
        resultat_action(action).to_string(),
        resource_type.clone(),
        resource_id.map(|id| id.to_string()).unwrap_or_default(),
        cible,
        role,
        portee,
        ip_address.clone().unwrap_or_default(),
        device.clone().unwrap_or_default(),
        avant,
        apres,
        request_id.clone().unwrap_or_default(),
        metadata_texte.clone(),
    ]
}

/// CSV : BOM UTF-8, en-tête, une ligne par événement.
fn construire_csv(lignes: &[LigneEvenement], emails: &HashMap<Uuid, Option<String>>) -> String {
    let mut sortie = format!("\u{FEFF}{ENTETE_CSV}\n");
    for ligne in lignes {
        let champs = champs_exportes(ligne, emails);
        let ligne: Vec<String> = champs.iter().map(|champ| champ_csv(champ, ',')).collect();
        sortie.push_str(&ligne.join(","));
        sortie.push('\n');
    }
    sortie
}

/// Fuseau de l'école, et date de chaque événement à son heure, comme à l'écran.
async fn dates_locales(
    conn: &mut PgConnection,
    lignes: &[LigneEvenement],
) -> Result<(String, Vec<NaiveDateTime>), sqlx::Error> {
    let fuseau: String = sqlx::query_scalar("SELECT timezone FROM tenant_courant()")
        .fetch_one(&mut *conn)
        .await?;
    let instants: Vec<&str> = lignes.iter().map(|ligne| ligne.1.as_str()).collect();
    let dates = sqlx::query_scalar(
        "SELECT x.instant::timestamptz AT TIME ZONE $1
         FROM unnest($2::text[]) WITH ORDINALITY AS x(instant, rang) ORDER BY x.rang",
    )
    .bind(&fuseau)
    .bind(instants)
    .fetch_all(&mut *conn)
    .await?;
    Ok((fuseau, dates))
}

/// Un classeur se lit : des mots, pas des codes. Le CSV, lui, garde les codes.
fn libelle_action(code: &str) -> &str {
    let modules = ACTIONS_MODULES.iter().flat_map(|module| module.actions);
    ACTIONS_AUDIT
        .iter()
        .map(|action| (action.code, action.libelle))
        .chain(modules.copied())
        .find(|(connu, _)| *connu == code)
        .map_or(code, |(_, libelle)| libelle)
}

fn libelle_resultat(code: &str) -> &str {
    match code {
        "success" => "Succès",
        "failure" => "Échec",
        "refused" => "Refus",
        autre => autre,
    }
}

/// « Dates à l'heure de Africa/Kinshasa · Du : 01/12/2026 · Résultat : Refus ».
fn rappel_des_filtres(filtres: &FiltresAudit, fuseau: &str) -> String {
    let identifiant = |id: Option<Uuid>| id.map(|id| id.to_string());
    let jour = |date: &Option<String>| {
        let date = date.as_deref()?;
        Some(date.split('-').rev().collect::<Vec<_>>().join("/"))
    };
    let libelle = |code: &Option<String>, traduire: fn(&str) -> &str| {
        code.as_deref().map(|code| traduire(code).to_string())
    };
    let mut rappel = vec![format!("Dates à l'heure de {fuseau}")];
    for (nom, valeur) in [
        ("Du", jour(&filtres.from)),
        ("Au", jour(&filtres.to)),
        ("Action", libelle(&filtres.action, libelle_action)),
        ("Résultat", libelle(&filtres.result, libelle_resultat)),
        ("Type de ressource", filtres.resource_type.clone()),
        ("Acteur", identifiant(filtres.actor_user_id)),
        ("Ressource", identifiant(filtres.resource_id)),
        ("Cible", identifiant(filtres.target_user_id)),
    ] {
        rappel.extend(valeur.map(|valeur| format!("{nom} : {valeur}")));
    }
    rappel.join(" · ")
}

fn construire_classeur(
    titre: &str,
    rappel: &str,
    lignes: &[LigneEvenement],
    dates: &[NaiveDateTime],
    emails: &HashMap<Uuid, Option<String>>,
) -> Vec<u8> {
    let mut classeur = Classeur::nouveau();
    let colonnes = COLONNES_CLASSEUR.map(String::from);
    let entete = Entete {
        titre,
        rappel,
        colonnes: &colonnes,
    };
    let lignes = lignes.iter().zip(dates).map(|(ligne, date)| {
        let mut champs = champs_exportes(ligne, emails);
        champs[2] = libelle_action(&champs[2]).to_string();
        champs[3] = libelle_resultat(&champs[3]).to_string();
        let mut valeurs: Vec<Valeur> = champs
            .into_iter()
            .map(|champ| match champ.is_empty() {
                true => Valeur::Vide,
                false => Valeur::Texte(champ),
            })
            .collect();
        valeurs[0] = Valeur::Instant(*date);
        valeurs
    });
    classeur.feuille("Journal d'audit", &entete, lignes, &[]);
    classeur.terminer()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use uuid::Uuid;

    use super::{code_valide, construire_csv, date_valide, resultat_action};

    #[test]
    fn les_codes_d_action_et_de_ressource_suivent_la_contrainte_sql() {
        assert!(code_valide("iam.role_assigned", 2));
        assert!(code_valide("audit.exported", 2));
        assert!(code_valide("tenant.education_levels_updated", 2));
        assert!(code_valide("tenant_membership", 1));
        assert!(code_valide("audit_journal", 1));

        // Action : au moins deux segments en minuscules séparés par un point.
        assert!(!code_valide("iam", 2));
        assert!(!code_valide("IAM.role_assigned", 2));
        assert!(!code_valide("iam.Role_assigned", 2));
        assert!(!code_valide("iam.", 2));
        assert!(!code_valide(".iam", 2));
        assert!(!code_valide("iam..role", 2));
        assert!(!code_valide("iam.role-assigned", 2));
        assert!(!code_valide("iam.role_assigned' OR '1'='1", 2));
        assert!(!code_valide("", 1));
        assert!(!code_valide("1tenant", 1));
    }

    #[test]
    fn les_dates_sont_validees_en_calendrier_strict() {
        assert!(date_valide("2026-12-21"));
        assert!(date_valide("2024-02-29"), "année bissextile");
        assert!(date_valide("2000-02-29"), "année séculaire bissextile");
        assert!(date_valide("2026-01-31"));
        assert!(date_valide("2026-04-30"));

        assert!(!date_valide("2025-02-29"), "année non bissextile");
        assert!(!date_valide("1900-02-29"), "siècle non bissextile");
        assert!(!date_valide("2026-04-31"));
        assert!(!date_valide("2026-13-01"));
        assert!(!date_valide("2026-00-10"));
        assert!(!date_valide("2026-01-00"));
        assert!(!date_valide("2026-1-5"));
        assert!(!date_valide("21/12/2026"));
        assert!(!date_valide("2026-12-21T00:00:00Z"));
        assert!(!date_valide("2026-12-2a"));
        assert!(!date_valide(""));
    }

    #[test]
    fn les_resultats_d_action_sont_classes_par_suffixe() {
        assert_eq!(resultat_action("iam.login_failed"), "failure");
        assert_eq!(resultat_action("iam.mfa_failed"), "failure");
        assert_eq!(
            resultat_action("iam.privilege_escalation_refused"),
            "refused"
        );
        assert_eq!(resultat_action("iam.tenant_switch_refused"), "refused");
        assert_eq!(resultat_action("iam.role_assigned"), "success");
        assert_eq!(resultat_action("audit.exported"), "success");
        assert_eq!(resultat_action("action.inconnue"), "success");
    }

    #[test]
    fn le_journal_exporte_ne_contient_aucune_formule() {
        let ligne = |appareil: &str| {
            let evenement = (
                Uuid::nil(),
                "2026-12-21T08:00:00Z".to_string(),
                None,
                "audit.exported".to_string(),
                "audit_journal".to_string(),
                None,
                None,
                "{}".to_string(),
                None,
                None,
                None,
                Some(appareil.to_string()),
            );
            construire_csv(&[evenement], &HashMap::new())
        };
        assert!(ligne("Chrome · Windows").contains(",Chrome · Windows,"));
        for formule in ["=1+1", "  =1+1", "＝1+1", " ＋1", "\n=1+1"] {
            let csv = ligne(formule);
            assert!(csv.contains(&format!("'{formule}")), "{csv:?}");
        }
    }
}
