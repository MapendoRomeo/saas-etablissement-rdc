//! Devises et conversion bi-devise USD / CDF (modèle de domaine § 9).
//!
//! Un montant est toujours un entier en unité mineure : centimes pour l'USD
//! (exposant 2), francs entiers pour le CDF (exposant 0). La conversion passe
//! par un décimal exact et arrondit une seule fois, au plus proche.

use std::fmt;
use std::str::FromStr;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Devise {
    Usd,
    Cdf,
}

impl Devise {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Usd => "USD",
            Self::Cdf => "CDF",
        }
    }

    /// Nombre de décimales de l'unité mineure.
    pub const fn exposant(self) -> u32 {
        match self {
            Self::Usd => 2,
            Self::Cdf => 0,
        }
    }
}

impl fmt::Display for Devise {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviseInconnue(pub String);

impl fmt::Display for DeviseInconnue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "devise non prise en charge : {}", self.0)
    }
}

impl std::error::Error for DeviseInconnue {}

impl FromStr for Devise {
    type Err = DeviseInconnue;

    fn from_str(texte: &str) -> Result<Self, Self::Err> {
        match texte {
            "USD" => Ok(Self::Usd),
            "CDF" => Ok(Self::Cdf),
            autre => Err(DeviseInconnue(autre.to_string())),
        }
    }
}

/// Taux de change : 1 unité de `de` vaut `valeur` unités de `vers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taux {
    pub de: Devise,
    pub vers: Devise,
    pub valeur: Decimal,
}

impl Taux {
    /// Convertit un montant mineur exprimé dans l'une des deux devises du taux
    /// vers l'autre. `None` si la devise est étrangère au taux, si le taux
    /// n'est pas strictement positif ou si le résultat déborde.
    pub fn convertir(&self, montant_mineur: i64, devise: Devise) -> Option<i64> {
        if self.valeur <= Decimal::ZERO || self.de == self.vers {
            return None;
        }
        let montant = Decimal::new(montant_mineur, devise.exposant());
        let (resultat, cible) = if devise == self.de {
            (montant.checked_mul(self.valeur)?, self.vers)
        } else if devise == self.vers {
            (montant.checked_div(self.valeur)?, self.de)
        } else {
            return None;
        };
        resultat
            .checked_mul(Decimal::from(10_i64.pow(cible.exposant())))?
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taux(valeur: &str) -> Taux {
        Taux {
            de: Devise::Usd,
            vers: Devise::Cdf,
            valeur: valeur.parse().expect("décimal"),
        }
    }

    #[test]
    fn la_conversion_respecte_les_exposants_des_deux_devises() {
        let t = taux("2500");
        assert_eq!(t.convertir(10_000, Devise::Usd), Some(250_000));
        assert_eq!(t.convertir(250_000, Devise::Cdf), Some(10_000));
    }

    #[test]
    fn l_arrondi_est_unique_et_au_plus_proche() {
        let t = taux("2847.55");
        // 12,34 USD × 2847,55 = 35 138,767 → 35 139 francs.
        assert_eq!(t.convertir(1_234, Devise::Usd), Some(35_139));
        // 1 000 / 2847,55 = 0,35118… → 35 centimes.
        assert_eq!(t.convertir(1_000, Devise::Cdf), Some(35));
        assert_eq!(taux("0.5").convertir(100, Devise::Usd), Some(1));
    }

    #[test]
    fn un_taux_nul_ou_un_debordement_ne_donne_aucun_montant() {
        assert_eq!(taux("0").convertir(100, Devise::Usd), None);
        assert_eq!(taux("99999999").convertir(i64::MAX, Devise::Usd), None);
    }

    #[test]
    fn les_codes_iso_sont_stables() {
        assert_eq!("CDF".parse(), Ok(Devise::Cdf));
        assert!("EUR".parse::<Devise>().is_err());
        assert_eq!(
            serde_json::to_string(&Devise::Usd).expect("JSON"),
            "\"USD\""
        );
    }
}
