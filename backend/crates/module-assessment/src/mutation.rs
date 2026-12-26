//! Application d'une note saisie hors ligne (`mark.record`, contrats § 4.13),
//! appelée par `module-sync` dans sa transaction.

use axum::http::StatusCode;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::synchro::{Mutation, ResultatMutation, StatutMutation};
use socle::{CleIdempotence, ErreurApi, Operation};
use uuid::Uuid;

use crate::acces::{EvaluationCiblee, Usage};
use crate::erreurs::Echec;
use crate::saisie::{Issue, LigneSaisie, Origine, champ_present, ecrire_notes};

pub const TYPE_MUTATION: &str = "mark.record";
const PORTEE: &str = "sync.mark.record";

#[derive(Debug, Deserialize)]
struct NoteHorsLigne {
    evaluation_id: Uuid,
    enrollment_id: Uuid,
    score: Option<Decimal>,
    #[serde(default)]
    is_absent: bool,
    #[serde(default, deserialize_with = "champ_present")]
    comment: Option<Option<String>>,
}

/// Applique une mutation `mark.record`. Un refus métier (droits, période
/// verrouillée, note hors bornes) est un résultat `rejected`, pas une erreur :
/// il n'empêche pas les mutations suivantes. `Err` signale une panne technique.
///
/// Chaque mutation tourne dans un point de reprise : rien n'est écrit si elle
/// n'aboutit pas, et la transaction de l'appelant reste utilisable.
pub async fn appliquer_mutation(
    op: &mut Operation<'_>,
    mutation: &Mutation,
) -> Result<ResultatMutation, ErreurApi> {
    sqlx::query("SAVEPOINT note_hors_ligne")
        .execute(&mut **op)
        .await?;
    let resultat = match appliquer(op, mutation).await {
        Ok(resultat) => resultat,
        Err(echec) => {
            let (code, message) = echec.refus()?;
            ResultatMutation {
                client_mutation_id: mutation.client_mutation_id,
                status: StatutMutation::Rejected,
                version: None,
                code: Some(code),
                message: Some(message),
                server: None,
            }
        }
    };
    // Un refus ou un conflit libère aussi l'identifiant de la mutation : la
    // saisie peut être renvoyée quand sa cause a disparu.
    if resultat.status != StatutMutation::Applied {
        sqlx::query("ROLLBACK TO SAVEPOINT note_hors_ligne")
            .execute(&mut **op)
            .await?;
    }
    sqlx::query("RELEASE SAVEPOINT note_hors_ligne")
        .execute(&mut **op)
        .await?;
    Ok(resultat)
}

async fn appliquer(op: &mut Operation<'_>, mutation: &Mutation) -> Result<ResultatMutation, Echec> {
    if mutation.type_mutation != TYPE_MUTATION {
        return Err(Echec::regle(
            "UNKNOWN_MUTATION",
            "Ce type de saisie n'est pas pris en charge.",
        ));
    }
    let note: NoteHorsLigne = serde_json::from_value(mutation.payload.clone()).map_err(|_| {
        Echec::Saisie(vec![
            "payload : évaluation, élève et note sont attendus.".to_string(),
        ])
    })?;
    let resultat = |status, version, server: Option<Value>| ResultatMutation {
        client_mutation_id: mutation.client_mutation_id,
        status,
        version,
        code: None,
        message: None,
        server,
    };

    // Un renvoi après une réponse perdue rend le même résultat, même si la note
    // a changé depuis : la saisie avait bien été prise en compte.
    let cle = CleIdempotence(mutation.client_mutation_id.to_string());
    match op.reprendre(PORTEE, &cle, &mutation.payload).await {
        Ok(None) => {}
        Ok(Some(reponse)) => {
            let octets = axum::body::to_bytes(reponse.into_body(), 64 * 1024)
                .await
                .map_err(|erreur| ErreurApi::interne(&erreur))?;
            let precedente: Value = serde_json::from_slice(&octets).unwrap_or_default();
            return Ok(resultat(
                StatutMutation::Duplicate,
                precedente["version"].as_i64(),
                None,
            ));
        }
        Err(erreur) if erreur.code() == "IDEMPOTENCY_KEY_REUSED" => {
            return Err(Echec::conflit(
                "MUTATION_ID_REUSED",
                "Cet identifiant de saisie a déjà servi pour une autre note.",
            ));
        }
        Err(erreur) => return Err(erreur.into()),
    }

    let evaluation =
        EvaluationCiblee::charger(op, note.evaluation_id, Usage::SaisieDeNotes).await?;
    let permission = if mutation.base_version.is_some() {
        "grade.update"
    } else {
        "grade.create"
    };
    evaluation.exiger_ecriture(op, permission).await?;
    let lignes = ecrire_notes(
        op,
        &evaluation,
        &[LigneSaisie {
            enrollment_id: note.enrollment_id,
            score: note.score,
            is_absent: note.is_absent,
            comment: note.comment,
            version: mutation.base_version,
        }],
        Some(Origine {
            client_mutation_id: mutation.client_mutation_id,
            recorded_at: mutation.recorded_at,
        }),
    )
    .await?;
    let Some(ligne) = lignes.into_iter().next() else {
        return Err(ErreurApi::interne(&"mutation de note sans résultat").into());
    };
    let version = ligne.mark.as_ref().map(|note| note.version);
    match ligne.status {
        Issue::Applied => {
            op.memoriser(PORTEE, &cle, StatusCode::OK, json!({ "version": version }))
                .await?;
            Ok(resultat(StatutMutation::Applied, version, None))
        }
        Issue::Unchanged => Ok(resultat(StatutMutation::Duplicate, version, None)),
        Issue::Conflict => {
            let serveur =
                serde_json::to_value(&ligne.mark).map_err(|erreur| ErreurApi::interne(&erreur))?;
            Ok(ResultatMutation {
                code: Some("VERSION_CONFLICT".into()),
                message: Some("Une autre note a été enregistrée pour cet élève.".into()),
                ..resultat(StatutMutation::Conflict, version, Some(serveur))
            })
        }
    }
}
