//! Cours de l'acteur, leur barème et leurs périodes : point de départ de la
//! création d'une évaluation et de la saisie.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::nom_affiche;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{
    Acteur, AppState, ErreurApi, Operation, Pagination, PaginationLarge, Resultat,
    contient_les_mots, mots_recherche, page,
};
use uuid::Uuid;

use crate::acces::{CoursModifiables, Fenetre, cours_introuvable};
use crate::annee::annee_demandee;
use crate::bareme::{self, BaremeConfigure};
use crate::calcul::Nature;
use crate::erreurs::Echec;

#[derive(sqlx::FromRow)]
pub struct CoursListe {
    pub id: Uuid,
    pub class_id: Uuid,
    class_name: String,
    pub academic_year_id: Uuid,
    grade_id: Uuid,
    section_id: Option<Uuid>,
    subject_id: Uuid,
    subject_name: String,
    coefficient: Decimal,
    is_optional: bool,
    teacher_id: Option<Uuid>,
    teacher_last_name: Option<String>,
    teacher_middle_name: Option<String>,
    teacher_first_name: Option<String>,
    student_count: i64,
}

macro_rules! colonnes_cours {
    () => {
        "SELECT cs.id, c.id AS class_id, c.display_name AS class_name, c.academic_year_id,
                c.grade_id, c.section_id, m.id AS subject_id, m.name AS subject_name,
                coalesce(cs.coefficient_override, o.coefficient) AS coefficient,
                cs.is_optional, t.id AS teacher_id, pe.last_name AS teacher_last_name,
                pe.middle_name AS teacher_middle_name, pe.first_name AS teacher_first_name,
                (SELECT count(*) FROM enrollments i
                 WHERE i.tenant_id = c.tenant_id AND i.class_id = c.id
                   AND i.status IN ('active', 'completed')) AS student_count"
    };
}

macro_rules! cours_actifs {
    () => {
        " FROM class_subjects cs
          JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
          JOIN subject_offerings o
            ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
          JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
          LEFT JOIN teaching_assignments ta ON ta.tenant_id = cs.tenant_id
               AND ta.class_subject_id = cs.id AND ta.status = 'active'
          LEFT JOIN teachers t ON t.tenant_id = ta.tenant_id AND t.id = ta.teacher_id
          LEFT JOIN persons pe ON pe.tenant_id = t.tenant_id AND pe.id = t.person_id
          WHERE cs.tenant_id = $1 AND cs.active "
    };
}

/// Filtre commun au décompte et à la page.
macro_rules! cours_visibles {
    () => {
        concat!(
            cours_actifs!(),
            "AND c.academic_year_id = $2 AND ($3 OR cs.id = ANY($4))
             AND ($5::uuid IS NULL OR c.id = $5) AND c.status <> 'archived'
             AND (NOT $6 OR $7 OR c.id = ANY($8) OR cs.id = ANY($9)) AND ",
            contient_les_mots!("m.name || ' ' || c.display_name", "$10")
        )
    };
}

impl CoursListe {
    pub fn json(&self, creation: &CoursModifiables) -> Value {
        let enseignant = match (
            &self.teacher_id,
            &self.teacher_last_name,
            &self.teacher_first_name,
        ) {
            (Some(id), Some(nom), Some(prenom)) => json!({
                "id": id,
                "display_name": nom_affiche(nom, self.teacher_middle_name.as_deref(), prenom),
            }),
            _ => Value::Null,
        };
        json!({
            "class_subject_id": self.id,
            "class": { "id": self.class_id, "display_name": self.class_name },
            "subject": { "id": self.subject_id, "name": self.subject_name },
            "coefficient": self.coefficient,
            "is_optional": self.is_optional,
            "teacher": enseignant,
            "student_count": self.student_count,
            "can_create": creation.couvre(self.id, self.class_id),
        })
    }
}

#[derive(Deserialize)]
pub struct FiltresCours {
    /// Mots de la matière ou de la classe.
    q: Option<String>,
    year_id: Option<Uuid>,
    class_id: Option<Uuid>,
    /// `true` : seulement les cours où l'acteur peut créer une évaluation.
    can_create: Option<bool>,
}

/// `GET /assessment/courses`.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<FiltresCours>,
    Query(pagination): Query<PaginationLarge>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "exam.read").await?;
    let perimetre = op.perimetre("exam.read").await?;
    let annee = annee_demandee(&mut op, filtres.year_id).await?;
    let creation = CoursModifiables::charger(&mut op, "exam.create").await?;
    let (toutes, classes, cours) = creation.bornes();
    let mots = mots_recherche(filtres.q.as_deref());
    let pagination = Pagination::from(pagination);
    macro_rules! lier {
        ($requete:expr) => {
            $requete
                .bind(acteur.tenant_id())
                .bind(annee)
                .bind(perimetre.complet)
                .bind(&perimetre.cours)
                .bind(filtres.class_id)
                .bind(filtres.can_create.unwrap_or(false))
                .bind(toutes)
                .bind(&classes)
                .bind(&cours)
                .bind(&mots)
        };
    }
    let total: i64 = lier!(sqlx::query_scalar(concat!(
        "SELECT count(*)",
        cours_visibles!()
    )))
    .fetch_one(&mut *op)
    .await?;
    let lignes: Vec<CoursListe> = lier!(sqlx::query_as(concat!(
        colonnes_cours!(),
        cours_visibles!(),
        " ORDER BY c.display_name, m.name, cs.id LIMIT $11 OFFSET $12"
    )))
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = lignes.iter().map(|cours| cours.json(&creation)).collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

/// Cours actif, après contrôle d'accès par l'appelant.
pub async fn charger(op: &mut Operation<'_>, id: Uuid) -> Result<CoursListe, Echec> {
    sqlx::query_as(concat!(
        colonnes_cours!(),
        cours_actifs!(),
        "AND cs.id = $2"
    ))
    .bind(op.acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(cours_introuvable)
}

/// Périodes d'une année, un semestre avant celles qu'il contient.
pub async fn periodes(op: &mut Operation<'_>, annee: Uuid) -> Result<Vec<PeriodeCours>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.name, p.status, p.parent_period_id, p.start_date, p.end_date,
                p.grading_open_at, p.grading_close_at, y.status AS year_status,
                parente.status AS parent_status, now() AS maintenant
         FROM academic_periods p
         JOIN academic_years y ON y.tenant_id = p.tenant_id AND y.id = p.academic_year_id
         LEFT JOIN academic_periods parente
           ON parente.tenant_id = p.tenant_id AND parente.id = p.parent_period_id
         WHERE p.tenant_id = $1 AND p.academic_year_id = $2
         ORDER BY p.start_date, p.parent_period_id IS NOT NULL, p.sequence",
    )
    .bind(op.acteur.tenant_id())
    .bind(annee)
    .fetch_all(&mut **op)
    .await?)
}

/// `GET /assessment/courses/{id}` : le cours, son barème et les périodes de son
/// année, pour préparer une évaluation.
pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "exam.read").await?;
    if !op.perimetre("exam.read").await?.couvre_cours(id) {
        return Err(cours_introuvable().into());
    }
    let cours = charger(&mut op, id).await?;
    let creation = CoursModifiables::charger(&mut op, "exam.create").await?;
    let baremes = bareme::charger(
        &mut op,
        cours.academic_year_id,
        cours.grade_id,
        cours.section_id,
    )
    .await?;
    let periodes = periodes(&mut op, cours.academic_year_id).await?;
    op.valider().await?;
    let mut corps = cours.json(&creation);
    corps["scheme"] =
        bareme::choisir(&baremes, cours.subject_id).map_or(Value::Null, decrire_bareme);
    corps["periods"] = periodes.iter().map(PeriodeCours::json).collect();
    Ok(Json(corps).into_response())
}

fn decrire_bareme(bareme: &BaremeConfigure) -> Value {
    json!({
        "id": bareme.id,
        "pass_threshold": bareme.seuil,
        "remedial_enabled": bareme.repechage.is_some(),
        "categories": bareme.categories.iter()
            .filter(|c| c.nature != Nature::Repechage || bareme.repechage.is_some())
            .map(|c| json!({
                "id": c.id, "code": c.code, "name": c.nom, "kind": c.nature.code(),
                "max_score": c.maximum,
                "period_maxima": c.par_periode.iter()
                    .map(|(periode, maximum)| json!({
                        "period_id": periode, "max_score": maximum,
                    }))
                    .collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>(),
    })
}

#[derive(sqlx::FromRow)]
pub struct PeriodeCours {
    pub id: Uuid,
    name: String,
    status: String,
    pub parent_period_id: Option<Uuid>,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    grading_open_at: Option<DateTime<Utc>>,
    grading_close_at: Option<DateTime<Utc>>,
    year_status: String,
    parent_status: Option<String>,
    maintenant: DateTime<Utc>,
}

impl PeriodeCours {
    #[cfg(test)]
    pub fn essai(id: Uuid, parent: Option<Uuid>, dates: (NaiveDate, NaiveDate)) -> Self {
        Self {
            id,
            name: String::new(),
            status: "open".into(),
            parent_period_id: parent,
            start_date: dates.0,
            end_date: dates.1,
            grading_open_at: None,
            grading_close_at: None,
            year_status: "active".into(),
            parent_status: None,
            maintenant: Utc::now(),
        }
    }

    pub fn json(&self) -> Value {
        let ouverte = Fenetre {
            year_status: &self.year_status,
            period_status: &self.status,
            parent_status: self.parent_status.as_deref(),
            ouverture: self.grading_open_at,
            fermeture: self.grading_close_at,
            maintenant: self.maintenant,
            bulletins_publies: false,
        }
        .periode_ouverte()
        .is_ok();
        json!({
            "id": self.id, "name": self.name, "status": self.status,
            "parent_period_id": self.parent_period_id, "start_date": self.start_date,
            "end_date": self.end_date, "grading_open_at": self.grading_open_at,
            "grading_close_at": self.grading_close_at, "open": ouverte,
        })
    }
}
