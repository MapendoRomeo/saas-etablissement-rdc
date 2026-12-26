//! Contrôle et publication d'un emploi du temps (US-09-03).

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use socle::notifier::{Notification, comptes_des_eleves};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};

use crate::brouillon::{FiltreVersion, refus_conflit};
use crate::commun::{
    Classe, Cours, CoursDeClasse, Creneau, ELABORATION, PUBLICATION, Periode, Version,
    classe_modifiable, cours_de_la_classe, cours_de_la_version, grille, periode_modifiable,
    verrouiller_annee, verrouiller_classe, version, version_suivie,
};
use crate::conflits::{self, Conflit};
use crate::lecture::vue_classe;
use crate::reglages::{Depassement, Reglages, depassements};

/// Défaut d'un emploi du temps qui n'est pas une double réservation.
#[derive(Debug, Clone)]
pub struct Anomalie {
    code: &'static str,
    message: String,
    cours: Vec<Uuid>,
}

pub fn json_anomalies(anomalies: &[Anomalie]) -> Value {
    anomalies
        .iter()
        .map(|a| json!({ "code": a.code, "message": a.message, "entry_ids": a.cours }))
        .collect()
}

/// Cours planifiés devenus invalides : cours ou salle retirés, enseignant
/// parti ou remplacé, créneau sorti de l'horaire. Une ligne par cause.
pub fn anomalies(cours: &[Cours], creneaux: &[Creneau], classe: &Classe) -> Vec<Anomalie> {
    let niveau = Some(classe.education_level_id);
    let horaire_propre = creneaux
        .iter()
        .any(|c| c.active && c.education_level_id == niveau);
    let dans_l_horaire = |id: Uuid| {
        creneaux.iter().any(|c| {
            c.id == id
                && c.active
                && (c.education_level_id == niveau
                    || (c.education_level_id.is_none() && !horaire_propre))
        })
    };
    let mut trouvees: Vec<(Uuid, Anomalie)> = Vec::new();
    let mut signaler =
        |cause: Uuid, code: &'static str, message: String, cours: Uuid| match trouvees
            .iter_mut()
            .find(|(autre, anomalie)| *autre == cause && anomalie.code == code)
        {
            Some((_, anomalie)) => anomalie.cours.push(cours),
            None => trouvees.push((
                cause,
                Anomalie {
                    code,
                    message,
                    cours: vec![cours],
                },
            )),
        };
    for c in cours {
        let matiere = &c.subject_name;
        if !c.course_active {
            signaler(
                c.class_subject_id,
                "COURSE_INACTIVE",
                format!("{matiere} ne fait plus partie des cours de la classe."),
                c.id,
            );
        } else if !c.assigned {
            signaler(
                c.class_subject_id,
                "COURSE_WITHOUT_TEACHER",
                format!("{matiere} n'a plus d'enseignant affecté."),
                c.id,
            );
        } else if !c.teacher_current {
            signaler(
                c.class_subject_id,
                "TEACHER_CHANGED",
                format!("{matiere} a changé d'enseignant depuis la publication."),
                c.id,
            );
        }
        if let (Some(salle), Some(false)) = (c.room_id, c.room_active) {
            signaler(
                salle,
                "ROOM_INACTIVE",
                format!(
                    "{} n'est plus disponible.",
                    c.room_name.as_deref().unwrap_or("La salle")
                ),
                c.id,
            );
        }
        if !dans_l_horaire(c.slot_id) {
            signaler(
                c.slot_id,
                "SLOT_INACTIVE",
                format!(
                    "Le créneau « {} » ({}) ne fait plus partie de l'horaire de la classe.",
                    c.slot_label,
                    c.moment()
                ),
                c.id,
            );
        }
    }
    trouvees.into_iter().map(|(_, anomalie)| anomalie).collect()
}

/// Écart entre la version remplacée et le brouillon, créneau par créneau.
#[derive(Debug, Default)]
struct Changements {
    ajoutes: Vec<Cours>,
    retires: Vec<Cours>,
    /// Avant, après.
    modifies: Vec<(Cours, Cours)>,
}

impl Changements {
    fn entre(avant: &[Cours], apres: &[Cours]) -> Self {
        let mut changements = Self::default();
        for nouveau in apres {
            match avant.iter().find(|c| c.slot_id == nouveau.slot_id) {
                None => changements.ajoutes.push(nouveau.clone()),
                Some(ancien)
                    if ancien.class_subject_id != nouveau.class_subject_id
                        || ancien.teacher_id != nouveau.teacher_id
                        || ancien.room_id != nouveau.room_id =>
                {
                    changements.modifies.push((ancien.clone(), nouveau.clone()));
                }
                Some(_) => {}
            }
        }
        changements.retires = avant
            .iter()
            .filter(|ancien| !apres.iter().any(|c| c.slot_id == ancien.slot_id))
            .cloned()
            .collect();
        changements
    }

    fn est_vide(&self) -> bool {
        self.ajoutes.is_empty() && self.retires.is_empty() && self.modifies.is_empty()
    }

    /// Enseignants dont les heures changent.
    fn enseignants(&self) -> Vec<Uuid> {
        self.ajoutes
            .iter()
            .chain(&self.retires)
            .chain(
                self.modifies
                    .iter()
                    .flat_map(|(avant, apres)| [avant, apres]),
            )
            .map(|c| c.teacher_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn json(&self) -> Value {
        json!({
            "added": self.ajoutes.iter().map(Cours::json).collect::<Vec<_>>(),
            "removed": self.retires.iter().map(Cours::json).collect::<Vec<_>>(),
            "modified": self.modifies.iter().map(|(avant, apres)| json!({
                "before": avant.json(), "after": apres.json(),
            })).collect::<Vec<_>>(),
        })
    }
}

/// Comptes à prévenir : enseignants dont les heures changent, puis élèves de la
/// classe et leurs responsables. Personne n'est prévenu deux fois, ni l'auteur.
struct Destinataires {
    enseignants: Vec<Uuid>,
    familles: Vec<Uuid>,
}

async fn destinataires(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    auteur: Uuid,
    classe: Uuid,
    changements: &Changements,
) -> Result<Destinataires, sqlx::Error> {
    if changements.est_vide() {
        return Ok(Destinataires {
            enseignants: Vec::new(),
            familles: Vec::new(),
        });
    }
    let mut enseignants: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT p.user_id
         FROM teachers t JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE t.tenant_id = $1 AND t.id = ANY($2) AND p.user_id IS NOT NULL",
    )
    .bind(tenant_id)
    .bind(changements.enseignants())
    .fetch_all(&mut *conn)
    .await?;
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT student_id FROM enrollments
         WHERE tenant_id = $1 AND class_id = $2 AND status = 'active'",
    )
    .bind(tenant_id)
    .bind(classe)
    .fetch_all(&mut *conn)
    .await?;
    let mut familles = comptes_des_eleves(conn, tenant_id, &eleves).await?;
    enseignants.retain(|compte| *compte != auteur);
    familles.retain(|compte| *compte != auteur && !enseignants.contains(compte));
    Ok(Destinataires {
        enseignants,
        familles,
    })
}

/// État d'un brouillon au regard de la publication.
struct Controle {
    cours: Vec<Cours>,
    conflits: Vec<Conflit>,
    anomalies: Vec<Anomalie>,
    /// Version que le brouillon remplacera, archivée à la publication.
    publiee: Option<Version>,
    /// Pour la première grille d'une période : celle que la classe y suit
    /// encore. Elle reste publiée pour le reste de l'année.
    suivie: Option<Version>,
    changements: Changements,
    programme: Vec<CoursDeClasse>,
    depassements: Vec<Depassement>,
    reglages: Reglages,
}

impl Controle {
    async fn de(
        op: &mut Operation<'_>,
        classe: &Classe,
        periode: Option<&Periode>,
        brouillon: &Version,
    ) -> Result<Self, ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let cours = cours_de_la_version(op, tenant_id, brouillon.id).await?;
        let utilises: Vec<Uuid> = cours.iter().map(|c| c.slot_id).collect();
        let creneaux = grille(op, tenant_id, &[classe.education_level_id], &utilises).await?;
        let conflits = conflits::du_brouillon(op, tenant_id, &cours).await?;
        let publiee = version(op, classe.id, brouillon.academic_period_id, "published").await?;
        let suivie = match &publiee {
            Some(_) => None,
            None => version_suivie(op, classe.id, periode).await?,
        };
        let anciens = match publiee.as_ref().or(suivie.as_ref()) {
            Some(ancienne) => cours_de_la_version(op, tenant_id, ancienne.id).await?,
            None => Vec::new(),
        };
        let programme = cours_de_la_classe(op, tenant_id, classe.id).await?;
        Ok(Self {
            depassements: depassements(&programme, &cours),
            reglages: Reglages::charger(op).await?,
            programme,
            anomalies: anomalies(&cours, &creneaux, classe),
            changements: Changements::entre(&anciens, &cours),
            cours,
            conflits,
            publiee,
            suivie,
        })
    }

    fn bloquants(&self) -> Vec<&Conflit> {
        self.conflits.iter().filter(|c| c.bloquant()).collect()
    }

    /// L'école exige que les heures prévues ne soient pas dépassées.
    fn heures_refusees(&self) -> bool {
        self.reglages.bloque_les_depassements() && !self.depassements.is_empty()
    }
}

fn sans_brouillon() -> ErreurApi {
    ErreurApi::conflit("NO_DRAFT", "Cette classe n'a pas de brouillon à publier.")
}

/// Récapitulatif avant publication.
pub async fn verifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreVersion>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ELABORATION).await?;
    let classe = classe_modifiable(&mut op, id, ELABORATION).await?;
    let periode = periode_modifiable(&mut op, &classe, filtre.period_id).await?;
    let brouillon = version(&mut op, id, filtre.period_id, "draft")
        .await?
        .ok_or_else(sans_brouillon)?;
    let controle = Controle::de(&mut op, &classe, periode.as_ref(), &brouillon).await?;
    let prevenus = destinataires(
        &mut op,
        tenant_id,
        acteur.user_id(),
        id,
        &controle.changements,
    )
    .await?;
    op.valider().await?;
    let resume = |version: Option<&Version>| {
        json!(version.map(|v| json!({
            "revision": v.revision, "published_at": v.published_at,
        })))
    };
    Ok(Json(json!({
        "class": classe.reference(),
        "period": periode.as_ref().map(Periode::json),
        "revision": brouillon.revision,
        "version": brouillon.version,
        "published": resume(controle.publiee.as_ref()),
        "followed": resume(controle.suivie.as_ref()),
        "ready": !controle.cours.is_empty()
            && controle.bloquants().is_empty()
            && controle.anomalies.is_empty()
            && !controle.heures_refusees(),
        "entry_count": controle.cours.len(),
        "conflicts": controle.conflits.iter().map(Conflit::json).collect::<Vec<_>>(),
        "issues": json_anomalies(&controle.anomalies),
        "courses": controle.programme.iter().map(|c| c.json(&controle.cours))
            .collect::<Vec<_>>(),
        "hours": {
            "blocking": controle.reglages.bloque_les_depassements(),
            "exceeded": controle.depassements.iter().map(Depassement::json).collect::<Vec<_>>(),
        },
        "changes": controle.changements.json(),
        "recipients": {
            "teachers": prevenus.enseignants.len(),
            "families": prevenus.familles.len(),
        },
    }))
    .into_response())
}

pub async fn publier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtre): Query<FiltreVersion>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, PUBLICATION).await?;
    let classe = classe_modifiable(&mut op, id, PUBLICATION).await?;
    let periode = periode_modifiable(&mut op, &classe, filtre.period_id).await?;
    verrouiller_annee(&mut op, classe.academic_year_id).await?;
    verrouiller_classe(&mut op, id).await?;
    let brouillon = version(&mut op, id, filtre.period_id, "draft")
        .await?
        .ok_or_else(sans_brouillon)?;
    if filtre
        .version
        .is_some_and(|attendue| attendue != brouillon.version)
    {
        return Err(ErreurApi::version_perimee());
    }

    let controle = Controle::de(&mut op, &classe, periode.as_ref(), &brouillon).await?;
    if controle.cours.is_empty() {
        return Err(ErreurApi::regle(
            "TIMETABLE_EMPTY",
            "Placez au moins un cours avant de publier.",
        ));
    }
    let bloquants = controle.bloquants();
    if !bloquants.is_empty() {
        return Err(refus_conflit("TIMETABLE_CONFLICT", &bloquants));
    }
    if !controle.anomalies.is_empty() {
        let messages: Vec<&str> = controle
            .anomalies
            .iter()
            .map(|a| a.message.as_str())
            .collect();
        return Err(ErreurApi::regle("TIMETABLE_INVALID", messages.join(" "))
            .avec_donnees(json!({ "issues": json_anomalies(&controle.anomalies) })));
    }
    if controle.heures_refusees() {
        return Err(ErreurApi::regle(
            "HOURS_EXCEEDED",
            "Votre école ne publie pas un emploi du temps qui dépasse les heures prévues.",
        )
        .avec_details(
            controle
                .depassements
                .iter()
                .map(Depassement::message)
                .collect(),
        )
        .avec_donnees(json!({
            "exceeded": controle.depassements.iter().map(Depassement::json).collect::<Vec<_>>(),
        })));
    }

    // La version publiée fige l'enseignant affecté ce jour.
    sqlx::query(
        "UPDATE timetable_entries e SET teacher_id = a.teacher_id, updated_at = now()
         FROM teaching_assignments a
         WHERE e.tenant_id = $1 AND e.timetable_id = $2 AND a.tenant_id = e.tenant_id
           AND a.class_subject_id = e.class_subject_id AND a.status = 'active'
           AND a.teacher_id <> e.teacher_id",
    )
    .bind(tenant_id)
    .bind(brouillon.id)
    .execute(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE timetables SET status = 'archived', version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND class_id = $2 AND status = 'published'
           AND academic_period_id IS NOT DISTINCT FROM $3",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(brouillon.academic_period_id)
    .execute(&mut *op)
    .await?;
    let publiee: Version = sqlx::query_as(
        "UPDATE timetables SET status = 'published', published_at = now(), published_by = $3,
                version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2
         RETURNING id, academic_period_id, revision, status, published_at, updated_at, version",
    )
    .bind(tenant_id)
    .bind(brouillon.id)
    .bind(acteur.user_id())
    .fetch_one(&mut *op)
    .await?;

    let prevenus = destinataires(
        &mut op,
        tenant_id,
        acteur.user_id(),
        id,
        &controle.changements,
    )
    .await?;
    let (enseignants, familles) = prevenir(
        &mut op,
        &classe,
        periode.as_ref(),
        &publiee,
        controle.publiee.is_none() && controle.suivie.is_none(),
        &prevenus,
    )
    .await?;
    let resume = |version: &Version, seances: usize| {
        json!({
            "class": classe.reference(),
            "period": periode.as_ref().map(|p| &p.name),
            "revision": version.revision,
            "entry_count": seances,
        })
    };
    let avant = controle.publiee.as_ref().map(|ancienne| {
        let changements = &controle.changements;
        resume(
            ancienne,
            controle.cours.len() + changements.retires.len() - changements.ajoutes.len(),
        )
    });
    let mut apres = resume(&publiee, controle.cours.len());
    apres["changes"] = controle.changements.json();
    op.auditer(
        "timetable.published",
        "timetable",
        Some(publiee.id),
        avant.as_ref(),
        Some(&apres),
    )
    .await?;
    let mut vue = vue_classe(&mut op, &classe, periode.as_ref(), Some(&publiee), true).await?;
    vue["notified"] = json!({ "teachers": enseignants, "families": familles });
    op.valider().await?;
    Ok(Json(vue).into_response())
}

/// Dépose les notifications ; renvoie les nombres réellement écrits, les
/// préférences de chacun étant respectées.
async fn prevenir(
    op: &mut Operation<'_>,
    classe: &Classe,
    periode: Option<&Periode>,
    publiee: &Version,
    premiere: bool,
    prevenus: &Destinataires,
) -> Result<(u64, u64), ErreurApi> {
    // Un changement qui ne vaut que pour une période se lit avec ses dates :
    // il est souvent annoncé des semaines à l'avance.
    let nom = &match periode {
        None => classe.display_name.clone(),
        Some(periode) => format!(
            "{}, {} (du {} au {}),",
            classe.display_name,
            periode.name,
            periode.start_date.format("%d/%m/%Y"),
            periode.end_date.format("%d/%m/%Y")
        ),
    };
    let (titre, aux_enseignants, aux_familles) = if premiere {
        (
            "Emploi du temps publié",
            format!(
                "L'emploi du temps de la classe {nom} est publié. Consultez vos heures de cours."
            ),
            format!("L'emploi du temps de la classe {nom} est disponible."),
        )
    } else {
        (
            "Emploi du temps modifié",
            match periode {
                None => format!("Vos heures de cours changent dans la classe {nom}."),
                Some(_) => format!("Vos heures de cours pour la classe {nom} changent."),
            },
            format!("L'emploi du temps de la classe {nom} a été modifié."),
        )
    };
    let donnees = json!({
        "class_id": classe.id, "timetable_id": publiee.id, "revision": publiee.revision,
    });
    let enseignants = op
        .notifier(
            &prevenus.enseignants,
            &Notification {
                type_code: "timetable.published",
                titre,
                corps: &aux_enseignants,
                lien: Some("/scolarite/emploi-du-temps"),
                donnees: donnees.clone(),
            },
        )
        .await?;
    let familles = op
        .notifier(
            &prevenus.familles,
            &Notification {
                type_code: "timetable.published",
                titre,
                corps: &aux_familles,
                lien: Some("/famille"),
                donnees,
            },
        )
        .await?;
    Ok((enseignants, familles))
}
