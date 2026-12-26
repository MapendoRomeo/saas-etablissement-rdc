//! Normalisation de texte pour la recherche et le tri alphabétique : casse et
//! accents ignorés, espaces réduits (DM-INV-042). Champs des fichiers CSV.

/// « Kabila  ÉLODIE » → « kabila elodie ».
pub fn normaliser(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len());
    for caractere in texte.chars().flat_map(char::to_lowercase) {
        match caractere {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => sortie.push('a'),
            'ç' => sortie.push('c'),
            'è' | 'é' | 'ê' | 'ë' => sortie.push('e'),
            'ì' | 'í' | 'î' | 'ï' => sortie.push('i'),
            'ñ' => sortie.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => sortie.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => sortie.push('u'),
            'ý' | 'ÿ' => sortie.push('y'),
            'œ' => sortie.push_str("oe"),
            'æ' => sortie.push_str("ae"),
            // Signes diacritiques combinants (texte décomposé, clavier iOS).
            '\u{0300}'..='\u{036f}' => {}
            '’' | '\'' | '-' | '_' | '.' | ',' => sortie.push(' '),
            autre => sortie.push(autre),
        }
    }
    sortie.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Clé `persons.search_name` : nom, post-nom puis prénom.
pub fn cle_recherche(nom: &str, post_nom: Option<&str>, prenom: &str) -> String {
    normaliser(&format!("{nom} {} {prenom}", post_nom.unwrap_or_default()))
}

/// Nom affiché : « Nom Post-nom Prénom ».
pub fn nom_affiche(nom: &str, post_nom: Option<&str>, prenom: &str) -> String {
    [nom, post_nom.unwrap_or_default(), prenom]
        .iter()
        .map(|partie| partie.trim())
        .filter(|partie| !partie.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Champ d'un fichier CSV : guillemets de la RFC 4180, et apostrophe devant un
/// texte qu'un tableur lirait comme une formule.
pub fn champ_csv(valeur: &str, separateur: char) -> String {
    let formule = valeur
        .trim_start_matches(' ')
        .starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠']);
    let neutralise = if formule {
        format!("'{valeur}")
    } else {
        valeur.to_string()
    };
    if neutralise.contains([separateur, '"', '\n', '\r']) {
        format!("\"{}\"", neutralise.replace('"', "\"\""))
    } else {
        neutralise
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_champ_csv_est_echappe_et_ne_contient_aucune_formule() {
        for (valeur, attendu) in [
            ("Kabila Aline", "Kabila Aline"),
            ("iam.role_assigned", "iam.role_assigned"),
            ("a,b", "a,b"),
            ("a;b", "\"a;b\""),
            ("ligne1\nligne2", "\"ligne1\nligne2\""),
            ("il a dit \"non\"", "\"il a dit \"\"non\"\"\""),
            ("=1+1", "'=1+1"),
            ("+33600000000", "'+33600000000"),
            ("-5", "'-5"),
            ("  @SUM(A1)", "'  @SUM(A1)"),
            ("＝1+1", "'＝1+1"),
            ("\t=1+1", "'\t=1+1"),
            ("=CMD();x", "\"'=CMD();x\""),
        ] {
            assert_eq!(champ_csv(valeur, ';'), attendu, "{valeur:?}");
        }
        assert_eq!(champ_csv("a,b", ','), "\"a,b\"");
    }

    #[test]
    fn la_recherche_ignore_casse_accents_et_ponctuation() {
        assert_eq!(normaliser("  Kabila  ÉLODIE "), "kabila elodie");
        assert_eq!(normaliser("N'Goma-Tshisekedi"), "n goma tshisekedi");
        assert_eq!(normaliser("e\u{0301}lodie"), normaliser("élodie"));
    }

    #[test]
    fn la_cle_suit_l_ordre_nom_post_nom_prenom() {
        assert_eq!(
            cle_recherche("Mbuyi", Some("wa"), "Benoît"),
            "mbuyi wa benoit"
        );
        assert_eq!(cle_recherche("Mbuyi", None, "Benoît"), "mbuyi benoit");
        assert_eq!(nom_affiche("Mbuyi", Some(" "), "Benoît"), "Mbuyi Benoît");
    }
}
