//! Caisses et leurs caissiers (US-13-01). Une caisse tient une seule devise.
//! Sans caissier choisi, toute personne qui encaisse peut l'ouvrir.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::attributions_roles::charger_droits_acteur;
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{Controle, LECTURE_TRESORERIE, pour_audit};

/// Ouvrir une caisse, y encaisser et la clôturer.
const ENCAISSER: &str = "payment.create";

const CALCULES: &[&str] = &[
    "used",
    "open_session",
    "last_closing_balance_minor",
    "can_open",
];

macro_rules! caisse_json {
    () => {
        "jsonb_build_object(
            'id', g.id, 'code', g.code, 'name', g.name, 'currency', g.currency,
            'campus', CASE WHEN c.id IS NOT NULL
                           THEN jsonb_build_object('id', c.id, 'name', c.name) END,
            'active', g.active, 'version', g.version,
            'cashiers', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                    'user_id', l.user_id, 'label', l.label) ORDER BY l.label, l.user_id), '[]'::jsonb)
                FROM libelles_comptes(ARRAY(
                    SELECT m.user_id FROM cash_register_cashiers k
                      JOIN tenant_memberships m
                        ON m.tenant_id = k.tenant_id AND m.id = k.membership_id
                     WHERE k.tenant_id = g.tenant_id AND k.cash_register_id = g.id)) l),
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
    let mut items: Vec<Value> = sqlx::query_scalar(concat!(
        "SELECT ",
        caisse_json!(),
        " WHERE g.tenant_id = $1 AND ($2::boolean IS NULL OR g.active = $2)
          ORDER BY g.active DESC, g.name"
    ))
    .bind(acteur.tenant_id())
    .bind(filtres.active)
    .fetch_all(&mut *op)
    .await?;
    for caisse in &mut items {
        dire_si_ouvrable(&op, caisse);
    }
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

/// `can_open` : l'acteur encaisse et fait partie des caissiers, ou la caisse
/// n'en a pas. L'ouverture d'une session s'y fie aussi.
fn dire_si_ouvrable(op: &Operation<'_>, caisse: &mut Value) {
    let moi = json!(op.acteur.user_id());
    let admis = caisse["cashiers"].as_array().is_some_and(|caissiers| {
        caissiers.is_empty() || caissiers.iter().any(|caissier| caissier["user_id"] == moi)
    });
    caisse["can_open"] = json!(admis && op.peut(ENCAISSER));
}

/// Comptes actifs qui encaissent. Un rôle limité à une classe ouvre aussi une
/// caisse : `comptes_habilites`, qui cherche un droit d'école entière, l'oublierait.
async fn comptes_qui_encaissent(op: &mut Operation<'_>) -> Result<Vec<Uuid>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let candidats: Vec<Uuid> = sqlx::query_scalar(
        "SELECT m.user_id FROM tenant_memberships m
          WHERE m.tenant_id = $1 AND m.status = 'active'
            AND (m.is_owner OR EXISTS (
                SELECT 1 FROM membership_role_assignments a
                 WHERE a.tenant_id = m.tenant_id AND a.membership_id = m.id
                   AND (a.role_code IN (SELECT role_code FROM iam_lister_roles_systeme()
                                         WHERE permission_code = $2)
                        OR EXISTS (SELECT 1 FROM custom_role_permissions c
                                    WHERE c.tenant_id = a.tenant_id AND c.role_id = a.custom_role_id
                                      AND c.permission_code = $2))))",
    )
    .bind(tenant_id)
    .bind(ENCAISSER)
    .fetch_all(&mut **op)
    .await?;
    let mut comptes = Vec::new();
    for compte in candidats {
        // Un rôle désactivé ne donne plus rien : seuls comptent les droits lus
        // comme pour une requête de cette personne.
        let droits = charger_droits_acteur(&mut *op, tenant_id, compte).await?;
        if droits.permissions.contains(ENCAISSER) {
            comptes.push(compte);
        }
    }
    Ok(comptes)
}

/// Personnes proposées comme caissiers.
pub async fn caissiers_possibles(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "fee.manage").await?;
    let comptes = comptes_qui_encaissent(&mut op).await?;
    let items: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('user_id', user_id, 'label', label)
           FROM libelles_comptes($1) ORDER BY label, user_id",
    )
    .bind(&comptes)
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
    /// Absent : inchangé ; vide : toute personne qui encaisse.
    cashier_ids: Option<Vec<Uuid>>,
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

pub async fn lire(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut caisse: Value = sqlx::query_scalar(concat!(
        "SELECT ",
        caisse_json!(),
        " WHERE g.tenant_id = $1 AND g.id = $2"
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Caisse introuvable."))?;
    dire_si_ouvrable(op, &mut caisse);
    Ok(caisse)
}

/// Seule une personne qui encaisse ici peut être choisie comme caissier.
async fn verifier_caissiers(
    op: &mut Operation<'_>,
    controle: &mut Controle,
    caissiers: Option<&[Uuid]>,
) -> Result<(), ErreurApi> {
    let caissiers = caissiers.unwrap_or_default();
    if caissiers.is_empty() {
        return Ok(());
    }
    let admis = comptes_qui_encaissent(op).await?;
    let refuses: Vec<Uuid> = caissiers
        .iter()
        .filter(|compte| !admis.contains(compte))
        .copied()
        .collect();
    if refuses.is_empty() {
        return Ok(());
    }
    // Un compte d'une autre école n'a pas de nom ici : rien ne dit qu'il existe.
    let noms: Vec<String> =
        sqlx::query_scalar("SELECT label FROM libelles_comptes($1) ORDER BY label")
            .bind(&refuses)
            .fetch_all(&mut **op)
            .await?;
    let message = if noms.is_empty() {
        "choisissez des personnes qui encaissent dans cette école.".to_string()
    } else {
        format!(
            "retirez {} : seule une personne qui encaisse peut être caissier.",
            noms.join(", ")
        )
    };
    controle.refuser("cashier_ids", &message);
    Ok(())
}

async fn ecrire_caissiers(
    op: &mut Operation<'_>,
    caisse: Uuid,
    caissiers: Option<&[Uuid]>,
) -> Result<(), ErreurApi> {
    let Some(caissiers) = caissiers else {
        return Ok(());
    };
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "DELETE FROM cash_register_cashiers WHERE tenant_id = $1 AND cash_register_id = $2",
    )
    .bind(tenant_id)
    .bind(caisse)
    .execute(&mut **op)
    .await?;
    sqlx::query(
        "INSERT INTO cash_register_cashiers (id, tenant_id, cash_register_id, membership_id)
         SELECT gen_random_uuid(), m.tenant_id, $2, m.id FROM tenant_memberships m
          WHERE m.tenant_id = $1 AND m.user_id = ANY($3)",
    )
    .bind(tenant_id)
    .bind(caisse)
    .bind(caissiers)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Ce que l'audit retient d'une caisse. Ses caissiers y sont par leur compte :
/// le libellé d'un compte sans fiche est son adresse e-mail.
fn trace(caisse: &Value) -> Value {
    let mut copie = pour_audit(caisse, CALCULES);
    copie["cashiers"] = caisse["cashiers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|caissier| caissier["user_id"].clone())
        .collect();
    copie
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
    verifier_caissiers(&mut op, &mut controle, saisie.cashier_ids.as_deref()).await?;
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
    ecrire_caissiers(&mut op, id, saisie.cashier_ids.as_deref()).await?;
    let caisse = lire(&mut op, id).await?;
    op.auditer(
        "cash_register.saved",
        "cash_register",
        Some(id),
        None,
        Some(&trace(&caisse)),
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
    verifier_caissiers(&mut op, &mut controle, saisie.cashier_ids.as_deref()).await?;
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
    ecrire_caissiers(&mut op, id, saisie.cashier_ids.as_deref()).await?;
    let apres = lire(&mut op, id).await?;
    op.auditer(
        "cash_register.saved",
        "cash_register",
        Some(id),
        Some(&trace(&avant)),
        Some(&trace(&apres)),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
