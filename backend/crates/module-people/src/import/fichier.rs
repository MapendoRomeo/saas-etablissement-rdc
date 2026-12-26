//! Lecture d'un fichier d'élèves, Excel ou CSV, en un tableau de textes.
//!
//! Le fichier vient de l'extérieur : sa taille, ses colonnes et ses lignes sont bornées
//! avant d'être gardées, et rien de ce qu'il contient n'est calculé ni suivi.

use socle::ErreurApi;

use super::classeur;

/// Ce qui tient, une fois écrit en base 64, dans le corps d'une requête (1 Mio).
pub const OCTETS_MAX: usize = 750 * 1024;
pub const COLONNES_MAX: usize = 60;
/// Élèves par fichier. Au-delà, l'école en dépose deux.
pub const LIGNES_MAX: usize = 2_000;
/// Titres, lignes vides et notes au-dessus du tableau.
const MARGE: usize = 50;
/// Une cellule plus longue est coupée ici : tout champ refuse déjà un texte moins long.
const TEXTE_MAX: usize = 500;

/// Une ligne du fichier : son numéro, celui que montre un tableur, et ses cellules.
#[derive(Debug, PartialEq, Eq)]
pub struct Rangee {
    pub numero: i32,
    pub cellules: Vec<String>,
}

/// Une feuille d'un classeur, ou tout un CSV, dont le nom est vide.
#[derive(Debug, Default)]
pub struct Feuille {
    pub nom: String,
    pub rangees: Vec<Rangee>,
}

impl Feuille {
    /// Garde une ligne, sauf vide. `numero` commence à un.
    pub fn ajouter(&mut self, numero: usize, mut cellules: Vec<String>) -> Result<(), ErreurApi> {
        while cellules.last().is_some_and(String::is_empty) {
            cellules.pop();
        }
        if cellules.is_empty() {
            return Ok(());
        }
        if cellules.len() > COLONNES_MAX {
            return Err(ErreurApi::regle(
                "IMPORT_FILE_TOO_LARGE",
                format!(
                    "Ce fichier a plus de {COLONNES_MAX} colonnes. Gardez seulement celles du modèle."
                ),
            ));
        }
        if self.rangees.len() >= LIGNES_MAX + MARGE {
            return Err(trop_de_lignes());
        }
        self.rangees.push(Rangee {
            numero: i32::try_from(numero).unwrap_or(i32::MAX),
            cellules,
        });
        Ok(())
    }
}

pub fn trop_de_lignes() -> ErreurApi {
    ErreurApi::regle(
        "IMPORT_FILE_TOO_LARGE",
        "Ce fichier compte plus de 2 000 élèves. Partagez-le en plusieurs fichiers.",
    )
}

pub fn illisible(message: &'static str) -> ErreurApi {
    ErreurApi::regle("IMPORT_FILE_UNREADABLE", message)
}

/// Lit le fichier d'après son contenu : son nom et son type annoncé ne prouvent rien.
pub fn lire(octets: &[u8]) -> Result<Vec<Feuille>, ErreurApi> {
    if octets.is_empty() {
        return Err(illisible("Ce fichier est vide."));
    }
    if octets.len() > OCTETS_MAX {
        return Err(ErreurApi::regle(
            "IMPORT_FILE_TOO_LARGE",
            format!(
                "Ce fichier pèse {} Ko : {} Ko au plus. Gardez seulement la feuille des élèves, sans image.",
                octets.len().div_ceil(1024),
                OCTETS_MAX / 1024
            ),
        ));
    }
    match octets {
        [b'P', b'K', ..] => classeur::lire(octets),
        // Ancien format d'Excel ; un classeur protégé par un mot de passe prend le même.
        [0xD0, 0xCF, 0x11, 0xE0, ..] => Err(illisible(
            "Ce fichier est un ancien classeur Excel, ou il est protégé par un mot de passe. Ouvrez-le, puis enregistrez-le au format « Classeur Excel (.xlsx) », sans mot de passe.",
        )),
        _ => {
            let texte = decoder(octets).ok_or_else(|| {
                illisible(
                    "Les accents de ce fichier ne se lisent pas. Enregistrez-le au format « Classeur Excel (.xlsx) » ou « CSV UTF-8 », puis réessayez.",
                )
            })?;
            Ok(vec![lire_csv(&texte)?])
        }
    }
}

/// Le tableur dit rarement comment il a écrit les accents : UTF-8 si le texte en est,
/// sinon l'encodage de Windows, celui d'Excel en français. `None` : ni l'un ni l'autre.
fn decoder(octets: &[u8]) -> Option<String> {
    let paires = |reste: &[u8], unir: fn([u8; 2]) -> u16| {
        let unites: Vec<u16> = reste
            .chunks_exact(2)
            .map(|paire| unir([paire[0], paire[1]]))
            .collect();
        String::from_utf16_lossy(&unites)
    };
    Some(match octets {
        [0xEF, 0xBB, 0xBF, reste @ ..] => String::from_utf8_lossy(reste).into_owned(),
        [0xFF, 0xFE, reste @ ..] => paires(reste, u16::from_le_bytes),
        [0xFE, 0xFF, reste @ ..] => paires(reste, u16::from_be_bytes),
        _ => match std::str::from_utf8(octets) {
            Ok(texte) => texte.to_string(),
            // Lus à la mode de Windows, « Hélène » et « Élodie » perdraient des lettres sans
            // que rien ne le dise. Un octet nul : ce n'est pas un texte, `lire_csv` le dit.
            Err(_) if octets.iter().any(|o| autre_encodage(*o)) && !octets.contains(&0) => {
                return None;
            }
            Err(_) => octets.iter().map(|octet| windows_1252(*octet)).collect(),
        },
    })
}

/// Lettres accentuées de « CSV (MS-DOS) » et de « CSV (Macintosh) », que l'encodage de
/// Windows emploie pour des signes qu'une liste d'élèves ne porte pas.
fn autre_encodage(octet: u8) -> bool {
    matches!(octet, 0x81..=0x83 | 0x87..=0x89 | 0x8D..=0x90 | 0x9D)
}

/// Les trente-deux caractères que Windows ajoute au Latin-1.
const WINDOWS: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

fn windows_1252(octet: u8) -> char {
    match octet {
        0x80..=0x9F => WINDOWS[usize::from(octet - 0x80)],
        _ => char::from(octet),
    }
}

/// Le séparateur est celui qui revient le plus en tête de fichier, hors guillemets.
fn separateur(texte: &str) -> char {
    let mut comptes = [(';', 0_usize), (',', 0), ('\t', 0)];
    let mut cite = false;
    let mut lignes = 0;
    for caractere in texte.chars() {
        match caractere {
            '"' => cite = !cite,
            '\n' if !cite => {
                lignes += 1;
                if lignes == 20 {
                    break;
                }
            }
            autre if !cite => {
                if let Some((_, nombre)) = comptes.iter_mut().find(|(c, _)| *c == autre) {
                    *nombre += 1;
                }
            }
            _ => {}
        }
    }
    // À égalité, le premier : le point-virgule d'Excel en français.
    let mut meilleur = comptes[0];
    for candidat in comptes {
        if candidat.1 > meilleur.1 {
            meilleur = candidat;
        }
    }
    meilleur.0
}

fn lire_csv(texte: &str) -> Result<Feuille, ErreurApi> {
    if texte.contains('\0') {
        return Err(illisible(
            "Ce fichier n'est ni un classeur Excel ni un fichier CSV. Repartez du modèle.",
        ));
    }
    let separateur = separateur(texte);
    let mut feuille = Feuille::default();
    let (mut cellules, mut cellule) = (Vec::new(), String::new());
    let mut numero = 1;
    // Un guillemet n'ouvre une citation qu'en début de cellule : « Jean "Junior" » se lit
    // tel quel.
    let mut cite = false;
    let mut suite = texte.chars().peekable();
    while let Some(caractere) = suite.next() {
        match caractere {
            '"' if cite && suite.peek() == Some(&'"') => {
                suite.next();
                cellule.push('"');
            }
            '"' if cite => cite = false,
            autre if cite => cellule.push(autre),
            '"' if cellule.is_empty() => cite = true,
            '\r' if suite.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                cellules.push(nettoyer(&std::mem::take(&mut cellule)));
                feuille.ajouter(numero, std::mem::take(&mut cellules))?;
                numero += 1;
            }
            autre if autre == separateur => {
                cellules.push(nettoyer(&std::mem::take(&mut cellule)));
            }
            autre => cellule.push(autre),
        }
    }
    if cite {
        return Err(ErreurApi::regle(
            "IMPORT_FILE_UNREADABLE",
            format!("Un guillemet ouvert à la ligne {numero} n'est jamais refermé. Corrigez-la."),
        ));
    }
    cellules.push(nettoyer(&cellule));
    feuille.ajouter(numero, cellules)?;
    Ok(feuille)
}

/// Texte d'une cellule sur une ligne, sans espaces en trop ni signe invisible. Un tiret
/// seul veut dire « rien ».
pub fn nettoyer(brut: &str) -> String {
    let texte: String = brut
        .chars()
        .filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}'))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let texte = texte.split_whitespace().collect::<Vec<_>>().join(" ");
    if texte.chars().all(|c| "-–—/._".contains(c)) {
        return String::new();
    }
    // Un tableur garde un texte tel quel derrière une apostrophe : '+243…, '0812….
    let texte = match texte.strip_prefix('\'') {
        Some(reste) if reste.starts_with(['=', '+', '-', '@']) => reste,
        _ => &texte,
    };
    texte.chars().take(TEXTE_MAX).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(octets: &[u8]) -> Vec<(i32, Vec<String>)> {
        lire(octets)
            .expect("lecture")
            .into_iter()
            .flat_map(|feuille| feuille.rangees)
            .map(|rangee| (rangee.numero, rangee.cellules))
            .collect()
    }

    fn code(octets: &[u8]) -> String {
        lire(octets).expect_err("refus").code().to_string()
    }

    #[test]
    fn le_separateur_et_l_encodage_se_reconnaissent() {
        let attendu = vec![
            (1, vec!["Nom".to_string(), "Prénom".to_string()]),
            (
                2,
                vec!["N'Sele".to_string(), "Élodie, dite Lola".to_string()],
            ),
        ];
        let utf8 = "Nom;Prénom\r\nN'Sele;Élodie, dite Lola\r\n";
        assert_eq!(csv(utf8.as_bytes()), attendu);
        assert_eq!(csv(format!("\u{FEFF}{utf8}").as_bytes()), attendu);
        let windows: Vec<u8> = utf8.chars().map(|c| c as u8).collect();
        assert!(std::str::from_utf8(&windows).is_err());
        assert_eq!(csv(&windows), attendu);
        let utf16: Vec<u8> = "\u{FEFF}Nom\tPrénom\nN'Sele\tÉlodie, dite Lola"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(csv(&utf16), attendu);
        let virgules = "Nom,Prénom\nN'Sele,\"Élodie, dite Lola\"\n";
        assert_eq!(csv(virgules.as_bytes()), attendu);
        // « Élodie » de « CSV (MS-DOS) », « Hélène » de « CSV (Macintosh) ».
        for illisible in [&b"Nom;Note\n\x90lodie;x"[..], b"Nom;Note\nH\x8El\x8Fne;x"] {
            assert_eq!(code(illisible), "IMPORT_FILE_UNREADABLE");
        }
        assert_eq!(windows_1252(0x9C), 'œ');
        assert_eq!(windows_1252(0x92), '’');
    }

    #[test]
    fn les_lignes_vides_ne_decalent_pas_les_numeros() {
        assert_eq!(
            csv(b"Nom;Note\n\n;;\nKabila;\"dit \"\"Zo\"\"\nle grand\"\nMbuyi;x"),
            vec![
                (1, vec!["Nom".into(), "Note".into()]),
                (4, vec!["Kabila".into(), "dit \"Zo\" le grand".into()]),
                (5, vec!["Mbuyi".into(), "x".into()]),
            ]
        );
    }

    #[test]
    fn une_cellule_se_nettoie_sans_perdre_son_sens() {
        for (brut, attendu) in [
            ("  Kabila\u{A0}\u{202F} Aline ", "Kabila Aline"),
            ("-", ""),
            (" — ", ""),
            ("'+243 812 345 678", "+243 812 345 678"),
            ("'0812", "'0812"),
            ("N'Goma", "N'Goma"),
            ("\u{200B}M\u{FEFF}", "M"),
        ] {
            assert_eq!(nettoyer(brut), attendu, "{brut:?}");
        }
        assert_eq!(nettoyer(&"a".repeat(9_000)).len(), TEXTE_MAX);
    }

    #[test]
    fn un_fichier_hors_limites_est_refuse_avec_une_phrase() {
        let large = "a;".repeat(1_000) + "b";
        assert_eq!(code(large.as_bytes()), "IMPORT_FILE_TOO_LARGE");
        let long = "a;b\n".repeat(LIGNES_MAX + MARGE + 1);
        assert_eq!(code(long.as_bytes()), "IMPORT_FILE_TOO_LARGE");
        assert_eq!(code(&vec![b'a'; OCTETS_MAX + 1]), "IMPORT_FILE_TOO_LARGE");
        assert_eq!(code(b""), "IMPORT_FILE_UNREADABLE");
        assert_eq!(code(b"a\0b"), "IMPORT_FILE_UNREADABLE");
        assert_eq!(code(b"a;\"b\nc;d"), "IMPORT_FILE_UNREADABLE");
        assert_eq!(code(&[0xD0, 0xCF, 0x11, 0xE0, 1]), "IMPORT_FILE_UNREADABLE");
        assert_eq!(code(b"PK\x03\x04tronque"), "IMPORT_FILE_UNREADABLE");
    }
}
