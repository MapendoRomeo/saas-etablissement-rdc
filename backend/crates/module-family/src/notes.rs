//! `GET /family/children/{id}/marks` : notes publiées d'une année, par
//! matière, sauf celles que l'école masque aux familles.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use chrono::NaiveDate;
use kernel::texte::nom_affiche;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Resultat};
use uuid::Uuid;

use crate::acces;
use crate::reponse::json_validable;

#[derive(sqlx::FromRow)]
struct Note {
    id: Uuid,
    title: String,
    evaluation_date: NaiveDate,
    max_score: Decimal,
    period_id: Uuid,
    category_id: Uuid,
    category_name: String,
    category_kind: String,
    score: Option<Decimal>,
    is_absent: bool,
    comment: Option<String>,
    subject_id: Uuid,
    subject_name: String,
    coefficient: Decimal,
    teacher_id: Option<Uuid>,
    teacher_last_name: Option<String>,
    teacher_middle_name: Option<String>,
    teacher_first_name: Option<String>,
}

impl Note {
    fn evaluation(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "category": {
                "id": self.category_id, "name": self.category_name, "kind": self.category_kind,
            },
            "period_id": self.period_id,
            "date": self.evaluation_date,
            "score": self.score,
            "max_score": self.max_score,
            "is_absent": self.is_absent,
            "comment": self.comment,
        })
    }

    fn enseignant(&self) -> Value {
        match (
            &self.teacher_id,
            &self.teacher_last_name,
            &self.teacher_first_name,
        ) {
            (Some(id), Some(nom), Some(prenom)) => json!({
                "id": id,
                "display_name": nom_affiche(nom, self.teacher_middle_name.as_deref(), prenom),
            }),
            _ => Value::Null,
        }
    }
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(eleve): Path<String>,
    Query(filtres): Query<HashMap<String, String>>,
    entetes: HeaderMap,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let dossier = acces::exiger(&mut op, &eleve).await?;
    let tenant_id = acteur.tenant_id();

    // Une période désigne son année : les années passées restent consultables.
    let periode = match filtres.get("period_id").filter(|texte| !texte.is_empty()) {
        None => None,
        Some(texte) => {
            let id = Uuid::parse_str(texte).map_err(|_| {
                ErreurApi::validation(vec!["period_id : identifiant invalide.".into()])
            })?;
            let annee: Option<Uuid> = sqlx::query_scalar(
                "SELECT academic_year_id FROM academic_periods WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant_id)
            .bind(id)
            .fetch_optional(&mut *op)
            .await?;
            Some((
                id,
                annee.ok_or_else(|| ErreurApi::introuvable("Période introuvable."))?,
            ))
        }
    };
    let annee = periode.map_or(dossier.annee, |(_, annee)| Some(annee));

    let periodes: Vec<(Uuid, String, String, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT id, name, status, parent_period_id, period_type
         FROM academic_periods
         WHERE tenant_id = $1 AND academic_year_id = $2
         ORDER BY start_date, parent_period_id IS NOT NULL, sequence",
    )
    .bind(tenant_id)
    .bind(annee)
    .fetch_all(&mut *op)
    .await?;

    // Après un changement de classe, une matière garde une seule ligne : la
    // note la plus récente porte le coefficient et l'enseignant affichés.
    let notes: Vec<Note> = sqlx::query_as(
        "SELECT v.id, v.title, v.evaluation_date, v.max_score, v.period_id,
                k.id AS category_id, k.name AS category_name, k.kind AS category_kind,
                m.score, m.is_absent, m.comment,
                su.id AS subject_id, su.name AS subject_name,
                coalesce(cs.coefficient_override, o.coefficient) AS coefficient,
                t.id AS teacher_id, tp.last_name AS teacher_last_name,
                tp.middle_name AS teacher_middle_name, tp.first_name AS teacher_first_name
         FROM enrollments e
         JOIN marks m
           ON m.tenant_id = e.tenant_id AND m.enrollment_id = e.id
          AND m.status IN ('published', 'corrected')
         JOIN evaluations v
           ON v.tenant_id = m.tenant_id AND v.id = m.evaluation_id AND v.status = 'published'
          AND v.hidden_at IS NULL
         JOIN academic_periods pe ON pe.tenant_id = v.tenant_id AND pe.id = v.period_id
         JOIN evaluation_categories k ON k.tenant_id = v.tenant_id AND k.id = v.category_id
         JOIN class_subjects cs ON cs.tenant_id = v.tenant_id AND cs.id = v.class_subject_id
         JOIN subject_offerings o
           ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects su ON su.tenant_id = o.tenant_id AND su.id = o.subject_id
         LEFT JOIN teaching_assignments ta
           ON ta.tenant_id = cs.tenant_id AND ta.class_subject_id = cs.id AND ta.status = 'active'
         LEFT JOIN teachers t ON t.tenant_id = ta.tenant_id AND t.id = ta.teacher_id
         LEFT JOIN persons tp ON tp.tenant_id = t.tenant_id AND tp.id = t.person_id
         WHERE e.tenant_id = $1 AND e.student_id = $2 AND e.status <> 'draft'
           AND v.academic_year_id = $3
           AND ($4::uuid IS NULL OR v.period_id = $4 OR pe.parent_period_id = $4)
         ORDER BY su.name, su.id, v.evaluation_date DESC, v.id DESC",
    )
    .bind(tenant_id)
    .bind(dossier.eleve)
    .bind(annee)
    .bind(periode.map(|(id, _)| id))
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    let matieres: Vec<Value> = notes
        .chunk_by(|gauche, droite| gauche.subject_id == droite.subject_id)
        .map(|notes| {
            let recente = &notes[0];
            json!({
                "subject": { "id": recente.subject_id, "name": recente.subject_name },
                "coefficient": recente.coefficient,
                "teacher": recente.enseignant(),
                "evaluations": notes.iter().map(Note::evaluation).collect::<Vec<_>>(),
            })
        })
        .collect();
    json_validable(
        &entetes,
        &json!({
            "periods": periodes.iter().map(|(id, name, status, parent, kind)| json!({
                "id": id, "name": name, "status": status, "parent_period_id": parent,
                "period_type": kind,
            })).collect::<Vec<_>>(),
            "subjects": matieres,
        }),
    )
}
