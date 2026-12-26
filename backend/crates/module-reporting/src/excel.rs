//! Rendu Excel : une feuille par tableau, de vrais nombres, et une colonne par
//! devise. Une somme faite dans le tableur ne mélange donc jamais deux monnaies.

use edition::{Classeur, Entete, Valeur};
use kernel::Devise;
use rust_decimal::Decimal;

use crate::contexte::{Contexte, date_fr};
use crate::rapport::{Cellule, Ligne, Nature, Rapport, Tableau};

/// Consomme les tableaux : chaque ligne est libérée dès qu'elle est écrite.
pub fn rendre(rapport: &Rapport, tableaux: Vec<Tableau>, contexte: &Contexte) -> Vec<u8> {
    let mut rappel = vec![format!("Année {}", contexte.annee_nom)];
    rappel.extend(rapport.filtres.iter().cloned());
    rappel.push(format!("Édité le {}", date_fr(contexte.aujourdhui)));
    let rappel = rappel.join(" · ");
    let titre = |sujet: &str| format!("{} · {} : {sujet}", contexte.etablissement, rapport.titre);

    let mut classeur = Classeur::nouveau();
    for tableau in tableaux {
        let colonnes = colonnes(&tableau);
        let titres: Vec<String> = colonnes
            .iter()
            .map(|colonne| colonne.titre.clone())
            .collect();
        let valeurs = |ligne: &Ligne| -> Vec<Valeur> {
            colonnes
                .iter()
                .map(|colonne| valeur(colonne, ligne.cellules.get(colonne.rang)))
                .collect()
        };
        let totaux: Vec<_> = tableau.totaux.iter().map(valeurs).collect();
        classeur.feuille(
            &tableau.titre,
            &Entete {
                titre: &titre(&tableau.titre),
                rappel: &rappel,
                colonnes: &titres,
            },
            tableau.lignes.into_iter().map(|ligne| valeurs(&ligne)),
            &totaux,
        );
    }
    let notes: Vec<Vec<Valeur>> = rapport
        .avis
        .iter()
        .map(|avis| ("À savoir", avis))
        .chain(
            rapport
                .definitions
                .iter()
                .map(|(terme, texte)| (*terme, texte)),
        )
        .map(|(terme, texte)| vec![Valeur::texte(terme), Valeur::texte(texte)])
        .collect();
    if !notes.is_empty() {
        classeur.feuille(
            "Définitions",
            &Entete {
                titre: &titre("définitions"),
                rappel: &rappel,
                colonnes: &["Terme", "Sens"].map(String::from),
            },
            notes,
            &[],
        );
    }
    classeur.terminer()
}

struct ColonneExcel {
    rang: usize,
    titre: String,
    nature: Nature,
    /// Devise que cette colonne reçoit ; les autres montants n'y sont pas.
    devise: Option<Devise>,
}

fn colonnes(tableau: &Tableau) -> Vec<ColonneExcel> {
    let mut sortie = Vec::with_capacity(tableau.colonnes.len());
    for (rang, colonne) in tableau.colonnes.iter().enumerate() {
        let mut ajouter = |titre: String, devise| {
            sortie.push(ColonneExcel {
                rang,
                titre,
                nature: colonne.nature,
                devise,
            });
        };
        let presentes = [Devise::Usd, Devise::Cdf].into_iter().filter(|devise| {
            tableau.lignes.iter().chain(&tableau.totaux).any(|ligne| {
                matches!(ligne.cellules.get(rang), Some(Cellule::Montant(_, d)) if d == devise)
            })
        });
        let presentes: Vec<Devise> = presentes.collect();
        for devise in &presentes {
            ajouter(format!("{} ({devise})", colonne.titre), Some(*devise));
        }
        if presentes.is_empty() {
            ajouter(colonne.titre_exporte(), None);
        }
    }
    sortie
}

fn valeur(colonne: &ColonneExcel, cellule: Option<&Cellule>) -> Valeur {
    match cellule {
        None | Some(Cellule::Vide) => Valeur::Vide,
        Some(Cellule::Texte(texte)) => Valeur::texte(texte),
        Some(Cellule::Entier(nombre)) => Valeur::Entier(*nombre),
        Some(Cellule::Decimal(nombre)) if colonne.nature == Nature::Taux => Valeur::Exact(*nombre),
        Some(Cellule::Decimal(nombre)) => Valeur::Nombre(*nombre, 1),
        Some(Cellule::Montant(mineur, devise)) if colonne.devise == Some(*devise) => {
            Valeur::Nombre(Decimal::new(*mineur, devise.exposant()), devise.exposant())
        }
        Some(Cellule::Montant(..)) => Valeur::Vide,
        Some(Cellule::Jour(jour)) if colonne.nature == Nature::Mois => Valeur::Mois(*jour),
        Some(Cellule::Jour(jour)) => Valeur::Jour(*jour),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rapport::colonne;

    #[test]
    fn deux_devises_ont_chacune_leur_colonne() {
        let tableau = Tableau::nouveau(
            "essai",
            "Essai",
            vec![
                colonne("class", "Classe", Nature::Texte),
                colonne("paid", "Réglé", Nature::Montant),
                colonne("equivalent", "Équivalent", Nature::Montant),
                colonne("overdue", "En retard", Nature::Montant),
                colonne("rate", "Recouvrement", Nature::Pourcentage),
            ],
            vec![Ligne::nouvelle(vec![
                Cellule::texte("1re A"),
                Cellule::Montant(56_000, Devise::Cdf),
                Cellule::Montant(2_000, Devise::Usd),
                Cellule::Vide,
                Cellule::part(1, 3),
            ])],
        )
        .avec_totaux(vec![Ligne::nouvelle(vec![
            Cellule::texte("Total USD"),
            Cellule::Montant(1_050, Devise::Usd),
            Cellule::Montant(3_050, Devise::Usd),
        ])]);
        let colonnes = colonnes(&tableau);
        let titres: Vec<&str> = colonnes.iter().map(|c| c.titre.as_str()).collect();
        assert_eq!(
            titres,
            [
                "Classe",
                "Réglé (USD)",
                "Réglé (CDF)",
                "Équivalent (USD)",
                "En retard",
                "Recouvrement (%)",
            ]
        );
        let ligne: Vec<Valeur> = colonnes
            .iter()
            .map(|colonne| valeur(colonne, tableau.lignes[0].cellules.get(colonne.rang)))
            .collect();
        assert_eq!(
            ligne,
            [
                Valeur::texte("1re A"),
                Valeur::Vide,
                Valeur::Nombre(Decimal::from(56_000), 0),
                Valeur::Nombre(Decimal::new(2_000, 2), 2),
                Valeur::Vide,
                Valeur::Nombre(Decimal::ONE_HUNDRED / Decimal::from(3), 1),
            ]
        );
        // Un total plus court que la ligne ne décale rien.
        let total = &tableau.totaux[0];
        assert_eq!(
            valeur(&colonnes[1], total.cellules.get(colonnes[1].rang)),
            Valeur::Nombre(Decimal::new(1_050, 2), 2)
        );
        assert_eq!(
            valeur(&colonnes[5], total.cellules.get(colonnes[5].rang)),
            Valeur::Vide
        );
    }
}
