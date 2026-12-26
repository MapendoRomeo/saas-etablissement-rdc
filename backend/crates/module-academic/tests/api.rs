//! Structure pédagogique, classes, cours, matières et offres (E-06).
//! Chaque test crée son établissement ; `DATABASE_URL` est requis.

use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

#[path = "api/classes.rs"]
mod classes;
#[path = "api/cours.rs"]
mod cours;
#[path = "api/droits.rs"]
mod droits;
#[path = "api/offres.rs"]
mod offres;
#[path = "api/regles_classes.rs"]
mod regles_classes;
#[path = "api/structure.rs"]
mod structure;

pub async fn preparer() -> (Banc, Ecole) {
    let banc = Banc::nouveau(module_academic::routes()).await;
    let ecole = banc.ecole().await;
    (banc, ecole)
}

/// Appelle `/api/v1/academics{chemin}` et rend le statut et le corps.
pub async fn appel(
    banc: &Banc,
    compte: &Compte,
    methode: &str,
    chemin: &str,
    corps: Option<Value>,
) -> (u16, Value) {
    let (statut, corps) = banc
        .appeler(
            methode,
            &format!("/api/v1/academics{chemin}"),
            compte,
            corps,
        )
        .await;
    (statut.as_u16(), corps)
}

/// Même appel par la direction, dont le statut attendu est contrôlé.
pub async fn direction(
    banc: &Banc,
    methode: &str,
    chemin: &str,
    corps: Option<Value>,
    attendu: u16,
) -> Value {
    let (statut, corps) = appel(banc, &banc.directeur, methode, chemin, corps).await;
    assert_eq!(statut, attendu, "{methode} {chemin} : {corps}");
    corps
}

/// Refus de la direction : statut et code d'erreur.
pub async fn refus(
    banc: &Banc,
    methode: &str,
    chemin: &str,
    corps: Value,
    attendu: (u16, &str),
) -> Value {
    let (statut, corps) = appel(banc, &banc.directeur, methode, chemin, Some(corps)).await;
    assert_eq!(
        (statut, corps["code"].as_str().unwrap_or_default()),
        attendu,
        "{methode} {chemin} : {corps}"
    );
    corps
}

pub fn detail(corps: &Value, champ: &str) -> bool {
    corps["details"].as_array().is_some_and(|details| {
        details.iter().any(|d| {
            d.as_str()
                .is_some_and(|d| d.starts_with(&format!("{champ} :")))
        })
    })
}

pub fn elements(corps: &Value) -> &Vec<Value> {
    corps["items"].as_array().expect("liste")
}

pub fn noms<'a>(liste: &'a [Value], chemin: &str) -> Vec<&'a str> {
    liste
        .iter()
        .map(|element| {
            element
                .pointer(chemin)
                .and_then(Value::as_str)
                .unwrap_or("∅")
        })
        .collect()
}

/// Exécute une requête de préparation avec des identifiants.
pub async fn executer(banc: &Banc, sql: &'static str, ids: &[Uuid]) {
    let mut requete = sqlx::query(sql).bind(banc.tenant);
    for id in ids {
        requete = requete.bind(*id);
    }
    requete.execute(&banc.admin).await.expect("préparation");
}

/// Crée une matière et rend son identifiant.
pub async fn matiere(banc: &Banc, code: &str, nom: &str, coefficient: &str) -> String {
    let corps = json!({ "code": code, "name": nom, "default_coefficient": coefficient });
    direction(banc, "POST", "/subjects", Some(corps), 201).await["id"]
        .as_str()
        .expect("identifiant")
        .to_string()
}
