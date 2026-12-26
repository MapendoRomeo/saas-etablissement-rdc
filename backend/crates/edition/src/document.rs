//! Document, pages et primitives de dessin.

use chrono::{DateTime, Datelike as _, Timelike as _, Utc};
use pdf_writer::types::FontFlags;
use pdf_writer::{Content, Filter, Finish as _, Name, Pdf, Rect, Ref, Str, TextStr};

use crate::police::{CAPITALES, PREMIER_CODE, Police, coder, couper};
use crate::{Alignement, Format, Image, Marges, Style};

/// Points par millimètre.
const PT: f64 = 72.0 / 25.4;
/// Hauteur réservée au pied de page, en millimètres.
const HAUTEUR_PIED: f64 = 7.0;
/// Hauteur réservée au rappel d'en-tête des pages suivantes.
const HAUTEUR_RAPPEL: f64 = 8.0;

/// Arrondit au centième de point (0,004 mm) : un fichier plus court et des
/// octets indépendants des derniers bits du calcul.
fn pt(valeur: f64) -> f32 {
    ((valeur * 100.0).round() / 100.0) as f32
}

pub(crate) fn compresser(octets: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(octets, 8)
}

/// Trait et fond d'un rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cadre {
    /// Épaisseur du trait en points ; aucun trait si absent.
    pub trait_pt: Option<f64>,
    /// Gris du fond, de 0 (noir) à 1 (blanc) ; aucun fond si absent.
    pub fond: Option<f64>,
}

/// Référence d'une image ajoutée au document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdImage(usize);

/// Bloc de texte placé à côté d'autres blocs, voir [`Document::colonnes`].
#[derive(Clone, Debug)]
pub struct Bloc {
    part: f64,
    lignes: Vec<(String, Style)>,
}

impl Bloc {
    /// `part` : largeur relative du bloc (2.0 est deux fois plus large que 1.0).
    #[must_use]
    pub fn nouveau(part: f64) -> Self {
        Self {
            part: part.max(0.0),
            lignes: Vec::new(),
        }
    }

    #[must_use]
    pub fn ligne(mut self, texte: impl Into<String>, style: Style) -> Self {
        self.lignes.push((texte.into(), style));
        self
    }
}

#[derive(Clone, Default)]
struct Section {
    pied: Option<String>,
    rappel: Option<(String, String)>,
    filigrane: Option<String>,
}

struct Page {
    contenu: Content,
    section: usize,
}

/// Document PDF en cours de composition.
///
/// Le texte s'écoule de haut en bas ; une page s'ajoute quand la place manque.
/// Toutes les mesures sont en millimètres depuis le coin supérieur gauche.
pub struct Document {
    format: Format,
    marges: Marges,
    titre: String,
    auteur: String,
    sujet: String,
    cree_le: Option<DateTime<Utc>>,
    proprietes: Vec<(String, String)>,
    pages: Vec<Page>,
    sections: Vec<Section>,
    images: Vec<Image>,
    /// Position courante.
    y: f64,
    /// Début du contenu sur la page courante.
    debut: f64,
}

impl Document {
    #[must_use]
    pub fn nouveau(format: Format, marges: Marges) -> Self {
        Self {
            format,
            marges,
            titre: String::new(),
            auteur: String::new(),
            sujet: String::new(),
            cree_le: None,
            proprietes: Vec::new(),
            pages: vec![Page {
                contenu: Content::new(),
                section: 0,
            }],
            sections: vec![Section::default()],
            images: Vec::new(),
            y: marges.haut,
            debut: marges.haut,
        }
    }

    // ----- Métadonnées -----

    /// Titre affiché par le lecteur PDF.
    pub fn titre(&mut self, titre: impl Into<String>) -> &mut Self {
        self.titre = titre.into();
        self
    }

    /// Établissement émetteur.
    pub fn auteur(&mut self, auteur: impl Into<String>) -> &mut Self {
        self.auteur = auteur.into();
        self
    }

    pub fn sujet(&mut self, sujet: impl Into<String>) -> &mut Self {
        self.sujet = sujet.into();
        self
    }

    /// Date d'émission enregistrée dans le fichier. Passe la date **des
    /// données** (émission, publication), jamais l'heure courante : le même
    /// document doit redonner les mêmes octets.
    pub fn cree_le(&mut self, date: DateTime<Utc>) -> &mut Self {
        self.cree_le = Some(date);
        self
    }

    /// Propriété personnalisée (`Reference`, `Empreinte`…), clé en ASCII.
    pub fn propriete(&mut self, cle: impl Into<String>, valeur: impl Into<String>) -> &mut Self {
        self.proprietes.push((cle.into(), valeur.into()));
        self
    }

    // ----- Habillage des pages -----

    /// Pied de page : ce texte à gauche, « Page 1/3 » à droite.
    pub fn pied(&mut self, texte: impl Into<String>) -> &mut Self {
        self.section_courante().pied = Some(texte.into());
        self
    }

    /// Rappel écrit en haut des pages suivantes (établissement à gauche, objet
    /// du document à droite).
    pub fn rappel(&mut self, gauche: impl Into<String>, droite: impl Into<String>) -> &mut Self {
        self.section_courante().rappel = Some((gauche.into(), droite.into()));
        self
    }

    /// Mention diagonale en gris clair sous le contenu de chaque page :
    /// `BROUILLON`, `ANNULÉ`, `DUPLICATA`.
    pub fn filigrane(&mut self, texte: impl Into<String>) -> &mut Self {
        self.section_courante().filigrane = Some(texte.into());
        self
    }

    fn section_courante(&mut self) -> &mut Section {
        let dernier = self.sections.len() - 1;
        &mut self.sections[dernier]
    }

    /// Commence un nouveau document dans le même fichier : page neuve,
    /// pagination qui repart de 1, pied, rappel et filigrane à redéfinir.
    /// Sert à imprimer d'un coup les bulletins ou les reçus d'une classe.
    pub fn nouvelle_section(&mut self) {
        let vierge = self.pages.len() == 1 && self.y <= self.debut;
        self.sections.push(Section::default());
        if vierge {
            self.pages[0].section = self.sections.len() - 1;
        } else {
            self.ajouter_page();
        }
    }

    // ----- Position -----

    /// Largeur utile en millimètres.
    #[must_use]
    pub fn largeur(&self) -> f64 {
        self.format.dimensions().0 - self.marges.gauche - self.marges.droite
    }

    /// Abscisse de la marge de gauche.
    #[must_use]
    pub fn gauche(&self) -> f64 {
        self.marges.gauche
    }

    /// Ordonnée courante.
    #[must_use]
    pub fn position(&self) -> f64 {
        self.y
    }

    /// Déplace la position courante, par exemple après des [`Self::texte_dans`].
    pub fn aller_a(&mut self, y: f64) {
        self.y = y;
    }

    fn bas(&self) -> f64 {
        let section = &self.sections[self.sections.len() - 1];
        let pied = if section.pied.is_some() {
            HAUTEUR_PIED
        } else {
            0.0
        };
        self.format.dimensions().1 - self.marges.bas - pied
    }

    /// Hauteur libre jusqu'au pied de page.
    #[must_use]
    pub fn reste(&self) -> f64 {
        self.bas() - self.y
    }

    /// Vrai tant que rien n'a été écrit sur la page courante.
    #[must_use]
    pub fn en_haut_de_page(&self) -> bool {
        self.y <= self.debut + 0.001
    }

    /// Nombre de pages déjà commencées.
    #[must_use]
    pub fn nombre_de_pages(&self) -> usize {
        self.pages.len()
    }

    pub fn espace(&mut self, mm: f64) {
        self.y += mm;
    }

    pub fn saut_de_page(&mut self) {
        self.ajouter_page();
    }

    fn ajouter_page(&mut self) {
        let section = self.sections.len() - 1;
        let suite = self
            .pages
            .last()
            .is_some_and(|page| page.section == section);
        self.pages.push(Page {
            contenu: Content::new(),
            section,
        });
        let rappel = suite && self.sections[section].rappel.is_some();
        self.debut = self.marges.haut + if rappel { HAUTEUR_RAPPEL } else { 0.0 };
        self.y = self.debut;
    }

    /// Passe à la page suivante s'il reste moins de `hauteur` millimètres :
    /// garde ensemble un bloc de signatures, un total et sa légende.
    pub fn reserver(&mut self, hauteur: f64) -> bool {
        if self.reste() + 0.001 >= hauteur || self.en_haut_de_page() {
            return false;
        }
        self.ajouter_page();
        true
    }

    // ----- Texte -----

    /// Largeur exacte d'un texte sur une ligne, en millimètres.
    #[must_use]
    pub fn mesurer(texte: &str, style: &Style) -> f64 {
        style.police().mesurer(&coder(texte), style.taille) / PT
    }

    /// Hauteur qu'occuperait un texte dans une largeur donnée.
    #[must_use]
    pub fn hauteur(texte: &str, style: &Style, largeur: f64) -> f64 {
        let lignes = couper(&coder(texte), style, largeur * PT).len();
        lignes as f64 * hauteur_ligne(style)
    }

    /// Écrit un texte sur toute la largeur utile, avec retour à la ligne et
    /// saut de page si nécessaire. `\n` force un retour à la ligne.
    pub fn paragraphe(&mut self, texte: &str, style: &Style) {
        let hauteur = hauteur_ligne(style);
        for ligne in couper(&coder(texte), style, self.largeur() * PT) {
            self.reserver(hauteur);
            let (x, y, largeur) = (self.marges.gauche, self.y, self.largeur());
            self.ecrire_ligne(x, y, largeur, &ligne, style);
            self.y += hauteur;
        }
    }

    /// Écrit un texte dans une zone libre, sans déplacer la position courante.
    /// Rend la hauteur occupée.
    pub fn texte_dans(&mut self, x: f64, y: f64, largeur: f64, texte: &str, style: &Style) -> f64 {
        let hauteur = hauteur_ligne(style);
        let lignes = couper(&coder(texte), style, largeur * PT);
        for (rang, ligne) in lignes.iter().enumerate() {
            self.ecrire_ligne(x, y + rang as f64 * hauteur, largeur, ligne, style);
        }
        lignes.len() as f64 * hauteur
    }

    /// Place des blocs côte à côte, séparés par `gouttiere` millimètres.
    pub fn colonnes(&mut self, gouttiere: f64, blocs: &[Bloc]) {
        let parts: f64 = blocs.iter().map(|bloc| bloc.part).sum();
        if blocs.is_empty() || parts <= 0.0 {
            return;
        }
        let utile = self.largeur() - gouttiere * (blocs.len() - 1) as f64;
        let largeur = |bloc: &Bloc| utile * bloc.part / parts;
        let hauteur = blocs
            .iter()
            .map(|bloc| {
                bloc.lignes
                    .iter()
                    .map(|(texte, style)| Self::hauteur(texte, style, largeur(bloc)))
                    .sum()
            })
            .fold(0.0, f64::max);
        self.reserver(hauteur);
        let mut x = self.marges.gauche;
        for bloc in blocs {
            let mut y = self.y;
            for (texte, style) in &bloc.lignes {
                y += self.texte_dans(x, y, largeur(bloc), texte, style);
            }
            x += largeur(bloc) + gouttiere;
        }
        self.y += hauteur;
    }

    /// Comme [`Self::colonnes`], à droite d'un logo s'il y en a un : en-tête commun
    /// à tous les documents de l'école. Le logo garde ses proportions dans
    /// `largeur_max` × 18 mm, et la suite part sous le plus haut des deux.
    pub fn colonnes_avec_logo(
        &mut self,
        logo: Option<IdImage>,
        largeur_max: f64,
        gouttiere: f64,
        mut blocs: Vec<Bloc>,
    ) {
        const HAUTEUR_MAX: f64 = 18.0;
        let mut bas = self.y;
        if let Some(logo) = logo {
            let (largeur, hauteur) =
                self.poser_image(logo, self.marges.gauche, bas, largeur_max, HAUTEUR_MAX);
            // Un bloc vide, large comme le logo, décale les autres.
            let parts: f64 = blocs.iter().map(|bloc| bloc.part).sum();
            let reste = self.largeur() - gouttiere * blocs.len() as f64 - largeur;
            blocs.insert(0, Bloc::nouveau(largeur * parts / reste));
            bas += hauteur;
        }
        self.colonnes(gouttiere, &blocs);
        self.y = self.y.max(bas);
    }

    /// Grille de couples libellé et valeur, remplie ligne par ligne :
    /// libellés en gris, valeurs en gras, alignées dans chaque colonne.
    pub fn champs(&mut self, nombre_de_colonnes: usize, champs: &[(&str, &str)], style: &Style) {
        const GOUTTIERE: f64 = 6.0;
        const ECART: f64 = 2.0;
        let colonnes = nombre_de_colonnes.max(1);
        let libelle = Style {
            gras: false,
            gris: 0.35,
            alignement: Alignement::Gauche,
            ..*style
        };
        let valeur = Style {
            gras: true,
            alignement: Alignement::Gauche,
            ..*style
        };
        let largeur = (self.largeur() - GOUTTIERE * (colonnes - 1) as f64) / colonnes as f64;
        let retraits: Vec<f64> = (0..colonnes)
            .map(|colonne| {
                champs
                    .iter()
                    .skip(colonne)
                    .step_by(colonnes)
                    .map(|(texte, _)| Self::mesurer(texte, &libelle))
                    .fold(0.0, f64::max)
                    .min(largeur * 0.6)
                    + ECART
            })
            .collect();
        for rangee in champs.chunks(colonnes) {
            let hauteur = rangee
                .iter()
                .zip(&retraits)
                .map(|((_, texte), retrait)| Self::hauteur(texte, &valeur, largeur - retrait))
                .fold(hauteur_ligne(style), f64::max);
            self.reserver(hauteur);
            let y = self.y;
            for (rang, ((nom, texte), retrait)) in rangee.iter().zip(&retraits).enumerate() {
                let x = self.marges.gauche + rang as f64 * (largeur + GOUTTIERE);
                self.texte_dans(x, y, retrait - ECART + 0.1, nom, &libelle);
                self.texte_dans(x + retrait, y, largeur - retrait, texte, &valeur);
            }
            self.y += hauteur;
        }
    }

    pub(crate) fn ecrire_ligne(
        &mut self,
        x: f64,
        y: f64,
        largeur: f64,
        octets: &[u8],
        style: &Style,
    ) {
        if octets.is_empty() {
            return;
        }
        let decalage = largeur * PT - style.police().mesurer(octets, style.taille);
        let x = x * PT
            + match style.alignement {
                Alignement::Gauche => 0.0,
                Alignement::Centre => decalage / 2.0,
                Alignement::Droite => decalage,
            };
        let base = ligne_de_base(y, style);
        let y = self.format.dimensions().1 * PT - base * PT;
        poser_texte(self.contenu(), x, y, octets, style);
    }

    // ----- Traits, fonds, images -----

    /// Filet horizontal sur toute la largeur utile, à la position courante.
    pub fn filet(&mut self, epaisseur_pt: f64) {
        let (x, y) = (self.marges.gauche, self.y);
        self.segment((x, y), (x + self.largeur(), y), epaisseur_pt, 0.0);
    }

    /// Trait d'un point à un autre.
    pub fn segment(&mut self, de: (f64, f64), vers: (f64, f64), epaisseur_pt: f64, gris: f64) {
        let hauteur = self.format.dimensions().1;
        let contenu = self.contenu();
        contenu
            .set_line_width(pt(epaisseur_pt))
            .set_stroke_gray(pt(gris));
        contenu.move_to(pt(de.0 * PT), pt((hauteur - de.1) * PT));
        contenu
            .line_to(pt(vers.0 * PT), pt((hauteur - vers.1) * PT))
            .stroke();
    }

    /// Rectangle dont (`x`, `y`) est le coin supérieur gauche.
    pub fn rectangle(&mut self, x: f64, y: f64, largeur: f64, hauteur: f64, cadre: Cadre) {
        let page = self.format.dimensions().1;
        let zone = [
            pt(x * PT),
            pt((page - y - hauteur) * PT),
            pt(largeur * PT),
            pt(hauteur * PT),
        ];
        let contenu = self.contenu();
        if let Some(fond) = cadre.fond {
            contenu.set_fill_gray(pt(fond));
            contenu
                .rect(zone[0], zone[1], zone[2], zone[3])
                .fill_nonzero();
        }
        if let Some(epaisseur) = cadre.trait_pt {
            contenu.set_line_width(pt(epaisseur)).set_stroke_gray(0.0);
            contenu.rect(zone[0], zone[1], zone[2], zone[3]).stroke();
        }
    }

    /// Encadre ce que `contenu` écrit, avec `marge` millimètres d'air. Le bloc
    /// doit tenir sur une page : appelle [`Self::reserver`] avant.
    pub fn encadrer(&mut self, marge: f64, contenu: impl FnOnce(&mut Self)) {
        let depart = self.y;
        let page = self.pages.len();
        self.marges.gauche += marge;
        self.marges.droite += marge;
        self.y += marge;
        contenu(self);
        self.y += marge;
        self.marges.gauche -= marge;
        self.marges.droite -= marge;
        let haut = if self.pages.len() == page {
            depart
        } else {
            self.debut
        };
        let (x, largeur, hauteur) = (self.marges.gauche, self.largeur(), self.y - haut);
        self.rectangle(
            x,
            haut,
            largeur,
            hauteur,
            Cadre {
                trait_pt: Some(0.6),
                fond: None,
            },
        );
    }

    /// Enregistre une image une seule fois, quel que soit le nombre de poses.
    pub fn ajouter_image(&mut self, image: Image) -> IdImage {
        self.images.push(image);
        IdImage(self.images.len() - 1)
    }

    /// Place une image dans une zone sans la déformer, calée en haut à gauche.
    /// Rend la largeur et la hauteur occupées.
    pub fn poser_image(
        &mut self,
        id: IdImage,
        x: f64,
        y: f64,
        largeur_max: f64,
        hauteur_max: f64,
    ) -> (f64, f64) {
        let image = &self.images[id.0];
        let (largeur, hauteur) = (f64::from(image.largeur), f64::from(image.hauteur));
        let echelle = (largeur_max / largeur).min(hauteur_max / hauteur);
        let (largeur, hauteur) = (largeur * echelle, hauteur * echelle);
        let page = self.format.dimensions().1;
        let contenu = self.contenu();
        contenu.save_state();
        contenu.transform([
            pt(largeur * PT),
            0.0,
            0.0,
            pt(hauteur * PT),
            pt(x * PT),
            pt((page - y - hauteur) * PT),
        ]);
        contenu.x_object(Name(nom_image(id.0).as_bytes()));
        contenu.restore_state();
        (largeur, hauteur)
    }

    fn contenu(&mut self) -> &mut Content {
        let derniere = self.pages.len() - 1;
        &mut self.pages[derniere].contenu
    }

    // ----- Écriture du fichier -----

    /// Termine le document et rend le fichier PDF.
    #[must_use]
    pub fn terminer(mut self) -> Vec<u8> {
        let (largeur, hauteur) = self.format.dimensions();
        let marges = self.marges;
        let numeros = numeroter(&self.pages);
        let contenus: Vec<Vec<u8>> = std::mem::take(&mut self.pages)
            .into_iter()
            .zip(numeros)
            .map(|(page, numero)| {
                let section = &self.sections[page.section];
                let mut octets = fond_de_page(section, (largeur, hauteur));
                octets.extend_from_slice(page.contenu.finish().as_slice());
                octets.push(b'\n');
                octets.extend(habillage(section, (largeur, hauteur), marges, numero));
                octets
            })
            .collect();

        let mut compteur = 0;
        let mut suivant = || {
            compteur += 1;
            Ref::new(compteur)
        };
        let (catalogue, arbre, informations) = (suivant(), suivant(), suivant());
        let polices: Vec<(Police, Ref, Ref)> = Police::TOUTES
            .iter()
            .filter(|police| contenus.iter().any(|contenu| utilise(contenu, **police)))
            .map(|police| (*police, suivant(), suivant()))
            .collect();
        let images: Vec<(Ref, Option<Ref>)> = self
            .images
            .iter()
            .map(|image| (suivant(), image.masque.as_ref().map(|_| suivant())))
            .collect();
        let pages: Vec<(Ref, Ref)> = contenus.iter().map(|_| (suivant(), suivant())).collect();

        let mut pdf = Pdf::new();
        pdf.set_version(1, 7);
        {
            let mut racine = pdf.catalog(catalogue);
            racine.pages(arbre).lang(TextStr("fr"));
            racine.viewer_preferences().display_doc_title(true);
        }
        self.ecrire_informations(&mut pdf, informations);
        pdf.pages(arbre)
            .kids(pages.iter().map(|(page, _)| *page))
            .count(i32::try_from(pages.len()).unwrap_or(i32::MAX));
        for (police, reference, description) in &polices {
            ecrire_police(&mut pdf, *police, *reference, *description);
        }
        for (image, (reference, masque)) in self.images.iter().zip(&images) {
            ecrire_image(&mut pdf, image, *reference, *masque);
        }
        for (octets, (reference, flux)) in contenus.iter().zip(&pages) {
            let mut objet = pdf.page(*reference);
            objet.parent(arbre).contents(*flux);
            objet.media_box(Rect::new(0.0, 0.0, pt(largeur * PT), pt(hauteur * PT)));
            let mut ressources = objet.resources();
            {
                let mut table = ressources.fonts();
                for (police, reference, _) in &polices {
                    table.pair(Name(police.ressource()), *reference);
                }
            }
            if !images.is_empty() {
                let mut table = ressources.x_objects();
                for (rang, (reference, _)) in images.iter().enumerate() {
                    table.pair(Name(nom_image(rang).as_bytes()), *reference);
                }
            }
            ressources.finish();
            objet.finish();
            pdf.stream(*flux, &compresser(octets))
                .filter(Filter::FlateDecode);
        }
        pdf.finish()
    }

    fn ecrire_informations(&self, pdf: &mut Pdf, reference: Ref) {
        let mut informations = pdf.document_info(reference);
        if !self.titre.is_empty() {
            informations.title(TextStr(&self.titre));
        }
        if !self.auteur.is_empty() {
            informations.author(TextStr(&self.auteur));
        }
        if !self.sujet.is_empty() {
            informations.subject(TextStr(&self.sujet));
        }
        if let Some(date) = self.cree_le {
            let octet = |valeur: u32| u8::try_from(valeur).unwrap_or(0);
            informations.creation_date(
                pdf_writer::Date::new(u16::try_from(date.year()).unwrap_or(0))
                    .month(octet(date.month()))
                    .day(octet(date.day()))
                    .hour(octet(date.hour()))
                    .minute(octet(date.minute()))
                    .second(octet(date.second()))
                    .utc_offset_hour(0)
                    .utc_offset_minute(0),
            );
        }
        for (cle, valeur) in &self.proprietes {
            informations.pair(Name(cle.as_bytes()), TextStr(valeur));
        }
    }
}

pub(crate) fn hauteur_ligne(style: &Style) -> f64 {
    style.taille * style.interligne / PT
}

/// Centre les capitales dans la hauteur de ligne : texte et filets d'un tableau
/// paraissent alors équilibrés.
fn ligne_de_base(y: f64, style: &Style) -> f64 {
    let capitales = CAPITALES / 1000.0 * style.taille / PT;
    y + f64::midpoint(hauteur_ligne(style), capitales)
}

fn poser_texte(contenu: &mut Content, x: f64, y: f64, octets: &[u8], style: &Style) {
    contenu.begin_text();
    contenu.set_font(Name(style.police().ressource()), pt(style.taille));
    contenu.set_fill_gray(pt(style.gris));
    contenu.next_line(pt(x), pt(y));
    contenu.show(Str(octets));
    contenu.end_text();
}

/// Vrai si un contenu de page sélectionne cette police.
fn utilise(contenu: &[u8], police: Police) -> bool {
    let motif = [b"/", police.ressource(), b" "].concat();
    contenu.windows(motif.len()).any(|fenetre| fenetre == motif)
}

fn nom_image(rang: usize) -> String {
    format!("I{rang}")
}

/// Numéro de chaque page dans sa section, et nombre de pages de la section.
fn numeroter(pages: &[Page]) -> Vec<(usize, usize)> {
    let total = |section: usize| pages.iter().filter(|page| page.section == section).count();
    let mut numeros = Vec::with_capacity(pages.len());
    let (mut courante, mut numero, mut nombre) = (usize::MAX, 0, 0);
    for page in pages {
        if page.section != courante {
            (courante, numero, nombre) = (page.section, 0, total(page.section));
        }
        numero += 1;
        numeros.push((numero, nombre));
    }
    numeros
}

fn fond_de_page(section: &Section, (largeur, hauteur): (f64, f64)) -> Vec<u8> {
    let Some(texte) = &section.filigrane else {
        return Vec::new();
    };
    /// Cosinus et sinus de 45°, écrits en dur : un calcul trigonométrique
    /// pourrait différer d'une machine à l'autre.
    const DIAGONALE: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let octets = coder(texte);
    let style = Style::corps().gras().gris(0.89);
    let unitaire = style.police().mesurer(&octets, 1.0);
    let cote = largeur.min(hauteur) * PT;
    let taille = (cote * 0.95 / unitaire).min(110.0);
    let demi = unitaire * taille / 2.0;
    let creux = CAPITALES / 1000.0 * taille / 2.0;
    let x = largeur * PT / 2.0 - demi * DIAGONALE + creux * DIAGONALE;
    let y = hauteur * PT / 2.0 - demi * DIAGONALE - creux * DIAGONALE;
    let mut contenu = Content::new();
    let angle = ((DIAGONALE * 10_000.0).round() / 10_000.0) as f32;
    contenu.save_state().begin_text();
    contenu.set_font(Name(style.police().ressource()), pt(taille));
    contenu.set_fill_gray(pt(style.gris));
    contenu.set_text_matrix([angle, angle, -angle, angle, pt(x), pt(y)]);
    contenu.show(Str(&octets)).end_text().restore_state();
    let mut octets = contenu.finish().into_vec();
    octets.push(b'\n');
    octets
}

fn habillage(
    section: &Section,
    (largeur, hauteur): (f64, f64),
    marges: Marges,
    (numero, nombre): (usize, usize),
) -> Vec<u8> {
    let style = Style::mention();
    let mut contenu = Content::new();
    let mut bande = |filet: f64, texte: f64, gauche: &str, droite: &str| {
        let y = pt((hauteur - filet) * PT);
        contenu.set_line_width(0.4).set_stroke_gray(0.6);
        contenu.move_to(pt(marges.gauche * PT), y);
        contenu
            .line_to(pt((largeur - marges.droite) * PT), y)
            .stroke();
        let base = (hauteur - ligne_de_base(texte, &style)) * PT;
        let droite = coder(droite);
        let fin = (largeur - marges.droite) * PT - style.police().mesurer(&droite, style.taille);
        let place = fin - marges.gauche * PT - 8.0;
        let gauche = couper(&coder(gauche), &style, place);
        poser_texte(&mut contenu, fin, base, &droite, &style);
        if let Some(ligne) = gauche.first().filter(|ligne| !ligne.is_empty()) {
            poser_texte(&mut contenu, marges.gauche * PT, base, ligne, &style);
        }
    };
    if let Some(pied) = &section.pied {
        let y = hauteur - marges.bas - HAUTEUR_PIED + 2.5;
        bande(y, y + 1.0, pied, &format!("Page {numero}/{nombre}"));
    }
    if numero > 1
        && let Some((gauche, droite)) = &section.rappel
    {
        bande(marges.haut + 4.5, marges.haut, gauche, droite);
    }
    contenu.finish().into_vec()
}

fn ecrire_police(pdf: &mut Pdf, police: Police, reference: Ref, description: Ref) {
    let largeurs = police.largeurs();
    pdf.type1_font(reference)
        .base_font(Name(police.nom_pdf()))
        .encoding_predefined(Name(b"WinAnsiEncoding"))
        .first_char(PREMIER_CODE)
        .last_char(255)
        .widths(largeurs.iter().map(|largeur| f32::from(*largeur)))
        .font_descriptor(description);
    let mut drapeaux = FontFlags::NON_SYMBOLIC;
    if police.italique {
        drapeaux |= FontFlags::ITALIC;
    }
    pdf.font_descriptor(description)
        .name(Name(police.nom_pdf()))
        .flags(drapeaux)
        .bbox(Rect::new(-170.0, -228.0, 1116.0, 962.0))
        .italic_angle(if police.italique { -12.0 } else { 0.0 })
        .ascent(718.0)
        .descent(-207.0)
        .cap_height(718.0)
        .stem_v(if police.gras { 140.0 } else { 88.0 });
}

fn ecrire_image(pdf: &mut Pdf, image: &Image, reference: Ref, masque: Option<Ref>) {
    let dimension = |valeur: u32| i32::try_from(valeur).unwrap_or(i32::MAX);
    let mut objet = pdf.image_xobject(reference, &image.donnees);
    objet.filter(if image.jpeg {
        Filter::DctDecode
    } else {
        Filter::FlateDecode
    });
    objet
        .width(dimension(image.largeur))
        .height(dimension(image.hauteur));
    if image.grise {
        objet.color_space().device_gray();
    } else {
        objet.color_space().device_rgb();
    }
    objet.bits_per_component(8);
    if let Some(masque) = masque {
        objet.s_mask(masque);
    }
    objet.finish();
    if let (Some(masque), Some(donnees)) = (masque, &image.masque) {
        let mut objet = pdf.image_xobject(masque, donnees);
        objet.filter(Filter::FlateDecode);
        objet
            .width(dimension(image.largeur))
            .height(dimension(image.hauteur));
        objet.color_space().device_gray();
        objet.bits_per_component(8);
    }
}
