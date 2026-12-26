//! Taux de change dans les rapports (FR-FIN-013, BR-FIN-10) : celui de chaque
//! opération, le taux moyen d'un ensemble, et l'écart avec le taux en vigueur.
//!
//! Rien n'est recalculé : l'équivalent d'une opération reste celui de son jour.
//! L'écart dit seulement ce que les mêmes sommes vaudraient à la fin de
//! l'intervalle.

use chrono::NaiveDate;
use kernel::{Devise, Taux};
use rust_decimal::{Decimal, RoundingStrategy};
use socle::{ErreurApi, Operation};

use crate::contexte::{Contexte, date_fr};
use crate::rapport::{Cellule, Ligne, Nature, Tableau, colonne, montant_fr, taux_fr};

/// Taux d'une ligne d'`exchange_rates` d'alias `$alias`, en francs pour un
/// dollar quel que soit le sens de la saisie ; nul sans conversion.
macro_rules! taux_en_francs {
    ($alias:literal) => {
        concat!(
            "CASE ",
            $alias,
            ".from_currency WHEN 'USD' THEN ",
            $alias,
            ".rate ELSE round(1 / ",
            $alias,
            ".rate, 4) END"
        )
    };
}
pub(crate) use taux_en_francs;

/// Les deux côtés d'opérations converties, en francs et en centimes de dollar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Conversion {
    francs: i64,
    centimes: i64,
}

impl Conversion {
    /// Une opération faite dans la devise de référence n'a rien converti.
    pub fn nouvelle(montant: i64, devise: &str, equivalent: i64, base: &str) -> Self {
        let (francs, centimes) = match (devise, base) {
            ("CDF", "USD") => (montant, equivalent),
            ("USD", "CDF") => (equivalent, montant),
            _ => (0, 0),
        };
        Self { francs, centimes }
    }

    pub fn cumuler(&mut self, autre: Self) {
        self.francs += autre.francs;
        self.centimes += autre.centimes;
    }

    /// Moyenne pondérée par les montants (modèle de domaine § 9.1, règle 7), en
    /// francs pour un dollar, au centième.
    pub fn taux_moyen(self) -> Option<Decimal> {
        Decimal::from(self.francs)
            .checked_mul(Decimal::ONE_HUNDRED)?
            .checked_div(Decimal::from(self.centimes))
            .filter(|taux| *taux > Decimal::ZERO)
            .map(|taux| taux.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero))
    }
}

/// Opérations d'une même nature faites dans l'autre devise que celle de
/// référence : somme, équivalent figé, taux extrêmes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Converti {
    pub montant: i64,
    pub equivalent: i64,
    pub bas: Option<Decimal>,
    pub haut: Option<Decimal>,
}

impl Converti {
    pub fn cumuler(&mut self, autre: Self) {
        self.montant += autre.montant;
        self.equivalent += autre.equivalent;
        self.bas = [self.bas, autre.bas].into_iter().flatten().min();
        self.haut = [self.haut, autre.haut].into_iter().flatten().max();
    }
}

/// Dernier taux validé à la fin de l'intervalle, et le jour où il a pris effet.
pub struct Reference {
    taux: Decimal,
    jour: NaiveDate,
}

impl Reference {
    pub async fn charger(
        op: &mut Operation<'_>,
        contexte: &Contexte,
        au: NaiveDate,
    ) -> Result<Option<Self>, ErreurApi> {
        let reference: Option<(Decimal, NaiveDate)> = sqlx::query_as(concat!(
            "SELECT ",
            taux_en_francs!("x"),
            ", (x.effective_at AT TIME ZONE $3)::date
             FROM exchange_rates x
             WHERE x.tenant_id = $1 AND x.status IN ('validated', 'locked')
               AND x.effective_at <= now()
               AND x.effective_at < (($2::date + 1)::timestamp AT TIME ZONE $3)
             ORDER BY x.effective_at DESC, x.id DESC LIMIT 1"
        ))
        .bind(op.acteur.tenant_id())
        .bind(au)
        .bind(&contexte.fuseau)
        .fetch_optional(&mut **op)
        .await?;
        Ok(reference.map(|(taux, jour)| Self { taux, jour }))
    }

    /// Valeur dans la devise de référence, au taux de la fin de l'intervalle.
    fn valeur(&self, montant: i64, devise: Devise) -> Option<i64> {
        Taux {
            de: Devise::Usd,
            vers: Devise::Cdf,
            valeur: self.taux,
        }
        .convertir(montant, devise)
    }
}

/// Encaissé, remboursé et dépensé dans l'autre devise que `base`, aux taux du
/// jour puis au taux en vigueur. Un remboursement ou une dépense est une sortie :
/// il porte le signe moins, et la dernière ligne est la somme des autres.
/// Rend aussi la phrase qui explique l'écart.
pub fn ecarts(
    natures: [(&'static str, Converti); 3],
    base: Devise,
    reference: Option<&Reference>,
) -> Option<(Tableau, Option<String>)> {
    let etrangere = match base {
        Devise::Usd => Devise::Cdf,
        Devise::Cdf => Devise::Usd,
    };
    let monnaie = match etrangere {
        Devise::Usd => "dollars",
        Devise::Cdf => "francs",
    };
    let montant = |mineur| Cellule::Montant(mineur, base);
    let ligne = |nom: Cellule, converti: Converti, valeur: Option<i64>| {
        let conversion = Conversion::nouvelle(
            converti.montant,
            etrangere.code(),
            converti.equivalent,
            base.code(),
        );
        Ligne::nouvelle(vec![
            nom,
            Cellule::Montant(converti.montant, etrangere),
            conversion.taux_moyen().into(),
            converti.bas.into(),
            converti.haut.into(),
            montant(converti.equivalent),
            valeur.map_or(Cellule::Vide, montant),
            valeur.map_or(Cellule::Vide, |valeur| {
                montant(valeur - converti.equivalent)
            }),
        ])
    };
    let mut solde = Converti::default();
    // Somme des valeurs arrondies : le total est exactement celui des lignes.
    let mut valeur = reference.map(|_| 0_i64);
    let mut lignes = Vec::new();
    for (nom, converti) in natures {
        if converti.montant != 0 {
            let ici = reference.and_then(|r| r.valeur(converti.montant, etrangere));
            solde.cumuler(converti);
            valeur = valeur.zip(ici).map(|(somme, ici)| somme + ici);
            lignes.push(ligne(Cellule::texte(nom), converti, ici));
        }
    }
    if lignes.is_empty() {
        return None;
    }
    let nom = Cellule::Texte(format!("Solde en {monnaie}"));
    let mut total = ligne(nom, solde, valeur);
    // Une différence n'a ni taux moyen ni taux extrêmes qui aient un sens.
    for taux in &mut total.cellules[2..5] {
        *taux = Cellule::Vide;
    }
    let phrase = reference.zip(valeur).map(|(reference, valeur)| {
        let ecart = valeur - solde.equivalent;
        let comparaison = match ecart {
            0 => "autant qu'aux taux du jour de chaque opération".to_string(),
            _ => format!(
                "soit {} de {} qu'aux taux du jour de chaque opération",
                montant_fr(ecart.abs(), base),
                if ecart < 0 { "moins" } else { "plus" }
            ),
        };
        format!(
            "Écart de change : au taux du {} (1 USD = {} CDF), le solde en {monnaie} vaut {}, \
             {comparaison}.",
            date_fr(reference.jour),
            taux_fr(reference.taux),
            montant_fr(valeur, base),
        )
    });
    let tableau = Tableau::nouveau(
        "exchange",
        "Taux moyen et écart de change",
        vec![
            colonne("flow", "Opérations converties", Nature::Texte),
            colonne("amount", "Montant", Nature::Montant),
            colonne("average_rate", "Taux moyen", Nature::Taux),
            colonne("lowest_rate", "Taux le plus bas", Nature::Taux),
            colonne("highest_rate", "Taux le plus haut", Nature::Taux),
            colonne("equivalent", "Aux taux du jour", Nature::Montant),
            colonne("current_value", "Au taux en vigueur", Nature::Montant),
            colonne("difference", "Écart de change", Nature::Montant),
        ],
        lignes,
    )
    .avec_totaux(vec![total]);
    Some((tableau, phrase))
}

pub fn definitions() -> [(&'static str, String); 2] {
    [
        (
            "Taux moyen",
            "Francs congolais pour un dollar, pondérés par les montants : somme des francs ÷ \
             somme des dollars des opérations converties de la ligne."
                .into(),
        ),
        (
            "Écart de change",
            "Ce que ces mêmes sommes valent au dernier taux validé à la fin de l'intervalle, \
             moins ce qu'elles valaient au taux de leur jour. Il renseigne : aucune écriture ne \
             change."
                .into(),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(texte: &str) -> Decimal {
        texte.parse().expect("décimal")
    }

    #[test]
    fn le_taux_moyen_pese_chaque_operation_selon_son_montant() {
        // 280 000 CDF à 2 800 (100 USD) puis 29 000 CDF à 2 900 (10 USD).
        let mut conversion = Conversion::nouvelle(280_000, "CDF", 10_000, "USD");
        conversion.cumuler(Conversion::nouvelle(29_000, "CDF", 1_000, "USD"));
        assert_eq!(conversion.taux_moyen(), Some(decimal("2809.09")));
        // Une école qui compte en francs reçoit des dollars : même sens de lecture.
        let inverse = Conversion::nouvelle(10_000, "USD", 280_000, "CDF");
        assert_eq!(inverse.taux_moyen(), Some(decimal("2800")));
        assert_eq!(
            Conversion::nouvelle(5_000, "USD", 5_000, "USD").taux_moyen(),
            None
        );
    }

    #[test]
    fn l_ecart_se_lit_ligne_par_ligne_et_s_explique_en_une_phrase() {
        let taux = |valeur: &str| Some(decimal(valeur));
        let reference = Reference {
            taux: decimal("2900"),
            jour: NaiveDate::from_ymd_opt(2026, 12, 20).expect("date"),
        };
        let encaisse = Converti {
            montant: 56_000,
            equivalent: 2_000,
            bas: taux("2800"),
            haut: taux("2800"),
        };
        let depense = Converti {
            montant: -14_000,
            equivalent: -500,
            bas: taux("2800"),
            haut: taux("2800"),
        };
        let natures = [
            ("Encaissé", encaisse),
            ("Remboursé", Converti::default()),
            ("Dépensé", depense),
        ];
        let (tableau, phrase) = ecarts(natures, Devise::Usd, Some(&reference)).expect("écarts");
        assert_eq!(tableau.lignes.len(), 2, "une nature sans opération se tait");
        // 56 000 ÷ 2 900 = 19,31 USD au lieu de 20.
        assert_eq!(
            tableau.lignes[0].cellules[5..],
            [2_000, 1_931, -69].map(|m| Cellule::Montant(m, Devise::Usd))
        );
        assert_eq!(
            tableau.totaux[0].cellules,
            [
                Cellule::texte("Solde en francs"),
                Cellule::Montant(42_000, Devise::Cdf),
                Cellule::Vide,
                Cellule::Vide,
                Cellule::Vide,
                Cellule::Montant(1_500, Devise::Usd),
                Cellule::Montant(1_448, Devise::Usd),
                Cellule::Montant(-52, Devise::Usd),
            ]
        );
        assert_eq!(
            phrase.expect("phrase"),
            "Écart de change : au taux du 20/12/2026 (1 USD = 2\u{a0}900 CDF), le solde en \
             francs vaut 14,48 USD, soit 0,52 USD de moins qu'aux taux du jour de chaque \
             opération."
        );
        // Sans taux validé, les équivalents figés restent, et rien n'est inventé.
        let (tableau, phrase) = ecarts(natures, Devise::Usd, None).expect("écarts");
        assert_eq!(
            tableau.lignes[0].cellules[6..],
            [Cellule::Vide, Cellule::Vide]
        );
        assert_eq!(phrase, None);
        assert!(ecarts([("Encaissé", Converti::default()); 3], Devise::Usd, None).is_none());
    }
}
