//! Saisies de présence faites hors ligne (E-20, architecture § 10.4). Le
//! serveur arbitre : une valeur divergente n'est jamais fusionnée en silence.

use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::synchro::{Mutation, ResultatMutation, StatutMutation};
use socle::{CleIdempotence, ErreurApi, Operation};
use uuid::Uuid;

use crate::absences::prevenir_parents;
use crate::feuilles::exiger_saisie;
use crate::regles::{
    Cadre, CleSeance, DemiJournee, DroitDAppel, StatutPresence, TypeSeance, auteurs,
    classe_introuvable, inscriptions_attendues, trouver_ou_creer,
};
use crate::saisie::{
    Enregistre, Origine, Valeur, auditer_correction, ecrire, eleve_hors_classe, enregistres,
    permission_d_ecriture,
};

pub const TYPE_MUTATION: &str = "attendance.record";
const PORTEE: &str = "sync.attendance.record";

#[derive(Debug, Deserialize)]
struct Charge {
    class_id: Uuid,
    date: NaiveDate,
    #[serde(default)]
    session_type: TypeSeance,
    half_day: Option<DemiJournee>,
    slot_id: Option<Uuid>,
    enrollment_id: Uuid,
    status: StatutPresence,
    minutes_late: Option<i32>,
    note: Option<String>,
    /// Motif d'une correction après validation, si l'appareil le demande.
    reason: Option<String>,
}

/// Applique une mutation `attendance.record`. L'appelant pose un point de
/// reprise autour de l'appel et y revient si le résultat n'est ni `applied` ni
/// `duplicate`, ou si une erreur est rendue : une erreur est un refus.
///
/// Droits et périmètre sont relus à chaque appel. Un identifiant déjà traité
/// rend `duplicate` avec la version d'alors ; une valeur identique à celle du
/// serveur, `duplicate` ; une valeur différente n'est écrite que si
/// `base_version` est la version courante, sinon `conflict`.
pub async fn appliquer_mutation(
    op: &mut Operation<'_>,
    mutation: &Mutation,
) -> Result<ResultatMutation, ErreurApi> {
    let charge: Charge = serde_json::from_value(mutation.payload.clone()).map_err(|erreur| {
        let texte = erreur.to_string();
        let champ = texte.split('`').nth(1).unwrap_or("payload").to_string();
        ErreurApi::validation(vec![format!("{champ} : valeur manquante ou invalide.")])
    })?;
    op.exiger("attendance.create")?;
    let droit = DroitDAppel::charger(op, "attendance.create", charge.date).await?;
    droit
        .exiger_classe(op, charge.class_id, classe_introuvable)
        .await?;
    let cle = CleIdempotence(mutation.client_mutation_id.to_string());
    let precedente = op
        .reprendre(PORTEE, &cle, &mutation.payload)
        .await
        .map_err(|erreur| match erreur.code() {
            "IDEMPOTENCY_KEY_REUSED" => ErreurApi::conflit(
                "MUTATION_ID_REUSED",
                "Cet identifiant de saisie a déjà servi pour une autre présence.",
            ),
            _ => erreur,
        })?;
    if let Some(reponse) = precedente {
        let octets = axum::body::to_bytes(reponse.into_body(), 64 * 1024)
            .await
            .map_err(|erreur| ErreurApi::interne(&erreur))?;
        let precedente: Value = serde_json::from_slice(&octets).unwrap_or_default();
        let version = precedente["version"].as_i64();
        return Ok(resultat(mutation, StatutMutation::Duplicate, version));
    }
    let resultat = arbitrer(op, mutation, charge, &droit).await?;
    if matches!(
        resultat.status,
        StatutMutation::Applied | StatutMutation::Duplicate
    ) {
        let memoire = json!({ "version": resultat.version });
        op.memoriser(PORTEE, &cle, StatusCode::OK, memoire).await?;
    }
    Ok(resultat)
}

async fn arbitrer(
    op: &mut Operation<'_>,
    mutation: &Mutation,
    charge: Charge,
    droit: &DroitDAppel,
) -> Result<ResultatMutation, ErreurApi> {
    let cle = CleSeance {
        class_id: charge.class_id,
        date: charge.date,
        session_type: charge.session_type,
        half_day: charge.half_day,
        slot_id: charge.slot_id,
    };
    cle.verifier()?;
    let valeur = Valeur::lire(
        charge.status,
        charge.minutes_late,
        charge.note.as_deref(),
        "",
    )
    .map_err(ErreurApi::validation)?;

    // La feuille est réservée avant de lire la valeur du serveur : un collègue
    // qui la crée au même instant ne peut pas être écrasé sans conflit.
    let (feuille, _) = trouver_ou_creer(op, &cle, droit).await?;
    let inscription = charge.enrollment_id;
    let enregistre = enregistres(op, feuille.id, &[inscription])
        .await?
        .remove(&inscription);
    if let Some(enregistre) = &enregistre {
        if identique(enregistre, &valeur, mutation.base_version) {
            return Ok(resultat(
                mutation,
                StatutMutation::Duplicate,
                Some(enregistre.version),
            ));
        }
        if mutation.base_version != Some(enregistre.version) {
            return conflit(op, mutation, enregistre).await;
        }
    }

    let permission = permission_d_ecriture(&feuille)?;
    op.exiger(permission)?;
    exiger_saisie(op, permission, &feuille).await?;
    Cadre::charger(op, feuille.class_id, feuille.session_date)
        .await?
        .verifier_ecriture(op, feuille.session_date)
        .await?;
    if inscriptions_attendues(op, feuille.class_id, feuille.session_date, &[inscription])
        .await?
        .is_empty()
    {
        return Err(eleve_hors_classe());
    }

    let origine = Origine {
        client_mutation_id: mutation.client_mutation_id,
        recorded_at: mutation.recorded_at,
    };
    let versions = ecrire(
        op,
        feuille.id,
        &[(inscription, valeur.clone())],
        Some(origine),
    )
    .await?;
    let avant = enregistre.as_ref().map(|ligne| ligne.valeur().json());
    if feuille.status == "open" {
        let mut apres = valeur.json();
        apres["enrollment_id"] = json!(inscription);
        apres["class_id"] = json!(feuille.class_id);
        apres["date"] = json!(feuille.session_date);
        apres["client_mutation_id"] = json!(mutation.client_mutation_id);
        apres["client_recorded_at"] = json!(mutation.recorded_at);
        op.auditer(
            "attendance.recorded",
            "attendance_session",
            Some(feuille.id),
            avant.as_ref(),
            Some(&apres),
        )
        .await?;
    } else {
        let motif = charge
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|motif| !motif.is_empty())
            .unwrap_or("Correction transmise par l'application mobile");
        auditer_correction(
            op,
            &feuille,
            inscription,
            avant.as_ref(),
            &valeur,
            Some(motif),
            Some(origine),
        )
        .await?;
        prevenir_parents(op, &feuille).await?;
    }
    Ok(resultat(
        mutation,
        StatutMutation::Applied,
        versions.get(&inscription).copied(),
    ))
}

/// Même statut et mêmes minutes. Une remarque absente de la saisie n'oppose pas
/// les deux valeurs tant que l'appareil ignorait celle du serveur ; s'il la
/// connaissait, l'omettre revient à l'effacer.
fn identique(enregistre: &Enregistre, valeur: &Valeur, version_connue: Option<i64>) -> bool {
    let ignorait = version_connue != Some(enregistre.version);
    enregistre.status == valeur.status
        && enregistre.minutes_late == valeur.minutes_late
        && (enregistre.note == valeur.note || (valeur.note.is_none() && ignorait))
}

async fn conflit(
    op: &mut Operation<'_>,
    mutation: &Mutation,
    enregistre: &Enregistre,
) -> Result<ResultatMutation, ErreurApi> {
    let auteurs = auteurs(op, [enregistre.recorded_by].into()).await?;
    Ok(ResultatMutation {
        code: Some("VERSION_CONFLICT".to_string()),
        message: Some(
            "Une autre valeur a été enregistrée entre-temps. Choisissez celle à conserver."
                .to_string(),
        ),
        server: Some(enregistre.conflit(&auteurs)),
        ..resultat(mutation, StatutMutation::Conflict, Some(enregistre.version))
    })
}

fn resultat(mutation: &Mutation, status: StatutMutation, version: Option<i64>) -> ResultatMutation {
    ResultatMutation {
        client_mutation_id: mutation.client_mutation_id,
        status,
        version,
        code: None,
        message: None,
        server: None,
    }
}
