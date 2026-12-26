//! Fichiers rendus à l'école : le modèle à remplir, et ses lignes annotées.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use edition::{Classeur, Entete, TYPE_CLASSEUR, Valeur};
use kernel::texte::champ_csv;

use super::analyse::{Categorie, Classe};
use super::colonnes::{COLONNES, Colonne, TITRE_ANNOTATION, Valeurs};

const SEPARATEUR: char = ';';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Xlsx,
    Csv,
}

impl Format {
    pub const CODES: [&str; 2] = ["xlsx", "csv"];

    /// Excel, sauf demande contraire.
    pub fn depuis(code: Option<&str>) -> Self {
        if code == Some("csv") {
            Self::Csv
        } else {
            Self::Xlsx
        }
    }
}

/// Fichier à enregistrer ; `nom` sans extension.
pub fn fichier(nom: &str, format: Format, octets: Vec<u8>) -> Response {
    let (genre, extension) = match format {
        Format::Xlsx => (TYPE_CLASSEUR, "xlsx"),
        Format::Csv => ("text/csv; charset=utf-8", "csv"),
    };
    (
        [
            (header::CONTENT_TYPE, genre.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}.{extension}\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        octets,
    )
        .into_response()
}

fn csv(lignes: impl IntoIterator<Item = Vec<String>>) -> Vec<u8> {
    // Sans cette marque, Excel lit les accents de travers.
    let mut sortie = String::from('\u{FEFF}');
    for ligne in lignes {
        let champs: Vec<String> = ligne.iter().map(|c| champ_csv(c, SEPARATEUR)).collect();
        sortie.push_str(&champs.join(";"));
        sortie.push_str("\r\n");
    }
    sortie.into_bytes()
}

/// Modèle à remplir, avec un exemple, et les classes et catégories de cette école.
pub fn modele(
    format: Format,
    annee: &str,
    classes: &[Classe],
    categories: &[Categorie],
) -> Vec<u8> {
    let colonnes: Vec<&Colonne> = COLONNES.iter().filter(|colonne| colonne.modele).collect();
    let titres: Vec<String> = colonnes.iter().map(|c| c.titre_du_modele()).collect();
    let exemple: Vec<String> = colonnes
        .iter()
        .map(|colonne| match (colonne.cle, classes.first()) {
            ("class", Some(classe)) => classe.nom.clone(),
            _ => colonne.exemple.to_string(),
        })
        .collect();
    if format == Format::Csv {
        return csv([titres, exemple]);
    }
    let mut classeur = Classeur::nouveau();
    classeur.feuille(
        "Élèves",
        &Entete {
            titre: "Élèves à importer",
            rappel: "Une ligne par élève, sous les titres. Les colonnes marquées * sont obligatoires. La ligne d'exemple n'est jamais importée.",
            colonnes: &titres,
        },
        [exemple.into_iter().map(Valeur::texte).collect()],
        &[],
    );
    let admis = [
        classes.iter().map(|c| c.nom.as_str()).collect::<Vec<_>>(),
        categories.iter().map(|c| c.nom.as_str()).collect(),
        vec!["M", "F"],
        vec![
            "Père",
            "Mère",
            "Tuteur légal",
            "Grand-parent",
            "Frère ou sœur",
            "Oncle ou tante",
            "Autre",
        ],
    ];
    let hauteur = admis.iter().map(Vec::len).max().unwrap_or(0);
    classeur.feuille(
        "Valeurs admises",
        &Entete {
            titre: "Valeurs admises",
            rappel: "Les classes ouvertes et les catégories de l'école, telles qu'elles sont aujourd'hui.",
            colonnes: &[
                format!("Classes {annee}"),
                "Catégories".into(),
                "Sexe".into(),
                "Lien du tuteur".into(),
            ],
        },
        (0..hauteur).map(|rang| {
            admis
                .iter()
                .map(|liste| liste.get(rang).map_or(Valeur::Vide, |v| Valeur::texte(*v)))
                .collect()
        }),
        &[],
    );
    classeur.feuille(
        "Mode d'emploi",
        &Entete {
            titre: "Mode d'emploi",
            rappel: "Rien n'est enregistré au dépôt : vous relisez et corrigez chaque ligne avant de confirmer.",
            colonnes: &["Colonne", "Obligatoire", "Ce qu'on y écrit"].map(String::from),
        },
        colonnes.iter().map(|colonne| {
            vec![
                Valeur::texte(colonne.titre),
                Valeur::texte(if colonne.requise { "Oui" } else { "" }),
                Valeur::texte(colonne.aide),
            ]
        }),
        &[],
    );
    classeur.terminer()
}

/// Lignes qui restent à importer, chacune avec ce qu'il faut y corriger. Le fichier se
/// dépose de nouveau tel quel.
pub fn annote(format: Format, titre: &str, lignes: &[(String, &Valeurs)]) -> Vec<u8> {
    // Une colonne reconnue hors du modèle n'apparaît que si le fichier la remplit.
    let colonnes: Vec<&Colonne> = COLONNES
        .iter()
        .filter(|colonne| colonne.modele || lignes.iter().any(|(_, v)| v.contains_key(colonne.cle)))
        .collect();
    let titres: Vec<String> = std::iter::once(TITRE_ANNOTATION.to_string())
        .chain(colonnes.iter().map(|colonne| colonne.titre_du_modele()))
        .collect();
    let rangees = lignes.iter().map(|(annotation, valeurs)| {
        std::iter::once(annotation.clone())
            .chain(
                colonnes
                    .iter()
                    .map(|colonne| valeurs.get(colonne.cle).cloned().unwrap_or_default()),
            )
            .collect::<Vec<String>>()
    });
    if format == Format::Csv {
        return csv(std::iter::once(titres).chain(rangees));
    }
    let mut classeur = Classeur::nouveau();
    classeur.feuille(
        "Élèves",
        &Entete {
            titre,
            rappel: "Corrigez les lignes annotées, enregistrez, puis déposez ce fichier de nouveau.",
            colonnes: &titres,
        },
        rangees.map(|rangee| rangee.into_iter().map(Valeur::texte).collect()),
        &[],
    );
    classeur.terminer()
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::super::{colonnes, fichier as lecture};
    use super::*;

    fn relire(octets: &[u8]) -> Result<colonnes::Tableau, socle::ErreurApi> {
        colonnes::interpreter(lecture::lire(octets).expect("lecture"))
    }

    #[test]
    fn le_modele_se_relit_et_son_exemple_n_est_pas_un_eleve() {
        let classes = [Classe {
            id: Uuid::nil(),
            nom: "1re A".into(),
            capacite: None,
            effectif: 0,
        }];
        for format in [Format::Xlsx, Format::Csv] {
            let octets = modele(format, "2026-2027", &classes, &[]);
            let erreur = relire(&octets).expect_err("aucun élève");
            assert_eq!(erreur.code(), "IMPORT_EMPTY", "{format:?}");
        }
        let texte = String::from_utf8(modele(Format::Csv, "", &classes, &[])).expect("texte");
        assert!(
            texte.starts_with("\u{FEFF}Nom *;Post-nom;Prénom *;Sexe *;"),
            "{texte}"
        );
        assert!(texte.contains(";1re A;"), "{texte}");
    }

    #[test]
    fn le_fichier_annote_se_depose_de_nouveau_sans_rien_perdre() {
        let valeurs: Valeurs = [
            ("last_name", "=1+1"),
            ("first_name", "Zoé \"Zo\"; dite"),
            ("guardian1_phone", "+243 812 345 678"),
            ("nationality", "Congolaise"),
        ]
        .map(|(cle, valeur)| (cle.to_string(), valeur.to_string()))
        .into();
        for format in [Format::Xlsx, Format::Csv] {
            let octets = annote(format, "liste.csv", &[("Nom : formule".into(), &valeurs)]);
            let tableau = relire(&octets).expect("lecture");
            assert_eq!(tableau.lignes[0].1, valeurs, "{format:?}");
            assert!(tableau.ignorees.is_empty(), "{:?}", tableau.ignorees);
        }
        // Aucune cellule du CSV ne s'exécute dans un tableur.
        let texte = annote(Format::Csv, "", &[(String::new(), &valeurs)]);
        assert!(String::from_utf8_lossy(&texte).contains(";'=1+1;"));
    }
}
