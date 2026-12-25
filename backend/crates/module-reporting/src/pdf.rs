//! Rendu PDF d'un rapport, avec la mise en page partagée (`edition`).

use edition::{
    Bloc, Cellule as CellulePdf, Colonne as ColonnePdf, Document, Format, Image, Marges, Style,
};

use crate::contexte::{Contexte, date_fr};
use crate::rapport::{
    Cellule, Colonne, Ligne, Nature, Rapport, Tableau, decimal_fr, milliers, mois_fr, montant_fr,
};

/// Au-delà, les colonnes de montants ne tiennent plus en portrait.
const COLONNES_PORTRAIT: usize = 6;

pub fn rendre(
    rapport: &Rapport,
    tableaux: &[&Tableau],
    contexte: &Contexte,
    logo: Option<Image>,
) -> Vec<u8> {
    let largeur = tableaux
        .iter()
        .map(|tableau| tableau.colonnes.len())
        .max()
        .unwrap_or(0);
    let format = if largeur > COLONNES_PORTRAIT {
        Format::A4Paysage
    } else {
        Format::A4Portrait
    };
    let mut document = Document::nouveau(format, Marges::toutes(14.0));
    let titre = format!("{} — {}", rapport.titre, contexte.annee_nom);
    document
        .titre(titre.clone())
        .auteur(contexte.etablissement.clone())
        .cree_le(contexte.genere_le);
    document.pied(format!(
        "{} · édité le {}",
        contexte.etablissement,
        date_fr(contexte.aujourdhui)
    ));
    document.rappel(contexte.etablissement.clone(), titre);

    let mut precisions = vec![format!("Année {}", contexte.annee_nom)];
    precisions.extend(rapport.filtres.iter().cloned());
    let blocs = vec![
        Bloc::nouveau(1.0)
            .ligne(&contexte.etablissement, Style::corps())
            .ligne(rapport.titre, Style::titre())
            .ligne(precisions.join(" · "), Style::corps().gris(0.3)),
    ];
    let logo = logo.map(|logo| document.ajouter_image(logo));
    document.colonnes_avec_logo(logo, 36.0, 6.0, blocs);
    for avis in &rapport.avis {
        document.espace(1.5);
        document.paragraphe(avis, &Style::corps());
    }

    for tableau in tableaux {
        document.espace(6.0);
        // Un titre ne reste jamais seul en bas de page.
        document.reserver(28.0);
        document.paragraphe(&tableau.titre, &Style::sous_titre());
        document.espace(1.5);
        if tableau.lignes.is_empty() {
            document.paragraphe("Aucune ligne.", &Style::corps());
            continue;
        }
        document.tableau(&mettre_en_page(tableau));
    }

    if !rapport.definitions.is_empty() {
        document.espace(7.0);
        document.reserver(24.0);
        document.paragraphe("Définitions", &Style::sous_titre());
        document.espace(1.0);
        for (terme, texte) in &rapport.definitions {
            document.paragraphe(&format!("{terme} : {texte}"), &Style::mention());
            document.espace(0.8);
        }
    }
    document.terminer()
}

fn mettre_en_page(tableau: &Tableau) -> edition::Tableau {
    let colonnes = tableau.colonnes.iter().map(|colonne| {
        let titre = match colonne.nature {
            Nature::Pourcentage => format!("{} (%)", colonne.titre),
            _ => colonne.titre.to_string(),
        };
        match colonne.nature {
            Nature::Texte => ColonnePdf::part(titre, 1.0),
            Nature::Montant => ColonnePdf::fixe(titre, 28.0).a_droite(),
            Nature::Pourcentage => ColonnePdf::fixe(titre, 19.0).a_droite(),
            Nature::Entier | Nature::Decimal => ColonnePdf::fixe(titre, 18.0).a_droite(),
            Nature::Date | Nature::Mois => ColonnePdf::fixe(titre, 19.0),
        }
    });
    let mut rendu = edition::Tableau::nouveau(colonnes.collect()).taille(8.0);
    for ligne in &tableau.lignes {
        rendu.ligne(cellules(tableau, ligne));
    }
    for total in &tableau.totaux {
        rendu.total(cellules(tableau, total));
    }
    rendu
}

fn cellules(tableau: &Tableau, ligne: &Ligne) -> Vec<CellulePdf> {
    tableau
        .colonnes
        .iter()
        .zip(&ligne.cellules)
        .map(|(colonne, cellule)| CellulePdf::from(texte(colonne, cellule)))
        .collect()
}

fn texte(colonne: &Colonne, cellule: &Cellule) -> String {
    match cellule {
        // Un tiret dit « sans valeur » ; un vide laisserait croire à un oubli.
        Cellule::Vide => "—".to_string(),
        Cellule::Texte(texte) => texte.clone(),
        Cellule::Entier(nombre) if *nombre < 0 => {
            format!("−{}", milliers(nombre.unsigned_abs()))
        }
        Cellule::Entier(nombre) => milliers(nombre.unsigned_abs()),
        Cellule::Decimal(nombre) => decimal_fr(*nombre),
        Cellule::Montant(mineur, devise) => montant_fr(*mineur, *devise),
        Cellule::Jour(jour) if colonne.nature == Nature::Mois => mois_fr(*jour),
        Cellule::Jour(jour) => date_fr(*jour),
    }
}
