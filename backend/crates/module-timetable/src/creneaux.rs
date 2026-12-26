//! Créneaux horaires (US-09-01, FR-TTB-001) : un horaire commun à
//! l'établissement et, si besoin, un horaire propre à un niveau.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::NaiveTime;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};

use crate::brouillon::{noter_confirmes, refus_conflit};
use crate::commun::{
    CADRE, Creneau, ELABORATION, LECTURE, heure, heures_de_cours, lire_heure, nom_jour,
    verrouiller_annee,
};
use crate::conflits::{self, Conflit};
use crate::reglages;

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct CreneauSuivi {
    #[sqlx(flatten)]
    pub creneau: Creneau,
    /// Cité par un emploi du temps ou une feuille d'appel, même anciens : ne se
    /// supprime plus, ses horaires passés doivent rester lisibles.
    pub used: bool,
    /// Occupé par un cours en vigueur ou en préparation.
    pub planned: bool,
}

impl CreneauSuivi {
    pub fn json(&self) -> Value {
        let mut valeur = self.creneau.json();
        valeur["used"] = json!(self.used);
        valeur["planned"] = json!(self.planned);
        valeur
    }

    pub fn libelle(&self) -> String {
        format!(
            "« {} » ({} – {})",
            self.creneau.label,
            heure(self.creneau.start_time),
            heure(self.creneau.end_time)
        )
    }
}

pub(crate) async fn charger(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
) -> Result<Vec<CreneauSuivi>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT s.id, s.education_level_id, s.day_of_week, s.start_time, s.end_time, s.label,
                s.sequence, s.active, s.version,
                (EXISTS (SELECT 1 FROM timetable_entries e
                          WHERE e.tenant_id = s.tenant_id AND e.time_slot_id = s.id)
                 OR EXISTS (SELECT 1 FROM attendance_sessions a
                             WHERE a.tenant_id = s.tenant_id AND a.time_slot_id = s.id)) AS used,
                EXISTS (SELECT 1 FROM timetable_entries e
                        JOIN timetables t ON t.tenant_id = e.tenant_id AND t.id = e.timetable_id
                        JOIN academic_years y
                          ON y.tenant_id = t.tenant_id AND y.id = t.academic_year_id
                        LEFT JOIN academic_periods p
                          ON p.tenant_id = t.tenant_id AND p.id = t.academic_period_id
                        WHERE e.tenant_id = s.tenant_id AND e.time_slot_id = s.id
                          AND t.status <> 'archived'
                          AND y.status IN ('planned', 'active')
                          AND (p.id IS NULL OR p.status IN ('planned', 'open'))) AS planned
         FROM time_slots s
         WHERE s.tenant_id = $1 AND ($2::uuid IS NULL OR s.id = $2)
         ORDER BY s.education_level_id NULLS FIRST, s.day_of_week, s.start_time, s.end_time",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?)
}

async fn charger_un(op: &mut Operation<'_>, id: Uuid) -> Result<CreneauSuivi, ErreurApi> {
    charger(op, Some(id))
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Créneau introuvable."))
}

pub(crate) async fn liste(op: &mut Operation<'_>) -> Result<Value, ErreurApi> {
    let creneaux = charger(op, None).await?;
    let tenant_id = op.acteur.tenant_id();
    let niveaux: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, level_code FROM tenant_education_levels WHERE tenant_id = $1
         ORDER BY array_position(ARRAY['maternelle', 'primaire', 'secondaire'], level_code)",
    )
    .bind(tenant_id)
    .fetch_all(&mut **op)
    .await?;
    let niveaux: Vec<Value> = niveaux
        .into_iter()
        .map(|(id, code)| {
            let propre = creneaux
                .iter()
                .any(|c| c.creneau.active && c.creneau.education_level_id == Some(id));
            json!({
                "id": id,
                "code": code,
                "name": nom_niveau(&code),
                // Faux : le niveau suit l'horaire commun.
                "has_own_schedule": propre,
            })
        })
        .collect();
    Ok(json!({
        "items": creneaux.iter().map(CreneauSuivi::json).collect::<Vec<_>>(),
        "levels": niveaux,
    }))
}

fn nom_niveau(code: &str) -> &str {
    match code {
        "maternelle" => "Maternelle",
        "primaire" => "Primaire",
        "secondaire" => "Secondaire",
        autre => autre,
    }
}

pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &[LECTURE, ELABORATION, CADRE])
        .await?;
    let corps = liste(&mut op).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    education_level_id: Option<Uuid>,
    day_of_week: i16,
    start_time: String,
    end_time: String,
    label: String,
}

#[derive(Debug, Deserialize)]
pub struct Modification {
    #[serde(flatten)]
    creneau: Saisie,
    #[serde(default = "actif_par_defaut")]
    active: bool,
    version: i64,
    /// La personne a lu les conflits que ce changement laisse entre brouillons.
    #[serde(default)]
    confirm_conflicts: bool,
}

const fn actif_par_defaut() -> bool {
    true
}

/// Plage d'une journée, contrôlée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plage {
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub libelle: String,
}

pub(crate) fn lire_plage(
    champ: &str,
    debut: &str,
    fin: &str,
    libelle: &str,
    details: &mut Vec<String>,
) -> Option<Plage> {
    let avant = details.len();
    let libelle = libelle.trim().to_string();
    if !(1..=60).contains(&libelle.chars().count()) {
        details.push(format!(
            "{champ}label : indiquez un libellé de 1 à 60 caractères."
        ));
    }
    let debut = lire_heure(debut);
    if debut.is_none() {
        details.push(format!(
            "{champ}start_time : indiquez une heure au format HH:MM."
        ));
    }
    let fin = lire_heure(fin);
    if fin.is_none() {
        details.push(format!(
            "{champ}end_time : indiquez une heure au format HH:MM."
        ));
    }
    let (debut, fin) = (debut?, fin?);
    if fin <= debut {
        details.push(format!("{champ}end_time : la fin doit suivre le début."));
    }
    (details.len() == avant).then_some(Plage {
        debut,
        fin,
        libelle,
    })
}

pub(crate) async fn controler_niveau(
    op: &mut Operation<'_>,
    champ: &str,
    niveau: Option<Uuid>,
    details: &mut Vec<String>,
) -> Result<(), ErreurApi> {
    let Some(niveau) = niveau else {
        return Ok(());
    };
    let tenant_id = op.acteur.tenant_id();
    let connu: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tenant_education_levels WHERE tenant_id = $1 AND id = $2)",
    )
    .bind(tenant_id)
    .bind(niveau)
    .fetch_one(&mut **op)
    .await?;
    if !connu {
        details.push(format!(
            "{champ} : ce niveau n'est pas activé dans l'établissement."
        ));
    }
    Ok(())
}

pub(crate) fn controler_jour(champ: &str, jour: i16, details: &mut Vec<String>) {
    if !(1..=7).contains(&jour) {
        details.push(format!("{champ} : le jour va de 1 (lundi) à 7 (dimanche)."));
    }
}

impl Saisie {
    async fn controler(&self, op: &mut Operation<'_>) -> Result<Plage, ErreurApi> {
        let mut details = Vec::new();
        controler_jour("day_of_week", self.day_of_week, &mut details);
        controler_niveau(
            op,
            "education_level_id",
            self.education_level_id,
            &mut details,
        )
        .await?;
        let plage = lire_plage(
            "",
            &self.start_time,
            &self.end_time,
            &self.label,
            &mut details,
        );
        match plage {
            Some(plage) if details.is_empty() => Ok(plage),
            _ => Err(ErreurApi::validation(details)),
        }
    }
}

/// Nomme le créneau chevauché ; la contrainte d'exclusion reste la garantie.
async fn refuser_chevauchement(
    op: &mut Operation<'_>,
    niveau: Option<Uuid>,
    jour: i16,
    plage: &Plage,
    sauf: Option<Uuid>,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let autre: Option<(String, NaiveTime, NaiveTime)> = sqlx::query_as(
        "SELECT label, start_time, end_time FROM time_slots
         WHERE tenant_id = $1 AND active AND education_level_id IS NOT DISTINCT FROM $2
           AND day_of_week = $3 AND start_time < $5 AND end_time > $4
           AND id IS DISTINCT FROM $6
         ORDER BY start_time LIMIT 1",
    )
    .bind(tenant_id)
    .bind(niveau)
    .bind(jour)
    .bind(plage.debut)
    .bind(plage.fin)
    .bind(sauf)
    .fetch_optional(&mut **op)
    .await?;
    match autre {
        Some((libelle, debut, fin)) => Err(ErreurApi::conflit(
            "SLOT_OVERLAP",
            format!(
                "Ce créneau chevauche « {libelle} » ({} – {}) {}.",
                heure(debut),
                heure(fin),
                nom_jour(jour)
            ),
        )),
        None => Ok(()),
    }
}

pub(crate) fn chevauchement(erreur: sqlx::Error) -> ErreurApi {
    ErreurApi::contrainte(
        erreur,
        &[(
            "time_slots_sans_chevauchement",
            "SLOT_OVERLAP",
            "Ce créneau en chevauche un autre le même jour.",
        )],
    )
}

pub(crate) fn creneau_utilise(erreur: sqlx::Error) -> ErreurApi {
    const MESSAGE: &str = "Ce créneau est utilisé par un emploi du temps ou une feuille d'appel : \
                           retirez-le de l'horaire au lieu de le supprimer.";
    ErreurApi::contrainte(
        erreur,
        &[
            ("timetable_entries_slot_fk", "SLOT_IN_USE", MESSAGE),
            ("attendance_sessions_slot_fk", "SLOT_IN_USE", MESSAGE),
        ],
    )
}

/// Le rang suit l'heure de début ; il est recalculé après chaque écriture.
pub(crate) async fn renumeroter(
    op: &mut Operation<'_>,
    niveau: Option<Uuid>,
    jour: i16,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "UPDATE time_slots s SET sequence = r.rang
         FROM (SELECT id, row_number() OVER (ORDER BY start_time)::integer AS rang
               FROM time_slots
               WHERE tenant_id = $1 AND active AND education_level_id IS NOT DISTINCT FROM $2
                 AND day_of_week = $3) r
         WHERE s.tenant_id = $1 AND s.id = r.id AND s.sequence <> r.rang",
    )
    .bind(tenant_id)
    .bind(niveau)
    .bind(jour)
    .execute(&mut **op)
    .await?;
    Ok(())
}

pub(crate) async fn inserer(
    op: &mut Operation<'_>,
    niveau: Option<Uuid>,
    jour: i16,
    plages: &[&Plage],
) -> Result<Vec<Uuid>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ids: Vec<Uuid> = plages.iter().map(|_| Uuid::now_v7()).collect();
    sqlx::query(
        "INSERT INTO time_slots
             (id, tenant_id, education_level_id, day_of_week, start_time, end_time, label)
         SELECT n.id, $1, $2, $3, n.debut, n.fin, n.libelle
         FROM unnest($4::uuid[], $5::time[], $6::time[], $7::text[]) AS n (id, debut, fin, libelle)",
    )
    .bind(tenant_id)
    .bind(niveau)
    .bind(jour)
    .bind(&ids)
    .bind(plages.iter().map(|p| p.debut).collect::<Vec<_>>())
    .bind(plages.iter().map(|p| p.fin).collect::<Vec<_>>())
    .bind(plages.iter().map(|p| p.libelle.clone()).collect::<Vec<_>>())
    .execute(&mut **op)
    .await
    .map_err(chevauchement)?;
    Ok(ids)
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    let plage = saisie.controler(&mut op).await?;
    let (niveau, jour) = (saisie.education_level_id, saisie.day_of_week);
    refuser_chevauchement(&mut op, niveau, jour, &plage, None).await?;
    let ids = inserer(&mut op, niveau, jour, &[&plage]).await?;
    renumeroter(&mut op, niveau, jour).await?;
    let creneau = charger_un(&mut op, ids[0]).await?.json();
    op.auditer(
        "time_slot.saved",
        "time_slot",
        Some(ids[0]),
        None,
        Some(&creneau),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(creneau)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(modification): Corps<Modification>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    let avant = charger_un(&mut op, id).await?;
    let saisie = &modification.creneau;
    let plage = saisie.controler(&mut op).await?;
    let (niveau, jour) = (saisie.education_level_id, saisie.day_of_week);
    if avant.used && avant.creneau.education_level_id != niveau {
        return Err(ErreurApi::conflit(
            "SLOT_IN_USE",
            "Ce créneau est déjà utilisé : il ne peut pas changer de niveau.",
        ));
    }
    if modification.active {
        refuser_chevauchement(&mut op, niveau, jour, &plage, Some(id)).await?;
    }
    let deplace = avant.creneau.day_of_week != jour
        || avant.creneau.start_time != plage.debut
        || avant.creneau.end_time != plage.fin;
    if avant.used && deplace {
        verrouiller_annees_ouvertes(&mut op).await?;
    }
    let retenu = if deplace && lie_au_passe(&mut op, id).await? {
        remplacer_creneau(&mut op, id, niveau, jour, &plage, &modification).await?
    } else {
        let ecrites = sqlx::query(
            "UPDATE time_slots SET education_level_id = $3, day_of_week = $4, start_time = $5,
                    end_time = $6, label = $7, active = $8, version = version + 1,
                    updated_at = now()
             WHERE tenant_id = $1 AND id = $2 AND version = $9",
        )
        .bind(acteur.tenant_id())
        .bind(id)
        .bind(niveau)
        .bind(jour)
        .bind(plage.debut)
        .bind(plage.fin)
        .bind(&plage.libelle)
        .bind(modification.active)
        .bind(modification.version)
        .execute(&mut *op)
        .await
        .map_err(chevauchement)?
        .rows_affected();
        if ecrites == 0 {
            return Err(ErreurApi::version_perimee());
        }
        id
    };
    let mut confirmes = Vec::new();
    if avant.planned && deplace {
        // Déplacer un créneau déplace les cours qui l'occupent : ceux des emplois
        // du temps publiés l'empêchent, ceux des brouillons se confirment.
        let conflits = conflits::du_creneau(&mut op, acteur.tenant_id(), retenu).await?;
        let (publies, en_preparation): (Vec<&Conflit>, Vec<&Conflit>) =
            conflits.iter().partition(|c| c.entre_publies());
        if !publies.is_empty() {
            return Err(refus_conflit("TIMETABLE_CONFLICT", &publies));
        }
        if heures_de_cours(plage.debut, plage.fin)
            > heures_de_cours(avant.creneau.start_time, avant.creneau.end_time)
        {
            reglages::refuser_un_allongement(&mut op, retenu).await?;
        }
        if !en_preparation.is_empty() && !modification.confirm_conflicts {
            return Err(refus_conflit("DRAFT_CONFLICT", &en_preparation));
        }
        confirmes = conflits;
    }
    renumeroter(
        &mut op,
        avant.creneau.education_level_id,
        avant.creneau.day_of_week,
    )
    .await?;
    renumeroter(&mut op, niveau, jour).await?;
    let apres = charger_un(&mut op, retenu).await?.json();
    let mut trace = apres.clone();
    noter_confirmes(&mut trace, &confirmes);
    op.auditer(
        "time_slot.saved",
        "time_slot",
        Some(retenu),
        Some(&avant.json()),
        Some(&trace),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}

/// Le créneau figure dans une version archivée, une année ou une période close,
/// ou un appel déjà fait.
async fn lie_au_passe(op: &mut Operation<'_>, id: Uuid) -> Result<bool, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM timetable_entries e
                        JOIN timetables t ON t.tenant_id = e.tenant_id AND t.id = e.timetable_id
                        JOIN academic_years y
                          ON y.tenant_id = t.tenant_id AND y.id = t.academic_year_id
                        LEFT JOIN academic_periods p
                          ON p.tenant_id = t.tenant_id AND p.id = t.academic_period_id
                        WHERE e.tenant_id = $1 AND e.time_slot_id = $2
                          AND (t.status = 'archived' OR y.status IN ('closed', 'archived')
                               OR p.status IN ('closed', 'locked')))
             OR EXISTS (SELECT 1 FROM attendance_sessions
                         WHERE tenant_id = $1 AND time_slot_id = $2)",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut **op)
    .await?)
}

/// Change les horaires sans réécrire le passé : l'ancien créneau sort de la
/// grille et garde ses heures ; les cours en vigueur ou en préparation passent
/// au nouveau.
async fn remplacer_creneau(
    op: &mut Operation<'_>,
    ancien: Uuid,
    niveau: Option<Uuid>,
    jour: i16,
    plage: &Plage,
    modification: &Modification,
) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let retires = sqlx::query(
        "UPDATE time_slots SET active = false, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2 AND version = $3",
    )
    .bind(tenant_id)
    .bind(ancien)
    .bind(modification.version)
    .execute(&mut **op)
    .await?
    .rows_affected();
    if retires == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let nouveau = inserer(op, niveau, jour, &[plage]).await?[0];
    if !modification.active {
        sqlx::query("UPDATE time_slots SET active = false WHERE tenant_id = $1 AND id = $2")
            .bind(tenant_id)
            .bind(nouveau)
            .execute(&mut **op)
            .await?;
    }
    sqlx::query(
        "UPDATE timetable_entries e SET time_slot_id = $3, updated_at = now()
         FROM timetables t, academic_years y
         WHERE e.tenant_id = $1 AND e.time_slot_id = $2
           AND t.tenant_id = e.tenant_id AND t.id = e.timetable_id AND t.status <> 'archived'
           AND y.tenant_id = t.tenant_id AND y.id = t.academic_year_id
           AND y.status IN ('planned', 'active')
           AND NOT EXISTS (SELECT 1 FROM academic_periods p
                            WHERE p.tenant_id = t.tenant_id AND p.id = t.academic_period_id
                              AND p.status IN ('closed', 'locked'))",
    )
    .bind(tenant_id)
    .bind(ancien)
    .bind(nouveau)
    .execute(&mut **op)
    .await?;
    Ok(nouveau)
}

async fn verrouiller_annees_ouvertes(op: &mut Operation<'_>) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let annees: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM academic_years
         WHERE tenant_id = $1 AND status IN ('planned', 'active') ORDER BY id",
    )
    .bind(tenant_id)
    .fetch_all(&mut **op)
    .await?;
    for annee in annees {
        verrouiller_annee(op, annee).await?;
    }
    Ok(())
}

pub async fn supprimer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    let creneau = charger_un(&mut op, id).await?;
    sqlx::query("DELETE FROM time_slots WHERE tenant_id = $1 AND id = $2")
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await
        .map_err(creneau_utilise)?;
    renumeroter(
        &mut op,
        creneau.creneau.education_level_id,
        creneau.creneau.day_of_week,
    )
    .await?;
    op.auditer(
        "time_slot.deleted",
        "time_slot",
        Some(id),
        Some(&creneau.json()),
        None,
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_plage_invalide_cite_chaque_champ_fautif() {
        let mut details = Vec::new();
        assert_eq!(lire_plage("", "8h", "07:00", " ", &mut details), None);
        assert_eq!(details.len(), 2);
        details.clear();
        assert_eq!(
            lire_plage("slots[1].", "09:00", "09:00", "2e heure", &mut details),
            None
        );
        assert_eq!(
            details,
            ["slots[1].end_time : la fin doit suivre le début."]
        );
        details.clear();
        let plage = lire_plage("", "07:30", "08:20", " 1re heure ", &mut details).expect("valide");
        assert_eq!(plage.libelle, "1re heure");
        assert!(details.is_empty());
    }
}
