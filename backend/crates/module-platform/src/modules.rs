//! Modules souscrits (US-05-03) : catalogue, correspondance avec l'API et refus
//! côté serveur des fonctions non souscrites.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use socle::session::etablissement_du_jeton;
use socle::{AppState, ErreurApi};

use crate::saisie::Anomalies;

/// Codes de `saas_modules` (migration 0029), dans l'ordre d'affichage.
pub const CODES: &[&str] = &[
    "school",
    "people",
    "staff",
    "timetable",
    "attendance",
    "assessment",
    "finance",
    "payroll",
    "family",
    "documents",
    "reporting",
];

/// Domaine d'API → module facultatif. Un domaine absent d'ici appartient au
/// socle ou à un module toujours inclus.
const DOMAINES: &[(&str, &str)] = &[
    ("timetable", "timetable"),
    ("attendance", "attendance"),
    ("assessment", "assessment"),
    ("report-cards", "assessment"),
    ("finance", "finance"),
    ("payroll", "payroll"),
    ("family", "family"),
    ("documents", "documents"),
    ("reports", "reporting"),
];

/// Rapport → module dont il montre les données : il faut alors les deux.
const RAPPORTS: &[(&str, &str)] = &[
    ("attendance", "attendance"),
    ("results", "assessment"),
    ("finance", "finance"),
    ("payroll", "payroll"),
];

/// L'accueil de chacun, y compris sans le module « Rapports ».
const ACCUEIL: &str = "/api/v1/reports/dashboard";

/// Modules facultatifs dont ce chemin sert les données ; aucun pour le socle.
fn modules_du_chemin(chemin: &str) -> Vec<&'static str> {
    let Some(suite) = chemin
        .strip_prefix("/api/v1/")
        .filter(|_| chemin != ACCUEIL)
    else {
        return Vec::new();
    };
    let mut parties = suite.split('/');
    let mut chercher = |table: &[(&str, &'static str)]| {
        let partie = parties.next()?;
        let (_, module) = table.iter().find(|(nom, _)| *nom == partie)?;
        Some(*module)
    };
    let mut modules: Vec<_> = chercher(DOMAINES).into_iter().collect();
    if modules == ["reporting"] {
        modules.extend(chercher(RAPPORTS));
    }
    modules
}

pub fn controler(anomalies: &mut Anomalies, modules: &[String]) {
    for module in modules {
        anomalies.exiger(
            CODES.contains(&module.as_str()),
            "modules",
            &format!("module inconnu : {module}."),
        );
    }
}

/// Couche à poser sur les routes des modules métier : `403
/// MODULE_NOT_SUBSCRIBED` quand l'abonnement de l'établissement n'inclut pas le
/// module. Sans abonnement en cours, rien n'est fermé.
///
/// Une session absente ou invalide passe : le handler répond `401` lui-même.
pub async fn exiger_module_souscrit(
    State(etat): State<AppState>,
    requete: Request,
    suite: Next,
) -> Response {
    let modules = modules_du_chemin(requete.uri().path());
    if modules.is_empty() {
        return suite.run(requete).await;
    }
    let Some(etablissement) = etablissement_du_jeton(&etat, requete.headers()) else {
        return suite.run(requete).await;
    };
    let ouvert: Result<bool, sqlx::Error> =
        sqlx::query_scalar("SELECT bool_and(saas_module_ouvert($1, m)) FROM unnest($2::text[]) m")
            .bind(etablissement)
            .bind(modules)
            .fetch_one(etat.pool())
            .await;
    match ouvert {
        Ok(true) => suite.run(requete).await,
        Ok(false) => ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "MODULE_NOT_SUBSCRIBED",
            "Ce module n'est pas inclus dans l'abonnement de votre établissement.",
        )
        .into_response(),
        Err(erreur) => ErreurApi::interne(&erreur).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_domaine_facultatif_designe_un_module_connu() {
        for (_, module) in DOMAINES.iter().chain(RAPPORTS) {
            assert!(CODES.contains(module), "module inconnu : {module}");
        }
    }

    #[test]
    fn seuls_les_domaines_facultatifs_sont_filtres() {
        let attendus: &[(&str, &[&str])] = &[
            ("/api/v1/payroll/runs", &["payroll"]),
            ("/api/v1/report-cards", &["assessment"]),
            ("/api/v1/students", &[]),
            ("/api/v1/reports/enrollments", &["reporting"]),
            ("/api/v1/reports/exports", &["reporting"]),
            ("/api/v1/reports/dashboard", &[]),
            ("/api/v1/subscriptions/current", &[]),
            ("/health/live", &[]),
        ];
        for (chemin, modules) in attendus {
            assert_eq!(modules_du_chemin(chemin), *modules, "{chemin}");
        }
    }

    /// Avoir les rapports n'ouvre pas les données d'un module non souscrit, ni à
    /// l'écran, ni en fichier.
    #[test]
    fn un_rapport_demande_aussi_le_module_qu_il_montre() {
        for (suite, module) in [
            ("finance", "finance"),
            ("payroll/export", "payroll"),
            ("payroll/exports", "payroll"),
            ("results", "assessment"),
            ("attendance", "attendance"),
        ] {
            let chemin = format!("/api/v1/reports/{suite}");
            assert_eq!(
                modules_du_chemin(&chemin),
                ["reporting", module],
                "{chemin}"
            );
        }
    }
}
