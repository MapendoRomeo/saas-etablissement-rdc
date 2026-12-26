//! Classeur Excel (XLSX) : une feuille par tableau, de vrais nombres et de
//! vraies dates. Le format est une archive ZIP de fichiers XML ; on n'en écrit
//! que ce qu'un tableau demande.
//!
//! ```
//! use chrono::NaiveDate;
//! use edition::{Classeur, Entete, Valeur};
//!
//! let mut classeur = Classeur::nouveau();
//! classeur.feuille(
//!     "Impayés",
//!     &Entete {
//!         titre: "Complexe scolaire Exemple · Impayés",
//!         rappel: "Année 2026-2027 · Classe : 1re A",
//!         colonnes: &["Élève", "Échéance", "Reste dû (USD)"].map(String::from),
//!     },
//!     [vec![
//!         Valeur::texte("Kabila Aline"),
//!         Valeur::Jour(NaiveDate::from_ymd_opt(2026, 12, 24).expect("date")),
//!         Valeur::Nombre("150.5".parse().expect("nombre"), 2),
//!     ]],
//!     &[],
//! );
//! assert!(classeur.terminer().starts_with(b"PK"));
//! ```

use std::fmt::{self, Write};

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::{Decimal, RoundingStrategy};

use crate::archive::{Archive, Contenu};

/// Type MIME d'un classeur.
pub const TYPE_CLASSEUR: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Au-delà, Excel déclare le fichier endommagé.
const TEXTE_MAX: usize = 32_767;
const NOM_MAX: usize = 31;
/// Lignes lues pour choisir la largeur des colonnes, avant d'écrire la feuille.
const LIGNES_MESUREES: usize = 500;
const LARGEUR_MIN: usize = 9;
const LARGEUR_MAX: usize = 48;
/// Titre, rappel des filtres, en-tête : ils restent visibles en défilant.
const LIGNES_FIGEES: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum Valeur {
    Vide,
    /// Reste du texte, même s'il ressemble à une formule ou à un nombre.
    Texte(String),
    Entier(i64),
    /// Nombre et ses décimales, deux au plus. Il est arrondi : la cellule contient
    /// ce que l'écran et le PDF affichent, rien de plus précis.
    Nombre(Decimal, u32),
    /// Nombre montré avec toutes ses décimales : un taux de change.
    Exact(Decimal),
    Jour(NaiveDate),
    /// Premier jour du mois représenté.
    Mois(NaiveDate),
    Instant(NaiveDateTime),
}

impl Valeur {
    pub fn texte(texte: impl Into<String>) -> Self {
        Self::Texte(texte.into())
    }

    /// Caractères nécessaires pour lire la valeur en entier.
    fn largeur(&self) -> usize {
        // « 1 250 000 » : une espace tous les trois chiffres.
        let groupe = |nombre: String| nombre.len() + nombre.len() / 3;
        match self {
            Self::Vide => 0,
            Self::Texte(texte) => texte.chars().count(),
            Self::Entier(nombre) => groupe(nombre.to_string()),
            Self::Nombre(nombre, decimales) => {
                groupe(nombre.trunc().to_string()) + *decimales as usize + 1
            }
            Self::Exact(nombre) => nombre.normalize().to_string().len(),
            Self::Jour(_) | Self::Mois(_) => 10,
            Self::Instant(_) => 16,
        }
    }

    const fn est_un_nombre(&self) -> bool {
        matches!(self, Self::Entier(_) | Self::Nombre(..) | Self::Exact(_))
    }
}

/// Ce qui précède les lignes d'une feuille.
pub struct Entete<'a> {
    pub titre: &'a str,
    /// Filtres appliqués, année, date d'édition.
    pub rappel: &'a str,
    pub colonnes: &'a [String],
}

#[derive(Default)]
pub struct Classeur {
    archive: Archive,
    noms: Vec<String>,
}

impl Classeur {
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// Ajoute une feuille. Les lignes sont écrites une à une : une liste de
    /// 200 000 lignes n'est jamais recopiée en mémoire.
    pub fn feuille(
        &mut self,
        nom: &str,
        entete: &Entete<'_>,
        lignes: impl IntoIterator<Item = Vec<Valeur>>,
        totaux: &[Vec<Valeur>],
    ) {
        let nom = self.nom_libre(nom);
        self.noms.push(nom);
        let chemin = format!("xl/worksheets/sheet{}.xml", self.noms.len());
        self.archive.fichier(&chemin, |xml| {
            feuille(xml, entete, lignes.into_iter(), totaux)
        });
    }

    /// Un nom de feuille est court, sans signe réservé, et unique ; une apostrophe
    /// ne s'admet qu'au milieu. Trop long, il s'arrête après un mot entier, pas sur
    /// « de » ou « les ».
    fn nom_libre(&self, nom: &str) -> String {
        let reserve = |c: char| "[]:*?/\\".contains(c) || c.is_whitespace() || c.is_control();
        let mots: Vec<&str> = nom.split(reserve).filter(|mot| !mot.is_empty()).collect();
        let trop_long = |gardes: usize, place| mots[..gardes].join(" ").chars().count() > place;
        let coupe_mal = |gardes: usize| gardes < mots.len() && mots[gardes - 1].chars().count() < 4;
        let couper = |place: usize| {
            let mut gardes = mots.len();
            while gardes > 1 && (trop_long(gardes, place) || coupe_mal(gardes)) {
                gardes -= 1;
            }
            let nom: String = mots[..gardes].join(" ").chars().take(place).collect();
            nom.trim_matches([',', ' ', '\'']).to_string()
        };
        let base = Some(couper(NOM_MAX)).filter(|nom| !nom.is_empty());
        let base = base.unwrap_or_else(|| "Feuille".to_string());
        let pris = |candidat: &str| {
            self.noms
                .iter()
                .any(|nom| nom.to_lowercase() == candidat.to_lowercase())
        };
        if !pris(&base) {
            return base;
        }
        (2..)
            .map(|rang| format!("{} ({rang})", couper(NOM_MAX - 5)))
            .find(|candidat| !pris(candidat))
            .unwrap_or(base)
    }

    pub fn terminer(self) -> Vec<u8> {
        let Self { mut archive, noms } = self;
        let mut feuilles = String::new();
        let mut types = String::new();
        let mut liens = String::new();
        for (rang, nom) in noms.iter().enumerate() {
            let numero = rang + 1;
            feuilles += &format!(
                r#"<sheet name="{}" sheetId="{numero}" r:id="rId{numero}"/>"#,
                echapper(nom)
            );
            types += &format!(
                r#"<Override PartName="/xl/worksheets/sheet{numero}.xml" ContentType="{SPREADSHEET}.worksheet+xml"/>"#
            );
            liens += &format!(
                r#"<Relationship Id="rId{numero}" Type="{RELATIONS}/worksheet" Target="worksheets/sheet{numero}.xml"/>"#
            );
        }
        let style = noms.len() + 1;
        archive.fichier("[Content_Types].xml", |xml| {
            write!(xml, r#"{ENTETE_XML}<Types xmlns="{PAQUET}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{SPREADSHEET}.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="{SPREADSHEET}.styles+xml"/>{types}</Types>"#)
        });
        archive.fichier("_rels/.rels", |xml| {
            write!(xml, r#"{ENTETE_XML}<Relationships xmlns="{PAQUET}/relationships"><Relationship Id="rId1" Type="{RELATIONS}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#)
        });
        archive.fichier("xl/workbook.xml", |xml| {
            write!(xml, r#"{ENTETE_XML}<workbook xmlns="{PRINCIPAL}" xmlns:r="{RELATIONS}"><sheets>{feuilles}</sheets></workbook>"#)
        });
        archive.fichier("xl/_rels/workbook.xml.rels", |xml| {
            write!(xml, r#"{ENTETE_XML}<Relationships xmlns="{PAQUET}/relationships">{liens}<Relationship Id="rId{style}" Type="{RELATIONS}/styles" Target="styles.xml"/></Relationships>"#)
        });
        archive.fichier("xl/styles.xml", |xml| xml.write_str(&styles()));
        archive.terminer()
    }
}

const ENTETE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const PRINCIPAL: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PAQUET: &str = "http://schemas.openxmlformats.org/package/2006";
const SPREADSHEET: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";

/// Rang de chaque style dans `cellXfs`. Un total reprend le style de sa valeur,
/// en gras, [`TOTAL`] rangs plus loin.
const TEXTE: usize = 0;
const ENTIER: usize = 1;
const DECIMALE: usize = 2;
const DEUX_DECIMALES: usize = 3;
const EXACT: usize = 4;
const JOUR: usize = 5;
const MOIS: usize = 6;
const INSTANT: usize = 7;
const TOTAL: usize = 8;
const TITRE: usize = 16;
const RAPPEL: usize = 17;
const EN_TETE: usize = 18;
const EN_TETE_NOMBRE: usize = 19;
/// Texte plus large que sa colonne : il passe à la ligne.
const TEXTE_LONG: usize = 20;

fn styles() -> String {
    // 49 : texte ; `quotePrefix` garde le texte tel quel, même modifié à la main.
    let formats = [
        r#"numFmtId="49" quotePrefix="1""#,
        r#"numFmtId="3""#,
        r#"numFmtId="164""#,
        r#"numFmtId="4""#,
        r#"numFmtId="0""#,
        r#"numFmtId="165""#,
        r#"numFmtId="166""#,
        r#"numFmtId="167""#,
    ];
    let mut cellules = String::new();
    for (police, bordure) in [(0, 0), (1, 1)] {
        for format in formats {
            cellules += &format!(
                r#"<xf {format} fontId="{police}" fillId="0" borderId="{bordure}" xfId="0" applyNumberFormat="1" applyFont="1" applyBorder="1"/>"#
            );
        }
    }
    let entete = |alignement: &str| {
        format!(
            r#"<xf numFmtId="49" fontId="1" fillId="2" borderId="0" xfId="0" applyFont="1" applyFill="1" applyAlignment="1"><alignment {alignement}vertical="center" wrapText="1"/></xf>"#
        )
    };
    format!(
        r##"{ENTETE_XML}<styleSheet xmlns="{PRINCIPAL}"><numFmts count="4"><numFmt numFmtId="164" formatCode="#,##0.0"/><numFmt numFmtId="165" formatCode="dd/mm/yyyy"/><numFmt numFmtId="166" formatCode="mm/yyyy"/><numFmt numFmtId="167" formatCode="dd/mm/yyyy\ hh:mm"/></numFmts><fonts count="4"><font><sz val="11"/><name val="Calibri"/><family val="2"/></font><font><b/><sz val="11"/><name val="Calibri"/><family val="2"/></font><font><b/><sz val="14"/><name val="Calibri"/><family val="2"/></font><font><sz val="10"/><color rgb="FF595959"/><name val="Calibri"/><family val="2"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFEDEDED"/><bgColor indexed="64"/></patternFill></fill></fills><borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border><border><left/><right/><top style="thin"><color rgb="FF7F7F7F"/></top><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="21">{cellules}<xf numFmtId="49" fontId="2" fillId="0" borderId="0" xfId="0" applyFont="1"/><xf numFmtId="49" fontId="3" fillId="0" borderId="0" xfId="0" applyFont="1"/>{}{}<xf numFmtId="0" quotePrefix="1" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment vertical="top" wrapText="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"##,
        entete(""),
        entete(r#"horizontal="right" "#),
    )
}

fn feuille(
    xml: &mut Contenu<'_>,
    entete: &Entete<'_>,
    mut lignes: impl Iterator<Item = Vec<Valeur>>,
    totaux: &[Vec<Valeur>],
) -> fmt::Result {
    let premieres: Vec<Vec<Valeur>> = lignes.by_ref().take(LIGNES_MESUREES).collect();
    let colonne = |rang: usize| {
        premieres
            .iter()
            .chain(totaux)
            .filter_map(move |ligne| ligne.get(rang))
    };
    write!(
        xml,
        r#"{ENTETE_XML}<worksheet xmlns="{PRINCIPAL}"><sheetPr><pageSetUpPr fitToPage="1"/></sheetPr><sheetViews><sheetView workbookViewId="0"><pane ySplit="{LIGNES_FIGEES}" topLeftCell="A{}" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><cols>"#,
        LIGNES_FIGEES + 1
    )?;
    for (rang, titre) in entete.colonnes.iter().enumerate() {
        // L'en-tête passe à la ligne : son mot le plus long suffit, plus la
        // flèche du filtre.
        let mot = titre.split(' ').map(|mot| mot.chars().count()).max();
        let contenu = colonne(rang).map(Valeur::largeur).max();
        let largeur = (mot.unwrap_or(0) + 3)
            .max(contenu.unwrap_or(0) + 2)
            .clamp(LARGEUR_MIN, LARGEUR_MAX);
        let numero = rang + 1;
        write!(
            xml,
            r#"<col min="{numero}" max="{numero}" width="{largeur}" customWidth="1"/>"#
        )?;
    }
    xml.write_str("</cols><sheetData>")?;
    for (rang, (texte, style)) in [(entete.titre, TITRE), (entete.rappel, RAPPEL)]
        .into_iter()
        .enumerate()
    {
        write!(xml, r#"<row r="{}">"#, rang + 1)?;
        cellule_texte(xml, 0, rang + 1, style, texte)?;
        xml.write_str("</row>")?;
    }
    write!(xml, r#"<row r="{LIGNES_FIGEES}">"#)?;
    for (rang, titre) in entete.colonnes.iter().enumerate() {
        let nombre = colonne(rang)
            .find(|valeur| **valeur != Valeur::Vide)
            .is_some_and(Valeur::est_un_nombre);
        let style = if nombre { EN_TETE_NOMBRE } else { EN_TETE };
        cellule_texte(xml, rang, LIGNES_FIGEES, style, titre)?;
    }
    xml.write_str("</row>")?;
    let mut derniere = LIGNES_FIGEES;
    for ligne in premieres.iter().cloned().chain(lignes) {
        derniere += 1;
        ecrire_ligne(xml, derniere, &ligne, 0)?;
    }
    for (rang, total) in totaux.iter().enumerate() {
        ecrire_ligne(xml, derniere + 1 + rang, total, TOTAL)?;
    }
    xml.write_str("</sheetData>")?;
    let droite = lettres(entete.colonnes.len().saturating_sub(1));
    write!(
        xml,
        r#"<autoFilter ref="A{LIGNES_FIGEES}:{droite}{derniere}"/><pageSetup paperSize="9" orientation="landscape" fitToHeight="0"/><ignoredErrors><ignoredError sqref="A1:{droite}{}" numberStoredAsText="1"/></ignoredErrors></worksheet>"#,
        derniere + totaux.len()
    )
}

fn ecrire_ligne(
    xml: &mut Contenu<'_>,
    numero: usize,
    valeurs: &[Valeur],
    base: usize,
) -> fmt::Result {
    write!(xml, r#"<row r="{numero}">"#)?;
    for (rang, valeur) in valeurs.iter().enumerate() {
        let (style, nombre) = match valeur {
            Valeur::Vide => continue,
            Valeur::Texte(texte) => {
                let long = base == 0 && texte.chars().count() > LARGEUR_MAX;
                let style = if long { TEXTE_LONG } else { TEXTE + base };
                cellule_texte(xml, rang, numero, style, texte)?;
                continue;
            }
            Valeur::Entier(nombre) => (ENTIER, nombre.to_string()),
            Valeur::Nombre(nombre, decimales) => (
                match decimales {
                    0 => ENTIER,
                    1 => DECIMALE,
                    _ => DEUX_DECIMALES,
                },
                nombre
                    .round_dp_with_strategy(*decimales, RoundingStrategy::MidpointAwayFromZero)
                    .to_string(),
            ),
            Valeur::Exact(nombre) => (EXACT, nombre.normalize().to_string()),
            Valeur::Jour(jour) => (JOUR, numero_de_jour(*jour).to_string()),
            Valeur::Mois(jour) => (MOIS, numero_de_jour(*jour).to_string()),
            Valeur::Instant(instant) => {
                let secondes = (instant.time() - NaiveTime::MIN).num_seconds();
                let part = Decimal::from(secondes) / Decimal::from(86_400);
                let jour = Decimal::from(numero_de_jour(instant.date()));
                (INSTANT, (jour + part.round_dp(8)).to_string())
            }
        };
        write!(
            xml,
            r#"<c r="{}{numero}" s="{}"><v>{nombre}</v></c>"#,
            lettres(rang),
            style + base
        )?;
    }
    xml.write_str("</row>")
}

fn cellule_texte(
    xml: &mut Contenu<'_>,
    rang: usize,
    ligne: usize,
    style: usize,
    texte: &str,
) -> fmt::Result {
    write!(
        xml,
        r#"<c r="{}{ligne}" s="{style}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
        lettres(rang),
        echapper(texte)
    )
}

/// Jours depuis le 30 décembre 1899, origine des dates d'Excel.
fn numero_de_jour(jour: NaiveDate) -> i64 {
    (jour - NaiveDate::from_ymd_opt(1899, 12, 30).unwrap_or(NaiveDate::MIN)).num_days()
}

/// 0 → « A », 25 → « Z », 26 → « AA ».
fn lettres(rang: usize) -> String {
    let lettre = char::from(b'A' + (rang % 26) as u8);
    match rang / 26 {
        0 => lettre.to_string(),
        reste => lettres(reste - 1) + &lettre.to_string(),
    }
}

/// Excel lit « _x0041_ » comme la lettre « A ».
fn est_un_code(texte: &str) -> bool {
    let octets = texte.as_bytes();
    octets.starts_with(b"_x")
        && octets.get(6) == Some(&b'_')
        && octets[2..6].iter().all(u8::is_ascii_hexdigit)
}

/// Texte admis dans un fichier XML : signes réservés écrits en toutes lettres,
/// caractères de contrôle retirés, longueur bornée à celle d'une cellule.
fn echapper(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len() + 8);
    let coupe = texte.encode_utf16().count() > TEXTE_MAX;
    let mut place = if coupe { TEXTE_MAX - 1 } else { TEXTE_MAX };
    for (position, caractere) in texte.char_indices() {
        let Some(reste) = place.checked_sub(caractere.len_utf16()) else {
            break;
        };
        place = reste;
        match caractere {
            '&' => sortie.push_str("&amp;"),
            '<' => sortie.push_str("&lt;"),
            '>' => sortie.push_str("&gt;"),
            '"' => sortie.push_str("&quot;"),
            '_' if est_un_code(&texte[position..]) => sortie.push_str("_x005F_"),
            '\t' | '\n' => sortie.push(caractere),
            '\u{FFFE}' | '\u{FFFF}' => {}
            autre if autre.is_control() => {}
            autre => sortie.push(autre),
        }
    }
    if coupe {
        sortie.push('…');
    }
    sortie
}
