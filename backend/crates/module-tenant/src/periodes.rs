//! Périodes d'évaluation (US-06-03) : une période s'ouvre à la saisie des
//! notes, se clôture, puis se verrouille. Revenir en arrière exige un motif, et la
//! première ouverture que l'école soit prête (UX-TNT-01). Quand des bulletins publiés
//! s'appuient sur la période, il faut en plus l'avoir lu (FR-RCP-008).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::calendrier::{
    ANNEE_ABSENTE, Annee, PERIODE_ABSENTE, Periode, SaisiePeriode, charger_annee,
    enregistrer_periodes, verrouiller_annee,
};
use crate::mise_en_service;
use crate::saisie::{identifiant, motif};

const GESTION: &str = "academic.year.manage";

/// Retrouve l'année d'une période, puis la verrouille.
async fn verrouiller_par_periode(
    op: &mut Operation<'_>,
    periode: Uuid,
) -> Result<(Annee, Periode), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annee: Uuid = sqlx::query_scalar(
        "SELECT academic_year_id FROM academic_periods WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(periode)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable(PERIODE_ABSENTE))?;
    let annee = verrouiller_annee(op, tenant_id, annee).await?;
    // Supprimée pendant l'attente du verrou.
    let periode = trouver(&annee, periode)?;
    Ok((annee, periode))
}

fn trouver(annee: &Annee, periode: Uuid) -> Result<Periode, ErreurApi> {
    annee
        .periods
        .iter()
        .find(|candidate| candidate.id == periode)
        .cloned()
        .ok_or_else(|| ErreurApi::introuvable(PERIODE_ABSENTE))
}

async fn relire(op: &mut Operation<'_>, annee: Uuid, periode: Uuid) -> Result<Periode, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    trouver(&charger_annee(op, tenant_id, annee, true).await?, periode)
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(annee): Path<String>,
    Corps(mut corps): Corps<SaisiePeriode>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let annee = identifiant(&annee, ANNEE_ABSENTE)?;
    let annee = verrouiller_annee(&mut op, acteur.tenant_id(), annee).await?;
    annee.exiger_modifiable()?;
    corps.id = None;
    let ids = enregistrer_periodes(&mut op, &annee, vec![corps], false).await?;
    let id = ids
        .first()
        .copied()
        .ok_or_else(|| ErreurApi::introuvable(PERIODE_ABSENTE))?;
    let periode = relire(&mut op, annee.id, id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(periode)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
    Corps(mut corps): Corps<SaisiePeriode>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let id = identifiant(&id, PERIODE_ABSENTE)?;
    let (annee, _) = verrouiller_par_periode(&mut op, id).await?;
    annee.exiger_modifiable()?;
    corps.id = Some(id);
    enregistrer_periodes(&mut op, &annee, vec![corps], false).await?;
    let periode = relire(&mut op, annee.id, id).await?;
    op.valider().await?;
    Ok(Json(periode).into_response())
}

/// Supprime une période restée sans usage ; sinon elle appartient à
/// l'historique des notes, des bulletins et des emplois du temps.
pub async fn supprimer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let id = identifiant(&id, PERIODE_ABSENTE)?;
    let (annee, periode) = verrouiller_par_periode(&mut op, id).await?;
    annee.exiger_modifiable()?;
    if annee
        .periods
        .iter()
        .any(|autre| autre.parent_period_id == Some(id))
    {
        return Err(ErreurApi::conflit(
            "PERIOD_HAS_CHILDREN",
            format!("Supprimez d'abord les périodes de « {} ».", periode.name),
        ));
    }
    let (evaluations, resultats, bulletins, publies, brouillons): (i64, i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM evaluations WHERE tenant_id = $1 AND period_id = $2),
                (SELECT count(*) FROM subject_results WHERE tenant_id = $1 AND period_id = $2),
                (SELECT count(*) FROM report_cards WHERE tenant_id = $1 AND period_id = $2),
                (SELECT count(*) FROM timetables WHERE tenant_id = $1
                    AND academic_period_id = $2 AND status <> 'draft'),
                (SELECT count(*) FROM timetables WHERE tenant_id = $1
                    AND academic_period_id = $2 AND status = 'draft')",
        )
        .bind(tenant_id)
        .bind(id)
        .fetch_one(&mut *op)
        .await?;
    if evaluations + resultats + bulletins > 0 {
        return Err(ErreurApi::conflit(
            "PERIOD_IN_USE",
            "Cette période contient des évaluations ou des bulletins : elle ne se supprime plus.",
        )
        .avec_donnees(json!({
            "evaluations": evaluations, "results": resultats, "report_cards": bulletins,
        })));
    }
    if publies + brouillons > 0 {
        let message = if publies > 0 {
            "Cette période a son propre emploi du temps : elle ne se supprime plus."
        } else {
            "Un emploi du temps se prépare pour cette période. Abandonnez ce brouillon, puis supprimez-la."
        };
        return Err(ErreurApi::conflit("PERIOD_IN_USE", message)
            .avec_donnees(json!({ "timetables": publies, "timetable_drafts": brouillons })));
    }
    if matches!(periode.status.as_str(), "closed" | "locked") {
        return Err(ErreurApi::conflit(
            "PERIOD_CLOSED",
            "Une période clôturée ne se supprime pas.",
        ));
    }
    sqlx::query("DELETE FROM academic_periods WHERE tenant_id = $1 AND id = $2")
        .bind(tenant_id)
        .bind(id)
        .execute(&mut *op)
        .await?;
    op.auditer(
        "period.deleted",
        "academic_period",
        Some(id),
        Some(&json!(periode)),
        None,
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Debug, Deserialize)]
pub struct ChangementStatut {
    status: String,
    /// Exigé pour rouvrir ou déverrouiller.
    reason: Option<String>,
    /// La personne sait que des bulletins publiés s'appuient sur cette période.
    #[serde(default)]
    accept_published: bool,
}

/// Retour en arrière : ce que le journal en garde.
struct Retour {
    motif: String,
    bulletins: i64,
}

/// Bulletins publiés qui portent les notes de cette période : les siens, ceux du
/// semestre qui la contient et ceux de l'année.
async fn bulletins_publies(op: &mut Operation<'_>, periode: &Periode) -> Result<i64, ErreurApi> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM report_cards
         WHERE tenant_id = $1 AND academic_year_id = $2 AND status = 'published'
           AND (period_id IS NULL OR period_id IN ($3, $4))",
    )
    .bind(op.acteur.tenant_id())
    .bind(periode.academic_year_id)
    .bind(periode.id)
    .bind(periode.parent_period_id)
    .fetch_one(&mut **op)
    .await?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transition {
    Avancer,
    /// Retour en arrière, motivé.
    Revenir,
}

fn transition(de: &str, vers: &str) -> Option<Transition> {
    match (de, vers) {
        ("planned", "open") | ("open", "closed") | ("closed", "locked") => {
            Some(Transition::Avancer)
        }
        ("closed", "open") | ("locked", "closed") => Some(Transition::Revenir),
        _ => None,
    }
}

fn suites(statut: &str) -> &'static [&'static str] {
    match statut {
        "planned" => &["open"],
        "open" => &["closed"],
        "closed" => &["open", "locked"],
        "locked" => &["closed"],
        _ => &[],
    }
}

fn libelle(statut: &str) -> &'static str {
    match statut {
        "planned" => "planifiée",
        "open" => "ouverte",
        "closed" => "clôturée",
        _ => "verrouillée",
    }
}

pub async fn changer_statut(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<String>,
    Corps(corps): Corps<ChangementStatut>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, GESTION).await?;
    let id = identifiant(&id, PERIODE_ABSENTE)?;
    let (annee, periode) = verrouiller_par_periode(&mut op, id).await?;
    if !matches!(
        corps.status.as_str(),
        "planned" | "open" | "closed" | "locked"
    ) {
        return Err(ErreurApi::validation(vec![
            "status : Choisissez open, closed ou locked.".to_string(),
        ]));
    }
    annee.exiger_modifiable()?;
    if annee.status != "active" {
        return Err(ErreurApi::conflit(
            "YEAR_NOT_ACTIVE",
            format!("Activez d'abord l'année {}.", annee.name),
        ));
    }
    if periode.status == corps.status {
        op.valider().await?;
        return Ok(Json(periode).into_response());
    }
    let Some(sens) = transition(&periode.status, &corps.status) else {
        return Err(ErreurApi::conflit(
            "INVALID_TRANSITION",
            format!(
                "Une période {} ne peut pas devenir {} directement.",
                libelle(&periode.status),
                libelle(&corps.status)
            ),
        )
        .avec_donnees(json!({ "status": periode.status, "allowed": suites(&periode.status) })));
    };
    let retour = match sens {
        Transition::Avancer => None,
        Transition::Revenir => Some(Retour {
            motif: motif(corps.reason.as_deref())?,
            bulletins: bulletins_publies(&mut op, &periode).await?,
        }),
    };
    if let Some(Retour { bulletins, .. }) = &retour
        && *bulletins > 0
        && !corps.accept_published
    {
        let publies = if *bulletins > 1 {
            format!("{bulletins} bulletins publiés s'appuient")
        } else {
            "Un bulletin publié s'appuie".to_string()
        };
        return Err(ErreurApi::conflit(
            "REPORTCARDS_PUBLISHED",
            format!(
                "{publies} sur « {} ». Rien n'y changera tout seul : une note modifiée ensuite \
                 demandera un avenant pour chaque bulletin concerné.",
                periode.name
            ),
        )
        .avec_donnees(json!({ "report_cards": bulletins })));
    }
    if corps.status == "open" && sens == Transition::Avancer {
        mise_en_service::exiger_prete(&mut op, annee.id, &periode.name).await?;
    }
    let parent = periode
        .parent_period_id
        .and_then(|parent| annee.periods.iter().find(|p| p.id == parent));
    if corps.status == "open"
        && let Some(parent) = parent
    {
        match parent.status.as_str() {
            "open" => {}
            // Un semestre ou un trimestre commence avec sa première période.
            "planned" => basculer(&mut op, parent, "open", None).await?,
            _ => {
                return Err(ErreurApi::conflit(
                    "PARENT_PERIOD_CLOSED",
                    format!("Rouvrez d'abord « {} ».", parent.name),
                ));
            }
        }
    }
    if corps.status == "closed" && sens == Transition::Avancer {
        let ouvertes: Vec<&Periode> = annee
            .periods
            .iter()
            .filter(|p| p.parent_period_id == Some(id) && p.status == "open")
            .collect();
        if !ouvertes.is_empty() {
            let noms: Vec<String> = ouvertes.iter().map(|p| format!("« {} »", p.name)).collect();
            return Err(ErreurApi::conflit(
                "PERIODS_STILL_OPEN",
                format!(
                    "Clôturez d'abord les périodes encore ouvertes : {}.",
                    noms.join(", ")
                ),
            )
            .avec_donnees(json!({
                "periods": ouvertes
                    .iter()
                    .map(|p| json!({ "id": p.id, "name": p.name }))
                    .collect::<Vec<_>>(),
            })));
        }
    }
    basculer(&mut op, &periode, &corps.status, retour.as_ref()).await?;
    let periode = relire(&mut op, annee.id, id).await?;
    op.valider().await?;
    Ok(Json(periode).into_response())
}

async fn basculer(
    op: &mut Operation<'_>,
    periode: &Periode,
    statut: &str,
    retour: Option<&Retour>,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ecriture = sqlx::query(
        "UPDATE academic_periods SET status = $4, updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(tenant_id)
    .bind(periode.id)
    .bind(periode.version)
    .bind(statut)
    .execute(&mut **op)
    .await?;
    if ecriture.rows_affected() == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let mut apres = json!({ "name": periode.name, "status": statut });
    if let Some(retour) = retour {
        apres["reason"] = json!(retour.motif);
        apres["published_report_cards"] = json!(retour.bulletins);
    }
    op.auditer(
        "period.status_changed",
        "academic_period",
        Some(periode.id),
        Some(&json!({ "name": periode.name, "status": periode.status })),
        Some(&apres),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_transitions_de_periode_sont_explicites() {
        let statuts = ["planned", "open", "closed", "locked"];
        for de in statuts {
            for vers in statuts {
                assert_eq!(
                    transition(de, vers).is_some(),
                    suites(de).contains(&vers),
                    "{de} → {vers}"
                );
            }
        }
        assert_eq!(transition("closed", "open"), Some(Transition::Revenir));
        assert_eq!(transition("locked", "closed"), Some(Transition::Revenir));
        assert_eq!(transition("open", "closed"), Some(Transition::Avancer));
        assert_eq!(transition("planned", "closed"), None);
        assert_eq!(transition("locked", "open"), None);
    }
}
