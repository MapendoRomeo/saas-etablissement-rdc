//! Contrôle du classeur produit : l'archive est relue comme le ferait un
//! tableur, à partir de son répertoire central.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use edition::{Classeur, Entete, Valeur};

fn nombre(octets: &[u8], position: usize, taille: usize) -> usize {
    octets[position..position + taille]
        .iter()
        .rev()
        .fold(0, |somme, octet| somme << 8 | usize::from(*octet))
}

/// Fichiers de l'archive, décompressés et contrôlés par leur somme.
fn fichiers(octets: &[u8]) -> BTreeMap<String, String> {
    let fin = octets.len() - 22;
    assert_eq!(&octets[fin..fin + 4], b"PK\x05\x06");
    let mut position = nombre(octets, fin + 16, 4);
    let mut fichiers = BTreeMap::new();
    for _ in 0..nombre(octets, fin + 10, 2) {
        assert_eq!(&octets[position..position + 4], b"PK\x01\x02");
        let longueur = nombre(octets, position + 28, 2);
        let nom = &octets[position + 46..position + 46 + longueur];
        let local = nombre(octets, position + 42, 4);
        assert_eq!(&octets[local..local + 4], b"PK\x03\x04");
        assert_eq!(
            octets[local + 14..local + 26],
            octets[position + 16..position + 28]
        );
        let debut = local + 30 + longueur;
        let compresse = &octets[debut..debut + nombre(octets, position + 20, 4)];
        let contenu = miniz_oxide::inflate::decompress_to_vec(compresse).expect("DEFLATE");
        assert_eq!(contenu.len(), nombre(octets, position + 24, 4));
        assert_eq!(
            crc32fast::hash(&contenu) as usize,
            nombre(octets, position + 16, 4)
        );
        fichiers.insert(
            String::from_utf8(nom.to_vec()).expect("nom"),
            String::from_utf8(contenu).expect("texte"),
        );
        position += 46 + longueur;
    }
    assert_eq!(position, fin);
    fichiers
}

/// Balise complète d'une cellule : `<c r="B4" …>…</c>`.
fn cellule<'a>(feuille: &'a str, reference: &str) -> &'a str {
    let debut = feuille
        .find(&format!(r#"<c r="{reference}""#))
        .unwrap_or_else(|| panic!("{reference} absente"));
    let fin = feuille[debut..].find("</c>").expect("cellule fermée");
    &feuille[debut..debut + fin]
}

fn jour(annee: i32, mois: u32, quantieme: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(annee, mois, quantieme).expect("date")
}

fn decimal(texte: &str) -> rust_decimal::Decimal {
    texte.parse().expect("décimal")
}

#[test]
fn les_nombres_et_les_dates_sont_de_vrais_nombres_et_de_vraies_dates() {
    let colonnes = [
        "Jour",
        "Mois",
        "Encaissé (USD)",
        "Encaissé (CDF)",
        "Présence (%)",
        "Taux",
        "Écrit le",
    ]
    .map(String::from);
    let entete = Entete {
        titre: "École Exemple · Journal",
        rappel: "Année 2026-2027 · Devise : USD",
        colonnes: &colonnes,
    };
    let instant = jour(2026, 12, 26).and_hms_opt(6, 0, 0).expect("heure");
    let ligne = vec![
        Valeur::Jour(jour(2026, 12, 24)),
        Valeur::Mois(jour(2026, 12, 1)),
        Valeur::Nombre(decimal("-1250.50"), 2),
        Valeur::Vide,
        Valeur::Nombre(decimal("94.35"), 1),
        Valeur::Exact(decimal("2847.55000000")),
        Valeur::Instant(instant),
    ];
    let total = vec![
        Valeur::texte("Total"),
        Valeur::Vide,
        Valeur::Nombre(decimal("-1250.50"), 2),
    ];
    let mut classeur = Classeur::nouveau();
    classeur.feuille("Journal", &entete, [ligne], &[total]);
    let fichiers = fichiers(&classeur.terminer());
    assert_eq!(
        fichiers.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "[Content_Types].xml",
            "_rels/.rels",
            "xl/_rels/workbook.xml.rels",
            "xl/styles.xml",
            "xl/workbook.xml",
            "xl/worksheets/sheet1.xml",
        ]
    );
    let feuille = &fichiers["xl/worksheets/sheet1.xml"];
    // Jours depuis le 30 décembre 1899 : 46 380 est le 24 décembre 2026.
    assert_eq!(cellule(feuille, "A4"), r#"<c r="A4" s="5"><v>46380</v>"#);
    assert_eq!(cellule(feuille, "B4"), r#"<c r="B4" s="6"><v>46357</v>"#);
    assert_eq!(cellule(feuille, "C4"), r#"<c r="C4" s="3"><v>-1250.50</v>"#);
    // Un pourcentage a une décimale, arrondie une seule fois.
    assert_eq!(cellule(feuille, "E4"), r#"<c r="E4" s="2"><v>94.4</v>"#);
    // Un taux de change garde toutes les siennes.
    assert_eq!(cellule(feuille, "F4"), r#"<c r="F4" s="4"><v>2847.55</v>"#);
    assert_eq!(cellule(feuille, "G4"), r#"<c r="G4" s="7"><v>46382.25</v>"#);
    assert!(
        !feuille.contains(r#"r="D4""#),
        "une valeur absente reste vide"
    );
    // Titre et filtres au-dessus, en-tête figé, total hors du filtre automatique.
    assert!(cellule(feuille, "A1").contains("École Exemple · Journal"));
    assert!(cellule(feuille, "A2").contains("Année 2026-2027 · Devise : USD"));
    assert!(feuille.contains(r#"<pane ySplit="3" topLeftCell="A4""#));
    assert!(feuille.contains(r#"<autoFilter ref="A3:G4"/>"#));
    assert_eq!(
        cellule(feuille, "C5"),
        r#"<c r="C5" s="11"><v>-1250.50</v>"#
    );
}

#[test]
fn un_texte_saisi_reste_du_texte() {
    let saisies = [
        "=1+1",
        "+243 990 000 000",
        "-5",
        "@SUM(A1)",
        "007",
        "<b>A & \"B\"</b>",
        "deux\nlignes\u{0}",
        "lot_x0041_",
    ];
    let mut classeur = Classeur::nouveau();
    classeur.feuille(
        "Élèves",
        &Entete {
            titre: "Élèves",
            rappel: "",
            colonnes: &["Nom".to_string()],
        },
        saisies
            .map(String::from)
            .into_iter()
            .chain(["Motif ".repeat(20)])
            .map(|saisie| vec![Valeur::texte(saisie)]),
        &[],
    );
    let fichiers = fichiers(&classeur.terminer());
    let feuille = &fichiers["xl/worksheets/sheet1.xml"];
    assert!(!feuille.contains("<f>"), "aucune formule");
    let ecrits = [
        "=1+1",
        "+243 990 000 000",
        "-5",
        "@SUM(A1)",
        "007",
        "&lt;b&gt;A &amp; &quot;B&quot;&lt;/b&gt;",
        "deux\nlignes",
        // Sans cela, Excel afficherait « lotA ».
        "lot_x005F_x0041_",
    ];
    for (rang, texte) in ecrits.into_iter().enumerate() {
        let reference = format!("A{}", rang + 4);
        assert_eq!(
            cellule(feuille, &reference),
            format!(
                r#"<c r="{reference}" s="0" t="inlineStr"><is><t xml:space="preserve">{texte}</t></is>"#
            )
        );
    }
    // Un texte plus large que sa colonne passe à la ligne au lieu d'être caché.
    assert!(cellule(feuille, "A12").starts_with(r#"<c r="A12" s="20" t="inlineStr">"#));
    // Modifié à la main, il reste un texte : c'est l'apostrophe d'Excel.
    assert!(fichiers["xl/styles.xml"].contains(r#"<xf numFmtId="49" quotePrefix="1""#));
}

#[test]
fn chaque_feuille_a_un_nom_court_et_unique() {
    let mut classeur = Classeur::nouveau();
    let colonnes = ["Classe".to_string()];
    for nom in [
        "Encaissements par mode de paiement",
        "Encaissements par mode de paiement",
        "Arriérés : 2026/2027",
        "",
        "Anticonstitutionnellement-écrit-ici",
        "Journal d'audit",
        "'Entre apostrophes'",
    ] {
        let entete = Entete {
            titre: nom,
            rappel: "",
            colonnes: &colonnes,
        };
        classeur.feuille(nom, &entete, [vec![Valeur::texte("1re A")]], &[]);
    }
    let fichiers = fichiers(&classeur.terminer());
    let noms: Vec<&str> = fichiers["xl/workbook.xml"]
        .split(r#"<sheet name=""#)
        .skip(1)
        .filter_map(|suite| suite.split('"').next())
        .collect();
    assert_eq!(
        noms,
        [
            "Encaissements par mode",
            "Encaissements par mode (2)",
            "Arriérés 2026 2027",
            "Feuille",
            "Anticonstitutionnellement-écrit",
            "Journal d'audit",
            "Entre apostrophes",
        ]
    );
    assert!(noms.iter().all(|nom| nom.chars().count() <= 31));
    assert!(fichiers.contains_key("xl/worksheets/sheet5.xml"));
}

#[test]
fn une_longue_liste_est_entiere_compressee_et_reproductible() {
    let produire = || {
        let mut classeur = Classeur::nouveau();
        classeur.feuille(
            "Liste",
            &Entete {
                titre: "Liste",
                rappel: "",
                colonnes: &["Rang", "Nom"].map(String::from),
            },
            (1..=20_000).map(|rang| vec![Valeur::Entier(rang), Valeur::texte("Kabila Aline")]),
            &[],
        );
        classeur.terminer()
    };
    let octets = produire();
    assert!(octets.len() < 400_000, "{} octets", octets.len());
    assert_eq!(octets, produire());
    let fichiers = fichiers(&octets);
    let feuille = &fichiers["xl/worksheets/sheet1.xml"];
    assert_eq!(feuille.matches("<row ").count(), 20_003);
    assert_eq!(
        cellule(feuille, "A20003"),
        r#"<c r="A20003" s="1"><v>20000</v>"#
    );
    assert!(feuille.contains(r#"<autoFilter ref="A3:B20003"/>"#));
}
