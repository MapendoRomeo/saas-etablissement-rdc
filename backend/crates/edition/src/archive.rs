//! Archive ZIP écrite au fil de l'eau : seul le contenu compressé reste en
//! mémoire. Les dates sont fixes, donc les mêmes fichiers donnent les mêmes
//! octets. Sans ZIP64 : 65 535 fichiers et 4 Gio au plus.

use std::fmt;

use crc32fast::Hasher;
use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, compress_to_output, create_comp_flags_from_zip_params,
};

/// Le meilleur rapport entre la taille et le temps pour du texte.
const NIVEAU: i32 = 6;
/// Sans en-tête zlib, comme l'exige le format ZIP.
const DEFLATE_BRUT: i32 = -15;
const TAMPON: usize = 64 * 1024;
/// Version 2.0, noms en UTF-8, 1er janvier 1980 ; au milieu, la méthode.
const fn commun(methode: u8) -> [u8; 10] {
    [20, 0, 0, 0x08, methode, 0, 0, 0, 0x21, 0]
}
const DEFLATE: u8 = 8;
const TEL_QUEL: u8 = 0;

struct Entree {
    nom: String,
    methode: u8,
    /// Somme de contrôle, taille compressée puis taille réelle.
    mesures: [u32; 3],
    position: u32,
}

#[derive(Default)]
pub struct Archive {
    octets: Vec<u8>,
    entrees: Vec<Entree>,
    ouvert: Option<Ouvert>,
}

/// Texte en cours de compression.
struct Texte {
    tampon: String,
    somme: Hasher,
    taille: u32,
    compresseur: Box<CompressorOxide>,
}

/// Fichier commencé par [`Archive::ouvrir`].
struct Ouvert {
    nom: String,
    position: usize,
    texte: Texte,
}

/// Contenu d'un fichier de l'archive, compressé à mesure qu'il est écrit.
pub struct Contenu<'a> {
    sortie: &'a mut Vec<u8>,
    texte: Texte,
}

impl fmt::Write for Contenu<'_> {
    fn write_str(&mut self, texte: &str) -> fmt::Result {
        self.texte.ecrire(self.sortie, texte);
        Ok(())
    }
}

impl Texte {
    fn nouveau() -> Self {
        let drapeaux = create_comp_flags_from_zip_params(NIVEAU, DEFLATE_BRUT, 0);
        Self {
            tampon: String::with_capacity(TAMPON + 1024),
            somme: Hasher::new(),
            taille: 0,
            compresseur: Box::new(CompressorOxide::new(drapeaux)),
        }
    }

    fn ecrire(&mut self, sortie: &mut Vec<u8>, texte: &str) {
        self.tampon.push_str(texte);
        if self.tampon.len() >= TAMPON {
            self.compresser(sortie, TDEFLFlush::None);
        }
    }

    /// Somme de contrôle et taille réelle.
    fn finir(mut self, sortie: &mut Vec<u8>) -> (u32, u32) {
        self.compresser(sortie, TDEFLFlush::Finish);
        (self.somme.finalize(), self.taille)
    }

    fn compresser(&mut self, sortie: &mut Vec<u8>, fin: TDEFLFlush) {
        let octets = self.tampon.as_bytes();
        self.somme.update(octets);
        self.taille = self.taille.saturating_add(borne(octets.len()));
        compress_to_output(&mut self.compresseur, octets, fin, |bloc| {
            sortie.extend_from_slice(bloc);
            true
        });
        self.tampon.clear();
    }
}

impl Archive {
    pub fn nouvelle() -> Self {
        Self::default()
    }

    /// Ajoute un fichier ; `ecrire` y verse son texte.
    pub fn fichier(&mut self, nom: &str, ecrire: impl FnOnce(&mut Contenu<'_>) -> fmt::Result) {
        self.fermer();
        let position = self.commencer(nom, DEFLATE);
        let mut contenu = Contenu {
            sortie: &mut self.octets,
            texte: Texte::nouveau(),
        };
        // Écrire dans une chaîne ne peut pas échouer.
        let _ = ecrire(&mut contenu);
        let (somme, taille) = contenu.texte.finir(&mut self.octets);
        self.conclure(nom.to_string(), DEFLATE, position, somme, taille);
    }

    /// Commence un fichier dont le texte arrive par morceaux ([`Archive::ecrire`]), par
    /// exemple d'une base lue peu à peu. Ferme le précédent.
    pub fn ouvrir(&mut self, nom: &str) {
        self.fermer();
        let position = self.commencer(nom, DEFLATE);
        self.ouvert = Some(Ouvert {
            nom: nom.to_string(),
            position,
            texte: Texte::nouveau(),
        });
    }

    /// Ajoute au fichier ouvert ; sans effet s'il n'y en a pas.
    pub fn ecrire(&mut self, texte: &str) {
        if let Some(ouvert) = &mut self.ouvert {
            ouvert.texte.ecrire(&mut self.octets, texte);
        }
    }

    pub fn fermer(&mut self) {
        if let Some(Ouvert {
            nom,
            position,
            texte,
        }) = self.ouvert.take()
        {
            let (somme, taille) = texte.finir(&mut self.octets);
            self.conclure(nom, DEFLATE, position, somme, taille);
        }
    }

    /// Joint un fichier déjà compressé (photo, PDF), tel quel.
    pub fn joindre(&mut self, nom: &str, contenu: &[u8]) {
        self.fermer();
        let position = self.commencer(nom, TEL_QUEL);
        self.octets.extend_from_slice(contenu);
        let somme = crc32fast::hash(contenu);
        self.conclure(
            nom.to_string(),
            TEL_QUEL,
            position,
            somme,
            borne(contenu.len()),
        );
    }

    /// Octets déjà écrits.
    pub fn taille(&self) -> usize {
        self.octets.len()
    }

    /// Fichiers terminés.
    pub fn fichiers(&self) -> usize {
        self.entrees.len()
    }

    /// En-tête d'un fichier, sans ses mesures ; rend sa position.
    fn commencer(&mut self, nom: &str, methode: u8) -> usize {
        let position = self.octets.len();
        self.octets.extend_from_slice(b"PK\x03\x04");
        self.octets.extend_from_slice(&commun(methode));
        self.octets.extend_from_slice(&[0; 12]);
        self.octets.extend_from_slice(&court(nom.len()));
        self.octets.extend_from_slice(&[0; 2]);
        self.octets.extend_from_slice(nom.as_bytes());
        position
    }

    /// Les mesures ne sont connues qu'à la fin : elles s'écrivent dans l'en-tête.
    fn conclure(&mut self, nom: String, methode: u8, position: usize, somme: u32, taille: u32) {
        let debut = position + 30 + nom.len();
        let mesures = [somme, borne(self.octets.len() - debut), taille];
        self.octets[position + 14..position + 26].copy_from_slice(&suite(&mesures));
        self.entrees.push(Entree {
            nom,
            methode,
            mesures,
            position: borne(position),
        });
    }

    pub fn terminer(mut self) -> Vec<u8> {
        self.fermer();
        let debut = self.octets.len();
        for entree in &self.entrees {
            self.octets.extend_from_slice(b"PK\x01\x02\x14\x00");
            self.octets.extend_from_slice(&commun(entree.methode));
            self.octets.extend_from_slice(&suite(&entree.mesures));
            self.octets.extend_from_slice(&court(entree.nom.len()));
            // Ni champ supplémentaire, ni commentaire, ni attribut.
            self.octets.extend_from_slice(&[0; 12]);
            self.octets
                .extend_from_slice(&entree.position.to_le_bytes());
            self.octets.extend_from_slice(entree.nom.as_bytes());
        }
        let fin = self.octets.len();
        self.octets.extend_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
        self.octets.extend_from_slice(&court(self.entrees.len()));
        self.octets.extend_from_slice(&court(self.entrees.len()));
        self.octets
            .extend_from_slice(&suite(&[borne(fin - debut), borne(debut)]));
        self.octets.extend_from_slice(&[0; 2]);
        self.octets
    }
}

fn borne(taille: usize) -> u32 {
    u32::try_from(taille).unwrap_or(u32::MAX)
}

fn court(nombre: usize) -> [u8; 2] {
    u16::try_from(nombre).unwrap_or(u16::MAX).to_le_bytes()
}

fn suite(nombres: &[u32]) -> Vec<u8> {
    nombres.iter().flat_map(|n| n.to_le_bytes()).collect()
}
