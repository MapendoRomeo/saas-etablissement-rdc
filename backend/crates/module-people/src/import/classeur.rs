//! Lecture d'un classeur Excel (.xlsx) : une archive ZIP de fichiers XML, dont on ne prend
//! que le texte des cellules.
//!
//! Écrite ici plutôt qu'avec une bibliothèque : le besoin est petit, et chaque limite se
//! voit. Aucune formule n'est calculée, aucun lien n'est suivi, aucune entité n'est
//! remplacée, et tout ce que l'archive décompresse est compté.

use std::collections::HashMap;
use std::str::FromStr;

use chrono::{Days, NaiveDate};
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use rust_decimal::Decimal;
use socle::ErreurApi;

use super::fichier::{COLONNES_MAX, Feuille, illisible, nettoyer};

/// Octets décompressés pour tout le classeur : vingt fois un fichier de deux mille
/// élèves. Une archive piégée s'arrête là.
const DECOMPRESSE_MAX: usize = 24 * 1024 * 1024;
const FICHIERS_MAX: usize = 1_000;
const FEUILLES_MAX: usize = 20;

fn abime() -> ErreurApi {
    illisible(
        "Ce classeur est abîmé, ou contient ce qu'un tableau d'élèves n'a pas à contenir. Ouvrez-le dans Excel, enregistrez-le de nouveau, puis réessayez.",
    )
}

/// Feuilles visibles, dans l'ordre du classeur.
pub fn lire(octets: &[u8]) -> Result<Vec<Feuille>, ErreurApi> {
    let mut archive = Archive::ouvrir(octets).ok_or_else(abime)?;
    let classeur = archive.texte("xl/workbook.xml")?.ok_or_else(|| {
        // LibreOffice écrit aussi des archives ZIP.
        illisible(
            "Ce fichier n'est pas un classeur Excel. Enregistrez-le au format « Classeur Excel (.xlsx) », ou en CSV.",
        )
    })?;
    let liens = archive
        .texte("xl/_rels/workbook.xml.rels")?
        .ok_or_else(abime)?;
    let cibles = cibles(&liens)?;
    let chaines = match archive.texte("xl/sharedStrings.xml")? {
        Some(xml) => chaines(&xml)?,
        None => Vec::new(),
    };
    let dates = match archive.texte("xl/styles.xml")? {
        Some(xml) => styles_de_date(&xml)?,
        None => Vec::new(),
    };
    let mut depuis_1904 = false;
    let mut feuilles = Vec::new();
    for jeton in Xml(&classeur) {
        let Jeton::Debut { nom, attributs, .. } = jeton? else {
            continue;
        };
        if nom == "workbookPr" {
            depuis_1904 = matches!(
                attribut(attributs, "date1904").as_deref(),
                Some("1" | "true")
            );
        }
        if nom != "sheet" || attribut(attributs, "state").is_some_and(|etat| etat != "visible") {
            continue;
        }
        let chemin = attribut(attributs, "id").and_then(|id| cibles.get(&id).cloned());
        // Une feuille de graphique n'a pas de cellules : elle n'est pas dans la liste.
        let Some(chemin) = chemin else { continue };
        if feuilles.len() == FEUILLES_MAX {
            return Err(illisible(
                "Ce classeur a plus de vingt feuilles. Gardez seulement celle des élèves.",
            ));
        }
        let xml = archive.texte(&chemin)?.ok_or_else(abime)?;
        let regles = Regles {
            chaines: &chaines,
            dates: &dates,
            depuis_1904,
        };
        feuilles.push(regles.feuille(attribut(attributs, "name").unwrap_or_default(), &xml)?);
    }
    if feuilles.is_empty() {
        return Err(abime());
    }
    Ok(feuilles)
}

// ----------------------------------------------------------------- archive ZIP

struct Archive<'a> {
    octets: &'a [u8],
    fichiers: HashMap<String, Entree>,
    /// Octets que l'archive peut encore décompresser.
    reste: usize,
}

struct Entree {
    methode: u16,
    comprime: usize,
    position: usize,
}

fn court(octets: &[u8], position: usize) -> Option<usize> {
    let paire = octets.get(position..position.checked_add(2)?)?;
    Some(usize::from(u16::from_le_bytes([paire[0], paire[1]])))
}

fn long(octets: &[u8], position: usize) -> Option<usize> {
    Some(court(octets, position)? | court(octets, position.checked_add(2)?)? << 16)
}

impl<'a> Archive<'a> {
    /// Lit la table des fichiers, placée à la fin. `None` : ce n'est pas une archive
    /// entière, ou elle est chiffrée.
    fn ouvrir(octets: &'a [u8]) -> Option<Self> {
        let fin = octets.windows(4).rposition(|mot| mot == b"PK\x05\x06")?;
        let nombre = court(octets, fin + 10)?;
        if nombre > FICHIERS_MAX {
            return None;
        }
        let mut position = long(octets, fin + 16)?;
        let mut fichiers = HashMap::with_capacity(nombre);
        for _ in 0..nombre {
            if octets.get(position..position.checked_add(4)?)? != b"PK\x01\x02" {
                return None;
            }
            let chiffre = court(octets, position + 8)? & 1 == 1;
            if chiffre {
                return None;
            }
            let taille_nom = court(octets, position + 28)?;
            let debut_nom = position + 46;
            let nom = octets.get(debut_nom..debut_nom + taille_nom)?;
            fichiers.insert(
                String::from_utf8_lossy(nom).replace('\\', "/"),
                Entree {
                    methode: u16::try_from(court(octets, position + 10)?).ok()?,
                    comprime: long(octets, position + 20)?,
                    position: long(octets, position + 42)?,
                },
            );
            position = debut_nom
                + taille_nom
                + court(octets, position + 30)?
                + court(octets, position + 32)?;
        }
        Some(Self {
            octets,
            fichiers,
            reste: DECOMPRESSE_MAX,
        })
    }

    /// Contenu d'un fichier de l'archive ; `None` s'il n'y est pas.
    fn texte(&mut self, nom: &str) -> Result<Option<String>, ErreurApi> {
        let Some(entree) = self.fichiers.get(nom) else {
            return Ok(None);
        };
        let brut = donnees(self.octets, entree).ok_or_else(abime)?;
        let contenu = match entree.methode {
            0 if brut.len() <= self.reste => brut.to_vec(),
            8 => decompress_to_vec_with_limit(brut, self.reste).map_err(|_| abime())?,
            _ => return Err(abime()),
        };
        self.reste -= contenu.len().min(self.reste);
        String::from_utf8(contenu).map(Some).map_err(|_| abime())
    }
}

fn donnees<'a>(octets: &'a [u8], entree: &Entree) -> Option<&'a [u8]> {
    let position = entree.position;
    if octets.get(position..position.checked_add(4)?)? != b"PK\x03\x04" {
        return None;
    }
    let debut = position + 30 + court(octets, position + 26)? + court(octets, position + 28)?;
    octets.get(debut..debut.checked_add(entree.comprime)?)
}

// ------------------------------------------------------------------------- XML

enum Jeton<'a> {
    Debut {
        nom: &'a str,
        attributs: &'a str,
        vide: bool,
    },
    Fin(&'a str),
    Texte(&'a str),
    /// Section CDATA : son texte n'a pas de signe à traduire.
    Brut(&'a str),
}

/// Découpe un XML en balises et en textes. Une déclaration `<!DOCTYPE` est refusée :
/// c'est par elle qu'un fichier se fait lire un autre fichier, ou gonfle sans fin.
struct Xml<'a>(&'a str);

impl<'a> Xml<'a> {
    /// Ce qui précède `borne` ; la lecture reprend après elle.
    fn jusqu_a(&mut self, suite: &'a str, borne: &str) -> Option<&'a str> {
        let (avant, apres) = suite.split_once(borne)?;
        self.0 = apres;
        Some(avant)
    }

    fn suivant(&mut self) -> Option<Option<Jeton<'a>>> {
        loop {
            if self.0.is_empty() {
                return None;
            }
            let reste = self.0;
            if let Some(suite) = reste.strip_prefix("<!--") {
                if self.jusqu_a(suite, "-->").is_none() {
                    return Some(None);
                }
            } else if let Some(suite) = reste.strip_prefix("<?") {
                if self.jusqu_a(suite, "?>").is_none() {
                    return Some(None);
                }
            } else if let Some(suite) = reste.strip_prefix("<![CDATA[") {
                return Some(self.jusqu_a(suite, "]]>").map(Jeton::Brut));
            } else if reste.starts_with("<!") {
                return Some(None);
            } else if let Some(suite) = reste.strip_prefix('<') {
                return Some(self.balise(suite));
            } else {
                let fin = reste.find('<').unwrap_or(reste.len());
                let (texte, apres) = reste.split_at(fin);
                self.0 = apres;
                return Some(Some(Jeton::Texte(texte)));
            }
        }
    }

    fn balise(&mut self, suite: &'a str) -> Option<Jeton<'a>> {
        let mut citation = None;
        let fin = suite.bytes().position(|octet| {
            match (citation, octet) {
                (None, b'"' | b'\'') => citation = Some(octet),
                (Some(ouvrant), _) if ouvrant == octet => citation = None,
                _ => {}
            }
            citation.is_none() && octet == b'>'
        })?;
        self.0 = &suite[fin + 1..];
        let contenu = &suite[..fin];
        if let Some(nom) = contenu.strip_prefix('/') {
            return Some(Jeton::Fin(local(nom.trim())));
        }
        let (contenu, vide) = match contenu.strip_suffix('/') {
            Some(contenu) => (contenu, true),
            None => (contenu, false),
        };
        let coupe = contenu
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(contenu.len());
        let (nom, attributs) = contenu.split_at(coupe);
        Some(Jeton::Debut {
            nom: local(nom),
            attributs,
            vide,
        })
    }
}

impl<'a> Iterator for Xml<'a> {
    type Item = Result<Jeton<'a>, ErreurApi>;

    fn next(&mut self) -> Option<Self::Item> {
        self.suivant().map(|jeton| jeton.ok_or_else(abime))
    }
}

/// Nom sans son préfixe : certains logiciels écrivent `x:row`, d'autres `row`.
fn local(nom: &str) -> &str {
    nom.rsplit(':').next().unwrap_or(nom)
}

fn attribut(attributs: &str, voulu: &str) -> Option<String> {
    let mut reste = attributs;
    while let Some((nom, suite)) = reste.split_once('=') {
        let suite = suite.trim_start();
        let citation = suite.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (valeur, apres) = suite[1..].split_once(citation)?;
        if local(nom.trim()) == voulu {
            return Some(traduire(valeur));
        }
        reste = apres;
    }
    None
}

/// Rend les signes réservés de l'XML : `&amp;`, `&#233;`. Une entité inconnue reste telle
/// quelle. Excel écrit `_x000D_` le retour à la ligne de Windows, déjà suivi du sien.
fn traduire(brut: &str) -> String {
    let mut sortie = String::with_capacity(brut.len());
    let mut reste = brut;
    while let Some(position) = reste.find('&') {
        sortie.push_str(&reste[..position]);
        reste = &reste[position..];
        // Une entité est courte. Chercher sa fin jusqu'au bout du texte, à chaque `&`,
        // prendrait des heures sur un fichier qui n'est fait que de cela.
        let signe = reste
            .bytes()
            .take(11)
            .position(|octet| octet == b';')
            .and_then(|fin| signe(&reste[1..fin]).map(|c| (c, fin + 1)));
        if let Some((caractere, longueur)) = signe {
            sortie.push(caractere);
            reste = &reste[longueur..];
        } else {
            sortie.push('&');
            reste = &reste[1..];
        }
    }
    sortie.push_str(reste);
    sortie.replace("_x000D_", "")
}

fn signe(entite: &str) -> Option<char> {
    match entite {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let code = entite.strip_prefix('#')?;
            let code = match code.strip_prefix(['x', 'X']) {
                Some(hexa) => u32::from_str_radix(hexa, 16).ok()?,
                None => code.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

// -------------------------------------------------------------------- classeur

/// Chemin de chaque feuille, d'après l'identifiant que lui donne le classeur.
fn cibles(xml: &str) -> Result<HashMap<String, String>, ErreurApi> {
    let mut cibles = HashMap::new();
    for jeton in Xml(xml) {
        let Jeton::Debut {
            nom: "Relationship",
            attributs,
            ..
        } = jeton?
        else {
            continue;
        };
        let feuille =
            attribut(attributs, "Type").is_some_and(|genre| genre.ends_with("/worksheet"));
        if let (true, Some(id), Some(cible)) = (
            feuille,
            attribut(attributs, "Id"),
            attribut(attributs, "Target"),
        ) {
            let chemin = match cible.strip_prefix('/') {
                Some(absolu) => absolu.to_string(),
                None => format!("xl/{cible}"),
            };
            cibles.insert(id, chemin);
        }
    }
    Ok(cibles)
}

/// Textes partagés entre les cellules. Un texte mis en forme est en plusieurs morceaux ;
/// l'indication de lecture des langues asiatiques (`rPh`) n'en fait pas partie.
fn chaines(xml: &str) -> Result<Vec<String>, ErreurApi> {
    let mut chaines = Vec::new();
    let mut courante = String::new();
    let (mut texte, mut lecture) = (false, false);
    for jeton in Xml(xml) {
        match jeton? {
            Jeton::Debut { nom, vide, .. } => match nom {
                "si" if vide => chaines.push(String::new()),
                "si" => courante.clear(),
                "rPh" => lecture = !vide,
                "t" => texte = !vide,
                _ => {}
            },
            Jeton::Fin(nom) => match nom {
                // Coupé dès ici : un seul texte de vingt mégaoctets, cité par cent mille
                // cellules, serait sinon recopié cent mille fois.
                "si" => chaines.push(nettoyer(&std::mem::take(&mut courante))),
                "rPh" => lecture = false,
                "t" => texte = false,
                _ => {}
            },
            Jeton::Texte(brut) if texte && !lecture => courante.push_str(&traduire(brut)),
            Jeton::Brut(brut) if texte && !lecture => courante.push_str(brut),
            Jeton::Texte(_) | Jeton::Brut(_) => {}
        }
    }
    Ok(chaines)
}

/// Pour chaque style de cellule, dit s'il montre une date : Excel n'enregistre qu'un
/// nombre de jours.
fn styles_de_date(xml: &str) -> Result<Vec<bool>, ErreurApi> {
    let mut propres: HashMap<u32, bool> = HashMap::new();
    let mut styles = Vec::new();
    let mut cellules = false;
    for jeton in Xml(xml) {
        match jeton? {
            Jeton::Debut {
                nom: "numFmt",
                attributs,
                ..
            } => {
                let id = attribut(attributs, "numFmtId").and_then(|id| id.parse().ok());
                if let (Some(id), Some(format)) = (id, attribut(attributs, "formatCode")) {
                    propres.insert(id, montre_une_date(&format));
                }
            }
            Jeton::Debut {
                nom: "cellXfs",
                vide,
                ..
            } => cellules = !vide,
            Jeton::Fin("cellXfs") => cellules = false,
            Jeton::Debut {
                nom: "xf",
                attributs,
                ..
            } if cellules => {
                let format = attribut(attributs, "numFmtId").and_then(|id| id.parse().ok());
                styles.push(format.is_some_and(|format: u32| {
                    propres
                        .get(&format)
                        .copied()
                        .unwrap_or(matches!(format, 14..=17 | 22 | 27..=36 | 50..=58))
                }));
            }
            _ => {}
        }
    }
    Ok(styles)
}

/// Un format de date contient un jour ou une année, hors textes entre guillemets et
/// conditions entre crochets.
fn montre_une_date(format: &str) -> bool {
    let mut suite = format.chars();
    while let Some(caractere) = suite.next() {
        match caractere {
            '"' => drop(suite.by_ref().find(|c| *c == '"')),
            '[' => drop(suite.by_ref().find(|c| *c == ']')),
            '\\' | '_' | '*' => drop(suite.next()),
            'd' | 'D' | 'y' | 'Y' => return true,
            _ => {}
        }
    }
    false
}

struct Regles<'a> {
    chaines: &'a [String],
    dates: &'a [bool],
    depuis_1904: bool,
}

/// Cellule en cours de lecture.
#[derive(Default)]
struct Cellule {
    colonne: usize,
    genre: String,
    style: usize,
    contenu: String,
    formule: bool,
}

impl Regles<'_> {
    fn feuille(&self, nom: String, xml: &str) -> Result<Feuille, ErreurApi> {
        let mut feuille = Feuille {
            nom,
            ..Feuille::default()
        };
        let mut numero = 0_usize;
        let mut cellules: Vec<String> = Vec::new();
        let mut cellule = Cellule::default();
        let (mut texte, mut lecture) = (false, false);
        for jeton in Xml(xml) {
            match jeton? {
                Jeton::Debut {
                    nom,
                    attributs,
                    vide,
                } => match nom {
                    "row" => {
                        numero = attribut(attributs, "r")
                            .and_then(|r| r.parse().ok())
                            .unwrap_or_else(|| numero.saturating_add(1));
                        cellules.clear();
                    }
                    "c" => {
                        cellule = Cellule {
                            colonne: attribut(attributs, "r")
                                .and_then(|r| rang_de_colonne(&r))
                                .unwrap_or(cellules.len()),
                            genre: attribut(attributs, "t").unwrap_or_default(),
                            style: attribut(attributs, "s")
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(0),
                            ..Cellule::default()
                        };
                    }
                    "f" => cellule.formule = true,
                    "rPh" => lecture = !vide,
                    "v" | "t" => texte = !vide,
                    _ => {}
                },
                Jeton::Texte(brut) if texte && !lecture => {
                    cellule.contenu.push_str(&traduire(brut));
                }
                Jeton::Brut(brut) if texte && !lecture => cellule.contenu.push_str(brut),
                Jeton::Texte(_) | Jeton::Brut(_) => {}
                Jeton::Fin(nom) => match nom {
                    "v" | "t" => texte = false,
                    "rPh" => lecture = false,
                    "c" => self.poser(&cellule, &mut cellules),
                    "row" => feuille.ajouter(numero, std::mem::take(&mut cellules))?,
                    "sheetData" => break,
                    _ => {}
                },
            }
        }
        Ok(feuille)
    }

    fn poser(&self, cellule: &Cellule, cellules: &mut Vec<String>) {
        let mut valeur = nettoyer(&self.valeur(cellule));
        if valeur.is_empty() {
            return;
        }
        if cellule.formule {
            // Une formule n'est jamais prise pour une donnée : ce signe la fait signaler.
            valeur.insert(0, '=');
        }
        // Une colonne de trop suffit à faire refuser la ligne, sans en garder mille.
        let colonne = cellule.colonne.min(COLONNES_MAX);
        if cellules.len() <= colonne {
            cellules.resize(colonne + 1, String::new());
        }
        cellules[colonne] = valeur;
    }

    fn valeur(&self, cellule: &Cellule) -> String {
        let contenu = cellule.contenu.trim();
        match cellule.genre.as_str() {
            "s" => contenu
                .parse()
                .ok()
                .and_then(|rang: usize| self.chaines.get(rang).cloned())
                .unwrap_or_default(),
            "" | "n" => {
                let Some(nombre) = nombre(contenu) else {
                    return contenu.to_string();
                };
                let date = self.dates.get(cellule.style) == Some(&true);
                date.then(|| jour(nombre, self.depuis_1904))
                    .flatten()
                    .map_or_else(
                        || nombre.normalize().to_string(),
                        // Sans ambiguïté : `colonnes` compare ces vraies dates aux textes.
                        |jour| jour.format("%Y-%m-%d").to_string(),
                    )
            }
            // `2012-03-14T00:00:00`
            "d" => contenu.split('T').next().unwrap_or_default().to_string(),
            "b" => if contenu == "1" { "VRAI" } else { "FAUX" }.to_string(),
            _ => cellule.contenu.clone(),
        }
    }
}

/// « 8.12345678E8 » est un numéro de téléphone.
fn nombre(texte: &str) -> Option<Decimal> {
    Decimal::from_str(texte)
        .or_else(|_| Decimal::from_scientific(texte))
        .ok()
}

/// Date d'un nombre de jours d'Excel ; l'heure éventuelle est oubliée.
pub fn jour(nombre: Decimal, depuis_1904: bool) -> Option<NaiveDate> {
    let origine = if depuis_1904 {
        NaiveDate::from_ymd_opt(1904, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(1899, 12, 30)
    }?;
    let jours = u64::try_from(nombre.trunc())
        .ok()
        .filter(|j| *j <= 80_000)?;
    origine.checked_add_days(Days::new(jours))
}

/// « B12 » → 1, « AA3 » → 26.
fn rang_de_colonne(reference: &str) -> Option<usize> {
    let mut rang = 0_usize;
    for lettre in reference.bytes().take_while(u8::is_ascii_alphabetic) {
        rang = rang
            .checked_mul(26)?
            .checked_add(usize::from(lettre.to_ascii_uppercase() - b'A') + 1)?;
    }
    rang.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use edition::{Archive as Ecriture, Classeur, Entete, Valeur};

    use super::*;

    const LIENS: &str = r#"<Relationships><Relationship Id="rId1" Type="http://x/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;

    /// Classeur minimal : ce qu'écrit Excel, réduit à ce que la lecture regarde.
    fn classeur(parties: &[(&str, &str)]) -> Vec<u8> {
        let mut archive = Ecriture::nouvelle();
        let communes = [
            (
                "xl/workbook.xml",
                r#"<workbook><sheets><sheet name="Élèves" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
            ),
            ("xl/_rels/workbook.xml.rels", LIENS),
        ];
        for (nom, contenu) in communes.iter().chain(parties) {
            let remplace = parties.iter().any(|(autre, _)| autre == nom);
            if remplace && !parties.contains(&(*nom, *contenu)) {
                continue;
            }
            archive.fichier(nom, |xml| xml.write_str(contenu));
        }
        archive.terminer()
    }

    fn lignes(octets: &[u8]) -> Vec<(i32, Vec<String>)> {
        lire(octets)
            .expect("lecture")
            .remove(0)
            .rangees
            .into_iter()
            .map(|rangee| (rangee.numero, rangee.cellules))
            .collect()
    }

    #[test]
    fn un_classeur_ecrit_par_l_application_se_relit() {
        let mut classeur = Classeur::nouveau();
        classeur.feuille(
            "Élèves",
            &Entete {
                titre: "École « Exemple » & Cie",
                rappel: "",
                colonnes: &["Nom", "Naissance", "Note"].map(String::from),
            },
            [vec![
                Valeur::texte("N'Sele <Zo>"),
                Valeur::Jour(NaiveDate::from_ymd_opt(2012, 3, 14).expect("date")),
                Valeur::Entier(12),
            ]],
            &[],
        );
        assert_eq!(
            lignes(&classeur.terminer()),
            [
                (1, vec!["École « Exemple » & Cie".to_string()]),
                (3, vec!["Nom".into(), "Naissance".into(), "Note".into()]),
                (
                    4,
                    vec!["N'Sele <Zo>".into(), "2012-03-14".into(), "12".into()]
                ),
            ]
        );
    }

    #[test]
    fn un_classeur_d_excel_se_lit_avec_ses_textes_partages_et_ses_dates() {
        let octets = classeur(&[
            (
                "xl/sharedStrings.xml",
                r#"<?xml version="1.0"?><sst><si><t>Nom</t></si><si><r><t>Kab</t></r><r><t xml:space="preserve">ila </t></r><rPh><t>x</t></rPh></si><si><t>É&#233;l_x000D_
&amp; Cie</t></si><si/></sst>"#,
            ),
            (
                "xl/styles.xml",
                r#"<styleSheet><numFmts><numFmt numFmtId="170" formatCode="dd\-mm\-yyyy"/><numFmt numFmtId="171" formatCode="0&quot; d&quot;"/></numFmts><cellStyleXfs><xf numFmtId="14"/></cellStyleXfs><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="170"/><xf numFmtId="171"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<x:worksheet><x:sheetData>
                <x:row r="2"><x:c r="A2" t="s"><x:v>0</x:v></x:c><x:c r="C2" t="s"><x:v>1</x:v></x:c></x:row>
                <x:row r="5"><x:c r="A5" t="s"><x:v>2</x:v></x:c><x:c r="B5" s="1"><x:v>40982</x:v></x:c><x:c r="C5" s="2"><x:v>40982.75</x:v></x:c><x:c r="D5" s="3"><x:v>12</x:v></x:c><x:c r="E5"><x:v>8.12345678E8</x:v></x:c><x:c r="F5" t="s"><x:v>3</x:v></x:c><x:c r="G5" s="1"/></x:row>
                <x:row><x:c><x:f>A2</x:f><x:v>7</x:v></x:c><x:c t="b"><x:v>1</x:v></x:c><x:c t="inlineStr"><x:is><x:t><![CDATA[a<b]]></x:t></x:is></x:c></x:row>
                </x:sheetData><x:legacy>"#,
            ),
        ]);
        assert_eq!(
            lignes(&octets),
            [
                (2, vec!["Nom".to_string(), String::new(), "Kabila".into()]),
                (
                    5,
                    ["Éél & Cie", "2012-03-14", "2012-03-14", "12", "812345678"]
                        .map(String::from)
                        .to_vec()
                ),
                (6, vec!["=7".into(), "VRAI".into(), "a<b".into()]),
            ]
        );
    }

    #[test]
    fn une_feuille_masquee_n_est_pas_lue() {
        let octets = classeur(&[(
            "xl/workbook.xml",
            r#"<workbook><sheets><sheet name="Listes" state="hidden" r:id="rId1"/></sheets></workbook>"#,
        )]);
        assert!(lire(&octets).is_err());
    }

    #[test]
    fn un_classeur_piege_est_refuse_sans_etre_developpe() {
        let refus = |octets: &[u8]| lire(octets).err().map(|e| e.code().to_string());
        let illisible = Some("IMPORT_FILE_UNREADABLE".to_string());
        // Une entité qui se cite elle-même, ou qui lit un fichier du serveur.
        let entite = classeur(&[(
            "xl/worksheets/sheet1.xml",
            r#"<!DOCTYPE x [<!ENTITY a SYSTEM "file:///etc/passwd">]><worksheet><sheetData/></worksheet>"#,
        )]);
        assert_eq!(refus(&entite), illisible);
        // Quelques kilo-octets qui en deviennent des dizaines de millions.
        let mut bombe = Ecriture::nouvelle();
        bombe.fichier("xl/workbook.xml", |xml| {
            for _ in 0..(DECOMPRESSE_MAX / 1_000 + 1_000) {
                xml.write_str(&" ".repeat(1_000))?;
            }
            Ok(())
        });
        let bombe = bombe.terminer();
        assert!(bombe.len() < 100_000, "{}", bombe.len());
        assert_eq!(refus(&bombe), illisible);
        // Mille colonnes.
        let large = classeur(&[(
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><sheetData><row r="1"><c r="ALL1" t="str"><v>x</v></c></row></sheetData></worksheet>"#,
        )]);
        assert_eq!(refus(&large), Some("IMPORT_FILE_TOO_LARGE".to_string()));
        // Une archive coupée ou retouchée, octet par octet : jamais de panique.
        let sain = classeur(&[(
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#,
        )]);
        assert!(lire(&sain).is_ok());
        // Les deux derniers octets disent la longueur d'un commentaire, que rien ne lit.
        for coupe in 0..sain.len() - 2 {
            assert!(lire(&sain[..coupe]).is_err(), "{coupe}");
            let mut retouche = sain.clone();
            retouche[coupe] ^= 0xFF;
            drop(lire(&retouche));
        }
    }

    #[test]
    fn un_petit_fichier_ne_fait_pas_travailler_le_serveur_des_heures() {
        // Un seul texte partagé, cité par des milliers de cellules.
        let long = format!("<sst><si><t>{}</t></si></sst>", "a".repeat(100_000));
        assert_eq!(chaines(&long).expect("lecture")[0].len(), 500);
        // Deux millions de `&` : chacun ouvre une entité que rien ne ferme.
        let debut = std::time::Instant::now();
        let signes = "&".repeat(2_000_000);
        assert_eq!(traduire(&signes), signes);
        assert!(debut.elapsed().as_secs() < 20, "{:?}", debut.elapsed());
        assert_eq!(traduire("&amp;&#xE9;&inconnue;é&;"), "&é&inconnue;é&;");
    }

    #[test]
    fn un_format_dit_s_il_montre_une_date() {
        for (format, attendu) in [
            ("dd/mm/yyyy", true),
            ("[$-40C]d mmm yy;@", true),
            ("General", false),
            ("0.00\" d\"", false),
            ("hh:mm:ss", false),
            ("[Red]0\\d", false),
        ] {
            assert_eq!(montre_une_date(format), attendu, "{format}");
        }
        assert_eq!(rang_de_colonne("B12"), Some(1));
        assert_eq!(rang_de_colonne("AA3"), Some(26));
        assert_eq!(rang_de_colonne("12"), None);
        assert_eq!(
            jour(Decimal::from(1), true),
            NaiveDate::from_ymd_opt(1904, 1, 2)
        );
    }
}
