//! Tests d'intégration des élèves, tuteurs, inscriptions et données de santé.
//! `cargo test -p module-people -- --include-ignored` avec `DATABASE_URL`.

#[path = "api/comptes.rs"]
mod comptes;
#[path = "api/doublons.rs"]
mod doublons;
#[path = "api/eleves.rs"]
mod eleves;
#[path = "api/import.rs"]
mod import;
#[path = "api/inscriptions.rs"]
mod inscriptions;
#[path = "api/photos.rs"]
mod photos;
#[path = "api/preinscriptions.rs"]
mod preinscriptions;
#[path = "api/sante.rs"]
mod sante;
#[path = "api/tuteurs.rs"]
mod tuteurs;

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

async fn banc() -> (Banc, Ecole) {
    let banc = Banc::nouveau(module_people::routes()).await;
    let ecole = banc.ecole().await;
    (banc, ecole)
}

/// Saisie minimale valide d'un nouvel élève et de sa mère.
fn nouvel_eleve(nom: &str, prenom: &str) -> Value {
    json!({
        "last_name": nom, "first_name": prenom, "gender": "F", "birth_date": "2012-03-14",
        "guardians": [{
            "last_name": nom, "first_name": format!("Mère de {prenom}"),
            "relationship_type": "mother", "phone": "081 234 56 78",
        }],
    })
}

async fn creer(banc: &Banc, corps: Value) -> Value {
    let (statut, eleve) = banc
        .appeler("POST", "/api/v1/students", &banc.directeur, Some(corps))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{eleve}");
    eleve
}

/// Appel attendu en échec : statut et code stables.
async fn refuse(
    banc: &Banc,
    methode: &str,
    chemin: &str,
    compte: &Compte,
    corps: Option<Value>,
    attendu: (StatusCode, &str),
) -> Value {
    let (statut, reponse) = banc.appeler(methode, chemin, compte, corps).await;
    assert_eq!(
        (statut, reponse["code"].as_str().unwrap_or_default()),
        attendu,
        "{methode} {chemin} : {reponse}"
    );
    reponse
}

fn details(reponse: &Value) -> Vec<&str> {
    reponse["details"]
        .as_array()
        .expect("détails")
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

fn noms(liste: &Value) -> Vec<&str> {
    liste["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|ligne| ligne["display_name"].as_str())
        .collect()
}

fn id(valeur: &Value) -> Uuid {
    valeur
        .as_str()
        .and_then(|brut| Uuid::parse_str(brut).ok())
        .unwrap_or_else(|| panic!("identifiant attendu : {valeur}"))
}

/// Dernière entrée d'audit d'une action : `(before_data, after_data)`.
async fn dernier_audit(banc: &Banc, action: &str) -> (Option<Value>, Option<Value>) {
    sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(banc.tenant)
    .bind(action)
    .fetch_one(&banc.admin)
    .await
    .expect("audit")
}
