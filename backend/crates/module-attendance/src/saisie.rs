//! Écriture des statuts : appel en cours et correction après validation
//! (US-10-01, US-10-02, BR-ATT-04).

use std::collections::{BTreeMap, BTreeSet};

use axum::extract::{Path, State};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::absences::prevenir_parents;
use crate::arbitrage;
use crate::feuilles::{exiger_saisie, repondre};
use crate::regles::{
    Cadre, Feuille, NOTE_MAX, StatutPresence, auteurs, feuille_reservee, inscriptions_attendues,
};

#[derive(Debug, Deserialize)]
pub struct Saisie {
    pub records: Vec<LigneSaisie>,
    /// Motif, exigé pour corriger un appel déjà validé.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LigneSaisie {
    pub enrollment_id: Uuid,
    pub status: StatutPresence,
    pub minutes_late: Option<i32>,
    pub note: Option<String>,
    /// Version lue par le client ; absente si l'élève n'avait pas de statut.
    pub version: Option<i64>,
}

/// Valeur d'un statut, telle qu'elle est comparée et écrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Valeur {
    pub status: String,
    pub minutes_late: Option<i32>,
    pub note: Option<String>,
}

impl Valeur {
    /// Nettoie la saisie ; les refus nomment le champ et, dans un lot, l'élève.
    pub fn lire(
        statut: StatutPresence,
        minutes: Option<i32>,
        note: Option<&str>,
        prefixe: &str,
    ) -> Result<Self, Vec<String>> {
        let mut erreurs = Vec::new();
        if let Some(minutes) = minutes {
            if statut != StatutPresence::Late {
                erreurs.push(format!("{prefixe}minutes_late : réservé aux retards."));
            } else if !(1..=480).contains(&minutes) {
                erreurs.push(format!(
                    "{prefixe}minutes_late : indiquez entre 1 et 480 minutes."
                ));
            }
        }
        let note = note
            .map(str::trim)
            .filter(|note| !note.is_empty())
            .map(str::to_string);
        if note
            .as_ref()
            .is_some_and(|note| note.chars().count() > NOTE_MAX)
        {
            erreurs.push(format!("{prefixe}note : {NOTE_MAX} caractères au plus."));
        }
        if erreurs.is_empty() {
            Ok(Self {
                status: statut.code().to_string(),
                minutes_late: minutes,
                note,
            })
        } else {
            Err(erreurs)
        }
    }

    pub fn json(&self) -> Value {
        json!({ "status": self.status, "minutes_late": self.minutes_late, "note": self.note })
    }
}

/// Statut enregistré, avec de quoi décrire un conflit.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Enregistre {
    pub enrollment_id: Uuid,
    pub status: String,
    pub minutes_late: Option<i32>,
    pub note: Option<String>,
    pub version: i64,
    pub recorded_by: Uuid,
    pub updated_at: DateTime<Utc>,
}

impl Enregistre {
    pub fn valeur(&self) -> Valeur {
        Valeur {
            status: self.status.clone(),
            minutes_late: self.minutes_late,
            note: self.note.clone(),
        }
    }

    /// Valeur du serveur présentée à l'utilisateur en cas de conflit.
    pub fn conflit(&self, auteurs: &BTreeMap<Uuid, Value>) -> Value {
        json!({
            "enrollment_id": self.enrollment_id,
            "status": self.status,
            "minutes_late": self.minutes_late,
            "note": self.note,
            "version": self.version,
            "updated_by": auteurs.get(&self.recorded_by),
            "updated_at": self.updated_at,
        })
    }
}

pub async fn enregistres(
    op: &mut Operation<'_>,
    feuille: Uuid,
    inscriptions: &[Uuid],
) -> Result<BTreeMap<Uuid, Enregistre>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let lignes: Vec<Enregistre> = sqlx::query_as(
        "SELECT enrollment_id, status, minutes_late, note, version, recorded_by, updated_at
         FROM attendance_records
         WHERE tenant_id = $1 AND session_id = $2 AND enrollment_id = ANY($3)",
    )
    .bind(tenant)
    .bind(feuille)
    .bind(inscriptions)
    .fetch_all(&mut **op)
    .await?;
    Ok(lignes
        .into_iter()
        .map(|ligne| (ligne.enrollment_id, ligne))
        .collect())
}

/// Saisie faite hors ligne : son identifiant et son heure sur l'appareil.
#[derive(Debug, Clone, Copy)]
pub struct Origine {
    pub client_mutation_id: Uuid,
    pub recorded_at: DateTime<Utc>,
}

/// Écrit les valeurs et renvoie la version obtenue par inscription. L'appelant
/// tient la feuille réservée et a déjà vérifié droits, élèves et versions.
pub async fn ecrire(
    op: &mut Operation<'_>,
    feuille: Uuid,
    valeurs: &[(Uuid, Valeur)],
    origine: Option<Origine>,
) -> Result<BTreeMap<Uuid, i64>, ErreurApi> {
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let inscriptions: Vec<Uuid> = valeurs.iter().map(|(id, _)| *id).collect();
    let statuts: Vec<&str> = valeurs
        .iter()
        .map(|(_, valeur)| valeur.status.as_str())
        .collect();
    let minutes: Vec<Option<i32>> = valeurs
        .iter()
        .map(|(_, valeur)| valeur.minutes_late)
        .collect();
    let notes: Vec<Option<&str>> = valeurs
        .iter()
        .map(|(_, valeur)| valeur.note.as_deref())
        .collect();
    let versions: Vec<(Uuid, i64)> = sqlx::query_as(
        "INSERT INTO attendance_records
             (id, tenant_id, session_id, enrollment_id, status, minutes_late, note, recorded_by,
              recorded_at, client_mutation_id, synced_at)
         SELECT gen_random_uuid(), $1, $2, x.inscription, x.statut, x.minutes, x.note, $7,
                least(coalesce($9, now()), now()), $8, CASE WHEN $8::uuid IS NOT NULL THEN now() END
         FROM unnest($3::uuid[], $4::text[], $5::int[], $6::text[])
              AS x(inscription, statut, minutes, note)
         ON CONFLICT (tenant_id, session_id, enrollment_id) DO UPDATE
         SET status = excluded.status, minutes_late = excluded.minutes_late, note = excluded.note,
             recorded_by = excluded.recorded_by, recorded_at = excluded.recorded_at,
             client_mutation_id = excluded.client_mutation_id, synced_at = excluded.synced_at,
             updated_at = now(), version = attendance_records.version + 1
         RETURNING enrollment_id, version",
    )
    .bind(tenant)
    .bind(feuille)
    .bind(&inscriptions)
    .bind(&statuts)
    .bind(&minutes)
    .bind(&notes)
    .bind(auteur)
    .bind(origine.map(|origine| origine.client_mutation_id))
    .bind(origine.map(|origine| origine.recorded_at))
    .fetch_all(&mut **op)
    .await?;
    Ok(versions.into_iter().collect())
}

/// Permission qu'exige une écriture selon l'état de la feuille. Une feuille
/// verrouillée ne change plus, pour personne.
pub fn permission_d_ecriture(feuille: &Feuille) -> Result<&'static str, ErreurApi> {
    match feuille.status.as_str() {
        "open" => Ok("attendance.create"),
        "locked" => Err(ErreurApi::conflit(
            "ATTENDANCE_SESSION_LOCKED",
            "Cette feuille d'appel est verrouillée : elle ne peut plus être modifiée.",
        )),
        _ => Ok("attendance.update"),
    }
}

/// `PUT /attendance/sessions/{id}/records` : tout le lot est écrit, ou rien.
pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["attendance.create", "attendance.update"])
        .await?;
    let feuille = feuille_reservee(&mut op, id).await?;
    // Hors périmètre, la feuille n'existe pas, quel que soit son état.
    let lecture = if op.peut("attendance.create") {
        "attendance.create"
    } else {
        "attendance.update"
    };
    exiger_saisie(&mut op, lecture, &feuille).await?;
    let permission = permission_d_ecriture(&feuille)?;
    op.exiger(permission)?;
    exiger_saisie(&mut op, permission, &feuille).await?;
    Cadre::charger(&mut op, feuille.class_id, feuille.session_date)
        .await?
        .verifier_ecriture(&mut op, feuille.session_date)
        .await?;

    let correction = feuille.status != "open";
    let motif = saisie
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|motif| !motif.is_empty());
    let valeurs = lire_lot(&saisie, correction, motif)?;
    let inscriptions: Vec<Uuid> = valeurs
        .iter()
        .map(|(ligne, _)| ligne.enrollment_id)
        .collect();
    let attendues = inscriptions_attendues(
        &mut op,
        feuille.class_id,
        feuille.session_date,
        &inscriptions,
    )
    .await?;
    let hors_classe: Vec<String> = inscriptions
        .iter()
        .filter(|inscription| !attendues.contains(inscription))
        .map(|inscription| format!("enrollment_id : {inscription} n'est pas dans la classe."))
        .collect();
    if !hors_classe.is_empty() {
        return Err(eleve_hors_classe().avec_details(hors_classe));
    }

    let existants = enregistres(&mut op, id, &inscriptions).await?;
    // Une valeur identique ne change rien, même avec une version ancienne.
    let changements: Vec<(LigneSaisie, Valeur)> = valeurs
        .into_iter()
        .filter(|(ligne, valeur)| {
            existants
                .get(&ligne.enrollment_id)
                .is_none_or(|existant| existant.valeur() != *valeur)
        })
        .collect();
    let perimes: Vec<(&Enregistre, &Valeur)> = changements
        .iter()
        .filter_map(|(ligne, valeur)| {
            existants
                .get(&ligne.enrollment_id)
                .filter(|existant| ligne.version != Some(existant.version))
                .map(|existant| (existant, valeur))
        })
        .collect();
    if !perimes.is_empty() {
        let comptes = perimes.iter().map(|(ligne, _)| ligne.recorded_by).collect();
        let auteurs = auteurs(&mut op, comptes).await?;
        let conflits: Vec<Value> = perimes
            .iter()
            .map(|(ligne, _)| ligne.conflit(&auteurs))
            .collect();
        // Aucun statut n'a été écrit : seule la trace du conflit est gardée.
        arbitrage::signaler(&mut op, &feuille, &perimes).await?;
        op.valider().await?;
        return Err(ErreurApi::version_perimee().avec_donnees(json!({ "conflicts": conflits })));
    }
    if !changements.is_empty() {
        let ecritures: Vec<(Uuid, Valeur)> = changements
            .iter()
            .map(|(ligne, valeur)| (ligne.enrollment_id, valeur.clone()))
            .collect();
        ecrire(&mut op, id, &ecritures, None).await?;
        let avant = |inscription: &Uuid| {
            existants
                .get(inscription)
                .map(|ligne| ligne.valeur().json())
        };
        if correction {
            for (inscription, valeur) in &ecritures {
                let avant = avant(inscription);
                auditer_correction(
                    &mut op,
                    &feuille,
                    *inscription,
                    avant.as_ref(),
                    valeur,
                    motif,
                    None,
                )
                .await?;
            }
            prevenir_parents(&mut op, &feuille).await?;
        } else {
            let details = |valeur: &dyn Fn(&Uuid, &Valeur) -> Value| {
                ecritures
                    .iter()
                    .map(|(inscription, nouvelle)| {
                        json!({ "enrollment_id": inscription, "value": valeur(inscription, nouvelle) })
                    })
                    .collect::<Vec<_>>()
            };
            let anciennes = details(&|inscription, _| json!(avant(inscription)));
            let nouvelles = details(&|_, nouvelle| nouvelle.json());
            op.auditer(
                "attendance.recorded",
                "attendance_session",
                Some(id),
                Some(&json!({ "records": anciennes })),
                Some(&json!({
                    "class_id": feuille.class_id, "date": feuille.session_date, "records": nouvelles,
                })),
            )
            .await?;
        }
    }
    repondre(op, id).await
}

fn lire_lot(
    saisie: &Saisie,
    correction: bool,
    motif: Option<&str>,
) -> Result<Vec<(LigneSaisie, Valeur)>, ErreurApi> {
    let mut erreurs = Vec::new();
    if saisie.records.is_empty() || saisie.records.len() > 500 {
        erreurs.push("records : envoyez entre 1 et 500 élèves.".to_string());
    }
    if correction && !motif.is_some_and(|motif| (3..=500).contains(&motif.chars().count())) {
        erreurs
            .push("reason : indiquez le motif de la correction (3 à 500 caractères).".to_string());
    }
    let mut vues = BTreeSet::new();
    let mut valeurs = Vec::with_capacity(saisie.records.len());
    for (rang, ligne) in saisie.records.iter().enumerate() {
        if !vues.insert(ligne.enrollment_id) {
            erreurs.push(format!("records.{rang}.enrollment_id : élève en double."));
        }
        let prefixe = format!("records.{rang}.");
        match Valeur::lire(
            ligne.status,
            ligne.minutes_late,
            ligne.note.as_deref(),
            &prefixe,
        ) {
            Ok(valeur) => valeurs.push((ligne.clone(), valeur)),
            Err(nouvelles) => erreurs.extend(nouvelles),
        }
    }
    if erreurs.is_empty() {
        Ok(valeurs)
    } else {
        Err(ErreurApi::validation(erreurs))
    }
}

pub fn eleve_hors_classe() -> ErreurApi {
    ErreurApi::regle(
        "ENROLLMENT_NOT_IN_CLASS",
        "Cet élève n'est pas inscrit dans cette classe à la date de l'appel.",
    )
}

/// Trace d'une correction après validation : valeur précédente, nouvelle
/// valeur, motif et, pour une saisie hors ligne, son heure sur l'appareil.
pub async fn auditer_correction(
    op: &mut Operation<'_>,
    feuille: &Feuille,
    inscription: Uuid,
    avant: Option<&Value>,
    apres: &Valeur,
    motif: Option<&str>,
    origine: Option<Origine>,
) -> Result<(), ErreurApi> {
    let mut nouvelle = apres.json();
    nouvelle["enrollment_id"] = json!(inscription);
    nouvelle["class_id"] = json!(feuille.class_id);
    nouvelle["date"] = json!(feuille.session_date);
    nouvelle["reason"] = json!(motif);
    if let Some(origine) = origine {
        nouvelle["client_mutation_id"] = json!(origine.client_mutation_id);
        nouvelle["client_recorded_at"] = json!(origine.recorded_at);
    }
    op.auditer(
        "attendance.corrected",
        "attendance_session",
        Some(feuille.id),
        avant,
        Some(&nouvelle),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_valeur_est_nettoyee_et_bornee() {
        let valeur = Valeur::lire(StatutPresence::Late, Some(10), Some("  bus en panne "), "")
            .expect("retard valide");
        assert_eq!(valeur.note.as_deref(), Some("bus en panne"));
        assert_eq!(valeur.minutes_late, Some(10));
        let vide = Valeur::lire(StatutPresence::Present, None, Some("   "), "").expect("présent");
        assert_eq!(vide.note, None);
        for (statut, minutes) in [
            (StatutPresence::Present, Some(5)),
            (StatutPresence::Late, Some(0)),
            (StatutPresence::Late, Some(481)),
        ] {
            assert!(Valeur::lire(statut, minutes, None, "").is_err());
        }
        let longue = "é".repeat(NOTE_MAX + 1);
        assert!(Valeur::lire(StatutPresence::Absent, None, Some(&longue), "").is_err());
    }
}
