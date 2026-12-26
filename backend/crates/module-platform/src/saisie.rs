//! Contrôles de saisie communs : chaque anomalie s'ajoute à la liste, pour
//! répondre avec toutes les erreurs à la fois.

use kernel::Devise;
use socle::ErreurApi;

#[derive(Default)]
pub struct Anomalies(Vec<String>);

impl Anomalies {
    pub fn ajouter(&mut self, champ: &str, message: &str) {
        self.0.push(format!("{champ} : {message}"));
    }

    pub fn exiger(&mut self, condition: bool, champ: &str, message: &str) {
        if !condition {
            self.ajouter(champ, message);
        }
    }

    /// Texte obligatoire, sans espaces autour, de `min` à `max` caractères.
    pub fn texte(&mut self, champ: &str, valeur: &str, min: usize, max: usize) -> String {
        let valeur = valeur.trim();
        if !(min..=max).contains(&valeur.chars().count()) {
            self.ajouter(champ, &format!("entre {min} et {max} caractères attendus."));
        }
        valeur.to_string()
    }

    /// Texte facultatif ; une valeur vide équivaut à une absence.
    pub fn texte_facultatif(
        &mut self,
        champ: &str,
        valeur: Option<&str>,
        max: usize,
    ) -> Option<String> {
        let valeur = valeur.map(str::trim).filter(|valeur| !valeur.is_empty())?;
        if valeur.chars().count() > max {
            self.ajouter(champ, &format!("{max} caractères au plus."));
        }
        Some(valeur.to_string())
    }

    /// `champ`, ou `-champ` pour décroître, parmi `admis` ; absent, l'ordre par défaut.
    pub fn tri<'a>(&mut self, valeur: Option<&'a str>, admis: &[&str]) -> Option<&'a str> {
        let valeur = valeur.map(str::trim).filter(|valeur| !valeur.is_empty())?;
        let champ = valeur.strip_prefix('-').unwrap_or(valeur);
        self.exiger(
            admis.contains(&champ),
            "sort",
            &format!("tri inconnu ; choisissez parmi {}.", admis.join(", ")),
        );
        Some(valeur)
    }

    pub fn devise(&mut self, champ: &str, valeur: &str) {
        if valeur.parse::<Devise>().is_err() {
            self.ajouter(champ, "la devise doit être USD ou CDF.");
        }
    }

    pub fn verifier(self) -> Result<(), ErreurApi> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(self.0))
        }
    }
}
