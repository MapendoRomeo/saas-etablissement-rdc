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

/// L'accueil de chacun, y compris sans le module « Rapports ».
const ACCUEIL: &str = "/api/v1/reports/dashboard";

/// Module facultatif servant ce chemin, s'il y en a un.
fn module_du_chemin(chemin: &str) -> Option<&'static str> {
    if chemin == ACCUEIL {
        return None;
    }
    let domaine = chemin.strip_prefix("/api/v1/")?.split('/').next()?;
    DOMAINES
        .iter()
        .find(|(prefixe, _)| *prefixe == domaine)
        .map(|(_, module)| *module)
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
    let Some(module) = module_du_chemin(requete.uri().path()) else {
        return suite.run(requete).await;
    };
    let Some(etablissement) = etablissement_du_jeton(&etat, requete.headers()) else {
        return suite.run(requete).await;
    };
    let ouvert: Result<bool, sqlx::Error> = sqlx::query_scalar("SELECT saas_module_ouvert($1, $2)")
        .bind(etablissement)
        .bind(module)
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
        for (_, module) in DOMAINES {
            assert!(CODES.contains(module), "module inconnu : {module}");
        }
    }

    #[test]
    fn seuls_les_domaines_facultatifs_sont_filtres() {
        assert_eq!(module_du_chemin("/api/v1/payroll/runs"), Some("payroll"));
        assert_eq!(module_du_chemin("/api/v1/report-cards"), Some("assessment"));
        assert_eq!(module_du_chemin("/api/v1/students"), None);
        assert_eq!(
            module_du_chemin("/api/v1/reports/finance"),
            Some("reporting")
        );
        assert_eq!(module_du_chemin("/api/v1/reports/dashboard"), None);
        assert_eq!(module_du_chemin("/api/v1/subscriptions/current"), None);
        assert_eq!(module_du_chemin("/health/live"), None);
    }
}
