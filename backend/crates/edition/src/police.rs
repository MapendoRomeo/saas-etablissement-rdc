//! Polices standard du format PDF : codage, mesure et retour à la ligne.
//!
//! Helvetica fait partie des polices que tout lecteur PDF fournit. Ne pas
//! l'incorporer garde des fichiers de quelques kilo-octets. Les largeurs sont
//! aussi écrites dans le document : la mesure faite ici est donc celle du
//! rendu, même si le lecteur remplace Helvetica par une police équivalente.

use crate::Style;

/// Premier code décrit par les tables de largeurs.
pub(crate) const PREMIER_CODE: u8 = 32;

/// Hauteur des capitales et descente d'Helvetica, en millièmes de cadratin.
pub(crate) const CAPITALES: f64 = 718.0;

#[rustfmt::skip]
static REGULIER: [u16; 224] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, 0,
    556, 0, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0,
    0, 222, 222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 0, 500, 667,
    278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333,
    400, 584, 333, 333, 333, 556, 537, 278, 333, 333, 365, 556, 834, 834, 834, 611,
    667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611,
    556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500,
];

#[rustfmt::skip]
static GRAS: [u16; 224] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611,
    975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556,
    333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611,
    611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584, 0,
    556, 0, 278, 556, 500, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0,
    0, 278, 278, 500, 500, 350, 556, 1000, 333, 1000, 556, 333, 944, 0, 500, 667,
    278, 333, 556, 556, 556, 556, 280, 556, 333, 737, 370, 556, 584, 333, 737, 333,
    400, 584, 333, 333, 333, 611, 556, 278, 333, 333, 365, 556, 834, 834, 834, 611,
    722, 722, 722, 722, 722, 722, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611,
    556, 556, 556, 556, 556, 556, 889, 556, 556, 556, 556, 556, 278, 278, 278, 278,
    611, 611, 611, 611, 611, 611, 611, 584, 611, 611, 611, 611, 611, 556, 611, 556,
];

/// Une des quatre variantes d'Helvetica.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Police {
    pub gras: bool,
    pub italique: bool,
}

impl Police {
    pub(crate) const TOUTES: [Self; 4] = [
        Self {
            gras: false,
            italique: false,
        },
        Self {
            gras: true,
            italique: false,
        },
        Self {
            gras: false,
            italique: true,
        },
        Self {
            gras: true,
            italique: true,
        },
    ];

    pub(crate) fn rang(self) -> usize {
        usize::from(self.gras) + 2 * usize::from(self.italique)
    }

    pub(crate) fn nom_pdf(self) -> &'static [u8] {
        [
            &b"Helvetica"[..],
            b"Helvetica-Bold",
            b"Helvetica-Oblique",
            b"Helvetica-BoldOblique",
        ][self.rang()]
    }

    pub(crate) fn ressource(self) -> &'static [u8] {
        [&b"F1"[..], b"F2", b"F3", b"F4"][self.rang()]
    }

    pub(crate) fn largeurs(self) -> &'static [u16; 224] {
        if self.gras { &GRAS } else { &REGULIER }
    }

    /// Largeur en points d'un texte déjà codé.
    pub(crate) fn mesurer(self, octets: &[u8], taille: f64) -> f64 {
        let largeurs = self.largeurs();
        let milliemes: u32 = octets
            .iter()
            .map(|octet| {
                octet
                    .checked_sub(PREMIER_CODE)
                    .map_or(0, |rang| u32::from(largeurs[usize::from(rang)]))
            })
            .sum();
        f64::from(milliemes) * taille / 1000.0
    }
}

/// Code un texte en Windows-1252, qui couvre tout le français (y compris œ, «,
/// », —, €). Un caractère absent est remplacé par sa lettre de base si elle
/// existe, sinon par « ? » : rien ne disparaît en silence.
pub(crate) fn coder(texte: &str) -> Vec<u8> {
    let mut octets: Vec<u8> = Vec::with_capacity(texte.len());
    for caractere in texte.chars() {
        // Accent combinant (texte non normalisé) : on compose avec la lettre.
        if let '\u{0300}'..='\u{036F}' = caractere {
            if let Some(dernier) = octets.last_mut()
                && let Some(compose) = composer(*dernier, caractere)
            {
                *dernier = compose;
            }
            continue;
        }
        match windows_1252(caractere) {
            Some(octet) => octets.push(octet),
            None => octets.extend_from_slice(repli(caractere)),
        }
    }
    octets
}

fn windows_1252(caractere: char) -> Option<u8> {
    let code = u32::from(caractere);
    match caractere {
        '\n' | ' '..='~' | '\u{A0}'..='\u{FF}' => u8::try_from(code).ok(),
        '€' => Some(0x80),
        '‚' => Some(0x82),
        'ƒ' => Some(0x83),
        '„' => Some(0x84),
        '…' => Some(0x85),
        '†' => Some(0x86),
        '‡' => Some(0x87),
        'ˆ' => Some(0x88),
        '‰' => Some(0x89),
        'Š' => Some(0x8A),
        '‹' => Some(0x8B),
        'Œ' => Some(0x8C),
        'Ž' => Some(0x8E),
        '‘' => Some(0x91),
        '’' => Some(0x92),
        '“' => Some(0x93),
        '”' => Some(0x94),
        '•' => Some(0x95),
        // Le signe moins typographique n'existe pas dans ce codage.
        '–' | '−' => Some(0x96),
        '—' => Some(0x97),
        '˜' => Some(0x98),
        '™' => Some(0x99),
        'š' => Some(0x9A),
        '›' => Some(0x9B),
        'œ' => Some(0x9C),
        'ž' => Some(0x9E),
        'Ÿ' => Some(0x9F),
        // Espaces fines insécables des nombres français.
        '\u{202F}' | '\u{2007}' | '\u{2009}' => Some(0xA0),
        '\u{2010}' | '\u{2011}' => Some(b'-'),
        '\t' => Some(b' '),
        _ => None,
    }
}

fn repli(caractere: char) -> &'static [u8] {
    match caractere {
        'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ' | 'ả' => b"a",
        'Ā' | 'Ă' | 'Ą' | 'Ǎ' | 'Ạ' | 'Ả' => b"A",
        'ɓ' | 'ḅ' => b"b",
        'Ɓ' => b"B",
        'ć' | 'č' | 'ĉ' | 'ċ' => b"c",
        'Ć' | 'Č' | 'Ĉ' | 'Ċ' => b"C",
        'ď' | 'đ' | 'ɗ' | 'ḍ' => b"d",
        'Ď' | 'Đ' | 'Ɗ' => b"D",
        'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ' | 'ẽ' | 'ɛ' | 'ǝ' => b"e",
        'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' | 'Ẹ' | 'Ẽ' | 'Ɛ' | 'Ǝ' => b"E",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' | 'ǧ' => b"g",
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' | 'Ǧ' => b"G",
        'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ị' => b"i",
        'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'Ǐ' | 'Ị' => b"I",
        'ķ' | 'ǩ' => b"k",
        'Ķ' | 'Ǩ' => b"K",
        'ĺ' | 'ļ' | 'ľ' | 'ł' => b"l",
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ł' => b"L",
        'ń' | 'ņ' | 'ň' | 'ǹ' | 'ŋ' | 'ɲ' => b"n",
        'Ń' | 'Ņ' | 'Ň' | 'Ǹ' | 'Ŋ' | 'Ɲ' => b"N",
        'ō' | 'ŏ' | 'ő' | 'ǒ' | 'ọ' | 'ɔ' => b"o",
        'Ō' | 'Ŏ' | 'Ő' | 'Ǒ' | 'Ọ' | 'Ɔ' => b"O",
        'ŕ' | 'ŗ' | 'ř' => b"r",
        'Ŕ' | 'Ŗ' | 'Ř' => b"R",
        'ś' | 'ŝ' | 'ş' | 'ș' | 'ṣ' => b"s",
        'Ś' | 'Ŝ' | 'Ş' | 'Ș' | 'Ṣ' => b"S",
        'ţ' | 'ť' | 'ț' => b"t",
        'Ţ' | 'Ť' | 'Ț' => b"T",
        'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ǔ' | 'ụ' => b"u",
        'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'Ǔ' | 'Ụ' => b"U",
        'ŵ' => b"w",
        'Ŵ' => b"W",
        'ŷ' => b"y",
        'Ŷ' => b"Y",
        'ź' | 'ż' => b"z",
        'Ź' | 'Ż' => b"Z",
        '→' => b"->",
        '≤' => b"<=",
        '≥' => b">=",
        '\u{200B}'..='\u{200F}' | '\u{FEFF}' | '\r' => b"",
        _ => b"?",
    }
}

fn composer(base: u8, accent: char) -> Option<u8> {
    let rang = match accent {
        '\u{0300}' => 0,
        '\u{0301}' => 1,
        '\u{0302}' => 2,
        '\u{0308}' => 3,
        '\u{0327}' => {
            return [(b'c', 0xE7), (b'C', 0xC7)]
                .iter()
                .find(|p| p.0 == base)
                .map(|p| p.1);
        }
        '\u{0303}' => {
            return [(b'n', 0xF1), (b'N', 0xD1), (b'a', 0xE3), (b'o', 0xF5)]
                .iter()
                .find(|p| p.0 == base)
                .map(|p| p.1);
        }
        _ => return None,
    };
    let formes: [u8; 4] = match base {
        b'a' => [0xE0, 0xE1, 0xE2, 0xE4],
        b'e' => [0xE8, 0xE9, 0xEA, 0xEB],
        b'i' => [0xEC, 0xED, 0xEE, 0xEF],
        b'o' => [0xF2, 0xF3, 0xF4, 0xF6],
        b'u' => [0xF9, 0xFA, 0xFB, 0xFC],
        b'A' => [0xC0, 0xC1, 0xC2, 0xC4],
        b'E' => [0xC8, 0xC9, 0xCA, 0xCB],
        b'I' => [0xCC, 0xCD, 0xCE, 0xCF],
        b'O' => [0xD2, 0xD3, 0xD4, 0xD6],
        b'U' => [0xD9, 0xDA, 0xDB, 0xDC],
        _ => return None,
    };
    Some(formes[rang])
}

/// Découpe un texte codé en lignes qui tiennent dans `largeur` points. Coupe
/// aux espaces et après un trait d'union ou une barre, sauf dans une date ou un
/// numéro (« 02/09/2019 », « REC-2026-00102 »), qui passe entier à la ligne ; un
/// mot trop long est coupé au caractère plutôt que de déborder.
pub(crate) fn couper(octets: &[u8], style: &Style, largeur: f64) -> Vec<Vec<u8>> {
    let police = style.police();
    let mesurer = |ligne: &[u8]| police.mesurer(ligne, style.taille);
    let mut lignes = Vec::new();
    for paragraphe in octets.split(|octet| *octet == b'\n') {
        let mut ligne: Vec<u8> = Vec::new();
        for mot in paragraphe
            .split(|octet| *octet == b' ')
            .filter(|mot| !mot.is_empty())
        {
            let entier = mot.iter().any(u8::is_ascii_digit) && mesurer(mot) <= largeur;
            let mut premier = true;
            for morceau in mot.split_inclusive(|octet| !entier && matches!(octet, b'-' | b'/')) {
                let separation = usize::from(premier && !ligne.is_empty());
                premier = false;
                let mut essai = ligne.clone();
                essai.extend(std::iter::repeat_n(b' ', separation));
                essai.extend_from_slice(morceau);
                if mesurer(&essai) <= largeur {
                    ligne = essai;
                    continue;
                }
                if !ligne.is_empty() {
                    lignes.push(std::mem::take(&mut ligne));
                }
                for octet in morceau {
                    ligne.push(*octet);
                    if ligne.len() > 1 && mesurer(&ligne) > largeur {
                        let reste = ligne.split_off(ligne.len() - 1);
                        lignes.push(std::mem::replace(&mut ligne, reste));
                    }
                }
            }
        }
        lignes.push(ligne);
    }
    lignes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tout_le_francais_est_code_sans_perte() {
        let octets = coder("àâäçéèêëîïôöùûüÿœæ ÀÂÄÇÉÈÊËÎÏÔÖÙÛÜŸŒÆ «»’…–— € n° 1er");
        assert!(!octets.contains(&b'?'));
        assert_eq!(coder("é€œ"), [0xE9, 0x80, 0x9C]);
        // Espace fine insécable des milliers, signe moins typographique.
        assert_eq!(coder("−1\u{202F}250"), [0x96, b'1', 0xA0, b'2', b'5', b'0']);
    }

    #[test]
    fn un_texte_decompose_ou_hors_codage_reste_lisible() {
        assert_eq!(coder("Ele\u{0300}ve"), coder("Elève"));
        assert_eq!(coder("Mbǎ Ŋgɔ"), b"Mba Ngo");
        assert_eq!(coder("学"), b"?");
    }

    #[test]
    fn les_largeurs_sont_celles_dhelvetica() {
        // B 667, u 556, l 222, l 222, e 556, t 278, i 222, n 556.
        let normal = Style::corps().taille(10.0);
        assert!((normal.police().mesurer(&coder("Bulletin"), 10.0) - 32.79).abs() < 0.001);
        let gras = normal.gras();
        assert!((gras.police().mesurer(&coder("Bulletin"), 10.0) - 36.67).abs() < 0.001);
    }

    #[test]
    fn aucune_ligne_ne_depasse_et_aucun_mot_ne_disparait() {
        let style = Style::corps();
        let texte = "Éducation à la citoyenneté — sciences physiques et chimie/biologie, \
                     anticonstitutionnellement-exceptionnellement";
        for largeur in [30.0, 47.0, 90.0, 250.0] {
            let lignes = couper(&coder(texte), &style, largeur);
            for ligne in &lignes {
                assert!(style.police().mesurer(ligne, style.taille) <= largeur);
            }
            let sans_espace = |octets: Vec<u8>| -> Vec<u8> {
                octets.into_iter().filter(|octet| *octet != b' ').collect()
            };
            assert_eq!(sans_espace(lignes.concat()), sans_espace(coder(texte)));
        }
    }

    #[test]
    fn une_date_ou_un_numero_passe_entier_a_la_ligne() {
        let style = Style::corps();
        let assez = |texte: &str| style.police().mesurer(&coder(texte), style.taille) + 0.1;
        assert_eq!(
            couper(b"Depuis le 02/09/2019", &style, assez("Depuis le 02/")),
            [b"Depuis le".to_vec(), b"02/09/2019".to_vec()]
        );
        assert_eq!(
            couper(b"Recu REC-2026-00102", &style, assez("REC-2026-00102")),
            [b"Recu".to_vec(), b"REC-2026-00102".to_vec()]
        );
        // Un nom se coupe toujours après son trait d'union.
        assert_eq!(
            couper(b"Ecole Notre-Dame", &style, assez("Ecole Notre-")),
            [b"Ecole Notre-".to_vec(), b"Dame".to_vec()]
        );
    }

    #[test]
    fn un_retour_explicite_et_un_texte_vide_gardent_leur_ligne() {
        let style = Style::corps();
        assert_eq!(
            couper(b"a\n\nb", &style, 100.0),
            [b"a".to_vec(), vec![], b"b".to_vec()]
        );
        assert_eq!(couper(b"", &style, 100.0).len(), 1);
    }
}
