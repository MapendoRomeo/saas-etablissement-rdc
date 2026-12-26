//! Colonnes d'un fichier d'élèves : celles du modèle, et celles que l'import reconnaît
//! sous un autre titre.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use kernel::texte::normaliser;
use socle::ErreurApi;

use super::fichier::{Feuille, LIGNES_MAX, Rangee, trop_de_lignes};

/// Texte de chaque colonne remplie, par sa clé.
pub type Valeurs = BTreeMap<String, String>;

pub struct Colonne {
    pub cle: &'static str,
    pub titre: &'static str,
    autres: &'static [&'static str],
    /// Sans elle, aucune ligne ne serait acceptée.
    pub requise: bool,
    /// Écrite dans le modèle ; sinon, seulement reconnue.
    pub modele: bool,
    pub aide: &'static str,
    pub exemple: &'static str,
}

const fn colonne(
    cle: &'static str,
    titre: &'static str,
    autres: &'static [&'static str],
    aide: &'static str,
    exemple: &'static str,
) -> Colonne {
    Colonne {
        cle,
        titre,
        autres,
        requise: false,
        modele: true,
        aide,
        exemple,
    }
}

impl Colonne {
    const fn requise(mut self) -> Self {
        self.requise = true;
        self
    }

    const fn hors_modele(mut self) -> Self {
        self.modele = false;
        self
    }

    /// Titre du modèle ; un astérisque marque une colonne obligatoire.
    pub fn titre_du_modele(&self) -> String {
        if self.requise {
            format!("{} *", self.titre)
        } else {
            self.titre.to_string()
        }
    }
}

pub const COLONNES: &[Colonne] = &[
    colonne(
        "last_name",
        "Nom",
        &["Nom de famille", "Noms"],
        "Tel qu'il est écrit sur l'acte de naissance.",
        "Kabongo",
    )
    .requise(),
    colonne("middle_name", "Post-nom", &[], "Facultatif.", "Mwamba"),
    colonne(
        "first_name",
        "Prénom",
        &["Prénoms"],
        "Prénom usuel.",
        "Grâce",
    )
    .requise(),
    colonne(
        "gender",
        "Sexe",
        &["Genre"],
        "M ou F ; Garçon, Fille, Masculin et Féminin sont compris.",
        "F",
    )
    .requise(),
    colonne(
        "birth_date",
        "Date de naissance",
        &["Né le", "Née le", "Naissance"],
        "Jour, mois, année : 14/03/2012, 14-3-2012 ou 14 mars 2012.",
        "14/03/2012",
    )
    .requise(),
    colonne(
        "birth_place",
        "Lieu de naissance",
        &["Né à", "Née à"],
        "Facultatif.",
        "Kinshasa",
    ),
    colonne(
        "class",
        "Classe",
        &[],
        "Le nom de la classe dans l'école ; vide, l'élève est enregistré sans classe.",
        "",
    ),
    colonne(
        "matricule",
        "Matricule",
        &["Numéro matricule"],
        "Facultatif : attribué automatiquement s'il est vide. Pour garder des zéros au début, mettez la colonne au format Texte.",
        "",
    ),
    colonne(
        "category",
        "Catégorie",
        &[],
        "Facultatif : une catégorie de l'école.",
        "",
    ),
    colonne(
        "address",
        "Adresse",
        &["Domicile"],
        "Facultatif.",
        "12, avenue du Marché",
    ),
    colonne("nationality", "Nationalité", &[], "", "").hors_modele(),
    colonne("phone", "Téléphone de l'élève", &[], "", "").hors_modele(),
    colonne("email", "E-mail de l'élève", &[], "", "").hors_modele(),
    colonne("permit_number", "Numéro permanent", &[], "", "").hors_modele(),
    colonne(
        "guardian1_last_name",
        "Tuteur 1 : nom",
        &[],
        "La personne que l'école appelle en premier.",
        "Kabongo",
    )
    .requise(),
    colonne(
        "guardian1_middle_name",
        "Tuteur 1 : post-nom",
        &[],
        "Facultatif.",
        "",
    ),
    colonne(
        "guardian1_first_name",
        "Tuteur 1 : prénom",
        &[],
        "Prénom usuel.",
        "Joseph",
    )
    .requise(),
    colonne(
        "guardian1_relationship",
        "Tuteur 1 : lien",
        &[],
        "Père, Mère, Tuteur légal, Grand-parent, Frère ou sœur, Oncle ou tante, Autre.",
        "Père",
    )
    .requise(),
    colonne(
        "guardian1_phone",
        "Tuteur 1 : téléphone",
        &[],
        "Un seul numéro : 0812 345 678 ou +243 812 345 678. À défaut, une adresse e-mail.",
        "0812 345 678",
    )
    .requise(),
    colonne(
        "guardian1_email",
        "Tuteur 1 : e-mail",
        &[],
        "Facultatif s'il y a un téléphone.",
        "joseph.kabongo@exemple.cd",
    ),
    colonne("guardian1_occupation", "Tuteur 1 : profession", &[], "", "").hors_modele(),
    colonne(
        "guardian2_last_name",
        "Tuteur 2 : nom",
        &[],
        "Facultatif : un second tuteur.",
        "Mbuyi",
    ),
    colonne(
        "guardian2_middle_name",
        "Tuteur 2 : post-nom",
        &[],
        "Facultatif.",
        "",
    ),
    colonne(
        "guardian2_first_name",
        "Tuteur 2 : prénom",
        &[],
        "Prénom usuel.",
        "Chantal",
    ),
    colonne(
        "guardian2_relationship",
        "Tuteur 2 : lien",
        &[],
        "Comme pour le premier tuteur.",
        "Mère",
    ),
    colonne(
        "guardian2_phone",
        "Tuteur 2 : téléphone",
        &[],
        "Facultatif.",
        "0998 765 432",
    ),
    colonne(
        "guardian2_email",
        "Tuteur 2 : e-mail",
        &[],
        "Facultatif.",
        "",
    ),
    colonne("guardian2_occupation", "Tuteur 2 : profession", &[], "", "").hors_modele(),
];

/// Colonne ajoutée au fichier annoté ; elle s'ignore quand on le dépose de nouveau.
pub const TITRE_ANNOTATION: &str = "À corriger";

/// Valeurs qui, ensemble, sont celles de l'exemple du modèle et de personne d'autre.
const MARQUES_DE_L_EXEMPLE: [&str; 4] = [
    "last_name",
    "first_name",
    "guardian1_phone",
    "guardian1_email",
];

pub fn connue(cle: &str) -> Option<&'static Colonne> {
    COLONNES.iter().find(|colonne| colonne.cle == cle)
}

/// Mots d'un titre, sans accents ni ordre : « Nom du tuteur 1 » et « Tuteur 1 : nom » se
/// valent, « Tél. » et « Téléphone » aussi.
fn signature(titre: &str) -> Vec<String> {
    // « Né(e) le », puis « Date de naissance (JJ/MM/AAAA) » : la précision ne compte pas.
    let titre = titre.replace("(e)", "");
    let titre = titre.split('(').next().unwrap_or_default();
    let texte: String = normaliser(titre)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let texte = format!(
        " {} ",
        texte.split_whitespace().collect::<Vec<_>>().join(" ")
    )
    .replace(" post nom ", " postnom ")
    .replace(" e mail ", " email ");
    let mut mots: Vec<String> = texte
        .split_whitespace()
        .filter(|mot| !matches!(*mot, "de" | "du" | "des" | "d" | "la" | "le" | "l" | "les"))
        .map(|mot| match mot {
            "tel" | "telephones" | "gsm" | "portable" => "telephone",
            "mail" | "courriel" => "email",
            "responsable" | "parent" | "tuteur1" => "tuteur",
            "no" | "n" | "num" => "numero",
            "parente" | "relation" => "lien",
            "metier" | "fonction" => "profession",
            autre => autre,
        })
        .map(str::to_string)
        .collect();
    let numerote = mots.iter().any(|mot| matches!(mot.as_str(), "1" | "2"));
    if mots.iter().any(|mot| mot == "tuteur") && !numerote {
        mots.push("1".into());
    }
    mots.sort_unstable();
    mots.dedup();
    mots
}

/// Colonne désignée par un titre. « Nom de l'élève » vaut « Nom » ; « Téléphone » seul ne
/// dit pas de qui il est, et reste inconnu.
fn reconnaitre(titre: &str) -> Option<&'static Colonne> {
    let chercher = |voulue: &[String]| {
        COLONNES.iter().find(|colonne| {
            std::iter::once(&colonne.titre)
                .chain(colonne.autres)
                .any(|titre| signature(titre) == voulue)
        })
    };
    let mut mots = signature(titre);
    if mots.is_empty() {
        return None;
    }
    chercher(&mots).or_else(|| {
        mots.retain(|mot| mot != "eleve");
        chercher(&mots)
    })
}

/// Lignes lues dans le fichier, prêtes à être analysées.
#[derive(Debug, Default)]
pub struct Tableau {
    pub lignes: Vec<(i32, Valeurs)>,
    /// Colonnes laissées de côté : l'écran le dit.
    pub ignorees: Vec<String>,
}

struct Entete {
    rang: usize,
    colonnes: Vec<(usize, &'static Colonne)>,
}

/// La ligne des titres est la première qui nomme le nom et au moins deux autres colonnes.
fn entete(rangees: &[Rangee]) -> Option<Entete> {
    rangees
        .iter()
        .take(20)
        .enumerate()
        .find_map(|(rang, rangee)| {
            let colonnes: Vec<_> = rangee
                .cellules
                .iter()
                .enumerate()
                .filter_map(|(place, titre)| reconnaitre(titre).map(|colonne| (place, colonne)))
                .collect();
            let nomme = colonnes
                .iter()
                .any(|(_, colonne)| colonne.cle == "last_name");
            (nomme && colonnes.len() >= 3).then_some(Entete { rang, colonnes })
        })
}

fn colonnes_invalides(message: String) -> ErreurApi {
    ErreurApi::regle("IMPORT_COLUMNS_INVALID", message)
}

/// Donne un sens à chaque colonne et garde les lignes remplies.
pub fn interpreter(feuilles: Vec<Feuille>) -> Result<Tableau, ErreurApi> {
    let mut reperees: Vec<(Feuille, Entete)> = feuilles
        .into_iter()
        .filter_map(|feuille| entete(&feuille.rangees).map(|entete| (feuille, entete)))
        .collect();
    if reperees.len() > 1 {
        let noms: Vec<String> = reperees
            .iter()
            .map(|(feuille, _)| format!("« {} »", feuille.nom))
            .collect();
        return Err(colonnes_invalides(format!(
            "Plusieurs feuilles contiennent des élèves : {}. Rassemblez-les dans une seule feuille.",
            noms.join(", ")
        )));
    }
    let Some((feuille, entete)) = reperees.pop() else {
        return Err(colonnes_invalides(
            "Les titres des colonnes sont introuvables. Repartez du modèle, ou écrivez en première ligne : Nom, Prénom, Sexe, Date de naissance…".into(),
        ));
    };
    controler_colonnes(&entete.colonnes)?;

    let titres = &feuille.rangees[entete.rang].cellules;
    let donnees = &feuille.rangees[entete.rang + 1..];
    let largeur = donnees.iter().map(|rangee| rangee.cellules.len()).max();
    let ignorees = (0..largeur.unwrap_or(0).max(titres.len()))
        .filter(|place| !entete.colonnes.iter().any(|(connue, _)| connue == place))
        .filter_map(|place| {
            let titre = titres.get(place).map_or("", String::as_str);
            let remplie = donnees
                .iter()
                .any(|rangee| rangee.cellules.get(place).is_some_and(|c| !c.is_empty()));
            let annotation = normaliser(titre) == normaliser(TITRE_ANNOTATION);
            match (titre, remplie) {
                (_, false) => None,
                (_, true) if annotation => None,
                ("", true) => Some(format!("Colonne {}, sans titre", lettres(place))),
                (titre, true) => Some(titre.chars().take(80).collect()),
            }
        })
        .collect();

    let mut lignes = Vec::new();
    for rangee in donnees {
        let valeurs: Valeurs = entete
            .colonnes
            .iter()
            .filter_map(|(place, colonne)| {
                let texte = rangee.cellules.get(*place).filter(|t| !t.is_empty())?;
                Some((colonne.cle.to_string(), texte.clone()))
            })
            .collect();
        // Une note sous le tableau, ou l'exemple laissé tel quel, n'est pas un élève.
        if valeurs.is_empty() || est_l_exemple(&valeurs) {
            continue;
        }
        if lignes.len() == LIGNES_MAX {
            return Err(trop_de_lignes());
        }
        lignes.push((rangee.numero, valeurs));
    }
    if lignes.is_empty() {
        return Err(ErreurApi::regle(
            "IMPORT_EMPTY",
            "Ce fichier ne contient aucun élève. Écrivez une ligne par élève, sous les titres.",
        ));
    }
    douter_des_dates(&mut lignes);
    Ok(Tableau { lignes, ignorees })
}

/// Entre les deux lectures d'une date qui a pu s'inverser. Une telle date n'en est pas une :
/// la ligne attend qu'on garde la bonne.
pub const OU: &str = " ou ";

/// Une date écrite en chiffres, lue jour puis mois.
struct DateLue {
    jour: u32,
    mois: u32,
    annee: String,
    /// Le tableur l'avait comprise comme une date, au lieu d'en garder le texte.
    comprise: bool,
}

impl DateLue {
    fn depuis(texte: &str) -> Option<Self> {
        // Quatre chiffres d'abord : « 14-03-12 » est un 14 mars, pas un 12 mars de l'an 14.
        if texte.len() == 10 && texte.as_bytes()[4] == b'-' {
            let date = NaiveDate::parse_from_str(texte, "%Y-%m-%d").ok()?;
            return Some(Self {
                jour: date.day(),
                mois: date.month(),
                annee: date.year().to_string(),
                comprise: true,
            });
        }
        // L'heure, s'il y en a une, suit une espace.
        let parties: Vec<&str> = texte.split(' ').next()?.split(['/', '-', '.']).collect();
        let [jour, mois, annee] = parties[..] else {
            return None;
        };
        if jour.len() > 2 || !matches!(annee.len(), 2 | 4) {
            return None;
        }
        Some(Self {
            jour: jour.parse().ok()?,
            mois: mois.parse().ok()?,
            annee: annee.to_string(),
            comprise: false,
        })
    }
}

/// Un tableur réglé à l'américaine écrit « 03/25/2012 ». Et quand on y tape « 05/03/2012 »,
/// il comprend le 3 mai, mais laisse « 14/03/2012 » en simple texte. Rien ne se voit sur une
/// date qui se lit dans les deux sens ; les autres lignes, elles, le trahissent. Celles-là
/// attendent alors une réponse, au lieu d'entrer fausses.
fn douter_des_dates(lignes: &mut [(i32, Valeurs)]) {
    const DATE: &str = "birth_date";
    let mut lues: Vec<Option<DateLue>> = Vec::with_capacity(lignes.len());
    for (_, valeurs) in lignes.iter() {
        lues.push(valeurs.get(DATE).and_then(|texte| DateLue::depuis(texte)));
    }
    let compter = |choix: fn(&DateLue) -> bool| lues.iter().flatten().filter(|d| choix(d)).count();
    let jour_d_abord = compter(|d| !d.comprise && d.jour > 12 && d.mois <= 12);
    let mois_d_abord = compter(|d| !d.comprise && d.jour <= 12 && d.mois > 12);
    // Une date inversée sur cent est une faute de frappe ; une sur dix, une habitude.
    let textes_douteux = mois_d_abord * 10 > jour_d_abord;
    // Un tableur bien réglé aurait compris ces textes, et des dates après le 12 du mois.
    let comprises_douteuses =
        jour_d_abord + mois_d_abord > 0 && compter(|d| d.comprise && d.jour > 12) == 0;
    for ((_, valeurs), lue) in lignes.iter_mut().zip(lues) {
        let Some(DateLue {
            jour,
            mois,
            annee,
            comprise,
        }) = lue
        else {
            continue;
        };
        let douteuse = if comprise {
            comprises_douteuses
        } else {
            textes_douteux
        };
        let droite = format!("{jour:02}/{mois:02}/{annee}");
        if douteuse && jour <= 12 && mois <= 12 && jour != mois {
            let inverse = format!("{mois:02}/{jour:02}/{annee}");
            valeurs.insert(DATE.into(), format!("{droite}{OU}{inverse}"));
        } else if comprise {
            valeurs.insert(DATE.into(), droite);
        }
    }
}

fn controler_colonnes(colonnes: &[(usize, &'static Colonne)]) -> Result<(), ErreurApi> {
    let presente = |cle: &str| colonnes.iter().any(|(_, colonne)| colonne.cle == cle);
    let manquantes: Vec<&str> = COLONNES
        .iter()
        .filter(|colonne| colonne.requise && !presente(colonne.cle))
        // Une adresse e-mail suffit pour joindre un tuteur.
        .filter(|colonne| colonne.cle != "guardian1_phone" || !presente("guardian1_email"))
        .map(|colonne| colonne.titre)
        .collect();
    if !manquantes.is_empty() {
        return Err(colonnes_invalides(format!(
            "Colonnes introuvables : {}. Ajoutez-les, ou repartez du modèle.",
            manquantes.join(", ")
        )));
    }
    for (rang, (place, colonne)) in colonnes.iter().enumerate() {
        if let Some((premiere, _)) = colonnes[..rang]
            .iter()
            .find(|(_, autre)| autre.cle == colonne.cle)
        {
            return Err(colonnes_invalides(format!(
                "Les colonnes {} et {} disent toutes deux « {} ». Gardez-en une, ou changez son titre.",
                lettres(*premiere),
                lettres(*place),
                colonne.titre
            )));
        }
    }
    Ok(())
}

fn est_l_exemple(valeurs: &Valeurs) -> bool {
    MARQUES_DE_L_EXEMPLE.iter().all(|cle| {
        let exemple = connue(cle).map(|colonne| colonne.exemple);
        valeurs.get(*cle).map(String::as_str) == exemple
    })
}

/// Nom d'une colonne dans un tableur : 0 → « A », 26 → « AA ».
fn lettres(rang: usize) -> String {
    let lettre = char::from(b'A' + u8::try_from(rang % 26).unwrap_or(0));
    match rang / 26 {
        0 => lettre.to_string(),
        reste => lettres(reste - 1) + &lettre.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feuille(lignes: &[&[&str]]) -> Feuille {
        let mut feuille = Feuille::default();
        for (rang, cellules) in lignes.iter().enumerate() {
            let cellules = cellules.iter().map(|c| (*c).to_string()).collect();
            feuille.ajouter(rang + 1, cellules).expect("ligne");
        }
        feuille
    }

    /// Titres du modèle, sans les colonnes facultatives.
    const TITRES: [&str; 8] = [
        "Nom *",
        "Prénom *",
        "Sexe",
        "Date de naissance (JJ/MM/AAAA)",
        "Nom du tuteur",
        "Prénom du responsable",
        "Lien de parenté du tuteur",
        "Tél. tuteur",
    ];

    fn refus(feuilles: Vec<Feuille>) -> (String, String) {
        let erreur = interpreter(feuilles).expect_err("refus");
        (erreur.code().to_string(), format!("{erreur:?}"))
    }

    #[test]
    fn chaque_colonne_a_sa_cle_et_se_reconnait_a_son_titre() {
        for colonne in COLONNES {
            let lue = reconnaitre(&colonne.titre_du_modele()).map(|c| c.cle);
            assert_eq!(lue, Some(colonne.cle), "{}", colonne.titre);
            for autre in colonne.autres {
                assert_eq!(
                    reconnaitre(autre).map(|c| c.cle),
                    Some(colonne.cle),
                    "{autre}"
                );
            }
        }
        for (titre, cle) in [
            ("NOM DE L'ÉLÈVE", Some("last_name")),
            ("Postnom", Some("middle_name")),
            ("Date naissance", Some("birth_date")),
            ("N° matricule", Some("matricule")),
            ("Né(e) le", Some("birth_date")),
            ("Né(e) à", Some("birth_place")),
            ("Num. matricule", Some("matricule")),
            ("Téléphone", None),
            ("Tel du parent", Some("guardian1_phone")),
            ("Courriel tuteur 2", Some("guardian2_email")),
            ("Observations", None),
            ("", None),
        ] {
            assert_eq!(reconnaitre(titre).map(|c| c.cle), cle, "{titre}");
        }
    }

    #[test]
    fn les_titres_se_trouvent_sous_un_en_tete_et_rien_ne_se_perd_en_silence() {
        let mut titres = TITRES.to_vec();
        titres.extend(["Observations", "", "Vide"]);
        let tableau = interpreter(vec![feuille(&[
            &["Liste des élèves 2026-2027"],
            &[],
            &titres,
            &[
                "Ilunga",
                "Élodie",
                "F",
                "14/03/2012",
                "Ilunga",
                "Marc",
                "Père",
                "0812345678",
                "boursière",
                "x",
            ],
        ])])
        .expect("lecture");
        assert_eq!(tableau.ignorees, ["Observations", "Colonne J, sans titre"]);
        assert_eq!(tableau.lignes.len(), 1);
        let (numero, valeurs) = &tableau.lignes[0];
        assert_eq!(*numero, 4);
        assert_eq!(valeurs["guardian1_first_name"], "Marc");
        assert_eq!(valeurs.len(), 8);
    }

    #[test]
    fn un_jour_et_un_mois_inverses_par_le_tableur_ne_passent_pas_en_silence() {
        // Dates relues, dans l'ordre du fichier. `2012-03-05` : une vraie date d'Excel.
        let relire = |dates: &[&str]| -> Vec<String> {
            let mut lignes = vec![TITRES.to_vec()];
            lignes.extend(dates.iter().map(|date| vec!["Ilunga", "Zoé", "F", date]));
            let lignes: Vec<&[&str]> = lignes.iter().map(Vec::as_slice).collect();
            let tableau = interpreter(vec![feuille(&lignes)]).expect("lecture");
            let valeurs = tableau.lignes.into_iter().map(|(_, valeurs)| valeurs);
            valeurs.map(|v| v["birth_date"].clone()).collect()
        };
        // Écrites en français, ou comprises par un tableur en français : rien ne change.
        assert_eq!(
            relire(&["14/03/2012", "05-03-12", "5 mars 2012", "2012-3-5"]),
            ["14/03/2012", "05-03-12", "5 mars 2012", "2012-3-5"]
        );
        assert_eq!(
            relire(&["2012-03-14", "2012-03-05", "14/03/2012"]),
            ["14/03/2012", "05/03/2012", "14/03/2012"]
        );
        // Un fichier à l'américaine : le mois d'abord.
        assert_eq!(
            relire(&["03/25/2012 00:00", "03/04/2012", "4/4/12"]),
            ["03/25/2012 00:00", "03/04/2012 ou 04/03/2012", "4/4/12"]
        );
        // Tapé « 05/03/2012 » dans un tableur à l'américaine, devenu le 3 mai.
        assert_eq!(
            relire(&["14/03/2012", "2012-05-03", "2012-06-06"]),
            ["14/03/2012", "03/05/2012 ou 05/03/2012", "06/06/2012"]
        );
        // Une seule faute de frappe parmi des dates sûres ne fait pas douter des autres.
        let mut dates = vec!["14/03/2012"; 10];
        dates.extend(["03/25/2012", "05/03/2012"]);
        assert_eq!(relire(&dates)[11], "05/03/2012");
    }

    #[test]
    fn un_tableau_incomplet_ou_ambigu_est_refuse_en_disant_quoi() {
        let (code, message) = refus(vec![feuille(&[
            &["Nom", "Prénom", "Classe"],
            &["a", "b", "c"],
        ])]);
        assert_eq!(code, "IMPORT_COLUMNS_INVALID");
        assert!(
            message.contains("Sexe, Date de naissance, Tuteur 1 : nom"),
            "{message}"
        );
        let mut doubles = TITRES.to_vec();
        doubles.push("Nom de l'élève");
        let (_, message) = refus(vec![feuille(&[&doubles, &["a"]])]);
        assert!(message.contains("Les colonnes A et I"), "{message}");
        let (_, message) = refus(vec![feuille(&[&["a", "b"], &["c"]])]);
        assert!(message.contains("introuvables"), "{message}");
        let (code, _) = refus(vec![feuille(&[&TITRES])]);
        assert_eq!(code, "IMPORT_EMPTY");
        let deux = || Feuille {
            nom: "1re A".into(),
            ..feuille(&[&TITRES, &["Ilunga"]])
        };
        let (_, message) = refus(vec![deux(), deux()]);
        assert!(message.contains("Plusieurs feuilles"), "{message}");
    }
}
