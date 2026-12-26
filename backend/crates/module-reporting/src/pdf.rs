//! Rendu PDF d'un rapport, avec la mise en page partagée (`edition`).

use edition::{Bloc, Colonne as ColonnePdf, Document, Format, Image, Marges, Style};

use crate::contexte::{Contexte, date_fr};
use crate::rapport::{
    Cellule, Colonne, Ligne, Nature, Rapport, Tableau, decimal_fr, milliers, mois_fr, montant_fr,
    taux_fr,
};

/// Au-delà, les colonnes de montants ne tiennent plus en portrait.
const COLONNES_PORTRAIT: usize = 6;
const MARGE: f64 = 14.0;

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
    let (format, page) = if largeur > COLONNES_PORTRAIT {
        (Format::A4Paysage, 297.0)
    } else {
        (Format::A4Portrait, 210.0)
    };
    let mut document = Document::nouveau(format, Marges::toutes(MARGE));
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
        // Un titre ne reste jamais seul en bas de page, même devant un en-tête de
        // trois lignes.
        document.reserver(36.0);
        document.paragraphe(&tableau.titre, &Style::sous_titre());
        document.espace(1.5);
        if tableau.lignes.is_empty() {
            document.paragraphe("Aucune ligne.", &Style::corps());
            continue;
        }
        document.tableau(&mettre_en_page(tableau, page - 2.0 * MARGE));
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

/// Largeur d'un caractère à [`CORPS`] points, et air de part et d'autre, en mm.
const CARACTERE: f64 = 1.6;
const AIR: f64 = 3.2;
const CORPS: f64 = 8.0;

/// Chaque colonne demande la place de son contenu et du plus long mot de son
/// titre. S'il en reste, toutes la partagent ; s'il en manque, les nombres gardent
/// la leur, jamais coupés, les textes passent à la ligne et le corps baisse un peu.
fn mettre_en_page(tableau: &Tableau, utile: f64) -> edition::Tableau {
    let titres: Vec<String> = tableau
        .colonnes
        .iter()
        .map(Colonne::titre_exporte)
        .collect();
    // Un tiret dit « sans valeur » ; un vide laisserait croire à un oubli. Dans un
    // total, au contraire, une colonne qui ne s'additionne pas reste blanche.
    let textes = |ligne: &Ligne, vide: &str| -> Vec<String> {
        let paires = tableau.colonnes.iter().zip(&ligne.cellules);
        paires
            .map(|(colonne, cellule)| texte(colonne, cellule).unwrap_or_else(|| vide.to_string()))
            .collect()
    };
    let lignes: Vec<_> = tableau.lignes.iter().map(|l| textes(l, "—")).collect();
    let totaux: Vec<_> = tableau.totaux.iter().map(|l| textes(l, "")).collect();
    let voulues: Vec<f64> = (0..titres.len())
        .map(|rang| {
            let contenus = lignes.iter().chain(&totaux);
            let contenu = contenus.filter_map(|ligne| Some(ligne.get(rang)?.chars().count()));
            let mots = titres[rang].split(' ').map(|mot| mot.chars().count());
            // Le titre est en gras, donc un peu plus large.
            let caracteres = contenu
                .max()
                .max(mots.max().map(|mot| mot + 1))
                .unwrap_or(0);
            let caracteres = match tableau.colonnes[rang].nature {
                Nature::Texte => caracteres.clamp(8, 24),
                // « Taux moyen (CDF pour 1 USD) » en trois lignes.
                Nature::Taux => caracteres.max(11),
                _ => caracteres,
            };
            caracteres as f64 * CARACTERE + AIR
        })
        .collect();
    let voulue: f64 = voulues.iter().sum();
    let echelle = (utile / voulue).clamp(0.75, 1.0);
    let colonnes = tableau.colonnes.iter().zip(titres).zip(&voulues);
    let colonnes = colonnes.map(|((colonne, titre), largeur)| {
        let rendue = if voulue <= utile || colonne.nature == Nature::Texte {
            ColonnePdf::part(titre, *largeur)
        } else {
            ColonnePdf::fixe(titre, largeur * echelle)
        };
        match colonne.nature {
            Nature::Texte | Nature::Date | Nature::Mois => rendue,
            _ => rendue.a_droite(),
        }
    });
    let mut rendu = edition::Tableau::nouveau(colonnes.collect()).taille(CORPS * echelle);
    for ligne in lignes {
        rendu.ligne(ligne);
    }
    for total in totaux {
        rendu.total(total);
    }
    rendu
}

fn texte(colonne: &Colonne, cellule: &Cellule) -> Option<String> {
    Some(match cellule {
        Cellule::Vide => return None,
        Cellule::Texte(texte) => texte.clone(),
        Cellule::Entier(nombre) if *nombre < 0 => {
            format!("−{}", milliers(nombre.unsigned_abs()))
        }
        Cellule::Entier(nombre) => milliers(nombre.unsigned_abs()),
        Cellule::Decimal(nombre) if colonne.nature == Nature::Taux => taux_fr(*nombre),
        Cellule::Decimal(nombre) => decimal_fr(*nombre),
        Cellule::Montant(mineur, devise) => montant_fr(*mineur, *devise),
        Cellule::Jour(jour) if colonne.nature == Nature::Mois => mois_fr(*jour),
        Cellule::Jour(jour) => date_fr(*jour),
    })
}
