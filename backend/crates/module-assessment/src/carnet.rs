//! Carnet d'un cours (UX-ASM-04) : les élèves en lignes, les évaluations d'une période
//! en colonnes, et la moyenne.
//!
//! Il se lit ici ; chaque note s'enregistre par la route de son évaluation
//! ([`crate::notes::enregistrer`]), avec les mêmes bornes, versions et périodes.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use chrono::NaiveDate;
use kernel::texte::nom_affiche;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{CoursModifiables, cours_introuvable};
use crate::calcul::{arrondir, arrondir_affichage};
use crate::cours::{self, PeriodeCours};
use crate::dossier::{Comptees, Dossier};
use crate::evaluations;

#[derive(Deserialize)]
pub struct Filtres {
    /// Une période, ou un semestre et tout ce qu'il contient. Absente : celle du jour.
    period_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct Note {
    id: Uuid,
    evaluation_id: Uuid,
    enrollment_id: Uuid,
    score: Option<Decimal>,
    is_absent: bool,
    comment: Option<String>,
    status: String,
    version: i64,
}

/// Période où l'on note aujourd'hui, à défaut la dernière commencée, à défaut la
/// première.
fn du_jour(periodes: &[PeriodeCours], jour: NaiveDate) -> Option<Uuid> {
    let mut simples: Vec<&PeriodeCours> = periodes
        .iter()
        .filter(|p| !periodes.iter().any(|f| f.parent_period_id == Some(p.id)))
        .collect();
    simples.sort_by_key(|p| p.start_date);
    simples
        .iter()
        .find(|p| (p.start_date..=p.end_date).contains(&jour))
        .or_else(|| simples.iter().rfind(|p| p.start_date <= jour))
        .or_else(|| simples.first())
        .map(|p| p.id)
}

async fn aujourd_hui(op: &mut Operation<'_>) -> Result<NaiveDate, ErreurApi> {
    Ok(
        sqlx::query_scalar("SELECT (now() AT TIME ZONE t.timezone)::date FROM tenant_courant() t")
            .fetch_one(&mut **op)
            .await?,
    )
}

/// `GET /assessment/courses/{id}/gradebook?period_id=`.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "grade.read").await?;
    if !op.perimetre("grade.read").await?.couvre_cours(id) {
        return Err(cours_introuvable().into());
    }
    let cours = cours::charger(&mut op, id).await?;
    let periodes = cours::periodes(&mut op, cours.academic_year_id).await?;
    let choisie = match filtres.period_id {
        Some(demandee) => Some(demandee),
        None => du_jour(&periodes, aujourd_hui(&mut op).await?),
    };
    let periode = choisie
        .and_then(|choisie| periodes.iter().find(|p| p.id == choisie))
        .ok_or_else(|| ErreurApi::introuvable("Période introuvable."))?;

    // Mêmes règles que le bulletin, mais sur toutes les notes entrées : l'enseignant
    // voit où en sont ses élèves avant que rien ne soit publié.
    let dossier = Dossier::charger(
        &mut op,
        cours.class_id,
        periode.id,
        Some(id),
        Comptees::Toutes,
    )
    .await?;
    let etendue = dossier.etendue(periode.id);
    let couvertes: Vec<Uuid> = periodes
        .iter()
        .map(|p| p.id)
        .filter(|id| etendue.contient(*id))
        .collect();
    let evaluations = evaluations::du_cours(&mut op, id, &couvertes).await?;
    let ids: Vec<Uuid> = evaluations.iter().map(|evaluation| evaluation.id).collect();
    let notes: Vec<Note> = sqlx::query_as(
        "SELECT id, evaluation_id, enrollment_id, score, is_absent, comment, status, version
         FROM marks WHERE tenant_id = $1 AND evaluation_id = ANY($2)",
    )
    .bind(acteur.tenant_id())
    .bind(&ids)
    .fetch_all(&mut *op)
    .await?;
    let modifiables = CoursModifiables::charger(&mut op, "grade.update").await?;
    let creation = CoursModifiables::charger(&mut op, "exam.create").await?;
    op.valider().await?;

    let provisoire = evaluations.iter().any(|evaluation| {
        !evaluation.publiee() && notes.iter().any(|n| n.evaluation_id == evaluation.id)
    });
    let mut par_eleve: HashMap<Uuid, Vec<&Note>> = HashMap::new();
    for note in &notes {
        par_eleve.entry(note.enrollment_id).or_default().push(note);
    }
    let resultats: HashMap<Uuid, _> = dossier
        .calculer(periode.id)
        .into_iter()
        .map(|ligne| (ligne.inscription, ligne.resultat))
        .collect();
    let students: Vec<Value> = dossier
        .eleves
        .iter()
        .map(|eleve| {
            let resultat = resultats.get(&eleve.enrollment_id);
            let total = resultat.and_then(|resultat| resultat.total.as_ref());
            json!({
                "enrollment_id": eleve.enrollment_id,
                "student": {
                    "id": eleve.student_id, "matricule": eleve.matricule,
                    "display_name": nom_affiche(
                        &eleve.last_name, eleve.middle_name.as_deref(), &eleve.first_name),
                },
                // Une évaluation plus ancienne que son arrivée n'attend pas sa note.
                "joined_on": eleve.entree,
                "marks": par_eleve.get(&eleve.enrollment_id).into_iter().flatten()
                    .map(|note| json!({
                        "evaluation_id": note.evaluation_id, "mark_id": note.id,
                        "score": note.score, "is_absent": note.is_absent,
                        "comment": note.comment, "status": note.status, "version": note.version,
                    }))
                    .collect::<Vec<_>>(),
                "total": total.map(|total| arrondir(total.total, 2)),
                "max_total": total.map(|total| total.maximum),
                "percentage": total.map(|total| arrondir_affichage(total.pourcentage)),
                "missing_marks": resultat.map_or(0, |resultat| resultat.manquantes),
            })
        })
        .collect();
    let mut corps = cours.json(&creation);
    corps["period"] = periode.json();
    corps["periods"] = periodes.iter().map(PeriodeCours::json).collect();
    corps["evaluations"] = evaluations
        .iter()
        .map(|evaluation| {
            let mut colonne = evaluation.json(&modifiables);
            colonne["lock_reason"] = json!(evaluation.verrou(&modifiables));
            colonne
        })
        .collect();
    corps["students"] = json!(students);
    // La moyenne compte des notes que les familles et le bulletin n'ont pas encore.
    corps["provisional"] = json!(provisoire);
    Ok(Json(corps).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_carnet_s_ouvre_sur_la_periode_du_jour() {
        let jour = |texte: &str| texte.parse::<NaiveDate>().expect("date");
        let periode = |id: u128, parent: Option<u128>, debut: &str, fin: &str| {
            PeriodeCours::essai(
                Uuid::from_u128(id),
                parent.map(Uuid::from_u128),
                (jour(debut), jour(fin)),
            )
        };
        let periodes = [
            periode(1, None, "2026-09-01", "2027-01-31"),
            periode(11, Some(1), "2026-09-01", "2026-11-15"),
            periode(12, Some(1), "2026-11-20", "2027-01-31"),
        ];
        let choisie = |texte: &str| du_jour(&periodes, jour(texte)).map(|id| id.as_u128());
        assert_eq!(choisie("2026-10-01"), Some(11));
        assert_eq!(choisie("2026-12-01"), Some(12), "jamais le semestre");
        assert_eq!(choisie("2026-11-17"), Some(11), "entre deux périodes");
        assert_eq!(choisie("2026-08-01"), Some(11), "avant la rentrée");
        assert_eq!(du_jour(&[], jour("2026-10-01")), None);
    }
}
