//! Mise en page PDF partagée : bulletins, reçus, factures, fiches de paie,
//! rapports. Classeurs Excel des mêmes tableaux : [`Classeur`].
//!
//! Un [`Document`] s'écrit de haut en bas, en millimètres. Une page s'ajoute
//! quand la place manque ; un [`Tableau`] répète son en-tête et ne coupe
//! jamais une ligne. Le résultat est **déterministe** : les mêmes appels
//! donnent les mêmes octets, une empreinte du fichier reste donc vérifiable.
//!
//! ```
//! use edition::{Bloc, Cellule, Colonne, Document, Format, Marges, Style, Tableau};
//!
//! let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(14.0));
//! doc.titre("Facture FAC-2026-00012").auteur("Complexe scolaire Exemple");
//! doc.pied("Facture FAC-2026-00012 · éditée le 24/12/2026");
//! doc.rappel("Complexe scolaire Exemple", "Facture FAC-2026-00012");
//!
//! doc.colonnes(8.0, &[
//!     Bloc::nouveau(3.0)
//!         .ligne("Complexe scolaire Exemple", Style::sous_titre())
//!         .ligne("Avenue de l'École 12, Goma", Style::corps()),
//!     Bloc::nouveau(2.0)
//!         .ligne("FACTURE", Style::titre().droite())
//!         .ligne("FAC-2026-00012", Style::corps().droite()),
//! ]);
//! doc.espace(6.0);
//! doc.champs(2, &[("Élève", "Kabila Aline"), ("Classe", "1re A")], &Style::corps());
//! doc.espace(4.0);
//!
//! let mut lignes = Tableau::nouveau(vec![
//!     Colonne::part("Désignation", 1.0),
//!     Colonne::fixe("Montant (USD)", 35.0).a_droite(),
//! ]);
//! lignes.ligne(["Minerval, 1er semestre", "150,00"]);
//! lignes.ligne([Cellule::from("Remise"), Cellule::from("−15,00").gris(0.3)]);
//! lignes.total(["Total à payer", "135,00"]);
//! doc.tableau(&lignes);
//!
//! doc.reserver(30.0); // garde les signatures sur une même page
//! doc.espace(10.0);
//! doc.paragraphe("Pour l'établissement,", &Style::corps().droite());
//!
//! let pdf: Vec<u8> = doc.terminer();
//! assert!(pdf.starts_with(b"%PDF-1.7"));
//! ```
//!
//! Choix technique : `pdf-writer` et les polices standard du format PDF. Pas
//! de police incorporée, donc des fichiers de quelques kilo-octets, adaptés
//! aux connexions lentes. Tous les caractères français sont couverts ; un
//! caractère hors de Windows-1252 est ramené à sa lettre de base.

mod archive;
mod classeur;
mod document;
mod image;
mod police;
mod style;
mod tableau;

pub use archive::{Archive, Contenu};
pub use classeur::{Classeur, Entete, TYPE_CLASSEUR, Valeur};
pub use document::{Bloc, Cadre, Document, IdImage};
pub use image::{ErreurImage, Image};
pub use style::{Alignement, Format, Marges, Style};
pub use tableau::{Cellule, Colonne, Quadrillage, Tableau};
