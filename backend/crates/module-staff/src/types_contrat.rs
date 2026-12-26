//! Types de contrat de l'établissement (CDI, CDD, vacation…). Aucun n'est
//! imposé : l'école crée les siens, à tout moment (FR-TNT-009).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Resultat};
use uuid::Uuid;

use crate::commun::{Controle, Identifiant};

#[derive(sqlx::FromRow)]
struct TypeContrat {
    id: Uuid,
    code: String,
    name: String,
    description: Option<String>,
    active: bool,
    version: i64,
}

impl TypeContrat {
    fn en_json(&self) -> Value {
        json!({
            "id": self.id,
            "code": self.code,
            "name": self.name,
            "description": self.description,
            "active": self.active,
            "version": self.version,
        })
    }
}

/// `GET /staff/contract-types` : actifs d'abord, inactifs compris.
pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["contract.read", "contract.create"])
        .await?;
    let types: Vec<TypeContrat> = sqlx::query_as(
        "SELECT id, code, name, description, active, version FROM contract_types
         WHERE tenant_id = $1 ORDER BY active DESC, lower(name), id",
    )
    .bind(acteur.tenant_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = types.iter().map(TypeContrat::en_json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieType {
    code: Option<String>,
    name: Option<String>,
    description: Option<String>,
    #[serde(default = "actif")]
    active: bool,
    /// Exigée en modification.
    version: Option<i64>,
}

const fn actif() -> bool {
    true
}

impl SaisieType {
    fn valider(&self) -> Result<(String, String, Option<String>), ErreurApi> {
        let mut controle = Controle::default();
        let code = controle.code("code", self.code.as_deref());
        let code = controle.present("code", code, "Indiquez un code, par exemple CDI.");
        let name = controle.requis(
            "name",
            self.name.as_deref(),
            120,
            "Indiquez le nom du type.",
        );
        let description = controle.libre("description", self.description.as_deref(), 500);
        controle.verifier()?;
        Ok((code.unwrap_or_default(), name, description))
    }
}

const CODE_PRIS: [(&str, &str, &str); 1] = [(
    "contract_types_code_unique",
    "CONTRACT_TYPE_EXISTS",
    "Un type de contrat porte déjà ce code.",
)];

/// `POST /staff/contract-types`
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieType>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "contract.create")
        .await?;
    let (code, name, description) = saisie.valider()?;
    let cree: TypeContrat = sqlx::query_as(
        "INSERT INTO contract_types (id, tenant_id, code, name, description, active)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id, code, name, description, active, version",
    )
    .bind(Uuid::now_v7())
    .bind(acteur.tenant_id())
    .bind(code)
    .bind(name)
    .bind(description)
    .bind(saisie.active)
    .fetch_one(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, &CODE_PRIS))?;
    let valeur = cree.en_json();
    op.auditer(
        "contract_type.saved",
        "contract_type",
        Some(cree.id),
        None,
        Some(&valeur),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(valeur)).into_response())
}

/// `PUT /staff/contract-types/{id}` : un type utilisé se désactive, il ne se
/// supprime pas.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieType>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "contract.update")
        .await?;
    let (code, name, description) = saisie.valider()?;
    let avant: TypeContrat = sqlx::query_as(
        "SELECT id, code, name, description, active, version FROM contract_types
         WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Type de contrat introuvable."))?;
    if saisie.version != Some(avant.version) {
        return Err(ErreurApi::version_perimee());
    }
    let apres: TypeContrat = sqlx::query_as(
        "UPDATE contract_types
         SET code = $3, name = $4, description = $5, active = $6, updated_at = now(),
             version = version + 1
         WHERE tenant_id = $1 AND id = $2
         RETURNING id, code, name, description, active, version",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(code)
    .bind(name)
    .bind(description)
    .bind(saisie.active)
    .fetch_one(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, &CODE_PRIS))?;
    let valeur = apres.en_json();
    op.auditer(
        "contract_type.saved",
        "contract_type",
        Some(id),
        Some(&avant.en_json()),
        Some(&valeur),
    )
    .await?;
    op.valider().await?;
    Ok(Json(valeur).into_response())
}
