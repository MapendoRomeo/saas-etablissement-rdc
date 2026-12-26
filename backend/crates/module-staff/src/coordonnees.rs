//! « Mes coordonnées » (FR-TCH-010) : tout membre du personnel corrige lui-même son
//! téléphone, son e-mail de contact et son adresse. Rien d'autre de sa fiche ne bouge, et
//! son adresse de connexion non plus.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Controle, exiger_version};
use crate::personnes::Coordonnees;

#[derive(sqlx::FromRow)]
struct Fiche {
    id: Uuid,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    version: i64,
}

impl Fiche {
    fn en_json(&self) -> Value {
        json!({
            "phone": self.phone,
            "email": self.email,
            "address": self.address,
            "version": self.version,
        })
    }
}

/// Fiche de l'employé ou de l'enseignant connecté. Un parent ou un élève a son propre
/// chemin : la famille ne passe pas par ici.
async fn la_mienne(op: &mut Operation<'_>) -> Result<Fiche, ErreurApi> {
    let (tenant_id, compte) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query_as(
        "SELECT p.id, p.phone, p.email, p.address, p.version
         FROM persons p
         WHERE p.tenant_id = $1 AND p.user_id = $2
           AND (EXISTS (SELECT 1 FROM employees e
                         WHERE e.tenant_id = p.tenant_id AND e.person_id = p.id
                           AND e.status IN ('active', 'on_leave'))
                OR EXISTS (SELECT 1 FROM teachers t
                            WHERE t.tenant_id = p.tenant_id AND t.person_id = p.id
                              AND t.status = 'active'))
         FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(compte)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Votre compte n'est relié à aucune fiche du personnel."))
}

/// `GET /staff/me/contact`
pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let fiche = la_mienne(&mut op).await?;
    op.valider().await?;
    Ok(Json(fiche.en_json()).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    version: i64,
}

/// `PUT /staff/me/contact`
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let avant = la_mienne(&mut op).await?;
    exiger_version(saisie.version, avant.version)?;
    let mut controle = Controle::default();
    let voulues = Coordonnees::valider(
        &mut controle,
        saisie.phone.as_deref(),
        saisie.email.as_deref(),
        saisie.address.as_deref(),
    );
    controle.verifier()?;
    sqlx::query(
        "UPDATE persons SET phone = $3, email = $4, address = $5, version = version + 1,
                updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(avant.id)
    .bind(&voulues.phone)
    .bind(&voulues.email)
    .bind(&voulues.address)
    .execute(&mut *op)
    .await?;
    op.auditer(
        "person.contact_updated",
        "person",
        Some(avant.id),
        // Le journal masque téléphone et e-mail ; d'une adresse, il ne garde que le fait.
        Some(&json!({ "phone": avant.phone, "email": avant.email })),
        Some(&json!({
            "phone": voulues.phone,
            "email": voulues.email,
            "address_changed": voulues.address != avant.address,
        })),
    )
    .await?;
    let fiche = la_mienne(&mut op).await?;
    op.valider().await?;
    Ok(Json(fiche.en_json()).into_response())
}
