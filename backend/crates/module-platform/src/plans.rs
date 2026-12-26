//! Offres (US-05-03) : modules inclus, prix, rythme de facturation, essai et
//! délais. Modifier une offre ne change aucun abonnement déjà souscrit.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::json;
use socle::{Acteur, AppState, Corps, ErreurApi, Resultat};
use uuid::Uuid;

use crate::acces::{OperationPlateforme, traduire};
use crate::modules;
use crate::saisie::Anomalies;

const LECTURE: &[&str] = &[
    "saas.plan.manage",
    "saas.subscription.read",
    "saas.subscription.manage",
];
const GESTION: &[&str] = &["saas.plan.manage"];
pub const RYTHMES: &[&str] = &["monthly", "quarterly", "yearly"];
/// Les factures sont en dollars et se règlent aussi en francs, au taux du jour
/// (FR-SBS-003). Une offre en francs enregistrée avant cette règle garde sa devise.
const EN_DOLLARS: &str = "une offre se facture en dollars ; l'école peut régler en francs.";

#[derive(Debug, Deserialize)]
pub struct SaisieOffre {
    code: String,
    name: String,
    description: Option<String>,
    billing_interval: String,
    price_minor: i64,
    currency: String,
    max_students: Option<i32>,
    trial_days: i32,
    payment_terms_days: i32,
    grace_days: i32,
    reminder_days: i32,
    #[serde(default = "vrai")]
    active: bool,
    modules: Vec<String>,
    version: Option<i64>,
}

const fn vrai() -> bool {
    true
}

/// Offres, modules, et délais proposés pour une nouvelle offre (`defaults`).
pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(&etat, &acteur, LECTURE).await?;
    let mut corps = op
        .appeler(sqlx::query_scalar("SELECT saas_lister_plans($1)").bind(acteur.user_id()))
        .await?;
    let parametres = op.parametres().await?;
    op.valider().await?;
    corps["defaults"] = json!({
        "trial_days": parametres["default_trial_days"],
        "grace_days": parametres["default_grace_days"],
    });
    Ok(Json(corps).into_response())
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieOffre>,
) -> Resultat {
    enregistrer(&acteur, &etat, None, saisie).await
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieOffre>,
) -> Resultat {
    enregistrer(&acteur, &etat, Some(id), saisie).await
}

async fn enregistrer(
    acteur: &Acteur,
    etat: &AppState,
    id: Option<Uuid>,
    saisie: SaisieOffre,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir(etat, acteur, GESTION).await?;

    let mut anomalies = Anomalies::default();
    let code = saisie.code.trim().to_uppercase();
    anomalies.exiger(
        (2..=32).contains(&code.len())
            && code
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
            && code.as_bytes()[0].is_ascii_alphanumeric(),
        "code",
        "2 à 32 lettres sans accent, chiffres ou tirets.",
    );
    let nom = anomalies.texte("name", &saisie.name, 2, 100);
    let description = anomalies.texte_facultatif("description", saisie.description.as_deref(), 500);
    anomalies.exiger(
        RYTHMES.contains(&saisie.billing_interval.as_str()),
        "billing_interval",
        "le rythme doit être mensuel, trimestriel ou annuel.",
    );
    anomalies.exiger(
        saisie.price_minor >= 0,
        "price_minor",
        "le prix ne peut pas être négatif.",
    );
    anomalies.devise("currency", &saisie.currency);
    anomalies.exiger(
        id.is_some() || saisie.currency != "CDF",
        "currency",
        EN_DOLLARS,
    );
    anomalies.exiger(
        saisie.max_students.is_none_or(|plafond| plafond > 0),
        "max_students",
        "le plafond doit être supérieur à zéro, ou absent.",
    );
    for (champ, valeur, max) in [
        ("trial_days", saisie.trial_days, 365),
        ("payment_terms_days", saisie.payment_terms_days, 180),
        ("grace_days", saisie.grace_days, 180),
        ("reminder_days", saisie.reminder_days, 90),
    ] {
        anomalies.exiger(
            (0..=max).contains(&valeur),
            champ,
            &format!("entre 0 et {max} jours."),
        );
    }
    modules::controler(&mut anomalies, &saisie.modules);
    anomalies.exiger(
        id.is_none() || saisie.version.is_some(),
        "version",
        "valeur manquante ou invalide.",
    );
    anomalies.verifier()?;

    let resultat: serde_json::Value = sqlx::query_scalar(
        "SELECT saas_enregistrer_plan($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13,
                                      $14, $15, $16)",
    )
    .bind(acteur.user_id())
    .bind(id)
    .bind(saisie.version)
    .bind(&code)
    .bind(&nom)
    .bind(&description)
    .bind(&saisie.billing_interval)
    .bind(saisie.price_minor)
    .bind(&saisie.currency)
    .bind(saisie.max_students)
    .bind(saisie.trial_days)
    .bind(saisie.payment_terms_days)
    .bind(saisie.grace_days)
    .bind(saisie.reminder_days)
    .bind(saisie.active)
    .bind(&saisie.modules)
    .fetch_one(op.connexion())
    .await
    .map_err(|erreur| {
        let doublon = erreur
            .as_database_error()
            .is_some_and(|bd| bd.constraint() == Some("saas_plans_code_unique"));
        if doublon {
            ErreurApi::conflit(
                "PLAN_CODE_USED",
                "Ce code est déjà celui d'une autre offre.",
            )
        } else {
            traduire(erreur)
        }
    })?;
    let offre = &resultat["plan"];
    if offre["currency"] == "CDF" && resultat["before"]["currency"] != "CDF" {
        return Err(ErreurApi::validation(vec![format!(
            "currency : {EN_DOLLARS}"
        )]));
    }
    let identifiant = offre["id"].as_str().and_then(|id| id.parse().ok());
    let avant = Some(&resultat["before"]).filter(|avant| !avant.is_null());
    op.auditer(
        "subscription.plan_saved",
        "saas_plan",
        identifiant,
        avant,
        Some(offre),
    )
    .await?;
    op.valider().await?;
    let statut = if id.is_none() {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((statut, Json(offre)).into_response())
}
