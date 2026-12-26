//! Abonnements vus de la plateforme (US-05-04) : souscription, changement
//! d'offre, modules ouverts, décisions et historique.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use socle::{
    Acteur, AppState, Corps, ErreurApi, Pagination, PaginationLarge, Resultat, contient_les_mots,
    mots_recherche,
};
use uuid::Uuid;

use crate::acces::{Cible, OperationPlateforme};
use crate::echeances::consigner;
use crate::modules;
use crate::saisie::Anomalies;

const LECTURE: &[&str] = &["saas.subscription.read", "saas.subscription.manage"];
const GESTION: &[&str] = &["saas.subscription.manage"];
const STATUTS: &[&str] = &[
    "open",
    "all",
    "trial",
    "active",
    "past_due",
    "suspended",
    "cancelled",
    "expired",
];
const TRANSITIONS: &[&str] = &["activate", "suspend", "reactivate", "cancel", "resume"];
const TRIS: &[&str] = &["tenant", "plan", "students", "period_end"];

#[derive(Debug, Deserialize)]
pub struct Filtres {
    status: Option<String>,
    alert: Option<String>,
    q: Option<String>,
    sort: Option<String>,
}

/// Liste paginée, abonnements en cours par défaut, échéance la plus proche en
/// tête ; `summary` porte les compteurs d'alerte de la plateforme.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, LECTURE).await?;
    let mut anomalies = Anomalies::default();
    let statut = non_vide(filtres.status.as_deref());
    anomalies.exiger(
        statut.is_none_or(|statut| STATUTS.contains(&statut)),
        "status",
        "statut d'abonnement inconnu.",
    );
    let alerte = non_vide(filtres.alert.as_deref());
    anomalies.exiger(
        alerte.is_none_or(|alerte| alerte == "due_soon"),
        "alert",
        "alerte inconnue.",
    );
    let tri = anomalies.tri(filtres.sort.as_deref(), TRIS);
    anomalies.verifier()?;
    let mut corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_lister_abonnements($1, $2, $3, $4, $5, $6, $7)")
                .bind(acteur.user_id())
                .bind(statut)
                .bind(alerte)
                .bind(non_vide(filtres.q.as_deref()))
                .bind(tri)
                .bind(pagination.limite())
                .bind(pagination.decalage()),
        )
        .await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Recherche {
    /// Mots du nom ou du code.
    q: Option<String>,
}

/// Établissements non archivés sans abonnement en cours, par nom.
pub async fn sans_abonnement(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(recherche): Query<Recherche>,
    Query(pagination): Query<PaginationLarge>,
) -> Resultat {
    let pagination = Pagination::from(pagination);
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, LECTURE).await?;
    let mut corps: Value = op
        .appeler(
            sqlx::query_scalar(concat!(
                "WITH trouves AS MATERIALIZED (
                     SELECT e, e ->> 'name' AS nom, e ->> 'id' AS id
                       FROM jsonb_array_elements(
                                saas_etablissements_sans_abonnement($1) -> 'items') e
                      WHERE ",
                contient_les_mots!("(e ->> 'name') || ' ' || (e ->> 'code')", "$2"),
                "),
                 choisis AS (SELECT * FROM trouves ORDER BY nom, id LIMIT $3 OFFSET $4)
                 SELECT jsonb_build_object(
                     'items', (SELECT coalesce(jsonb_agg(e ORDER BY nom, id), '[]') FROM choisis),
                     'total', (SELECT count(*) FROM trouves))"
            ))
            .bind(acteur.user_id())
            .bind(mots_recherche(recherche.q.as_deref()))
            .bind(pagination.limite())
            .bind(pagination.decalage()),
        )
        .await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, LECTURE).await?;
    let corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_lire_abonnement($1, $2)")
                .bind(acteur.user_id())
                .bind(id),
        )
        .await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Souscription {
    tenant_id: Uuid,
    plan_id: Uuid,
    /// Aujourd'hui par défaut ; une date passée reprend un contrat en cours.
    start_date: Option<NaiveDate>,
    #[serde(default)]
    trial: bool,
    auto_renew: bool,
}

pub async fn souscrire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Souscription>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_pour(
        &etat,
        &acteur,
        GESTION,
        Cible::Etablissement(saisie.tenant_id),
    )
    .await?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_souscrire($1, $2, $3, $4, $5, $6)")
                .bind(acteur.user_id())
                .bind(saisie.tenant_id)
                .bind(saisie.plan_id)
                .bind(saisie.trial)
                .bind(saisie.start_date)
                .bind(saisie.auto_renew),
        )
        .await?;
    conclure(op, resultat, StatusCode::CREATED).await
}

#[derive(Debug, Deserialize)]
pub struct ChangementOffre {
    plan_id: Uuid,
    reason: String,
    version: i64,
}

pub async fn changer_offre(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<ChangementOffre>,
) -> Resultat {
    let mut op =
        OperationPlateforme::ouvrir_pour(&etat, &acteur, GESTION, Cible::Abonnement(id)).await?;
    let motif = motif(&saisie.reason)?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_changer_plan($1, $2, $3, $4, $5)")
                .bind(acteur.user_id())
                .bind(id)
                .bind(saisie.version)
                .bind(saisie.plan_id)
                .bind(motif),
        )
        .await?;
    conclure(op, resultat, StatusCode::OK).await
}

#[derive(Debug, Deserialize)]
pub struct ChangementModules {
    /// Modules facultatifs ouverts ; les modules toujours inclus sont ignorés.
    modules: Vec<String>,
    reason: String,
    version: i64,
}

pub async fn definir_modules(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<ChangementModules>,
) -> Resultat {
    let mut op =
        OperationPlateforme::ouvrir_pour(&etat, &acteur, GESTION, Cible::Abonnement(id)).await?;
    let mut anomalies = Anomalies::default();
    modules::controler(&mut anomalies, &saisie.modules);
    let motif = anomalies.texte("reason", &saisie.reason, 5, 500);
    anomalies.verifier()?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_definir_modules($1, $2, $3, $4, $5)")
                .bind(acteur.user_id())
                .bind(id)
                .bind(saisie.version)
                .bind(saisie.modules)
                .bind(motif),
        )
        .await?;
    conclure(op, resultat, StatusCode::OK).await
}

#[derive(Debug, Deserialize)]
pub struct Decision {
    reason: String,
    version: i64,
    /// Résiliation : aussitôt, au lieu de la fin de la période.
    #[serde(default)]
    immediate: bool,
}

/// `activate`, `suspend`, `reactivate`, `cancel` ou `resume`.
pub async fn transitionner(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path((id, transition)): Path<(Uuid, String)>,
    Corps(saisie): Corps<Decision>,
) -> Resultat {
    if !TRANSITIONS.contains(&transition.as_str()) {
        return Err(ErreurApi::introuvable("Cette action n'existe pas."));
    }
    let mut op =
        OperationPlateforme::ouvrir_pour(&etat, &acteur, GESTION, Cible::Abonnement(id)).await?;
    let motif = motif(&saisie.reason)?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_transitionner_abonnement($1, $2, $3, $4, $5, $6)")
                .bind(acteur.user_id())
                .bind(id)
                .bind(saisie.version)
                .bind(transition)
                .bind(motif)
                .bind(saisie.immediate),
        )
        .await?;
    conclure(op, resultat, StatusCode::OK).await
}

/// Audite et notifie les événements, valide, puis renvoie l'abonnement.
async fn conclure(
    mut op: OperationPlateforme<'_>,
    resultat: Value,
    statut: StatusCode,
) -> Result<Response, ErreurApi> {
    consigner(&mut op, &resultat["events"]).await?;
    op.valider().await?;
    Ok((statut, Json(&resultat["subscription"])).into_response())
}

fn motif(brut: &str) -> Result<String, ErreurApi> {
    let mut anomalies = Anomalies::default();
    let motif = anomalies.texte("reason", brut, 5, 500);
    anomalies.verifier()?;
    Ok(motif)
}

pub fn non_vide(valeur: Option<&str>) -> Option<&str> {
    valeur.map(str::trim).filter(|valeur| !valeur.is_empty())
}

/// Complète une liste `{items, total}` en enveloppe paginée du contrat.
pub fn paginer(corps: &mut Value, pagination: &Pagination) {
    corps["page"] = pagination.page.clamp(1, 1_000_000).into();
    corps["page_size"] = pagination.limite().into();
}
