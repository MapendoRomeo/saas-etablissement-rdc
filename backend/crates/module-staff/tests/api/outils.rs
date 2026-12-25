//! Préparation et lectures communes aux tests du module.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use sqlx::PgPool;
use uuid::Uuid;

pub async fn banc() -> Banc {
    Banc::nouveau(module_staff::routes()).await
}

pub fn code(corps: &Value) -> &str {
    corps["code"].as_str().unwrap_or_default()
}

pub fn id(corps: &Value) -> Uuid {
    corps["id"]
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .unwrap_or_else(|| panic!("identifiant absent : {corps}"))
}

/// Détails de validation, sous la forme « champ : message ».
pub fn details(corps: &Value) -> String {
    corps["details"].to_string()
}

pub async fn lire(banc: &Banc, compte: &Compte, chemin: &str) -> Value {
    let (statut, corps) = banc
        .appeler("GET", &format!("/api/v1/staff{chemin}"), compte, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "GET {chemin} : {corps}");
    corps
}

pub async fn ecrire(
    banc: &Banc,
    compte: &Compte,
    methode: &str,
    chemin: &str,
    corps: Value,
) -> (StatusCode, Value) {
    banc.appeler(
        methode,
        &format!("/api/v1/staff{chemin}"),
        compte,
        Some(corps),
    )
    .await
}

pub async fn reussir(
    banc: &Banc,
    compte: &Compte,
    methode: &str,
    chemin: &str,
    corps: Value,
) -> Value {
    let (statut, reponse) = ecrire(banc, compte, methode, chemin, corps).await;
    assert!(
        matches!(statut, StatusCode::OK | StatusCode::CREATED),
        "{methode} {chemin} : {statut} {reponse}"
    );
    reponse
}

/// Refus attendu : statut et code stable.
pub async fn refuser(
    banc: &Banc,
    compte: &Compte,
    methode: &str,
    chemin: &str,
    corps: Value,
    attendu: (StatusCode, &str),
) -> Value {
    let (statut, reponse) = ecrire(banc, compte, methode, chemin, corps).await;
    assert_eq!(
        (statut, code(&reponse)),
        attendu,
        "{methode} {chemin} : {reponse}"
    );
    reponse
}

pub async fn type_contrat(banc: &Banc, code: &str) -> Uuid {
    id(&reussir(
        banc,
        &banc.directeur,
        "POST",
        "/contract-types",
        json!({ "code": code, "name": format!("Contrat {code}") }),
    )
    .await)
}

pub async fn employe(banc: &Banc, nom: &str, prenom: &str, fonction: &str) -> Value {
    reussir(
        banc,
        &banc.directeur,
        "POST",
        "/employees",
        json!({
            "last_name": nom, "first_name": prenom, "function_title": fonction,
            "hire_date": "2024-09-02",
        }),
    )
    .await
}

/// Employé et enseignant rattachés à un compte ENSEIGNANT du banc.
pub async fn employe_de(banc: &Banc, compte: &Compte) -> Uuid {
    sqlx::query_scalar(
        "SELECT e.id FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE e.tenant_id = $1 AND p.user_id = $2",
    )
    .bind(banc.tenant)
    .bind(compte.user_id)
    .fetch_one(&banc.admin)
    .await
    .expect("employé du compte")
}

pub async fn version(banc: &Banc, employe: Uuid) -> i64 {
    lire(banc, &banc.directeur, &format!("/employees/{employe}")).await["version"]
        .as_i64()
        .expect("version")
}

pub async fn compter(admin: &PgPool, requete: &'static str, tenant: Uuid, cible: Uuid) -> i64 {
    sqlx::query_scalar(requete)
        .bind(tenant)
        .bind(cible)
        .fetch_one(admin)
        .await
        .expect("comptage")
}

/// Cours dont les notes sont accessibles au compte, d'après le socle.
pub async fn cours_accessibles(banc: &Banc, compte: &Compte) -> Vec<Uuid> {
    let mut tx = banc
        .etat
        .tenant_db
        .begin(
            kernel::TenantId::from_uuid(banc.tenant),
            Some(kernel::UserId::from_uuid(compte.user_id)),
        )
        .await
        .expect("transaction");
    let perimetre = socle::perimetre::charger(&mut tx, banc.tenant, compte.user_id, "grade.read")
        .await
        .expect("périmètre");
    tx.commit().await.expect("fin de lecture");
    perimetre.cours
}

/// Limite les rôles d'un compte à une classe, comme l'écran des utilisateurs.
pub async fn limiter(banc: &Banc, compte: &Compte, classe: Uuid) {
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), tenant_id, id, 'class', $3
         FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
    )
    .bind(banc.tenant)
    .bind(compte.membership_id)
    .bind(classe)
    .execute(&banc.admin)
    .await
    .expect("portée");
}
