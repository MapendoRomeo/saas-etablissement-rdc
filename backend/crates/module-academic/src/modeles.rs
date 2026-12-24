//! Structure usuelle de l'enseignement en RDC (FR-ACD-001), proposée à la
//! demande de l'école et modifiable ensuite. Ni section, ni matière, ni
//! coefficient : l'école les définit (BR-ACD-08).

pub struct CycleUsuel {
    pub code: &'static str,
    pub nom: &'static str,
    /// `(code, nom)`, dans l'ordre des années d'études.
    pub grades: &'static [(&'static str, &'static str)],
    pub section_exigee: bool,
}

const MATERNELLE: &[CycleUsuel] = &[CycleUsuel {
    code: "MAT",
    nom: "Maternelle",
    grades: &[
        ("1M", "1re maternelle"),
        ("2M", "2e maternelle"),
        ("3M", "3e maternelle"),
    ],
    section_exigee: false,
}];

const PRIMAIRE: &[CycleUsuel] = &[
    CycleUsuel {
        code: "ELEM",
        nom: "Degré élémentaire",
        grades: &[("1P", "1re primaire"), ("2P", "2e primaire")],
        section_exigee: false,
    },
    CycleUsuel {
        code: "MOY",
        nom: "Degré moyen",
        grades: &[("3P", "3e primaire"), ("4P", "4e primaire")],
        section_exigee: false,
    },
    CycleUsuel {
        code: "TERM",
        nom: "Degré terminal",
        grades: &[("5P", "5e primaire"), ("6P", "6e primaire")],
        section_exigee: false,
    },
];

const SECONDAIRE: &[CycleUsuel] = &[
    CycleUsuel {
        code: "EB",
        nom: "Éducation de base",
        grades: &[
            ("7EB", "7e éducation de base"),
            ("8EB", "8e éducation de base"),
        ],
        section_exigee: false,
    },
    CycleUsuel {
        code: "HUM",
        nom: "Humanités",
        grades: &[
            ("1H", "1re humanités"),
            ("2H", "2e humanités"),
            ("3H", "3e humanités"),
            ("4H", "4e humanités"),
        ],
        section_exigee: true,
    },
];

/// Cycles usuels d'un niveau d'enseignement ; vide si le niveau est inconnu.
pub fn cycles_usuels(niveau: &str) -> &'static [CycleUsuel] {
    match niveau {
        "maternelle" => MATERNELLE,
        "primaire" => PRIMAIRE,
        "secondaire" => SECONDAIRE,
        _ => &[],
    }
}

/// Niveaux reconnus, dans l'ordre de la scolarité.
pub const NIVEAUX: [&str; 3] = ["maternelle", "primaire", "secondaire"];

pub fn nom_niveau(code: &str) -> &'static str {
    match code {
        "maternelle" => "Maternelle",
        "primaire" => "Primaire",
        "secondaire" => "Secondaire",
        _ => "Autre niveau",
    }
}

/// Nom usuel d'une classe (FR-ACD-007) : « 1re Électronique A » quand une
/// section la distingue, sinon « 3e primaire B ».
pub fn nom_de_classe(grade: &str, section: Option<&str>, parallele: &str) -> String {
    let Some(section) = section else {
        return format!("{grade} {parallele}");
    };
    // « 1re humanités » : le rang suffit, la section dit le reste.
    let rang = grade
        .split_whitespace()
        .next()
        .filter(|mot| mot.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(grade);
    format!("{rang} {section} {parallele}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_structure_usuelle_suit_l_enseignement_en_rdc() {
        let grades =
            |niveau: &str| -> usize { cycles_usuels(niveau).iter().map(|c| c.grades.len()).sum() };
        assert_eq!(NIVEAUX.map(grades), [3, 6, 6]);
        assert_eq!(cycles_usuels("primaire").len(), 3);
        // Seules les humanités exigent une section.
        let exigeants: Vec<&str> = NIVEAUX
            .iter()
            .flat_map(|niveau| cycles_usuels(niveau))
            .filter(|cycle| cycle.section_exigee)
            .map(|cycle| cycle.code)
            .collect();
        assert_eq!(exigeants, ["HUM"]);
        assert!(cycles_usuels("universitaire").is_empty());
    }

    #[test]
    fn le_nom_usuel_d_une_classe_porte_la_section_quand_elle_existe() {
        assert_eq!(
            nom_de_classe("1re humanités", Some("Électronique"), "A"),
            "1re Électronique A"
        );
        assert_eq!(nom_de_classe("3e primaire", None, "Bis"), "3e primaire Bis");
        assert_eq!(
            nom_de_classe("Terminale", Some("Sciences"), "B"),
            "Terminale Sciences B"
        );
    }
}
