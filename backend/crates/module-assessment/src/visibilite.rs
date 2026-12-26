//! Ce que les familles voient d'une évaluation publiée (FR-EXM-003).
//!
//! « Comptée » et « visible » sont deux choses : masquée, une évaluation reste
//! verrouillée et entre toujours aux résultats et au bulletin. Seules les familles ne
//! la lisent plus.

use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{CoursModifiables, EvaluationCiblee, Usage};
use crate::erreurs::PERIODE_VERROUILLEE;
use crate::evaluations::relire;
use crate::notes::motif;
use crate::publication::prevenir_familles;

#[derive(Deserialize)]
pub struct Masquage {
    reason: String,
    version: i64,
}

#[derive(Deserialize)]
pub struct Affichage {
    version: i64,
}

/// Évaluation publiée d'une année en cours, réservée à qui publie ses notes.
async fn publiee(
    op: &mut Operation<'_>,
    id: Uuid,
    version: i64,
) -> Result<EvaluationCiblee, ErreurApi> {
    let evaluation = EvaluationCiblee::charger(op, id, Usage::Modification).await?;
    evaluation.exiger_ecriture(op, "grade.publish").await?;
    if !evaluation.publiee() {
        return Err(ErreurApi::conflit(
            "EVALUATION_NOT_PUBLISHED",
            "Cette évaluation n'est pas publiée : les familles ne la voient pas.",
        ));
    }
    if version != evaluation.version {
        return Err(ErreurApi::version_perimee());
    }
    if evaluation.year_status != "active" {
        return Err(ErreurApi::regle(
            PERIODE_VERROUILLEE,
            "L'année scolaire n'est pas active : ses notes ne changent plus.",
        ));
    }
    Ok(evaluation)
}

fn trace(evaluation: &EvaluationCiblee, visible: bool, raison: Option<&str>) -> Value {
    json!({
        "visible_to_families": visible, "reason": raison, "title": evaluation.title,
        "subject": evaluation.subject_name, "class": evaluation.class_name,
    })
}

async fn repondre(mut op: Operation<'_>, id: Uuid) -> Resultat {
    let modifiables = CoursModifiables::charger(&mut op, "grade.update").await?;
    let evaluation = relire(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(evaluation.json(&modifiables)).into_response())
}

/// `POST /assessment/evaluations/{id}/hide` : retire les notes aux familles, avec un
/// motif. Refusé si un bulletin publié s'en sert : la famille tient déjà le résultat.
pub async fn masquer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(demande): Corps<Masquage>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.publish").await?;
    let evaluation = publiee(&mut op, id, demande.version).await?;
    let raison = motif(&demande.reason, "expliquez pourquoi les masquer")?;
    if evaluation.hidden_at.is_some() {
        return Err(ErreurApi::conflit(
            "EVALUATION_ALREADY_HIDDEN",
            "Ces notes sont déjà masquées aux familles.",
        ));
    }
    let bulletins: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM report_cards b
         WHERE b.tenant_id = $1 AND b.status = 'published'
           AND (b.period_id IS NULL OR b.period_id = $3 OR b.period_id = $4)
           AND EXISTS (SELECT 1 FROM marks n
                       WHERE n.tenant_id = b.tenant_id AND n.evaluation_id = $2
                         AND n.enrollment_id = b.enrollment_id
                         AND (n.score IS NOT NULL OR n.is_absent))",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(evaluation.period_id)
    .bind(evaluation.parent_period_id)
    .fetch_one(&mut *op)
    .await?;
    if bulletins > 0 {
        return Err(ErreurApi::conflit(
            "EVALUATION_IN_REPORT_CARDS",
            format!(
                "{} : ces notes ne se masquent plus. Corrigez une note, puis le bulletin par un avenant.",
                if bulletins > 1 {
                    format!("{bulletins} bulletins publiés s'en servent")
                } else {
                    "Un bulletin publié s'en sert".to_string()
                }
            ),
        )
        .avec_donnees(json!({ "report_cards": bulletins })));
    }
    sqlx::query(
        "UPDATE evaluations SET hidden_at = now(), hidden_by = $3, hidden_reason = $4,
                updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .bind(&raison)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "evaluation.hidden",
        "evaluation",
        Some(id),
        Some(&json!({ "visible_to_families": true })),
        Some(&trace(&evaluation, false, Some(&raison))),
    )
    .await?;
    repondre(op, id).await
}

/// `POST /assessment/evaluations/{id}/show` : montre les notes aux familles, qui en
/// sont prévenues.
pub async fn montrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(demande): Corps<Affichage>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.publish").await?;
    let evaluation = publiee(&mut op, id, demande.version).await?;
    if evaluation.hidden_at.is_none() {
        return Err(ErreurApi::conflit(
            "EVALUATION_ALREADY_VISIBLE",
            "Les familles voient déjà ces notes.",
        ));
    }
    sqlx::query(
        "UPDATE evaluations SET hidden_at = NULL, hidden_by = NULL, hidden_reason = NULL,
                updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "evaluation.shown",
        "evaluation",
        Some(id),
        Some(&json!({ "visible_to_families": false })),
        Some(&trace(&evaluation, true, None)),
    )
    .await?;
    prevenir_familles(&mut op, &evaluation).await?;
    repondre(op, id).await
}
