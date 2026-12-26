//! Publication d'une évaluation : verrouillage des notes, familles prévenues et
//! résultats mis à jour (US-11-04). Ce que les familles en voient se règle à part
//! ([`crate::visibilite`]).

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use kernel::texte::nom_affiche;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_des_eleves};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{CoursModifiables, EvaluationCiblee, Usage};
use crate::calcul::Nature;
use crate::dossier;
use crate::erreurs::{NOTE_PUBLIEE, PERIODE_VERROUILLEE};
use crate::evaluations::relire;

#[derive(Default, Deserialize)]
struct Publication {
    /// Publier malgré des notes manquantes : elles restent signalées.
    #[serde(default)]
    accept_missing: bool,
    /// `false` : la note entre au bulletin, mais les familles ne la voient pas
    /// encore. Absent : elles la voient, comme toujours.
    visible_to_families: Option<bool>,
    version: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct EleveSansNote {
    enrollment_id: Uuid,
    student_id: Uuid,
    matricule: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
}

/// `POST /assessment/evaluations/{id}/publish` : verrouille les notes, les rend
/// visibles aux familles et met à jour les résultats du cours.
pub async fn publier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    corps: Bytes,
) -> Resultat {
    let demande: Publication = if corps.is_empty() {
        Publication::default()
    } else {
        serde_json::from_slice(&corps).map_err(|_| {
            ErreurApi::validation(vec![
                "accept_missing et visible_to_families : vrai ou faux est attendu.".into(),
            ])
        })?
    };
    let visible = demande.visible_to_families.unwrap_or(true);
    let mut op = acteur.ouvrir(&etat, "grade.publish").await?;
    let evaluation = EvaluationCiblee::charger(&mut op, id, Usage::Modification).await?;
    evaluation.exiger_ecriture(&mut op, "grade.publish").await?;
    if evaluation.publiee() {
        return Err(ErreurApi::conflit(
            NOTE_PUBLIEE,
            "Cette évaluation est déjà publiée.",
        ));
    }
    if demande
        .version
        .is_some_and(|version| version != evaluation.version)
    {
        return Err(ErreurApi::version_perimee());
    }
    // La saisie peut être close au moment de publier ; pas une période
    // verrouillée, dont les bulletins sont déjà publiés.
    if evaluation.year_status != "active"
        || !["open", "closed"].contains(&evaluation.period_status.as_str())
        || evaluation.parent_status.as_deref() == Some("locked")
    {
        return Err(ErreurApi::regle(
            PERIODE_VERROUILLEE,
            "Cette période n'accepte pas de publication de notes.",
        ));
    }

    let tenant = acteur.tenant_id();
    let manquants: Vec<EleveSansNote> = if evaluation.kind == Nature::Repechage.code() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT i.id AS enrollment_id, s.id AS student_id, s.matricule, p.last_name,
                    p.middle_name, p.first_name
             FROM enrollments i
             JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
             JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
             LEFT JOIN marks n ON n.tenant_id = i.tenant_id AND n.enrollment_id = i.id
                  AND n.evaluation_id = $3
             LEFT JOIN LATERAL (
                 SELECT max(h.start_date) AS entree FROM enrollment_class_history h
                 WHERE h.tenant_id = i.tenant_id AND h.enrollment_id = i.id
                   AND h.class_id = i.class_id) h ON true
             WHERE i.tenant_id = $1 AND i.class_id = $2 AND i.status = 'active'
               AND n.score IS NULL AND n.is_absent IS NOT TRUE
               AND coalesce(h.entree, i.enrollment_date) <= $4
             ORDER BY p.search_name, s.matricule",
        )
        .bind(tenant)
        .bind(evaluation.class_id)
        .bind(id)
        .bind(evaluation.evaluation_date)
        .fetch_all(&mut *op)
        .await?
    };
    let (saisies, absences): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE score IS NOT NULL OR is_absent),
                count(*) FILTER (WHERE is_absent)
         FROM marks WHERE tenant_id = $1 AND evaluation_id = $2",
    )
    .bind(tenant)
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if saisies == 0 {
        return Err(ErreurApi::regle(
            "NO_MARKS",
            "Aucune note n'est saisie : il n'y a rien à publier.",
        ));
    }
    if !manquants.is_empty() && !demande.accept_missing {
        let eleves: Vec<Value> = manquants
            .iter()
            .map(|eleve| {
                json!({
                    "enrollment_id": eleve.enrollment_id,
                    "student": {
                        "id": eleve.student_id, "matricule": eleve.matricule,
                        "display_name": nom_affiche(
                            &eleve.last_name, eleve.middle_name.as_deref(), &eleve.first_name),
                    },
                })
            })
            .collect();
        return Err(ErreurApi::regle(
            "MARKS_MISSING",
            format!(
                "{} élève(s) sans note ni absence. Complétez la saisie, ou confirmez la publication : ces notes resteront signalées comme manquantes, sans compter pour zéro.",
                manquants.len()
            ),
        )
        .avec_donnees(json!({ "missing": eleves })));
    }

    // Chaque note manquante reçoit une ligne : elle pourra être complétée plus
    // tard par une correction motivée et historisée.
    let inscriptions: Vec<Uuid> = manquants.iter().map(|eleve| eleve.enrollment_id).collect();
    sqlx::query(
        "INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, entered_by)
         SELECT gen_random_uuid(), $1, $2, x.inscription, $4
         FROM unnest($3::uuid[]) AS x(inscription)
         ON CONFLICT (tenant_id, evaluation_id, enrollment_id) DO NOTHING",
    )
    .bind(tenant)
    .bind(id)
    .bind(&inscriptions)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE marks SET status = 'published', published_at = now(), updated_at = now(),
                version = version + 1
         WHERE tenant_id = $1 AND evaluation_id = $2",
    )
    .bind(tenant)
    .bind(id)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE evaluations SET status = 'published', published_at = now(), published_by = $3,
                hidden_at = CASE WHEN $4 THEN NULL ELSE now() END,
                hidden_by = CASE WHEN $4 THEN NULL ELSE $3 END,
                updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(acteur.user_id())
    .bind(visible)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "evaluation.published",
        "evaluation",
        Some(id),
        Some(&json!({ "status": evaluation.status })),
        Some(&json!({
            "status": "published", "title": evaluation.title, "subject": evaluation.subject_name,
            "class": evaluation.class_name, "entered": saisies, "absent": absences,
            "missing": manquants.len(), "visible_to_families": visible,
        })),
    )
    .await?;
    if visible {
        prevenir_familles(&mut op, &evaluation).await?;
    }
    dossier::actualiser_cours(&mut op, &evaluation).await?;

    let modifiables = CoursModifiables::charger(&mut op, "grade.update").await?;
    let publiee = relire(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(publiee.json(&modifiables)).into_response())
}

/// Les familles apprennent qu'une note est disponible, jamais sa valeur : elle
/// se lit dans l'application, après contrôle des droits.
pub async fn prevenir_familles(
    op: &mut Operation<'_>,
    evaluation: &EvaluationCiblee,
) -> Result<(), ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i.student_id
         FROM marks n
         JOIN enrollments i ON i.tenant_id = n.tenant_id AND i.id = n.enrollment_id
         WHERE n.tenant_id = $1 AND n.evaluation_id = $2 AND (n.score IS NOT NULL OR n.is_absent)",
    )
    .bind(tenant)
    .bind(evaluation.id)
    .fetch_all(&mut **op)
    .await?;
    let comptes = comptes_des_eleves(op, tenant, &eleves).await?;
    op.notifier(
        &comptes,
        &Notification {
            type_code: "evaluation.published",
            titre: "Notes publiées",
            corps: &format!(
                "{} : les notes de « {} » sont disponibles.",
                evaluation.subject_name, evaluation.title
            ),
            lien: Some("/famille"),
            donnees: json!({
                "evaluation_id": evaluation.id, "class_id": evaluation.class_id,
                "period_id": evaluation.period_id,
            }),
        },
    )
    .await?;
    Ok(())
}
