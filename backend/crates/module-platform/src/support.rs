//! Accès support vu de la plateforme (US-05-06, FR-SAAS-009) : demande motivée
//! et bornée, clôture, et lecture du diagnostic pendant un accès autorisé.
//!
//! Une demande ne donne aucun droit : seul l'établissement l'autorise
//! (`crate::etablissement`). Chaque lecture revérifie l'accès en base et
//! s'inscrit dans le journal de l'établissement, dans la même transaction.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::Notification;
use socle::{Acteur, AppState, Corps, ErreurApi, Pagination, Resultat};
use uuid::Uuid;

use crate::abonnements::{non_vide, paginer};
use crate::acces::{Cible, OperationPlateforme};
use crate::saisie::Anomalies;

const PERMISSION: &[&str] = &["saas.support.access"];
const STATUTS: &[&str] = &["requested", "active", "refused", "revoked", "expired"];
/// Bornes de `support_access_grants_duration_check` (migration 0029) ; la plateforme peut
/// baisser la plus haute dans ses réglages.
pub const DUREE_MIN: i32 = 15;
pub const DUREE_MAX: i32 = 480;

#[derive(Debug, Deserialize)]
pub struct Filtres {
    status: Option<String>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, PERMISSION).await?;
    let statut = non_vide(filtres.status.as_deref());
    let mut anomalies = Anomalies::default();
    anomalies.exiger(
        statut.is_none_or(|statut| STATUTS.contains(&statut)),
        "status",
        "statut d'accès inconnu.",
    );
    anomalies.verifier()?;
    let mut corps = op
        .appeler(
            sqlx::query_scalar("SELECT support_lister_acces($1, $2, $3, $4)")
                .bind(acteur.user_id())
                .bind(statut)
                .bind(pagination.limite())
                .bind(pagination.decalage()),
        )
        .await?;
    // L'écran ne propose que les durées qui passeront.
    corps["max_duration_minutes"] = plafond(&mut op).await?.into();
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

/// Durée la plus longue que la plateforme accepte de demander.
async fn plafond(op: &mut OperationPlateforme<'_>) -> Result<i32, ErreurApi> {
    let reglage = op.parametres().await?["support_max_minutes"].as_i64();
    Ok(reglage
        .and_then(|minutes| i32::try_from(minutes).ok())
        .unwrap_or(DUREE_MAX))
}

#[derive(Debug, Deserialize)]
pub struct Demande {
    tenant_id: Uuid,
    ticket: String,
    reason: String,
    duration_minutes: i32,
}

pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Demande>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_pour(
        &etat,
        &acteur,
        PERMISSION,
        Cible::Etablissement(saisie.tenant_id),
    )
    .await?;
    let mut anomalies = Anomalies::default();
    let ticket = anomalies.texte("ticket", &saisie.ticket, 2, 60);
    let motif = anomalies.texte("reason", &saisie.reason, 10, 500);
    let plafond = plafond(&mut op).await?;
    anomalies.exiger(
        (DUREE_MIN..=plafond).contains(&saisie.duration_minutes),
        "duration_minutes",
        &format!("entre {DUREE_MIN} et {plafond} minutes."),
    );
    anomalies.verifier()?;
    let acces = op
        .appeler(
            sqlx::query_scalar("SELECT support_demander_acces($1, $2, $3, $4, $5)")
                .bind(acteur.user_id())
                .bind(saisie.tenant_id)
                .bind(motif)
                .bind(ticket)
                .bind(saisie.duration_minutes),
        )
        .await?;
    op.auditer(
        "support.access_requested",
        "support_access",
        identifiant(&acces),
        None,
        Some(&trace(&acces)),
    )
    .await?;
    op.notifier(&Notification {
        type_code: "support.access_requested",
        titre: "Demande d'accès du support",
        corps: &format!(
            "Le support demande un accès en lecture de {} minutes (ticket {}). \
             Vous pouvez l'autoriser ou le refuser.",
            saisie.duration_minutes,
            acces["ticket"].as_str().unwrap_or_default()
        ),
        lien: Some("/configuration/abonnement"),
        donnees: json!({ "support_access_id": acces["id"] }),
    })
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(acces)).into_response())
}

/// L'agent retire sa demande ou rend son accès avant l'heure.
pub async fn cloturer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op =
        OperationPlateforme::ouvrir_pour(&etat, &acteur, PERMISSION, Cible::Support(id)).await?;
    let acces = op
        .appeler(
            sqlx::query_scalar("SELECT support_cloturer_acces($1, $2)")
                .bind(acteur.user_id())
                .bind(id),
        )
        .await?;
    op.auditer(
        "support.access_revoked",
        "support_access",
        Some(id),
        None,
        Some(&trace(&acces)),
    )
    .await?;
    op.valider().await?;
    Ok(Json(acces).into_response())
}

/// État de configuration et volumes, sans aucune donnée nominative : ce qu'il
/// faut pour comprendre un incident. Exécuté sous la RLS de l'établissement.
const DIAGNOSTIC: &str = "SELECT jsonb_build_object(
    'establishment', (SELECT jsonb_build_object('name', name, 'status', status,
            'base_currency', base_currency, 'timezone', timezone) FROM tenant_courant()),
    'active_year', (SELECT jsonb_build_object('name', y.name, 'start_date', y.start_date,
            'end_date', y.end_date) FROM academic_years y WHERE y.tenant_id = $1 AND y.status = 'active'),
    'periods', (SELECT coalesce(jsonb_agg(jsonb_build_object('name', p.name, 'status', p.status)
                         ORDER BY p.start_date, p.sequence), '[]'::jsonb)
                  FROM academic_periods p JOIN academic_years y
                    ON y.tenant_id = p.tenant_id AND y.id = p.academic_year_id AND y.status = 'active'
                 WHERE p.tenant_id = $1),
    'counts', jsonb_build_object(
        'classes', (SELECT count(*) FROM classes WHERE tenant_id = $1 AND status <> 'archived'),
        'students', (SELECT count(*) FROM students WHERE tenant_id = $1 AND status = 'active'),
        'enrollments', (SELECT count(*) FROM enrollments WHERE tenant_id = $1 AND status = 'active'),
        'teachers', (SELECT count(*) FROM teachers WHERE tenant_id = $1 AND status = 'active'),
        'subjects', (SELECT count(*) FROM subjects WHERE tenant_id = $1),
        'fees', (SELECT count(*) FROM fees WHERE tenant_id = $1 AND active),
        'members', (SELECT count(*) FROM tenant_memberships WHERE tenant_id = $1 AND status = 'active'),
        'pending_invitations', (SELECT count(*) FROM tenant_invitations
                                 WHERE tenant_id = $1 AND status = 'pending' AND expires_at > now())),
    'signals', jsonb_build_object(
        'expired_invitations', (SELECT count(*) FROM tenant_invitations
                                 WHERE tenant_id = $1 AND status = 'pending' AND expires_at <= now()),
        'failed_exports', (SELECT count(*) FROM export_jobs
                            WHERE tenant_id = $1 AND status = 'failed'),
        'quarantined_documents', (SELECT count(*) FROM documents
                                   WHERE tenant_id = $1 AND status = 'quarantined')),
    'recent_activity', (SELECT coalesce(jsonb_agg(jsonb_build_object('action', e.action,
            'resource_type', e.resource_type, 'request_id', e.request_id, 'created_at', e.created_at)
            ORDER BY e.created_at DESC, e.id DESC), '[]'::jsonb)
        FROM (SELECT * FROM audit_events WHERE tenant_id = $1
               ORDER BY created_at DESC, id DESC LIMIT 25) e))";

pub async fn diagnostiquer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op =
        OperationPlateforme::ouvrir_pour(&etat, &acteur, PERMISSION, Cible::Support(id)).await?;
    let acces = op
        .appeler(
            sqlx::query_scalar("SELECT support_utiliser_acces($1, $2)")
                .bind(acteur.user_id())
                .bind(id),
        )
        .await?;
    let etablissement = op.etablissement();
    let diagnostic: Value = sqlx::query_scalar(DIAGNOSTIC)
        .bind(etablissement)
        .fetch_one(op.connexion())
        .await?;
    // La trace précède la réponse : si elle échoue, rien n'est montré.
    let mut apres = trace(&acces);
    apres["consulted"] = "diagnostic".into();
    op.auditer(
        "support.access_used",
        "support_access",
        Some(id),
        None,
        Some(&apres),
    )
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "access": acces, "diagnostic": diagnostic })).into_response())
}

pub fn identifiant(acces: &Value) -> Option<Uuid> {
    acces["id"].as_str().and_then(|id| id.parse().ok())
}

/// Ce que le journal de l'établissement retient d'un accès.
pub fn trace(acces: &Value) -> Value {
    json!({
        "support_access_id": acces["id"],
        "agent_email": acces["agent"]["label"],
        "ticket": acces["ticket"],
        "reason": acces["reason"],
        "scope": acces["scope"],
        "duration_minutes": acces["duration_minutes"],
        "status": acces["status"],
        "expires_at": acces["expires_at"],
    })
}
