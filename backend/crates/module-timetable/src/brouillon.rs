//! Élaboration de l'emploi du temps d'une classe (US-09-02).
//!
//! Toute modification porte sur un brouillon. S'il n'y en a pas, il est créé en
//! copiant la version publiée, qui reste visible telle quelle jusqu'à la
//! publication suivante.
//!
//! Un emploi du temps vaut pour toute l'année ou, avec `period_id`, pour une de
//! ses périodes : la classe suit alors le sien pendant cette période.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};

use crate::commun::{
    Classe, Cours, ELABORATION, Periode, Version, avec_libelles, classe_modifiable,
    cours_de_la_classe, cours_de_la_version, grille, periode_modifiable, reference,
    requete_seances, verrouiller_classe, version, version_suivie,
};
use crate::conflits::{self, Calendrier, Conflit, Portee};
use crate::lecture::vue_classe;

#[derive(Debug, Deserialize)]
pub struct Saisie {
    slot_id: Uuid,
    class_subject_id: Uuid,
    room_id: Option<Uuid>,
    /// Créneau d'où vient un cours déplacé ; l'occupant éventuel du créneau
    /// d'arrivée prend sa place.
    from_slot_id: Option<Uuid>,
    /// Période planifiée ; absente, toute l'année.
    period_id: Option<Uuid>,
    /// Version du brouillon affiché, pour refuser une grille périmée.
    version: Option<i64>,
    /// La personne a lu quels autres brouillons prennent déjà cet enseignant ou
    /// cette salle, et garde sa place.
    #[serde(default)]
    confirm_conflicts: bool,
}

#[derive(Debug, Deserialize)]
pub struct FiltreVersion {
    pub version: Option<i64>,
    /// Période de l'emploi du temps ; absente, toute l'année.
    pub period_id: Option<Uuid>,
}

/// Refus qui nomme chaque conflit : le cours, la classe et l'heure en cause.
pub fn refus_conflit(code: &'static str, conflits: &[&Conflit]) -> ErreurApi {
    let messages: Vec<String> = conflits.iter().map(|c| c.message()).collect();
    let (resume, details) = match &messages[..] {
        [seul] => (seul.clone(), Vec::new()),
        _ => (
            format!("{} conflits sont à régler.", messages.len()),
            messages,
        ),
    };
    ErreurApi::conflit(code, resume)
        .avec_details(details)
        .avec_donnees(json!({
            "conflicts": conflits.iter().map(|c| c.json()).collect::<Vec<_>>(),
        }))
}

/// Garde au journal les conflits que la personne a confirmés.
pub fn noter_confirmes<'a>(trace: &mut Value, conflits: impl IntoIterator<Item = &'a Conflit>) {
    let messages: Vec<String> = conflits.into_iter().map(Conflit::message).collect();
    if !messages.is_empty() {
        trace["confirmed_conflicts"] = json!(messages);
    }
}

/// Nom de la période dans le journal ; `null` pour toute l'année.
fn periode_auditee(periode: Option<&Periode>) -> Value {
    json!(periode.map(|p| &p.name))
}

/// Brouillon de la classe pour une période ou toute l'année, créé au besoin à
/// partir de la version publiée correspondante.
async fn preparer_brouillon(
    op: &mut Operation<'_>,
    classe: &Classe,
    periode: Option<&Periode>,
    attendue: Option<i64>,
) -> Result<Version, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let id_periode = periode.map(|p| p.id);
    if let Some(brouillon) = version(op, classe.id, id_periode, "draft").await? {
        if attendue.is_some_and(|attendue| attendue != brouillon.version) {
            return Err(ErreurApi::version_perimee());
        }
        return Ok(sqlx::query_as(
            "UPDATE timetables SET version = version + 1, updated_at = now()
             WHERE tenant_id = $1 AND id = $2
             RETURNING id, academic_period_id, revision, status, published_at, updated_at,
                       version",
        )
        .bind(tenant_id)
        .bind(brouillon.id)
        .fetch_one(&mut **op)
        .await?);
    }
    let publiee = version(op, classe.id, id_periode, "published").await?;
    ouvrir_brouillon(op, classe, id_periode, publiee.as_ref()).await
}

/// Ouvre un brouillon, avec les cours de `modele` s'il y en a un. Les
/// enseignants sont ceux des affectations actives, pas ceux d'hier.
async fn ouvrir_brouillon(
    op: &mut Operation<'_>,
    classe: &Classe,
    periode: Option<Uuid>,
    modele: Option<&Version>,
) -> Result<Version, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    let brouillon: Version = sqlx::query_as(
        "INSERT INTO timetables
             (id, tenant_id, academic_year_id, class_id, academic_period_id, revision, created_by)
         SELECT $1, $2, $3, $4, $6, coalesce(max(revision), 0) + 1, $5
         FROM timetables WHERE tenant_id = $2 AND class_id = $4
         RETURNING id, academic_period_id, revision, status, published_at, updated_at, version",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(classe.academic_year_id)
    .bind(classe.id)
    .bind(user_id)
    .bind(periode)
    .fetch_one(&mut **op)
    .await?;
    let Some(modele) = modele else {
        return Ok(brouillon);
    };
    sqlx::query(
        "INSERT INTO timetable_entries
             (id, tenant_id, timetable_id, class_subject_id, teacher_id, room_id, time_slot_id)
         SELECT gen_random_uuid(), e.tenant_id, $3, e.class_subject_id,
                coalesce(a.teacher_id, e.teacher_id), e.room_id, e.time_slot_id
         FROM timetable_entries e
         LEFT JOIN teaching_assignments a
           ON a.tenant_id = e.tenant_id AND a.class_subject_id = e.class_subject_id
          AND a.status = 'active'
         WHERE e.tenant_id = $1 AND e.timetable_id = $2",
    )
    .bind(tenant_id)
    .bind(modele.id)
    .bind(brouillon.id)
    .execute(&mut **op)
    .await?;
    Ok(brouillon)
}

/// Cours à poser dans un brouillon.
struct Pose {
    id: Uuid,
    creneau: Uuid,
    cours: Uuid,
    enseignant: Uuid,
    salle: Option<Uuid>,
}

async fn poser(op: &mut Operation<'_>, brouillon: Uuid, pose: &Pose) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "INSERT INTO timetable_entries
             (id, tenant_id, timetable_id, class_subject_id, teacher_id, room_id, time_slot_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(pose.id)
    .bind(tenant_id)
    .bind(brouillon)
    .bind(pose.cours)
    .bind(pose.enseignant)
    .bind(pose.salle)
    .bind(pose.creneau)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Enseignant du cours, d'après son affectation active.
async fn enseignant_du_cours(
    op: &mut Operation<'_>,
    classe: &Classe,
    cours: Uuid,
) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let cours = cours_de_la_classe(op, tenant_id, classe.id)
        .await?
        .into_iter()
        .find(|c| c.id == cours)
        .ok_or_else(|| {
            ErreurApi::validation(vec![
                "class_subject_id : ce n'est pas un cours actif de la classe.".to_string(),
            ])
        })?;
    cours.teacher_id.ok_or_else(|| {
        ErreurApi::regle(
            "COURSE_WITHOUT_TEACHER",
            format!(
                "Aucun enseignant n'est affecté au cours de {}. Affectez-en un avant de le \
                 planifier.",
                cours.subject_name
            ),
        )
    })
}

async fn controler_salle(op: &mut Operation<'_>, salle: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let active: Option<(bool, String)> =
        sqlx::query_as("SELECT active, name FROM rooms WHERE tenant_id = $1 AND id = $2")
            .bind(tenant_id)
            .bind(salle)
            .fetch_optional(&mut **op)
            .await?;
    match active {
        Some((true, _)) => Ok(()),
        Some((false, nom)) => Err(ErreurApi::regle(
            "ROOM_UNAVAILABLE",
            format!("{nom} n'est pas disponible. Choisissez une autre salle."),
        )),
        None => Err(ErreurApi::validation(vec![
            "room_id : cette salle n'existe pas.".to_string(),
        ])),
    }
}

/// Place, remplace ou déplace un cours dans le brouillon de la classe.
pub async fn planifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ELABORATION).await?;
    let classe = classe_modifiable(&mut op, id, ELABORATION).await?;
    let periode = periode_modifiable(&mut op, &classe, saisie.period_id).await?;
    verrouiller_classe(&mut op, id).await?;
    let horaire = grille(&mut op, tenant_id, &[classe.education_level_id], &[]).await?;
    if !horaire.iter().any(|creneau| creneau.id == saisie.slot_id) {
        return Err(ErreurApi::validation(vec![
            "slot_id : ce créneau ne fait pas partie de l'horaire de la classe.".to_string(),
        ]));
    }
    let enseignant = enseignant_du_cours(&mut op, &classe, saisie.class_subject_id).await?;
    if let Some(salle) = saisie.room_id {
        controler_salle(&mut op, salle).await?;
    }

    let brouillon = preparer_brouillon(&mut op, &classe, periode.as_ref(), saisie.version).await?;
    let avant = cours_de_la_version(&mut op, tenant_id, brouillon.id).await?;
    let occupant = avant.iter().find(|c| c.slot_id == saisie.slot_id);
    let origine = match saisie
        .from_slot_id
        .filter(|origine| *origine != saisie.slot_id)
    {
        Some(origine) => Some(
            avant
                .iter()
                .find(|c| c.slot_id == origine && c.class_subject_id == saisie.class_subject_id)
                .ok_or_else(|| {
                    ErreurApi::introuvable(
                        "Le cours à déplacer n'est plus à cet endroit. Rechargez la grille.",
                    )
                })?,
        ),
        None => None,
    };
    let liberes: Vec<Uuid> = occupant.iter().chain(&origine).map(|c| c.id).collect();
    sqlx::query("DELETE FROM timetable_entries WHERE tenant_id = $1 AND id = ANY($2)")
        .bind(tenant_id)
        .bind(&liberes)
        .execute(&mut *op)
        .await?;
    let mut poses = vec![Pose {
        id: Uuid::now_v7(),
        creneau: saisie.slot_id,
        cours: saisie.class_subject_id,
        enseignant,
        salle: saisie.room_id,
    }];
    if let (Some(origine), Some(occupant)) = (origine, occupant) {
        poses.push(Pose {
            id: Uuid::now_v7(),
            creneau: origine.slot_id,
            cours: occupant.class_subject_id,
            enseignant: occupant.teacher_id,
            salle: occupant.room_id,
        });
    }
    for pose in &poses {
        poser(&mut op, brouillon.id, pose).await?;
    }

    // Contrôle après écriture : un refus annule toute la transaction, y compris
    // la création du brouillon.
    let apres = cours_de_la_version(&mut op, tenant_id, brouillon.id).await?;
    let conflits = conflits::du_brouillon(&mut op, tenant_id, &apres).await?;
    let (bloquants, a_confirmer): (Vec<&Conflit>, Vec<&Conflit>) = conflits
        .iter()
        .filter(|c| poses.iter().any(|pose| c.concerne(pose.id)))
        .partition(|c| c.bloquant());
    if !bloquants.is_empty() {
        return Err(refus_conflit("TIMETABLE_CONFLICT", &bloquants));
    }
    // À la rentrée, toutes les grilles sont des brouillons : la place prise dans
    // une autre se dit avant d'enregistrer, pas le jour de la publication.
    if !a_confirmer.is_empty() && !saisie.confirm_conflicts {
        return Err(refus_conflit("DRAFT_CONFLICT", &a_confirmer));
    }

    let decrire = |cours: &[Cours], ids: &[Uuid]| -> Value {
        json!({
            "class": classe.reference(),
            "period": periode_auditee(periode.as_ref()),
            "revision": brouillon.revision,
            "entries": cours.iter().filter(|c| ids.contains(&c.id)).map(Cours::json)
                .collect::<Vec<_>>(),
        })
    };
    let posees: Vec<Uuid> = poses.iter().map(|pose| pose.id).collect();
    let mut ecrit = decrire(&apres, &posees);
    noter_confirmes(&mut ecrit, a_confirmer);
    op.auditer(
        "timetable.entry_saved",
        "timetable_entry",
        Some(posees[0]),
        Some(&decrire(&avant, &liberes)),
        Some(&ecrit),
    )
    .await?;
    let vue = vue_classe(&mut op, &classe, periode.as_ref(), Some(&brouillon), true).await?;
    op.valider().await?;
    Ok(Json(vue).into_response())
}

/// Retire un cours. Depuis la version publiée, le retrait ouvre un brouillon.
pub async fn retirer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreVersion>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let introuvable = || ErreurApi::introuvable("Cours planifié introuvable.");
    let mut op = acteur.ouvrir(&etat, ELABORATION).await?;
    let entree: Option<(Uuid, Option<Uuid>, Uuid, String)> = sqlx::query_as(
        "SELECT t.class_id, t.academic_period_id, e.time_slot_id, t.status
         FROM timetable_entries e
         JOIN timetables t ON t.tenant_id = e.tenant_id AND t.id = e.timetable_id
         WHERE e.tenant_id = $1 AND e.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut *op)
    .await?;
    let (classe, periode, creneau, statut) = entree.ok_or_else(introuvable)?;
    let classe = classe_modifiable(&mut op, classe, ELABORATION)
        .await
        .map_err(|err| {
            if err.code() == "NOT_FOUND" {
                introuvable()
            } else {
                err
            }
        })?;
    let periode = periode_modifiable(&mut op, &classe, periode).await?;
    let id_periode = periode.as_ref().map(|p| p.id);
    verrouiller_classe(&mut op, classe.id).await?;
    match statut.as_str() {
        "archived" => {
            return Err(ErreurApi::conflit(
                "TIMETABLE_ARCHIVED",
                "Cette version est archivée : elle n'est plus modifiable.",
            ));
        }
        "published"
            if version(&mut op, classe.id, id_periode, "draft")
                .await?
                .is_some() =>
        {
            return Err(ErreurApi::conflit(
                "DRAFT_EXISTS",
                "Un brouillon de cet emploi du temps existe déjà : modifiez-le.",
            ));
        }
        _ => {}
    }
    let brouillon = preparer_brouillon(&mut op, &classe, periode.as_ref(), filtre.version).await?;
    let retire = cours_de_la_version(&mut op, tenant_id, brouillon.id)
        .await?
        .into_iter()
        .find(|c| c.slot_id == creneau)
        .ok_or_else(introuvable)?;
    sqlx::query("DELETE FROM timetable_entries WHERE tenant_id = $1 AND id = $2")
        .bind(tenant_id)
        .bind(retire.id)
        .execute(&mut *op)
        .await?;
    op.auditer(
        "timetable.entry_deleted",
        "timetable_entry",
        Some(retire.id),
        Some(&json!({
            "class": classe.reference(),
            "period": periode_auditee(periode.as_ref()),
            "revision": brouillon.revision,
            "entry": retire.json(),
        })),
        None,
    )
    .await?;
    let vue = vue_classe(&mut op, &classe, periode.as_ref(), Some(&brouillon), true).await?;
    op.valider().await?;
    Ok(Json(vue).into_response())
}

/// Abandonne le brouillon : la version publiée, s'il y en a une, reste en
/// vigueur. Renvoie cette version.
pub async fn abandonner(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreVersion>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ELABORATION).await?;
    let classe = classe_modifiable(&mut op, id, ELABORATION).await?;
    let periode = periode_modifiable(&mut op, &classe, filtre.period_id).await?;
    verrouiller_classe(&mut op, id).await?;
    let brouillon = version(&mut op, id, filtre.period_id, "draft")
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Cette classe n'a pas de brouillon."))?;
    if filtre
        .version
        .is_some_and(|attendue| attendue != brouillon.version)
    {
        return Err(ErreurApi::version_perimee());
    }
    let cours = cours_de_la_version(&mut op, tenant_id, brouillon.id).await?;
    sqlx::query("DELETE FROM timetables WHERE tenant_id = $1 AND id = $2 AND status = 'draft'")
        .bind(tenant_id)
        .bind(brouillon.id)
        .execute(&mut *op)
        .await?;
    op.auditer(
        "timetable.entry_deleted",
        "timetable",
        Some(brouillon.id),
        Some(&json!({
            "class": classe.reference(),
            "period": periode_auditee(periode.as_ref()),
            "revision": brouillon.revision,
            "entries": cours.iter().map(Cours::json).collect::<Vec<_>>(),
        })),
        None,
    )
    .await?;
    let publiee = version(&mut op, id, filtre.period_id, "published").await?;
    let vue = vue_classe(&mut op, &classe, periode.as_ref(), publiee.as_ref(), true).await?;
    op.valider().await?;
    Ok(Json(vue).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Copie {
    period_id: Uuid,
}

/// Ouvre le brouillon d'une période avec les cours que la classe y suit déjà :
/// la grille de son semestre, à défaut celle de l'année.
pub async fn copier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(copie): Corps<Copie>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ELABORATION).await?;
    let classe = classe_modifiable(&mut op, id, ELABORATION).await?;
    let periode = periode_modifiable(&mut op, &classe, Some(copie.period_id)).await?;
    verrouiller_classe(&mut op, id).await?;
    let nom = periode.as_ref().map_or("", |p| p.name.as_str());
    for (statut, code, message) in [
        (
            "draft",
            "DRAFT_EXISTS",
            format!("Un brouillon existe déjà pour « {nom} » : modifiez-le."),
        ),
        (
            "published",
            "TIMETABLE_EXISTS",
            format!("« {nom} » a déjà son emploi du temps : modifiez-le."),
        ),
    ] {
        if version(&mut op, id, Some(copie.period_id), statut)
            .await?
            .is_some()
        {
            return Err(ErreurApi::conflit(code, message));
        }
    }
    let modele = version_suivie(&mut op, id, periode.as_ref())
        .await?
        .ok_or_else(|| {
            ErreurApi::regle(
                "NOTHING_TO_COPY",
                "Aucun emploi du temps de l'année n'est publié pour cette classe : il n'y a rien \
                 à copier.",
            )
        })?;
    let brouillon =
        ouvrir_brouillon(&mut op, &classe, Some(copie.period_id), Some(&modele)).await?;
    let cours = cours_de_la_version(&mut op, tenant_id, brouillon.id).await?;
    op.auditer(
        "timetable.entry_saved",
        "timetable",
        Some(brouillon.id),
        None,
        Some(&json!({
            "class": classe.reference(),
            "period": periode_auditee(periode.as_ref()),
            "revision": brouillon.revision,
            "copied_revision": modele.revision,
            "entries": cours.iter().map(Cours::json).collect::<Vec<_>>(),
        })),
    )
    .await?;
    let vue = vue_classe(&mut op, &classe, periode.as_ref(), Some(&brouillon), true).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(vue)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct FiltreOptions {
    slot_id: Uuid,
    /// Période planifiée ; absente, toute l'année.
    period_id: Option<Uuid>,
}

#[derive(Debug, sqlx::FromRow)]
struct SalleProposee {
    id: Uuid,
    code: String,
    name: String,
    capacity: Option<i32>,
    room_type: String,
    campus_id: Option<Uuid>,
    campus_name: Option<String>,
}

/// Cours et salles qu'on peut placer dans une case, avec la raison d'une
/// indisponibilité : le conflit s'explique avant d'être tenté.
pub async fn options(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreOptions>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ELABORATION).await?;
    let classe = classe_modifiable(&mut op, id, ELABORATION).await?;
    periode_modifiable(&mut op, &classe, filtre.period_id).await?;
    let creneau = grille(&mut op, tenant_id, &[classe.education_level_id], &[])
        .await?
        .into_iter()
        .find(|c| c.id == filtre.slot_id)
        .ok_or_else(|| {
            ErreurApi::introuvable("Créneau introuvable dans l'horaire de la classe.")
        })?;
    let base = match version(&mut op, id, filtre.period_id, "draft").await? {
        Some(brouillon) => Some(brouillon),
        None => version(&mut op, id, filtre.period_id, "published").await?,
    };
    let planifies = match &base {
        Some(base) => cours_de_la_version(&mut op, tenant_id, base.id).await?,
        None => Vec::new(),
    };
    // Cours des autres classes au même moment ; les versions publiées d'abord,
    // pour que le motif bloquant l'emporte sur un simple brouillon.
    let ailleurs = sqlx::query_as(requete_seances!(
        "t.academic_year_id = $2 AND t.class_id <> $3 AND t.status IN ('published', 'draft')
         AND s.day_of_week = $4 AND s.start_time < $6 AND s.end_time > $5"
    ))
    .bind(tenant_id)
    .bind(classe.academic_year_id)
    .bind(id)
    .bind(creneau.day_of_week)
    .bind(creneau.start_time)
    .bind(creneau.end_time)
    .fetch_all(&mut *op)
    .await?;
    let mut ailleurs = avec_libelles(&mut op, tenant_id, ailleurs).await?;
    let calendrier = Calendrier::charger(&mut op, tenant_id, &[classe.academic_year_id]).await?;
    let planifiee = Portee {
        annee: classe.academic_year_id,
        classe: id,
        periode: filtre.period_id,
    };
    ailleurs.retain(|c| calendrier.meme_jour(planifiee, Portee::du_cours(c), c.day_of_week));
    ailleurs.sort_by_key(|c| c.timetable_status != "published");
    let mut enseignants: HashMap<Uuid, &Cours> = HashMap::new();
    let mut salles_prises: HashMap<Uuid, &Cours> = HashMap::new();
    for c in &ailleurs {
        enseignants.entry(c.teacher_id).or_insert(c);
        if let Some(salle) = c.room_id {
            salles_prises.entry(salle).or_insert(c);
        }
    }
    let occupation = |autre: Option<&&Cours>| -> (bool, Value) {
        match autre {
            Some(c) => {
                let publie = c.timetable_status == "published";
                let suffixe = if publie { "" } else { " (brouillon)" };
                (
                    !publie,
                    json!({
                        "blocking": publie,
                        "message": format!(
                            "{} – {}, {}{suffixe}",
                            crate::commun::heure(c.start_time),
                            crate::commun::heure(c.end_time),
                            c.class_name
                        ),
                        "class": reference(c.class_id, &c.class_name),
                    }),
                )
            }
            None => (true, Value::Null),
        }
    };

    let cours: Vec<Value> = cours_de_la_classe(&mut op, tenant_id, id)
        .await?
        .iter()
        .map(|c| {
            let (libre, motif) = occupation(c.teacher_id.and_then(|t| enseignants.get(&t)));
            let mut valeur = c.json(&planifies);
            valeur["available"] = json!(libre && c.teacher_id.is_some());
            valeur["busy"] = motif;
            valeur
        })
        .collect();
    let mut salles: Vec<SalleProposee> = sqlx::query_as(
        "SELECT r.id, r.code, r.name, r.capacity, r.room_type, r.campus_id, c.name AS campus_name
         FROM rooms r LEFT JOIN campuses c ON c.tenant_id = r.tenant_id AND c.id = r.campus_id
         WHERE r.tenant_id = $1 AND r.active ORDER BY r.code",
    )
    .bind(tenant_id)
    .fetch_all(&mut *op)
    .await?;
    salles.sort_by_cached_key(|salle| normaliser(&salle.name));
    let salles: Vec<Value> = salles
        .iter()
        .map(|salle| {
            let (libre, motif) = occupation(salles_prises.get(&salle.id));
            json!({
                "id": salle.id,
                "code": salle.code,
                "name": salle.name,
                "capacity": salle.capacity,
                "room_type": salle.room_type,
                "campus": salle.campus_id.map(|id| json!({
                    "id": id, "name": salle.campus_name,
                })),
                "available": libre,
                "busy": motif,
            })
        })
        .collect();
    let effectif: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM enrollments
         WHERE tenant_id = $1 AND class_id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({
        "slot": creneau.json(),
        "current": planifies.iter().find(|c| c.slot_id == creneau.id).map(Cours::json),
        "student_count": effectif,
        "courses": cours,
        "rooms": salles,
    }))
    .into_response())
}
