//! Libellés français partagés par le calcul, la fiche et les messages.

use chrono::{Datelike, NaiveDate};
use kernel::Devise;
use rust_decimal::Decimal;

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

/// « 1 234,50 USD », « 125 000 CDF », avec des espaces insécables.
pub fn montant_lisible(montant: i64, devise: Devise) -> String {
    let unite = 10_u64.pow(devise.exposant());
    let absolu = montant.unsigned_abs();
    let entier = grouper(&(absolu / unite).to_string());
    let signe = if montant < 0 { "−" } else { "" };
    let decimales = devise.exposant() as usize;
    if decimales == 0 {
        format!("{signe}{entier}\u{a0}{devise}")
    } else {
        format!(
            "{signe}{entier},{:0decimales$}\u{a0}{devise}",
            absolu % unite
        )
    }
}

/// « 1 234 567 ».
fn grouper(chiffres: &str) -> String {
    let mut entier = String::new();
    for (rang, chiffre) in chiffres.chars().enumerate() {
        if rang > 0 && (chiffres.len() - rang).is_multiple_of(3) {
            entier.push('\u{a0}');
        }
        entier.push(chiffre);
    }
    entier
}

/// Taux de change tel que l'API l'écrit : « 2 850,5 ».
pub fn taux_lisible(taux: &str) -> String {
    match taux.split_once('.') {
        Some((entier, decimales)) => format!("{},{decimales}", grouper(entier)),
        None => grouper(taux),
    }
}

/// « 26 », « 0,5 ».
pub fn decimal_lisible(valeur: Decimal) -> String {
    valeur.normalize().to_string().replace('.', ",")
}

/// « Décembre 2026 ».
pub fn libelle_mois(jour: NaiveDate) -> String {
    let mois = MOIS[jour.month0() as usize];
    let initiale = mois.chars().next().into_iter().flat_map(char::to_uppercase);
    initiale.chain(mois.chars().skip(1)).collect::<String>() + &format!(" {}", jour.year())
}

pub fn date_lisible(jour: NaiveDate) -> String {
    jour.format("%d/%m/%Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_taux_garde_toutes_ses_decimales() {
        assert_eq!(taux_lisible("2850"), "2\u{a0}850");
        assert_eq!(taux_lisible("12850.755"), "12\u{a0}850,755");
        assert_eq!(taux_lisible("0.00035"), "0,00035");
    }

    #[test]
    fn les_montants_suivent_l_usage_francais_et_les_decimales_de_la_devise() {
        assert_eq!(
            montant_lisible(123_450, Devise::Usd),
            "1\u{a0}234,50\u{a0}USD"
        );
        assert_eq!(
            montant_lisible(1_250_000, Devise::Cdf),
            "1\u{a0}250\u{a0}000\u{a0}CDF"
        );
        assert_eq!(montant_lisible(5, Devise::Usd), "0,05\u{a0}USD");
        assert_eq!(montant_lisible(-4_200, Devise::Usd), "−42,00\u{a0}USD");
        assert_eq!(montant_lisible(0, Devise::Cdf), "0\u{a0}CDF");
        assert_eq!(decimal_lisible(Decimal::new(2600, 2)), "26");
        assert_eq!(decimal_lisible(Decimal::new(50, 2)), "0,5");
    }

    #[test]
    fn le_mois_se_lit_en_toutes_lettres() {
        let jour = NaiveDate::from_ymd_opt(2026, 8, 1).expect("date");
        assert_eq!(libelle_mois(jour), "Août 2026");
        assert_eq!(date_lisible(jour), "01/08/2026");
    }
}
