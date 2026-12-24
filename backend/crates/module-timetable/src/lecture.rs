//! Consultation des emplois du temps : par classe, enseignant et salle, et
//! vue d'ensemble de l'année (FR-TTB-007).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};

use crate::commun::{
    Annee, Classe, Cours, CoursDeClasse, Creneau, ELABORATION, LECTURE, Version, annee,
    classe_geree, classe_lisible, classes_des_eleves, cours_de_la_classe, cours_de_la_version,
    grille, heures_de_cours, reference, requete_cours, version,
};
use crate::conflits::{self, Conflit};
use crate::publication::{anomalies, json_anomalies};

#[derive(Debug, Deserialize)]
pub struct FiltreClasse {
    status: Option<String>,
    /// Version archivée à relire.
    revision: Option<i32>,
}

pub async fn classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreClasse>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &[LECTURE, ELABORATION])
        .await?;
    let corps = match (filtre.revision, filtre.status.as_deref()) {
        (Some(revision), _) => {
            op.exiger(ELABORATION)?;
            let classe = classe_geree(&mut op, id, ELABORATION).await?;
            let archive = version_numero(&mut op, id, revision)
                .await?
                .ok_or_else(|| ErreurApi::introuvable("Version introuvable."))?;
            vue_classe(&mut op, &classe, Some(&archive), true).await?
        }
        (None, Some("draft")) => {
            op.exiger(ELABORATION)?;
            let classe = classe_geree(&mut op, id, ELABORATION).await?;
            let brouillon = version(&mut op, id, "draft").await?;
            vue_classe(&mut op, &classe, brouillon.as_ref(), true).await?
        }
        (None, None | Some("published")) => {
            let gestion = op.perimetre(ELABORATION).await?.couvre_classe(id);
            let classe = if gestion {
                classe_geree(&mut op, id, ELABORATION).await?
            } else {
                classe_lisible(&mut op, id).await?
            };
            let publiee = version(&mut op, id, "published").await?;
            vue_classe(&mut op, &classe, publiee.as_ref(), gestion).await?
        }
        _ => {
            return Err(ErreurApi::validation(vec![
                "status : les valeurs admises sont published et draft.".to_string(),
            ]));
        }
    };
    op.valider().await?;
    Ok(Json(corps).into_response())
}

async fn version_numero(
    op: &mut Operation<'_>,
    classe: Uuid,
    revision: i32,
) -> Result<Option<Version>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT id, revision, status, published_at, updated_at, version
         FROM timetables WHERE tenant_id = $1 AND class_id = $2 AND revision = $3",
    )
    .bind(tenant_id)
    .bind(classe)
    .bind(revision)
    .fetch_optional(&mut **op)
    .await?)
}

/// Emploi du temps d'une classe. `gestion` ajoute ce qui sert à l'élaborer :
/// volumes, conflits, anomalies et existence des autres versions.
pub async fn vue_classe(
    op: &mut Operation<'_>,
    classe: &Classe,
    affichee: Option<&Version>,
    gestion: bool,
) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let cours = match affichee {
        Some(affichee) => cours_de_la_version(op, tenant_id, affichee.id).await?,
        None => Vec::new(),
    };
    let utilises: Vec<Uuid> = cours.iter().map(|c| c.slot_id).collect();
    let creneaux = grille(op, tenant_id, &[classe.education_level_id], &utilises).await?;
    let mut vue = json!({
        "class": classe.reference(),
        "academic_year": { "id": classe.academic_year_id, "name": classe.year_name },
        "timetable_id": affichee.map(|v| v.id),
        "revision": affichee.map(|v| v.revision),
        "version": affichee.map(|v| v.version),
        "status": affichee.map(|v| v.status.as_str()),
        "published_at": affichee.and_then(|v| v.published_at),
        "updated_at": affichee.map(|v| v.updated_at),
        "slots": creneaux.iter().map(Creneau::json).collect::<Vec<_>>(),
        "entries": cours.iter().map(Cours::json).collect::<Vec<_>>(),
    });
    if !gestion {
        return Ok(vue);
    }

    let brouillon = version(op, classe.id, "draft").await?;
    let publiee = version(op, classe.id, "published").await?;
    let programme = cours_de_la_classe(op, tenant_id, classe.id).await?;
    let est_brouillon = affichee.is_some_and(|v| v.status == "draft");
    let conflits = if est_brouillon {
        conflits::du_brouillon(op, tenant_id, &cours).await?
    } else {
        Vec::new()
    };
    let anomalies = if affichee.is_some_and(|v| v.status == "archived") {
        Vec::new()
    } else {
        anomalies(&cours, &creneaux, classe)
    };
    vue["draft"] = resume_version(brouillon.as_ref());
    vue["published"] = resume_version(publiee.as_ref());
    vue["editable"] = json!(
        classe.status != "archived"
            && !matches!(classe.year_status.as_str(), "closed" | "archived")
    );
    vue["courses"] = programme
        .iter()
        .map(|c: &CoursDeClasse| c.json(&cours))
        .collect();
    vue["conflicts"] = conflits.iter().map(Conflit::json).collect();
    vue["issues"] = json_anomalies(&anomalies);
    Ok(vue)
}

fn resume_version(version: Option<&Version>) -> Value {
    match version {
        Some(version) => json!({
            "revision": version.revision,
            "version": version.version,
            "updated_at": version.updated_at,
            "published_at": version.published_at,
        }),
        None => Value::Null,
    }
}

#[derive(Debug, sqlx::FromRow)]
struct VersionPassee {
    revision: i32,
    status: String,
    published_at: Option<DateTime<Utc>>,
    published_by: Option<Uuid>,
    updated_at: DateTime<Utc>,
    entry_count: i64,
}

/// Versions successives d'une classe : la version publiée est conservée quand
/// une autre la remplace.
pub async fn historique(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, ELABORATION).await?;
    let classe = classe_geree(&mut op, id, ELABORATION).await?;
    let versions: Vec<VersionPassee> = sqlx::query_as(
        "SELECT t.revision, t.status, t.published_at, t.published_by, t.updated_at,
                count(e.id) AS entry_count
         FROM timetables t
         LEFT JOIN timetable_entries e ON e.tenant_id = t.tenant_id AND e.timetable_id = t.id
         WHERE t.tenant_id = $1 AND t.class_id = $2
         GROUP BY t.tenant_id, t.id
         ORDER BY t.revision DESC",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    let auteurs: Vec<Uuid> = versions.iter().filter_map(|v| v.published_by).collect();
    let noms: HashMap<Uuid, String> =
        sqlx::query_as::<_, (Uuid, String)>("SELECT user_id, label FROM libelles_comptes($1)")
            .bind(&auteurs)
            .fetch_all(&mut *op)
            .await?
            .into_iter()
            .collect();
    op.valider().await?;
    let versions: Vec<Value> = versions
        .iter()
        .map(|v| {
            json!({
                "revision": v.revision,
                "status": v.status,
                "published_at": v.published_at,
                "published_by": v.published_by.map(|id| json!({
                    "user_id": id, "label": noms.get(&id),
                })),
                "updated_at": v.updated_at,
                "entry_count": v.entry_count,
            })
        })
        .collect();
    Ok(Json(json!({ "class": classe.reference(), "items": versions })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct FiltreAnnee {
    year_id: Option<Uuid>,
}

/// Emploi du temps publié d'un enseignant, d'une salle ou du compte connecté :
/// cours et grilles des niveaux concernés, pour rendre visibles les heures
/// libres.
async fn vue_semaine(
    op: &mut Operation<'_>,
    annee: &Annee,
    cours: &[Cours],
) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let niveaux: BTreeSet<Uuid> = cours.iter().map(|c| c.education_level_id).collect();
    let utilises: Vec<Uuid> = cours.iter().map(|c| c.slot_id).collect();
    let niveaux: Vec<Uuid> = niveaux.into_iter().collect();
    let creneaux = grille(op, tenant_id, &niveaux, &utilises).await?;
    let versions: Vec<Uuid> = cours
        .iter()
        .map(|c| c.timetable_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let publie_le: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT max(published_at) FROM timetables WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(&versions)
    .fetch_one(&mut **op)
    .await?;
    let heures: i64 = cours
        .iter()
        .map(|c| heures_de_cours(c.start_time, c.end_time))
        .sum();
    Ok(json!({
        "academic_year": { "id": annee.id, "name": annee.name },
        "status": publie_le.map(|_| "published"),
        "published_at": publie_le,
        "planned_hours": Decimal::from(heures),
        "slots": creneaux.iter().map(Creneau::json).collect::<Vec<_>>(),
        "entries": cours.iter().map(Cours::json).collect::<Vec<_>>(),
    }))
}

async fn cours_publies_de_l_enseignant(
    op: &mut Operation<'_>,
    annee: Uuid,
    enseignant: Uuid,
) -> Result<Vec<Cours>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(requete_cours!(
        "t.status = 'published' AND t.academic_year_id = $2 AND e.teacher_id = $3"
    ))
    .bind(tenant_id)
    .bind(annee)
    .bind(enseignant)
    .fetch_all(&mut **op)
    .await?)
}

/// Profil enseignant : identifiant, nom, compte rattaché.
async fn charger_enseignant(
    op: &mut Operation<'_>,
    id: Uuid,
) -> Result<(String, Option<Uuid>), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let enseignant: Option<(String, Option<String>, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT p.last_name, p.middle_name, p.first_name, p.user_id
         FROM teachers t JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE t.tenant_id = $1 AND t.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?;
    enseignant
        .map(|(nom, post_nom, prenom, compte)| {
            (nom_affiche(&nom, post_nom.as_deref(), &prenom), compte)
        })
        .ok_or_else(|| ErreurApi::introuvable("Enseignant introuvable."))
}

pub async fn enseignant(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreAnnee>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &[LECTURE, ELABORATION])
        .await?;
    let (nom, compte) = charger_enseignant(&mut op, id).await?;
    let annee = annee(&mut op, filtre.year_id).await?;
    let mut cours = cours_publies_de_l_enseignant(&mut op, annee.id, id).await?;
    let complet = op.perimetre(LECTURE).await?.complet;
    if compte != Some(acteur.user_id()) && !complet {
        // Responsable d'une partie des classes : ses classes seulement. Un
        // enseignant ou un parent ne consulte pas l'horaire d'un collègue.
        let gere = op.perimetre(ELABORATION).await?;
        cours.retain(|c| gere.couvre_classe(c.class_id));
        if cours.is_empty() {
            return Err(ErreurApi::introuvable("Enseignant introuvable."));
        }
    }
    let mut corps = vue_semaine(&mut op, &annee, &cours).await?;
    corps["teacher"] = reference(id, &nom);
    op.valider().await?;
    Ok(Json(corps).into_response())
}

pub async fn salle(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreAnnee>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &[LECTURE, ELABORATION])
        .await?;
    let nom: Option<String> =
        sqlx::query_scalar("SELECT name FROM rooms WHERE tenant_id = $1 AND id = $2")
            .bind(acteur.tenant_id())
            .bind(id)
            .fetch_optional(&mut *op)
            .await?;
    // L'occupation d'une salle couvre toutes les classes : elle sert à ceux qui
    // planifient ou voient tout l'établissement.
    let autorise = op.perimetre(LECTURE).await?.complet || op.peut(ELABORATION);
    let nom = nom
        .filter(|_| autorise)
        .ok_or_else(|| ErreurApi::introuvable("Salle introuvable."))?;
    let annee = annee(&mut op, filtre.year_id).await?;
    let cours: Vec<Cours> = sqlx::query_as(requete_cours!(
        "t.status = 'published' AND t.academic_year_id = $2 AND e.room_id = $3"
    ))
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    let mut corps = vue_semaine(&mut op, &annee, &cours).await?;
    corps["room"] = json!({ "id": id, "name": nom });
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Emploi du temps du compte connecté : ses cours s'il enseigne, ceux de sa
/// classe s'il est élève.
pub async fn moi(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreAnnee>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let profil: Option<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT t.id, s.id
         FROM persons p
         LEFT JOIN teachers t
           ON t.tenant_id = p.tenant_id AND t.person_id = p.id AND t.status = 'active'
         LEFT JOIN students s
           ON s.tenant_id = p.tenant_id AND s.person_id = p.id AND s.status = 'active'
         WHERE p.tenant_id = $1 AND p.user_id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .fetch_optional(&mut *op)
    .await?;
    let annee = annee(&mut op, filtre.year_id).await?;
    let corps = match profil {
        Some((Some(enseignant), _)) => {
            let cours = cours_publies_de_l_enseignant(&mut op, annee.id, enseignant).await?;
            let mut corps = vue_semaine(&mut op, &annee, &cours).await?;
            corps["profile"] = json!("teacher");
            corps
        }
        Some((None, Some(eleve))) => {
            let classe: Option<Uuid> = sqlx::query_scalar(
                "SELECT class_id FROM enrollments
                 WHERE tenant_id = $1 AND student_id = $2 AND academic_year_id = $3
                   AND status = 'active'",
            )
            .bind(acteur.tenant_id())
            .bind(eleve)
            .bind(annee.id)
            .fetch_optional(&mut *op)
            .await?;
            let mut corps = match classe {
                Some(id) => {
                    let classe = classe_lisible(&mut op, id).await?;
                    let publiee = version(&mut op, id, "published").await?;
                    vue_classe(&mut op, &classe, publiee.as_ref(), false).await?
                }
                None => vue_semaine(&mut op, &annee, &[]).await?,
            };
            corps["profile"] = json!("student");
            corps
        }
        _ => {
            let mut corps = vue_semaine(&mut op, &annee, &[]).await?;
            corps["profile"] = Value::Null;
            corps
        }
    };
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, sqlx::FromRow)]
struct ClasseSuivie {
    id: Uuid,
    display_name: String,
    level_code: String,
    published_revision: Option<i32>,
    published_at: Option<DateTime<Utc>>,
    draft_revision: Option<i32>,
    draft_updated_at: Option<DateTime<Utc>>,
    expected_hours: Option<Decimal>,
    courses_without_teacher: i64,
}

/// Classes, enseignants et salles que l'acteur peut consulter ; pour ceux qui
/// élaborent, l'avancement et les conflits de chaque classe.
pub async fn vue_d_ensemble(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreAnnee>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur
        .ouvrir_avec_une(&etat, &[LECTURE, ELABORATION])
        .await?;
    let annee = annee(&mut op, filtre.year_id).await?;
    let lecture = op.perimetre(LECTURE).await?;
    let gestion = op.perimetre(ELABORATION).await?;
    let mut visibles = lecture.classes_visibles();
    visibles.extend(gestion.classes_visibles());
    visibles.extend(classes_des_eleves(&mut op, &lecture.eleves).await?);
    let complet = lecture.complet || gestion.complet;

    let classes: Vec<ClasseSuivie> = sqlx::query_as(
        "SELECT c.id, c.display_name, l.level_code,
                pu.revision AS published_revision, pu.published_at,
                br.revision AS draft_revision, br.updated_at AS draft_updated_at,
                v.expected_hours, coalesce(v.courses_without_teacher, 0) AS courses_without_teacher
         FROM classes c
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         LEFT JOIN timetables pu
           ON pu.tenant_id = c.tenant_id AND pu.class_id = c.id AND pu.status = 'published'
         LEFT JOIN timetables br
           ON br.tenant_id = c.tenant_id AND br.class_id = c.id AND br.status = 'draft'
         LEFT JOIN (
             SELECT cs.class_id,
                    sum(coalesce(cs.weekly_hours_override, o.weekly_hours)) AS expected_hours,
                    count(*) FILTER (WHERE t.id IS NULL) AS courses_without_teacher
             FROM class_subjects cs
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             LEFT JOIN teaching_assignments a
               ON a.tenant_id = cs.tenant_id AND a.class_subject_id = cs.id
              AND a.status = 'active'
             LEFT JOIN teachers t
               ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id AND t.status = 'active'
             WHERE cs.tenant_id = $1 AND cs.active
             GROUP BY cs.class_id) v ON v.class_id = c.id
         WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND c.status <> 'archived'
           AND ($3 OR c.id = ANY($4))
         ORDER BY array_position(ARRAY['maternelle', 'primaire', 'secondaire'], l.level_code),
                  y.sequence, g.sequence, c.display_name",
    )
    .bind(tenant_id)
    .bind(annee.id)
    .bind(complet)
    .bind(&visibles)
    .fetch_all(&mut *op)
    .await?;

    let peut_elaborer = gestion.complet || !gestion.classes_visibles().is_empty();
    let cours: Vec<Cours> = if peut_elaborer || lecture.complet {
        sqlx::query_as(requete_cours!(
            "t.academic_year_id = $2 AND t.status IN ('published', 'draft')"
        ))
        .bind(tenant_id)
        .bind(annee.id)
        .fetch_all(&mut *op)
        .await?
    } else {
        Vec::new()
    };
    let suivi = if peut_elaborer {
        Suivi::de(&cours)
    } else {
        Suivi::default()
    };
    let classes: Vec<Value> = classes
        .iter()
        .map(|classe| {
            let gere = gestion.couvre_classe(classe.id);
            json!({
                "id": classe.id,
                "display_name": classe.display_name,
                "level": classe.level_code,
                "published": classe.published_revision.map(|revision| json!({
                    "revision": revision, "published_at": classe.published_at,
                })),
                "draft": classe.draft_revision.filter(|_| gere).map(|revision| json!({
                    "revision": revision,
                    "updated_at": classe.draft_updated_at,
                    "conflict_count": suivi.conflits.get(&classe.id).copied().unwrap_or(0),
                })),
                "expected_hours": classe.expected_hours.filter(|_| gere),
                "planned_hours": gere.then(|| Decimal::from(
                    suivi.heures.get(&classe.id).copied().unwrap_or(0))),
                "courses_without_teacher": gere.then_some(classe.courses_without_teacher),
                // L'affectation d'un cours publié a changé depuis la publication.
                "outdated": gere && suivi.perimees.contains(&classe.id),
            })
        })
        .collect();

    let (enseignants, salles) = if lecture.complet || peut_elaborer {
        (
            enseignants_de_l_annee(&mut op, annee.id, &cours, &gestion, lecture.complet).await?,
            salles_consultables(&mut op).await?,
        )
    } else {
        (Vec::new(), Vec::new())
    };
    op.valider().await?;
    Ok(Json(json!({
        "academic_year": { "id": annee.id, "name": annee.name, "status": annee.status },
        "can_manage": peut_elaborer,
        "classes": classes,
        "teachers": enseignants,
        "rooms": salles,
    }))
    .into_response())
}

/// Avancement par classe, tiré d'un seul balayage des cours de l'année.
#[derive(Debug, Default)]
struct Suivi {
    conflits: HashMap<Uuid, usize>,
    /// Heures du brouillon, à défaut de la version publiée.
    heures: HashMap<Uuid, i64>,
    perimees: BTreeSet<Uuid>,
}

impl Suivi {
    fn de(cours: &[Cours]) -> Self {
        let mut suivi = Self::default();
        let avec_brouillon: BTreeSet<Uuid> = cours
            .iter()
            .filter(|c| c.timetable_status == "draft")
            .map(|c| c.class_id)
            .collect();
        for c in cours {
            let publie = c.timetable_status == "published";
            if publie && !(c.teacher_current && c.assigned && c.course_active) {
                suivi.perimees.insert(c.class_id);
            }
            if !(publie && avec_brouillon.contains(&c.class_id)) {
                *suivi.heures.entry(c.class_id).or_default() +=
                    heures_de_cours(c.start_time, c.end_time);
            }
        }
        for conflit in conflits::analyser(cours) {
            if conflit.bloquant() && conflit.cours.timetable_status == "draft" {
                *suivi.conflits.entry(conflit.cours.class_id).or_default() += 1;
            }
        }
        suivi
    }
}

async fn enseignants_de_l_annee(
    op: &mut Operation<'_>,
    annee: Uuid,
    cours: &[Cours],
    gestion: &socle::Perimetre,
    tous: bool,
) -> Result<Vec<Value>, ErreurApi> {
    let mut heures: BTreeMap<Uuid, i64> = BTreeMap::new();
    for c in cours.iter().filter(|c| c.timetable_status == "published") {
        *heures.entry(c.teacher_id).or_default() += heures_de_cours(c.start_time, c.end_time);
    }
    let avec_cours: Vec<Uuid> = heures.keys().copied().collect();
    let tenant_id = op.acteur.tenant_id();
    let enseignants: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
        "SELECT t.id, p.last_name, p.middle_name, p.first_name
         FROM teachers t JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE t.tenant_id = $1
           AND (($3 AND t.id = ANY($5)) OR EXISTS (
               SELECT 1 FROM teaching_assignments a
               JOIN class_subjects cs ON cs.tenant_id = a.tenant_id AND cs.id = a.class_subject_id
               WHERE a.tenant_id = t.tenant_id AND a.teacher_id = t.id AND a.status = 'active'
                 AND a.academic_year_id = $2 AND ($3 OR cs.class_id = ANY($4))))
         ORDER BY p.search_name",
    )
    .bind(tenant_id)
    .bind(annee)
    .bind(tous || gestion.complet)
    .bind(gestion.classes_visibles())
    .bind(&avec_cours)
    .fetch_all(&mut **op)
    .await?;
    Ok(enseignants
        .into_iter()
        .map(|(id, nom, post_nom, prenom)| {
            let mut valeur = reference(id, &nom_affiche(&nom, post_nom.as_deref(), &prenom));
            valeur["planned_hours"] = json!(Decimal::from(heures.get(&id).copied().unwrap_or(0)));
            valeur
        })
        .collect())
}

async fn salles_consultables(op: &mut Operation<'_>) -> Result<Vec<Value>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut salles: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, code, name FROM rooms WHERE tenant_id = $1 AND active ORDER BY code",
    )
    .bind(tenant_id)
    .fetch_all(&mut **op)
    .await?;
    salles.sort_by_cached_key(|(_, _, nom)| normaliser(nom));
    Ok(salles
        .into_iter()
        .map(|(id, code, name)| json!({ "id": id, "code": code, "name": name }))
        .collect())
}
