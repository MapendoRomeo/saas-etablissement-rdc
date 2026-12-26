//! Modèle commun des rapports. L'écran, le PDF, le classeur Excel et le CSV sont
//! quatre rendus du même contenu : un chiffre exporté est toujours celui qui est
//! affiché.

use chrono::{Datelike, NaiveDate};
use kernel::Devise;
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{Map, Value, json};
use socle::Pagination;

use crate::contexte::Contexte;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    Texte,
    Entier,
    /// Pourcentage de 0 à 100.
    Pourcentage,
    Decimal,
    Montant,
    /// Francs congolais pour un dollar.
    Taux,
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
            Self::Taux => "rate",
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

impl Colonne {
    /// Titre d'une colonne exportée, avec l'unité que l'écran écrit dans la cellule.
    pub fn titre_exporte(&self) -> String {
        match self.nature {
            Nature::Pourcentage => format!("{} (%)", self.titre),
            Nature::Taux => format!("{} (CDF pour 1 USD)", self.titre),
            _ => self.titre.to_string(),
        }
    }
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
            Self::Decimal(nombre) if nature == Nature::Pourcentage => {
                json!(pourcentage_transmis(*nombre))
            }
            Self::Decimal(nombre) if nature == Nature::Taux => {
                json!(nombre.normalize().to_string())
            }
            Self::Decimal(nombre) => json!(fixer(*nombre, 2)),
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

/// Pourcentage tel que l'API le transmet : « 94.3459 ». L'écran arrondit à son
/// tour ; avec deux décimales ici, 94,3459 devenait 94,35 puis 94,4.
pub fn pourcentage_transmis(nombre: Decimal) -> String {
    fixer(nombre, 4)
}

/// Nombre fixe de décimales, arrondi au plus proche.
pub fn fixer(nombre: Decimal, decimales: u32) -> String {
    let arrondi = nombre.round_dp_with_strategy(decimales, RoundingStrategy::MidpointAwayFromZero);
    format!("{arrondi:.precision$}", precision = decimales as usize)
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
    /// Page lue à l'écran, pour une liste qui peut être longue ; absente, le
    /// tableau est entier.
    pub page: Option<Page>,
}

/// Ce qu'on lit d'une longue liste.
#[derive(Debug, Clone, Copy)]
pub enum Etendue {
    /// À l'écran, une page à la fois ; les totaux restent entiers.
    Page(Pagination),
    /// Au plus ce nombre de lignes : tout, pour un export.
    Jusqua(i64),
}

impl Etendue {
    /// `LIMIT` et `OFFSET`.
    pub fn bornes(self) -> (i64, i64) {
        match self {
            Self::Page(page) => (page.limite(), page.decalage()),
            Self::Jusqua(limite) => (limite, 0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Page {
    /// Paramètre d'adresse qui tourne cette page : un rapport peut avoir deux
    /// longues listes.
    pub parametre: &'static str,
    pub pagination: Pagination,
    pub total: i64,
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
            page: None,
        }
    }

    pub fn avec_totaux(mut self, totaux: Vec<Ligne>) -> Self {
        self.totaux = totaux;
        self
    }

    /// Un tableau sans ligne ne se montre pas, sauf une page demandée au-delà de
    /// la dernière : elle est vide, pas la liste.
    pub fn a_montrer(&self) -> bool {
        !self.lignes.is_empty() || self.page.as_ref().is_some_and(|page| page.total > 0)
    }

    /// Annonce la page lue ; sans effet pour un export, toujours entier.
    pub fn avec_page(mut self, parametre: &'static str, etendue: Etendue, total: i64) -> Self {
        if let Etendue::Page(pagination) = etendue {
            self.page = Some(Page {
                parametre,
                pagination,
                total,
            });
        }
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
            "page": self.page.as_ref().map(|page| json!({
                "parameter": page.parametre, "page": page.pagination.page.max(1),
                "page_size": page.pagination.limite(), "total": page.total,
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

/// Moyenne, pourcentage ou nombre d'heures, à une décimale : « 72,4 » (BR-NOT-10).
pub fn decimal_fr(nombre: Decimal) -> String {
    fixer(nombre, 1).replace('.', ",")
}

/// Taux de change avec toutes ses décimales : « 2 847,55 ».
pub fn taux_fr(taux: Decimal) -> String {
    let texte = taux.normalize().to_string();
    let (entier, decimales) = texte.split_once('.').unwrap_or((&texte, ""));
    let entier = entier.parse().map_or(entier.to_string(), milliers);
    if decimales.is_empty() {
        entier
    } else {
        format!("{entier},{decimales}")
    }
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
            json!("66.6667")
        );
        assert_eq!(pourcentage_transmis(Decimal::from(50)), "50.0000");
        assert_eq!(
            Cellule::Decimal(Decimal::from(8)).en_json(Nature::Decimal),
            json!("8.00")
        );
    }

    #[test]
    fn un_pourcentage_n_est_arrondi_qu_une_fois() {
        // 3 988 présences sur 4 227 appels : 94,3459 %, donc 94,3 et non 94,4.
        let presence = Cellule::part(3_988, 4_227);
        let transmis = presence.en_json(Nature::Pourcentage);
        assert_eq!(transmis, json!("94.3459"));
        let lu: Decimal = transmis
            .as_str()
            .and_then(|texte| texte.parse().ok())
            .expect("décimal");
        assert_eq!(decimal_fr(lu), "94,3", "à l'écran");
        let Cellule::Decimal(exact) = presence else {
            panic!("pourcentage attendu");
        };
        assert_eq!(decimal_fr(exact), "94,3", "dans le PDF");
    }

    #[test]
    fn un_taux_de_change_garde_toutes_ses_decimales() {
        let taux: Decimal = "2847.55000000".parse().expect("taux");
        assert_eq!(taux_fr(taux), "2\u{a0}847,55");
        assert_eq!(taux_fr(Decimal::from(2_800)), "2\u{a0}800");
        assert_eq!(
            Cellule::Decimal(taux).en_json(Nature::Taux),
            json!("2847.55")
        );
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
