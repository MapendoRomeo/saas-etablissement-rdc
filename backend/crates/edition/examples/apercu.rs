//! Produit deux documents d'essai pour contrôler le rendu à l'œil :
//! `cargo run -p edition --example apercu -- <dossier>`.

use edition::{
    Alignement, Bloc, Cellule, Colonne, Document, Format, Marges, Quadrillage, Style, Tableau,
};

fn main() -> std::io::Result<()> {
    let dossier = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    std::fs::write(format!("{dossier}/facture.pdf"), facture())?;
    std::fs::write(format!("{dossier}/releve.pdf"), releve())
}

fn facture() -> Vec<u8> {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(14.0));
    doc.titre("Facture d'essai").auteur("Établissement d'essai");
    doc.pied("Facture d'essai · document sans valeur");
    doc.colonnes(
        8.0,
        &[
            Bloc::nouveau(3.0)
                .ligne("Établissement d'essai", Style::sous_titre())
                .ligne(
                    "Avenue de l'École 12 · Goma · œuvre française « Éclair »",
                    Style::corps(),
                ),
            Bloc::nouveau(2.0)
                .ligne("FACTURE", Style::titre().droite())
                .ligne("ESSAI-0001", Style::corps().droite()),
        ],
    );
    doc.espace(6.0);
    doc.champs(
        2,
        &[
            ("Élève", "Nom Post-nom Prénom"),
            ("Classe", "1re Électronique A"),
            ("Matricule", "ELV-0000-00001"),
            ("Échéance", "31/12/2026"),
        ],
        &Style::corps(),
    );
    doc.espace(5.0);
    let mut lignes = Tableau::nouveau(vec![
        Colonne::part("Désignation", 1.0),
        Colonne::fixe("Quantité", 22.0).a_droite(),
        Colonne::fixe("Montant (CDF)", 34.0).a_droite(),
    ]);
    lignes.ligne(["Minerval, premier semestre", "1", "412 500"]);
    lignes.ligne([
        "Frais d'inscription, y compris l'assurance scolaire et la carte d'élève, payables en \
         deux tranches selon l'échéancier remis à la famille",
        "1",
        "1 250 000",
    ]);
    lignes.ligne([
        Cellule::from("Remise fratrie"),
        "".into(),
        Cellule::from("−41 250").gris(0.35),
    ]);
    lignes.total(["Total à payer", "", "1 621 250"]);
    doc.tableau(&lignes);
    doc.espace(8.0);
    doc.encadrer(3.0, |doc| {
        doc.paragraphe("Modes de paiement", &Style::sous_titre());
        doc.paragraphe(
            "Caisse de l'établissement, du lundi au vendredi de 8 h à 14 h. Un reçu numéroté est \
             remis pour chaque versement ; conservez-le jusqu'à la fin de l'année scolaire.",
            &Style::corps(),
        );
    });
    doc.filigrane("ESSAI");
    doc.terminer()
}

fn releve() -> Vec<u8> {
    let mut doc = Document::nouveau(Format::A4Paysage, Marges::toutes(12.0));
    doc.titre("Relevé d'essai");
    doc.pied("Relevé d'essai");
    doc.rappel("Établissement d'essai", "Relevé d'essai (suite)");
    doc.paragraphe("Relevé d'essai", &Style::titre().centre());
    doc.espace(4.0);
    let mut lignes = Tableau::nouveau(vec![
        Colonne::fixe("N°", 12.0).a_droite(),
        Colonne::part("Nom, post-nom, prénom", 3.0),
        Colonne::part("Observation", 2.0),
        Colonne::fixe("Note", 22.0).a_droite(),
        Colonne::fixe("Décision", 34.0).au_centre(),
    ])
    .quadrillage(Quadrillage::Complet)
    .centrer_verticalement();
    for groupe in ["Première série", "Deuxième série"] {
        lignes.groupe(groupe);
        for rang in 1..=24 {
            let observation = if rang % 7 == 0 {
                "Observation longue qui revient à la ligne pour vérifier la hauteur de la cellule"
            } else {
                "Régulière"
            };
            lignes.ligne([
                rang.to_string(),
                format!("Élève d'essai numéro {rang}"),
                observation.to_owned(),
                format!("{},5", 8 + rang % 12),
                "Admis".to_owned(),
            ]);
        }
    }
    lignes.total([
        Cellule::from("Moyenne").sur(3).alignee(Alignement::Droite),
        "13,4".into(),
        "".into(),
    ]);
    doc.tableau(&lignes);
    doc.terminer()
}
