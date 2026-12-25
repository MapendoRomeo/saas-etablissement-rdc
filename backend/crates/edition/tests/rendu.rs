//! Contrôle du fichier produit : le contenu des pages est relu depuis le PDF.

use edition::{
    Bloc, Cadre, Cellule, Colonne, Document, ErreurImage, Format, Image, Marges, Quadrillage,
    Style, Tableau,
};

/// Flux décompressés, un par page.
fn pages(pdf: &[u8]) -> Vec<Vec<u8>> {
    let mut flux = Vec::new();
    let mut reste = pdf;
    while let Some(debut) = position(reste, b"\nstream\n") {
        let suite = &reste[debut + 8..];
        let fin = position(suite, b"\nendstream").expect("flux fermé");
        if let Ok(contenu) = miniz_oxide::inflate::decompress_to_vec_zlib(&suite[..fin])
            && position(&contenu, b" Tj").is_some()
        {
            flux.push(contenu);
        }
        reste = &suite[fin..];
    }
    flux
}

fn position(contenu: &[u8], motif: &[u8]) -> Option<usize> {
    contenu
        .windows(motif.len())
        .position(|fenetre| fenetre == motif)
}

/// Textes d'une page, dans l'ordre d'écriture.
fn textes(page: &[u8]) -> Vec<String> {
    let mut textes = Vec::new();
    for ligne in page.split(|octet| *octet == b'\n') {
        let Some(operande) = ligne.strip_suffix(b" Tj") else {
            continue;
        };
        let octets: Vec<u8> = if operande.starts_with(b"<") {
            operande[1..operande.len() - 1]
                .chunks(2)
                .map(|paire| {
                    u8::from_str_radix(std::str::from_utf8(paire).expect("hexadécimal"), 16)
                        .expect("hexadécimal")
                })
                .collect()
        } else {
            operande[1..operande.len() - 1]
                .iter()
                .copied()
                .filter(|o| *o != b'\\')
                .collect()
        };
        // Latin-1 suffit pour ces textes d'essai.
        textes.push(octets.into_iter().map(char::from).collect());
    }
    textes
}

fn tableau(lignes: usize) -> Tableau {
    let mut tableau = Tableau::nouveau(vec![
        Colonne::part("Désignation", 1.0),
        Colonne::fixe("Montant", 30.0).a_droite(),
    ]);
    for rang in 1..=lignes {
        tableau.ligne([format!("ligne {rang}"), rang.to_string()]);
    }
    tableau
}

fn document(lignes: usize) -> Vec<u8> {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
    doc.titre("Relevé")
        .auteur("École")
        .propriete("Reference", "R-1");
    doc.pied("Relevé R-1");
    doc.rappel("École", "Relevé R-1 (suite)");
    doc.paragraphe("Relevé des opérations", &Style::titre().centre());
    let mut tableau = tableau(lignes);
    tableau.total(["Total", "fin"]);
    doc.tableau(&tableau);
    doc.terminer()
}

#[test]
fn les_memes_donnees_donnent_les_memes_octets() {
    assert_eq!(document(40), document(40));
    assert_ne!(document(40), document(41));
}

#[test]
fn le_document_porte_ses_metadonnees() {
    let pdf = document(1);
    assert!(position(&pdf, b"/Title").is_some());
    assert!(position(&pdf, b"/Reference (R-1)").is_some());
    assert!(position(&pdf, b"/Lang (fr)").is_some());
    // Aucune date : rien dans le fichier ne dépend de l'heure d'édition.
    assert!(position(&pdf, b"/CreationDate").is_none());
}

#[test]
fn un_long_tableau_repete_son_en_tete_et_ne_perd_aucune_ligne() {
    let pdf = document(130);
    let pages: Vec<Vec<String>> = pages(&pdf).iter().map(|page| textes(page)).collect();
    assert_eq!(pages.len(), 3);
    for (rang, page) in pages.iter().enumerate() {
        assert_eq!(
            page.iter().filter(|texte| *texte == "Désignation").count(),
            1
        );
        assert!(page.contains(&format!("Page {}/3", rang + 1)));
        assert_eq!(page.contains(&"Relevé R-1 (suite)".to_owned()), rang > 0);
    }
    let lignes: Vec<String> = pages
        .concat()
        .into_iter()
        .filter(|texte| texte.starts_with("ligne "))
        .collect();
    let attendues: Vec<String> = (1..=130).map(|rang| format!("ligne {rang}")).collect();
    assert_eq!(lignes, attendues);
}

#[test]
fn le_total_nest_jamais_seul_sur_une_page() {
    for nombre in 1..=120 {
        let pdf = document(nombre);
        let derniere = textes(pages(&pdf).last().expect("une page"));
        let total = derniere
            .iter()
            .position(|texte| texte == "Total")
            .expect("total");
        assert!(
            derniere[..total]
                .iter()
                .any(|texte| texte.starts_with("ligne ")),
            "{nombre}"
        );
    }
}

#[test]
fn un_intertitre_nest_jamais_seul_en_bas_dune_page() {
    for avant in 1..=60 {
        let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
        let mut tableau = tableau(avant);
        tableau.groupe("Groupe").ligne(["suite", "1"]);
        doc.tableau(&tableau);
        let pdf = doc.terminer();
        for page in pages(&pdf) {
            let page = textes(&page);
            assert_eq!(
                page.contains(&"Groupe".to_owned()),
                page.contains(&"suite".to_owned()),
                "{avant}"
            );
        }
    }
}

#[test]
fn une_cellule_plus_haute_quune_page_est_poursuivie() {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
    let texte: Vec<String> = (1..=150).map(|rang| format!("mot{rang}")).collect();
    let mut tableau = tableau(0);
    tableau.ligne([texte.join("\n"), "1".to_owned()]);
    doc.tableau(&tableau);
    let pdf = doc.terminer();
    let pages = pages(&pdf);
    assert!(pages.len() > 1);
    let lus: Vec<String> = pages
        .iter()
        .flat_map(|page| textes(page))
        .filter(|texte| texte.starts_with("mot"))
        .collect();
    assert_eq!(lus, texte);
}

#[test]
fn chaque_section_a_sa_pagination_et_son_filigrane() {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
    for eleve in ["A", "B"] {
        doc.nouvelle_section();
        doc.pied(format!("Bulletin {eleve}"));
        if eleve == "A" {
            doc.filigrane("BROUILLON");
        }
        doc.paragraphe(eleve, &Style::corps());
        doc.saut_de_page();
        doc.paragraphe("suite", &Style::corps());
    }
    let pdf = doc.terminer();
    let pages: Vec<Vec<String>> = pages(&pdf).iter().map(|page| textes(page)).collect();
    assert_eq!(pages.len(), 4);
    for (page, (pied, numero)) in pages.iter().zip([
        ("Bulletin A", "Page 1/2"),
        ("Bulletin A", "Page 2/2"),
        ("Bulletin B", "Page 1/2"),
        ("Bulletin B", "Page 2/2"),
    ]) {
        assert!(page.contains(&pied.to_owned()));
        assert!(page.contains(&numero.to_owned()));
        assert_eq!(page.contains(&"BROUILLON".to_owned()), pied == "Bulletin A");
    }
}

#[test]
fn un_bloc_reserve_ne_se_separe_pas() {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
    doc.espace(doc.reste() - 20.0);
    assert!(!doc.reserver(20.0));
    assert!(doc.reserver(20.1));
    assert_eq!(doc.nombre_de_pages(), 2);
    // Un bloc plus haut qu'une page n'ajoute pas de pages vides sans fin.
    assert!(!doc.reserver(5000.0));
}

#[test]
fn les_blocs_cote_a_cote_descendent_au_plus_bas() {
    let mut doc = Document::nouveau(Format::A4Paysage, Marges::toutes(10.0));
    let depart = doc.position();
    doc.colonnes(
        5.0,
        &[
            Bloc::nouveau(1.0).ligne("une ligne", Style::corps()),
            Bloc::nouveau(1.0)
                .ligne("première", Style::corps())
                .ligne("deuxième", Style::corps()),
        ],
    );
    let ligne = Document::hauteur("x", &Style::corps(), 100.0);
    assert!((doc.position() - depart - 2.0 * ligne).abs() < 0.001);
    doc.champs(
        3,
        &[("Nom", "A"), ("Classe", "B"), ("Sexe", "F"), ("Né le", "C")],
        &Style::corps(),
    );
    doc.rectangle(
        10.0,
        100.0,
        50.0,
        10.0,
        Cadre {
            trait_pt: Some(0.5),
            fond: Some(0.9),
        },
    );
    let pdf = doc.terminer();
    let page = textes(&pages(&pdf)[0]);
    assert_eq!(page.len(), 3 + 8);
}

#[test]
fn un_en_tete_se_place_a_droite_du_logo_et_descend_sous_lui() {
    let en_tete = |avec_logo: bool| {
        let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
        let depart = doc.position();
        let logo = avec_logo.then(|| {
            let image = Image::lire(&png(png::ColorType::Rgba, &[200; 16])).expect("PNG");
            doc.ajouter_image(image)
        });
        let blocs = vec![
            Bloc::nouveau(3.0).ligne("École", Style::corps()),
            Bloc::nouveau(2.0).ligne("FACTURE", Style::corps()),
        ];
        doc.colonnes_avec_logo(logo, 36.0, 8.0, blocs);
        let descente = doc.position() - depart;
        (descente, pages(&doc.terminer())[0].clone())
    };
    // Abscisse du premier texte, en points.
    let abscisse = |page: &[u8]| -> f64 {
        let deplacement = page
            .split(|octet| *octet == b'\n')
            .find_map(|ligne| ligne.strip_suffix(b" Td"))
            .expect("position du texte");
        let deplacement = std::str::from_utf8(deplacement).expect("nombres");
        let x = deplacement.split(' ').next().expect("abscisse");
        x.parse().expect("nombre")
    };
    let (sans, page_sans) = en_tete(false);
    let (avec, page_avec) = en_tete(true);
    assert!((sans - Document::hauteur("x", &Style::corps(), 50.0)).abs() < 0.001);
    assert!((avec - 18.0).abs() < 0.001, "un logo carré fait 18 mm");
    // 18 mm de logo et 8 mm de gouttière.
    let decalage = (abscisse(&page_avec) - abscisse(&page_sans)) * 25.4 / 72.0;
    assert!((decalage - 26.0).abs() < 0.05, "{decalage} mm");
}

#[test]
fn les_cellules_fusionnees_et_les_lignes_incompletes_sont_admises() {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
    let mut tableau = Tableau::nouveau(vec![
        Colonne::fixe("A", 400.0),
        Colonne::fixe("B", 100.0),
        Colonne::part("C", 1.0),
    ])
    .quadrillage(Quadrillage::Complet);
    tableau.ligne([Cellule::from("fusion").sur(9)]);
    tableau.ligne(["seule"]);
    tableau.ligne(["1", "2", "3", "de trop"]);
    doc.tableau(&tableau);
    doc.tableau(&Tableau::nouveau(Vec::new()));
    let page = textes(&pages(&doc.terminer())[0]);
    assert!(page.contains(&"fusion".to_owned()) && page.contains(&"seule".to_owned()));
    assert!(!page.contains(&"de trop".to_owned()));
}

/// PNG de 2 × 2 pixels, avec ou sans transparence.
fn png(couleur: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut fichier = Vec::new();
    let mut codeur = png::Encoder::new(&mut fichier, 2, 2);
    codeur.set_color(couleur);
    codeur.set_depth(png::BitDepth::Eight);
    codeur
        .write_header()
        .and_then(|mut ecrivain| ecrivain.write_image_data(pixels))
        .expect("PNG d'essai");
    fichier
}

#[test]
fn un_logo_png_ou_jpeg_est_incorpore_une_seule_fois() {
    let mut doc = Document::nouveau(Format::A4Portrait, Marges::toutes(12.0));
    let logo = Image::lire(&png(png::ColorType::Rgba, &[200; 16])).expect("PNG transparent");
    let id = doc.ajouter_image(logo);
    let (largeur, hauteur) = doc.poser_image(id, 12.0, 12.0, 30.0, 18.0);
    assert!((largeur - 18.0).abs() < 0.001 && (hauteur - 18.0).abs() < 0.001);
    doc.poser_image(id, 60.0, 12.0, 30.0, 18.0);
    let pdf = doc.terminer();
    let nombre = |motif: &[u8]| pdf.windows(motif.len()).filter(|f| *f == motif).count();
    assert_eq!(
        nombre(b"/Subtype /Image"),
        2,
        "l'image et son masque de transparence"
    );
    assert_eq!(nombre(b"/SMask"), 1);

    // En-tête JPEG minimal : trame de 16 × 8 en trois composantes.
    let jpeg = |composantes: u8| {
        let mut octets = vec![
            0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 17, 8, 0, 8, 0, 16,
        ];
        octets.push(composantes);
        octets.extend([0; 12]);
        octets
    };
    assert!(Image::lire(&jpeg(3)).is_ok());
    assert_eq!(
        Image::lire(&jpeg(4)).err(),
        Some(ErreurImage::CouleursNonGerees)
    );
}

#[test]
fn une_image_inutilisable_est_refusee_sans_panique() {
    assert_eq!(Image::lire(b"GIF89a").err(), Some(ErreurImage::Illisible));
    assert_eq!(Image::lire(b"").err(), Some(ErreurImage::Illisible));
    let entier = png(png::ColorType::Rgb, &[10; 12]);
    for fin in 0..entier.len() - 12 {
        assert!(
            Image::lire(&entier[..fin]).is_err(),
            "PNG coupé à {fin} octets"
        );
    }
    // Dimensions annoncées énormes : refusées avant toute décompression.
    let geante = [
        0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0xFF, 0xFF, 0xFF, 0xFF, 3, 0, 0, 0, 0,
    ];
    assert_eq!(Image::lire(&geante).err(), Some(ErreurImage::TropGrande));
}
