//! Deux saisies différentes pour le même élève et le même appel (BR-ATT-07) : la
//! valeur du serveur reste, et le journal garde le conflit puis la décision de la
//! personne. Hors ligne, `module-sync` tient la même trace.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::feuilles::exiger_saisie;
use crate::regles::{Feuille, StatutPresence, feuille};
use crate::saisie::{Enregistre, Valeur, enregistres};

fn du_serveur(ligne: &Enregistre) -> Value {
    json!({
        "enrollment_id": ligne.enrollment_id, "value": ligne.valeur().json(),
        "version": ligne.version, "recorded_by": ligne.recorded_by,
    })
}

/// Consigne le refus d'un lot : ce que le serveur garde, et ce que la personne
/// voulait écrire.
pub async fn signaler(
    op: &mut Operation<'_>,
    feuille: &Feuille,
    conflits: &[(&Enregistre, &Valeur)],
) -> Result<(), ErreurApi> {
    op.auditer(
        "attendance.conflict_detected",
        "attendance_session",
        Some(feuille.id),
        Some(&json!({
            "records": conflits.iter().map(|(ligne, _)| du_serveur(ligne)).collect::<Vec<_>>(),
        })),
        Some(&json!({
            "class_id": feuille.class_id, "date": feuille.session_date,
            "records": conflits.iter().map(|(ligne, refusee)| json!({
                "enrollment_id": ligne.enrollment_id, "value": refusee.json(),
            })).collect::<Vec<_>>(),
        })),
    )
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    /// La valeur déjà enregistrée reste ; la saisie est abandonnée.
    Server,
    /// La saisie remplacera la valeur enregistrée au prochain envoi.
    Client,
}

#[derive(Debug, Deserialize)]
pub struct Arbitrage {
    pub enrollment_id: Uuid,
    pub decision: Decision,
    /// La saisie de la personne, gardée ou abandonnée.
    pub status: StatutPresence,
    pub minutes_late: Option<i32>,
    pub note: Option<String>,
}

/// `POST /attendance/sessions/{id}/conflicts` : la personne a choisi. Rien ne
/// change dans l'appel ; garder sa saisie s'écrit par l'enregistrement qui suit.
pub async fn trancher(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(choix): Corps<Arbitrage>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["attendance.create", "attendance.update"])
        .await?;
    let feuille = feuille(&mut op, id).await?;
    // L'appel a pu être validé pendant que la personne choisissait : l'un ou l'autre
    // de ces droits suffit pour dire ce qu'elle garde.
    if exiger_saisie(&mut op, "attendance.create", &feuille)
        .await
        .is_err()
    {
        exiger_saisie(&mut op, "attendance.update", &feuille).await?;
    }
    let mienne = Valeur::lire(choix.status, choix.minutes_late, choix.note.as_deref(), "")
        .map_err(ErreurApi::validation)?;
    let enregistree = enregistres(&mut op, id, &[choix.enrollment_id])
        .await?
        .remove(&choix.enrollment_id)
        .ok_or_else(|| ErreurApi::introuvable("Cet élève n'a pas de statut dans cet appel."))?;
    op.auditer(
        "attendance.conflict_resolved",
        "attendance_session",
        Some(id),
        Some(&du_serveur(&enregistree)),
        Some(&json!({
            "class_id": feuille.class_id, "date": feuille.session_date,
            "enrollment_id": choix.enrollment_id, "value": mienne.json(),
            "decision": match choix.decision {
                Decision::Server => "server",
                Decision::Client => "client",
            },
        })),
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
