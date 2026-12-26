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

/// Morceau du nom d'une classe, choisi par l'école (FR-ACD-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Morceau {
    /// « 1re » quand la section dit le reste, « 3e primaire » sinon.
    Annee,
    AnneeComplete,
    AnneeCourte,
    AnneeCode,
    Section,
    SectionCode,
    Parallele,
}

const MORCEAUX: [(&str, Morceau); 7] = [
    ("grade", Morceau::Annee),
    ("grade_full", Morceau::AnneeComplete),
    ("grade_short", Morceau::AnneeCourte),
    ("grade_code", Morceau::AnneeCode),
    ("section", Morceau::Section),
    ("section_code", Morceau::SectionCode),
    ("parallel", Morceau::Parallele),
];

const SEPARATEURS: [(&str, &str); 3] = [("space", " "), ("dash", "-"), ("none", "")];

/// Modèle d'une école qui n'en a pas choisi : « 1re Électronique A ».
pub const MORCEAUX_USUELS: [&str; 3] = ["grade", "section", "parallel"];
pub const SEPARATEUR_USUEL: &str = "space";

/// Ce qui compose le nom d'une classe.
pub struct Nommee<'a> {
    pub annee: &'a str,
    pub annee_code: &'a str,
    /// `(nom, code)`.
    pub section: Option<(&'a str, &'a str)>,
    pub parallele: &'a str,
}

/// Façon dont l'école nomme ses classes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeleNom {
    morceaux: Vec<Morceau>,
    separateur: &'static str,
}

impl ModeleNom {
    /// `Err` : ce qui ne va pas, dit à la personne qui règle le modèle.
    pub fn lire<T: AsRef<str>>(morceaux: &[T], separateur: &str) -> Result<Self, &'static str> {
        let trouver = |code: &str| {
            MORCEAUX
                .iter()
                .find(|(connu, _)| *connu == code)
                .map(|(_, morceau)| *morceau)
        };
        let morceaux: Option<Vec<Morceau>> =
            morceaux.iter().map(|code| trouver(code.as_ref())).collect();
        let morceaux = morceaux.ok_or("Un de ces morceaux est inconnu.")?;
        let separateur = SEPARATEURS
            .iter()
            .find(|(code, _)| *code == separateur)
            .map(|(_, texte)| *texte)
            .ok_or("Choisissez une espace, un tiret ou rien.")?;
        let combien = |famille: fn(Morceau) -> bool| {
            morceaux.iter().filter(|morceau| famille(**morceau)).count()
        };
        let annees = combien(|m| {
            matches!(
                m,
                Morceau::Annee | Morceau::AnneeComplete | Morceau::AnneeCourte | Morceau::AnneeCode
            )
        });
        let sections = combien(|m| matches!(m, Morceau::Section | Morceau::SectionCode));
        let paralleles = combien(|m| m == Morceau::Parallele);
        if annees == 0 || paralleles == 0 {
            return Err(
                "Gardez l'année d'études et le parallèle : sans eux, deux classes porteraient le même nom.",
            );
        }
        if annees > 1 || sections > 1 || paralleles > 1 {
            return Err("Chaque morceau ne sert qu'une fois.");
        }
        Ok(Self {
            morceaux,
            separateur,
        })
    }

    pub fn composer(&self, classe: &Nommee<'_>) -> String {
        // « 1re humanités » : le rang suffit, la section dit le reste.
        let rang = classe
            .annee
            .split_whitespace()
            .next()
            .filter(|mot| mot.starts_with(|c: char| c.is_ascii_digit()))
            .unwrap_or(classe.annee);
        let section_dite = classe.section.is_some()
            && self
                .morceaux
                .iter()
                .any(|m| matches!(m, Morceau::Section | Morceau::SectionCode));
        self.morceaux
            .iter()
            .filter_map(|morceau| match morceau {
                Morceau::Annee if section_dite => Some(rang),
                Morceau::Annee | Morceau::AnneeComplete => Some(classe.annee),
                Morceau::AnneeCourte => Some(rang),
                Morceau::AnneeCode => Some(classe.annee_code),
                Morceau::Section => classe.section.map(|(nom, _)| nom),
                Morceau::SectionCode => classe.section.map(|(_, code)| code),
                Morceau::Parallele => Some(classe.parallele),
            })
            .collect::<Vec<_>>()
            .join(self.separateur)
    }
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

    fn nommee<'a>(annee: &'a str, section: Option<(&'a str, &'a str)>) -> Nommee<'a> {
        Nommee {
            annee,
            annee_code: "1H",
            section,
            parallele: "A",
        }
    }

    fn compose(morceaux: &[&str], separateur: &str, classe: &Nommee<'_>) -> String {
        ModeleNom::lire(morceaux, separateur)
            .expect("modèle")
            .composer(classe)
    }

    #[test]
    fn le_nom_usuel_d_une_classe_porte_la_section_quand_elle_existe() {
        let usuel =
            |annee, section| compose(&MORCEAUX_USUELS, SEPARATEUR_USUEL, &nommee(annee, section));
        assert_eq!(
            usuel("1re humanités", Some(("Électronique", "ELEC"))),
            "1re Électronique A"
        );
        assert_eq!(usuel("3e primaire", None), "3e primaire A");
        assert_eq!(
            usuel("Terminale", Some(("Sciences", "SCI"))),
            "Terminale Sciences A"
        );
    }

    #[test]
    fn l_ecole_choisit_les_morceaux_leur_ordre_et_ce_qui_les_separe() {
        let classe = nommee("1re humanités", Some(("Électronique", "ELEC")));
        let cas: [(&[&str], &str, &str); 5] = [
            (
                &["grade", "parallel", "section"],
                "space",
                "1re A Électronique",
            ),
            (
                &["grade_code", "section_code", "parallel"],
                "dash",
                "1H-ELEC-A",
            ),
            (&["grade_short", "parallel"], "none", "1reA"),
            (
                &["grade_full", "section", "parallel"],
                "space",
                "1re humanités Électronique A",
            ),
            // La section n'est pas dite : l'année garde son nom entier.
            (&["grade", "parallel"], "space", "1re humanités A"),
        ];
        for (morceaux, separateur, attendu) in cas {
            assert_eq!(compose(morceaux, separateur, &classe), attendu);
        }
        // Sans section, un modèle qui la cite ne laisse pas de blanc.
        assert_eq!(
            compose(
                &["grade_code", "section_code", "parallel"],
                "dash",
                &nommee("1re humanités", None)
            ),
            "1H-A"
        );
    }

    #[test]
    fn un_modele_garde_l_annee_et_le_parallele_une_seule_fois() {
        let refuses: [(&[&str], &str); 7] = [
            (&["grade", "section"], "space"),
            (&["section", "parallel"], "space"),
            (&["grade", "grade_code", "parallel"], "space"),
            (&["grade", "parallel", "parallel"], "space"),
            (&["grade", "campus", "parallel"], "space"),
            (&["grade", "parallel"], "slash"),
            (&[], "space"),
        ];
        for (morceaux, separateur) in refuses {
            assert!(
                ModeleNom::lire(morceaux, separateur).is_err(),
                "{morceaux:?}"
            );
        }
    }
}
