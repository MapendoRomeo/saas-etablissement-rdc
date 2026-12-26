//! Réglages de page et de texte.

use crate::police::Police;

/// Format de page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    A4Portrait,
    A4Paysage,
    /// Demi-page : petits reçus.
    A5Portrait,
    A5Paysage,
}

impl Format {
    /// Largeur et hauteur en millimètres.
    #[must_use]
    pub fn dimensions(self) -> (f64, f64) {
        match self {
            Self::A4Portrait => (210.0, 297.0),
            Self::A4Paysage => (297.0, 210.0),
            Self::A5Portrait => (148.0, 210.0),
            Self::A5Paysage => (210.0, 148.0),
        }
    }
}

/// Marges en millimètres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marges {
    pub haut: f64,
    pub droite: f64,
    pub bas: f64,
    pub gauche: f64,
}

impl Marges {
    #[must_use]
    pub const fn toutes(mm: f64) -> Self {
        Self {
            haut: mm,
            droite: mm,
            bas: mm,
            gauche: mm,
        }
    }

    #[must_use]
    pub const fn verticales_horizontales(verticales: f64, horizontales: f64) -> Self {
        Self {
            haut: verticales,
            droite: horizontales,
            bas: verticales,
            gauche: horizontales,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignement {
    #[default]
    Gauche,
    Centre,
    Droite,
}

/// Apparence d'un texte. Se construit à partir d'un des quatre styles de base :
/// `Style::corps().gras().droite()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Corps en points.
    pub taille: f64,
    pub gras: bool,
    pub italique: bool,
    /// De 0 (noir) à 1 (blanc). Les documents s'impriment en noir et blanc.
    pub gris: f64,
    pub alignement: Alignement,
    /// Hauteur de ligne, en multiple du corps.
    pub interligne: f64,
}

impl Style {
    /// Texte courant, 9,5 points.
    #[must_use]
    pub const fn corps() -> Self {
        Self {
            taille: 9.5,
            gras: false,
            italique: false,
            gris: 0.0,
            alignement: Alignement::Gauche,
            interligne: 1.3,
        }
    }

    /// Titre du document : 15 points, gras.
    #[must_use]
    pub const fn titre() -> Self {
        Self {
            taille: 15.0,
            gras: true,
            ..Self::corps()
        }
    }

    /// Titre de partie : 10,5 points, gras.
    #[must_use]
    pub const fn sous_titre() -> Self {
        Self {
            taille: 10.5,
            gras: true,
            ..Self::corps()
        }
    }

    /// Mentions et légendes : 7,5 points, gris foncé.
    #[must_use]
    pub const fn mention() -> Self {
        Self {
            taille: 7.5,
            gris: 0.3,
            ..Self::corps()
        }
    }

    #[must_use]
    pub const fn taille(self, points: f64) -> Self {
        Self {
            taille: points,
            ..self
        }
    }

    #[must_use]
    pub const fn gras(self) -> Self {
        Self { gras: true, ..self }
    }

    #[must_use]
    pub const fn italique(self) -> Self {
        Self {
            italique: true,
            ..self
        }
    }

    #[must_use]
    pub const fn gris(self, gris: f64) -> Self {
        Self { gris, ..self }
    }

    #[must_use]
    pub const fn centre(self) -> Self {
        Self {
            alignement: Alignement::Centre,
            ..self
        }
    }

    #[must_use]
    pub const fn droite(self) -> Self {
        Self {
            alignement: Alignement::Droite,
            ..self
        }
    }

    #[must_use]
    pub const fn interligne(self, interligne: f64) -> Self {
        Self { interligne, ..self }
    }

    pub(crate) fn police(&self) -> Police {
        Police {
            gras: self.gras,
            italique: self.italique,
        }
    }
}
