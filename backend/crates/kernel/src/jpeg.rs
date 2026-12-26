//! Réécriture d'un JPEG segment par segment, sans décoder l'image (ITU-T T.81,
//! annexe B).

/// Recopie une image en confiant chaque segment à `ecrire`, qui l'ajoute tel quel,
/// le réduit ou l'ignore ; les pixels se recopient. Tout s'arrête à la marque de fin
/// de l'image : la vidéo d'une photo animée ou une seconde photo, collées derrière,
/// ne suivent pas. `None` si le fichier est endommagé ou coupé.
pub fn reecrire(
    contenu: &[u8],
    mut ecrire: impl FnMut(u8, &[u8], &mut Vec<u8>),
) -> Option<Vec<u8>> {
    if !contenu.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut sortie = Vec::with_capacity(contenu.len());
    sortie.extend_from_slice(&contenu[..2]);
    let mut position = 2;
    let mut pixels = false;
    loop {
        let &[0xFF, marque] = contenu.get(position..position + 2)? else {
            return None;
        };
        match marque {
            // Octet de bourrage, admis avant une marque.
            0xFF => {
                position += 1;
                continue;
            }
            0xD9 => {
                sortie.extend_from_slice(&[0xFF, 0xD9]);
                return pixels.then_some(sortie);
            }
            0x00 | 0x01 | 0xD0..=0xD8 => return None,
            _ => {}
        }
        let taille = u16::from_be_bytes([*contenu.get(position + 2)?, *contenu.get(position + 3)?]);
        if taille < 2 {
            return None;
        }
        let mut fin = position + 2 + usize::from(taille);
        let segment = contenu.get(position..fin)?;
        if marque == 0xDA {
            // Dans les pixels, FF est suivi de 00 ou d'une marque de reprise. Une
            // image progressive a plusieurs passages, séparés par des tables.
            pixels = true;
            fin += contenu[fin..].windows(2).position(|paire| {
                paire[0] == 0xFF && !matches!(paire[1], 0x00 | 0xD0..=0xD7 | 0xFF)
            })?;
            sortie.extend_from_slice(&contenu[position..fin]);
        } else {
            ecrire(marque, segment, &mut sortie);
        }
        position = fin;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(marque: u8, donnees: &[u8]) -> Vec<u8> {
        let taille = u16::try_from(donnees.len() + 2).expect("segment court");
        [&[0xFF, marque], &taille.to_be_bytes()[..], donnees].concat()
    }

    /// Image progressive : deux passages, et une table entre les deux.
    fn progressive() -> Vec<u8> {
        [
            vec![0xFF, 0xD8],
            segment(0xE1, b"Exif\0\0ici"),
            segment(0xDA, &[1]),
            vec![7, 0xFF, 0x00, 8, 0xFF, 0xD3, 9],
            segment(0xC4, &[0xFF, 0xD9]),
            segment(0xDA, &[2]),
            vec![10, 11, 0xFF, 0xD9],
        ]
        .concat()
    }

    fn tout(marque: u8, segment: &[u8], sortie: &mut Vec<u8>) {
        if marque != 0xE1 {
            sortie.extend_from_slice(segment);
        }
    }

    #[test]
    fn une_image_progressive_garde_tous_ses_passages() {
        let entiere = progressive();
        let propre = reecrire(&entiere, tout).expect("image entière");
        let exif = segment(0xE1, b"Exif\0\0ici").len();
        assert_eq!(propre.len(), entiere.len() - exif);
        assert!(propre.ends_with(&[10, 11, 0xFF, 0xD9]));
        assert_eq!(reecrire(&propre, tout).as_deref(), Some(&propre[..]));
    }

    #[test]
    fn rien_de_ce_qui_suit_l_image_n_est_garde() {
        let seule = reecrire(&progressive(), tout).expect("image");
        let suivie = [progressive(), progressive(), b"ftypmp42".to_vec()].concat();
        assert_eq!(reecrire(&suivie, tout), Some(seule));
    }

    #[test]
    fn une_image_coupee_ou_sans_pixels_est_refusee() {
        let entiere = progressive();
        for taille in 0..entiere.len() {
            assert_eq!(reecrire(&entiere[..taille], tout), None, "{taille} octets");
        }
        assert_eq!(reecrire(&[0xFF, 0xD8, 0xFF, 0xD9], tout), None);
        assert_eq!(reecrire(b"\x89PNG", tout), None);
    }
}
