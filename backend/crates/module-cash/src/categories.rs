//! Catégories de dépenses.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::Controle;

macro_rules! categorie_json {
    () => {
        "jsonb_build_object('id', c.id, 'code', c.code, 'name', c.name, 'active', c.active,
            'version', c.version,
            'used', EXISTS (SELECT 1 FROM expenses d
                             WHERE d.tenant_id = c.tenant_id AND d.category_id = c.id))"
    };
}

pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.read").await?;
    let items: Vec<Value> = sqlx::query_scalar(concat!(
        "SELECT ",
        categorie_json!(),
        " FROM expense_categories c WHERE c.tenant_id = $1 ORDER BY c.active DESC, c.name"
    ))
    .bind(acteur.tenant_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    code: Option<String>,
    name: String,
    #[serde(default = "actif")]
    active: bool,
    /// Modification seulement : version lue.
    version: Option<i64>,
}

const fn actif() -> bool {
    true
}

async fn lire(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_scalar(concat!(
        "SELECT ",
        categorie_json!(),
        " FROM expense_categories c WHERE c.tenant_id = $1 AND c.id = $2 FOR UPDATE OF c"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Catégorie introuvable."))
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    let mut controle = Controle::default();
    let nom = controle.texte("name", &saisie.name, 2, 80);
    let code = controle.code(saisie.code.as_deref(), &nom);
    controle.conclure()?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO expense_categories (id, tenant_id, code, name, active)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&code)
    .bind(&nom)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(|err| {
        ErreurApi::contrainte(
            err,
            &[(
                "expense_categories_code_unique",
                "CODE_ALREADY_USED",
                "Une catégorie porte déjà ce code.",
            )],
        )
    })?;
    let categorie = lire(&mut op, id).await?;
    op.auditer(
        "expense_category.saved",
        "expense_category",
        Some(id),
        None,
        Some(&categorie),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(categorie)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "expense.manage").await?;
    let mut controle = Controle::default();
    let nom = controle.texte("name", &saisie.name, 2, 80);
    controle.conclure()?;
    let avant = lire(&mut op, id).await?;
    if avant["version"] != json!(saisie.version) {
        return Err(ErreurApi::version_perimee());
    }
    sqlx::query(
        "UPDATE expense_categories SET name = $3, active = $4, version = version + 1
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&nom)
    .bind(saisie.active)
    .execute(&mut *op)
    .await?;
    let apres = lire(&mut op, id).await?;
    op.auditer(
        "expense_category.saved",
        "expense_category",
        Some(id),
        Some(&avant),
        Some(&apres),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
