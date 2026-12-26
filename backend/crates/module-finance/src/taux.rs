//! Taux de change (US-13-10) : saisi, puis validé, puis verrouillé au premier
//! usage. Un taux validé ne change plus ; on en saisit un autre.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use kernel::Devise;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{Auteurs, texte, vue_familiale};

/// Au-delà, `numeric(18,8)` déborde.
const TAUX_MAX: i64 = 9_999_999_999;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Taux {
    id: Uuid,
    from_currency: String,
    to_currency: String,
    rate: Decimal,
    effective_at: DateTime<Utc>,
    source: String,
    status: String,
    entered_by: Uuid,
    validated_by: Option<Uuid>,
    validated_at: Option<DateTime<Utc>>,
    used_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    version: i64,
}

impl Taux {
    pub fn json(&self, auteurs: &Auteurs, en_vigueur: Option<Uuid>) -> Value {
        json!({
            "id": self.id,
            "from_currency": self.from_currency,
            "to_currency": self.to_currency,
            "rate": self.rate.to_string(),
            "effective_at": self.effective_at,
            "source": self.source,
            "status": self.status,
            "is_current": en_vigueur == Some(self.id),
            "entered_by": auteurs.json(Some(self.entered_by)),
            "validated_by": auteurs.json(self.validated_by),
            "validated_at": self.validated_at,
            "used_at": self.used_at,
            "created_at": self.created_at,
            "version": self.version,
        })
    }

    /// Taux en vigueur, sans ses auteurs (synthèse).
    pub fn json_en_vigueur(&self) -> Value {
        self.json(&Auteurs::masques(), Some(self.id))
    }

    fn audit(&self) -> Value {
        json!({
            "from_currency": self.from_currency,
            "to_currency": self.to_currency,
            "rate": self.rate.to_string(),
            "effective_at": self.effective_at,
            "source": self.source,
            "status": self.status,
        })
    }
}

macro_rules! colonnes {
    () => {
        "id, from_currency, to_currency, rate, effective_at, source, status, entered_by, \
         validated_by, validated_at, used_at, created_at, version"
    };
}

/// Dernier taux validé dont la date d'effet est passée.
pub async fn en_vigueur(
    op: &mut Operation<'_>,
    de: Devise,
    vers: Devise,
) -> Result<Option<Taux>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(concat!(
        "SELECT ",
        colonnes!(),
        " FROM exchange_rates
         WHERE tenant_id = $1 AND from_currency = $2 AND to_currency = $3
           AND status IN ('validated', 'locked') AND effective_at <= now()
         ORDER BY effective_at DESC LIMIT 1"
    ))
    .bind(tenant_id)
    .bind(de.code())
    .bind(vers.code())
    .fetch_optional(&mut **op)
    .await?)
}

#[derive(Debug, Deserialize)]
pub struct Paire {
    from: Option<Devise>,
    to: Option<Devise>,
}

pub async fn courant(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(paire): Query<Paire>,
) -> Resultat {
    let (de, vers) = (
        paire.from.unwrap_or(Devise::Usd),
        paire.to.unwrap_or(Devise::Cdf),
    );
    let mut op = acteur.ouvrir(&etat, "fee.read").await?;
    let familiale = vue_familiale(&op.perimetre("fee.read").await?);
    let corps = match en_vigueur(&mut op, de, vers).await? {
        Some(taux) => {
            let auteurs = if familiale {
                Auteurs::masques()
            } else {
                Auteurs::charger(&mut op, [Some(taux.entered_by), taux.validated_by]).await?
            };
            taux.json(&auteurs, Some(taux.id))
        }
        // Situation normale d'un établissement neuf, pas une erreur.
        None => json!({
            "id": null, "from_currency": de, "to_currency": vers, "rate": null,
            "effective_at": null, "status": null, "is_current": false,
        }),
    };
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    status: Option<String>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "fee.read").await?;
    let familiale = vue_familiale(&op.perimetre("fee.read").await?);
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM exchange_rates
         WHERE tenant_id = $1 AND ($2::text IS NULL OR status = $2)
           AND (NOT $3 OR status <> 'draft')",
    )
    .bind(acteur.tenant_id())
    .bind(&filtres.status)
    .bind(familiale)
    .fetch_one(&mut *op)
    .await?;
    let lignes: Vec<Taux> = sqlx::query_as(concat!(
        "SELECT ",
        colonnes!(),
        " FROM exchange_rates
         WHERE tenant_id = $1 AND ($2::text IS NULL OR status = $2)
           AND (NOT $3 OR status <> 'draft')
         ORDER BY effective_at DESC, created_at DESC LIMIT $4 OFFSET $5"
    ))
    .bind(acteur.tenant_id())
    .bind(&filtres.status)
    .bind(familiale)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let auteurs = if familiale {
        Auteurs::masques()
    } else {
        let comptes = lignes
            .iter()
            .flat_map(|taux| [Some(taux.entered_by), taux.validated_by]);
        Auteurs::charger(&mut op, comptes).await?
    };
    let mut actuels = Vec::new();
    for (de, vers) in [(Devise::Usd, Devise::Cdf), (Devise::Cdf, Devise::Usd)] {
        actuels.extend(en_vigueur(&mut op, de, vers).await?.map(|taux| taux.id));
    }
    op.valider().await?;
    let items = lignes
        .iter()
        .map(|taux| taux.json(&auteurs, actuels.iter().copied().find(|id| *id == taux.id)))
        .collect();
    Ok(Json(page::<Value>(items, total, &pagination)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieTaux {
    from_currency: Option<Devise>,
    to_currency: Option<Devise>,
    rate: Decimal,
    /// À défaut : maintenant.
    effective_at: Option<DateTime<Utc>>,
    source: String,
    /// Correction seulement : version lue.
    version: Option<i64>,
}

struct TauxValide {
    de: Devise,
    vers: Devise,
    valeur: Decimal,
    effet: DateTime<Utc>,
    source: String,
}

impl SaisieTaux {
    fn verifier(self) -> Result<TauxValide, ErreurApi> {
        let mut erreurs = Vec::new();
        let (de, vers) = (
            self.from_currency.unwrap_or(Devise::Usd),
            self.to_currency.unwrap_or(Devise::Cdf),
        );
        if de == vers {
            erreurs.push("to_currency : choisissez deux devises différentes.".into());
        }
        let valeur = self.rate.normalize();
        if valeur <= Decimal::ZERO {
            erreurs.push("rate : le taux doit être supérieur à zéro.".into());
        } else if valeur > Decimal::from(TAUX_MAX) || valeur.scale() > 8 {
            erreurs
                .push("rate : ce taux est trop grand ou trop précis (8 décimales au plus).".into());
        }
        let source = texte("source", &self.source, 2, 120, &mut erreurs);
        if !erreurs.is_empty() {
            return Err(ErreurApi::validation(erreurs));
        }
        Ok(TauxValide {
            de,
            vers,
            valeur,
            effet: self.effective_at.unwrap_or_else(Utc::now),
            source,
        })
    }
}

fn erreur_ecriture(erreur: sqlx::Error) -> ErreurApi {
    ErreurApi::contrainte(
        erreur,
        &[(
            "exchange_rates_effective_unique",
            "RATE_ALREADY_ENTERED",
            "Un taux est déjà saisi pour cette date et cette heure d'effet.",
        )],
    )
}

pub async fn saisir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieTaux>,
) -> Resultat {
    let saisie = saisie.verifier()?;
    let mut op = acteur
        .ouvrir_etablissement(&etat, "exchange_rate.manage")
        .await?;
    let taux: Taux = sqlx::query_as(concat!(
        "INSERT INTO exchange_rates
             (id, tenant_id, from_currency, to_currency, rate, effective_at, source, entered_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING ",
        colonnes!()
    ))
    .bind(Uuid::now_v7())
    .bind(acteur.tenant_id())
    .bind(saisie.de.code())
    .bind(saisie.vers.code())
    .bind(saisie.valeur)
    .bind(saisie.effet)
    .bind(&saisie.source)
    .bind(acteur.user_id())
    .fetch_one(&mut *op)
    .await
    .map_err(erreur_ecriture)?;
    op.auditer(
        "exchange_rate.entered",
        "exchange_rate",
        Some(taux.id),
        None,
        Some(&taux.audit()),
    )
    .await?;
    let auteurs = Auteurs::charger(&mut op, [Some(taux.entered_by)]).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(taux.json(&auteurs, None))).into_response())
}

async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<Taux, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_as(concat!(
        "SELECT ",
        colonnes!(),
        " FROM exchange_rates WHERE tenant_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Taux de change introuvable."))
}

/// Corrige une saisie tant qu'elle n'est pas validée.
pub async fn corriger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieTaux>,
) -> Resultat {
    let version = saisie.version;
    let saisie = saisie.verifier()?;
    let mut op = acteur
        .ouvrir_etablissement(&etat, "exchange_rate.manage")
        .await?;
    let avant = verrouiller(&mut op, id).await?;
    if avant.status != "draft" {
        return Err(ErreurApi::conflit(
            "RATE_VALIDATED",
            "Un taux validé ne se modifie pas. Saisissez un nouveau taux.",
        ));
    }
    if version != Some(avant.version) {
        return Err(ErreurApi::version_perimee());
    }
    let taux: Taux = sqlx::query_as(concat!(
        "UPDATE exchange_rates
            SET from_currency = $3, to_currency = $4, rate = $5, effective_at = $6, source = $7,
                entered_by = $8, version = version + 1
          WHERE tenant_id = $1 AND id = $2 RETURNING ",
        colonnes!()
    ))
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(saisie.de.code())
    .bind(saisie.vers.code())
    .bind(saisie.valeur)
    .bind(saisie.effet)
    .bind(&saisie.source)
    .bind(acteur.user_id())
    .fetch_one(&mut *op)
    .await
    .map_err(erreur_ecriture)?;
    op.auditer(
        "exchange_rate.entered",
        "exchange_rate",
        Some(id),
        Some(&avant.audit()),
        Some(&taux.audit()),
    )
    .await?;
    let auteurs = Auteurs::charger(&mut op, [Some(taux.entered_by)]).await?;
    op.valider().await?;
    Ok(Json(taux.json(&auteurs, None)).into_response())
}

pub async fn valider(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "exchange_rate.manage")
        .await?;
    let avant = verrouiller(&mut op, id).await?;
    if avant.status != "draft" {
        return Err(ErreurApi::conflit(
            "RATE_ALREADY_VALIDATED",
            "Ce taux est déjà validé.",
        ));
    }
    let taux: Taux = sqlx::query_as(concat!(
        "UPDATE exchange_rates
            SET status = 'validated', validated_by = $3, validated_at = now()
          WHERE tenant_id = $1 AND id = $2 RETURNING ",
        colonnes!()
    ))
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .fetch_one(&mut *op)
    .await?;
    op.auditer(
        "exchange_rate.validated",
        "exchange_rate",
        Some(id),
        Some(&avant.audit()),
        Some(&taux.audit()),
    )
    .await?;
    let auteurs = Auteurs::charger(&mut op, [Some(taux.entered_by), taux.validated_by]).await?;
    let paire = (
        crate::commun::devise(&taux.from_currency)?,
        crate::commun::devise(&taux.to_currency)?,
    );
    let actuel = en_vigueur(&mut op, paire.0, paire.1)
        .await?
        .map(|taux| taux.id);
    op.valider().await?;
    Ok(Json(taux.json(&auteurs, actuel)).into_response())
}
