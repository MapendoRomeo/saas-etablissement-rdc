//! Curseur opaque de `GET /sync/pull` : position atteinte dans chaque flux et
//! périmètre déjà livré. Il ne donne aucun droit — chaque appel recalcule le
//! périmètre — et ne sert qu'au compte qui l'a reçu.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use socle::ErreurApi;
use uuid::Uuid;

const FORMAT: u8 = 1;
pub const FLUX: usize = 7;

/// Dernière ligne livrée d'un flux. L'identifiant départage deux lignes
/// modifiées au même instant : aucune n'est perdue ni livrée deux fois.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position(i64, Uuid);

impl Position {
    pub const DEBUT: Self = Self(0, Uuid::nil());

    pub fn apres(instant: DateTime<Utc>, id: Uuid) -> Self {
        Self(instant.timestamp_micros(), id)
    }

    pub fn instant(self) -> DateTime<Utc> {
        DateTime::from_timestamp_micros(self.0).unwrap_or_default()
    }

    pub const fn id(self) -> Uuid {
        self.1
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Curseur {
    #[serde(rename = "f")]
    format: u8,
    #[serde(rename = "t")]
    pub tenant: Uuid,
    #[serde(rename = "u")]
    pub compte: Uuid,
    /// Empreintes des classes et des cours déjà livrés.
    #[serde(rename = "s")]
    pub portee: Vec<String>,
    #[serde(rename = "p")]
    pub positions: [Position; FLUX],
}

impl Curseur {
    pub fn nouveau(
        tenant: Uuid,
        compte: Uuid,
        portee: Vec<String>,
        positions: [Position; FLUX],
    ) -> Self {
        Self {
            format: FORMAT,
            tenant,
            compte,
            portee,
            positions,
        }
    }

    pub fn ecrire(&self) -> Result<String, ErreurApi> {
        let octets = serde_json::to_vec(self).map_err(|erreur| ErreurApi::interne(&erreur))?;
        Ok(URL_SAFE_NO_PAD.encode(octets))
    }

    pub fn lire(texte: &str) -> Result<Self, ErreurApi> {
        URL_SAFE_NO_PAD
            .decode(texte)
            .ok()
            .and_then(|octets| serde_json::from_slice::<Self>(&octets).ok())
            .filter(|curseur| curseur.format == FORMAT)
            .ok_or_else(|| {
                ErreurApi::regle(
                    "SYNC_CURSOR_INVALID",
                    "Ce curseur n'est pas reconnu. Reprenez la synchronisation depuis le début.",
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_curseur_se_relit_a_la_microseconde() {
        let instant = DateTime::from_timestamp_micros(1_790_000_000_123_456).expect("instant");
        let id = Uuid::from_u128(42);
        let mut positions = [Position::DEBUT; FLUX];
        positions[3] = Position::apres(instant, id);
        let curseur = Curseur::nouveau(
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            vec!["a*".into()],
            positions,
        );
        let relu = Curseur::lire(&curseur.ecrire().expect("écriture")).expect("lecture");
        assert_eq!(relu, curseur);
        assert_eq!(
            (relu.positions[3].instant(), relu.positions[3].id()),
            (instant, id)
        );
    }

    #[test]
    fn un_curseur_illisible_ou_d_un_autre_format_est_refuse() {
        let autre = URL_SAFE_NO_PAD.encode(r#"{"f":9,"t":"","u":"","s":[],"p":[]}"#);
        for texte in ["", "pas un curseur", "e30", autre.as_str()] {
            assert_eq!(
                Curseur::lire(texte).expect_err("curseur refusé").code(),
                "SYNC_CURSOR_INVALID"
            );
        }
    }
}
