//! `POST /sync/push` : applique un lot de saisies, une par une et dans l'ordre
//! reçu. Une saisie refusée ou en conflit n'empêche pas les suivantes.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::synchro::{Mutation, ResultatMutation, StatutMutation};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};

use crate::{Modules, conflits};

const LOT_MAX: usize = 100;
/// Un interblocage ou un verrou occupé se règle en rejouant la saisie.
const ESSAIS: usize = 3;
const TYPE_NOTE: &str = "mark.record";

#[derive(Debug, Deserialize)]
pub struct Lot {
    /// Lues une par une : une saisie illisible ne fait pas perdre le lot.
    pub mutations: Vec<Value>,
}

pub async fn recevoir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(lot): Corps<Lot>,
) -> Resultat {
    if lot.mutations.len() > LOT_MAX {
        return Err(ErreurApi::regle(
            "SYNC_BATCH_TOO_LARGE",
            format!("Envoyez {LOT_MAX} saisies au plus à la fois."),
        ));
    }
    // Aucune permission globale : chaque saisie est jugée, pour que l'appareil
    // conserve et explique celles qui sont devenues interdites.
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let modules = Modules::charger(&mut op).await?;
    let types: Vec<Value> = lot.mutations.iter().map(|m| m["type"].clone()).collect();
    let mut resultats = Vec::with_capacity(lot.mutations.len());
    for brute in lot.mutations {
        resultats.push(traiter(&mut op, &modules, brute).await?);
    }
    op.valider().await?;
    // Une fois validé seulement : un lot annulé est renvoyé, il compterait deux fois.
    for (saisie, resultat) in types.iter().zip(&resultats) {
        etat.metrics.record_sync_mutation(
            saisie.as_str().unwrap_or_default(),
            resultat["status"].as_str().unwrap_or_default(),
        );
    }
    Ok(Json(json!({ "results": resultats })).into_response())
}

async fn traiter(
    op: &mut Operation<'_>,
    modules: &Modules,
    brute: Value,
) -> Result<Value, ErreurApi> {
    let identifiant = brute
        .get("client_mutation_id")
        .cloned()
        .unwrap_or(Value::Null);
    let Ok(mutation) = serde_json::from_value::<Mutation>(brute) else {
        return Ok(refus(
            identifiant,
            "VALIDATION_ERROR",
            "Cette saisie est incomplète ou illisible.",
        ));
    };
    let module = match mutation.type_mutation.as_str() {
        module_attendance::TYPE_MUTATION => "attendance",
        _ => "assessment",
    };
    if !modules.ouvert(module) {
        return Ok(refus(
            identifiant,
            "MODULE_NOT_SUBSCRIBED",
            "Ce module n'est pas inclus dans l'abonnement de votre établissement.",
        ));
    }
    for essai in 1..=ESSAIS {
        sqlx::query("SAVEPOINT saisie").execute(&mut **op).await?;
        let erreur = match appliquer(op, &mutation).await {
            Ok(resultat) => return conclure(op, &mutation, resultat).await,
            Err(erreur) => erreur,
        };
        abandonner(op).await?;
        if erreur.code() == "CONCURRENT_UPDATE" {
            if essai < ESSAIS {
                continue;
            }
            // Refuser cette saisie la ferait passer pour perdue : le lot entier
            // est à renvoyer, et ses rejeux seront reconnus.
            return Err(ErreurApi::nouvelle(
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "SYNC_BUSY",
                "Le serveur est occupé. La synchronisation reprendra d'elle-même.",
            ));
        }
        let (code, message) = lire_erreur(erreur).await;
        return Ok(refus(identifiant, &code, &message));
    }
    unreachable!("la boucle conclut au dernier essai")
}

async fn appliquer(
    op: &mut Operation<'_>,
    mutation: &Mutation,
) -> Result<ResultatMutation, ErreurApi> {
    match mutation.type_mutation.as_str() {
        module_attendance::TYPE_MUTATION => {
            module_attendance::appliquer_mutation(op, mutation).await
        }
        TYPE_NOTE => module_assessment::appliquer_mutation(op, mutation).await,
        _ => Err(ErreurApi::regle(
            "UNKNOWN_MUTATION",
            "Ce type de saisie n'est pas pris en charge.",
        )),
    }
}

async fn conclure(
    op: &mut Operation<'_>,
    mutation: &Mutation,
    resultat: ResultatMutation,
) -> Result<Value, ErreurApi> {
    match resultat.status {
        StatutMutation::Applied | StatutMutation::Duplicate => {
            conflits::solder(op, mutation, &resultat).await?;
            sqlx::query("RELEASE SAVEPOINT saisie")
                .execute(&mut **op)
                .await?;
        }
        StatutMutation::Conflict => {
            abandonner(op).await?;
            conflits::retenir(op, mutation, &resultat).await?;
        }
        StatutMutation::Rejected => abandonner(op).await?,
    }
    serde_json::to_value(&resultat).map_err(|erreur| ErreurApi::interne(&erreur))
}

/// Annule ce que la saisie a écrit. Si même cela échoue, la connexion est
/// perdue : l'erreur remonte et le client renverra tout le lot.
async fn abandonner(op: &mut Operation<'_>) -> Result<(), ErreurApi> {
    sqlx::query("ROLLBACK TO SAVEPOINT saisie")
        .execute(&mut **op)
        .await?;
    sqlx::query("RELEASE SAVEPOINT saisie")
        .execute(&mut **op)
        .await?;
    Ok(())
}

fn refus(identifiant: Value, code: &str, message: &str) -> Value {
    json!({
        "client_mutation_id": identifiant, "status": "rejected", "version": null,
        "code": code, "message": message, "server": null,
    })
}

/// Code et message d'un refus, tels que l'API les aurait rendus.
async fn lire_erreur(erreur: ErreurApi) -> (String, String) {
    let octets = axum::body::to_bytes(erreur.into_response().into_body(), 64 * 1024)
        .await
        .unwrap_or_default();
    let corps: Value = serde_json::from_slice(&octets).unwrap_or_default();
    let texte = |champ: &str| corps[champ].as_str().unwrap_or_default().to_string();
    let details: Vec<&str> = corps["details"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let message = if texte("code") == "VALIDATION_ERROR" && !details.is_empty() {
        details.join(" ")
    } else {
        texte("message")
    };
    (texte("code"), message)
}
