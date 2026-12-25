//! Contrôles sur l'application telle qu'elle est servie : ce que chaque module
//! vérifie seul doit rester vrai une fois assemblé.

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use sqlx::types::Uuid;

async fn banc() -> Banc {
    let mut banc = Banc::nouveau(Router::new()).await;
    banc.app = api::application(banc.etat.clone());
    banc
}

/// Abonne l'établissement à une offre limitée à `modules`.
async fn abonner(banc: &Banc, modules: &[&str]) {
    let (offre, abonnement) = (Uuid::now_v7(), Uuid::now_v7());
    let code = format!("T{}", &offre.simple().to_string()[20..]).to_uppercase();
    sqlx::query(
        "INSERT INTO saas_plans (id, code, name, billing_interval, price_minor, currency, trial_days,
                                 payment_terms_days, grace_days, reminder_days, created_by)
         VALUES ($1, $2, 'Offre limitée', 'yearly', 50000, 'USD', 0, 30, 15, 15, $3)",
    )
    .bind(offre)
    .bind(code)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("offre");
    sqlx::query(
        "INSERT INTO saas_subscriptions (id, tenant_id, plan_id, status, billing_interval, price_minor,
                                         currency, payment_terms_days, grace_days, reminder_days,
                                         start_date, anchor_date, current_period_start,
                                         current_period_end, auto_renew, created_by)
         VALUES ($1, $2, $3, 'active', 'yearly', 50000, 'USD', 30, 15, 15, current_date, current_date,
                 current_date, current_date + 364, true, $4)",
    )
    .bind(abonnement)
    .bind(banc.tenant)
    .bind(offre)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("abonnement");
    sqlx::query(
        "INSERT INTO saas_subscription_modules (subscription_id, module_code)
         SELECT $1, unnest($2::text[])",
    )
    .bind(abonnement)
    .bind(modules)
    .execute(&banc.admin)
    .await
    .expect("modules souscrits");
}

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
    // Le cœur du produit et l'accueil restent ouverts.
    for chemin in [
        "/api/v1/students",
        "/api/v1/school",
        "/api/v1/reports/dashboard",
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
