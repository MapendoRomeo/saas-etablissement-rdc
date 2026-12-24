//! Contrôles de saisie du module. Toutes les erreurs d'un formulaire sont
//! renvoyées ensemble, chacune rattachée à son champ.

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Deserializer};
use socle::ErreurApi;
use uuid::Uuid;

const MOTIF_MIN: usize = 5;
const MOTIF_MAX: usize = 500;

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// « 1er septembre 2026 », pour les messages d'erreur.
pub fn date_longue(date: NaiveDate) -> String {
    let jour = match date.day() {
        1 => "1er".to_string(),
        autre => autre.to_string(),
    };
    format!("{jour} {} {}", MOIS[date.month0() as usize], date.year())
}

fn reduire(texte: &str) -> String {
    texte
        .replace(|c: char| c.is_control(), " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Default)]
pub struct Saisie(Vec<String>);

impl Saisie {
    pub fn refuser(&mut self, champ: &str, message: impl AsRef<str>) {
        self.0.push(format!("{champ} : {}", message.as_ref()));
    }

    /// Texte obligatoire ; `absent` dit quoi saisir.
    pub fn texte(&mut self, champ: &str, valeur: &str, max: usize, absent: &str) -> String {
        let texte = reduire(valeur);
        if texte.is_empty() {
            self.refuser(champ, absent);
        } else if texte.chars().count() > max {
            self.refuser(champ, format!("{max} caractères au maximum."));
        }
        texte
    }

    /// Texte facultatif : une saisie vide devient `None`.
    pub fn texte_facultatif(
        &mut self,
        champ: &str,
        valeur: Option<&str>,
        max: usize,
    ) -> Option<String> {
        let texte = reduire(valeur?);
        if texte.is_empty() {
            return None;
        }
        if texte.chars().count() > max {
            self.refuser(champ, format!("{max} caractères au maximum."));
        }
        Some(texte)
    }

    pub fn telephone(&mut self, champ: &str, valeur: Option<&str>) -> Option<String> {
        let texte = self.texte_facultatif(champ, valeur, 40)?;
        let chiffres = texte.bytes().filter(u8::is_ascii_digit).count();
        let permis = texte
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '.' | '(' | ')'));
        if !permis || !(8..=15).contains(&chiffres) {
            self.refuser(
                champ,
                "Indiquez un numéro de téléphone valide, par exemple +243 81 234 5678.",
            );
        }
        Some(texte)
    }

    pub fn email(&mut self, champ: &str, valeur: Option<&str>) -> Option<String> {
        let texte = self.texte_facultatif(champ, valeur, 254)?.to_lowercase();
        let valide = texte.split_once('@').is_some_and(|(nom, domaine)| {
            !nom.is_empty()
                && !domaine.contains('@')
                && domaine
                    .split_once('.')
                    .is_some_and(|(hote, reste)| !hote.is_empty() && !reste.is_empty())
                && !domaine.ends_with('.')
                && !texte.contains(' ')
        });
        if !valide {
            self.refuser(champ, "Indiquez une adresse e-mail valide.");
        }
        Some(texte)
    }

    pub fn date(&mut self, champ: &str, valeur: &str) -> Option<NaiveDate> {
        let date = NaiveDate::parse_from_str(valeur.trim(), "%Y-%m-%d")
            .ok()
            .filter(|date| (1990..=2100).contains(&date.year()));
        if date.is_none() {
            self.refuser(champ, "Indiquez une date valide (AAAA-MM-JJ).");
        }
        date
    }

    /// Début et fin d'un intervalle, la fin suivant le début.
    pub fn intervalle(
        &mut self,
        prefixe: &str,
        debut: &str,
        fin: &str,
    ) -> Option<(NaiveDate, NaiveDate)> {
        let debut = self.date(&format!("{prefixe}start_date"), debut);
        let champ_fin = format!("{prefixe}end_date");
        let fin = self.date(&champ_fin, fin);
        let (debut, fin) = (debut?, fin?);
        if fin <= debut {
            self.refuser(&champ_fin, "La date de fin doit suivre la date de début.");
            return None;
        }
        Some((debut, fin))
    }

    pub fn conclure(self) -> Result<(), ErreurApi> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ErreurApi::validation(self.0))
        }
    }
}

/// Motif d'une réouverture, conservé dans le journal d'audit.
pub fn motif(valeur: Option<&str>) -> Result<String, ErreurApi> {
    let texte = reduire(valeur.unwrap_or_default());
    if (MOTIF_MIN..=MOTIF_MAX).contains(&texte.chars().count()) {
        return Ok(texte);
    }
    Err(ErreurApi::validation(vec![format!(
        "reason : Indiquez le motif, entre {MOTIF_MIN} et {MOTIF_MAX} caractères."
    )]))
}

/// Identifiant d'URL : une valeur mal formée ne désigne rien, donc `404`.
pub fn identifiant(brut: &str, absent: &'static str) -> Result<Uuid, ErreurApi> {
    Uuid::parse_str(brut).map_err(|_| ErreurApi::introuvable(absent))
}

/// Distingue un champ absent (`None`, inchangé) d'un `null` explicite
/// (`Some(None)`, effacé).
pub fn present<'de, T, D>(source: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(source).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_erreurs_sont_rassemblees_par_champ() {
        let mut saisie = Saisie::default();
        assert_eq!(
            saisie.texte("name", "  Institut \n Lumière ", 200, "absent"),
            "Institut Lumière"
        );
        assert!(saisie.0.is_empty());
        saisie.texte("name", " \t ", 200, "Indiquez le nom de l'école.");
        saisie.telephone("phone", Some("12"));
        saisie.email("email", Some("ecole@lumiere"));
        assert_eq!(
            saisie.0,
            [
                "name : Indiquez le nom de l'école.",
                "phone : Indiquez un numéro de téléphone valide, par exemple +243 81 234 5678.",
                "email : Indiquez une adresse e-mail valide.",
            ]
        );
    }

    #[test]
    fn les_coordonnees_usuelles_sont_acceptees() {
        let mut saisie = Saisie::default();
        saisie.telephone("phone", Some("+243 81 234 56 78"));
        saisie.telephone("phone", Some("081-234.5678"));
        assert_eq!(
            saisie
                .email("email", Some(" Direction@Lumiere.Ecole.CD "))
                .as_deref(),
            Some("direction@lumiere.ecole.cd")
        );
        assert_eq!(saisie.telephone("phone", Some("  ")), None);
        assert!(saisie.0.is_empty());
    }

    #[test]
    fn la_fin_suit_le_debut_et_les_dates_sont_lisibles() {
        let mut saisie = Saisie::default();
        assert!(saisie.intervalle("", "2026-09-07", "2027-07-02").is_some());
        assert!(saisie.0.is_empty());
        assert!(
            saisie
                .intervalle("periods.0.", "2026-09-07", "2026-09-07")
                .is_none()
        );
        assert!(saisie.intervalle("", "07/09/2026", "2926-07-02").is_none());
        assert_eq!(
            saisie.0,
            [
                "periods.0.end_date : La date de fin doit suivre la date de début.",
                "start_date : Indiquez une date valide (AAAA-MM-JJ).",
                "end_date : Indiquez une date valide (AAAA-MM-JJ).",
            ]
        );
        let premier = NaiveDate::from_ymd_opt(2027, 2, 1).expect("date");
        assert_eq!(date_longue(premier), "1er février 2027");
    }

    #[test]
    fn un_motif_trop_court_est_refuse() {
        assert!(motif(None).is_err());
        assert!(motif(Some(" ok  ")).is_err());
        assert_eq!(
            motif(Some(" Erreur  de date ")).expect("motif"),
            "Erreur de date"
        );
    }
}
