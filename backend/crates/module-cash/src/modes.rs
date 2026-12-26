//! Modes de paiement (US-13-01). Un mode déjà utilisé garde sa nature : les
//! reçus passés et les totaux par mode restent justes.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Controle, LECTURE_TRESORERIE, pour_audit};

const CALCULES: &[&str] = &["used"];

const GENRES: [&str; 6] = [
    "cash",
    "transfer",
    "cheque",
    "mobile_money",
    "card",
    "other",
];

macro_rules! mode_json {
    () => {
        "jsonb_build_object(
            'id', m.id, 'code', m.code, 'name', m.name, 'kind', m.kind,
            'requires_reference', m.requires_reference, 'active', m.active, 'version', m.version,
            'used', EXISTS (SELECT 1 FROM payments p
                             WHERE p.tenant_id = m.tenant_id AND p.payment_method_id = m.id)
                 OR EXISTS (SELECT 1 FROM refunds f
                             WHERE f.tenant_id = m.tenant_id AND f.payment_method_id = m.id)
                 OR EXISTS (SELECT 1 FROM expenses d
                             WHERE d.tenant_id = m.tenant_id AND d.payment_method_id = m.id))"
    };
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    active: Option<bool>,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE_TRESORERIE).await?;
    let items: Vec<Value> = sqlx::query_scalar(concat!(
        "SELECT ",
        mode_json!(),
        " FROM payment_methods m
         WHERE m.tenant_id = $1 AND ($2::boolean IS NULL OR m.active = $2)
         ORDER BY m.active DESC, (m.kind = 'cash') DESC, m.name"
    ))
    .bind(acteur.tenant_id())
    .bind(filtres.active)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieMode {
    code: Option<String>,
    name: String,
    kind: String,
    #[serde(default)]
    requires_reference: bool,
    #[serde(default = "actif")]
    active: bool,
    version: Option<i64>,
}

const fn actif() -> bool {
    true
}

async fn lire(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_scalar(concat!(
        "SELECT ",
        mode_json!(),
        " FROM payment_methods m WHERE m.tenant_id = $1 AND m.id = $2 FOR UPDATE OF m"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Mode de paiement introuvable."))
}

fn erreur_ecriture(erreur: sqlx::Error) -> ErreurApi {
    ErreurApi::contrainte(
        erreur,
        &[(
            "payment_methods_code_unique",
            "CODE_ALREADY_USED",
            "Un mode de paiement porte déjà ce code.",
        )],
    )
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieMode>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let mut controle = Controle::default();
    let nom = controle.texte("name", &saisie.name, 2, 60);
    let code = controle.code(saisie.code.as_deref(), &nom);
    if !GENRES.contains(&saisie.kind.as_str()) {
        controle.refuser("kind", "choisissez un type de paiement.");
    }
    controle.conclure()?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO payment_methods (id, tenant_id, code, name, kind, requires_reference, active)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(&code)
    .bind(&nom)
    .bind(&saisie.kind)
    .bind(saisie.requires_reference)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(erreur_ecriture)?;
    let mode = lire(&mut op, id).await?;
    op.auditer(
        "payment_method.saved",
        "payment_method",
        Some(id),
        None,
        Some(&pour_audit(&mode, CALCULES)),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(mode)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieMode>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let mut controle = Controle::default();
    let nom = controle.texte("name", &saisie.name, 2, 60);
    if !GENRES.contains(&saisie.kind.as_str()) {
        controle.refuser("kind", "choisissez un type de paiement.");
    }
    let Some(version) = saisie.version else {
        controle.refuser("version", "valeur manquante.");
        return Err(controle
            .conclure()
            .expect_err("une erreur vient d'être ajoutée"));
    };
    controle.conclure()?;
    let avant = lire(&mut op, id).await?;
    if avant["version"] != json!(version) {
        return Err(ErreurApi::version_perimee());
    }
    if avant["used"] == json!(true) && avant["kind"] != json!(saisie.kind) {
        return Err(ErreurApi::conflit(
            "PAYMENT_METHOD_IN_USE",
            "Ce mode a déjà servi : son type ne change plus. Désactivez-le et créez-en un autre.",
        ));
    }
    sqlx::query(
        "UPDATE payment_methods
            SET name = $3, kind = $4, requires_reference = $5, active = $6,
                updated_at = now(), version = version + 1
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&nom)
    .bind(&saisie.kind)
    .bind(saisie.requires_reference)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(erreur_ecriture)?;
    let apres = lire(&mut op, id).await?;
    op.auditer(
        "payment_method.saved",
        "payment_method",
        Some(id),
        Some(&pour_audit(&avant, CALCULES)),
        Some(&pour_audit(&apres, CALCULES)),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
