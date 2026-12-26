//! Évaluations d'un cours : liste, création, modification et suppression
//! (US-11-02).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::acces::{
    CoursModifiables, EvaluationCiblee, Fenetre, Usage, bulletins_de_la_periode, cours_introuvable,
    evaluation_introuvable, exiger_cours_modifiable,
};
use crate::annee::annee_demandee;
use crate::bareme;
use crate::calcul::Nature;
use crate::erreurs::{Echec, NOTE_HORS_BORNES, NOTE_PUBLIEE};
use crate::saisie::afficher;

const TITRE_MAX: usize = 150;
/// Bornes de `numeric(6,2)`.
const VALEUR_MAX: Decimal = Decimal::from_parts(999_999, 0, 0, false, 2);

#[derive(sqlx::FromRow)]
pub struct Evaluation {
    pub id: Uuid,
    title: String,
    pub class_subject_id: Uuid,
    pub class_id: Uuid,
    class_name: String,
    subject_id: Uuid,
    subject_name: String,
    period_id: Uuid,
    period_name: String,
    period_status: String,
    parent_status: Option<String>,
    year_status: String,
    grading_open_at: Option<DateTime<Utc>>,
    grading_close_at: Option<DateTime<Utc>>,
    maintenant: DateTime<Utc>,
    category_id: Uuid,
    category_name: String,
    kind: String,
    evaluation_date: NaiveDate,
    max_score: Decimal,
    weight: Decimal,
    status: String,
    published_at: Option<DateTime<Utc>>,
    hidden_at: Option<DateTime<Utc>>,
    hidden_reason: Option<String>,
    published_cards: bool,
    version: i64,
    student_count: i64,
    entered_count: i64,
    absent_count: i64,
    missing_count: i64,
}

/// `$1` établissement ; `$choix` filtre et coupe la page, dans l'ordre de `$rang`.
/// Les notes se comptent ensuite, pour les seules évaluations retenues : compter
/// d'abord parcourait toutes les notes de l'année à chaque affichage. Les élèves
/// arrivés après l'évaluation n'ont pas de note manquante ; le repêchage ne concerne
/// que ceux qui le passent.
macro_rules! sql_evaluations {
    ($choix:literal) => {
        sql_evaluations!(
            "row_number() OVER (ORDER BY e.evaluation_date, e.created_at, e.id)",
            $choix
        )
    };
    ($rang:literal, $choix:literal) => {
        concat!(
            "SELECT e.id, e.title, e.class_subject_id, cs.class_id, c.display_name AS class_name,
                    m.id AS subject_id, m.name AS subject_name, e.period_id, p.name AS period_name,
                    p.status AS period_status, parente.status AS parent_status,
                    y.status AS year_status, p.grading_open_at, p.grading_close_at,
                    now() AS maintenant, e.category_id, k.name AS category_name, k.kind,
                    e.evaluation_date, e.max_score, e.weight, e.status, e.published_at, e.version,
                    e.hidden_at, e.hidden_reason,
                    EXISTS (SELECT 1 ",
            bulletins_de_la_periode!(),
            ") AS published_cards,
                    compte.student_count, compte.entered_count, compte.absent_count,
                    compte.missing_count
             FROM (SELECT e.*, ",
            $rang,
            " AS rang
                   FROM evaluations e
                   JOIN class_subjects cs
                     ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
                   JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
                   JOIN subject_offerings o
                     ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
                   JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
                   WHERE e.tenant_id = $1 ",
            $choix,
            ") e
             JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
             JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             JOIN evaluation_categories k ON k.tenant_id = e.tenant_id AND k.id = e.category_id
             JOIN academic_years y ON y.tenant_id = e.tenant_id AND y.id = e.academic_year_id
             JOIN academic_periods p ON p.tenant_id = e.tenant_id AND p.id = e.period_id
             LEFT JOIN academic_periods parente
               ON parente.tenant_id = p.tenant_id AND parente.id = p.parent_period_id
             CROSS JOIN LATERAL (
                 SELECT count(*) AS student_count,
                        count(*) FILTER (WHERE n.score IS NOT NULL OR n.is_absent) AS entered_count,
                        count(*) FILTER (WHERE n.is_absent) AS absent_count,
                        count(*) FILTER (WHERE k.kind <> 'remedial' AND n.score IS NULL
                                           AND n.is_absent IS NOT TRUE
                                           AND coalesce(h.entree, i.enrollment_date)
                                               <= e.evaluation_date) AS missing_count
                 FROM enrollments i
                 LEFT JOIN marks n ON n.tenant_id = i.tenant_id AND n.enrollment_id = i.id
                      AND n.evaluation_id = e.id
                 LEFT JOIN LATERAL (
                     SELECT max(j.start_date) AS entree FROM enrollment_class_history j
                     WHERE j.tenant_id = i.tenant_id AND j.enrollment_id = i.id
                       AND j.class_id = i.class_id) h ON true
                 WHERE i.tenant_id = e.tenant_id AND i.class_id = cs.class_id
                   AND i.status IN ('active', 'completed')) compte
             ORDER BY e.rang"
        )
    };
}

/// Évaluations d'un cours dans ces périodes, de la plus ancienne à la plus récente.
pub async fn du_cours(
    op: &mut Operation<'_>,
    cours: Uuid,
    periodes: &[Uuid],
) -> Result<Vec<Evaluation>, ErreurApi> {
    Ok(sqlx::query_as(sql_evaluations!(
        "AND e.class_subject_id = $2 AND e.period_id = ANY($3)"
    ))
    .bind(op.acteur.tenant_id())
    .bind(cours)
    .bind(periodes)
    .fetch_all(&mut **op)
    .await?)
}

impl Evaluation {
    fn fenetre(&self) -> Fenetre<'_> {
        Fenetre {
            year_status: &self.year_status,
            period_status: &self.period_status,
            parent_status: self.parent_status.as_deref(),
            ouverture: self.grading_open_at,
            fermeture: self.grading_close_at,
            maintenant: self.maintenant,
            bulletins_publies: self.published_cards,
        }
    }

    pub fn publiee(&self) -> bool {
        self.status == "published"
    }

    pub fn date(&self) -> NaiveDate {
        self.evaluation_date
    }

    pub fn periode(&self) -> Uuid {
        self.period_id
    }

    pub fn est_un_repechage(&self) -> bool {
        self.kind == Nature::Repechage.code()
    }

    /// Pourquoi la saisie directe est impossible, ou `None`.
    pub fn verrou(&self, modifiables: &CoursModifiables) -> Option<String> {
        let refus = if self.publiee() {
            Some(Echec::conflit(
                NOTE_PUBLIEE,
                "Notes publiées : une correction se fait note par note, avec un motif.",
            ))
        } else if !modifiables.couvre(self.class_subject_id, self.class_id) {
            Some(modifiables.refus(self.class_subject_id))
        } else {
            self.fenetre().saisie_ouverte().err()
        };
        refus.and_then(|echec| echec.refus().ok().map(|(_, message)| message))
    }

    pub fn json(&self, modifiables: &CoursModifiables) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "class_subject_id": self.class_subject_id,
            "class": { "id": self.class_id, "display_name": self.class_name },
            "subject": { "id": self.subject_id, "name": self.subject_name },
            "period": {
                "id": self.period_id, "name": self.period_name, "status": self.period_status,
            },
            "category": {
                "id": self.category_id, "name": self.category_name, "kind": self.kind,
            },
            "evaluation_date": self.evaluation_date,
            "max_score": self.max_score,
            "weight": self.weight,
            "status": self.status,
            "published_at": self.published_at,
            // Une évaluation publiée compte au bulletin, même masquée aux familles.
            "visible_to_families": self.publiee() && self.hidden_at.is_none(),
            "hidden_at": self.hidden_at,
            "hidden_reason": self.hidden_reason,
            "in_published_report_cards": self.published_cards,
            "entered_count": self.entered_count,
            "absent_count": self.absent_count,
            "missing_count": self.missing_count,
            "student_count": self.student_count,
            "editable": self.verrou(modifiables).is_none(),
            "version": self.version,
        })
    }
}

/// Évaluation complète, après contrôle d'accès par l'appelant.
pub async fn relire(op: &mut Operation<'_>, id: Uuid) -> Result<Evaluation, ErreurApi> {
    sqlx::query_as(sql_evaluations!("AND e.id = $2"))
        .bind(op.acteur.tenant_id())
        .bind(id)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| evaluation_introuvable().into())
}

#[derive(Deserialize)]
pub struct Filtres {
    class_subject_id: Option<Uuid>,
    class_id: Option<Uuid>,
    period_id: Option<Uuid>,
    /// `open`, `published`, ou `hidden` : publiée, mais masquée aux familles.
    status: Option<String>,
    year_id: Option<Uuid>,
    /// `date`, `title`, `subject` ou `max`, précédé de `-` pour l'ordre inverse.
    sort: Option<String>,
}

/// `GET /assessment/evaluations` : la plus récente d'abord, dans le périmètre.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "exam.read").await?;
    let perimetre = op.perimetre("exam.read").await?;
    // Un cours ou une période désigne déjà son année.
    let annee = if filtres.class_subject_id.or(filtres.period_id).is_some() {
        filtres.year_id
    } else {
        Some(annee_demandee(&mut op, filtres.year_id).await?)
    };
    let modifiables = CoursModifiables::charger(&mut op, "grade.update").await?;
    let evaluations: Vec<Evaluation> = sqlx::query_as(sql_evaluations!(
        "row_number() OVER (ORDER BY
             CASE $11 WHEN 'title' THEN lower(e.title)
                      WHEN 'subject' THEN m.name || ' ' || c.display_name END ASC NULLS LAST,
             CASE $11 WHEN '-title' THEN lower(e.title)
                      WHEN '-subject' THEN m.name || ' ' || c.display_name END DESC NULLS LAST,
             CASE $11 WHEN 'max' THEN e.max_score END ASC NULLS LAST,
             CASE $11 WHEN '-max' THEN e.max_score END DESC NULLS LAST,
             CASE $11 WHEN 'date' THEN e.evaluation_date END ASC NULLS LAST,
             e.evaluation_date DESC, e.created_at DESC, e.id)",
        "AND ($2 OR e.class_subject_id = ANY($3))
         AND ($4::uuid IS NULL OR e.class_subject_id = $4)
         AND ($5::uuid IS NULL OR cs.class_id = $5)
         AND ($6::uuid IS NULL OR e.period_id = $6)
         AND ($7::text IS NULL OR e.status = $7
              OR ($7 = 'hidden' AND e.hidden_at IS NOT NULL))
         AND ($8::uuid IS NULL OR e.academic_year_id = $8)
         ORDER BY rang LIMIT $9 OFFSET $10"
    ))
    .bind(acteur.tenant_id())
    .bind(perimetre.complet)
    .bind(&perimetre.cours)
    .bind(filtres.class_subject_id)
    .bind(filtres.class_id)
    .bind(filtres.period_id)
    .bind(&filtres.status)
    .bind(annee)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .bind(filtres.sort.unwrap_or_default())
    .fetch_all(&mut *op)
    .await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*)
         FROM evaluations e
         JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
         WHERE e.tenant_id = $1 AND ($2 OR e.class_subject_id = ANY($3))
           AND ($4::uuid IS NULL OR e.class_subject_id = $4)
           AND ($5::uuid IS NULL OR cs.class_id = $5)
           AND ($6::uuid IS NULL OR e.period_id = $6)
           AND ($7::text IS NULL OR e.status = $7
                OR ($7 = 'hidden' AND e.hidden_at IS NOT NULL))
           AND ($8::uuid IS NULL OR e.academic_year_id = $8)",
    )
    .bind(acteur.tenant_id())
    .bind(perimetre.complet)
    .bind(&perimetre.cours)
    .bind(filtres.class_subject_id)
    .bind(filtres.class_id)
    .bind(filtres.period_id)
    .bind(&filtres.status)
    .bind(annee)
    .fetch_one(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = evaluations
        .iter()
        .map(|evaluation| evaluation.json(&modifiables))
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "exam.read").await?;
    let evaluation = relire(&mut op, id).await?;
    if !op
        .perimetre("exam.read")
        .await?
        .couvre_cours(evaluation.class_subject_id)
    {
        return Err(evaluation_introuvable().into());
    }
    let modifiables = CoursModifiables::charger(&mut op, "grade.update").await?;
    op.valider().await?;
    Ok(Json(evaluation.json(&modifiables)).into_response())
}

/// Cours visé par une évaluation.
#[derive(sqlx::FromRow)]
struct Cours {
    id: Uuid,
    active: bool,
    class_id: Uuid,
    class_name: String,
    class_status: String,
    academic_year_id: Uuid,
    grade_id: Uuid,
    section_id: Option<Uuid>,
    subject_id: Uuid,
    subject_name: String,
}

async fn cours(op: &mut Operation<'_>, id: Uuid) -> Result<Cours, Echec> {
    sqlx::query_as(
        "SELECT cs.id, cs.active, c.id AS class_id, c.display_name AS class_name,
                c.status AS class_status, c.academic_year_id, c.grade_id, c.section_id,
                m.id AS subject_id, m.name AS subject_name
         FROM class_subjects cs
         JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
         JOIN subject_offerings o ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
         JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
         WHERE cs.tenant_id = $1 AND cs.id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(cours_introuvable)
}

#[derive(sqlx::FromRow)]
struct Periode {
    name: String,
    academic_year_id: Uuid,
    start_date: NaiveDate,
    end_date: NaiveDate,
    status: String,
    parent_status: Option<String>,
    year_status: String,
    grading_open_at: Option<DateTime<Utc>>,
    grading_close_at: Option<DateTime<Utc>>,
    maintenant: DateTime<Utc>,
    a_des_periodes: bool,
    published_cards: bool,
}

async fn periode(op: &mut Operation<'_>, id: Uuid, classe: Uuid) -> Result<Option<Periode>, Echec> {
    Ok(sqlx::query_as(concat!(
        "SELECT p.name, p.academic_year_id, p.start_date, p.end_date, p.status,
                parente.status AS parent_status, y.status AS year_status, p.grading_open_at,
                p.grading_close_at, now() AS maintenant,
                EXISTS (SELECT 1 FROM academic_periods f
                        WHERE f.tenant_id = p.tenant_id AND f.parent_period_id = p.id)
                    AS a_des_periodes,
                EXISTS (SELECT 1 ",
        bulletins_de_la_periode!(),
        ") AS published_cards
         FROM academic_periods p
         JOIN academic_years y ON y.tenant_id = p.tenant_id AND y.id = p.academic_year_id
         LEFT JOIN academic_periods parente
           ON parente.tenant_id = p.tenant_id AND parente.id = p.parent_period_id
         CROSS JOIN (SELECT $3::uuid AS class_id) cs
         WHERE p.tenant_id = $1 AND p.id = $2"
    ))
    .bind(op.acteur.tenant_id())
    .bind(id)
    .bind(classe)
    .fetch_optional(&mut **op)
    .await?)
}

/// Valeurs d'une évaluation, communes à la création et à la modification.
struct Valeurs {
    titre: String,
    periode: Uuid,
    categorie: Uuid,
    date: NaiveDate,
    maximum: Decimal,
    poids: Decimal,
}

fn jour(date: NaiveDate) -> String {
    date.format("%d/%m/%Y").to_string()
}

fn valeur_valide(valeur: Decimal) -> bool {
    valeur > Decimal::ZERO && valeur <= VALEUR_MAX && valeur.normalize().scale() <= 2
}

/// Contrôle les valeurs contre la période et le barème du cours. Toutes les
/// erreurs de saisie sont rendues ensemble ; les règles métier ensuite.
async fn controler(op: &mut Operation<'_>, cours: &Cours, valeurs: &Valeurs) -> Result<(), Echec> {
    let mut erreurs = Vec::new();
    if valeurs.titre.is_empty() || valeurs.titre.chars().count() > TITRE_MAX {
        erreurs.push(format!(
            "title : indiquez un titre de {TITRE_MAX} caractères au plus."
        ));
    }
    if !valeur_valide(valeurs.maximum) {
        erreurs.push(
            "max_score : indiquez un maximum supérieur à zéro, avec deux décimales au plus."
                .to_string(),
        );
    }
    if !valeur_valide(valeurs.poids) {
        erreurs.push(
            "weight : indiquez un poids supérieur à zéro, avec deux décimales au plus.".to_string(),
        );
    }
    let periode = periode(op, valeurs.periode, cours.class_id)
        .await?
        .filter(|periode| periode.academic_year_id == cours.academic_year_id);
    match &periode {
        None => erreurs
            .push("period_id : cette période n'appartient pas à l'année de la classe.".to_string()),
        Some(periode) if valeurs.date < periode.start_date || valeurs.date > periode.end_date => {
            erreurs.push(format!(
                "evaluation_date : choisissez une date entre le {} et le {} ({}).",
                jour(periode.start_date),
                jour(periode.end_date),
                periode.name
            ));
        }
        Some(_) => {}
    }
    let categorie: Option<(String, bool)> = sqlx::query_as(
        "SELECT kind, active FROM evaluation_categories
         WHERE tenant_id = $1 AND id = $2 AND academic_year_id = $3",
    )
    .bind(op.acteur.tenant_id())
    .bind(valeurs.categorie)
    .bind(cours.academic_year_id)
    .fetch_optional(&mut **op)
    .await?;
    let nature = match &categorie {
        Some((nature, true)) => Nature::lire(nature),
        _ => {
            erreurs.push("category_id : choisissez une catégorie active de l'année.".to_string());
            None
        }
    };
    if nature == Some(Nature::Continu) && periode.as_ref().is_some_and(|p| p.a_des_periodes) {
        erreurs.push(
            "period_id : choisissez une période à l'intérieur : les travaux journaliers s'y rattachent."
                .to_string(),
        );
    }
    let (Some(periode), Some(nature)) = (periode, nature) else {
        return Err(Echec::Saisie(erreurs));
    };
    if !erreurs.is_empty() {
        return Err(Echec::Saisie(erreurs));
    }
    Fenetre {
        year_status: &periode.year_status,
        period_status: &periode.status,
        parent_status: periode.parent_status.as_deref(),
        ouverture: periode.grading_open_at,
        fermeture: periode.grading_close_at,
        maintenant: periode.maintenant,
        bulletins_publies: periode.published_cards,
    }
    .periode_ouverte()?;
    verifier_bareme(op, cours, valeurs.categorie, nature).await
}

/// Une évaluation n'a de sens que si le barème sait la ramener au bulletin.
async fn verifier_bareme(
    op: &mut Operation<'_>,
    cours: &Cours,
    categorie: Uuid,
    nature: Nature,
) -> Result<(), Echec> {
    let baremes =
        bareme::charger(op, cours.academic_year_id, cours.grade_id, cours.section_id).await?;
    let Some(bareme) = bareme::choisir(&baremes, cours.subject_id) else {
        return Err(Echec::regle(
            "SCHEME_MISSING",
            "Aucun barème n'est configuré pour cette classe. La direction le définit dans Configuration, Notation.",
        ));
    };
    if nature == Nature::Repechage && bareme.repechage.is_none() {
        return Err(Echec::regle(
            "REMEDIAL_DISABLED",
            "Le repêchage n'est pas activé dans le barème de cette classe.",
        ));
    }
    if bareme.categorie(categorie).is_none() {
        return Err(Echec::regle(
            "CATEGORY_NOT_IN_SCHEME",
            "Cette catégorie n'a pas de maximum dans le barème de cette classe.",
        ));
    }
    Ok(())
}

/// Exige l'écriture dans un cours : `404` hors périmètre, `403` si l'acteur ne
/// fait que le consulter.
async fn exiger_cours(
    op: &mut Operation<'_>,
    cours: &Cours,
    permission: &str,
) -> Result<(), Echec> {
    exiger_cours_modifiable(
        op,
        permission,
        (cours.id, cours.class_id),
        cours_introuvable,
    )
    .await?;
    if !cours.active || cours.class_status == "archived" {
        return Err(Echec::regle(
            "COURSE_INACTIVE",
            "Ce cours n'est plus actif : aucune évaluation ne peut y être ajoutée.",
        ));
    }
    Ok(())
}

fn trace(cours: &str, classe: &str, valeurs: &Valeurs) -> Value {
    json!({
        "title": valeurs.titre, "subject": cours, "class": classe,
        "period_id": valeurs.periode, "category_id": valeurs.categorie,
        "evaluation_date": valeurs.date, "max_score": valeurs.maximum, "weight": valeurs.poids,
    })
}

#[derive(Deserialize)]
pub struct Creation {
    title: String,
    class_subject_id: Uuid,
    period_id: Uuid,
    category_id: Uuid,
    evaluation_date: NaiveDate,
    max_score: Decimal,
    weight: Option<Decimal>,
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Creation>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "exam.create").await?;
    let cours = cours(&mut op, saisie.class_subject_id).await?;
    exiger_cours(&mut op, &cours, "exam.create").await?;
    let valeurs = Valeurs {
        titre: saisie.title.trim().to_string(),
        periode: saisie.period_id,
        categorie: saisie.category_id,
        date: saisie.evaluation_date,
        maximum: saisie.max_score,
        poids: saisie.weight.unwrap_or(Decimal::ONE),
    };
    controler(&mut op, &cours, &valeurs).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO evaluations
             (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id, title,
              evaluation_date, max_score, weight, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(cours.academic_year_id)
    .bind(cours.id)
    .bind(valeurs.periode)
    .bind(valeurs.categorie)
    .bind(&valeurs.titre)
    .bind(valeurs.date)
    .bind(valeurs.maximum)
    .bind(valeurs.poids)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    op.auditer(
        "evaluation.created",
        "evaluation",
        Some(id),
        None,
        Some(&trace(&cours.subject_name, &cours.class_name, &valeurs)),
    )
    .await?;
    let modifiables = CoursModifiables::charger(&mut op, "grade.update").await?;
    let evaluation = relire(&mut op, id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(evaluation.json(&modifiables))).into_response())
}

#[derive(Deserialize)]
pub struct Modification {
    title: String,
    period_id: Option<Uuid>,
    category_id: Uuid,
    evaluation_date: NaiveDate,
    max_score: Decimal,
    weight: Option<Decimal>,
    version: i64,
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Modification>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "exam.update").await?;
    let actuelle = EvaluationCiblee::charger(&mut op, id, Usage::Modification).await?;
    actuelle.exiger_ecriture(&mut op, "exam.update").await?;
    exiger_non_publiee(&actuelle)?;
    actuelle.fenetre().periode_ouverte()?;
    if saisie.version != actuelle.version {
        return Err(ErreurApi::version_perimee());
    }
    let cours = cours(&mut op, actuelle.class_subject_id).await?;
    let valeurs = Valeurs {
        titre: saisie.title.trim().to_string(),
        periode: saisie.period_id.unwrap_or(actuelle.period_id),
        categorie: saisie.category_id,
        date: saisie.evaluation_date,
        maximum: saisie.max_score,
        poids: saisie.weight.unwrap_or(actuelle.weight),
    };
    controler(&mut op, &cours, &valeurs).await?;
    let plus_haute: Option<Decimal> = sqlx::query_scalar(
        "SELECT max(score) FROM marks WHERE tenant_id = $1 AND evaluation_id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if let Some(note) = plus_haute.filter(|note| *note > valeurs.maximum) {
        return Err(Echec::Regle(
            NOTE_HORS_BORNES,
            "Une note déjà saisie dépasse ce nouveau maximum.".into(),
            vec![format!(
                "max_score : la note la plus haute est {}. Corrigez-la d'abord.",
                afficher(note)
            )],
        )
        .into());
    }
    sqlx::query(
        "UPDATE evaluations
         SET title = $3, period_id = $4, category_id = $5, evaluation_date = $6, max_score = $7,
             weight = $8, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&valeurs.titre)
    .bind(valeurs.periode)
    .bind(valeurs.categorie)
    .bind(valeurs.date)
    .bind(valeurs.maximum)
    .bind(valeurs.poids)
    .execute(&mut *op)
    .await?;
    let avant = Valeurs {
        titre: actuelle.title.clone(),
        periode: actuelle.period_id,
        categorie: actuelle.category_id,
        date: actuelle.evaluation_date,
        maximum: actuelle.max_score,
        poids: actuelle.weight,
    };
    op.auditer(
        "evaluation.updated",
        "evaluation",
        Some(id),
        Some(&trace(&cours.subject_name, &cours.class_name, &avant)),
        Some(&trace(&cours.subject_name, &cours.class_name, &valeurs)),
    )
    .await?;
    let modifiables = CoursModifiables::charger(&mut op, "grade.update").await?;
    let evaluation = relire(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(evaluation.json(&modifiables)).into_response())
}

fn exiger_non_publiee(evaluation: &EvaluationCiblee) -> Result<(), Echec> {
    if evaluation.publiee() {
        return Err(Echec::conflit(
            NOTE_PUBLIEE,
            "Cette évaluation est publiée : elle ne peut plus être modifiée ni supprimée.",
        ));
    }
    Ok(())
}

/// `DELETE` : seulement sans note saisie. Une note est une trace, pas un
/// brouillon qu'on efface avec son évaluation.
pub async fn supprimer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "exam.update").await?;
    let evaluation = EvaluationCiblee::charger(&mut op, id, Usage::Modification).await?;
    evaluation.exiger_ecriture(&mut op, "exam.update").await?;
    exiger_non_publiee(&evaluation)?;
    evaluation.fenetre().periode_ouverte()?;
    let saisies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM marks
         WHERE tenant_id = $1 AND evaluation_id = $2 AND (score IS NOT NULL OR is_absent)",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if saisies > 0 {
        return Err(ErreurApi::conflit(
            "EVALUATION_HAS_MARKS",
            format!(
                "Cette évaluation contient {saisies} note(s). Effacez-les avant de la supprimer."
            ),
        ));
    }
    sqlx::query("DELETE FROM marks WHERE tenant_id = $1 AND evaluation_id = $2")
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await?;
    sqlx::query("DELETE FROM evaluations WHERE tenant_id = $1 AND id = $2")
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await?;
    op.auditer(
        "evaluation.deleted",
        "evaluation",
        Some(id),
        Some(&json!({
            "title": evaluation.title, "subject": evaluation.subject_name,
            "class": evaluation.class_name, "evaluation_date": evaluation.evaluation_date,
            // Lu par la synchronisation, pour ne prévenir que les appareils du cours.
            "class_subject_id": evaluation.class_subject_id,
        })),
        None,
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
