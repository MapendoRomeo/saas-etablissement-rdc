//! Opérations sur plusieurs élèves : tout ou rien, dans une transaction.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Resultat};
use uuid::Uuid;

use crate::classes::verrouiller_classe;
use crate::commun::{Controle, aujourdhui, classe_ref, exiger_id};
use crate::inscriptions::{inscrire, verifier_eleve, verrouiller};
use crate::mouvements::{controler_changement, deplacer};

const LOT_MAX: usize = 100;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LotInscription {
    student_ids: Vec<Uuid>,
    class_id: Option<String>,
    enrollment_date: Option<String>,
    confirm_capacity: bool,
}

/// Réinscription en lot : tous les élèves entrent dans la classe, ou aucun.
pub async fn creer_lot(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<LotInscription>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "enrollment.create").await?;
    let mut controle = Controle::default();
    let classe = exiger_id(
        &mut controle,
        "class_id",
        saisie.class_id.as_deref(),
        "Choisissez la classe.",
    );
    let date = controle.date_passee("enrollment_date", saisie.enrollment_date.as_deref());
    let eleves = controler_lot(&mut controle, "student_ids", &saisie.student_ids);
    controle.terminer()?;
    let perimetre = op.perimetre("enrollment.create").await?;
    let classe = verrouiller_classe(&mut op, classe, &perimetre).await?;
    let refuses: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT voulu.id, coalesce(concat_ws(' ', p.last_name, p.middle_name, p.first_name), '')
         FROM unnest($2::uuid[]) AS voulu(id)
         LEFT JOIN students s ON s.tenant_id = $1 AND s.id = voulu.id AND s.status <> 'archived'
         LEFT JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.id IS NULL OR EXISTS (
               SELECT 1 FROM enrollments e
               WHERE e.tenant_id = s.tenant_id AND e.student_id = s.id AND e.status = 'active'
                 AND e.academic_year_id = $3)
         ORDER BY p.search_name",
    )
    .bind(acteur.tenant_id())
    .bind(&eleves)
    .bind(classe.academic_year_id)
    .fetch_all(&mut *op)
    .await?;
    refuser_lot(
        "ALREADY_ENROLLED",
        "élèves ne peuvent pas être inscrits : déjà inscrits cette année-là, archivés ou introuvables.",
        &refuses,
    )?;
    classe
        .controler_places(&mut op, eleves.len(), saisie.confirm_capacity)
        .await?;
    for eleve in &eleves {
        verifier_eleve(&mut op, *eleve, &perimetre).await?;
        inscrire(&mut op, *eleve, &classe, date).await?;
    }
    op.valider().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "count": eleves.len(),
            "class": classe_ref(Some(classe.id), Some(&classe.display_name)),
        })),
    )
        .into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LotChangement {
    enrollment_ids: Vec<Uuid>,
    class_id: Option<String>,
    effective_date: Option<String>,
    reason: Option<String>,
    confirm_capacity: bool,
}

/// Changement de classe en lot : tous les élèves changent, ou aucun.
pub async fn changer_classe_lot(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<LotChangement>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "enrollment.transfer").await?;
    let changement = controler_changement(
        saisie.class_id.as_deref(),
        saisie.effective_date.as_deref(),
        saisie.reason.as_deref(),
    )?;
    let mut controle = Controle::default();
    let inscriptions = controler_lot(&mut controle, "enrollment_ids", &saisie.enrollment_ids);
    controle.terminer()?;
    // Ordre stable des verrous : deux lots simultanés ne s'interbloquent pas.
    let mut lignes = Vec::with_capacity(inscriptions.len());
    for id in &inscriptions {
        lignes.push(verrouiller(&mut op, "enrollment.transfer", *id).await?);
    }
    let perimetre = op.perimetre("enrollment.transfer").await?;
    let classe = verrouiller_classe(&mut op, changement.classe, &perimetre).await?;
    classe
        .controler_places(&mut op, lignes.len(), saisie.confirm_capacity)
        .await?;
    for ligne in &lignes {
        deplacer(&mut op, ligne, &classe, &changement).await?;
    }
    op.valider().await?;
    Ok(Json(json!({
        "count": lignes.len(),
        "class": classe_ref(Some(classe.id), Some(&classe.display_name)),
    }))
    .into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LotFin {
    year_id: Option<String>,
    class_id: Option<String>,
}

/// Fin d'année : termine toutes les inscriptions en cours d'une année, ou
/// d'une seule classe. Refusé tant que l'année n'est pas finie, car les
/// enseignants perdraient aussitôt leurs listes d'élèves.
pub async fn terminer_lot(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<LotFin>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "enrollment.update").await?;
    let mut controle = Controle::default();
    let annee = exiger_id(
        &mut controle,
        "year_id",
        saisie.year_id.as_deref(),
        "Choisissez l'année scolaire.",
    );
    let classe = controle.uuid("class_id", saisie.class_id.as_deref());
    controle.terminer()?;
    let perimetre = op.perimetre("enrollment.update").await?;
    let couvert = match classe {
        Some(classe) => perimetre.couvre_classe(classe),
        None => perimetre.complet,
    };
    if !couvert {
        return Err(ErreurApi::introuvable("Classe introuvable."));
    }
    let tenant = acteur.tenant_id();
    let (nom, statut, fin): (String, String, NaiveDate) = sqlx::query_as(
        "SELECT name, status, end_date FROM academic_years
         WHERE tenant_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(tenant)
    .bind(annee)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Année scolaire introuvable."))?;
    if fin > aujourdhui() && !matches!(statut.as_str(), "closed" | "archived") {
        return Err(ErreurApi::conflit(
            "YEAR_NOT_FINISHED",
            format!(
                "L'année {nom} se termine le {}. Les inscriptions se terminent à partir de cette date, ou une fois l'année clôturée.",
                fin.format("%d/%m/%Y")
            ),
        ));
    }
    let date = aujourdhui().min(fin);
    let terminees: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE enrollments
         SET status = 'completed', exit_date = greatest(enrollment_date, $4), updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND academic_year_id = $2 AND status = 'active'
           AND ($3::uuid IS NULL OR class_id = $3)
         RETURNING id",
    )
    .bind(tenant)
    .bind(annee)
    .bind(classe)
    .bind(date)
    .fetch_all(&mut *op)
    .await?;
    sqlx::query(
        "UPDATE enrollment_class_history SET end_date = greatest(start_date, $3)
         WHERE tenant_id = $1 AND enrollment_id = ANY($2) AND end_date IS NULL",
    )
    .bind(tenant)
    .bind(&terminees)
    .bind(date)
    .execute(&mut *op)
    .await?;
    if !terminees.is_empty() {
        op.auditer(
            "enrollment.completed",
            "academic_year",
            Some(annee),
            Some(&json!({ "status": "active" })),
            Some(&json!({
                "status": "completed", "exit_date": date, "count": terminees.len(),
                "academic_year": nom, "class_id": classe,
            })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "count": terminees.len() })).into_response())
}

fn controler_lot(controle: &mut Controle, champ: &str, ids: &[Uuid]) -> Vec<Uuid> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        controle.signaler(champ, "Sélectionnez au moins un élève.");
    } else if ids.len() > LOT_MAX {
        controle.signaler(champ, "Cent élèves au plus par opération.");
    }
    ids
}

fn refuser_lot(
    code: &'static str,
    motif: &str,
    refuses: &[(Uuid, String)],
) -> Result<(), ErreurApi> {
    if refuses.is_empty() {
        return Ok(());
    }
    let noms: Vec<Value> = refuses
        .iter()
        .map(|(id, nom)| json!({ "id": id, "display_name": nom }))
        .collect();
    Err(
        ErreurApi::conflit(code, format!("{} {motif}", refuses.len()))
            .avec_donnees(json!({ "rejected": noms })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_lot_est_dedoublonne_et_borne() {
        let id = Uuid::now_v7();
        let mut controle = Controle::default();
        assert_eq!(controler_lot(&mut controle, "ids", &[id, id]), [id]);
        assert!(controle.terminer().is_ok());
        for ids in [vec![], (0..=LOT_MAX).map(|_| Uuid::now_v7()).collect()] {
            let mut controle = Controle::default();
            controler_lot(&mut controle, "ids", &ids);
            assert!(controle.terminer().is_err());
        }
    }
}
