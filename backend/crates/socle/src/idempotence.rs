//! Rejeu sûr des écritures sensibles (architecture § 9.4) : même clé et même
//! corps rejouent la réponse enregistrée ; même clé et corps différent, `409`.
//!
//! La clé est réservée dans la transaction métier : deux requêtes simultanées
//! se sérialisent sur l'index unique, et un échec libère la clé.
//!
//! ```ignore
//! if let Some(reponse) = op.reprendre("finance.payment", &cle, &saisie).await? {
//!     return Ok(reponse);
//! }
//! // … écritures …
//! let reponse = op.memoriser("finance.payment", &cle, StatusCode::CREATED, corps).await?;
//! op.valider().await?;
//! Ok(reponse)
//! ```

use axum::Json;
use axum::extract::FromRequestParts;
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::requete::{ErreurApi, Operation};

/// En-tête `Idempotency-Key` obligatoire (8 à 128 caractères visibles).
#[derive(Debug, Clone)]
pub struct CleIdempotence(pub String);

impl<S: Send + Sync> FromRequestParts<S> for CleIdempotence {
    type Rejection = ErreurApi;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .headers
            .get("idempotency-key")
            .and_then(|valeur| valeur.to_str().ok())
            .map(str::trim)
            .filter(|cle| {
                (8..=128).contains(&cle.len()) && cle.bytes().all(|b| b.is_ascii_graphic())
            })
            .map(|cle| Self(cle.to_string()))
            .ok_or_else(|| {
                ErreurApi::nouvelle(
                    StatusCode::BAD_REQUEST,
                    "IDEMPOTENCY_KEY_REQUIRED",
                    "Cette opération exige un en-tête Idempotency-Key valide.",
                )
            })
    }
}

fn empreinte(requete: &impl Serialize) -> Result<String, ErreurApi> {
    let octets = serde_json::to_vec(requete).map_err(|err| ErreurApi::interne(&err))?;
    Ok(hex::encode(Sha256::digest(&octets)))
}

impl Operation<'_> {
    /// Réserve la clé. `Some(réponse)` si l'opération a déjà abouti.
    pub async fn reprendre(
        &mut self,
        portee: &str,
        cle: &CleIdempotence,
        requete: &impl Serialize,
    ) -> Result<Option<Response>, ErreurApi> {
        let empreinte = empreinte(requete)?;
        let (tenant_id, user_id) = (self.acteur.tenant_id(), self.acteur.user_id());
        let reservee = sqlx::query(
            "INSERT INTO idempotency_keys
                 (id, tenant_id, scope, idempotency_key, user_id, request_hash)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (tenant_id, scope, idempotency_key) DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(portee)
        .bind(&cle.0)
        .bind(user_id)
        .bind(&empreinte)
        .execute(&mut **self)
        .await?
        .rows_affected()
            == 1;
        if reservee {
            return Ok(None);
        }
        let (precedente, auteur, statut, reponse): (String, Uuid, Option<i32>, Option<Value>) =
            sqlx::query_as(
                "SELECT request_hash, user_id, status_code, response
                 FROM idempotency_keys
                 WHERE tenant_id = $1 AND scope = $2 AND idempotency_key = $3",
            )
            .bind(tenant_id)
            .bind(portee)
            .bind(&cle.0)
            .fetch_one(&mut **self)
            .await?;
        match (statut, reponse) {
            (Some(statut), Some(reponse)) if precedente == empreinte && auteur == user_id => {
                let statut = u16::try_from(statut)
                    .ok()
                    .and_then(|code| StatusCode::from_u16(code).ok())
                    .unwrap_or(StatusCode::OK);
                Ok(Some(
                    (statut, [("idempotency-replayed", "true")], Json(reponse)).into_response(),
                ))
            }
            _ => Err(ErreurApi::conflit(
                "IDEMPOTENCY_KEY_REUSED",
                "Cette clé d'idempotence a déjà servi à une autre opération.",
            )),
        }
    }

    /// Enregistre la réponse à rejouer et la renvoie.
    pub async fn memoriser(
        &mut self,
        portee: &str,
        cle: &CleIdempotence,
        statut: StatusCode,
        reponse: Value,
    ) -> Result<Response, ErreurApi> {
        let tenant_id = self.acteur.tenant_id();
        sqlx::query(
            "UPDATE idempotency_keys SET status_code = $4, response = $5
             WHERE tenant_id = $1 AND scope = $2 AND idempotency_key = $3",
        )
        .bind(tenant_id)
        .bind(portee)
        .bind(&cle.0)
        .bind(i32::from(statut.as_u16()))
        .bind(&reponse)
        .execute(&mut **self)
        .await?;
        Ok((statut, Json(reponse)).into_response())
    }
}
