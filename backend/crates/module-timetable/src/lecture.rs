//! Consultation des emplois du temps : par classe, enseignant et salle, et
//! vue d'ensemble de l'année (FR-TTB-007).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};

use crate::commun::{
    Annee, Classe, Cours, CoursDeClasse, Creneau, ELABORATION, LECTURE, Periode, Version, annee,
    aujourd_hui, avec_libelles, avec_remplacants, classe_geree, classe_lisible, classes_des_eleves,
    cours_de_la_classe, cours_de_la_version, grille, heures_de_cours, periode, periodes, reference,
    requete_seances, version, version_en_vigueur,
};
use crate::conflits::{self, Calendrier, Conflit};
use crate::publication::{anomalies, json_anomalies};

#[derive(Debug, Deserialize)]
pub struct FiltreClasse {
    status: Option<String>,
    /// Version archivée à relire.
    revision: Option<i32>,
    /// Une période, ou `year` pour l'emploi du temps de toute l'année. Absent :
    /// l'emploi du temps en vigueur aujourd'hui, ou le brouillon de l'année.
    period_id: Option<String>,
}

impl FiltreClasse {
    /// `None` si rien n'est précisé, `Some(None)` pour toute l'année.
    fn periode(&self) -> Result<Option<Option<Uuid>>, ErreurApi> {
        match self.period_id.as_deref() {
            None => Ok(None),
            Some("year") => Ok(Some(None)),
            Some(id) => id
                .parse()
                .map(|id| Some(Some(id)))
                .map_err(|_| ErreurApi::introuvable("Période introuvable.")),
        }
    }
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
    let demandee = filtre.periode()?;
    let corps = match (filtre.revision, filtre.status.as_deref()) {
        (Some(revision), _) => {
            op.exiger(ELABORATION)?;
            let classe = classe_geree(&mut op, id, ELABORATION).await?;
            let archive = version_numero(&mut op, id, revision)
                .await?
                .ok_or_else(|| ErreurApi::introuvable("Version introuvable."))?;
            let periode = periode(&mut op, &classe, archive.academic_period_id).await?;
            vue_classe(&mut op, &classe, periode.as_ref(), Some(&archive), true).await?
        }
        (None, Some("draft")) => {
            op.exiger(ELABORATION)?;
            let classe = classe_geree(&mut op, id, ELABORATION).await?;
            let periode = periode(&mut op, &classe, demandee.flatten()).await?;
            let brouillon = version(&mut op, id, demandee.flatten(), "draft").await?;
            vue_classe(&mut op, &classe, periode.as_ref(), brouillon.as_ref(), true).await?
        }
        (None, None | Some("published")) => {
            let gestion = op.perimetre(ELABORATION).await?.couvre_classe(id);
            let classe = if gestion {
                classe_geree(&mut op, id, ELABORATION).await?
            } else {
                classe_lisible(&mut op, id).await?
            };
            let (periode, publiee) = match demandee {
                Some(demandee) => (
                    periode(&mut op, &classe, demandee).await?,
                    version(&mut op, id, demandee, "published").await?,
                ),
                None => {
                    let publiee = version_en_vigueur(&mut op, id).await?;
                    let suivie = publiee.as_ref().and_then(|v| v.academic_period_id);
                    (periode(&mut op, &classe, suivie).await?, publiee)
                }
            };
            vue_classe(
                &mut op,
                &classe,
                periode.as_ref(),
                publiee.as_ref(),
                gestion,
            )
            .await?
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
        "SELECT id, academic_period_id, revision, status, published_at, updated_at, version
         FROM timetables WHERE tenant_id = $1 AND class_id = $2 AND revision = $3",
    )
    .bind(tenant_id)
    .bind(classe)
    .bind(revision)
    .fetch_optional(&mut **op)
    .await?)
}

/// Emploi du temps d'une classe, pour une période ou toute l'année. `gestion`
/// ajoute ce qui sert à l'élaborer : volumes, conflits, anomalies, existence des
/// autres versions et des grilles des autres périodes.
pub async fn vue_classe(
    op: &mut Operation<'_>,
    classe: &Classe,
    periode: Option<&Periode>,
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
    let mut affiches = cours.clone();
    if let Some(en_vigueur) = version_en_vigueur(op, classe.id).await?
        && affichee.is_some_and(|v| v.id == en_vigueur.id)
    {
        let jour = aujourd_hui(op).await?;
        avec_remplacants(op, tenant_id, jour, &mut affiches).await?;
    }
    let mut vue = json!({
        "class": classe.reference(),
        "academic_year": { "id": classe.academic_year_id, "name": classe.year_name },
        "period": periode.map(Periode::json),
        "timetable_id": affichee.map(|v| v.id),
        "revision": affichee.map(|v| v.revision),
        "version": affichee.map(|v| v.version),
        "status": affichee.map(|v| v.status.as_str()),
        "published_at": affichee.and_then(|v| v.published_at),
        "updated_at": affichee.map(|v| v.updated_at),
        "slots": creneaux.iter().map(Creneau::json).collect::<Vec<_>>(),
        "entries": affiches.iter().map(Cours::json).collect::<Vec<_>>(),
    });
    if !gestion {
        return Ok(vue);
    }

    let id_periode = periode.map(|p| p.id);
    let brouillon = version(op, classe.id, id_periode, "draft").await?;
    let publiee = version(op, classe.id, id_periode, "published").await?;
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
    let classe_ouverte = classe.status != "archived"
        && !matches!(classe.year_status.as_str(), "closed" | "archived");
    vue["editable"] = json!(classe_ouverte && !periode.is_some_and(Periode::close));
    vue["grids"] = grilles(op, classe).await?;
    vue["courses"] = programme
        .iter()
        .map(|c: &CoursDeClasse| c.json(&cours))
        .collect();
    vue["conflicts"] = conflits.iter().map(Conflit::json).collect();
    vue["issues"] = json_anomalies(&anomalies);
    Ok(vue)
}

/// Emplois du temps de la classe : celui de l'année, puis celui de chaque
/// période, avec son état et celui qui est en vigueur aujourd'hui.
async fn grilles(op: &mut Operation<'_>, classe: &Classe) -> Result<Value, ErreurApi> {
    let jour = aujourd_hui(op).await?;
    let tenant_id = op.acteur.tenant_id();
    let versions: Vec<(Option<Uuid>, String, bool)> = sqlx::query_as(
        "SELECT academic_period_id, status,
                id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $3))
         FROM timetables WHERE tenant_id = $1 AND class_id = $2 AND status <> 'archived'",
    )
    .bind(tenant_id)
    .bind(classe.id)
    .bind(jour)
    .fetch_all(&mut **op)
    .await?;
    let publiee = |id: Option<Uuid>| {
        versions
            .iter()
            .any(|(periode, statut, _)| *periode == id && statut == "published")
    };
    let ligne = |periode: Option<&Periode>| {
        let id = periode.map(|p| p.id);
        // Sans grille à elle, une période suit son semestre, à défaut l'année.
        let suit = match periode {
            Some(p) if !publiee(id) => match p.parent_period_id {
                Some(parente) if publiee(Some(parente)) => Some("parent"),
                _ => publiee(None).then_some("year"),
            },
            _ => None,
        };
        json!({
            "period": periode.map(Periode::json),
            "parent_id": periode.and_then(|p| p.parent_period_id),
            "closed": periode.is_some_and(Periode::close),
            "published": publiee(id),
            "draft": versions.iter().any(|(p, statut, _)| *p == id && statut == "draft"),
            "in_force": versions.iter().any(|(p, _, en_vigueur)| *p == id && *en_vigueur),
            "follows": suit,
        })
    };
    let periodes = periodes(op, classe.academic_year_id).await?;
    Ok(std::iter::once(None)
        .chain(periodes.iter().map(Some))
        .map(ligne)
        .collect())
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
    period_id: Option<Uuid>,
    period_name: Option<String>,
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
        "SELECT p.id AS period_id, p.name AS period_name, t.revision, t.status, t.published_at, t.published_by,
                t.updated_at, count(e.id) AS entry_count
         FROM timetables t
         LEFT JOIN academic_periods p
           ON p.tenant_id = t.tenant_id AND p.id = t.academic_period_id
         LEFT JOIN timetable_entries e ON e.tenant_id = t.tenant_id AND e.timetable_id = t.id
         WHERE t.tenant_id = $1 AND t.class_id = $2
         GROUP BY t.tenant_id, t.id, p.id, p.name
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
                "period": v.period_id.map(|id| json!({ "id": id, "name": v.period_name })),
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

/// Emploi du temps en vigueur d'un enseignant, d'une salle ou du compte connecté :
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

/// Semaine à venir d'un enseignant : les séances qu'il donnera, celles où il remplace
/// comprises, puis les siennes qu'un autre donnera à sa place.
struct Semaine {
    donnees: Vec<Cours>,
    confiees: Vec<Cours>,
}

async fn semaine_de_l_enseignant(
    op: &mut Operation<'_>,
    annee: Uuid,
    enseignant: Uuid,
) -> Result<Semaine, ErreurApi> {
    let jour = aujourd_hui(op).await?;
    let tenant_id = op.acteur.tenant_id();
    let seances = sqlx::query_as(requete_seances!(
        "t.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $4))
         AND t.academic_year_id = $2
         AND (e.teacher_id = $3 OR e.class_subject_id IN (
              SELECT r.class_subject_id
              FROM generate_series(0, 6) AS s (rang)
              CROSS JOIN LATERAL remplacements_en_vigueur($1, $4::date + s.rang) r
              WHERE r.substitute_id = $3))"
    ))
    .bind(tenant_id)
    .bind(annee)
    .bind(enseignant)
    .bind(jour)
    .fetch_all(&mut **op)
    .await?;
    let mut cours = avec_libelles(op, tenant_id, seances).await?;
    avec_remplacants(op, tenant_id, jour, &mut cours).await?;
    let (donnees, autres): (Vec<Cours>, Vec<Cours>) =
        cours.into_iter().partition(|c| c.teacher_id == enseignant);
    Ok(Semaine {
        donnees,
        // Un cours qu'il ne remplace que certains jours reste à son enseignant les autres.
        confiees: autres
            .into_iter()
            .filter(|c| {
                c.remplacement
                    .as_ref()
                    .is_some_and(|r| r.replaced_id == enseignant)
            })
            .collect(),
    })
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
    let mut semaine = semaine_de_l_enseignant(&mut op, annee.id, id).await?;
    let complet = op.perimetre(LECTURE).await?.complet;
    if compte != Some(acteur.user_id()) && !complet {
        // Responsable d'une partie des classes : ses classes seulement. Un
        // enseignant ou un parent ne consulte pas l'horaire d'un collègue.
        let gere = op.perimetre(ELABORATION).await?;
        semaine.donnees.retain(|c| gere.couvre_classe(c.class_id));
        semaine.confiees.retain(|c| gere.couvre_classe(c.class_id));
        if semaine.donnees.is_empty() && semaine.confiees.is_empty() {
            return Err(ErreurApi::introuvable("Enseignant introuvable."));
        }
    }
    let mut corps = vue_semaine(&mut op, &annee, &semaine.donnees).await?;
    corps["replaced_entries"] = semaine.confiees.iter().map(Cours::json).collect();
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
    let jour = aujourd_hui(&mut op).await?;
    let seances = sqlx::query_as(requete_seances!(
        "t.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $4))
         AND t.academic_year_id = $2 AND e.room_id = $3"
    ))
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(id)
    .bind(jour)
    .fetch_all(&mut *op)
    .await?;
    let mut cours = avec_libelles(&mut op, acteur.tenant_id(), seances).await?;
    avec_remplacants(&mut op, acteur.tenant_id(), jour, &mut cours).await?;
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
            let semaine = semaine_de_l_enseignant(&mut op, annee.id, enseignant).await?;
            let mut corps = vue_semaine(&mut op, &annee, &semaine.donnees).await?;
            corps["replaced_entries"] = semaine.confiees.iter().map(Cours::json).collect();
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
                    let publiee = version_en_vigueur(&mut op, id).await?;
                    let suivie = publiee.as_ref().and_then(|v| v.academic_period_id);
                    let periode = periode(&mut op, &classe, suivie).await?;
                    vue_classe(&mut op, &classe, periode.as_ref(), publiee.as_ref(), false).await?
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
    published_id: Option<Uuid>,
    published_revision: Option<i32>,
    published_at: Option<DateTime<Utc>>,
    published_period: Option<String>,
    draft_id: Option<Uuid>,
    draft_revision: Option<i32>,
    draft_updated_at: Option<DateTime<Utc>>,
    draft_period: Option<String>,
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
    let jour = aujourd_hui(&mut op).await?;

    let classes: Vec<ClasseSuivie> = sqlx::query_as(
        "SELECT c.id, c.display_name, l.level_code,
                pu.id AS published_id, pu.revision AS published_revision, pu.published_at,
                pp.name AS published_period,
                br.id AS draft_id, br.revision AS draft_revision,
                br.updated_at AS draft_updated_at, br.period AS draft_period,
                v.expected_hours, coalesce(v.courses_without_teacher, 0) AS courses_without_teacher
         FROM classes c
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         LEFT JOIN timetables pu
           ON pu.tenant_id = c.tenant_id AND pu.class_id = c.id
          AND pu.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $5))
         LEFT JOIN academic_periods pp
           ON pp.tenant_id = c.tenant_id AND pp.id = pu.academic_period_id
         LEFT JOIN LATERAL (
             -- Une classe peut préparer plusieurs périodes : la dernière touchée.
             SELECT b.id, b.revision, b.updated_at, p.name AS period
             FROM timetables b
             LEFT JOIN academic_periods p
               ON p.tenant_id = b.tenant_id AND p.id = b.academic_period_id
             WHERE b.tenant_id = c.tenant_id AND b.class_id = c.id AND b.status = 'draft'
               AND (p.id IS NULL OR p.status IN ('planned', 'open'))
             ORDER BY b.updated_at DESC LIMIT 1) br ON true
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
    .bind(jour)
    .fetch_all(&mut *op)
    .await?;

    let peut_elaborer = gestion.complet || !gestion.classes_visibles().is_empty();
    let cours: Vec<Cours> = if peut_elaborer || lecture.complet {
        // Les grilles d'une période close appartiennent au passé.
        let seances = sqlx::query_as(requete_seances!(
            "t.academic_year_id = $2 AND t.status IN ('published', 'draft')
             AND (pe.id IS NULL OR pe.status IN ('planned', 'open')
                  OR t.id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $3)))"
        ))
        .bind(tenant_id)
        .bind(annee.id)
        .bind(jour)
        .fetch_all(&mut *op)
        .await?;
        avec_libelles(&mut op, tenant_id, seances).await?
    } else {
        Vec::new()
    };
    let suivi = if peut_elaborer {
        let calendrier = Calendrier::charger(&mut op, tenant_id, &[annee.id]).await?;
        Suivi::de(&cours, &calendrier)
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
                    "revision": revision,
                    "published_at": classe.published_at,
                    "period_name": classe.published_period,
                })),
                "draft": classe.draft_revision.filter(|_| gere).map(|revision| json!({
                    "revision": revision,
                    "updated_at": classe.draft_updated_at,
                    "period_name": classe.draft_period,
                    "conflict_count": suivi.conflits.get(&classe.id).copied().unwrap_or(0),
                })),
                "expected_hours": classe.expected_hours.filter(|_| gere),
                // Heures du brouillon, à défaut de la version en vigueur.
                "planned_hours": gere.then(|| Decimal::from(
                    classe.draft_id.or(classe.published_id)
                        .and_then(|id| suivi.heures.get(&id)).copied().unwrap_or(0))),
                "courses_without_teacher": gere.then_some(classe.courses_without_teacher),
                // L'affectation d'un cours publié a changé depuis la publication.
                "outdated": gere && suivi.perimees.contains(&classe.id),
            })
        })
        .collect();

    let (enseignants, salles) = if lecture.complet || peut_elaborer {
        let en_vigueur: Vec<Uuid> =
            sqlx::query_scalar("SELECT timetable_id FROM emplois_en_vigueur($1, $2)")
                .bind(tenant_id)
                .bind(jour)
                .fetch_all(&mut *op)
                .await?;
        (
            enseignants_de_l_annee(
                &mut op,
                (annee.id, jour),
                cours
                    .iter()
                    .filter(|c| en_vigueur.contains(&c.timetable_id)),
                &gestion,
                lecture.complet,
            )
            .await?,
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
    /// Heures de chaque version.
    heures: HashMap<Uuid, i64>,
    perimees: BTreeSet<Uuid>,
}

impl Suivi {
    fn de(cours: &[Cours], calendrier: &Calendrier) -> Self {
        let mut suivi = Self::default();
        for c in cours {
            let publie = c.timetable_status == "published";
            if publie && !(c.teacher_current && c.assigned && c.course_active) {
                suivi.perimees.insert(c.class_id);
            }
            *suivi.heures.entry(c.timetable_id).or_default() +=
                heures_de_cours(c.start_time, c.end_time);
        }
        for conflit in conflits::analyser(cours, calendrier) {
            if conflit.bloquant() && conflit.cours.timetable_status == "draft" {
                *suivi.conflits.entry(conflit.cours.class_id).or_default() += 1;
            }
        }
        suivi
    }
}

/// `cours` : ceux des emplois du temps en vigueur. Qui remplace cette semaine y est aussi,
/// même sans cours à lui.
async fn enseignants_de_l_annee(
    op: &mut Operation<'_>,
    (annee, jour): (Uuid, NaiveDate),
    cours: impl Iterator<Item = &Cours>,
    gestion: &socle::Perimetre,
    tous: bool,
) -> Result<Vec<Value>, ErreurApi> {
    let mut heures: BTreeMap<Uuid, i64> = BTreeMap::new();
    for c in cours {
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
                 AND a.academic_year_id = $2 AND ($3 OR cs.class_id = ANY($4)))
               OR EXISTS (
               SELECT 1 FROM generate_series(0, 6) AS s (rang)
               CROSS JOIN LATERAL remplacements_en_vigueur($1, $6::date + s.rang) r
               WHERE r.substitute_id = t.id AND r.class_subject_id IS NOT NULL
                 AND r.academic_year_id = $2 AND ($3 OR r.class_id = ANY($4))))
         ORDER BY p.search_name",
    )
    .bind(tenant_id)
    .bind(annee)
    .bind(tous || gestion.complet)
    .bind(gestion.classes_visibles())
    .bind(&avec_cours)
    .bind(jour)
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
