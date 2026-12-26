//! Contrôles sur l'application telle qu'elle est servie : ce que chaque module
//! vérifie seul doit rester vrai une fois assemblé.

#[path = "commun/abonnement.rs"]
mod abonnement;
mod commun;

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use sqlx::types::Uuid;

use abonnement::abonner;
use commun::banc;

async fn lire(banc: &Banc, compte: &Compte, chemin: &str) -> (StatusCode, Value) {
    banc.appeler("GET", chemin, compte, None).await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_module_non_souscrit_est_ferme_dans_l_application_servie() {
    let banc = banc().await;
    // L'accueil demande une année scolaire active.
    banc.ecole().await;
    let directeur = &banc.directeur;
    let facultatifs = [
        "/api/v1/timetable/slots",
        "/api/v1/attendance/today",
        "/api/v1/assessment/evaluations",
        "/api/v1/report-cards",
        "/api/v1/finance/invoices",
        "/api/v1/payroll/runs",
        "/api/v1/documents",
        "/api/v1/family/children",
        "/api/v1/reports/finance",
    ];

    // Sans abonnement enregistré, rien n'est fermé.
    let (_, session) = lire(&banc, directeur, "/api/v1/me").await;
    assert_eq!(session["modules"].as_array().map(Vec::len), Some(11));
    for chemin in facultatifs {
        let (_, corps) = lire(&banc, directeur, chemin).await;
        assert_ne!(corps["code"], "MODULE_NOT_SUBSCRIBED", "{chemin}");
    }

    abonner(&banc, &["attendance"]).await;
    let (statut, session) = lire(&banc, directeur, "/api/v1/me").await;
    assert_eq!(statut, StatusCode::OK, "{session}");
    assert_eq!(
        session["modules"],
        json!(["school", "people", "staff", "attendance"]),
        "les modules de base, puis celui de l'offre"
    );
    for chemin in facultatifs {
        let (statut, corps) = lire(&banc, directeur, chemin).await;
        if chemin.contains("attendance") {
            assert_ne!(corps["code"], "MODULE_NOT_SUBSCRIBED");
        } else {
            assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin} : {corps}");
            assert_eq!(corps["code"], "MODULE_NOT_SUBSCRIBED", "{chemin}");
        }
    }
    // Le cœur du produit et l'accueil restent ouverts, comme la copie des données : elles
    // sont à l'école, quelle que soit son offre (FR-SBS-006).
    for chemin in [
        "/api/v1/students",
        "/api/v1/school",
        "/api/v1/reports/dashboard",
        "/api/v1/school/data-exports",
    ] {
        let (statut, corps) = lire(&banc, directeur, chemin).await;
        assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_synchronisation_ne_contourne_pas_l_abonnement() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    abonner(&banc, &["attendance"]).await;
    let saisie = json!({ "mutations": [{
        "client_mutation_id": Uuid::now_v7(), "type": "mark.record", "base_version": null,
        "recorded_at": "2026-10-05T08:00:00Z",
        "payload": { "evaluation_id": Uuid::now_v7(), "enrollment_id": ecole.eleves_a[0].inscription,
                     "score": "12", "is_absent": false },
    }] });
    let (statut, corps) = banc
        .appeler("POST", "/api/v1/sync/push", &ecole.enseignant, Some(saisie))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let resultat = &corps["results"][0];
    assert_eq!(resultat["status"], "rejected", "{corps}");
    assert_eq!(resultat["code"], "MODULE_NOT_SUBSCRIBED", "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_session_absente_est_refusee_avant_tout() {
    let banc = banc().await;
    let (statut, _, _) = banc
        .appeler_brut("GET", "/api/v1/payroll/runs", None, None, &[])
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}
