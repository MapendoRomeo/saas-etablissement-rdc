//! Tableaux : largeurs, retour à la ligne, en-tête répété, sauts de page.

use crate::document::{Cadre, hauteur_ligne};
use crate::police::{coder, couper};
use crate::{Alignement, Document, Style};

const PT: f64 = 72.0 / 25.4;
/// Épaisseurs de trait en points.
const FIN: f64 = 0.4;
const FORT: f64 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Largeur {
    Fixe(f64),
    Part(f64),
}

/// Colonne d'un tableau : titre, largeur, alignement.
#[derive(Clone, Debug)]
pub struct Colonne {
    titre: String,
    largeur: Largeur,
    alignement: Alignement,
}

impl Colonne {
    /// Largeur fixe en millimètres.
    #[must_use]
    pub fn fixe(titre: impl Into<String>, mm: f64) -> Self {
        Self {
            titre: titre.into(),
            largeur: Largeur::Fixe(mm),
            alignement: Alignement::Gauche,
        }
    }

    /// Part relative de la largeur laissée par les colonnes fixes.
    #[must_use]
    pub fn part(titre: impl Into<String>, part: f64) -> Self {
        Self {
            titre: titre.into(),
            largeur: Largeur::Part(part),
            alignement: Alignement::Gauche,
        }
    }

    /// Montants, notes, quantités.
    #[must_use]
    pub fn a_droite(mut self) -> Self {
        self.alignement = Alignement::Droite;
        self
    }

    #[must_use]
    pub fn au_centre(mut self) -> Self {
        self.alignement = Alignement::Centre;
        self
    }
}

/// Cellule. Une chaîne suffit (`"12,5".into()`) ; les méthodes servent aux cas
/// particuliers.
#[derive(Clone, Debug)]
pub struct Cellule {
    texte: String,
    colonnes: usize,
    alignement: Option<Alignement>,
    gras: bool,
    gris: Option<f64>,
}

impl Cellule {
    #[must_use]
    pub fn nouvelle(texte: impl Into<String>) -> Self {
        Self {
            texte: texte.into(),
            colonnes: 1,
            alignement: None,
            gras: false,
            gris: None,
        }
    }

    /// Occupe plusieurs colonnes.
    #[must_use]
    pub fn sur(mut self, colonnes: usize) -> Self {
        self.colonnes = colonnes.max(1);
        self
    }

    #[must_use]
    pub fn gras(mut self) -> Self {
        self.gras = true;
        self
    }

    #[must_use]
    pub fn gris(mut self, gris: f64) -> Self {
        self.gris = Some(gris);
        self
    }

    #[must_use]
    pub fn alignee(mut self, alignement: Alignement) -> Self {
        self.alignement = Some(alignement);
        self
    }
}

impl From<&str> for Cellule {
    fn from(texte: &str) -> Self {
        Self::nouvelle(texte)
    }
}

impl From<String> for Cellule {
    fn from(texte: String) -> Self {
        Self::nouvelle(texte)
    }
}

impl From<&String> for Cellule {
    fn from(texte: &String) -> Self {
        Self::nouvelle(texte.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Genre {
    Normale,
    /// En gras, séparée par un trait fort, jamais seule en haut d'une page.
    Total,
    /// Intertitre pleine largeur, jamais seul en bas d'une page.
    Groupe,
}

#[derive(Clone, Debug)]
struct Ligne {
    genre: Genre,
    cellules: Vec<Cellule>,
}

/// Traits dessinés entre les cellules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quadrillage {
    /// Filets horizontaux seulement : factures, reçus, rapports.
    #[default]
    Horizontal,
    /// Toutes les cellules encadrées : bulletins, fiches officielles.
    Complet,
}

/// Tableau, dessiné par [`Document::tableau`].
#[derive(Clone, Debug)]
pub struct Tableau {
    colonnes: Vec<Colonne>,
    lignes: Vec<Ligne>,
    style: Style,
    quadrillage: Quadrillage,
    /// Air horizontal et vertical dans une cellule, en millimètres.
    air: (f64, f64),
    centre_vertical: bool,
}

impl Tableau {
    #[must_use]
    pub fn nouveau(colonnes: Vec<Colonne>) -> Self {
        Self {
            colonnes,
            lignes: Vec::new(),
            style: Style::corps().taille(8.5).interligne(1.2),
            quadrillage: Quadrillage::default(),
            air: (1.4, 1.0),
            centre_vertical: false,
        }
    }

    /// Corps du texte en points (8,5 par défaut).
    #[must_use]
    pub fn taille(mut self, points: f64) -> Self {
        self.style.taille = points;
        self
    }

    #[must_use]
    pub fn quadrillage(mut self, quadrillage: Quadrillage) -> Self {
        self.quadrillage = quadrillage;
        self
    }

    /// Air dans les cellules, en millimètres (1,4 × 1,0 par défaut).
    #[must_use]
    pub fn air(mut self, horizontal: f64, vertical: f64) -> Self {
        self.air = (horizontal, vertical);
        self
    }

    /// Centre verticalement les cellules plus courtes que leur ligne.
    #[must_use]
    pub fn centrer_verticalement(mut self) -> Self {
        self.centre_vertical = true;
        self
    }

    /// Ajoute une ligne. Les cellules manquantes restent vides.
    pub fn ligne<C: Into<Cellule>>(&mut self, cellules: impl IntoIterator<Item = C>) -> &mut Self {
        self.ajouter(Genre::Normale, cellules)
    }

    /// Ajoute une ligne de total, gardée avec la ligne qui la précède.
    pub fn total<C: Into<Cellule>>(&mut self, cellules: impl IntoIterator<Item = C>) -> &mut Self {
        self.ajouter(Genre::Total, cellules)
    }

    /// Ajoute un intertitre pleine largeur, gardé avec la ligne qui le suit.
    pub fn groupe(&mut self, titre: impl Into<String>) -> &mut Self {
        let cellule = Cellule::nouvelle(titre).sur(self.colonnes.len());
        self.ajouter(Genre::Groupe, [cellule.alignee(Alignement::Gauche)])
    }

    fn ajouter<C: Into<Cellule>>(
        &mut self,
        genre: Genre,
        cellules: impl IntoIterator<Item = C>,
    ) -> &mut Self {
        let cellules = cellules.into_iter().map(Into::into).collect();
        self.lignes.push(Ligne { genre, cellules });
        self
    }

    /// Largeur de chaque colonne en millimètres, pour une largeur totale.
    fn largeurs(&self, totale: f64) -> Vec<f64> {
        let (mut fixes, mut parts) = (0.0, 0.0);
        for colonne in &self.colonnes {
            match colonne.largeur {
                Largeur::Fixe(mm) => fixes += mm,
                Largeur::Part(part) => parts += part,
            }
        }
        let reste = (totale - fixes).max(0.0);
        // Des colonnes fixes trop larges sont réduites ensemble.
        let reduction = if fixes > totale { totale / fixes } else { 1.0 };
        self.colonnes
            .iter()
            .map(|colonne| match colonne.largeur {
                Largeur::Fixe(mm) => mm * reduction,
                Largeur::Part(part) => reste * part / parts,
            })
            .collect()
    }

    fn preparer(&self, ligne: &Ligne, bords: &[f64]) -> LignePrete {
        let fin = self.colonnes.len();
        let mut colonne = 0;
        let mut cellules = Vec::with_capacity(ligne.cellules.len());
        for cellule in &ligne.cellules {
            if colonne >= fin {
                break;
            }
            let suivante = (colonne + cellule.colonnes).min(fin);
            let mut style = self.style;
            style.gras = cellule.gras || ligne.genre != Genre::Normale;
            style.gris = cellule.gris.unwrap_or(0.0);
            style.alignement = cellule
                .alignement
                .unwrap_or(self.colonnes[colonne].alignement);
            let (gauche, droite) = (bords[colonne], bords[suivante]);
            let largeur = (droite - gauche - 2.0 * self.air.0).max(1.0);
            let lignes = couper(&coder(&cellule.texte), &style, largeur * PT);
            cellules.push(CellulePrete {
                gauche,
                droite,
                lignes,
                style,
            });
            colonne = suivante;
        }
        while colonne < fin {
            cellules.push(CellulePrete {
                gauche: bords[colonne],
                droite: bords[colonne + 1],
                lignes: Vec::new(),
                style: self.style,
            });
            colonne += 1;
        }
        let nombre = cellules
            .iter()
            .map(|cellule| cellule.lignes.len())
            .max()
            .unwrap_or(1)
            .max(1);
        LignePrete {
            genre: ligne.genre,
            cellules,
            nombre,
        }
    }
}

struct CellulePrete {
    gauche: f64,
    droite: f64,
    lignes: Vec<Vec<u8>>,
    style: Style,
}

struct LignePrete {
    genre: Genre,
    cellules: Vec<CellulePrete>,
    /// Nombre de lignes de texte de la cellule la plus haute.
    nombre: usize,
}

impl Document {
    /// Dessine un tableau à la position courante, sur toute la largeur utile.
    ///
    /// L'en-tête est répété sur chaque page ; une ligne n'est jamais coupée,
    /// sauf si elle est plus haute qu'une page entière.
    pub fn tableau(&mut self, tableau: &Tableau) {
        if tableau.colonnes.is_empty() {
            return;
        }
        let mut bords = vec![self.gauche()];
        for largeur in tableau.largeurs(self.largeur()) {
            bords.push(bords[bords.len() - 1] + largeur);
        }
        let titres = Ligne {
            genre: Genre::Groupe,
            cellules: tableau
                .colonnes
                .iter()
                .map(|colonne| Cellule::nouvelle(colonne.titre.as_str()))
                .collect(),
        };
        let entete = tableau.preparer(&titres, &bords);
        let avec_entete = tableau
            .colonnes
            .iter()
            .any(|colonne| !colonne.titre.is_empty());
        let lignes: Vec<LignePrete> = tableau
            .lignes
            .iter()
            .map(|ligne| tableau.preparer(ligne, &bords))
            .collect();
        let interligne = hauteur_ligne(&tableau.style);
        let hauteur = |nombre: usize| nombre as f64 * interligne + 2.0 * tableau.air.1;
        let hauteur_entete = if avec_entete {
            hauteur(entete.nombre)
        } else {
            0.0
        };

        let mut a_ouvrir = true;
        for (rang, ligne) in lignes.iter().enumerate() {
            // Lignes à garder ensemble : intertitre et suite, corps et total.
            let mut besoin = 0.0;
            for (suivante, groupee) in lignes.iter().enumerate().skip(rang) {
                besoin += hauteur(groupee.nombre);
                let total_ensuite = lignes
                    .get(suivante + 1)
                    .is_some_and(|ligne| ligne.genre == Genre::Total);
                if groupee.genre != Genre::Groupe && !total_ensuite {
                    break;
                }
            }
            let ouverture = if a_ouvrir { hauteur_entete } else { 0.0 };
            if self.reste() < ouverture + besoin && !self.en_haut_de_page() {
                self.saut_de_page();
                a_ouvrir = true;
            }
            if a_ouvrir {
                self.ouvrir_tableau(tableau, &entete, avec_entete.then_some(hauteur_entete));
                a_ouvrir = false;
            }
            let mut debut = 0;
            while debut < ligne.nombre {
                let place = ((self.reste() - 2.0 * tableau.air.1) / interligne + 0.001).max(0.0);
                let fin = ligne.nombre.min(debut + (place.floor() as usize).max(1));
                // Une ligne qui tient sur une page n'est pas coupée.
                self.dessiner(tableau, ligne, (debut, fin), hauteur(fin - debut), false);
                debut = fin;
                if debut < ligne.nombre {
                    self.saut_de_page();
                    self.ouvrir_tableau(tableau, &entete, avec_entete.then_some(hauteur_entete));
                }
            }
        }
        if a_ouvrir && avec_entete {
            self.reserver(hauteur_entete);
            self.ouvrir_tableau(tableau, &entete, Some(hauteur_entete));
        }
    }

    fn ouvrir_tableau(&mut self, tableau: &Tableau, entete: &LignePrete, hauteur: Option<f64>) {
        let (gauche, droite) = (self.gauche(), self.gauche() + self.largeur());
        let y = self.position();
        let trait_haut = match tableau.quadrillage {
            Quadrillage::Complet => FIN,
            Quadrillage::Horizontal => FORT,
        };
        if let Some(hauteur) = hauteur {
            self.dessiner(tableau, entete, (0, entete.nombre), hauteur, true);
        }
        self.segment((gauche, y), (droite, y), trait_haut, 0.0);
    }

    fn dessiner(
        &mut self,
        tableau: &Tableau,
        ligne: &LignePrete,
        (debut, fin): (usize, usize),
        hauteur: f64,
        entete: bool,
    ) {
        let (gauche, droite) = (self.gauche(), self.gauche() + self.largeur());
        let y = self.position();
        let fond = match (entete, ligne.genre) {
            (true, _) => Some(0.9),
            (false, Genre::Groupe) => Some(0.95),
            (false, Genre::Total) if tableau.quadrillage == Quadrillage::Complet => Some(0.95),
            _ => None,
        };
        if fond.is_some() {
            let cadre = Cadre {
                trait_pt: None,
                fond,
            };
            self.rectangle(gauche, y, droite - gauche, hauteur, cadre);
        }
        let interligne = hauteur_ligne(&tableau.style);
        for cellule in &ligne.cellules {
            let visibles = cellule.lignes.iter().skip(debut).take(fin - debut);
            let libre = (fin - debut).saturating_sub(cellule.lignes.len().saturating_sub(debut));
            let decalage = if tableau.centre_vertical || entete {
                libre as f64 * interligne / 2.0
            } else {
                0.0
            };
            for (rang, texte) in visibles.enumerate() {
                self.ecrire_ligne(
                    cellule.gauche + tableau.air.0,
                    y + tableau.air.1 + decalage + rang as f64 * interligne,
                    cellule.droite - cellule.gauche - 2.0 * tableau.air.0,
                    texte,
                    &cellule.style,
                );
            }
        }
        let bas = y + hauteur;
        match tableau.quadrillage {
            Quadrillage::Complet => {
                // Redessine le haut : un fond gris recouvre la ligne du dessus.
                self.segment((gauche, y), (droite, y), FIN, 0.0);
                for cellule in &ligne.cellules {
                    self.segment((cellule.gauche, y), (cellule.gauche, bas), FIN, 0.0);
                }
                self.segment((droite, y), (droite, bas), FIN, 0.0);
                self.segment((gauche, bas), (droite, bas), FIN, 0.0);
            }
            Quadrillage::Horizontal => {
                if !entete && ligne.genre == Genre::Total {
                    self.segment((gauche, y), (droite, y), FORT, 0.0);
                }
                let (epaisseur, gris) = if entete { (FORT, 0.0) } else { (FIN, 0.7) };
                self.segment((gauche, bas), (droite, bas), epaisseur, gris);
            }
        }
        self.espace(hauteur);
    }
}
