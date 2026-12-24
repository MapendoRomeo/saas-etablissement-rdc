//! Refus métier des notes, communs à l'API et à la synchronisation : l'API les
//! traduit en réponse HTTP, la synchronisation en mutation `rejected`.

use std::borrow::Cow;

use axum::http::StatusCode;
use serde_json::Value;
use socle::ErreurApi;

type Texte = Cow<'static, str>;

pub const PERIODE_VERROUILLEE: &str = "GRADE_PERIOD_LOCKED";
pub const NOTE_HORS_BORNES: &str = "MARK_OUT_OF_RANGE";
pub const NOTE_PUBLIEE: &str = "MARK_ALREADY_PUBLISHED";

#[derive(Debug)]
pub enum Echec {
    /// Absent, d'un autre établissement ou hors du périmètre de l'acteur.
    Introuvable(Texte),
    Interdit(Texte),
    /// Règle métier (`422`).
    Regle(&'static str, Texte, Vec<String>),
    /// Conflit d'état (`409`), avec la valeur du serveur si elle est utile.
    Conflit(&'static str, Texte, Option<Value>),
    Saisie(Vec<String>),
    /// Panne technique : jamais présentée comme un refus.
    Technique(ErreurApi),
}

impl Echec {
    pub fn introuvable(message: impl Into<Texte>) -> Self {
        Self::Introuvable(message.into())
    }

    pub fn interdit(message: impl Into<Texte>) -> Self {
        Self::Interdit(message.into())
    }

    pub fn regle(code: &'static str, message: impl Into<Texte>) -> Self {
        Self::Regle(code, message.into(), Vec::new())
    }

    pub fn conflit(code: &'static str, message: impl Into<Texte>) -> Self {
        Self::Conflit(code, message.into(), None)
    }

    /// Code et message d'un refus ; `Err` rend la panne technique.
    pub fn refus(self) -> Result<(String, String), ErreurApi> {
        let (code, message): (&str, Texte) = match self {
            Self::Introuvable(message) => ("NOT_FOUND", message),
            Self::Interdit(message) => ("FORBIDDEN", message),
            Self::Regle(code, message, details) => (code, avec_details(message, &details)),
            Self::Conflit(code, message, _) => (code, message),
            Self::Saisie(details) => (
                "VALIDATION_ERROR",
                avec_details("Saisie invalide.".into(), &details),
            ),
            Self::Technique(erreur) => return Err(erreur),
        };
        Ok((code.to_string(), message.into_owned()))
    }
}

fn avec_details(message: Texte, details: &[String]) -> Texte {
    if details.is_empty() {
        message
    } else {
        format!("{message} {}", details.join(" ")).into()
    }
}

impl From<ErreurApi> for Echec {
    fn from(erreur: ErreurApi) -> Self {
        Self::Technique(erreur)
    }
}

impl From<sqlx::Error> for Echec {
    fn from(erreur: sqlx::Error) -> Self {
        Self::Technique(erreur.into())
    }
}

impl From<Echec> for ErreurApi {
    fn from(echec: Echec) -> Self {
        match echec {
            Echec::Introuvable(message) => Self::introuvable(message),
            Echec::Interdit(message) => Self::nouvelle(StatusCode::FORBIDDEN, "FORBIDDEN", message),
            Echec::Regle(code, message, details) => {
                Self::regle(code, message).avec_details(details)
            }
            Echec::Conflit(code, message, donnees) => {
                let erreur = Self::conflit(code, message);
                match donnees {
                    Some(donnees) => erreur.avec_donnees(donnees),
                    None => erreur,
                }
            }
            Echec::Saisie(details) => Self::validation(details),
            Echec::Technique(erreur) => erreur,
        }
    }
}
