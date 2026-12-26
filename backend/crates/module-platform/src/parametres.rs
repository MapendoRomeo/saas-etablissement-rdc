//! Réglages de la plateforme (FR-SAAS-006) : seulement ceux que le logiciel applique.
//! L'identité s'imprime sur les factures et les reçus, l'adresse se donne aux écoles,
//! les délais se proposent à la création d'une offre, et la durée borne les accès du
//! support. Le compte où payer et l'adresse où écrire se changent ici : l'identité de
//! la personne se confirme.

use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use iam::normalize_email;
use serde::Deserialize;
use socle::mfa::valider_jeton_step_up;
use socle::{Acteur, AppState, Corps, Resultat};

use crate::acces::OperationPlateforme;
use crate::saisie::Anomalies;
use crate::support::{DUREE_MAX, DUREE_MIN};

const PERMISSION: &[&str] = &["saas.settings.manage"];

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let corps = op.parametres().await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Reglages {
    /// Nom imprimé en tête des factures et des reçus.
    publisher_name: String,
    /// Adresse et mentions sous ce nom, sur plusieurs lignes.
    publisher_details: Option<String>,
    /// Adresse donnée aux écoles.
    support_email: Option<String>,
    default_trial_days: i32,
    default_grace_days: i32,
    support_max_minutes: i32,
    version: i64,
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    entetes: HeaderMap,
    Corps(saisie): Corps<Reglages>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    let nom = anomalies.texte("publisher_name", &saisie.publisher_name, 2, 120);
    let mentions = anomalies.texte_facultatif(
        "publisher_details",
        saisie.publisher_details.as_deref(),
        500,
    );
    let contact = saisie
        .support_email
        .as_deref()
        .map(str::trim)
        .filter(|adresse| !adresse.is_empty())
        .and_then(|adresse| {
            normalize_email(adresse)
                .map_err(|erreur| anomalies.ajouter("support_email", &erreur.to_string()))
                .ok()
        });
    for (champ, valeur, max) in [
        ("default_trial_days", saisie.default_trial_days, 365),
        ("default_grace_days", saisie.default_grace_days, 180),
    ] {
        anomalies.exiger(
            (0..=max).contains(&valeur),
            champ,
            &format!("entre 0 et {max} jours."),
        );
    }
    anomalies.exiger(
        (DUREE_MIN..=DUREE_MAX).contains(&saisie.support_max_minutes),
        "support_max_minutes",
        &format!("entre {DUREE_MIN} et {DUREE_MAX} minutes."),
    );
    anomalies.verifier()?;
    valider_jeton_step_up(&etat, &acteur.contexte, &entetes, &acteur.session)?;
    let resultat = op
        .appeler(
            sqlx::query_scalar(
                "SELECT saas_enregistrer_parametres($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(acteur.user_id())
            .bind(saisie.version)
            .bind(nom)
            .bind(mentions)
            .bind(contact)
            .bind(saisie.default_trial_days)
            .bind(saisie.default_grace_days)
            .bind(saisie.support_max_minutes),
        )
        .await?;
    op.auditer(
        "saas_settings.updated",
        "saas_settings",
        None,
        Some(&resultat["before"]),
        Some(&resultat["settings"]),
    )
    .await?;
    op.valider().await?;
    Ok(Json(&resultat["settings"]).into_response())
}
