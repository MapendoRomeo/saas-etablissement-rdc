//! Historique d'un enseignant (FR-TCH-007, FR-TCH-009) : ses affectations passées,
//! présentes et prévues, et ses remplacements, année par année.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Pagination, PaginationLarge, Resultat, page};
use uuid::Uuid;

use crate::affectations::Portee;
use crate::commun::{Filtres, Identifiant};
use crate::enseignants::LECTURE;

#[derive(sqlx::FromRow)]
struct Ligne {
    kind: String,
    id: Uuid,
    year_id: Uuid,
    year_name: String,
    class_id: Uuid,
    class_name: String,
    subject_id: Option<Uuid>,
    subject_name: Option<String>,
    /// Personne remplacée, ou qui remplace.
    other_id: Option<Uuid>,
    other_name: Option<String>,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    status: String,
}

// $1 établissement, $2 enseignant, $3 et $4 classes visibles.
macro_rules! historique {
    ($colonnes:literal, $suite:literal) => {
        concat!(
            "WITH lignes AS (
                 SELECT 'homeroom' AS kind, h.id, h.academic_year_id, h.class_id,
                        NULL::uuid AS class_subject_id, NULL::uuid AS other_id, h.start_date,
                        h.end_date, h.status, h.created_at
                 FROM homeroom_assignments h WHERE h.tenant_id = $1 AND h.teacher_id = $2
                 UNION ALL
                 SELECT 'course', a.id, a.academic_year_id, k.class_id, k.id, NULL, a.start_date,
                        a.end_date, a.status, a.created_at
                 FROM teaching_assignments a
                 JOIN class_subjects k ON k.tenant_id = a.tenant_id AND k.id = a.class_subject_id
                 WHERE a.tenant_id = $1 AND a.teacher_id = $2
                 UNION ALL
                 SELECT CASE WHEN r.substitute_id = $2 THEN 'substitute' ELSE 'replaced' END, r.id,
                        r.academic_year_id, r.class_id, r.class_subject_id,
                        CASE WHEN r.substitute_id = $2 THEN r.replaced_id ELSE r.substitute_id END,
                        r.start_date, r.end_date,
                        CASE r.status WHEN 'active' THEN 'dated' ELSE r.status END, r.created_at
                 FROM assignment_replacements r
                 WHERE r.tenant_id = $1 AND $2 IN (r.substitute_id, r.replaced_id)
             )
             SELECT ",
            $colonnes,
            " FROM lignes l
              JOIN academic_years y ON y.tenant_id = $1 AND y.id = l.academic_year_id
              JOIN classes c ON c.tenant_id = $1 AND c.id = l.class_id
              LEFT JOIN class_subjects k ON k.tenant_id = $1 AND k.id = l.class_subject_id
              LEFT JOIN subject_offerings o ON o.tenant_id = $1 AND o.id = k.subject_offering_id
              LEFT JOIN subjects s ON s.tenant_id = $1 AND s.id = o.subject_id
              LEFT JOIN teachers t ON t.tenant_id = $1 AND t.id = l.other_id
              LEFT JOIN persons p ON p.tenant_id = $1 AND p.id = t.person_id
              WHERE ($3::boolean OR l.class_id = ANY($4::uuid[])) ",
            $suite
        )
    };
}

/// `GET /staff/teachers/{id}/history`
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Filtres(pagination): Filtres<PaginationLarge>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &LECTURE).await?;
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM teachers WHERE tenant_id = $1 AND id = $2)",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if !existe {
        return Err(ErreurApi::introuvable("Enseignant introuvable."));
    }
    let pagination = Pagination::from(pagination);
    let visibles = Portee::charger(&mut op).await?.classes_lisibles();
    let (toutes, classes) = (visibles.is_none(), visibles.unwrap_or_default());
    let total: i64 = sqlx::query_scalar(historique!("count(*)", ""))
        .bind(acteur.tenant_id())
        .bind(id)
        .bind(toutes)
        .bind(&classes)
        .fetch_one(&mut *op)
        .await?;
    let lignes: Vec<Ligne> = sqlx::query_as(historique!(
        "l.kind, l.id, y.id AS year_id, y.name AS year_name, c.id AS class_id,
         c.display_name AS class_name, s.id AS subject_id, s.name AS subject_name, l.other_id,
         concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name) AS other_name,
         l.start_date, l.end_date, l.status",
        "ORDER BY y.start_date DESC, l.start_date DESC, c.display_name, s.name NULLS FIRST,
                  l.created_at DESC, l.id
         LIMIT $5 OFFSET $6"
    ))
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(toutes)
    .bind(&classes)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = lignes
        .iter()
        .map(|ligne| {
            json!({
                "kind": ligne.kind,
                "id": ligne.id,
                "year": { "id": ligne.year_id, "name": ligne.year_name },
                "class": { "id": ligne.class_id, "display_name": ligne.class_name },
                "subject": ligne.subject_id.map(|id| json!({
                    "id": id, "name": ligne.subject_name,
                })),
                "other": ligne.other_id.map(|id| json!({
                    "id": id, "display_name": ligne.other_name,
                })),
                "start_date": ligne.start_date,
                "end_date": ligne.end_date,
                "status": ligne.status,
            })
        })
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}
