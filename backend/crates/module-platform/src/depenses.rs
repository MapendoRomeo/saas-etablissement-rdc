//! Dépenses de la plateforme (FR-SAAS-007). Une dépense enregistrée ne change plus :
//! une erreur se corrige par une écriture inverse, datée du jour de la correction.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Pagination, Resultat};
use uuid::Uuid;

use crate::abonnements::{non_vide, paginer};
use crate::acces::OperationPlateforme;
use crate::saisie::Anomalies;

const PERMISSION: &[&str] = &["saas.expense.manage"];
const TRIS: &[&str] = &["spent_on", "beneficiary", "amount"];

/// Catégories de `saas_expenses` et leur libellé imprimé, dans l'ordre d'affichage.
pub const CATEGORIES: &[(&str, &str)] = &[
    ("hosting", "Hébergement"),
    ("messaging", "SMS et e-mails"),
    ("staff", "Personnel"),
    ("services", "Prestataires"),
    ("communication", "Communication"),
    ("travel", "Déplacements"),
    ("equipment", "Matériel"),
    ("bank_fees", "Frais bancaires"),
    ("taxes", "Taxes"),
    ("other", "Autre"),
];

pub fn categorie_connue(code: &str) -> bool {
    CATEGORIES.iter().any(|(connu, _)| *connu == code)
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    category: Option<String>,
    currency: Option<String>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    /// Texte du numéro, du bénéficiaire, de la référence ou du motif.
    q: Option<String>,
    sort: Option<String>,
}

/// Dépenses et contre-écritures, les plus récentes d'abord.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    let categorie = non_vide(filtres.category.as_deref());
    anomalies.exiger(
        categorie.is_none_or(categorie_connue),
        "category",
        "catégorie inconnue.",
    );
    let devise = non_vide(filtres.currency.as_deref());
    if let Some(devise) = devise {
        anomalies.devise("currency", devise);
    }
    let tri = anomalies.tri(filtres.sort.as_deref(), TRIS);
    anomalies.verifier()?;
    let mut corps = op
        .appeler(
            sqlx::query_scalar("SELECT saas_lister_depenses($1, $2, $3, $4, $5, $6, $7, $8, $9)")
                .bind(acteur.user_id())
                .bind(categorie)
                .bind(devise)
                .bind(filtres.from)
                .bind(filtres.to)
                .bind(non_vide(filtres.q.as_deref()))
                .bind(tri)
                .bind(pagination.limite())
                .bind(pagination.decalage()),
        )
        .await?;
    op.valider().await?;
    paginer(&mut corps, &pagination);
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Depense {
    category: String,
    beneficiary: String,
    amount_minor: i64,
    currency: String,
    spent_on: NaiveDate,
    reference: Option<String>,
    /// À quoi elle a servi.
    reason: String,
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Depense>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    anomalies.exiger(
        categorie_connue(&saisie.category),
        "category",
        "catégorie inconnue.",
    );
    let beneficiaire = anomalies.texte("beneficiary", &saisie.beneficiary, 2, 150);
    anomalies.exiger(
        saisie.amount_minor > 0,
        "amount_minor",
        "le montant doit être supérieur à zéro.",
    );
    anomalies.devise("currency", &saisie.currency);
    let reference = anomalies.texte_facultatif("reference", saisie.reference.as_deref(), 120);
    let motif = anomalies.texte("reason", &saisie.reason, 5, 500);
    anomalies.verifier()?;
    let resultat = op
        .appeler(
            sqlx::query_scalar(
                "SELECT saas_enregistrer_depense($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(acteur.user_id())
            .bind(&saisie.category)
            .bind(beneficiaire)
            .bind(saisie.amount_minor)
            .bind(&saisie.currency)
            .bind(saisie.spent_on)
            .bind(reference)
            .bind(motif)
            .bind(cle.0),
        )
        .await?;
    if resultat["replayed"] != true {
        let depense = &resultat["expense"];
        op.auditer(
            "saas_expense.recorded",
            "saas_expense",
            identifiant(depense),
            None,
            Some(depense),
        )
        .await?;
    }
    repondre(op, &resultat, resultat["expense"].clone()).await
}

#[derive(Debug, Deserialize)]
pub struct Annulation {
    reason: String,
}

/// Écriture inverse du même montant, datée d'aujourd'hui.
pub async fn annuler(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    cle: CleIdempotence,
    Corps(saisie): Corps<Annulation>,
) -> Resultat {
    let mut op = OperationPlateforme::ouvrir_espace(&etat, &acteur, PERMISSION).await?;
    let mut anomalies = Anomalies::default();
    let motif = anomalies.texte("reason", &saisie.reason, 5, 500);
    anomalies.verifier()?;
    let resultat = op
        .appeler(
            sqlx::query_scalar("SELECT saas_annuler_depense($1, $2, $3, $4)")
                .bind(acteur.user_id())
                .bind(id)
                .bind(motif)
                .bind(cle.0),
        )
        .await?;
    if resultat["replayed"] != true {
        op.auditer(
            "saas_expense.reversed",
            "saas_expense",
            Some(id),
            None,
            Some(&resultat["reversal"]),
        )
        .await?;
    }
    let corps = serde_json::json!({
        "expense": resultat["expense"],
        "reversal": resultat["reversal"],
    });
    repondre(op, &resultat, corps).await
}

async fn repondre(
    op: OperationPlateforme<'_>,
    resultat: &Value,
    corps: Value,
) -> Result<Response, ErreurApi> {
    op.valider().await?;
    let mut reponse = (StatusCode::CREATED, Json(corps)).into_response();
    if resultat["replayed"] == true {
        reponse.headers_mut().insert(
            "idempotency-replayed",
            axum::http::HeaderValue::from_static("true"),
        );
    }
    Ok(reponse)
}

fn identifiant(depense: &Value) -> Option<Uuid> {
    depense["id"].as_str().and_then(|id| id.parse().ok())
}
