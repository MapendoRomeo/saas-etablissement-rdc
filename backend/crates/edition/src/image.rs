//! Images : logos PNG et JPEG.

use std::io::Cursor;

/// Au-delà, l'image n'a pas sa place dans un document administratif, et la
/// décompresser coûterait trop de mémoire au serveur.
const PIXELS_MAX: u64 = 6_000_000;

/// Raison pour laquelle une image est refusée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErreurImage {
    /// Ni PNG ni JPEG, ou fichier abîmé.
    Illisible,
    /// Plus de six millions de pixels.
    TropGrande,
    /// JPEG en quadrichromie (réservé à l'imprimerie).
    CouleursNonGerees,
}

impl std::fmt::Display for ErreurImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Illisible => "image illisible : seuls PNG et JPEG sont acceptés",
            Self::TropGrande => "image trop grande : six millions de pixels au plus",
            Self::CouleursNonGerees => "JPEG en quadrichromie non accepté : enregistrez-le en RVB",
        })
    }
}

impl std::error::Error for ErreurImage {}

/// Image prête à être placée dans un ou plusieurs documents.
#[derive(Clone, Debug)]
pub struct Image {
    pub(crate) largeur: u32,
    pub(crate) hauteur: u32,
    pub(crate) grise: bool,
    pub(crate) jpeg: bool,
    pub(crate) donnees: Vec<u8>,
    /// Transparence, sur un octet par pixel, compressée.
    pub(crate) masque: Option<Vec<u8>>,
}

impl Image {
    /// Lit un fichier PNG ou JPEG.
    ///
    /// # Errors
    /// [`ErreurImage`] si le fichier n'est pas utilisable.
    pub fn lire(fichier: &[u8]) -> Result<Self, ErreurImage> {
        if fichier.starts_with(b"\x89PNG") {
            lire_png(fichier)
        } else if fichier.starts_with(&[0xFF, 0xD8]) {
            lire_jpeg(fichier)
        } else {
            Err(ErreurImage::Illisible)
        }
    }
}

fn verifier_taille(largeur: u32, hauteur: u32) -> Result<(), ErreurImage> {
    if largeur == 0 || hauteur == 0 {
        return Err(ErreurImage::Illisible);
    }
    if u64::from(largeur) * u64::from(hauteur) > PIXELS_MAX {
        return Err(ErreurImage::TropGrande);
    }
    Ok(())
}

fn lire_png(fichier: &[u8]) -> Result<Image, ErreurImage> {
    let mut decodeur = png::Decoder::new(Cursor::new(fichier));
    decodeur.set_transformations(png::Transformations::normalize_to_color8());
    let mut lecteur = decodeur.read_info().map_err(|_| ErreurImage::Illisible)?;
    let (largeur, hauteur) = (lecteur.info().width, lecteur.info().height);
    verifier_taille(largeur, hauteur)?;
    let taille = lecteur
        .output_buffer_size()
        .ok_or(ErreurImage::TropGrande)?;
    let mut pixels = vec![0; taille];
    let trame = lecteur
        .next_frame(&mut pixels)
        .map_err(|_| ErreurImage::Illisible)?;
    pixels.truncate(trame.buffer_size());

    let (couleurs, alpha) = match trame.color_type {
        png::ColorType::Grayscale => (1, false),
        png::ColorType::GrayscaleAlpha => (1, true),
        png::ColorType::Rgb => (3, false),
        png::ColorType::Rgba => (3, true),
        png::ColorType::Indexed => return Err(ErreurImage::Illisible),
    };
    let (teintes, masque) = if alpha {
        let nombre = pixels.len() / (couleurs + 1);
        let mut teintes = Vec::with_capacity(nombre * couleurs);
        let mut masque = Vec::with_capacity(nombre);
        for pixel in pixels.chunks_exact(couleurs + 1) {
            teintes.extend_from_slice(&pixel[..couleurs]);
            masque.push(pixel[couleurs]);
        }
        (teintes, Some(crate::document::compresser(&masque)))
    } else {
        (pixels, None)
    };
    Ok(Image {
        largeur,
        hauteur,
        grise: couleurs == 1,
        jpeg: false,
        donnees: crate::document::compresser(&teintes),
        masque,
    })
}

/// Un JPEG s'incorpore tel quel : seules ses dimensions sont lues.
fn lire_jpeg(fichier: &[u8]) -> Result<Image, ErreurImage> {
    let mut position = 2;
    loop {
        let segment = fichier
            .get(position..position + 4)
            .ok_or(ErreurImage::Illisible)?;
        if segment[0] != 0xFF {
            return Err(ErreurImage::Illisible);
        }
        let marqueur = segment[1];
        if marqueur == 0xFF {
            position += 1;
            continue;
        }
        let longueur = usize::from(u16::from_be_bytes([segment[2], segment[3]]));
        let trame = matches!(marqueur, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
        if trame {
            let entete = fichier
                .get(position + 4..position + 10)
                .ok_or(ErreurImage::Illisible)?;
            let hauteur = u32::from(u16::from_be_bytes([entete[1], entete[2]]));
            let largeur = u32::from(u16::from_be_bytes([entete[3], entete[4]]));
            verifier_taille(largeur, hauteur)?;
            let grise = match entete[5] {
                1 => true,
                3 => false,
                _ => return Err(ErreurImage::CouleursNonGerees),
            };
            return Ok(Image {
                largeur,
                hauteur,
                grise,
                jpeg: true,
                donnees: fichier.to_vec(),
                masque: None,
            });
        }
        if longueur < 2 {
            return Err(ErreurImage::Illisible);
        }
        position += 2 + longueur;
    }
}
