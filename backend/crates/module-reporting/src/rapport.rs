//! Modèle commun des rapports. L'écran, le CSV et le PDF sont trois rendus du
//! même contenu : un chiffre exporté est toujours celui qui est affiché.

use chrono::{Datelike, NaiveDate};
use kernel::Devise;
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    Texte,
    Entier,
    /// Pourcentage de 0 à 100.
    Pourcentage,
    Decimal,
    Montant,
    Date,
    /// Premier jour du mois représenté.
    Mois,
}

impl Nature {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Texte => "text",
            Self::Entier => "integer",
            Self::Pourcentage => "percent",
            Self::Decimal => "decimal",
            Self::Montant => "money",
            Self::Date => "date",
            Self::Mois => "month",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Colonne {
    pub cle: &'static str,
    pub titre: &'static str,
    pub nature: Nature,
}

pub const fn colonne(cle: &'static str, titre: &'static str, nature: Nature) -> Colonne {
    Colonne { cle, titre, nature }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cellule {
    Vide,
    Texte(String),
    Entier(i64),
    Decimal(Decimal),
    Montant(i64, Devise),
    Jour(NaiveDate),
}

impl Cellule {
    pub fn texte(valeur: impl Into<String>) -> Self {
        Self::Texte(valeur.into())
    }

    /// Montant lu en base ; une devise inconnue ne donne jamais un nombre nu.
    pub fn montant(mineur: i64, devise: &str) -> Self {
        devise
            .parse()
            .map_or(Self::Vide, |devise| Self::Montant(mineur, devise))
    }

    /// Part de `partie` dans `total`, en pour cent ; vide si le total est nul.
    pub fn part(partie: i64, total: i64) -> Self {
        pourcentage(partie, total).map_or(Self::Vide, Self::Decimal)
    }

    fn en_json(&self, nature: Nature) -> Value {
        match self {
            Self::Vide => Value::Null,
            Self::Texte(texte) => json!(texte),
            Self::Entier(nombre) => json!(nombre),
            Self::Decimal(nombre) => json!(deux_decimales(*nombre)),
            Self::Montant(mineur, devise) => {
                json!({ "amount_minor": mineur, "currency": devise })
            }
            Self::Jour(jour) if nature == Nature::Mois => json!(jour.format("%Y-%m").to_string()),
            Self::Jour(jour) => json!(jour),
        }
    }
}

impl From<Option<String>> for Cellule {
    fn from(valeur: Option<String>) -> Self {
        valeur.map_or(Self::Vide, Self::Texte)
    }
}

impl From<Option<Decimal>> for Cellule {
    fn from(valeur: Option<Decimal>) -> Self {
        valeur.map_or(Self::Vide, Self::Decimal)
    }
}

impl From<Option<NaiveDate>> for Cellule {
    fn from(valeur: Option<NaiveDate>) -> Self {
        valeur.map_or(Self::Vide, Self::Jour)
    }
}

pub fn pourcentage(partie: i64, total: i64) -> Option<Decimal> {
    (total > 0).then(|| Decimal::from(partie) * Decimal::ONE_HUNDRED / Decimal::from(total))
}

/// Deux décimales, arrondi au plus proche : « 95.50 ».
pub fn deux_decimales(nombre: Decimal) -> String {
    let arrondi = nombre.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    format!("{arrondi:.2}")
}

#[derive(Debug, Clone)]
pub struct Ligne {
    pub cellules: Vec<Cellule>,
    /// Écran qui détaille cette ligne.
    pub lien: Option<String>,
}

impl Ligne {
    pub fn nouvelle(cellules: Vec<Cellule>) -> Self {
        Self {
            cellules,
            lien: None,
        }
    }

    pub fn avec_lien(mut self, lien: String) -> Self {
        self.lien = Some(lien);
        self
    }
}

/// Colonnes qui méritent un graphique : une lecture que le tableau seul rend
/// difficile (évolution, distribution).
#[derive(Debug, Clone, Copy)]
pub struct Graphique {
    pub abscisse: &'static str,
    pub valeur: &'static str,
}

#[derive(Debug, Clone)]
pub struct Tableau {
    pub code: &'static str,
    pub titre: String,
    pub colonnes: Vec<Colonne>,
    pub lignes: Vec<Ligne>,
    /// Totaux, séparés des données : un par devise si nécessaire.
    pub totaux: Vec<Ligne>,
    pub graphique: Option<Graphique>,
}

impl Tableau {
    pub fn nouveau(
        code: &'static str,
        titre: impl Into<String>,
        colonnes: Vec<Colonne>,
        lignes: Vec<Ligne>,
    ) -> Self {
        Self {
            code,
            titre: titre.into(),
            colonnes,
            lignes,
            totaux: Vec::new(),
            graphique: None,
        }
    }

    pub fn avec_totaux(mut self, totaux: Vec<Ligne>) -> Self {
        self.totaux = totaux;
        self
    }

    pub fn avec_graphique(mut self, abscisse: &'static str, valeur: &'static str) -> Self {
        self.graphique = Some(Graphique { abscisse, valeur });
        self
    }

    fn ligne_en_json(&self, ligne: &Ligne) -> Value {
        let mut valeurs = Map::new();
        for (colonne, cellule) in self.colonnes.iter().zip(&ligne.cellules) {
            valeurs.insert(colonne.cle.to_string(), cellule.en_json(colonne.nature));
        }
        json!({ "values": valeurs, "href": ligne.lien })
    }

    fn en_json(&self) -> Value {
        json!({
            "code": self.code,
            "title": self.titre,
            "columns": self.colonnes.iter().map(|colonne| json!({
                "key": colonne.cle, "label": colonne.titre, "type": colonne.nature.code(),
            })).collect::<Vec<_>>(),
            "rows": self.lignes.iter()
                .map(|ligne| self.ligne_en_json(ligne)).collect::<Vec<_>>(),
            "totals": self.totaux.iter()
                .map(|ligne| self.ligne_en_json(ligne)).collect::<Vec<_>>(),
            "chart": self.graphique.map(|graphique| json!({
                "x": graphique.abscisse, "y": graphique.valeur,
            })),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Rapport {
    pub code: &'static str,
    pub titre: &'static str,
    /// Filtres appliqués, en clair : « Classe : 1re A », « Du … au … ».
    pub filtres: Vec<String>,
    pub tableaux: Vec<Tableau>,
    /// Listes nominatives et journaux, `(code, titre)` : trop longs pour
    /// l'écran, calculés seulement à l'export.
    pub listes: Vec<(&'static str, &'static str)>,
    /// Sens exact de chaque indicateur : `(terme, définition)`.
    pub definitions: Vec<(&'static str, String)>,
    /// Ce que le rapport ne montre pas, et pourquoi.
    pub avis: Vec<String>,
}

impl Rapport {
    pub fn en_json(&self, contexte: &Contexte) -> Value {
        json!({
            "report": self.code,
            "title": self.titre,
            "school": contexte.etablissement,
            "year": contexte.annee_en_json(),
            "generated_at": contexte.genere_le,
            "filters": self.filtres,
            "tables": self.tableaux.iter().map(Tableau::en_json).collect::<Vec<_>>(),
            "lists": self.listes.iter().map(|(code, titre)| json!({
                "code": code, "title": titre,
            })).collect::<Vec<_>>(),
            "definitions": self.definitions.iter().map(|(terme, texte)| json!({
                "term": terme, "text": texte,
            })).collect::<Vec<_>>(),
            "notices": self.avis,
        })
    }
}

const MOIS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

/// « sept. 2026 ».
pub fn mois_fr(jour: NaiveDate) -> String {
    format!("{} {}", MOIS[jour.month0() as usize], jour.year())
}

/// Montant lisible : « 1 250,50 USD », « 1 710 000 CDF ».
pub fn montant_fr(mineur: i64, devise: Devise) -> String {
    let signe = if mineur < 0 { "−" } else { "" };
    let base = 10_u64.pow(devise.exposant());
    let valeur = mineur.unsigned_abs();
    let decimales = match devise.exposant() {
        0 => String::new(),
        largeur => format!(",{:0largeur$}", valeur % base, largeur = largeur as usize),
    };
    format!("{signe}{}{decimales} {devise}", milliers(valeur / base))
}

/// Séparateur de milliers : espace insécable.
pub fn milliers(nombre: u64) -> String {
    let chiffres = nombre.to_string();
    let mut sortie = String::with_capacity(chiffres.len() + chiffres.len() / 3);
    for (rang, chiffre) in chiffres.chars().enumerate() {
        if rang > 0 && (chiffres.len() - rang).is_multiple_of(3) {
            sortie.push('\u{00A0}');
        }
        sortie.push(chiffre);
    }
    sortie
}

/// Décimal à la française, une décimale : « 72,4 ».
pub fn decimal_fr(nombre: Decimal) -> String {
    let arrondi = nombre.round_dp_with_strategy(1, RoundingStrategy::MidpointAwayFromZero);
    format!("{arrondi:.1}").replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_montant_garde_sa_devise_et_son_exposant() {
        assert_eq!(montant_fr(125_050, Devise::Usd), "1\u{a0}250,50 USD");
        assert_eq!(
            montant_fr(1_710_000, Devise::Cdf),
            "1\u{a0}710\u{a0}000 CDF"
        );
        assert_eq!(montant_fr(-5, Devise::Usd), "−0,05 USD");
        assert_eq!(Cellule::montant(10, "EUR"), Cellule::Vide);
    }

    #[test]
    fn une_part_d_un_total_nul_est_absente_et_non_nulle() {
        assert_eq!(Cellule::part(0, 0), Cellule::Vide);
        assert_eq!(
            Cellule::part(2, 3).en_json(Nature::Pourcentage),
            json!("66.67")
        );
        assert_eq!(deux_decimales(Decimal::from(50)), "50.00");
    }

    #[test]
    fn les_dates_et_les_mois_ont_leur_forme_propre() {
        let jour = NaiveDate::from_ymd_opt(2026, 9, 1).expect("date");
        assert_eq!(Cellule::Jour(jour).en_json(Nature::Mois), json!("2026-09"));
        assert_eq!(
            Cellule::Jour(jour).en_json(Nature::Date),
            json!("2026-09-01")
        );
        assert_eq!(mois_fr(jour), "sept. 2026");
    }
}
