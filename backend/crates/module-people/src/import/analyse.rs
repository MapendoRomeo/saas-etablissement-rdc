//! Ce que vaut chaque ligne d'un fichier : à importer, à corriger, ou déjà connue.
//!
//! Aucune interprétation n'est gardée : la même lecture sert à l'aperçu, au fichier
//! annoté et à la confirmation. Les règles d'un élève et d'un tuteur sont celles de la
//! saisie à la main (`commun::Identite`), un doublon s'y juge pareil (`doublons`) ; seules
//! les façons d'écrire sont plus larges.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::FromRow;
use uuid::Uuid;

use super::classeur;
use super::colonnes::{self, Valeurs};
use crate::commun::{Controle, Identite, IdentiteSaisie, aujourdhui, normaliser_telephone};
use crate::doublons::{self, Candidat};

/// Classe ouverte de l'année choisie.
#[derive(FromRow)]
pub struct Classe {
    pub id: Uuid,
    pub nom: String,
    pub capacite: Option<i32>,
    pub effectif: i64,
}

#[derive(FromRow)]
pub struct Categorie {
    pub id: Uuid,
    pub code: String,
    pub nom: String,
}

#[derive(FromRow)]
pub struct TuteurConnu {
    pub id: Uuid,
    pub recherche: String,
    pub telephone: Option<String>,
    pub email: Option<String>,
}

/// Ce que l'école a déjà, relu à chaque analyse.
pub struct Reperes {
    pub classes: Vec<Classe>,
    pub categories: Vec<Categorie>,
    /// Matricules du fichier déjà attribués : à qui, et son nom.
    pub matricules: HashMap<String, (Uuid, String)>,
    tuteurs: HashMap<String, Vec<TuteurConnu>>,
}

impl Reperes {
    pub fn nouveaux(
        classes: Vec<Classe>,
        categories: Vec<Categorie>,
        matricules: HashMap<String, (Uuid, String)>,
        connus: Vec<TuteurConnu>,
    ) -> Self {
        let mut tuteurs: HashMap<String, Vec<TuteurConnu>> = HashMap::new();
        for tuteur in connus {
            // Dans l'ordre alphabétique, comme `Identite::mots` : le nom et le prénom sont
            // souvent inversés.
            let mut mots: Vec<&str> = tuteur.recherche.split(' ').collect();
            mots.sort_unstable();
            tuteurs.entry(mots.join(" ")).or_default().push(tuteur);
        }
        Self {
            classes,
            categories,
            matricules,
            tuteurs,
        }
    }

    /// Classe désignée par un texte : son nom, ou une autre façon de l'écrire si une
    /// seule classe y répond. Jamais un choix entre deux.
    pub fn classe(&self, texte: &str) -> Option<&Classe> {
        let exact = normaliser(texte);
        if let Some(classe) = self.classes.iter().find(|c| normaliser(&c.nom) == exact) {
            return Some(classe);
        }
        let cle = cle_de_classe(texte);
        let mut proches = self.classes.iter().filter(|c| cle_de_classe(&c.nom) == cle);
        match (proches.next(), proches.next()) {
            (Some(classe), None) => Some(classe),
            _ => None,
        }
    }
}

/// « 1ère A », « 1re A », « 1 A » et « 1reA » : le même nom de classe.
fn cle_de_classe(texte: &str) -> String {
    const RANGS: [&str; 7] = ["ieme", "eme", "ere", "nde", "er", "re", "e"];
    let mut cle = String::new();
    for mot in normaliser(texte).split(' ') {
        let fin = mot.find(|c: char| !c.is_ascii_digit()).unwrap_or(mot.len());
        let (nombre, suite) = mot.split_at(fin);
        let suite = if !nombre.is_empty() {
            // Après le rang, une seule lettre : celle du parallèle.
            RANGS
                .iter()
                .find_map(|rang| suite.strip_prefix(rang).filter(|reste| reste.len() <= 1))
                .unwrap_or(suite)
        } else if cle.ends_with(|c: char| c.is_ascii_digit()) && suite.len() > 1 {
            // « 1 ère A » ; « 7 E » garde sa lettre.
            RANGS
                .iter()
                .find(|rang| **rang == suite)
                .map_or(suite, |_| "")
        } else {
            suite
        };
        cle.push_str(nombre);
        cle.push_str(suite);
    }
    cle
}

#[derive(FromRow)]
pub struct Ligne {
    pub id: Uuid,
    pub line: i32,
    pub content: sqlx::types::Json<Valeurs>,
    pub decision: Option<String>,
    pub student_id: Option<Uuid>,
    pub version: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etat {
    Prete,
    Doublon,
    Erreur,
    Ecartee,
    Importee,
}

impl Etat {
    pub const TOUS: [Self; 5] = [
        Self::Prete,
        Self::Doublon,
        Self::Erreur,
        Self::Ecartee,
        Self::Importee,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Prete => "ready",
            Self::Doublon => "duplicate",
            Self::Erreur => "error",
            Self::Ecartee => "skipped",
            Self::Importee => "imported",
        }
    }
}

/// Remarque sur une colonne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constat {
    pub champ: String,
    pub message: String,
}

impl Constat {
    /// Titre de la colonne ; vide pour une remarque sur toute la ligne.
    pub fn titre(&self) -> &'static str {
        colonnes::connue(&self.champ).map_or("", |colonne| colonne.titre)
    }

    pub fn json(&self) -> Value {
        json!({ "field": self.champ, "column": self.titre(), "message": self.message })
    }
}

/// Élève de l'école, ou autre ligne du fichier, qui est peut-être la même personne ;
/// avec ce qui les rapproche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Doublon {
    Eleve(Uuid, Vec<&'static str>),
    Ligne(i32, String, Vec<&'static str>),
}

pub struct Tuteur {
    pub identite: Identite,
    pub profession: Option<String>,
    pub relation: &'static str,
    /// Fiche déjà enregistrée, reprise telle quelle.
    pub connu: Option<Uuid>,
    /// La même d'une ligne à l'autre : des frères et sœurs partagent leur tuteur.
    pub cle: String,
}

/// Ce qui sera enregistré.
#[derive(Default)]
pub struct Fiche {
    pub identite: Identite,
    pub matricule: Option<String>,
    pub permis: Option<String>,
    pub categorie: Option<Uuid>,
    pub classe: Option<Uuid>,
    pub tuteurs: Vec<Tuteur>,
}

impl Fiche {
    pub fn nom(&self) -> String {
        let identite = &self.identite;
        nom_affiche(
            &identite.nom,
            identite.post_nom.as_deref(),
            &identite.prenom,
        )
    }

    /// L'élève tel que le comparateur de doublons le lit.
    fn candidat(&self) -> Candidat {
        let tuteurs = self.tuteurs.iter().map(|tuteur| match tuteur.connu {
            Some(id) => id.to_string(),
            None => tuteur.identite.cle(),
        });
        let telephones = std::iter::once(&self.identite)
            .chain(self.tuteurs.iter().map(|tuteur| &tuteur.identite))
            .filter_map(|identite| identite.telephone.clone());
        // Assez pour tout vrai nom. Deux mille noms de trois cents lettres, nés le même
        // jour, se compareraient sinon pendant des heures.
        let nom: String = self.identite.cle().chars().take(80).collect();
        Candidat {
            eleve: None,
            nom: nom.split(' ').take(10).collect::<Vec<_>>().join(" "),
            genre: self.identite.genre.clone(),
            naissance: self.identite.naissance,
            tuteurs: tuteurs.collect(),
            telephones: telephones.collect(),
        }
    }
}

/// Une ligne et ce qu'elle vaut. Écartée ou déjà importée, sa fiche est vide.
pub struct Analyse {
    pub etat: Etat,
    pub erreurs: Vec<Constat>,
    pub avis: Vec<Constat>,
    pub doublons: Vec<Doublon>,
    pub fiche: Fiche,
}

/// Lecture d'une ligne, colonne après colonne.
struct Examen<'a> {
    valeurs: &'a Valeurs,
    erreurs: Vec<Constat>,
    avis: Vec<Constat>,
}

impl<'a> Examen<'a> {
    /// Une seule erreur par colonne : la première dit déjà quoi corriger.
    fn signaler(&mut self, champ: &str, message: impl Into<String>) {
        if !self.erreurs.iter().any(|constat| constat.champ == champ) {
            self.erreurs.push(Constat {
                champ: champ.to_string(),
                message: message.into(),
            });
        }
    }

    fn avertir(&mut self, champ: &str, message: impl Into<String>) {
        self.avis.push(Constat {
            champ: champ.to_string(),
            message: message.into(),
        });
    }

    fn valeur(&mut self, champ: &str) -> Option<&'a str> {
        let texte = self.valeurs.get(champ).map(String::as_str)?;
        if texte.starts_with(['=', '@']) {
            self.signaler(
                champ,
                "Cette cellule contient une formule. Écrivez sa valeur.",
            );
            return None;
        }
        // Ce signe remplace une lettre perdue par un tableur ou un autre logiciel.
        if texte.contains(char::REPLACEMENT_CHARACTER) {
            self.signaler(
                champ,
                format!("Une lettre s'est perdue : « {texte} ». Écrivez-la de nouveau."),
            );
            return None;
        }
        Some(texte)
    }

    fn texte(&mut self, champ: &str) -> Option<String> {
        self.valeur(champ).map(str::to_string)
    }

    fn date(&mut self, champ: &str) -> Option<String> {
        let texte = self.valeur(champ)?;
        let date = lire_date(texte);
        if date.is_none() && texte.contains(colonnes::OU) {
            // En lettres : un tableur mal réglé n'inversera pas la correction.
            self.signaler(
                champ,
                format!(
                    "Jour et mois peut-être inversés : « {texte} ». Écrivez la bonne date, le mois en lettres : 14 mars 2012."
                ),
            );
        } else if date.is_none() {
            self.signaler(
                champ,
                format!(
                    "Date illisible : « {texte} ». Écrivez jour/mois/année, par exemple 14/03/2012."
                ),
            );
        }
        date.map(|date| date.to_string())
    }

    /// Un numéro ; de deux numéros dans la même case, le premier est gardé et dit.
    fn telephone(&mut self, champ: &str) -> Option<String> {
        let texte = self.valeur(champ)?;
        if normaliser_telephone(texte).is_some() {
            return Some(texte.to_string());
        }
        let texte_simple = texte.replace(" ou ", "/").replace(" et ", "/");
        let premier = texte_simple
            .split(['/', ';', ','])
            .map(str::trim)
            .find(|numero| !numero.is_empty())
            .filter(|numero| normaliser_telephone(numero).is_some());
        if let Some(premier) = premier {
            self.avertir(
                champ,
                format!("Plusieurs numéros : seul {premier} est gardé."),
            );
            return Some(premier.to_string());
        }
        Some(texte.to_string())
    }

    /// Contrôles communs à toute personne, rapportés à la colonne d'où vient la valeur.
    fn identite(&mut self, prefixe: &str, saisie: &IdentiteSaisie, complement: &str) -> Identite {
        let mut controle = Controle::default();
        let identite = Identite::controler(&mut controle, saisie, complement);
        for erreur in controle.constats() {
            if let Some((champ, message)) = erreur.split_once(" : ") {
                self.signaler(&format!("{prefixe}{champ}"), message);
            }
        }
        identite
    }

    fn fiche(&mut self, reperes: &Reperes) -> Fiche {
        let identite = self.eleve();
        let matricule = self.matricule();
        let permis = self.texte("permit_number");
        if permis.as_ref().is_some_and(|p| p.chars().count() > 40) {
            self.signaler("permit_number", "40 caractères au plus.");
        }
        Fiche {
            identite,
            matricule,
            permis,
            categorie: self.categorie(reperes),
            classe: self.classe(reperes),
            tuteurs: self.tuteurs(reperes),
        }
    }

    fn eleve(&mut self) -> Identite {
        let genre = self.valeur("gender").and_then(|texte| {
            let genre = lire_genre(texte);
            if genre.is_none() {
                self.signaler(
                    "gender",
                    format!("Sexe illisible : « {texte} ». Écrivez M ou F."),
                );
            }
            genre
        });
        let saisie = IdentiteSaisie {
            last_name: self.texte("last_name"),
            middle_name: self.texte("middle_name"),
            first_name: self.texte("first_name"),
            gender: genre.map(str::to_string),
            birth_date: self.date("birth_date"),
            birth_place: self.texte("birth_place"),
            nationality: self.texte("nationality"),
            phone: self.telephone("phone"),
            email: self.texte("email"),
            address: self.texte("address"),
        };
        let identite = self.identite("", &saisie, "de l'élève");
        if identite.genre.is_none() {
            self.signaler("gender", "Indiquez le sexe de l'élève : M ou F.");
        }
        match identite.naissance {
            None => self.signaler("birth_date", "Indiquez la date de naissance."),
            Some(date) => {
                let age = aujourdhui().year() - date.year();
                if !(2..=40).contains(&age) {
                    self.avertir("birth_date", format!("Vérifiez l'année : {}.", date.year()));
                }
            }
        }
        identite
    }

    fn matricule(&mut self) -> Option<String> {
        let texte = self.valeur("matricule")?;
        let admis = |c: char| c.is_ascii_alphanumeric() || "-/._".contains(c);
        if texte.chars().count() > 40 {
            self.signaler("matricule", "40 caractères au plus.");
        } else if !texte.chars().all(admis) {
            self.signaler("matricule", "Lettres, chiffres et - / . _ uniquement.");
        }
        Some(texte.to_string())
    }

    fn classe(&mut self, reperes: &Reperes) -> Option<Uuid> {
        if !self.valeurs.contains_key("class") {
            self.avertir(
                "class",
                "Sans classe : l'élève sera enregistré, puis à inscrire.",
            );
        }
        let texte = self.valeur("class")?;
        let classe = reperes.classe(texte).map(|classe| classe.id);
        if classe.is_none() {
            self.signaler("class", format!("Classe inconnue : « {texte} »."));
        }
        classe
    }

    fn categorie(&mut self, reperes: &Reperes) -> Option<Uuid> {
        let texte = self.valeur("category")?;
        let voulue = normaliser(texte);
        let categorie = reperes
            .categories
            .iter()
            .find(|c| normaliser(&c.nom) == voulue || normaliser(&c.code) == voulue);
        if categorie.is_none() {
            let admises: Vec<&str> = reperes.categories.iter().map(|c| c.nom.as_str()).collect();
            let suite = if admises.is_empty() {
                "L'école n'a aucune catégorie : laissez vide.".to_string()
            } else {
                format!("Catégories de l'école : {}.", admises.join(", "))
            };
            self.signaler(
                "category",
                format!("Catégorie inconnue : « {texte} ». {suite}"),
            );
        }
        categorie.map(|categorie| categorie.id)
    }

    fn tuteurs(&mut self, reperes: &Reperes) -> Vec<Tuteur> {
        let mut tuteurs: Vec<Tuteur> = Vec::new();
        for numero in [1, 2] {
            let prefixe = format!("guardian{numero}_");
            if !self.valeurs.keys().any(|cle| cle.starts_with(&prefixe)) {
                continue;
            }
            let premier = tuteurs.first().map(|tuteur| tuteur.cle.clone());
            if let Some(tuteur) = self.tuteur(&prefixe, premier.as_deref(), reperes) {
                tuteurs.push(tuteur);
            }
        }
        if !self.valeurs.keys().any(|cle| cle.starts_with("guardian")) {
            self.signaler("guardian1_last_name", "Ajoutez au moins un tuteur.");
        }
        tuteurs
    }

    /// `premier` : clé du tuteur principal, s'il précède celui-ci.
    fn tuteur(
        &mut self,
        prefixe: &str,
        premier: Option<&str>,
        reperes: &Reperes,
    ) -> Option<Tuteur> {
        let champ = |nom: &str| format!("{prefixe}{nom}");
        let relation = match self.valeur(&champ("relationship")) {
            Some(texte) => {
                let relation = lire_lien(texte);
                if relation.is_none() {
                    self.signaler(
                        &champ("relationship"),
                        format!("Lien inconnu : « {texte} ». Écrivez Père, Mère, Tuteur légal, Grand-parent, Frère ou sœur, Oncle ou tante, ou Autre."),
                    );
                }
                relation
            }
            None => {
                self.signaler(&champ("relationship"), "Indiquez le lien avec l'élève.");
                None
            }
        };
        let saisie = IdentiteSaisie {
            last_name: self.texte(&champ("last_name")),
            middle_name: self.texte(&champ("middle_name")),
            first_name: self.texte(&champ("first_name")),
            phone: self.telephone(&champ("phone")),
            email: self.texte(&champ("email")),
            ..IdentiteSaisie::default()
        };
        let identite = self.identite(prefixe, &saisie, "du tuteur");
        if premier.is_none() && saisie.phone.is_none() && saisie.email.is_none() {
            self.signaler(
                &champ("phone"),
                "Indiquez un téléphone ou une adresse e-mail pour joindre le tuteur principal.",
            );
        }
        let profession = self.texte(&champ("occupation"));
        if profession.as_ref().is_some_and(|p| p.chars().count() > 120) {
            self.signaler(&champ("occupation"), "120 caractères au plus.");
        }
        let relation = relation?;
        let nom = identite.mots().join(" ");
        let homonymes = reperes.tuteurs.get(&nom).map_or(&[][..], Vec::as_slice);
        let connu = homonymes.iter().find(|connu| {
            (connu.telephone.is_some() && connu.telephone == identite.telephone)
                || (connu.email.is_some() && connu.email == identite.email)
        });
        if connu.is_some() {
            self.avertir(
                &champ("last_name"),
                "Tuteur déjà enregistré : sa fiche est reprise.",
            );
        } else if !homonymes.is_empty() {
            self.avertir(
                &champ("last_name"),
                "Un tuteur du même nom est enregistré avec un autre contact : une nouvelle fiche sera créée.",
            );
        }
        let contact = identite.telephone.as_deref().or(identite.email.as_deref());
        let cle = match (connu, contact) {
            (Some(connu), _) => connu.id.to_string(),
            (None, Some(contact)) => format!("{nom}|{contact}"),
            // Sans contact, le même nom ne suffit pas : il faut le même tuteur principal.
            (None, None) => format!("{nom}||{}", premier.unwrap_or_default()),
        };
        if premier == Some(cle.as_str()) {
            self.signaler(
                &champ("last_name"),
                "C'est le même que le premier tuteur : laissez ces colonnes vides.",
            );
        }
        Some(Tuteur {
            identite,
            profession,
            relation,
            connu: connu.map(|connu| connu.id),
            cle,
        })
    }
}

/// Lit chaque ligne pour elle-même : ses doublons viennent ensuite, avec [`conclure`].
pub fn lire(lignes: &[Ligne], reperes: &Reperes) -> Vec<Analyse> {
    lignes
        .iter()
        .map(|ligne| {
            let etat = etat_de_base(ligne);
            let mut examen = Examen {
                valeurs: &ligne.content,
                erreurs: Vec::new(),
                avis: Vec::new(),
            };
            let fiche = if etat == Etat::Prete {
                examen.fiche(reperes)
            } else {
                Fiche::default()
            };
            Analyse {
                etat,
                erreurs: examen.erreurs,
                avis: examen.avis,
                doublons: Vec::new(),
                fiche,
            }
        })
        .collect()
}

/// Élèves à comparer à ceux de l'école, dans l'ordre des lignes en jeu.
pub fn candidats(analyses: &[Analyse]) -> Vec<Candidat> {
    en_jeu(analyses).map(|(_, a)| a.fiche.candidat()).collect()
}

/// Lignes ni écartées ni importées, avec leur rang.
fn en_jeu(analyses: &[Analyse]) -> impl Iterator<Item = (usize, &Analyse)> {
    analyses
        .iter()
        .enumerate()
        .filter(|(_, analyse)| analyse.etat == Etat::Prete)
}

/// Rapproche les lignes des élèves de l'école (`semblables`, dans l'ordre de
/// [`candidats`]) et des autres lignes du fichier, puis dit l'état de chacune.
pub fn conclure(
    lignes: &[Ligne],
    analyses: &mut [Analyse],
    semblables: Vec<Vec<Doublon>>,
    reperes: &Reperes,
) {
    let rangs: Vec<usize> = en_jeu(analyses).map(|(rang, _)| rang).collect();
    // Deux mille lignes font deux millions de paires : l'annuaire ne rend que celles qui
    // partagent une date voisine, un tuteur ou un téléphone.
    let fichier = doublons::Annuaire::nouveau(
        candidats(analyses).into_iter().map(Into::into).collect(),
        HashMap::new(),
    );
    let mut par_matricule: HashMap<String, Vec<i32>> = HashMap::new();
    for rang in &rangs {
        if let Some(matricule) = &analyses[*rang].fiche.matricule {
            let numeros = par_matricule.entry(matricule.clone()).or_default();
            numeros.push(lignes[*rang].line);
        }
    }
    for ((place, rang), eleves) in rangs.iter().enumerate().zip(semblables) {
        let mut trouves = eleves;
        // La première des deux lignes reste à importer ; la seconde attend une décision.
        let fiche = &fichier.fiches[place];
        let voisines = fichier.voisines(fiche).into_iter();
        for precedente in voisines.take_while(|rang| *rang < place) {
            if let Some((motifs, _)) = doublons::comparer(&fichier.fiches[precedente], fiche) {
                let autre = rangs[precedente];
                let nom = analyses[autre].fiche.nom();
                trouves.push(Doublon::Ligne(lignes[autre].line, nom, motifs));
            }
        }
        let ligne = &lignes[*rang];
        let accepte = ligne.decision.as_deref() == Some("create");
        let analyse = &mut analyses[*rang];
        if let Some(matricule) = &analyse.fiche.matricule {
            let autre = par_matricule[matricule].iter().find(|n| **n != ligne.line);
            // Le matricule d'un élève reconnu n'est pas une faute de frappe : la ligne est
            // un doublon, tant que personne ne dit le contraire.
            let pris = reperes.matricules.get(matricule).filter(|(id, _)| {
                accepte
                    || !trouves
                        .iter()
                        .any(|d| matches!(d, Doublon::Eleve(e, _) if e == id))
            });
            let message = match (autre, pris) {
                (Some(numero), _) => {
                    Some(format!("Ce matricule figure aussi à la ligne {numero}."))
                }
                (None, Some((_, nom))) => Some(format!("Ce matricule est déjà celui de {nom}.")),
                (None, None) => None,
            };
            if let Some(message) = message
                && !analyse.erreurs.iter().any(|e| e.champ == "matricule")
            {
                analyse.erreurs.push(Constat {
                    champ: "matricule".into(),
                    message,
                });
            }
        }
        analyse.doublons = trouves;
        analyse.etat = if !analyse.erreurs.is_empty() {
            Etat::Erreur
        } else if !analyse.doublons.is_empty() && !accepte {
            Etat::Doublon
        } else {
            Etat::Prete
        };
    }
}

fn etat_de_base(ligne: &Ligne) -> Etat {
    if ligne.student_id.is_some() {
        Etat::Importee
    } else if ligne.decision.as_deref() == Some("skip") {
        Etat::Ecartee
    } else {
        Etat::Prete
    }
}

// ------------------------------------------------------------ façons d'écrire

fn lire_genre(texte: &str) -> Option<&'static str> {
    match normaliser(texte).as_str() {
        "m" | "masculin" | "garcon" | "homme" | "h" => Some("M"),
        "f" | "feminin" | "fille" | "femme" => Some("F"),
        _ => None,
    }
}

fn lire_lien(texte: &str) -> Option<&'static str> {
    let texte = normaliser(texte);
    let debute = |mots: &[&str]| mots.iter().any(|mot| texte.starts_with(mot));
    match texte.as_str() {
        "pere" | "papa" => Some("father"),
        "mere" | "maman" => Some("mother"),
        "autre" => Some("other"),
        _ if debute(&["grand parent", "grand pere", "grand mere"]) => Some("grandparent"),
        _ if debute(&["frere", "soeur", "grand frere", "grande soeur"]) => Some("sibling"),
        _ if debute(&["oncle", "tante"]) => Some("uncle_aunt"),
        _ if debute(&["tuteur", "tutrice"]) => Some("guardian"),
        _ => None,
    }
}

/// Mois en français, puis en anglais, langue des dates d'un tableur mal réglé.
const MOIS: [(&str, u32); 19] = [
    ("janv", 1),
    ("jan", 1),
    ("fev", 2),
    ("feb", 2),
    ("mar", 3),
    ("avr", 4),
    ("apr", 4),
    ("mai", 5),
    ("may", 5),
    ("juin", 6),
    ("jun", 6),
    ("juil", 7),
    ("jul", 7),
    ("aou", 8),
    ("aug", 8),
    ("sep", 9),
    ("oct", 10),
    ("nov", 11),
    ("dec", 12),
];

/// Jour, mois, année, dans cet ordre, ou une date ISO. « 03/25/2012 » n'est pas devinée :
/// une date fausse en silence serait pire qu'une ligne à corriger.
fn lire_date(texte: &str) -> Option<NaiveDate> {
    let normal = normaliser(texte);
    let mut parties: Vec<&str> = normal
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|partie| !partie.is_empty())
        .collect();
    // « 14/03/2012 00:00 » : l'heure d'un tableur.
    if texte.contains(':') {
        parties.truncate(3);
    }
    let nombre = |partie: &str| partie.parse::<u32>().ok();
    let (jour, mois, annee) = match parties.as_slice() {
        // Une date dont la mise en forme s'est perdue : un nombre de jours.
        [seule] if seule.len() == 5 => {
            return classeur::jour(seule.parse::<Decimal>().ok()?, false);
        }
        [annee, mois, jour] if annee.len() == 4 => (*jour, *mois, *annee),
        [jour, mois, annee] => (*jour, *mois, *annee),
        _ => return None,
    };
    let jour = nombre(jour.strip_suffix("er").unwrap_or(jour))?;
    let mois = nombre(mois).or_else(|| {
        MOIS.iter()
            .find(|(debut, _)| mois.starts_with(debut))
            .map(|(_, numero)| *numero)
    })?;
    let annee = match annee.len() {
        4 => annee.parse().ok()?,
        2 => {
            let court: i32 = annee.parse().ok()?;
            let siecle = if court <= aujourdhui().year() % 100 {
                2_000
            } else {
                1_900
            };
            siecle + court
        }
        _ => return None,
    };
    NaiveDate::from_ymd_opt(annee, mois, jour)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALINE: Uuid = Uuid::from_u128(7);

    fn classe(nom: &str) -> Classe {
        Classe {
            id: Uuid::now_v7(),
            nom: nom.into(),
            capacite: None,
            effectif: 0,
        }
    }

    fn reperes() -> Reperes {
        let categories = vec![Categorie {
            id: Uuid::now_v7(),
            code: "BOURSE".into(),
            nom: "Boursiers".into(),
        }];
        let matricules = HashMap::from([("ELV-1".to_string(), (ALINE, "Kabila Aline".into()))]);
        let tuteurs = vec![TuteurConnu {
            id: Uuid::now_v7(),
            recherche: "kabila joseph".into(),
            telephone: Some("+243812345678".into()),
            email: None,
        }];
        Reperes::nouveaux(
            vec![classe("1re Électronique A"), classe("7e A"), classe("7e E")],
            categories,
            matricules,
            tuteurs,
        )
    }

    /// Analyse complète, l'école comptant une seule élève : Aline Kabila Mwamba.
    fn analyser(lignes: &[Ligne], reperes: &Reperes) -> Vec<Analyse> {
        let mut analyses = lire(lignes, reperes);
        let aline = doublons::Fiche::from(Candidat {
            eleve: Some(ALINE),
            nom: "kabila mwamba aline".into(),
            naissance: NaiveDate::from_ymd_opt(2012, 3, 14),
            ..Candidat::default()
        });
        let semblables = candidats(&analyses)
            .into_iter()
            .map(|candidat| {
                doublons::comparer(&candidat.into(), &aline)
                    .map(|(motifs, _)| Doublon::Eleve(ALINE, motifs))
                    .into_iter()
                    .collect()
            })
            .collect();
        conclure(lignes, &mut analyses, semblables, reperes);
        analyses
    }

    fn ligne(numero: i32, changements: &[(&str, &str)]) -> Ligne {
        let mut valeurs: Valeurs = [
            ("last_name", "Ilunga"),
            ("first_name", "Élodie"),
            ("gender", "Fille"),
            ("birth_date", "14/03/2013"),
            ("class", "7ème A"),
            ("guardian1_last_name", "Ilunga"),
            ("guardian1_first_name", "Marc"),
            ("guardian1_relationship", "papa"),
            ("guardian1_phone", "812345679"),
        ]
        .iter()
        .map(|(cle, valeur)| ((*cle).to_string(), (*valeur).to_string()))
        .collect();
        for (cle, valeur) in changements {
            if valeur.is_empty() {
                valeurs.remove(*cle);
            } else {
                valeurs.insert((*cle).to_string(), (*valeur).to_string());
            }
        }
        Ligne {
            id: Uuid::now_v7(),
            line: numero,
            content: sqlx::types::Json(valeurs),
            decision: None,
            student_id: None,
            version: 1,
        }
    }

    fn champs(constats: &[Constat]) -> Vec<&str> {
        constats.iter().map(|c| c.champ.as_str()).collect()
    }

    #[test]
    fn une_date_s_ecrit_de_plusieurs_facons_mais_ne_se_devine_pas() {
        let attendue = NaiveDate::from_ymd_opt(2012, 3, 14);
        for texte in [
            "14/03/2012",
            "14-3-2012",
            "14.03.12",
            "2012-03-14",
            "14 mars 2012",
            "14-Mar-12",
            "14 MARS 2012",
            "2012/3/14",
            "14/03/2012 00:00",
            "40982",
        ] {
            assert_eq!(lire_date(texte), attendue, "{texte}");
        }
        assert_eq!(
            lire_date("1er août 2009"),
            NaiveDate::from_ymd_opt(2009, 8, 1)
        );
        assert_eq!(
            lire_date("5 juillet 1998"),
            NaiveDate::from_ymd_opt(1998, 7, 5)
        );
        assert_eq!(lire_date("5/7/98"), NaiveDate::from_ymd_opt(1998, 7, 5));
        for texte in [
            "03/25/2012",
            "31/02/2012",
            "2012",
            "14/03",
            "hier",
            "14/03/012",
            "1/2/3/4",
        ] {
            assert_eq!(lire_date(texte), None, "{texte}");
        }
    }

    #[test]
    fn les_classes_se_reconnaissent_sans_jamais_choisir_entre_deux() {
        let reperes = reperes();
        let trouvee = |texte: &str| reperes.classe(texte).map(|classe| classe.nom.as_str());
        for texte in [
            "1re Électronique A",
            "1ERE ELECTRONIQUE A",
            "1ère électronique a",
            "1 Electronique A",
        ] {
            assert_eq!(trouvee(texte), Some("1re Électronique A"), "{texte}");
        }
        for texte in ["7e A", "7ème A", "7A", "7 a", "7 ème A", "7eA"] {
            assert_eq!(trouvee(texte), Some("7e A"), "{texte}");
        }
        assert_eq!(trouvee("7 E"), Some("7e E"));
        for texte in ["7e", "7", "7e B", "Électronique A", "1re"] {
            assert_eq!(trouvee(texte), None, "{texte}");
        }
    }

    #[test]
    fn une_ligne_complete_est_prete_et_se_lit_sans_perte() {
        let reperes = reperes();
        let lignes = [ligne(
            2,
            &[("category", "boursiers"), ("matricule", "A-12")],
        )];
        let analyse = analyser(&lignes, &reperes).remove(0);
        assert_eq!(
            (analyse.etat, analyse.erreurs, analyse.avis),
            (Etat::Prete, vec![], vec![])
        );
        let fiche = analyse.fiche;
        assert_eq!(fiche.identite.genre.as_deref(), Some("F"));
        assert_eq!(
            fiche.identite.naissance,
            NaiveDate::from_ymd_opt(2013, 3, 14)
        );
        assert_eq!(fiche.classe, Some(reperes.classes[1].id));
        assert_eq!(fiche.categorie, Some(reperes.categories[0].id));
        assert_eq!(fiche.matricule.as_deref(), Some("A-12"));
        assert_eq!(fiche.tuteurs[0].relation, "father");
        assert_eq!(
            fiche.tuteurs[0].identite.telephone.as_deref(),
            Some("+243812345679")
        );
    }

    #[test]
    fn chaque_erreur_dit_la_colonne_et_quoi_corriger() {
        let reperes = reperes();
        let lignes = [
            ligne(
                2,
                &[
                    ("last_name", ""),
                    ("first_name", "=A1"),
                    ("gender", "x"),
                    ("birth_date", "31/02/2012"),
                    ("class", "8e Z"),
                    ("category", "Internes"),
                    ("matricule", "n° 5"),
                    ("guardian1_relationship", "voisine"),
                    ("guardian1_phone", "12"),
                    ("guardian1_email", "sans-arobase"),
                ],
            ),
            ligne(3, &[("guardian1_phone", ""), ("birth_date", "14/03/2999")]),
            ligne(
                5,
                &[
                    ("last_name", "Ilung\u{FFFD}"),
                    ("birth_date", "03/05/2012 ou 05/03/2012"),
                ],
            ),
            ligne(
                4,
                &[
                    ("guardian1_last_name", ""),
                    ("guardian1_first_name", ""),
                    ("guardian1_relationship", ""),
                    ("guardian1_phone", ""),
                ],
            ),
        ];
        let analyses = analyser(&lignes, &reperes);
        let mut trouves = champs(&analyses[0].erreurs);
        trouves.sort_unstable();
        assert_eq!(
            trouves,
            [
                "birth_date",
                "category",
                "class",
                "first_name",
                "gender",
                "guardian1_email",
                "guardian1_phone",
                "guardian1_relationship",
                "last_name",
                "matricule",
            ]
        );
        let message = |champ: &str| {
            let constat = analyses[0].erreurs.iter().find(|c| c.champ == champ);
            constat.map(|c| c.message.clone()).unwrap_or_default()
        };
        assert_eq!(message("last_name"), "Indiquez le nom de l'élève.");
        assert!(message("first_name").contains("formule"));
        assert!(message("birth_date").contains("« 31/02/2012 »"));
        assert!(message("category").contains("Boursiers"));
        assert_eq!(
            champs(&analyses[1].erreurs),
            ["birth_date", "guardian1_phone"]
        );
        assert_eq!(champs(&analyses[2].erreurs), ["last_name", "birth_date"]);
        assert!(
            analyses[2].erreurs[0]
                .message
                .starts_with("Une lettre s'est perdue")
        );
        assert!(analyses[2].erreurs[1].message.contains("inversés"));
        assert_eq!(champs(&analyses[3].erreurs), ["guardian1_last_name"]);
        assert!(analyses.iter().all(|analyse| analyse.etat == Etat::Erreur));
    }

    #[test]
    fn un_doublon_probable_est_mis_de_cote_jusqu_a_une_decision() {
        let reperes = reperes();
        let aline: &[(&str, &str)] = &[
            ("last_name", "ALINE"),
            ("first_name", "Kabila"),
            ("birth_date", "14/03/2012"),
            ("matricule", "ELV-1"),
        ];
        let mut lignes = vec![
            ligne(2, aline),
            ligne(3, &[]),
            ligne(4, &[("first_name", "Elodi")]),
            // Une sœur : autre prénom, autre date, mêmes parents.
            ligne(5, &[("first_name", "Sarah"), ("birth_date", "15/03/2015")]),
        ];
        let analyses = analyser(&lignes, &reperes);
        assert_eq!(analyses[0].etat, Etat::Doublon);
        assert_eq!(
            analyses[0].doublons,
            [Doublon::Eleve(
                ALINE,
                vec!["Même nom, moins complet", "Même date de naissance"]
            )]
        );
        assert_eq!(analyses[1].etat, Etat::Prete);
        assert_eq!(analyses[2].etat, Etat::Doublon);
        assert!(
            matches!(&analyses[2].doublons[..], [Doublon::Ligne(3, nom, _)] if nom == "Ilunga Élodie"),
            "{:?}",
            analyses[2].doublons
        );
        assert_eq!(analyses[3].etat, Etat::Prete);

        // Créer malgré tout : le matricule déjà pris redevient une erreur.
        lignes[0].decision = Some("create".into());
        lignes[1].decision = Some("skip".into());
        let analyses = analyser(&lignes, &reperes);
        assert_eq!(champs(&analyses[0].erreurs), ["matricule"]);
        assert_eq!(analyses[1].etat, Etat::Ecartee);
        assert_eq!(
            analyses[2].etat,
            Etat::Prete,
            "la ligne semblable est écartée"
        );
    }

    #[test]
    fn un_nom_demesure_ne_se_compare_que_par_son_debut() {
        let nom = |nom: &str| {
            let fiche = analyser(&[ligne(2, &[("last_name", nom)])], &reperes()).remove(0);
            fiche.fiche.candidat().nom
        };
        assert_eq!(nom("Tshibangu wa Kalonji"), "tshibangu wa kalonji elodie");
        assert_eq!(nom(&"a ".repeat(50)), ["a"; 10].join(" "));
        assert_eq!(nom(&"é".repeat(100)), "e".repeat(80));
    }

    #[test]
    fn un_matricule_repete_dans_le_fichier_est_signale_des_deux_cotes() {
        let lignes = [
            ligne(2, &[("matricule", "A-1")]),
            ligne(
                3,
                &[
                    ("matricule", "A-1"),
                    ("first_name", "Zoé"),
                    ("birth_date", "1/1/2014"),
                ],
            ),
        ];
        let analyses = analyser(&lignes, &reperes());
        for (analyse, autre) in analyses.iter().zip(["ligne 3", "ligne 2"]) {
            assert!(analyse.erreurs[0].message.contains(autre));
        }
    }

    #[test]
    fn des_freres_et_soeurs_partagent_leurs_tuteurs() {
        let reperes = reperes();
        let mere: &[(&str, &str)] = &[
            ("guardian2_last_name", "Mbuyi"),
            ("guardian2_first_name", "Chantal"),
            ("guardian2_relationship", "Mère"),
        ];
        let connu: &[(&str, &str)] = &[
            ("first_name", "Zoé"),
            ("birth_date", "2/2/2015"),
            ("guardian1_last_name", "Joseph"),
            ("guardian1_first_name", "KABILA"),
            ("guardian1_phone", "0812 345 678 / 0998 765 432"),
        ];
        let lignes = [
            ligne(2, mere),
            ligne(
                3,
                &[mere, &[("first_name", "Paul"), ("birth_date", "2/2/2016")]].concat(),
            ),
            ligne(4, connu),
            ligne(
                5,
                &[
                    ("guardian2_last_name", "Ilunga"),
                    ("guardian2_first_name", "Marc"),
                    ("guardian2_relationship", "oncle"),
                    ("guardian2_phone", "0812345679"),
                    ("birth_date", "3/3/2016"),
                ],
            ),
        ];
        let analyses = analyser(&lignes, &reperes);
        let cles = |rang: usize| -> Vec<&str> {
            analyses[rang]
                .fiche
                .tuteurs
                .iter()
                .map(|t| t.cle.as_str())
                .collect()
        };
        assert_eq!(cles(0).len(), 2);
        assert_eq!(cles(0), cles(1));
        assert!(
            analyses[2].fiche.tuteurs[0].connu.is_some(),
            "tuteur déjà enregistré"
        );
        assert_eq!(
            champs(&analyses[2].avis),
            ["guardian1_phone", "guardian1_last_name"]
        );
        assert_eq!(champs(&analyses[3].erreurs), ["guardian2_last_name"]);
    }
}
