//! Demander la copie des données d'une école, la suivre, la télécharger.
//!
//! Trois portes, un seul destinataire :
//! - `/api/v1/school/data-exports` : le propriétaire, dans son école ouverte ;
//! - `/api/v1/closed-schools/…` : le propriétaire d'une école suspendue ou archivée ;
//! - `/api/v1/platform/tenants/{id}/data-exports` : la plateforme lance la copie à la
//!   demande écrite de l'école et voit où elle en est. Aucune route ne la lui remet.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::{Extension, Json};
use chrono::{DateTime, TimeDelta, Utc};
use kernel::{TenantId, UserId};
use module_document::gestion::stockage_indisponible;
use module_document::stockage::VALIDITE_LECTURE;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use socle::mfa::{exiger_confirmation, valider_jeton_step_up};
use socle::sortie::Sortant;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use sqlx::PgConnection;
use uuid::Uuid;

use super::preparation::proprietaires;
use super::{EVENEMENT_COPIE, raison};
use crate::arriere_plan::Fichiers;

const SANS_STOCKAGE: &str = "Le stockage des fichiers n'est pas configuré : la copie ne peut pas \
                             être préparée pour le moment.";
/// Copies demandées sur vingt-quatre heures : chacune relit toute l'école. Une copie ratée
/// ne compte pas, l'école n'y est pour rien.
const PAR_JOUR_MAX: i64 = 5;
const LISTE_MAX: i64 = 20;

/// Ce qu'une école, ouverte ou fermée, demande.
#[derive(Debug, Deserialize)]
pub struct Saisie {
    /// Joindre les documents déposés et les photos des élèves.
    documents: bool,
}

/// Ce que la plateforme demande au nom d'une école.
#[derive(Debug, Deserialize)]
pub struct SaisiePlateforme {
    documents: bool,
    /// La demande reçue : qui, quand, comment.
    reason: String,
}

/// Qui demande, et pourquoi.
enum Origine<'a> {
    Proprietaire,
    Plateforme(&'a str),
}

#[derive(sqlx::FromRow)]
struct Copie {
    id: Uuid,
    origin: String,
    with_documents: bool,
    etat: String,
    error: Option<String>,
    row_count: i64,
    table_count: i32,
    document_count: i32,
    missing_count: i32,
    requested_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
    /// Fichiers d'une copie prête, dans l'ordre.
    fichiers: Value,
    /// Tous les fichiers ont été demandés, pas seulement le premier.
    telechargee: bool,
}

/// Les dernières copies de l'école en contexte.
async fn copies(conn: &mut PgConnection, tenant_id: Uuid) -> Result<Vec<Copie>, sqlx::Error> {
    sqlx::query_as(
        "SELECT e.id, e.origin, e.with_documents, e.error, e.row_count, e.table_count,
                e.document_count, e.missing_count, e.requested_at, e.completed_at, e.expires_at,
                CASE WHEN e.status = 'completed' AND e.expires_at <= now() THEN 'expired'
                     ELSE e.status END AS etat,
                coalesce((SELECT jsonb_agg(jsonb_build_object(
                                     'sequence', f.sequence, 'file_name', f.file_name,
                                     'size_bytes', f.size_bytes, 'downloaded_at', f.downloaded_at)
                                     ORDER BY f.sequence)
                            FROM school_export_files f
                           WHERE f.tenant_id = e.tenant_id AND f.export_id = e.id
                             AND f.sequence <= e.files_done AND e.status = 'completed'), '[]')
                    AS fichiers,
                coalesce((SELECT bool_and(f.downloaded_at IS NOT NULL) FROM school_export_files f
                           WHERE f.tenant_id = e.tenant_id AND f.export_id = e.id
                             AND f.sequence <= e.files_done), false) AS telechargee
         FROM school_exports e WHERE e.tenant_id = $1
         ORDER BY e.requested_at DESC, e.id DESC LIMIT $2",
    )
    .bind(tenant_id)
    .bind(LISTE_MAX)
    .fetch_all(conn)
    .await
}

/// État d'une copie, sans rien de ce qu'elle contient.
fn suivi(copie: &Copie) -> Value {
    json!({
        "id": copie.id, "status": copie.etat, "origin": copie.origin,
        "documents": copie.with_documents, "requested_at": copie.requested_at,
        "completed_at": copie.completed_at, "expires_at": copie.expires_at,
        "error": copie.error.as_deref().map(raison), "downloaded": copie.telechargee,
    })
}

/// La copie telle que son propriétaire la voit.
fn detail(copie: &Copie) -> Value {
    let mut corps = suivi(copie);
    corps["row_count"] = copie.row_count.into();
    corps["table_count"] = copie.table_count.into();
    corps["document_count"] = copie.document_count.into();
    corps["missing_count"] = copie.missing_count.into();
    corps["files"] = if copie.etat == "completed" {
        copie.fichiers.clone()
    } else {
        json!([])
    };
    corps
}

/// Ouvre l'opération et exige que l'acteur soit propriétaire de l'école.
async fn ouvrir<'a>(acteur: &'a Acteur, etat: &'a AppState) -> Result<Operation<'a>, ErreurApi> {
    let mut op = acteur.ouvrir_membre(etat).await?;
    if proprietaires(&mut op, acteur.tenant_id())
        .await?
        .contains(&acteur.user_id())
    {
        Ok(op)
    } else {
        Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "OWNER_ONLY",
            "Seul le propriétaire de l'école peut demander la copie de ses données.",
        ))
    }
}

/// Ce que la copie contiendrait aujourd'hui, à dire avant de la demander.
async fn contenu(conn: &mut PgConnection, tenant_id: Uuid) -> Result<Value, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
             'students', (SELECT count(*) FROM students WHERE tenant_id = $1),
             'employees', (SELECT count(*) FROM employees WHERE tenant_id = $1),
             'documents', (SELECT count(*) FROM documents
                            WHERE tenant_id = $1 AND status = 'available'),
             'photos', (SELECT count(*) FROM student_photos WHERE tenant_id = $1),
             'files_bytes', (SELECT coalesce(sum(size_bytes), 0)::bigint FROM documents
                              WHERE tenant_id = $1 AND status = 'available')
                          + (SELECT coalesce(sum(octet_length(content)), 0)::bigint
                               FROM student_photos WHERE tenant_id = $1))",
    )
    .bind(tenant_id)
    .fetch_one(conn)
    .await
}

async fn etat_des_copies(
    acteur: &Acteur,
    etat: &AppState,
    fichiers: &Fichiers,
) -> Result<Value, ErreurApi> {
    let mut op = ouvrir(acteur, etat).await?;
    let tenant_id = acteur.tenant_id();
    let (nom, statut): (String, String) =
        sqlx::query_as("SELECT name, status FROM tenant_courant()")
            .fetch_one(&mut *op)
            .await?;
    let contenu = contenu(&mut op, tenant_id).await?;
    let items: Vec<Value> = copies(&mut op, tenant_id)
        .await?
        .iter()
        .map(detail)
        .collect();
    op.valider().await?;
    Ok(json!({
        "school": { "name": nom, "status": statut }, "contents": contenu,
        "available": fichiers.is_some(), "limit": LISTE_MAX, "items": items,
    }))
}

/// Inscrit la demande dans l'école en contexte ; le worker la prend aussitôt.
async fn inscrire(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    demandeur: Uuid,
    documents: bool,
    origine: &Origine<'_>,
) -> Result<Uuid, ErreurApi> {
    let recentes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM school_exports
         WHERE tenant_id = $1 AND status <> 'failed' AND requested_at > now() - interval '1 day'",
    )
    .bind(tenant_id)
    .fetch_one(&mut *conn)
    .await?;
    if recentes >= PAR_JOUR_MAX {
        return Err(ErreurApi::conflit(
            "TOO_MANY_EXPORTS",
            format!(
                "Cette école a déjà demandé {PAR_JOUR_MAX} copies depuis hier. Téléchargez l'une \
                 d'elles, ou réessayez demain."
            ),
        ));
    }
    let id = Uuid::now_v7();
    let (origine, motif) = match origine {
        Origine::Proprietaire => ("owner", None),
        Origine::Plateforme(motif) => ("platform", Some(*motif)),
    };
    sqlx::query(
        "INSERT INTO school_exports (id, tenant_id, requested_by, origin, reason, with_documents)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(demandeur)
    .bind(origine)
    .bind(motif)
    .bind(documents)
    .execute(&mut *conn)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[(
                "school_exports_en_cours_idx",
                "EXPORT_IN_PROGRESS",
                "Une copie est déjà en préparation pour cette école. Attendez qu'elle soit prête.",
            )],
        )
    })?;
    sqlx::query("SELECT outbox_publier($1, $2)")
        .bind(EVENEMENT_COPIE)
        .bind(json!({ "export_id": id }))
        .execute(&mut *conn)
        .await?;
    Ok(id)
}

fn acceptee(id: Uuid) -> axum::response::Response {
    (
        StatusCode::ACCEPTED,
        Json(json!({ "id": id, "status": "queued" })),
    )
        .into_response()
}

async fn demander_copie(
    acteur: &Acteur,
    etat: &AppState,
    fichiers: &Fichiers,
    documents: bool,
) -> Resultat {
    let mut op = ouvrir(acteur, etat).await?;
    if fichiers.is_none() {
        return Err(stockage_indisponible(SANS_STOCKAGE));
    }
    let id = inscrire(
        &mut op,
        acteur.tenant_id(),
        acteur.user_id(),
        documents,
        &Origine::Proprietaire,
    )
    .await?;
    op.auditer(
        "school.data_export_requested",
        "school_export",
        Some(id),
        None,
        Some(&json!({ "documents": documents })),
    )
    .await?;
    op.valider().await?;
    Ok(acceptee(id))
}

async fn remettre(
    acteur: &Acteur,
    etat: &AppState,
    fichiers: &Fichiers,
    (id, numero): (Uuid, i32),
) -> Resultat {
    /// État, chemin, nom, encore valable.
    type Range = (String, Option<String>, String, bool);
    let mut op = ouvrir(acteur, etat).await?;
    let range: Option<Range> = sqlx::query_as(
        "SELECT e.status, f.storage_path, f.file_name, coalesce(e.expires_at > now(), false)
         FROM school_exports e
         JOIN school_export_files f ON f.tenant_id = e.tenant_id AND f.export_id = e.id
          AND f.sequence = $3 AND f.sequence <= e.files_done
         WHERE e.tenant_id = $1 AND e.id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(numero)
    .fetch_optional(&mut *op)
    .await?;
    let Some((statut, chemin, nom, valable)) = range else {
        return Err(ErreurApi::introuvable("Ce fichier est introuvable."));
    };
    if statut != "completed" {
        return Err(ErreurApi::conflit(
            "EXPORT_NOT_READY",
            "Cette copie est encore en préparation.",
        ));
    }
    let (Some(chemin), true) = (chemin, valable) else {
        return Err(ErreurApi::conflit(
            "EXPORT_EXPIRED",
            "Cette copie a été effacée. Demandez-en une nouvelle.",
        ));
    };
    let stockage = fichiers
        .as_ref()
        .ok_or_else(|| stockage_indisponible(SANS_STOCKAGE))?;
    let expire = Utc::now() + TimeDelta::seconds(i64::from(VALIDITE_LECTURE));
    let url = stockage
        .url_lecture(TenantId::from_uuid(acteur.tenant_id()), &chemin)
        .map_err(|erreur| ErreurApi::interne(&erreur))?;
    sqlx::query(
        "UPDATE school_export_files SET downloaded_at = now()
         WHERE tenant_id = $1 AND export_id = $2 AND sequence = $3",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(numero)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "school.data_export_downloaded",
        "school_export",
        Some(id),
        None,
        Some(&json!({ "file_name": nom, "sequence": numero })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "url": url, "expires_at": expire, "file_name": nom })).into_response())
}

/// `GET /school/data-exports`.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
) -> Resultat {
    let corps = etat_des_copies(&acteur, &etat, &fichiers).await?;
    Ok(Json(corps).into_response())
}

/// `POST /school/data-exports`.
pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    confirmer(&acteur, &etat, &entetes).await?;
    demander_copie(&acteur, &etat, &fichiers, saisie.documents).await
}

/// `GET /school/data-exports/{id}/files/{sequence}/download`. L'archive contient tout :
/// une session laissée ouverte ne suffit pas plus à la prendre qu'à la demander.
pub async fn telecharger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path(fichier): Path<(Uuid, i32)>,
    entetes: HeaderMap,
) -> Resultat {
    confirmer(&acteur, &etat, &entetes).await?;
    remettre(&acteur, &etat, &fichiers, fichier).await
}

/// Le droit d'abord, l'identité ensuite : qui n'est pas propriétaire n'a pas à la confirmer.
async fn confirmer(acteur: &Acteur, etat: &AppState, entetes: &HeaderMap) -> Result<(), ErreurApi> {
    let op = ouvrir(acteur, etat).await?;
    exiger_confirmation(&op, etat, entetes)
}

/// `GET /closed-schools` : les écoles fermées dont cette personne est propriétaire.
pub async fn ecoles_fermees(sortant: Sortant, State(etat): State<AppState>) -> Resultat {
    let items: Vec<Value> = sortant
        .ecoles(&etat)
        .await?
        .into_iter()
        .map(|ecole| {
            json!({
                "tenant_id": ecole.tenant_id, "tenant_name": ecole.tenant_nom,
                "status": ecole.statut,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

/// `GET /closed-schools/{tenant_id}/data-exports`.
pub async fn lister_fermee(
    sortant: Sortant,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path(tenant_id): Path<Uuid>,
) -> Resultat {
    let acteur = sortant.dans(&etat, tenant_id).await?;
    let corps = etat_des_copies(&acteur, &etat, &fichiers).await?;
    Ok(Json(corps).into_response())
}

/// `POST /closed-schools/{tenant_id}/data-exports`.
pub async fn demander_fermee(
    sortant: Sortant,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path(tenant_id): Path<Uuid>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let acteur = sortant.dans(&etat, tenant_id).await?;
    sortant.exiger_confirmation(&etat, &entetes)?;
    demander_copie(&acteur, &etat, &fichiers, saisie.documents).await
}

/// `GET /closed-schools/{tenant_id}/data-exports/{id}/files/{sequence}/download`.
pub async fn telecharger_fermee(
    sortant: Sortant,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path((tenant_id, id, numero)): Path<(Uuid, Uuid, i32)>,
    entetes: HeaderMap,
) -> Resultat {
    let acteur = sortant.dans(&etat, tenant_id).await?;
    sortant.exiger_confirmation(&etat, &entetes)?;
    remettre(&acteur, &etat, &fichiers, (id, numero)).await
}

/// Exige une permission de la plateforme et rend l'état de l'école.
async fn ecole_suivie(
    etat: &AppState,
    acteur: &Acteur,
    tenant_id: Uuid,
    permission: &str,
) -> Result<String, ErreurApi> {
    let detenue: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM iam_permissions_globales_utilisateur($1) p
                         WHERE p.permission_code = $2)",
    )
    .bind(acteur.user_id())
    .bind(permission)
    .fetch_one(etat.pool())
    .await?;
    if !detenue {
        return Err(ErreurApi::interdit());
    }
    let statut: Option<String> = sqlx::query_scalar("SELECT iam_etat_tenant($1)")
        .bind(tenant_id)
        .fetch_one(etat.pool())
        .await?;
    statut.ok_or_else(|| ErreurApi::introuvable("Cet établissement est introuvable."))
}

/// `GET /platform/tenants/{tenant_id}/data-exports` (`saas.tenant.read`) : où en est la
/// copie, sans rien de son contenu ni de quoi l'obtenir.
pub async fn suivre_plateforme(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path(tenant_id): Path<Uuid>,
) -> Resultat {
    ecole_suivie(&etat, &acteur, tenant_id, "saas.tenant.read").await?;
    let mut tx = etat
        .tenant_db
        .begin(
            TenantId::from_uuid(tenant_id),
            Some(UserId::from_uuid(acteur.user_id())),
        )
        .await?;
    let destinataires = proprietaires(&mut tx, tenant_id).await?.len();
    let items: Vec<Value> = copies(&mut tx, tenant_id)
        .await?
        .iter()
        .map(suivi)
        .collect();
    Ok(Json(json!({
        "owners": destinataires, "available": fichiers.is_some(), "limit": LISTE_MAX,
        "items": items,
    }))
    .into_response())
}

/// `POST /platform/tenants/{tenant_id}/data-exports` (`saas.tenant.archive`) : lance la
/// copie à la demande écrite de l'école. Elle est remise à son propriétaire.
pub async fn lancer_plateforme(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path(tenant_id): Path<Uuid>,
    entetes: HeaderMap,
    Corps(saisie): Corps<SaisiePlateforme>,
) -> Resultat {
    ecole_suivie(&etat, &acteur, tenant_id, "saas.tenant.archive").await?;
    let motif = saisie.reason.trim();
    if !(10..=500).contains(&motif.chars().count()) {
        return Err(ErreurApi::validation(vec![
            "reason : dites qui a demandé la copie et comment (10 à 500 caractères).".to_string(),
        ]));
    }
    valider_jeton_step_up(&etat, &acteur.contexte, &entetes, &acteur.session)?;
    if fichiers.is_none() {
        return Err(stockage_indisponible(SANS_STOCKAGE));
    }
    let mut tx = etat
        .tenant_db
        .begin(
            TenantId::from_uuid(tenant_id),
            Some(UserId::from_uuid(acteur.user_id())),
        )
        .await?;
    if proprietaires(&mut tx, tenant_id).await?.is_empty() {
        return Err(ErreurApi::conflit(
            "NO_OWNER",
            "Cette école n'a pas de propriétaire actif : personne ne pourrait recevoir la copie.",
        ));
    }
    let id = inscrire(
        &mut tx,
        tenant_id,
        acteur.user_id(),
        saisie.documents,
        &Origine::Plateforme(motif),
    )
    .await?;
    ecrire_evenement(
        &mut tx,
        &ContexteAudit::depuis_requete(tenant_id, Some(acteur.user_id()), &acteur.contexte),
        EntreeAudit {
            action: "support.data_export_requested",
            ressource_type: "school_export",
            ressource_id: Some(id),
            avant: None,
            apres: Some(&json!({ "documents": saisie.documents, "reason": motif })),
            metadata: &json!({}),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(acceptee(id))
}
