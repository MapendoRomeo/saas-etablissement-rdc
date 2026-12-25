//! Rendu CSV d'un tableau, lisible directement par Excel en français : UTF-8
//! avec BOM, points-virgules, virgule décimale, dates JJ/MM/AAAA.

use kernel::Devise;
use rust_decimal::{Decimal, RoundingStrategy};

use crate::contexte::date_fr;
use crate::rapport::{Cellule, Colonne, Nature, Tableau};

const SEPARATEUR: char = ';';

/// Où la devise d'une colonne de montants est écrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlaceDevise {
    /// Une seule devise : dans le titre, « Encaissé (USD) ».
    Titre(Option<Devise>),
    /// Devise propre à chaque ligne : dans une colonne placée avant.
    Colonne,
    /// Déjà donnée par la colonne « Devise » d'un montant précédent.
    Partagee,
}

pub fn rendre(tableau: &Tableau) -> String {
    let places = placer_devises(tableau);
    let mut sortie = String::from('\u{FEFF}');
    let mut entete = Vec::new();
    for (colonne, place) in tableau.colonnes.iter().zip(&places) {
        match (colonne.nature, place) {
            (Nature::Montant, Some(PlaceDevise::Titre(Some(devise)))) => {
                entete.push(format!("{} ({devise})", colonne.titre));
            }
            (Nature::Montant, Some(PlaceDevise::Colonne)) => {
                entete.push("Devise".to_string());
                entete.push(colonne.titre.to_string());
            }
            (Nature::Pourcentage, _) => entete.push(format!("{} (%)", colonne.titre)),
            _ => entete.push(colonne.titre.to_string()),
        }
    }
    pousser_ligne(&mut sortie, entete.iter().map(|titre| echapper(titre)));
    for ligne in &tableau.lignes {
        let mut champs = Vec::with_capacity(entete.len());
        for ((colonne, cellule), place) in tableau.colonnes.iter().zip(&ligne.cellules).zip(&places)
        {
            if *place == Some(PlaceDevise::Colonne) {
                champs.push(match cellule {
                    Cellule::Montant(_, devise) => devise.code().to_string(),
                    _ => String::new(),
                });
            }
            champs.push(champ(colonne, cellule));
        }
        pousser_ligne(&mut sortie, champs.into_iter());
    }
    sortie
}

fn pousser_ligne(sortie: &mut String, champs: impl Iterator<Item = String>) {
    for (rang, champ) in champs.enumerate() {
        if rang > 0 {
            sortie.push(SEPARATEUR);
        }
        sortie.push_str(&champ);
    }
    sortie.push_str("\r\n");
}

fn devise_de(cellule: Option<&Cellule>) -> Option<Devise> {
    match cellule {
        Some(Cellule::Montant(_, devise)) => Some(*devise),
        _ => None,
    }
}

fn placer_devises(tableau: &Tableau) -> Vec<Option<PlaceDevise>> {
    let mut precedente: Option<usize> = None;
    tableau
        .colonnes
        .iter()
        .enumerate()
        .map(|(rang, colonne)| {
            if colonne.nature != Nature::Montant {
                return None;
            }
            let mut devises = tableau
                .lignes
                .iter()
                .filter_map(|ligne| devise_de(ligne.cellules.get(rang)));
            let premiere = devises.next();
            if devises.all(|devise| Some(devise) == premiere) {
                return Some(PlaceDevise::Titre(premiere));
            }
            // Une cellule vide n'a pas de devise à contredire.
            let partagee = precedente.is_some_and(|reference| {
                tableau.lignes.iter().all(|ligne| {
                    let ici = devise_de(ligne.cellules.get(rang));
                    ici.is_none() || ici == devise_de(ligne.cellules.get(reference))
                })
            });
            if partagee {
                Some(PlaceDevise::Partagee)
            } else {
                precedente = Some(rang);
                Some(PlaceDevise::Colonne)
            }
        })
        .collect()
}

fn champ(colonne: &Colonne, cellule: &Cellule) -> String {
    match cellule {
        Cellule::Vide => String::new(),
        Cellule::Texte(texte) => echapper(texte),
        // Un nombre produit ici ne peut pas être une formule : il reste un
        // nombre, même négatif.
        Cellule::Entier(nombre) => nombre.to_string(),
        Cellule::Decimal(nombre) => decimal(*nombre, 2),
        Cellule::Montant(mineur, devise) => {
            decimal(Decimal::new(*mineur, devise.exposant()), devise.exposant())
        }
        Cellule::Jour(jour) if colonne.nature == Nature::Mois => jour.format("%m/%Y").to_string(),
        Cellule::Jour(jour) => date_fr(*jour),
    }
}

fn decimal(nombre: Decimal, decimales: u32) -> String {
    let arrondi = nombre.round_dp_with_strategy(decimales, RoundingStrategy::MidpointAwayFromZero);
    format!("{arrondi:.precision$}", precision = decimales as usize).replace('.', ",")
}

/// Échappe un champ (RFC 4180) et neutralise les formules de tableur, comme
/// l'export du journal d'audit (`socle::audit`) : un nom « =CMD() » saisi dans
/// une fiche ne s'exécute pas à l'ouverture du fichier.
fn echapper(valeur: &str) -> String {
    let formule = valeur
        .trim_start_matches(' ')
        .starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠']);
    let neutralisee = if formule {
        format!("'{valeur}")
    } else {
        valeur.to_string()
    };
    if neutralisee.contains([SEPARATEUR, '"', '\n', '\r']) {
        format!("\"{}\"", neutralisee.replace('"', "\"\""))
    } else {
        neutralisee
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::rapport::{Ligne, colonne};

    fn tableau(lignes: Vec<Vec<Cellule>>) -> Tableau {
        Tableau::nouveau(
            "essai",
            "Essai",
            vec![
                colonne("month", "Mois", Nature::Mois),
                colonne("invoiced", "Facturé", Nature::Montant),
                colonne("collected", "Encaissé", Nature::Montant),
                colonne("equivalent", "Équivalent", Nature::Montant),
                colonne("rate", "Recouvrement", Nature::Pourcentage),
            ],
            lignes.into_iter().map(Ligne::nouvelle).collect(),
        )
    }

    fn mois() -> Cellule {
        Cellule::Jour(NaiveDate::from_ymd_opt(2026, 12, 1).expect("date"))
    }

    #[test]
    fn la_devise_n_est_ecrite_qu_une_fois_et_jamais_perdue() {
        let ligne = |montant, devise| {
            vec![
                mois(),
                Cellule::Montant(montant, devise),
                Cellule::Vide,
                Cellule::Montant(100, Devise::Usd),
                Cellule::part(1, 3),
            ]
        };
        let csv = rendre(&tableau(vec![
            ligne(125_050, Devise::Usd),
            ligne(1_710_000, Devise::Cdf),
        ]));
        assert_eq!(
            csv,
            "\u{FEFF}Mois;Devise;Facturé;Encaissé;Équivalent (USD);Recouvrement (%)\r\n\
             12/2026;USD;1250,50;;1,00;33,33\r\n\
             12/2026;CDF;1710000;;1,00;33,33\r\n"
        );
    }

    #[test]
    fn une_devise_unique_passe_dans_le_titre() {
        let csv = rendre(&tableau(vec![vec![
            mois(),
            Cellule::Montant(-500, Devise::Usd),
            Cellule::Vide,
            Cellule::Vide,
            Cellule::Vide,
        ]]));
        assert_eq!(
            csv,
            "\u{FEFF}Mois;Facturé (USD);Encaissé;Équivalent;Recouvrement (%)\r\n12/2026;-5,00;;;\r\n"
        );
    }

    #[test]
    fn un_pourcentage_est_arrondi_depuis_sa_valeur_exacte() {
        let mut ligne = vec![mois(), Cellule::Vide, Cellule::Vide, Cellule::Vide];
        ligne.push(Cellule::part(3_988, 4_227));
        let csv = rendre(&tableau(vec![ligne]));
        assert!(csv.ends_with("12/2026;;;;94,35\r\n"), "{csv}");
    }

    #[test]
    fn les_formules_sont_neutralisees_et_les_champs_echappes() {
        assert_eq!(echapper("Kabila Aline"), "Kabila Aline");
        assert_eq!(echapper("=1+1"), "'=1+1");
        assert_eq!(echapper("  @SUM(A1)"), "'  @SUM(A1)");
        assert_eq!(echapper("-5"), "'-5");
        assert_eq!(echapper("＝1+1"), "'＝1+1");
        assert_eq!(echapper("=CMD();x"), "\"'=CMD();x\"");
        assert_eq!(echapper("il a dit \"non\""), "\"il a dit \"\"non\"\"\"");
        assert_eq!(echapper("a,b"), "a,b");
    }
}
