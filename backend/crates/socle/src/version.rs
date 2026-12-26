//! Identification de la version déployée (EN-01-03).
//!
//! `GET /version` expose la version applicative, le SHA Git du commit déployé
//! et l'environnement (`development`, `staging`, `production`). Le SHA est lu
//! dans `GIT_SHA` à l'exécution, avec repli sur la valeur embarquée à la
//! compilation par l'image Docker (`GIT_SHA` en argument de build).

use axum::Json;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BuildInfo {
    pub version: String,
    pub git_sha: String,
    pub environment: String,
}

impl BuildInfo {
    /// Construit l'information de version à partir de valeurs explicites
    /// (testable sans variables d'environnement globales).
    pub fn from_values(
        version: Option<&str>,
        git_sha: Option<&str>,
        environment: Option<&str>,
    ) -> Self {
        fn clean(value: Option<&str>, fallback: &str) -> String {
            value
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or(fallback)
                .to_string()
        }

        let embedded_sha = option_env!("GIT_SHA").unwrap_or("unknown");
        Self {
            version: clean(version, env!("CARGO_PKG_VERSION")),
            git_sha: clean(git_sha, embedded_sha),
            environment: clean(environment, "development"),
        }
    }

    /// Lit la version depuis l'environnement d'exécution.
    pub fn from_env() -> Self {
        let version = std::env::var("APP_VERSION").ok();
        let git_sha = std::env::var("GIT_SHA").ok();
        let environment = std::env::var("APP_ENVIRONMENT").ok();
        Self::from_values(
            version.as_deref(),
            git_sha.as_deref(),
            environment.as_deref(),
        )
    }
}

/// `GET /version` — version exécutée par l'instance.
pub async fn endpoint() -> Json<BuildInfo> {
    Json(BuildInfo::from_env())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_valeurs_fournies_sont_reprises() {
        let info = BuildInfo::from_values(Some("1.2.3"), Some("abc1234"), Some("staging"));
        assert_eq!(info.version, "1.2.3");
        assert_eq!(info.git_sha, "abc1234");
        assert_eq!(info.environment, "staging");
    }

    #[test]
    fn les_valeurs_absentes_ou_vides_prennent_le_repli() {
        let info = BuildInfo::from_values(None, Some("   "), Some(""));
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_ne!(info.git_sha, "   ");
        assert_eq!(info.environment, "development");
    }

    #[test]
    fn le_json_expose_les_trois_champs() {
        let info = BuildInfo::from_values(Some("0.1.0"), Some("deadbeef"), Some("staging"));
        let json = serde_json::to_value(&info).expect("sérialisation JSON");
        assert_eq!(json["version"], "0.1.0");
        assert_eq!(json["git_sha"], "deadbeef");
        assert_eq!(json["environment"], "staging");
    }
}
