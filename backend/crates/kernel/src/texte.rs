//! Normalisation de texte pour la recherche et le tri alphabétique : casse et
//! accents ignorés, espaces réduits (DM-INV-042).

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

#[cfg(test)]
mod tests {
    use super::*;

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
