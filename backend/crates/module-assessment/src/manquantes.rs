//! Notes manquantes (UX-ASM-07) : chaque évaluation passée et incomplète, son
//! enseignant, et la relance que lui envoie la direction, une fois par jour au plus.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::nom_affiche;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::Notification;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::acces::evaluation_introuvable;
use crate::annee::annee_demandee;

const RELANCES_MAX: usize = 200;
/// Évaluations nommées dans l'avis ; au-delà, leur nombre suffit.
const NOMMEES: usize = 3;

#[derive(sqlx::FromRow)]
struct Incomplete {
    id: Uuid,
    title: String,
    evaluation_date: NaiveDate,
    status: String,
    class_subject_id: Uuid,
    class_id: Uuid,
    class_name: String,
    subject_id: Uuid,
    subject_name: String,
    period_id: Uuid,
    period_name: String,
    period_end: NaiveDate,
    ouverte: bool,
    attendues: i64,
    manque: i64,
    reminded_at: Option<DateTime<Utc>>,
    relancee_ce_jour: bool,
    teacher_id: Option<Uuid>,
    last_name: Option<String>,
    middle_name: Option<String>,
    first_name: Option<String>,
    /// Compte actif de l'enseignant : sans lui, aucun avis ne l'atteint.
    compte: Option<Uuid>,
}

/// Évaluations passées à qui il manque une note, `$1` établissement, filtrées par
/// `$filtre`. Une note est attendue de chaque élève déjà arrivé le jour de
/// l'évaluation ; le repêchage n'attend personne.
macro_rules! incompletes {
    ($filtre:literal) => {
        concat!(
            "WITH jour AS (
                 SELECT (now() AT TIME ZONE t.timezone)::date AS jour, t.timezone
                 FROM tenant_courant() t),
             incompletes AS MATERIALIZED (
                 SELECT e.id, e.title, e.evaluation_date, e.status, e.class_subject_id,
                        cs.class_id, c.display_name AS class_name, m.id AS subject_id,
                        m.name AS subject_name, p.id AS period_id, p.name AS period_name,
                        p.end_date AS period_end, p.status = 'open' AS ouverte,
                        notes.attendues, notes.manque, e.reminded_at,
                        coalesce((e.reminded_at AT TIME ZONE jour.timezone)::date = jour.jour,
                                 false) AS relancee_ce_jour
                 FROM jour
                 CROSS JOIN evaluations e
                 JOIN class_subjects cs
                   ON cs.tenant_id = e.tenant_id AND cs.id = e.class_subject_id
                 JOIN classes c ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
                 JOIN subject_offerings o
                   ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
                 JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
                 JOIN evaluation_categories k ON k.tenant_id = e.tenant_id AND k.id = e.category_id
                 JOIN academic_periods p ON p.tenant_id = e.tenant_id AND p.id = e.period_id
                 CROSS JOIN LATERAL (
                     SELECT count(*) AS attendues,
                            count(*) FILTER (WHERE n.score IS NULL
                                               AND n.is_absent IS NOT TRUE) AS manque
                     FROM enrollments i
                     LEFT JOIN marks n ON n.tenant_id = i.tenant_id AND n.enrollment_id = i.id
                          AND n.evaluation_id = e.id
                     WHERE i.tenant_id = e.tenant_id AND i.class_id = cs.class_id
                       AND i.status = 'active'
                       AND coalesce((SELECT max(h.start_date) FROM enrollment_class_history h
                                     WHERE h.tenant_id = i.tenant_id AND h.enrollment_id = i.id
                                       AND h.class_id = i.class_id), i.enrollment_date)
                           <= e.evaluation_date) notes
                 WHERE e.tenant_id = $1 AND e.status <> 'draft' AND k.kind <> 'remedial'
                   AND e.evaluation_date <= jour.jour AND notes.manque > 0 ",
            $filtre,
            ")"
        )
    };
}

macro_rules! avec_enseignant {
    () => {
        " SELECT x.*, t.id AS teacher_id, pe.last_name, pe.middle_name, pe.first_name,
                 adhesion.user_id AS compte
          FROM incompletes x
          CROSS JOIN jour
          -- Pendant un remplacement, c'est le remplaçant qui peut saisir.
          LEFT JOIN cours_affectes($1, jour.jour) ta ON ta.class_subject_id = x.class_subject_id
          LEFT JOIN remplacements_en_vigueur($1, jour.jour) rempl
               ON rempl.class_subject_id = x.class_subject_id
          LEFT JOIN teachers t ON t.tenant_id = $1
               AND t.id = coalesce(rempl.substitute_id, ta.teacher_id) AND t.status = 'active'
          LEFT JOIN persons pe ON pe.tenant_id = $1 AND pe.id = t.person_id
          LEFT JOIN tenant_memberships adhesion ON adhesion.tenant_id = $1
               AND adhesion.user_id = pe.user_id AND adhesion.status = 'active'"
    };
}

impl Incomplete {
    fn relancable(&self, publie: bool) -> bool {
        publie && self.ouverte && self.compte.is_some() && !self.relancee_ce_jour
    }

    fn enseignant(&self) -> Value {
        match (&self.teacher_id, &self.last_name, &self.first_name) {
            (Some(id), Some(nom), Some(prenom)) => json!({
                "id": id,
                "display_name": nom_affiche(nom, self.middle_name.as_deref(), prenom),
                "has_account": self.compte.is_some(),
            }),
            _ => Value::Null,
        }
    }

    fn json(&self, publie: bool) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "evaluation_date": self.evaluation_date,
            "status": self.status,
            "class_subject_id": self.class_subject_id,
            "class": { "id": self.class_id, "display_name": self.class_name },
            "subject": { "id": self.subject_id, "name": self.subject_name },
            "period": {
                "id": self.period_id, "name": self.period_name, "end_date": self.period_end,
                "open": self.ouverte,
            },
            "teacher": self.enseignant(),
            "missing_count": self.manque,
            "student_count": self.attendues,
            "reminded_at": self.reminded_at,
            "reminded_today": self.relancee_ce_jour,
            "can_remind": self.relancable(publie),
        })
    }

    /// « « Interrogation 1 » (Mathématiques, 1re A) ».
    fn nom(&self) -> String {
        format!(
            "« {} » ({}, {})",
            self.title, self.subject_name, self.class_name
        )
    }
}

#[derive(Deserialize)]
pub struct Filtres {
    year_id: Option<Uuid>,
    /// Absente : toutes les périodes encore ouvertes.
    period_id: Option<Uuid>,
    class_id: Option<Uuid>,
}

/// `GET /assessment/missing-marks` : dans le périmètre de l'acteur, la période qui se
/// termine d'abord en tête. Un enseignant y lit ses propres cours.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.read").await?;
    let perimetre = op.perimetre("grade.read").await?;
    let publication = op.perimetre("grade.publish").await?;
    let annee = annee_demandee(&mut op, filtres.year_id).await?;
    macro_rules! lier {
        ($requete:expr) => {
            $requete
                .bind(acteur.tenant_id())
                .bind(annee)
                .bind(perimetre.complet)
                .bind(&perimetre.cours)
                .bind(filtres.period_id)
                .bind(filtres.class_id)
        };
    }
    macro_rules! demandees {
        () => {
            incompletes!(
                "AND e.academic_year_id = $2 AND ($3 OR e.class_subject_id = ANY($4))
                 AND (($5::uuid IS NULL AND p.status = 'open') OR p.id = $5
                      OR p.parent_period_id = $5)
                 AND ($6::uuid IS NULL OR cs.class_id = $6)"
            )
        };
    }
    let (total, notes): (i64, i64) = lier!(sqlx::query_as(concat!(
        demandees!(),
        " SELECT count(*), coalesce(sum(manque), 0)::bigint FROM incompletes"
    )))
    .fetch_one(&mut *op)
    .await?;
    let lignes: Vec<Incomplete> = lier!(sqlx::query_as(concat!(
        demandees!(),
        avec_enseignant!(),
        " ORDER BY x.period_end, x.evaluation_date, x.class_name, x.subject_name, x.id
          LIMIT $7 OFFSET $8"
    )))
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items = lignes
        .iter()
        .map(|ligne| ligne.json(publication.couvre_cours(ligne.class_subject_id)))
        .collect::<Vec<_>>();
    let mut corps = page(items, total, &pagination);
    corps["missing_marks"] = json!(notes);
    Ok(Json(corps).into_response())
}

#[derive(Deserialize)]
pub struct Relance {
    evaluation_ids: Vec<Uuid>,
}

/// Pourquoi aucune relance ne part, du plus utile à savoir au plus général.
fn rien_a_relancer(lignes: &[Incomplete]) -> ErreurApi {
    if lignes
        .iter()
        .any(|ligne| ligne.ouverte && ligne.relancee_ce_jour)
    {
        ErreurApi::conflit(
            "ALREADY_REMINDED",
            "Une relance est déjà partie aujourd'hui pour cette évaluation. Vous pourrez recommencer demain.",
        )
    } else if lignes
        .iter()
        .any(|ligne| ligne.ouverte && ligne.compte.is_none())
    {
        ErreurApi::conflit(
            "TEACHER_NOT_REACHABLE",
            "Personne ne peut être prévenu : ce cours n'a pas d'enseignant, ou son enseignant n'a pas de compte.",
        )
    } else {
        ErreurApi::conflit(
            "NOTHING_TO_REMIND",
            "Aucune note n'est à demander : la saisie est complète, ou sa période est fermée.",
        )
    }
}

/// Texte de l'avis : ce qui manque et où, sans nom d'élève.
fn avis(evaluations: &[&Incomplete]) -> (String, String) {
    if let [seule] = evaluations {
        let notes = if seule.manque > 1 {
            format!("{} notes", seule.manque)
        } else {
            "une note".to_string()
        };
        return (
            format!("Il manque {notes} à {}.", seule.nom()),
            format!("/enseignement/evaluations/{}", seule.id),
        );
    }
    let noms: Vec<String> = evaluations.iter().take(NOMMEES).map(|e| e.nom()).collect();
    let reste = evaluations.len().saturating_sub(NOMMEES);
    let suite = match reste {
        0 => String::new(),
        1 => " et une autre".to_string(),
        _ => format!(" et {reste} autres"),
    };
    (
        format!(
            "Il manque des notes à {} évaluations : {}{suite}.",
            evaluations.len(),
            noms.join(", ")
        ),
        "/enseignement/notes-manquantes".to_string(),
    )
}

/// `POST /assessment/missing-marks/remind` : prévient les enseignants de ces
/// évaluations, en un seul avis par enseignant. Une évaluation déjà relancée
/// aujourd'hui ne l'est pas une seconde fois.
pub async fn relancer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(demande): Corps<Relance>,
) -> Resultat {
    let mut ids = demande.evaluation_ids;
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.len() > RELANCES_MAX {
        return Err(ErreurApi::validation(vec![format!(
            "evaluation_ids : choisissez de 1 à {RELANCES_MAX} évaluations."
        )]));
    }
    let mut op = acteur.ouvrir(&etat, "grade.publish").await?;
    let perimetre = op.perimetre("grade.publish").await?;
    let tenant = acteur.tenant_id();
    // Réservées : deux relances simultanées n'envoient qu'un avis.
    let cours: Vec<Uuid> = sqlx::query_scalar(
        "SELECT class_subject_id FROM evaluations
         WHERE tenant_id = $1 AND id = ANY($2) ORDER BY id FOR UPDATE",
    )
    .bind(tenant)
    .bind(&ids)
    .fetch_all(&mut *op)
    .await?;
    if cours.len() != ids.len() || !cours.iter().all(|cours| perimetre.couvre_cours(*cours)) {
        return Err(evaluation_introuvable().into());
    }
    let lignes: Vec<Incomplete> = sqlx::query_as(concat!(
        incompletes!("AND e.id = ANY($2)"),
        avec_enseignant!(),
        " ORDER BY x.evaluation_date, x.id"
    ))
    .bind(tenant)
    .bind(&ids)
    .fetch_all(&mut *op)
    .await?;
    let mut par_enseignant: BTreeMap<Uuid, Vec<&Incomplete>> = BTreeMap::new();
    for ligne in lignes.iter().filter(|ligne| ligne.relancable(true)) {
        if let Some(compte) = ligne.compte {
            par_enseignant.entry(compte).or_default().push(ligne);
        }
    }
    if par_enseignant.is_empty() {
        return Err(rien_a_relancer(&lignes));
    }
    let relancees = envoyer(&mut op, &par_enseignant).await?;
    op.valider().await?;
    Ok(Json(json!({
        "reminded": relancees.len(),
        "teachers": par_enseignant.len(),
        "evaluation_ids": relancees,
        "skipped": ids.len() - relancees.len(),
    }))
    .into_response())
}

async fn envoyer(
    op: &mut Operation<'_>,
    par_enseignant: &BTreeMap<Uuid, Vec<&Incomplete>>,
) -> Result<Vec<Uuid>, ErreurApi> {
    let mut relancees = Vec::new();
    for (compte, evaluations) in par_enseignant {
        let (corps, lien) = avis(evaluations);
        let concernees: Vec<Uuid> = evaluations.iter().map(|ligne| ligne.id).collect();
        op.notifier(
            &[*compte],
            &Notification {
                type_code: "evaluation.marks_missing",
                titre: "Notes à compléter",
                corps: &corps,
                lien: Some(&lien),
                donnees: json!({ "evaluation_ids": concernees }),
            },
        )
        .await?;
        for ligne in evaluations {
            op.auditer(
                "evaluation.reminded",
                "evaluation",
                Some(ligne.id),
                None,
                Some(&json!({
                    "title": ligne.title, "subject": ligne.subject_name,
                    "class": ligne.class_name, "missing": ligne.manque,
                    "teacher": ligne.enseignant()["display_name"],
                })),
            )
            .await?;
        }
        relancees.extend(concernees);
    }
    // La version ne bouge pas : une relance n'est pas une modification de l'évaluation,
    // et l'enseignant qui la tient ouverte ne doit pas s'y heurter.
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query(
        "UPDATE evaluations SET reminded_at = now(), reminded_by = $3
         WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant)
    .bind(&relancees)
    .bind(auteur)
    .execute(&mut **op)
    .await?;
    Ok(relancees)
}
