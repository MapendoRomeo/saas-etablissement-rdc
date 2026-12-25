//! Caisses (US-13-01). Une caisse tient une seule devise.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Controle, LECTURE_TRESORERIE, pour_audit};

const CALCULES: &[&str] = &["used", "open_session", "last_closing_balance_minor"];

macro_rules! caisse_json {
    () => {
        "jsonb_build_object(
            'id', g.id, 'code', g.code, 'name', g.name, 'currency', g.currency,
            'campus', CASE WHEN c.id IS NOT NULL
                           THEN jsonb_build_object('id', c.id, 'name', c.name) END,
            'active', g.active, 'version', g.version,
            'used', EXISTS (SELECT 1 FROM cash_sessions s
                             WHERE s.tenant_id = g.tenant_id AND s.cash_register_id = g.id)
                 OR EXISTS (SELECT 1 FROM payments p
                             WHERE p.tenant_id = g.tenant_id AND p.cash_register_id = g.id),
            'open_session', (SELECT jsonb_build_object(
                    'id', s.id, 'opened_at', s.opened_at,
                    'cashier', (SELECT jsonb_build_object('user_id', l.user_id, 'label', l.label)
                                  FROM libelles_comptes(ARRAY[s.cashier_user_id]) l))
                FROM cash_sessions s
               WHERE s.tenant_id = g.tenant_id AND s.cash_register_id = g.id AND s.status = 'open'),
            'last_closing_balance_minor', (SELECT s.closing_balance_minor FROM cash_sessions s
               WHERE s.tenant_id = g.tenant_id AND s.cash_register_id = g.id AND s.status = 'closed'
               ORDER BY s.closed_at DESC LIMIT 1))
         FROM cash_registers g
         LEFT JOIN campuses c ON c.tenant_id = g.tenant_id AND c.id = g.campus_id"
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
        caisse_json!(),
        " WHERE g.tenant_id = $1 AND ($2::boolean IS NULL OR g.active = $2)
          ORDER BY g.active DESC, g.name"
    ))
    .bind(acteur.tenant_id())
    .bind(filtres.active)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieCaisse {
    code: Option<String>,
    name: String,
    currency: String,
    campus_id: Option<Uuid>,
    #[serde(default = "actif")]
    active: bool,
    version: Option<i64>,
}

const fn actif() -> bool {
    true
}

/// Réserve la caisse, puis la lit : une ouverture de session en cours se termine
/// avant que la session ouverte et l'usage de la caisse soient relus.
async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query("SELECT 1 FROM cash_registers WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
        .bind(tenant_id)
        .bind(id)
        .execute(&mut **op)
        .await?;
    lire(op, id).await
}

async fn lire(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query_scalar(concat!(
        "SELECT ",
        caisse_json!(),
        " WHERE g.tenant_id = $1 AND g.id = $2"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Caisse introuvable."))
}

async fn exiger_campus(op: &mut Operation<'_>, campus: Option<Uuid>) -> Result<(), ErreurApi> {
    let Some(campus) = campus else { return Ok(()) };
    let tenant_id = op.acteur.tenant_id();
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM campuses WHERE tenant_id = $1 AND id = $2)",
    )
    .bind(tenant_id)
    .bind(campus)
    .fetch_one(&mut **op)
    .await?;
    if existe {
        Ok(())
    } else {
        Err(ErreurApi::introuvable("Campus introuvable."))
    }
}

fn erreur_ecriture(erreur: sqlx::Error) -> ErreurApi {
    ErreurApi::contrainte(
        erreur,
        &[(
            "cash_registers_code_unique",
            "CODE_ALREADY_USED",
            "Une caisse porte déjà ce code.",
        )],
    )
}

pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieCaisse>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let mut controle = Controle::default();
    let nom = controle.texte("name", &saisie.name, 2, 60);
    let code = controle.code(saisie.code.as_deref(), &nom);
    let devise = controle.devise("currency", &saisie.currency);
    controle.conclure()?;
    exiger_campus(&mut op, saisie.campus_id).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO cash_registers (id, tenant_id, campus_id, code, name, currency, active)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(saisie.campus_id)
    .bind(&code)
    .bind(&nom)
    .bind(devise.code())
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(erreur_ecriture)?;
    let caisse = lire(&mut op, id).await?;
    op.auditer(
        "cash_register.saved",
        "cash_register",
        Some(id),
        None,
        Some(&pour_audit(&caisse, CALCULES)),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(caisse)).into_response())
}

pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(saisie): Corps<SaisieCaisse>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let mut controle = Controle::default();
    let nom = controle.texte("name", &saisie.name, 2, 60);
    let devise = controle.devise("currency", &saisie.currency);
    if saisie.version.is_none() {
        controle.refuser("version", "valeur manquante.");
    }
    controle.conclure()?;
    exiger_campus(&mut op, saisie.campus_id).await?;
    let avant = verrouiller(&mut op, id).await?;
    if avant["version"] != json!(saisie.version) {
        return Err(ErreurApi::version_perimee());
    }
    if avant["used"] == json!(true) && avant["currency"] != json!(devise.code()) {
        return Err(ErreurApi::conflit(
            "CASH_REGISTER_IN_USE",
            "Cette caisse a déjà servi : sa devise ne change plus. Désactivez-la et créez-en une autre.",
        ));
    }
    if !saisie.active && !avant["open_session"].is_null() {
        return Err(ErreurApi::conflit(
            "CASH_SESSION_OPEN",
            "Clôturez cette caisse avant de la désactiver.",
        ));
    }
    sqlx::query(
        "UPDATE cash_registers
            SET name = $3, currency = $4, campus_id = $5, active = $6,
                updated_at = now(), version = version + 1
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&nom)
    .bind(devise.code())
    .bind(saisie.campus_id)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(erreur_ecriture)?;
    let apres = lire(&mut op, id).await?;
    op.auditer(
        "cash_register.saved",
        "cash_register",
        Some(id),
        Some(&pour_audit(&avant, CALCULES)),
        Some(&pour_audit(&apres, CALCULES)),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
