//! Grille de saisie, correction d'une note publiée et son historique
//! (US-11-03, US-11-04).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use kernel::texte::nom_affiche;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_des_eleves};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{CoursModifiables, EvaluationCiblee, Usage};
use crate::calcul::arrondir_affichage;
use crate::dossier::{self, Comptees, Dossier};
use crate::erreurs::{Echec, NOTE_HORS_BORNES, PERIODE_VERROUILLEE};
use crate::evaluations::{Evaluation, relire};
use crate::saisie::{
    COMMENTAIRE_MAX, Issue, LigneSaisie, LigneTraitee, champ_present, ecrire_notes, verifier_note,
};

const LIGNES_MAX: usize = 300;
const MOTIF_MIN: usize = 5;
const MOTIF_MAX: usize = 500;

/// Motif saisi, nettoyé, assez long pour être relu un an plus tard.
pub fn motif(texte: &str, invite: &str) -> Result<String, ErreurApi> {
    let texte = texte.trim();
    if (MOTIF_MIN..=MOTIF_MAX).contains(&texte.chars().count()) {
        Ok(texte.to_string())
    } else {
        Err(ErreurApi::validation(vec![format!(
            "reason : {invite}, en {MOTIF_MIN} à {MOTIF_MAX} caractères."
        )]))
    }
}

#[derive(sqlx::FromRow)]
struct LigneGrille {
    enrollment_id: Uuid,
    student_id: Uuid,
    matricule: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    inscrit: bool,
    entree: NaiveDate,
    mark_id: Option<Uuid>,
    score: Option<Decimal>,
    is_absent: Option<bool>,
    comment: Option<String>,
    status: Option<String>,
    version: Option<i64>,
    updated_at: Option<DateTime<Utc>>,
}

/// Élèves de la classe, et ceux qui l'ont quittée en y laissant une note.
async fn grille(
    op: &mut Operation<'_>,
    evaluation: &Evaluation,
) -> Result<Vec<LigneGrille>, ErreurApi> {
    Ok(sqlx::query_as(
        "WITH concernes AS (
             SELECT i.id FROM enrollments i
             WHERE i.tenant_id = $1 AND i.class_id = $2 AND i.status IN ('active', 'completed')
             UNION
             SELECT n.enrollment_id FROM marks n WHERE n.tenant_id = $1 AND n.evaluation_id = $3)
         SELECT i.id AS enrollment_id, s.id AS student_id, s.matricule, p.last_name, p.middle_name,
                p.first_name, i.class_id = $2 AND i.status IN ('active', 'completed') AS inscrit,
                coalesce((SELECT max(h.start_date) FROM enrollment_class_history h
                          WHERE h.tenant_id = i.tenant_id AND h.enrollment_id = i.id
                            AND h.class_id = $2), i.enrollment_date) AS entree,
                n.id AS mark_id, n.score, n.is_absent, n.comment, n.status, n.version, n.updated_at
         FROM concernes
         JOIN enrollments i ON i.tenant_id = $1 AND i.id = concernes.id
         JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         LEFT JOIN marks n
           ON n.tenant_id = i.tenant_id AND n.enrollment_id = i.id AND n.evaluation_id = $3
         ORDER BY p.search_name, s.matricule",
    )
    .bind(op.acteur.tenant_id())
    .bind(evaluation.class_id)
    .bind(evaluation.id)
    .fetch_all(&mut **op)
    .await?)
}

/// Élèves qui n'ont pas droit au repêchage, avec leur pourcentage dans le cours : la
/// note qu'on leur donnerait ne compterait pas.
async fn exclus_du_repechage(
    op: &mut Operation<'_>,
    evaluation: &Evaluation,
) -> Result<HashMap<Uuid, Decimal>, ErreurApi> {
    if !evaluation.est_un_repechage() {
        return Ok(HashMap::new());
    }
    let dossier = Dossier::charger(
        op,
        evaluation.class_id,
        evaluation.periode(),
        Some(evaluation.class_subject_id),
        Comptees::Publiees,
    )
    .await?;
    // L'éligibilité se juge sur le semestre, premier du dossier.
    let Some(semestre) = dossier.periodes.first().map(|periode| periode.id) else {
        return Ok(HashMap::new());
    };
    Ok(dossier
        .calculer(semestre)
        .into_iter()
        .filter(|ligne| ligne.resultat.repechage_ferme)
        .filter_map(|ligne| Some((ligne.inscription, ligne.resultat.total?.pourcentage)))
        .collect())
}

async fn repondre(
    op: &mut Operation<'_>,
    id: Uuid,
    lignes: Option<&[LigneTraitee]>,
) -> Result<Value, ErreurApi> {
    let evaluation = relire(op, id).await?;
    let saisie = CoursModifiables::charger(op, "grade.update").await?;
    let verrou = evaluation.verrou(&saisie);
    let eleves = grille(op, &evaluation).await?;
    let exclus = exclus_du_repechage(op, &evaluation).await?;
    let mut corps = json!({
        "evaluation": evaluation.json(&saisie),
        "editable": verrou.is_none(),
        "lock_reason": verrou,
        "can_correct": evaluation.publiee()
            && saisie.couvre(evaluation.class_subject_id, evaluation.class_id),
        "marks": eleves.iter().map(|ligne| json!({
            "enrollment_id": ligne.enrollment_id,
            "student": {
                "id": ligne.student_id, "matricule": ligne.matricule,
                "display_name": nom_affiche(
                    &ligne.last_name, ligne.middle_name.as_deref(), &ligne.first_name),
            },
            "mark_id": ligne.mark_id,
            "score": ligne.score,
            "is_absent": ligne.is_absent.unwrap_or(false),
            "comment": ligne.comment,
            "status": ligne.status.as_deref().unwrap_or("draft"),
            "version": ligne.version,
            "updated_at": ligne.updated_at,
            // Hors classe : la note reste visible mais ne se saisit plus.
            "enrolled": ligne.inscrit,
            // Arrivé après l'évaluation : sa note n'est pas attendue.
            "joined_after": ligne.entree > evaluation.date(),
            // Repêchage fermé à cet élève : son pourcentage, au-dessus du seuil.
            "remedial_closed_at": exclus.get(&ligne.enrollment_id).copied().map(arrondir_affichage),
        })).collect::<Vec<_>>(),
    });
    if let Some(lignes) = lignes {
        let conflits = lignes
            .iter()
            .filter(|ligne| ligne.status == Issue::Conflict)
            .count();
        corps["results"] = json!(lignes);
        corps["conflict_count"] = json!(conflits);
    }
    Ok(corps)
}

/// `GET /assessment/evaluations/{id}/marks`.
pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.read").await?;
    EvaluationCiblee::charger(&mut op, id, Usage::Lecture)
        .await?
        .exiger_lecture(&mut op, "grade.read")
        .await?;
    let corps = repondre(&mut op, id, None).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Deserialize)]
pub struct Saisie {
    marks: Vec<LigneSaisie>,
}

/// `PUT /assessment/evaluations/{id}/marks` : `results` dit ce qu'il est advenu
/// de chaque ligne ; une ligne en conflit n'empêche pas les autres.
pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    if saisie.marks.is_empty() || saisie.marks.len() > LIGNES_MAX {
        return Err(ErreurApi::validation(vec![format!(
            "marks : envoyez de 1 à {LIGNES_MAX} notes."
        )]));
    }
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["grade.create", "grade.update"])
        .await?;
    let permission = if op.peut("grade.update") {
        "grade.update"
    } else {
        "grade.create"
    };
    let evaluation = EvaluationCiblee::charger(&mut op, id, Usage::SaisieDeNotes).await?;
    evaluation.exiger_ecriture(&mut op, permission).await?;
    let lignes = ecrire_notes(&mut op, &evaluation, &saisie.marks, None).await?;
    let corps = repondre(&mut op, id, Some(&lignes)).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(sqlx::FromRow)]
struct NotePubliee {
    evaluation_id: Uuid,
    enrollment_id: Uuid,
    student_id: Uuid,
    score: Option<Decimal>,
    is_absent: bool,
    comment: Option<String>,
    status: String,
    version: i64,
}

fn note_introuvable() -> Echec {
    Echec::introuvable("Note introuvable.")
}

async fn note(op: &mut Operation<'_>, id: Uuid) -> Result<NotePubliee, Echec> {
    sqlx::query_as(
        "SELECT n.evaluation_id, n.enrollment_id, i.student_id, n.score, n.is_absent, n.comment,
                n.status, n.version
         FROM marks n
         JOIN enrollments i ON i.tenant_id = n.tenant_id AND i.id = n.enrollment_id
         WHERE n.tenant_id = $1 AND n.id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(note_introuvable)
}

/// Même réponse pour une note inconnue et une note hors périmètre.
fn masquer(echec: Echec) -> Echec {
    match echec {
        Echec::Introuvable(_) => note_introuvable(),
        autre => autre,
    }
}

#[derive(Deserialize)]
pub struct Correction {
    score: Option<Decimal>,
    #[serde(default)]
    is_absent: bool,
    /// Absent : commentaire inchangé ; nul ou vide : effacé.
    #[serde(default, deserialize_with = "champ_present")]
    comment: Option<Option<String>>,
    reason: String,
    version: i64,
}

/// `POST /assessment/marks/{id}/correct` : seule façon de changer une note
/// publiée, ou son commentaire. L'ancienne valeur, l'auteur, le motif et la date sont
/// conservés (`mark_revisions`), et la famille est prévenue si elle voit la note.
pub async fn corriger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(correction): Corps<Correction>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.update").await?;
    let evaluation_id = note(&mut op, id).await?.evaluation_id;
    let evaluation = EvaluationCiblee::charger(&mut op, evaluation_id, Usage::Modification)
        .await
        .map_err(masquer)?;
    evaluation
        .exiger_ecriture(&mut op, "grade.update")
        .await
        .map_err(masquer)?;
    // Relue sous le verrou de l'évaluation : deux corrections se suivent.
    let actuelle = note(&mut op, id).await?;
    if !evaluation.publiee() {
        return Err(ErreurApi::conflit(
            "MARK_NOT_PUBLISHED",
            "Cette note n'est pas publiée : modifiez-la dans la grille de saisie.",
        ));
    }
    if evaluation.year_status != "active"
        || evaluation.period_status == "locked"
        || evaluation.parent_status.as_deref() == Some("locked")
    {
        return Err(ErreurApi::regle(
            PERIODE_VERROUILLEE,
            "Cette période est verrouillée : la direction doit la rouvrir avant toute correction.",
        ));
    }
    // Après la fin de la saisie, seule la direction de la classe corrige encore.
    if evaluation.fenetre().saisie_ouverte().is_err()
        && !op
            .perimetre("grade.publish")
            .await?
            .couvre_classe(evaluation.class_id)
    {
        return Err(ErreurApi::regle(
            PERIODE_VERROUILLEE,
            "La saisie de cette période est fermée : adressez-vous à la direction.",
        ));
    }
    let motif = motif(&correction.reason, "expliquez la correction")?;
    let commentaire = match &correction.comment {
        None => actuelle.comment.clone(),
        Some(nouveau) => nouveau
            .as_deref()
            .map(str::trim)
            .filter(|texte| !texte.is_empty())
            .map(str::to_string),
    };
    if commentaire
        .as_deref()
        .is_some_and(|texte| texte.chars().count() > COMMENTAIRE_MAX)
    {
        return Err(ErreurApi::validation(vec![format!(
            "comment : {COMMENTAIRE_MAX} caractères au plus."
        )]));
    }
    verifier_note(
        "score",
        correction.score,
        correction.is_absent,
        evaluation.max_score,
    )
    .map_err(|erreur| {
        Echec::Regle(
            NOTE_HORS_BORNES,
            "La note corrigée n'est pas valide.".into(),
            vec![erreur],
        )
    })?;
    if correction.version != actuelle.version {
        return Err(ErreurApi::version_perimee().avec_donnees(json!({
            "mark_id": id, "score": actuelle.score, "is_absent": actuelle.is_absent,
            "comment": actuelle.comment, "status": actuelle.status, "version": actuelle.version,
        })));
    }
    let note_changee =
        correction.score != actuelle.score || correction.is_absent != actuelle.is_absent;
    if !note_changee && commentaire == actuelle.comment {
        return Err(ErreurApi::validation(vec![
            "score : la note est déjà enregistrée avec cette valeur et ce commentaire.".to_string(),
        ]));
    }
    let tenant = acteur.tenant_id();
    sqlx::query(
        "INSERT INTO mark_revisions
             (id, tenant_id, mark_id, old_score, new_score, old_absent, new_absent, reason,
              changed_by, old_comment, new_comment)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant)
    .bind(id)
    .bind(actuelle.score)
    .bind(correction.score)
    .bind(actuelle.is_absent)
    .bind(correction.is_absent)
    .bind(&motif)
    .bind(acteur.user_id())
    .bind(&actuelle.comment)
    .bind(&commentaire)
    .execute(&mut *op)
    .await?;
    let (version, modifiee): (i64, DateTime<Utc>) = sqlx::query_as(
        "UPDATE marks
         SET score = $3, is_absent = $4, comment = $5, status = 'corrected', updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2
         RETURNING version, updated_at",
    )
    .bind(tenant)
    .bind(id)
    .bind(correction.score)
    .bind(correction.is_absent)
    .bind(&commentaire)
    .fetch_one(&mut *op)
    .await?;
    op.auditer(
        "mark.corrected",
        "mark",
        Some(id),
        Some(&json!({
            "score": actuelle.score, "is_absent": actuelle.is_absent, "comment": actuelle.comment,
        })),
        Some(&json!({
            "score": correction.score, "is_absent": correction.is_absent, "comment": commentaire,
            "reason": motif,
            "evaluation": evaluation.title, "subject": evaluation.subject_name,
            "enrollment_id": actuelle.enrollment_id,
        })),
    )
    .await?;
    // Masquée aux familles, la note n'a pas à leur être annoncée.
    let visible = evaluation.hidden_at.is_none();
    if visible {
        let comptes = comptes_des_eleves(&mut op, tenant, &[actuelle.student_id]).await?;
        let objet = if note_changee {
            "une note"
        } else {
            "le commentaire d'une note"
        };
        op.notifier(
            &comptes,
            &Notification {
                type_code: "mark.corrected",
                titre: "Note corrigée",
                corps: &format!(
                    "{} : {objet} de « {} » a été corrigé{}.",
                    evaluation.subject_name,
                    evaluation.title,
                    if note_changee { "e" } else { "" }
                ),
                lien: Some("/famille"),
                donnees: json!({ "evaluation_id": evaluation.id, "mark_id": id }),
            },
        )
        .await?;
    }
    dossier::actualiser_cours(&mut op, &evaluation).await?;
    // Un bulletin déjà publié ne change pas : il se corrige par avenant. Il ne porte
    // pas les commentaires.
    let bulletins: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM report_cards
         WHERE tenant_id = $1 AND enrollment_id = $2 AND status = 'published' AND $5
           AND (period_id IS NULL OR period_id = $3 OR period_id = $4)",
    )
    .bind(tenant)
    .bind(actuelle.enrollment_id)
    .bind(evaluation.period_id)
    .bind(evaluation.parent_period_id)
    .bind(note_changee)
    .fetch_one(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({
        "mark_id": id,
        "evaluation_id": evaluation.id,
        "enrollment_id": actuelle.enrollment_id,
        "score": correction.score,
        "is_absent": correction.is_absent,
        "comment": commentaire,
        "status": "corrected",
        "version": version,
        "updated_at": modifiee,
        "published_report_cards": bulletins,
        "family_notified": visible,
    }))
    .into_response())
}

#[derive(sqlx::FromRow)]
struct Revision {
    id: Uuid,
    old_score: Option<Decimal>,
    new_score: Option<Decimal>,
    old_absent: bool,
    new_absent: bool,
    old_comment: Option<String>,
    new_comment: Option<String>,
    reason: String,
    changed_by: Uuid,
    label: Option<String>,
    changed_at: DateTime<Utc>,
}

/// `GET /assessment/marks/{id}/history` : corrections, la plus récente d'abord.
pub async fn historique(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.read").await?;
    let note = note(&mut op, id).await?;
    EvaluationCiblee::charger(&mut op, note.evaluation_id, Usage::Lecture)
        .await
        .map_err(masquer)?
        .exiger_lecture(&mut op, "grade.read")
        .await
        .map_err(masquer)?;
    let revisions: Vec<Revision> = sqlx::query_as(
        "SELECT r.id, r.old_score, r.new_score, r.old_absent, r.new_absent, r.old_comment,
                r.new_comment, r.reason, r.changed_by, l.label, r.changed_at
         FROM mark_revisions r
         LEFT JOIN libelles_comptes(ARRAY(
             SELECT DISTINCT changed_by FROM mark_revisions
             WHERE tenant_id = $1 AND mark_id = $2)) l ON l.user_id = r.changed_by
         WHERE r.tenant_id = $1 AND r.mark_id = $2
         ORDER BY r.changed_at DESC, r.id DESC",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({
        "mark": {
            "mark_id": id, "score": note.score, "is_absent": note.is_absent,
            "comment": note.comment, "status": note.status, "version": note.version,
        },
        "items": revisions.iter().map(|revision| json!({
            "id": revision.id,
            "old_score": revision.old_score,
            "new_score": revision.new_score,
            "old_absent": revision.old_absent,
            "new_absent": revision.new_absent,
            "old_comment": revision.old_comment,
            "new_comment": revision.new_comment,
            "reason": revision.reason,
            "changed_by": { "user_id": revision.changed_by, "label": revision.label },
            "changed_at": revision.changed_at,
        })).collect::<Vec<_>>(),
    }))
    .into_response())
}
