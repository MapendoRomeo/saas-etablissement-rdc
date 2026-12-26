//! Échelle d'appréciations de l'école, remplacée en bloc.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::configuration::{ECRITURE, LECTURE, NOM_MAX, pourcentage, texte};

#[derive(sqlx::FromRow)]
struct Appreciation {
    id: Uuid,
    min_percentage: Decimal,
    max_percentage: Decimal,
    label: String,
    created_at: DateTime<Utc>,
}

/// L'échelle se remplace en bloc : sa version est la date de ce remplacement.
fn version_echelle(echelle: &[Appreciation]) -> i64 {
    echelle
        .iter()
        .map(|ligne| ligne.created_at.timestamp_micros())
        .max()
        .unwrap_or(0)
}

fn decrire_echelle(echelle: &[Appreciation]) -> Value {
    json!({
        "items": echelle.iter().map(|ligne| json!({
            "id": ligne.id, "min_percentage": ligne.min_percentage,
            "max_percentage": ligne.max_percentage, "label": ligne.label,
        })).collect::<Vec<_>>(),
        "version": version_echelle(echelle),
    })
}

fn trace_echelle(echelle: &[Appreciation]) -> Value {
    echelle
        .iter()
        .map(|ligne| {
            json!({ "min": ligne.min_percentage, "max": ligne.max_percentage, "label": ligne.label })
        })
        .collect()
}

async fn echelle(op: &mut Operation<'_>) -> Result<Vec<Appreciation>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT id, min_percentage, max_percentage, label, created_at
         FROM appreciation_scales WHERE tenant_id = $1 ORDER BY min_percentage",
    )
    .bind(op.acteur.tenant_id())
    .fetch_all(&mut **op)
    .await?)
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let echelle = echelle(&mut op).await?;
    op.valider().await?;
    Ok(Json(decrire_echelle(&echelle)).into_response())
}

#[derive(Deserialize)]
pub struct SaisieEchelle {
    items: Vec<SaisieAppreciation>,
    version: i64,
}

#[derive(Deserialize)]
struct SaisieAppreciation {
    min_percentage: Decimal,
    max_percentage: Decimal,
    label: String,
}

/// L'échelle couvre 0 à 100 % sans trou ni chevauchement (domain-model § 5.8).
/// Une liste vide retire les appréciations.
fn verifier_echelle(items: &[SaisieAppreciation]) -> Result<Vec<&SaisieAppreciation>, ErreurApi> {
    let mut erreurs = Vec::new();
    if items.len() > 20 {
        erreurs.push("items : vingt appréciations au plus.".to_string());
    }
    for (rang, item) in items.iter().enumerate() {
        texte(
            &format!("items[{rang}].label"),
            &item.label,
            NOM_MAX,
            &mut erreurs,
        );
        pourcentage(
            &format!("items[{rang}].min_percentage"),
            item.min_percentage,
            &mut erreurs,
        );
        pourcentage(
            &format!("items[{rang}].max_percentage"),
            item.max_percentage,
            &mut erreurs,
        );
        if item.min_percentage >= item.max_percentage {
            erreurs.push(format!(
                "items[{rang}].max_percentage : la fin doit dépasser le début."
            ));
        }
    }
    let mut ordonnes: Vec<&SaisieAppreciation> = items.iter().collect();
    ordonnes.sort_by_key(|item| item.min_percentage);
    if erreurs.is_empty()
        && let (Some(premier), Some(dernier)) = (ordonnes.first(), ordonnes.last())
    {
        let continue_ = ordonnes
            .windows(2)
            .all(|paire| paire[0].max_percentage == paire[1].min_percentage);
        if premier.min_percentage != Decimal::ZERO
            || dernier.max_percentage != Decimal::ONE_HUNDRED
            || !continue_
        {
            erreurs.push(
                "items : l'échelle doit couvrir 0 à 100 % sans trou ni chevauchement.".to_string(),
            );
        }
    }
    if erreurs.is_empty() {
        Ok(ordonnes)
    } else {
        Err(ErreurApi::validation(erreurs))
    }
}

pub async fn remplacer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieEchelle>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    let nouvelles = verifier_echelle(&saisie.items)?;
    let tenant = acteur.tenant_id();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('appreciations:' || $1::text, 0))")
        .bind(tenant)
        .execute(&mut *op)
        .await?;
    let avant = echelle(&mut op).await?;
    if version_echelle(&avant) != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    sqlx::query("DELETE FROM appreciation_scales WHERE tenant_id = $1")
        .bind(tenant)
        .execute(&mut *op)
        .await?;
    let debuts: Vec<Decimal> = nouvelles.iter().map(|item| item.min_percentage).collect();
    let fins: Vec<Decimal> = nouvelles.iter().map(|item| item.max_percentage).collect();
    let libelles: Vec<&str> = nouvelles.iter().map(|item| item.label.trim()).collect();
    sqlx::query(
        "INSERT INTO appreciation_scales (id, tenant_id, min_percentage, max_percentage, label,
                                          created_at)
         SELECT gen_random_uuid(), $1, x.debut, x.fin, x.libelle, clock_timestamp()
         FROM unnest($2::numeric[], $3::numeric[], $4::text[]) AS x(debut, fin, libelle)",
    )
    .bind(tenant)
    .bind(&debuts)
    .bind(&fins)
    .bind(&libelles)
    .execute(&mut *op)
    .await?;
    let apres = echelle(&mut op).await?;
    op.auditer(
        "grading.appreciation_saved",
        "appreciation_scale",
        None,
        Some(&json!({ "items": trace_echelle(&avant) })),
        Some(&json!({ "items": trace_echelle(&apres) })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(decrire_echelle(&apres)).into_response())
}
