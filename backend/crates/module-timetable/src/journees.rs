//! Journées entières : composer une journée type, la recopier sur la semaine ou
//! vers un autre niveau.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};

use crate::commun::{CADRE, heure, nom_jour};
use crate::creneaux::{
    CreneauSuivi, Plage, charger, chevauchement, controler_jour, controler_niveau, creneau_utilise,
    inserer, lire_plage, liste, renumeroter,
};

const CRENEAUX_PAR_JOUR_MAX: usize = 20;

#[derive(Debug, Deserialize)]
pub struct Duplication {
    /// Journée type à recopier.
    education_level_id: Option<Uuid>,
    day_of_week: i16,
    target_days: Vec<i16>,
    /// Niveau d'arrivée, si différent : crée l'horaire propre d'un niveau.
    target_level_id: Option<Uuid>,
    /// Autorise à retirer les créneaux libres des jours d'arrivée.
    #[serde(default)]
    replace: bool,
}

pub async fn dupliquer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Duplication>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    let mut details = Vec::new();
    controler_jour("day_of_week", saisie.day_of_week, &mut details);
    controler_niveau(
        &mut op,
        "education_level_id",
        saisie.education_level_id,
        &mut details,
    )
    .await?;
    controler_niveau(
        &mut op,
        "target_level_id",
        saisie.target_level_id,
        &mut details,
    )
    .await?;
    let mut jours = saisie.target_days.clone();
    jours.sort_unstable();
    jours.dedup();
    let arrivee = saisie.target_level_id.or(saisie.education_level_id);
    if arrivee == saisie.education_level_id {
        jours.retain(|jour| *jour != saisie.day_of_week);
    }
    if jours.is_empty() {
        details.push("target_days : choisissez au moins un autre jour.".to_string());
    }
    for jour in &jours {
        controler_jour("target_days", *jour, &mut details);
    }
    if !details.is_empty() {
        return Err(ErreurApi::validation(details));
    }
    let modele: Vec<Plage> = charger(&mut op, None)
        .await?
        .into_iter()
        .map(|suivi| suivi.creneau)
        .filter(|c| {
            c.active
                && c.education_level_id == saisie.education_level_id
                && c.day_of_week == saisie.day_of_week
        })
        .map(|c| Plage {
            debut: c.start_time,
            fin: c.end_time,
            libelle: c.label,
        })
        .collect();
    if modele.is_empty() {
        return Err(ErreurApi::regle(
            "SOURCE_DAY_EMPTY",
            format!(
                "Aucun créneau à recopier le {}.",
                nom_jour(saisie.day_of_week)
            ),
        ));
    }
    remplacer_journees(&mut op, arrivee, &jours, &modele, saisie.replace).await?;
    let corps = liste(&mut op).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Journee {
    education_level_id: Option<Uuid>,
    day_of_week: i16,
    slots: Vec<PlageSaisie>,
    #[serde(default)]
    replace: bool,
}

#[derive(Debug, Deserialize)]
struct PlageSaisie {
    start_time: String,
    end_time: String,
    label: String,
}

/// Compose une journée entière en une fois.
pub async fn composer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Journee>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    let mut details = Vec::new();
    controler_jour("day_of_week", saisie.day_of_week, &mut details);
    controler_niveau(
        &mut op,
        "education_level_id",
        saisie.education_level_id,
        &mut details,
    )
    .await?;
    if !(1..=CRENEAUX_PAR_JOUR_MAX).contains(&saisie.slots.len()) {
        details.push(format!(
            "slots : une journée compte de 1 à {CRENEAUX_PAR_JOUR_MAX} créneaux."
        ));
    }
    let mut plages: Vec<Plage> = saisie
        .slots
        .iter()
        .take(CRENEAUX_PAR_JOUR_MAX)
        .enumerate()
        .filter_map(|(rang, plage)| {
            let champ = format!("slots[{rang}].");
            lire_plage(
                &champ,
                &plage.start_time,
                &plage.end_time,
                &plage.label,
                &mut details,
            )
        })
        .collect();
    plages.sort_by_key(|plage| plage.debut);
    for paire in plages.windows(2) {
        if paire[1].debut < paire[0].fin {
            details.push(format!(
                "slots : « {} » chevauche « {} ».",
                paire[1].libelle, paire[0].libelle
            ));
        }
    }
    if !details.is_empty() {
        return Err(ErreurApi::validation(details));
    }
    remplacer_journees(
        &mut op,
        saisie.education_level_id,
        &[saisie.day_of_week],
        &plages,
        saisie.replace,
    )
    .await?;
    let corps = liste(&mut op).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Aligne des journées sur un modèle. Un créneau de mêmes horaires est conservé
/// avec les cours planifiés qui l'occupent ; un créneau libre en trop n'est
/// retiré que si `remplacer` l'autorise, un créneau occupé par un cours jamais.
async fn remplacer_journees(
    op: &mut Operation<'_>,
    niveau: Option<Uuid>,
    jours: &[i16],
    modele: &[Plage],
    remplacer: bool,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let existants: Vec<CreneauSuivi> = charger(op, None)
        .await?
        .into_iter()
        .filter(|c| {
            c.creneau.education_level_id == niveau && jours.contains(&c.creneau.day_of_week)
        })
        .collect();
    let conserve = |c: &CreneauSuivi| {
        modele
            .iter()
            .any(|p| p.debut == c.creneau.start_time && p.fin == c.creneau.end_time)
    };
    let en_trop: Vec<&CreneauSuivi> = existants
        .iter()
        .filter(|c| c.creneau.active && !conserve(c))
        .collect();
    let bloquants: Vec<String> = en_trop
        .iter()
        .filter(|c| c.planned)
        .map(|c| format!("{} {}", nom_jour(c.creneau.day_of_week), c.libelle()))
        .collect();
    if !bloquants.is_empty() {
        return Err(ErreurApi::conflit(
            "SLOT_IN_USE",
            format!(
                "Des créneaux sont occupés par des cours planifiés : {}. Modifiez leurs horaires \
                 un par un.",
                bloquants.join(", ")
            ),
        ));
    }
    if !en_trop.is_empty() && !remplacer {
        let mut occupes: Vec<i16> = en_trop.iter().map(|c| c.creneau.day_of_week).collect();
        occupes.dedup();
        let noms: Vec<&str> = occupes.iter().map(|jour| nom_jour(*jour)).collect();
        return Err(ErreurApi::conflit(
            "DAY_NOT_EMPTY",
            format!(
                "D'autres créneaux existent déjà : {}. Confirmez leur remplacement.",
                noms.join(", ")
            ),
        )
        .avec_donnees(json!({ "days": occupes })));
    }

    // Un créneau cité par le passé sort de la grille ; les autres sont supprimés.
    let (anciens, libres): (Vec<&CreneauSuivi>, Vec<&CreneauSuivi>) =
        en_trop.into_iter().partition(|c| c.used);
    let ids = |liste: Vec<&CreneauSuivi>| -> Vec<Uuid> {
        liste.into_iter().map(|c| c.creneau.id).collect()
    };
    sqlx::query(
        "UPDATE time_slots SET active = false, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = ANY($2)",
    )
    .bind(tenant_id)
    .bind(ids(anciens))
    .execute(&mut **op)
    .await?;
    sqlx::query("DELETE FROM time_slots WHERE tenant_id = $1 AND id = ANY($2)")
        .bind(tenant_id)
        .bind(ids(libres))
        .execute(&mut **op)
        .await
        .map_err(creneau_utilise)?;
    for jour in jours {
        let du_jour = |c: &&CreneauSuivi| c.creneau.day_of_week == *jour;
        let nouvelles: Vec<&Plage> = modele
            .iter()
            .filter(|p| {
                !existants
                    .iter()
                    .filter(du_jour)
                    .any(|c| c.creneau.start_time == p.debut && c.creneau.end_time == p.fin)
            })
            .collect();
        sqlx::query(
            "UPDATE time_slots s SET label = n.libelle, active = true, version = s.version + 1,
                    updated_at = now()
             FROM unnest($4::time[], $5::time[], $6::text[]) AS n (debut, fin, libelle)
             WHERE s.tenant_id = $1 AND s.education_level_id IS NOT DISTINCT FROM $2
               AND s.day_of_week = $3 AND s.start_time = n.debut AND s.end_time = n.fin
               AND (s.label <> n.libelle OR NOT s.active)",
        )
        .bind(tenant_id)
        .bind(niveau)
        .bind(jour)
        .bind(modele.iter().map(|p| p.debut).collect::<Vec<_>>())
        .bind(modele.iter().map(|p| p.fin).collect::<Vec<_>>())
        .bind(modele.iter().map(|p| p.libelle.clone()).collect::<Vec<_>>())
        .execute(&mut **op)
        .await
        .map_err(chevauchement)?;
        inserer(op, niveau, *jour, &nouvelles).await?;
        renumeroter(op, niveau, *jour).await?;
        let avant: Vec<Value> = existants
            .iter()
            .filter(du_jour)
            .map(CreneauSuivi::json)
            .collect();
        let apres: Vec<Value> = modele
            .iter()
            .map(|p| {
                json!({
                    "label": p.libelle, "start_time": heure(p.debut), "end_time": heure(p.fin),
                })
            })
            .collect();
        op.auditer(
            "time_slot.saved",
            "time_slot",
            None,
            Some(&json!({ "day_of_week": jour, "slots": avant })),
            Some(&json!({
                "day_of_week": jour, "education_level_id": niveau, "slots": apres,
            })),
        )
        .await?;
    }
    Ok(())
}
