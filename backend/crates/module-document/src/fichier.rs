//! Règles de fichier : types admis, taille, nom, signature réelle et retrait
//! des métadonnées personnelles.

/// 20 Mio, borne également portée par la base.
pub const TAILLE_MAX: i64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeFichier {
    Pdf,
    Jpeg,
    Png,
}

impl TypeFichier {
    pub const TOUS: [Self; 3] = [Self::Pdf, Self::Jpeg, Self::Png];

    pub fn depuis_mime(mime: &str) -> Option<Self> {
        Self::TOUS
            .into_iter()
            .find(|type_fichier| type_fichier.mime() == mime)
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }

    pub fn libelle(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
        }
    }

    fn admet_extension(self, extension: &str) -> bool {
        match self {
            Self::Pdf => extension == "pdf",
            Self::Jpeg => matches!(extension, "jpg" | "jpeg"),
            Self::Png => extension == "png",
        }
    }

    /// Type d'après les premiers octets, sans tenir compte du nom ni du type
    /// annoncé.
    pub fn detecter(debut: &[u8]) -> Option<Self> {
        if debut.starts_with(b"%PDF-") {
            Some(Self::Pdf)
        } else if debut.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if debut.starts_with(SIGNATURE_PNG) {
            Some(Self::Png)
        } else {
            None
        }
    }
}

const SIGNATURE_PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Nom d'affichage et de téléchargement, sans chemin, caractère de contrôle ni
/// caractère réservé par un système de fichiers. L'extension suit le type.
pub fn assainir_nom(nom: &str, type_fichier: TypeFichier) -> String {
    let dernier = nom.rsplit(['/', '\\']).next().unwrap_or_default();
    let propre: String = dernier
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' | ';' | '%' => '_',
            // Inversions de sens d'écriture : « facture\u{202e}fdp.exe ».
            '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let propre = propre.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = match propre.rsplit_once('.') {
        Some((base, extension)) if type_fichier.admet_extension(&extension.to_lowercase()) => base,
        _ => propre.as_str(),
    };
    let base: String = base.trim_matches(['.', ' ']).chars().take(120).collect();
    let base = base.trim();
    format!(
        "{}.{}",
        if base.is_empty() { "document" } else { base },
        type_fichier.extension()
    )
}

/// `true` si l'extension du nom fourni contredit le type annoncé.
pub fn extension_trompeuse(nom: &str, type_fichier: TypeFichier) -> bool {
    let dernier = nom.rsplit(['/', '\\']).next().unwrap_or_default();
    match dernier.rsplit_once('.') {
        Some((_, extension)) => !type_fichier.admet_extension(&extension.trim().to_lowercase()),
        None => true,
    }
}

/// En-tête `Content-Disposition` d'un téléchargement (RFC 6266) : repli ASCII
/// et nom complet encodé.
pub fn disposition(nom: &str) -> String {
    let ascii: String = nom
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .filter(|c| !matches!(c, '"' | '\\'))
        .collect();
    let encode: String = nom
        .bytes()
        .map(|octet| {
            if octet.is_ascii_alphanumeric() || matches!(octet, b'-' | b'_' | b'.') {
                (octet as char).to_string()
            } else {
                format!("%{octet:02X}")
            }
        })
        .collect();
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encode}")
}

/// Copie sans métadonnées personnelles (position GPS, appareil, auteur) d'une
/// image ; seule l'orientation d'une photo est conservée. Un PDF est rendu tel
/// quel. `None` si la structure du fichier est endommagée.
pub fn nettoyer(type_fichier: TypeFichier, contenu: &[u8]) -> Option<Vec<u8>> {
    match type_fichier {
        TypeFichier::Pdf => pdf_complet(contenu).then(|| contenu.to_vec()),
        TypeFichier::Jpeg => nettoyer_jpeg(contenu),
        TypeFichier::Png => nettoyer_png(contenu),
    }
}

/// Un PDF interrompu pendant l'envoi n'a pas de marque de fin.
fn pdf_complet(contenu: &[u8]) -> bool {
    let fin = &contenu[contenu.len().saturating_sub(2048)..];
    contenu.starts_with(b"%PDF-") && fin.windows(5).any(|fenetre| fenetre == b"%%EOF")
}

fn nettoyer_jpeg(contenu: &[u8]) -> Option<Vec<u8>> {
    if !contenu.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut sortie = Vec::with_capacity(contenu.len());
    sortie.extend_from_slice(&[0xFF, 0xD8]);
    let mut position = 2;
    loop {
        if *contenu.get(position)? != 0xFF {
            return None;
        }
        // Octets de bourrage admis avant un marqueur.
        while *contenu.get(position + 1)? == 0xFF {
            position += 1;
        }
        let marqueur = contenu[position + 1];
        if marqueur == 0xD9 {
            // Fin sans données d'image.
            return None;
        }
        let taille = usize::from(u16::from_be_bytes([
            *contenu.get(position + 2)?,
            *contenu.get(position + 3)?,
        ]));
        let segment = contenu.get(position..position + 2 + taille)?;
        if taille < 2 {
            return None;
        }
        match marqueur {
            // Début du flux compressé : recopié jusqu'à la marque de fin. Ce
            // qui la suit (autre fichier accolé) est abandonné.
            0xDA => {
                let reste = &contenu[position..];
                let fin = reste.windows(2).rposition(|paire| paire == [0xFF, 0xD9])?;
                sortie.extend_from_slice(&reste[..fin + 2]);
                return Some(sortie);
            }
            // APP0 (JFIF), APP2 (profil de couleur) et APP14 (Adobe) servent
            // au rendu ; les autres segments applicatifs et les commentaires
            // portent EXIF, XMP, IPTC.
            0xE1 => {
                if let Some(orientation) = orientation_exif(&segment[4..]) {
                    sortie.extend_from_slice(&exif_minimal(orientation));
                }
            }
            0xE3..=0xED | 0xEF | 0xFE => {}
            _ => sortie.extend_from_slice(segment),
        }
        position += 2 + taille;
    }
}

/// Valeur (2 à 8) de l'orientation, si l'image doit être tournée à l'affichage.
fn orientation_exif(donnees: &[u8]) -> Option<u8> {
    let tiff = donnees.strip_prefix(b"Exif\0\0")?;
    let gros_boutiste = match tiff.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let lire = |debut: usize, longueur: usize| -> Option<usize> {
        let octets = tiff.get(debut..debut.checked_add(longueur)?)?;
        let assembler = |somme: usize, octet: &u8| (somme << 8) | usize::from(*octet);
        Some(if gros_boutiste {
            octets.iter().fold(0, assembler)
        } else {
            octets.iter().rev().fold(0, assembler)
        })
    };
    let repertoire = lire(4, 4)?;
    for rang in 0..lire(repertoire, 2)?.min(512) {
        let entree = repertoire.checked_add(2 + rang * 12)?;
        if lire(entree, 2)? == 0x0112 {
            let valeur = lire(entree + 8, 2)?;
            return u8::try_from(valeur).ok().filter(|v| (2..=8).contains(v));
        }
    }
    None
}

fn exif_minimal(orientation: u8) -> Vec<u8> {
    let mut segment = vec![0xFF, 0xE1, 0x00, 0x22];
    segment.extend_from_slice(b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0");
    segment.push(orientation);
    segment.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    segment
}

fn nettoyer_png(contenu: &[u8]) -> Option<Vec<u8>> {
    let mut sortie = Vec::with_capacity(contenu.len());
    sortie.extend_from_slice(contenu.get(..8).filter(|debut| *debut == SIGNATURE_PNG)?);
    let mut position = 8;
    let mut premier = true;
    loop {
        let entete = contenu.get(position..position + 8)?;
        let taille = usize::try_from(u32::from_be_bytes(entete[..4].try_into().ok()?)).ok()?;
        let nom = &entete[4..8];
        let bloc = contenu.get(position..position.checked_add(12)?.checked_add(taille)?)?;
        if premier && nom != b"IHDR" {
            return None;
        }
        premier = false;
        if !matches!(nom, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME") {
            sortie.extend_from_slice(bloc);
        }
        if nom == b"IEND" {
            return Some(sortie);
        }
        position += 12 + taille;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_type_reel_vient_des_premiers_octets() {
        assert_eq!(TypeFichier::detecter(b"%PDF-1.7\n"), Some(TypeFichier::Pdf));
        assert_eq!(
            TypeFichier::detecter(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(TypeFichier::Jpeg)
        );
        assert_eq!(
            TypeFichier::detecter(b"\x89PNG\r\n\x1a\n...."),
            Some(TypeFichier::Png)
        );
        for autre in [
            &b"MZ\x90\0"[..],
            b"PK\x03\x04",
            b"<html>",
            b" %PDF-1.4",
            b"",
        ] {
            assert_eq!(TypeFichier::detecter(autre), None);
        }
    }

    #[test]
    fn le_nom_est_debarrasse_des_chemins_et_caracteres_dangereux() {
        for (brut, attendu) in [
            ("Bulletin 2026.pdf", "Bulletin 2026.pdf"),
            ("../../etc/passwd", "passwd.pdf"),
            ("C:\\Users\\moi\\acte.PDF", "acte.pdf"),
            ("a\r\nSet-Cookie: x.pdf", "a Set-Cookie_ x.pdf"),
            ("facture\u{202e}fdp.exe", "facture fdp.exe.pdf"),
            ("...pdf", "document.pdf"),
            ("", "document.pdf"),
            ("Élève Kabila (1).pdf", "Élève Kabila (1).pdf"),
        ] {
            assert_eq!(assainir_nom(brut, TypeFichier::Pdf), attendu, "{brut:?}");
        }
        assert_eq!(assainir_nom("photo.jpeg", TypeFichier::Jpeg), "photo.jpg");
        let long = assainir_nom(&"é".repeat(500), TypeFichier::Png);
        assert_eq!(long.chars().count(), 124);
    }

    #[test]
    fn une_extension_contraire_au_type_est_reperee() {
        assert!(extension_trompeuse("rapport.exe", TypeFichier::Pdf));
        assert!(extension_trompeuse("rapport", TypeFichier::Pdf));
        assert!(!extension_trompeuse("photo.JPEG", TypeFichier::Jpeg));
    }

    #[test]
    fn la_disposition_impose_le_telechargement_et_encode_le_nom() {
        assert_eq!(
            disposition("Élève 1.pdf"),
            "attachment; filename=\"_l_ve 1.pdf\"; filename*=UTF-8''%C3%89l%C3%A8ve%201.pdf"
        );
        assert!(!disposition("a\"b.pdf").contains("a\"b"));
    }

    /// JPEG synthétique : JFIF, EXIF (orientation 6 et position), commentaire,
    /// table, flux compressé et fichier accolé après la fin.
    fn jpeg_avec_metadonnees() -> Vec<u8> {
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x02\0".to_vec();
        exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0]);
        exif.extend_from_slice(&[0x25, 0x88, 4, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        exif.extend_from_slice(b"GPS-SECRET");
        let segment = |marqueur: u8, donnees: &[u8]| {
            let mut octets = vec![0xFF, marqueur];
            octets.extend_from_slice(
                &u16::try_from(donnees.len() + 2)
                    .expect("taille")
                    .to_be_bytes(),
            );
            octets.extend_from_slice(donnees);
            octets
        };
        let mut image = vec![0xFF, 0xD8];
        image.extend(segment(0xE0, b"JFIF\0"));
        image.extend(segment(0xE1, &exif));
        image.extend(segment(0xFE, b"commentaire prive"));
        image.extend(segment(0xDB, &[0; 8]));
        image.extend(segment(0xDA, &[1, 1, 0]));
        image.extend_from_slice(&[1, 2, 3, 0xFF, 0x00, 4, 0xFF, 0xD9]);
        image.extend_from_slice(b"PK\x03\x04fichier accole");
        image
    }

    #[test]
    fn une_photo_perd_sa_position_mais_garde_son_orientation() {
        let propre = nettoyer(TypeFichier::Jpeg, &jpeg_avec_metadonnees()).expect("JPEG valide");
        let contient = |motif: &[u8]| propre.windows(motif.len()).any(|f| f == motif);
        assert!(!contient(b"GPS-SECRET") && !contient(b"commentaire prive"));
        assert!(!contient(b"fichier accole"));
        assert!(contient(b"JFIF"));
        assert!(propre.ends_with(&[4, 0xFF, 0xD9]));
        let debut_exif = propre
            .windows(6)
            .position(|f| f == b"Exif\0\0")
            .expect("EXIF réduit");
        assert_eq!(orientation_exif(&propre[debut_exif..]), Some(6));
        assert_eq!(
            nettoyer(TypeFichier::Jpeg, &propre).as_deref(),
            Some(propre.as_slice()),
            "un second passage ne change rien"
        );
    }

    fn png(blocs: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut image = SIGNATURE_PNG.to_vec();
        for (nom, donnees) in blocs {
            image.extend_from_slice(&u32::try_from(donnees.len()).expect("taille").to_be_bytes());
            image.extend_from_slice(*nom);
            image.extend_from_slice(donnees);
            image.extend_from_slice(&[0; 4]);
        }
        image
    }

    #[test]
    fn un_png_perd_ses_textes_et_les_donnees_accolees() {
        let mut image = png(&[
            (b"IHDR", &[0; 13]),
            (b"tEXt", b"Author\0Nom prive"),
            (b"IDAT", &[1, 2, 3]),
            (b"IEND", &[]),
        ]);
        image.extend_from_slice(b"MZ programme");
        let propre = nettoyer(TypeFichier::Png, &image).expect("PNG valide");
        assert_eq!(
            propre,
            png(&[(b"IHDR", &[0; 13]), (b"IDAT", &[1, 2, 3]), (b"IEND", &[])])
        );
    }

    #[test]
    fn un_fichier_tronque_ou_malforme_est_refuse_sans_panique() {
        assert!(nettoyer(TypeFichier::Pdf, b"%PDF-1.7 sans fin").is_none());
        assert!(nettoyer(TypeFichier::Pdf, b"%PDF-1.7\n%%EOF\n").is_some());
        let entier = jpeg_avec_metadonnees();
        for taille in 0..entier.len() - 25 {
            let _ = nettoyer(TypeFichier::Jpeg, &entier[..taille]);
        }
        assert!(nettoyer(TypeFichier::Jpeg, &entier[..40]).is_none());
        let image = png(&[(b"IHDR", &[0; 13]), (b"IDAT", &[1; 50]), (b"IEND", &[])]);
        for taille in 0..image.len() {
            assert!(
                nettoyer(TypeFichier::Png, &image[..taille]).is_none(),
                "{taille}"
            );
        }
        let mut geant = SIGNATURE_PNG.to_vec();
        geant.extend_from_slice(&[0xFF; 32]);
        assert!(nettoyer(TypeFichier::Png, &geant).is_none());
    }
}
