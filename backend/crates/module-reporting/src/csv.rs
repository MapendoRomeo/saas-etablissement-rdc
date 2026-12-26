//! Rendu CSV d'un tableau, lisible directement par Excel en français : UTF-8
//! avec BOM, points-virgules, virgule décimale, dates JJ/MM/AAAA.

use kernel::Devise;
use kernel::texte::champ_csv;
use rust_decimal::Decimal;

use crate::contexte::date_fr;
use crate::rapport::{Cellule, Colonne, Nature, Tableau, decimal_fr, fixer};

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

/// Consomme le tableau : chaque ligne est libérée dès qu'elle est écrite, et un
/// export de 200 000 lignes n'est jamais deux fois en mémoire.
pub fn rendre(tableau: Tableau) -> String {
    let places = placer_devises(&tableau);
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
            _ => entete.push(colonne.titre_exporte()),
        }
    }
    pousser_ligne(
        &mut sortie,
        entete.iter().map(|titre| champ_csv(titre, SEPARATEUR)),
    );
    for ligne in tableau.lignes {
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
        Cellule::Texte(texte) => champ_csv(texte, SEPARATEUR),
        // Un nombre produit ici ne peut pas être une formule : il reste un
        // nombre, même négatif.
        Cellule::Entier(nombre) => nombre.to_string(),
        Cellule::Decimal(nombre) if colonne.nature == Nature::Taux => {
            nombre.normalize().to_string().replace('.', ",")
        }
        Cellule::Decimal(nombre) => decimal_fr(*nombre),
        Cellule::Montant(mineur, devise) => {
            let exposant = devise.exposant();
            fixer(Decimal::new(*mineur, exposant), exposant).replace('.', ",")
        }
        Cellule::Jour(jour) if colonne.nature == Nature::Mois => jour.format("%m/%Y").to_string(),
        Cellule::Jour(jour) => date_fr(*jour),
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
        let csv = rendre(tableau(vec![
            ligne(125_050, Devise::Usd),
            ligne(1_710_000, Devise::Cdf),
        ]));
        assert_eq!(
            csv,
            "\u{FEFF}Mois;Devise;Facturé;Encaissé;Équivalent (USD);Recouvrement (%)\r\n\
             12/2026;USD;1250,50;;1,00;33,3\r\n\
             12/2026;CDF;1710000;;1,00;33,3\r\n"
        );
    }

    #[test]
    fn une_devise_unique_passe_dans_le_titre() {
        let csv = rendre(tableau(vec![vec![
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

    /// BR-NOT-10 : une décimale, comme à l'écran et sur le bulletin.
    #[test]
    fn un_pourcentage_a_une_decimale_arrondie_depuis_sa_valeur_exacte() {
        let mut ligne = vec![mois(), Cellule::Vide, Cellule::Vide, Cellule::Vide];
        // 94,3459 % : arrondi en deux temps, il deviendrait 94,4.
        ligne.push(Cellule::part(3_988, 4_227));
        let csv = rendre(tableau(vec![ligne]));
        assert!(csv.ends_with("12/2026;;;;94,3\r\n"), "{csv}");
    }

    #[test]
    fn un_taux_de_change_garde_ses_decimales() {
        let taux = Tableau::nouveau(
            "essai",
            "Essai",
            vec![colonne("rate", "Taux", Nature::Taux)],
            vec![Ligne::nouvelle(vec![Cellule::Decimal(
                "2847.55000000".parse().expect("taux"),
            )])],
        );
        assert_eq!(rendre(taux), "\u{FEFF}Taux (CDF pour 1 USD)\r\n2847,55\r\n");
    }

    #[test]
    fn un_texte_saisi_ne_devient_jamais_une_formule() {
        let mut ligne = vec![mois(), Cellule::Vide, Cellule::Vide, Cellule::Vide];
        ligne.push(Cellule::Texte("  =1+1; suite".to_string()));
        let csv = rendre(tableau(vec![ligne]));
        assert!(csv.ends_with(";;;;\"'  =1+1; suite\"\r\n"), "{csv}");
    }
}
