//! Assemblage du monolithe modulaire : le socle, puis les modules métier derrière
//! le contrôle de l'abonnement.

use std::sync::Arc;

use axum::{Router, middleware};
use socle::metrics::TransportCompte;
use socle::{AppState, composer, exploitation};

/// Application complète, telle que servie en production. Pour `/metrics`, elle compte
/// les e-mails de compte et relève l'état de la base et de la file : à appeler depuis
/// Tokio.
pub fn application(mut etat: AppState) -> Router {
    etat.mailer = Arc::new(TransportCompte::nouveau(etat.mailer, etat.metrics.clone()));
    tokio::spawn(exploitation::surveiller(
        etat.clone(),
        exploitation::PERIODE,
    ));
    // Un module non souscrit est refusé avant d'atteindre son code (US-05-03).
    let modules = modules().route_layer(middleware::from_fn_with_state(
        etat.clone(),
        module_platform::exiger_module_souscrit,
    ));
    composer(etat, modules)
}

/// Routes de tous les modules métier.
fn modules() -> Router<AppState> {
    Router::new()
        .merge(module_tenant::routes())
        .merge(module_academic::routes())
        .merge(module_people::routes())
        .merge(module_staff::routes())
        .merge(module_timetable::routes())
        .merge(module_attendance::routes())
        .merge(module_assessment::routes())
        .merge(module_reportcard::routes())
        .merge(module_finance::routes())
        .merge(module_cash::routes())
        .merge(module_payroll::routes())
        .merge(module_document::routes())
        .merge(module_notification::routes())
        .merge(module_reporting::routes())
        .merge(module_platform::routes())
        .merge(module_family::routes())
        .merge(module_sync::routes())
}
