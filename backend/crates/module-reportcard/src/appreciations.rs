//! Conduite et application (US-12-02) : un bulletin à la fois, ou toute une classe dans
//! une grille.
//!
//! La direction les saisit pour ses classes ; le titulaire, pour la sienne. Il n'y lit que
//! des noms : les résultats d'un bulletin pas encore publié ne sont pas les siens.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use kernel::texte::nom_affiche;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::perimetre::service;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::acces::{bulletin_introuvable, classe_introuvable};
use crate::generation::apprecier;
use crate::instantane::empreinte;
use crate::lecture::detailler;
use crate::modele::{Echelon, Modele, Reglages};
use crate::publication::{
    DEJA_PUBLIE, Fiche, LOT_MAX, charger_fiches, figee, refuser, verrouiller_fiches,
};

#[derive(Debug, Deserialize)]
pub struct SaisieAppreciation {
    #[serde(default)]
    conduct: Option<String>,
    #[serde(default)]
    application: Option<String>,
    version: i64,
}

/// Valeur saisie, réduite ; elle doit appartenir à l'échelle si l'école en a
/// une.
fn valeur_admise(
    erreurs: &mut Vec<String>,
    champ: &str,
    valeur: Option<&str>,
    echelle: &[Echelon],
) -> Option<String> {
    let valeur = valeur?.split_whitespace().collect::<Vec<_>>().join(" ");
    if valeur.is_empty() {
        return None;
    }
    if !echelle.is_empty() && !echelle.iter().any(|echelon| echelon.code == valeur) {
        erreurs.push(format!("{champ} : choisissez une valeur de l'échelle."));
    } else if valeur.chars().count() > 60 {
        erreurs.push(format!("{champ} : 60 caractères au plus."));
    }
    Some(valeur)
}

/// Écrit la conduite et l'application si elles changent. Un bulletin relu puis modifié
/// doit être relu à nouveau.
async fn ecrire(
    op: &mut Operation<'_>,
    fiche: &Fiche,
    reglages: &Reglages,
    conduite: Option<String>,
    application: Option<String>,
) -> Result<bool, ErreurApi> {
    if (&conduite, &application) == (&fiche.conduct, &fiche.application) {
        return Ok(false);
    }
    let mut contenu = fiche.instantane()?;
    apprecier(
        &mut contenu,
        reglages,
        conduite.as_deref(),
        application.as_deref(),
    );
    let contenu = contenu.valeur();
    sqlx::query(
        "UPDATE report_cards
         SET conduct = $3, application = $4, snapshot = $5, checksum = $6,
             status = 'generated', reviewed_by = NULL, reviewed_at = NULL,
             updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(fiche.id)
    .bind(&conduite)
    .bind(&application)
    .bind(&contenu)
    .bind(empreinte(&contenu))
    .execute(&mut **op)
    .await?;
    op.auditer(
        "reportcard.appraised",
        "report_card",
        Some(fiche.id),
        Some(&json!({ "conduct": fiche.conduct, "application": fiche.application })),
        Some(&json!({ "conduct": conduite, "application": application })),
    )
    .await?;
    Ok(true)
}

/// `PUT /report-cards/{id}/appraisal`.
pub async fn saisir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieAppreciation>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "reportcard.generate").await?;
    let fiches = verrouiller_fiches(&mut op, "reportcard.generate", &[id]).await?;
    refuser(&fiches, "REPORTCARD_ALREADY_PUBLISHED", DEJA_PUBLIE, figee)?;
    let fiche = &fiches[0];
    if fiche.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    let reglages = Modele::charger(&mut op).await?.reglages;
    let mut erreurs = Vec::new();
    let conduite = valeur_admise(
        &mut erreurs,
        "conduct",
        saisie.conduct.as_deref(),
        &reglages.conduct_scale,
    );
    let application = valeur_admise(
        &mut erreurs,
        "application",
        saisie.application.as_deref(),
        &reglages.application_scale,
    );
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    ecrire(&mut op, fiche, &reglages, conduite, application).await?;
    let corps = detailler(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Qui prépare les bulletins de la classe, ou son titulaire en fonction : pendant un
/// remplacement, c'est le remplaçant.
const SAISIE: [&str; 2] = ["reportcard.generate", "grade.update"];

pub async fn peut_saisir(op: &mut Operation<'_>, classe: Uuid) -> Result<bool, ErreurApi> {
    let preparation = op.perimetre("reportcard.generate").await?;
    if preparation.complet || preparation.classes.contains(&classe) {
        return Ok(true);
    }
    // Un enseignant couvre en entier les classes dont il est titulaire. Un autre rôle
    // peut couvrir la classe sans l'être : la fonction se vérifie.
    let notes = op.perimetre("grade.update").await?;
    let (tenant, compte) = (op.acteur.tenant_id(), op.acteur.user_id());
    let titulaire = service(op, tenant, compte, None)
        .await?
        .classes
        .contains(&classe);
    Ok(titulaire && (notes.complet || notes.classes.contains(&classe)))
}

async fn exiger_saisie(op: &mut Operation<'_>, classe: Uuid) -> Result<(), ErreurApi> {
    if peut_saisir(op, classe).await? {
        Ok(())
    } else {
        Err(classe_introuvable())
    }
}

#[derive(Debug, Deserialize)]
pub struct Cible {
    class_id: Uuid,
    /// Absente : bulletins annuels.
    period_id: Option<Uuid>,
}

#[derive(Debug, sqlx::FromRow)]
struct LigneGrille {
    id: Option<Uuid>,
    enrollment_id: Uuid,
    student_id: Uuid,
    matricule: String,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    status: Option<String>,
    conduct: Option<String>,
    application: Option<String>,
    version: Option<i64>,
}

/// Une ligne par élève, bulletin généré ou non, dans l'ordre alphabétique.
async fn grille(op: &mut Operation<'_>, cible: &Cible) -> Result<Value, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let entete: Option<(String, Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT c.display_name, y.id, y.name, p.name
         FROM classes c
         JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
         LEFT JOIN academic_periods p ON p.tenant_id = c.tenant_id AND p.id = $3
              AND p.academic_year_id = y.id AND p.parent_period_id IS NULL
         WHERE c.tenant_id = $1 AND c.id = $2",
    )
    .bind(tenant)
    .bind(cible.class_id)
    .bind(cible.period_id)
    .fetch_optional(&mut **op)
    .await?;
    let (classe, annee, nom_annee, periode) = entete.ok_or_else(classe_introuvable)?;
    if cible.period_id.is_some() && periode.is_none() {
        return Err(ErreurApi::introuvable("Période introuvable."));
    }
    let lignes: Vec<LigneGrille> = sqlx::query_as(
        "SELECT rc.id, i.id AS enrollment_id, s.id AS student_id, s.matricule, pe.last_name,
                pe.middle_name, pe.first_name, rc.status, rc.conduct, rc.application, rc.version
         FROM enrollments i
         JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
         JOIN persons pe ON pe.tenant_id = s.tenant_id AND pe.id = s.person_id
         LEFT JOIN LATERAL (
             SELECT b.* FROM report_cards b
             WHERE b.tenant_id = i.tenant_id AND b.enrollment_id = i.id AND b.class_id = $2
               AND b.period_id IS NOT DISTINCT FROM $3
             ORDER BY b.revision DESC LIMIT 1) rc ON true
         WHERE i.tenant_id = $1 AND i.class_id = $2 AND i.status IN ('active', 'completed')
         ORDER BY pe.search_name, i.id",
    )
    .bind(tenant)
    .bind(cible.class_id)
    .bind(cible.period_id)
    .fetch_all(&mut **op)
    .await?;
    let reglages = Modele::charger(op).await?.reglages;
    let sans_bulletin = lignes.iter().filter(|ligne| ligne.id.is_none()).count();
    Ok(json!({
        "class": { "id": cible.class_id, "display_name": classe },
        "year": { "id": annee, "name": nom_annee },
        "period": cible.period_id.map(|id| json!({ "id": id, "name": periode })),
        "conduct_scale": reglages.conduct_scale,
        "application_scale": reglages.application_scale,
        "not_generated": sans_bulletin,
        "total": lignes.len(),
        "items": lignes.iter().map(|ligne| json!({
            "id": ligne.id,
            "enrollment_id": ligne.enrollment_id,
            "student": {
                "id": ligne.student_id, "matricule": ligne.matricule,
                "display_name": nom_affiche(
                    &ligne.last_name, ligne.middle_name.as_deref(), &ligne.first_name),
            },
            "status": ligne.status,
            "conduct": ligne.conduct,
            "application": ligne.application,
            "version": ligne.version,
            // Publié, un bulletin ne se corrige que par un avenant.
            "editable": matches!(
                ligne.status.as_deref(), Some("draft" | "generated" | "reviewed")),
        })).collect::<Vec<_>>(),
    }))
}

/// `GET /report-cards/appraisals?class_id=&period_id=`.
pub async fn lire_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(cible): Query<Cible>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &SAISIE).await?;
    exiger_saisie(&mut op, cible.class_id).await?;
    let corps = grille(&mut op, &cible).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieClasse {
    class_id: Uuid,
    period_id: Option<Uuid>,
    entries: Vec<LigneSaisie>,
}

#[derive(Debug, Deserialize)]
struct LigneSaisie {
    /// Bulletin de l'élève.
    id: Uuid,
    #[serde(default)]
    conduct: Option<String>,
    #[serde(default)]
    application: Option<String>,
    version: i64,
}

/// `PUT /report-cards/appraisals` : les lignes envoyées s'enregistrent toutes, ou aucune.
pub async fn saisir_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieClasse>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &SAISIE).await?;
    exiger_saisie(&mut op, saisie.class_id).await?;
    let lignes: HashMap<Uuid, (usize, &LigneSaisie)> = saisie
        .entries
        .iter()
        .enumerate()
        .map(|(rang, ligne)| (ligne.id, (rang, ligne)))
        .collect();
    if lignes.is_empty() || lignes.len() != saisie.entries.len() || lignes.len() > LOT_MAX {
        return Err(ErreurApi::validation(vec![format!(
            "entries : envoyez de 1 à {LOT_MAX} bulletins, chacun une seule fois."
        )]));
    }
    let mut ids: Vec<Uuid> = lignes.keys().copied().collect();
    ids.sort_unstable();
    let fiches = charger_fiches(&mut op, &ids).await?;
    let du_lot =
        |fiche: &Fiche| fiche.class_id == saisie.class_id && fiche.period_id == saisie.period_id;
    if fiches.len() != ids.len() || !fiches.iter().all(du_lot) {
        return Err(bulletin_introuvable());
    }
    refuser(&fiches, "REPORTCARD_ALREADY_PUBLISHED", DEJA_PUBLIE, figee)?;
    let perimees: Vec<Value> = fiches
        .iter()
        .filter(|fiche| lignes[&fiche.id].1.version != fiche.version)
        .map(Fiche::reference)
        .collect();
    if !perimees.is_empty() {
        return Err(ErreurApi::version_perimee()
            .avec_donnees(json!({ "count": perimees.len(), "report_cards": perimees })));
    }
    let reglages = Modele::charger(&mut op).await?.reglages;
    let mut erreurs = Vec::new();
    let mut valeurs = Vec::with_capacity(fiches.len());
    for fiche in &fiches {
        let (rang, ligne) = lignes[&fiche.id];
        let mut lire = |champ: &str, valeur: &Option<String>, echelle: &[Echelon]| {
            let champ = format!("entries[{rang}].{champ}");
            valeur_admise(&mut erreurs, &champ, valeur.as_deref(), echelle)
        };
        valeurs.push((
            lire("conduct", &ligne.conduct, &reglages.conduct_scale),
            lire(
                "application",
                &ligne.application,
                &reglages.application_scale,
            ),
        ));
    }
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    let mut modifies = 0;
    for (fiche, (conduite, application)) in fiches.iter().zip(valeurs) {
        modifies += usize::from(ecrire(&mut op, fiche, &reglages, conduite, application).await?);
    }
    let cible = Cible {
        class_id: saisie.class_id,
        period_id: saisie.period_id,
    };
    let mut corps = grille(&mut op, &cible).await?;
    op.valider().await?;
    corps["updated"] = json!(modifies);
    Ok(Json(corps).into_response())
}
