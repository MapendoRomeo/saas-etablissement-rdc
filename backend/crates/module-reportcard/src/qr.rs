//! Code QR d'une adresse (ISO/IEC 18004) : mode octet, correction M, versions 1 à 9.
//! Une feuille pliée, tachée ou photocopiée se lit encore : 15 % du code peut manquer.

/// Versions 1 à 9 : octets de correction par bloc, puis nombre et taille des blocs.
const BLOCS: [(usize, &[usize]); 9] = [
    (10, &[16]),
    (16, &[28]),
    (26, &[44]),
    (18, &[32, 32]),
    (24, &[43, 43]),
    (16, &[27, 27, 27, 27]),
    (18, &[31, 31, 31, 31]),
    (22, &[38, 38, 39, 39]),
    (22, &[36, 36, 36, 37, 37]),
];
/// Centres des motifs d'alignement, par version.
const ALIGNEMENTS: [&[usize]; 9] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
];

/// Carré de modules noirs ou blancs, sans la marge blanche à laisser autour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeQr {
    cote: usize,
    noirs: Vec<bool>,
}

impl CodeQr {
    /// `None` : le texte dépasse 180 octets.
    pub fn nouveau(texte: &str) -> Option<Self> {
        (0..8)
            .filter_map(|masque| Self::avec_masque(texte, masque))
            .min_by_key(Self::penalite)
    }

    fn avec_masque(texte: &str, masque: u8) -> Option<Self> {
        // Mode et longueur prennent douze bits.
        let version = BLOCS
            .iter()
            .position(|(_, blocs)| texte.len() + 2 <= blocs.iter().sum::<usize>())?;
        let bits = entrelacer(version, &donnees(texte.as_bytes(), version));
        let (mut code, reserves) = motifs(version);
        code.remplir(&reserves, &bits, masque);
        code.ecrire_format(masque);
        Some(code)
    }

    pub fn cote(&self) -> usize {
        self.cote
    }

    pub fn noir(&self, ligne: usize, colonne: usize) -> bool {
        self.noirs[ligne * self.cote + colonne]
    }

    fn poser(&mut self, ligne: usize, colonne: usize, noir: bool) {
        self.noirs[ligne * self.cote + colonne] = noir;
    }

    /// Place les bits en zigzag, de droite à gauche, en sautant les motifs fixes.
    fn remplir(&mut self, reserves: &Self, bits: &[bool], masque: u8) {
        let mut suivants = bits.iter().copied();
        let mut colonne = self.cote - 1;
        let mut monte = true;
        loop {
            for rang in 0..self.cote {
                let ligne = if monte { self.cote - 1 - rang } else { rang };
                for colonne in [colonne, colonne - 1] {
                    if !reserves.noir(ligne, colonne) {
                        // Les derniers modules n'ont pas de donnée : ils valent zéro.
                        let bit = suivants.next().unwrap_or(false);
                        self.poser(ligne, colonne, bit != masquer(masque, ligne, colonne));
                    }
                }
            }
            monte = !monte;
            colonne = match colonne {
                // La colonne 6 porte la synchronisation.
                8 => 5,
                1 => return,
                autre => autre - 2,
            };
        }
    }

    /// Niveau de correction et masque, écrits deux fois.
    fn ecrire_format(&mut self, masque: u8) {
        // Le niveau M s'écrit 00.
        let donnee = u32::from(masque);
        let bits = ((donnee << 10) | reste(donnee << 10, 0x537)) ^ 0x5412;
        for rang in 0..15 {
            let noir = bits >> rang & 1 == 1;
            let (ligne, colonne) = match rang {
                0..6 => (rang, 8),
                6 => (7, 8),
                7 => (8, 8),
                8 => (8, 7),
                _ => (8, 14 - rang),
            };
            self.poser(ligne, colonne, noir);
            if rang < 8 {
                self.poser(8, self.cote - 1 - rang, noir);
            } else {
                self.poser(self.cote - 15 + rang, 8, noir);
            }
        }
        self.poser(self.cote - 8, 8, true);
    }

    /// Défauts qui gênent la lecture : aplats, faux repères, déséquilibre.
    fn penalite(&self) -> usize {
        const REPERE: [bool; 7] = [true, false, true, true, true, false, true];
        let cote = self.cote;
        let mut total = 0;
        for en_ligne in [true, false] {
            for rang in 0..cote {
                let suite: Vec<bool> = (0..cote)
                    .map(|i| {
                        if en_ligne {
                            self.noir(rang, i)
                        } else {
                            self.noir(i, rang)
                        }
                    })
                    .collect();
                total += suite
                    .chunk_by(|a, b| a == b)
                    .filter(|aplat| aplat.len() >= 5)
                    .map(|aplat| aplat.len() - 2)
                    .sum::<usize>();
                for debut in 0..=cote - 7 {
                    let clair = |i: usize| suite.get(i).is_none_or(|noir| !noir);
                    let avant = debut >= 4 && (debut - 4..debut).all(clair);
                    if suite[debut..debut + 7] == REPERE
                        && (avant || (debut + 7..debut + 11).all(clair))
                    {
                        total += 40;
                    }
                }
            }
        }
        for ligne in 0..cote - 1 {
            for colonne in 0..cote - 1 {
                let noir = self.noir(ligne, colonne);
                if self.noir(ligne, colonne + 1) == noir
                    && self.noir(ligne + 1, colonne) == noir
                    && self.noir(ligne + 1, colonne + 1) == noir
                {
                    total += 3;
                }
            }
        }
        let noirs = self.noirs.iter().filter(|noir| **noir).count();
        let part = noirs * 100 / (cote * cote);
        total + part.abs_diff(50) / 5 * 10
    }
}

fn masquer(masque: u8, ligne: usize, colonne: usize) -> bool {
    let (l, c) = (ligne, colonne);
    let valeur = match masque {
        0 => (l + c) % 2,
        1 => l % 2,
        2 => c % 3,
        3 => (l + c) % 3,
        4 => (l / 2 + c / 3) % 2,
        5 => l * c % 2 + l * c % 3,
        6 => (l * c % 2 + l * c % 3) % 2,
        _ => ((l + c) % 2 + l * c % 3) % 2,
    };
    valeur == 0
}

/// Reste d'une division de polynômes sur deux éléments, pour les codes BCH.
fn reste(mut dividende: u32, diviseur: u32) -> u32 {
    while dividende.leading_zeros() <= diviseur.leading_zeros() {
        dividende ^= diviseur << (diviseur.leading_zeros() - dividende.leading_zeros());
    }
    dividende
}

/// Repères, synchronisation et alignements ; le second code marque leurs places.
fn motifs(version: usize) -> (CodeQr, CodeQr) {
    let cote = 21 + 4 * version;
    let vierge = CodeQr {
        cote,
        noirs: vec![false; cote * cote],
    };
    let (mut code, mut reserves) = (vierge.clone(), vierge);
    for i in 0..cote {
        for (ligne, colonne) in [(6, i), (i, 6)] {
            code.poser(ligne, colonne, i % 2 == 0);
            reserves.poser(ligne, colonne, true);
        }
    }
    // Trois repères, leur marge et la place du format.
    for (haut, gauche) in [(0, 0), (0, cote - 7), (cote - 7, 0)] {
        for l in 0..9 {
            for c in 0..9 {
                let (ligne, colonne) = (haut + l, gauche + c);
                let (Some(ligne), Some(colonne)) = (ligne.checked_sub(1), colonne.checked_sub(1))
                else {
                    continue;
                };
                if ligne < cote && colonne < cote {
                    let distance = l.abs_diff(4).max(c.abs_diff(4));
                    code.poser(ligne, colonne, distance != 2 && distance != 4);
                    reserves.poser(ligne, colonne, true);
                }
            }
        }
    }
    for i in 0..9 {
        reserves.poser(8, i, true);
        reserves.poser(i, 8, true);
    }
    for i in cote - 8..cote {
        reserves.poser(8, i, true);
        reserves.poser(i, 8, true);
    }
    let centres = ALIGNEMENTS[version];
    let dernier = centres.last().copied().unwrap_or_default();
    for &ligne in centres {
        for &colonne in centres {
            // Trois coins portent déjà un repère.
            if matches!((ligne, colonne), (6, 6))
                || (ligne, colonne) == (6, dernier)
                || (ligne, colonne) == (dernier, 6)
            {
                continue;
            }
            for l in 0..5_usize {
                for c in 0..5_usize {
                    let distance = l.abs_diff(2).max(c.abs_diff(2));
                    code.poser(ligne + l - 2, colonne + c - 2, distance != 1);
                    reserves.poser(ligne + l - 2, colonne + c - 2, true);
                }
            }
        }
    }
    if version >= 6 {
        let numero = u32::try_from(version + 1).unwrap_or_default();
        let bits = (numero << 12) | reste(numero << 12, 0x1F25);
        for rang in 0..18 {
            let (long, court) = (rang / 3, cote - 11 + rang % 3);
            for (ligne, colonne) in [(long, court), (court, long)] {
                code.poser(ligne, colonne, bits >> rang & 1 == 1);
                reserves.poser(ligne, colonne, true);
            }
        }
    }
    (code, reserves)
}

/// Mode octet, longueur, texte, fin, puis remplissage jusqu'à la capacité.
fn donnees(texte: &[u8], version: usize) -> Vec<u8> {
    let capacite: usize = BLOCS[version].1.iter().sum();
    let longueur = u8::try_from(texte.len()).unwrap_or(u8::MAX);
    let mut octets = vec![0x40 | longueur >> 4, longueur << 4];
    for octet in texte {
        if let Some(dernier) = octets.last_mut() {
            *dernier |= octet >> 4;
        }
        octets.push(octet << 4);
    }
    let remplissage = [0xEC, 0x11].into_iter().cycle();
    let manque = capacite - octets.len();
    octets.extend(remplissage.take(manque));
    octets
}

/// Produit dans le corps à 256 éléments du QR (polynôme 0x11D).
fn multiplier(a: u8, b: u8) -> u8 {
    let mut produit = 0;
    for bit in (0..8).rev() {
        let debordement = produit & 0x80 != 0;
        produit <<= 1;
        if debordement {
            produit ^= 0x1D;
        }
        if b >> bit & 1 == 1 {
            produit ^= a;
        }
    }
    produit
}

/// Octets de correction de Reed-Solomon d'un bloc.
fn corriger(bloc: &[u8], nombre: usize) -> Vec<u8> {
    let mut generateur = vec![0_u8; nombre];
    generateur[nombre - 1] = 1;
    let mut racine = 1;
    for _ in 0..nombre {
        for i in 0..nombre {
            let suivant = generateur.get(i + 1).copied().unwrap_or_default();
            generateur[i] = multiplier(generateur[i], racine) ^ suivant;
        }
        racine = multiplier(racine, 2);
    }
    let mut correction = vec![0_u8; nombre];
    for octet in bloc {
        let facteur = octet ^ correction[0];
        correction.rotate_left(1);
        correction[nombre - 1] = 0;
        for (reste, coefficient) in correction.iter_mut().zip(&generateur) {
            *reste ^= multiplier(*coefficient, facteur);
        }
    }
    correction
}

/// Mélange les blocs : une tache n'abîme qu'un peu de chacun.
fn entrelacer(version: usize, donnees: &[u8]) -> Vec<bool> {
    let (nombre, tailles) = BLOCS[version];
    let mut reste = donnees;
    let blocs: Vec<&[u8]> = tailles
        .iter()
        .map(|taille| {
            let (bloc, suite) = reste.split_at(*taille);
            reste = suite;
            bloc
        })
        .collect();
    let corrections: Vec<Vec<u8>> = blocs.iter().map(|bloc| corriger(bloc, nombre)).collect();
    let plus_long = tailles.iter().max().copied().unwrap_or_default();
    let lus = (0..plus_long).flat_map(|i| blocs.iter().filter_map(move |bloc| bloc.get(i)));
    let corriges = (0..nombre).flat_map(|i| corrections.iter().map(move |bloc| &bloc[i]));
    lus.chain(corriges)
        .flat_map(|octet| (0..8).rev().map(move |bit| octet >> bit & 1 == 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes dessinés par une autre bibliothèque (`qrcode-generator`, celle du site),
    /// une ligne de modules par nombre hexadécimal.
    #[test]
    fn le_code_est_celui_que_lisent_les_telephones() {
        let references: [(&str, u8, &[&str]); 2] = [
            (
                "https://ecole.example/verifier/0f8fad5bd9cb469fa16570867728950e",
                1,
                &[
                    "1fd066b17f",
                    "1049b29041",
                    "17586cfd5d",
                    "17445fdd5d",
                    "174edd445d",
                    "1051d0d141",
                    "1fd555557f",
                    "e879100",
                    "1466deb625",
                    "15b7d496cb",
                    "106212de59",
                    "787b077a0",
                    "ac9531361",
                    "1c14bb3b6b",
                    "166b23ff4f",
                    "12064877f8",
                    "1ce48be4c1",
                    "138b414ec7",
                    "f6b2d2ae5",
                    "7104707e8",
                    "11c7e0236a",
                    "1f1462b643",
                    "4f97e2acf",
                    "e2d57b539",
                    "6cb7c96c3",
                    "2285496c9",
                    "18ef1adf19",
                    "606b073cb",
                    "1fd11713f8",
                    "13be2111",
                    "1fd133ed51",
                    "104aea5313",
                    "1744abf3f3",
                    "1740014893",
                    "175f29a8b7",
                    "1042875350",
                    "1fd5b033e1",
                ],
            ),
            (
                "https://bulletins.bulletins.bulletins.bulletins.bulletins.bulletins.bulletins.bulletins.example/verifier/0f8fad5bd9cb469fa16570867728950e",
                2,
                &[
                    "1fcb6f1fca17f",
                    "1046ede107f41",
                    "1756b71d9435d",
                    "175b1c246fa5d",
                    "1757f3fcd385d",
                    "1056194425441",
                    "1fd555555557f",
                    "15ab47f2c00",
                    "17c3d9fceb57c",
                    "f2eeec8d3aea",
                    "135185a70f717",
                    "1809ec2fd4c18",
                    "1df2c2d6e372d",
                    "162de089c384a",
                    "f4e6e3eb4c37",
                    "f18a0f2bf1",
                    "d716936c5b6c",
                    "1a02aa00682e0",
                    "1c558e1667d2b",
                    "30c8e03f8eb3",
                    "bedf978e7144",
                    "13acda50f98f2",
                    "7faf8ffbc7f3",
                    "d1ca2c79c110",
                    "1f5bafd46375e",
                    "1f186246d1b14",
                    "bf6d17c3edff",
                    "143593a958000",
                    "1d74ac702bffe",
                    "1d35ab97e1208",
                    "1474b5792f6df",
                    "1d0be71eba92b",
                    "bd0eb410de94",
                    "6af383fa93a2",
                    "1b414cd154f69",
                    "1144a97d6d21",
                    "6cd7fcc4f217",
                    "1e1946bfe39e4",
                    "8d556402f4cb",
                    "e39c62d94933",
                    "1c59097c4fbfc",
                    "1c8ec4f1918",
                    "1fc9e2d40655d",
                    "105905c736d12",
                    "175b4e7ceb5f5",
                    "175028ccd39f1",
                    "175ceab70f6e8",
                    "104d4c3c7e0c9",
                    "1fdc4932c9287",
                ],
            ),
        ];
        for (texte, masque, lignes) in references {
            let code = CodeQr::avec_masque(texte, masque).expect("texte admis");
            assert_eq!(code.cote(), lignes.len(), "{texte}");
            for (ligne, attendue) in lignes.iter().enumerate() {
                let attendue = u64::from_str_radix(attendue, 16).expect("ligne");
                let obtenue = (0..code.cote()).fold(0, |bits, colonne| {
                    bits << 1 | u64::from(code.noir(ligne, colonne))
                });
                assert_eq!(obtenue, attendue, "ligne {ligne} de {texte}");
            }
        }
    }

    #[test]
    fn le_masque_retenu_est_le_moins_genant_et_un_texte_trop_long_est_refuse() {
        let texte = "https://ecole.example/verifier/0f8fad5bd9cb469fa16570867728950e";
        let retenu = CodeQr::nouveau(texte).expect("texte admis");
        for masque in 0..8 {
            let autre = CodeQr::avec_masque(texte, masque).expect("texte admis");
            assert!(retenu.penalite() <= autre.penalite());
        }
        assert!(CodeQr::nouveau(&"a".repeat(180)).is_some());
        assert_eq!(CodeQr::nouveau(&"a".repeat(181)), None);
    }
}
