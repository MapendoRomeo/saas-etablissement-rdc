//! Montants en toutes lettres pour les reçus, avec l'usage congolais
//! (« septante », « nonante »).

use kernel::Devise;

const UNITES: [&str; 20] = [
    "zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze",
    "douze", "treize", "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf",
];
const DIZAINES: [&str; 10] = [
    "",
    "dix",
    "vingt",
    "trente",
    "quarante",
    "cinquante",
    "soixante",
    "septante",
    "quatre-vingt",
    "nonante",
];

/// 125 050 centimes USD → « mille deux cent cinquante dollars américains et
/// cinquante cents ». Le montant est attendu positif.
pub fn montant_en_lettres(montant_mineur: i64, devise: Devise) -> String {
    let montant = montant_mineur.unsigned_abs();
    let diviseur = 10_u64.pow(devise.exposant());
    let (entier, fraction) = (montant / diviseur, montant % diviseur);
    let (singulier, pluriel) = match devise {
        Devise::Usd => ("dollar américain", "dollars américains"),
        Devise::Cdf => ("franc congolais", "francs congolais"),
    };
    let liaison = if entier >= 1_000_000 && entier.is_multiple_of(1_000_000) {
        "de "
    } else {
        ""
    };
    let mut texte = format!(
        "{} {liaison}{}",
        nombre(entier),
        if entier < 2 { singulier } else { pluriel }
    );
    if fraction > 0 {
        texte.push_str(&format!(
            " et {} {}",
            nombre(fraction),
            if fraction < 2 { "cent" } else { "cents" }
        ));
    }
    texte
}

fn nombre(valeur: u64) -> String {
    if valeur == 0 {
        return UNITES[0].to_string();
    }
    let mut parties = Vec::new();
    let mut reste = valeur;
    for (palier, nom) in [
        (1_000_000_000_000, "billion"),
        (1_000_000_000, "milliard"),
        (1_000_000, "million"),
    ] {
        let quotient = reste / palier;
        if quotient > 0 {
            let marque = if quotient > 1 { "s" } else { "" };
            parties.push(format!("{} {nom}{marque}", nombre(quotient)));
            reste %= palier;
        }
    }
    let milliers = reste / 1_000;
    if milliers == 1 {
        parties.push("mille".to_string());
    } else if milliers > 1 {
        // « mille » étant invariable, « cent » et « vingt » le restent devant lui.
        parties.push(format!("{} mille", centaines(milliers, false)));
    }
    if !reste.is_multiple_of(1_000) {
        parties.push(centaines(reste % 1_000, true));
    }
    parties.join(" ")
}

/// Nombre de 1 à 999 ; `finale` autorise le pluriel de « cent » et « vingt ».
fn centaines(valeur: u64, finale: bool) -> String {
    let (cent, reste) = (valeur / 100, valeur % 100);
    let mut parties = Vec::new();
    if cent == 1 {
        parties.push("cent".to_string());
    } else if cent > 1 {
        let marque = if reste == 0 && finale { "s" } else { "" };
        parties.push(format!("{} cent{marque}", mot(cent)));
    }
    if reste > 0 {
        parties.push(dizaines(reste, finale));
    }
    parties.join(" ")
}

fn dizaines(valeur: u64, finale: bool) -> String {
    if valeur < 20 {
        return mot(valeur).to_string();
    }
    let (dizaine, unite) = (valeur / 10, valeur % 10);
    let base = DIZAINES[usize::try_from(dizaine).unwrap_or(0)];
    match (dizaine, unite) {
        (8, 0) if finale => "quatre-vingts".to_string(),
        (_, 0) => base.to_string(),
        (8, _) => format!("{base}-{}", mot(unite)),
        (_, 1) => format!("{base} et un"),
        _ => format!("{base}-{}", mot(unite)),
    }
}

fn mot(valeur: u64) -> &'static str {
    UNITES[usize::try_from(valeur).unwrap_or(0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_nombres_suivent_les_accords_et_l_usage_congolais() {
        for (valeur, attendu) in [
            (0, "zéro"),
            (21, "vingt et un"),
            (71, "septante et un"),
            (80, "quatre-vingts"),
            (81, "quatre-vingt-un"),
            (99, "nonante-neuf"),
            (200, "deux cents"),
            (201, "deux cent un"),
            (1_000, "mille"),
            (1_180, "mille cent quatre-vingts"),
            (80_000, "quatre-vingt mille"),
            (200_000, "deux cent mille"),
            (
                285_430,
                "deux cent quatre-vingt-cinq mille quatre cent trente",
            ),
            (1_000_000, "un million"),
            (200_000_000, "deux cents millions"),
            (3_002_015, "trois millions deux mille quinze"),
        ] {
            assert_eq!(nombre(valeur), attendu, "{valeur}");
        }
    }

    #[test]
    fn les_devises_suivent_leur_unite_mineure() {
        assert_eq!(
            montant_en_lettres(100_000, Devise::Cdf),
            "cent mille francs congolais"
        );
        assert_eq!(
            montant_en_lettres(2_000_000, Devise::Cdf),
            "deux millions de francs congolais"
        );
        assert_eq!(
            montant_en_lettres(3_512, Devise::Usd),
            "trente-cinq dollars américains et douze cents"
        );
        assert_eq!(
            montant_en_lettres(101, Devise::Usd),
            "un dollar américain et un cent"
        );
    }
}
