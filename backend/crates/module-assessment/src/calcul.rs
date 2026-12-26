//! Calcul des résultats (domain-model § 10.2 et § 10.7), sans base de données.
//!
//! Pour un cours et une période, chaque catégorie est ramenée à son maximum de
//! bulletin au prorata des poids de ses évaluations :
//!
//! ```text
//! points = maximum × Σ(poids × note / maximum de l'évaluation) / Σ(poids)
//! ```
//!
//! - une note **manquante** n'entre ni au numérateur ni au dénominateur : elle
//!   est comptée à part, jamais transformée en zéro ;
//! - une **absence** est neutralisée ou vaut zéro, selon la règle de l'école ;
//! - une catégorie sans aucune note exploitable sort du total *et* du maximum ;
//! - un semestre agrège les travaux journaliers de chacune de ses périodes et
//!   son examen.
//!
//! Rien n'est arrondi ici, hors [`arrondir_affichage`]. [`PRECISION`] décimales
//! sont conservées : c'est la forme canonique d'une fraction, pas un arrondi de
//! gestion.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use kernel::texte::normaliser;
use rust_decimal::{Decimal, RoundingStrategy};
use uuid::Uuid;

/// Décimales conservées et stockées (`subject_results`).
pub const PRECISION: u32 = 16;
/// Décimales comparées : au-delà, l'écart vient de la division, pas des notes.
const PRECISION_COMPARAISON: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Nature {
    /// Travaux journaliers : une colonne par période.
    Continu,
    /// Examen : une colonne par semestre.
    Examen,
    /// Repêchage : remplace l'examen si le barème l'active.
    Repechage,
}

impl Nature {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Continu => "continuous",
            Self::Examen => "exam",
            Self::Repechage => "remedial",
        }
    }

    pub fn lire(code: &str) -> Option<Self> {
        [Self::Continu, Self::Examen, Self::Repechage]
            .into_iter()
            .find(|nature| nature.code() == code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegleAbsence {
    /// L'évaluation ne compte pas pour l'élève absent.
    Exclure,
    /// L'absence vaut zéro.
    Zero,
}

impl RegleAbsence {
    pub fn lire(code: &str) -> Option<Self> {
        match code {
            "exclude" => Some(Self::Exclure),
            "zero" => Some(Self::Zero),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegleRepechage {
    /// Le meilleur de l'examen et du repêchage est retenu.
    Meilleure,
    /// Le repêchage remplace l'examen, même s'il est moins bon.
    Remplace,
}

impl RegleRepechage {
    pub fn lire(code: &str) -> Option<Self> {
        match code {
            "best" => Some(Self::Meilleure),
            "replace" => Some(Self::Remplace),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategorieBareme {
    pub id: Uuid,
    pub nature: Nature,
    /// Maximum de la catégorie au bulletin, pour une période (travaux
    /// journaliers) ou pour le semestre (examen, repêchage).
    pub maximum: Decimal,
    /// Périodes ou semestres dont le maximum diffère (FR-RCP-012).
    pub par_periode: Vec<(Uuid, Decimal)>,
}

impl CategorieBareme {
    fn maximum_pour(&self, periode: Option<Uuid>) -> Decimal {
        maximum_pour(self.maximum, &self.par_periode, periode)
    }
}

/// Maximum d'une période : le sien s'il est réglé, sinon celui de l'année.
pub fn maximum_pour(
    maximum: Decimal,
    par_periode: &[(Uuid, Decimal)],
    periode: Option<Uuid>,
) -> Decimal {
    par_periode
        .iter()
        .find(|(propre, _)| Some(*propre) == periode)
        .map_or(maximum, |(_, propre)| *propre)
}

/// Règles applicables à un cours. Les catégories suivent l'ordre du bulletin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bareme {
    pub categories: Vec<CategorieBareme>,
    pub absence: RegleAbsence,
    /// `None` : repêchage désactivé, ses notes sont ignorées.
    pub repechage: Option<RegleRepechage>,
    /// Le repêchage n'est ouvert qu'en dessous de ce pourcentage du cours.
    /// `None` : l'école n'a pas réglé d'éligibilité, il est ouvert à tous.
    pub repechage_sous: Option<Decimal>,
}

impl Bareme {
    /// Maximum d'une colonne. Le repêchage remplace l'examen : il suit son
    /// maximum, même quand un semestre a le sien.
    fn maximum(&self, categorie: &CategorieBareme, periode: Option<Uuid>) -> Decimal {
        if categorie.nature != Nature::Repechage {
            return categorie.maximum_pour(periode);
        }
        let (propre, annuel) = self
            .categories
            .iter()
            .filter(|c| c.nature == Nature::Examen)
            .fold((Decimal::ZERO, Decimal::ZERO), |(propre, annuel), c| {
                (propre + c.maximum_pour(periode), annuel + c.maximum)
            });
        if annuel > Decimal::ZERO {
            canonique(categorie.maximum * propre / annuel)
        } else {
            categorie.maximum
        }
    }

    /// L'élève peut-il être repêché dans ce cours ? Sans note d'examen, son
    /// résultat n'est pas encore établi : il le peut.
    fn ouvre_le_repechage(
        &self,
        categories: &[TotalCategorie],
        initial: Option<&TotalCours>,
    ) -> bool {
        let (Some(seuil), Some(initial)) = (self.repechage_sous, initial) else {
            return true;
        };
        let mut examens = categories
            .iter()
            .filter(|c| c.nature == Nature::Examen)
            .peekable();
        let examen_sans_note = examens.peek().is_some() && examens.all(|c| c.points.is_none());
        examen_sans_note || comparable(initial.pourcentage) < comparable(seuil)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    Valeur(Decimal),
    Absent,
    Manquante,
}

impl Note {
    pub fn depuis(score: Option<Decimal>, absent: bool) -> Self {
        match (score, absent) {
            (_, true) => Self::Absent,
            (Some(valeur), false) => Self::Valeur(valeur),
            (None, false) => Self::Manquante,
        }
    }
}

/// Note d'un élève à une évaluation, avec ce qu'il faut pour la pondérer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Epreuve {
    pub periode: Uuid,
    pub categorie: Uuid,
    pub maximum: Decimal,
    pub poids: Decimal,
    pub note: Note,
}

/// Une colonne du bulletin pour un cours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotalCategorie {
    pub categorie: Uuid,
    pub nature: Nature,
    /// Période des travaux journaliers ; absente pour l'examen et le repêchage,
    /// qui valent pour tout le semestre.
    pub periode: Option<Uuid>,
    /// `None` : aucune note exploitable.
    pub points: Option<Decimal>,
    pub maximum: Decimal,
    /// `false` si la catégorie n'entre pas dans le total (sans note, ou
    /// remplacée par le repêchage).
    pub retenue: bool,
    pub epreuves: u32,
    pub manquantes: u32,
    pub absences: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotalCours {
    pub total: Decimal,
    pub maximum: Decimal,
    pub pourcentage: Decimal,
}

impl TotalCours {
    fn nouveau(total: Decimal, maximum: Decimal) -> Option<Self> {
        (maximum > Decimal::ZERO).then(|| Self {
            total: canonique(total),
            maximum: canonique(maximum),
            pourcentage: canonique(total * Decimal::ONE_HUNDRED / maximum),
        })
    }
}

/// Résultat d'un élève dans un cours. `total` est `None` pour un cours sans
/// aucune note : il est signalé, jamais compté comme zéro.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultatCours {
    pub categories: Vec<TotalCategorie>,
    pub total: Option<TotalCours>,
    /// Total avant repêchage, seulement s'il en diffère.
    pub avant_repechage: Option<TotalCours>,
    pub manquantes: u32,
    pub absences: u32,
    /// Le repêchage existe dans ce barème, mais l'élève a déjà réussi le cours :
    /// une note de repêchage n'y compterait pas.
    pub repechage_ferme: bool,
}

/// Forme stockée d'une valeur calculée ([`PRECISION`] décimales).
pub fn canonique(valeur: Decimal) -> Decimal {
    valeur.round_dp(PRECISION).normalize()
}

/// Valeur à comparer entre deux élèves : deux fractions égales obtenues par des
/// chemins différents doivent être ex æquo.
pub fn comparable(valeur: Decimal) -> Decimal {
    valeur.round_dp(PRECISION_COMPARAISON).normalize()
}

/// Arrondi d'affichage (DM-INV-042) : une décimale, demi supérieur. 73,8888… %
/// s'affiche 73,9 %.
pub fn arrondir_affichage(valeur: Decimal) -> Decimal {
    arrondir(valeur, 1)
}

/// Arrondi d'affichage à `decimales` décimales, demi supérieur.
pub fn arrondir(valeur: Decimal, decimales: u32) -> Decimal {
    let mut arrondi = comparable(valeur)
        .round_dp_with_strategy(decimales, RoundingStrategy::MidpointAwayFromZero);
    arrondi.rescale(decimales);
    arrondi
}

/// Points d'un groupe d'épreuves, ramenés à `maximum`.
fn points_du_groupe(
    maximum: Decimal,
    epreuves: &[&Epreuve],
    absence: RegleAbsence,
) -> Option<Decimal> {
    let (mut obtenus, mut poids) = (Decimal::ZERO, Decimal::ZERO);
    for epreuve in epreuves {
        let note = match (epreuve.note, absence) {
            (Note::Valeur(note), _) => note,
            (Note::Absent, RegleAbsence::Zero) => Decimal::ZERO,
            (Note::Absent, RegleAbsence::Exclure) | (Note::Manquante, _) => continue,
        };
        if epreuve.maximum <= Decimal::ZERO || epreuve.poids <= Decimal::ZERO {
            continue;
        }
        obtenus += epreuve.poids * note / epreuve.maximum;
        poids += epreuve.poids;
    }
    (poids > Decimal::ZERO).then(|| maximum * obtenus / poids)
}

fn compter(epreuves: &[&Epreuve], voulue: Note) -> u32 {
    let nombre = epreuves.iter().filter(|e| e.note == voulue).count();
    u32::try_from(nombre).unwrap_or(u32::MAX)
}

/// Ce que couvre un calcul : une période seule, ou un semestre et ses périodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Etendue {
    /// Périodes de travaux journaliers, dans l'ordre des colonnes.
    pub periodes: Vec<Uuid>,
    /// Période de premier niveau qui porte l'examen ; `None` pour une période
    /// interne à un semestre.
    pub semestre: Option<Uuid>,
    /// Semestre dont les maxima d'examen s'appliquent, y compris à une période
    /// interne.
    racine: Option<Uuid>,
}

impl Etendue {
    /// Période interne au semestre `racine`.
    pub fn periode(id: Uuid, racine: Option<Uuid>) -> Self {
        Self {
            periodes: vec![id],
            semestre: None,
            racine,
        }
    }

    /// Semestre et ses périodes ; sans période interne, il porte lui-même les
    /// travaux journaliers.
    pub fn semestre(id: Uuid, periodes: Vec<Uuid>) -> Self {
        Self {
            periodes: if periodes.is_empty() {
                vec![id]
            } else {
                periodes
            },
            semestre: Some(id),
            racine: Some(id),
        }
    }

    pub fn contient(&self, periode: Uuid) -> bool {
        self.semestre == Some(periode) || self.periodes.contains(&periode)
    }

    /// Colonnes d'une catégorie : `(période, attendue)`. Une colonne attendue
    /// figure au résultat même sans évaluation.
    fn colonnes(&self, nature: Nature) -> Vec<(Option<Uuid>, bool)> {
        match nature {
            Nature::Continu => {
                let mut colonnes: Vec<_> =
                    self.periodes.iter().map(|id| (Some(*id), true)).collect();
                if let Some(semestre) = self.semestre
                    && !self.periodes.contains(&semestre)
                {
                    colonnes.push((Some(semestre), false));
                }
                colonnes
            }
            Nature::Examen => vec![(None, self.semestre.is_some())],
            Nature::Repechage => vec![(None, false)],
        }
    }
}

/// Résultat d'un élève dans un cours sur une période ou un semestre.
pub fn resultat_cours(bareme: &Bareme, etendue: &Etendue, epreuves: &[Epreuve]) -> ResultatCours {
    let mut categories = Vec::new();
    for categorie in &bareme.categories {
        if categorie.nature == Nature::Repechage && bareme.repechage.is_none() {
            continue;
        }
        for (periode, attendue) in etendue.colonnes(categorie.nature) {
            let groupe: Vec<&Epreuve> = epreuves
                .iter()
                .filter(|e| {
                    e.categorie == categorie.id
                        && match periode {
                            Some(periode) => e.periode == periode,
                            None => etendue.contient(e.periode),
                        }
                })
                .collect();
            if groupe.is_empty() && !attendue {
                continue;
            }
            // Être absent au repêchage laisse la note d'examen inchangée.
            let absence = match categorie.nature {
                Nature::Repechage => RegleAbsence::Exclure,
                _ => bareme.absence,
            };
            let maximum = bareme.maximum(categorie, periode.or(etendue.racine));
            let points = points_du_groupe(maximum, &groupe, absence);
            categories.push(TotalCategorie {
                categorie: categorie.id,
                nature: categorie.nature,
                periode,
                points,
                maximum,
                retenue: points.is_some() && categorie.nature != Nature::Repechage,
                epreuves: u32::try_from(groupe.len()).unwrap_or(u32::MAX),
                manquantes: compter(&groupe, Note::Manquante),
                absences: compter(&groupe, Note::Absent),
            });
        }
    }

    let sommer = |categories: &[TotalCategorie]| {
        let (total, maximum) = categories
            .iter()
            .filter(|c| c.retenue)
            .fold((Decimal::ZERO, Decimal::ZERO), |(total, maximum), c| {
                (total + c.points.unwrap_or_default(), maximum + c.maximum)
            });
        TotalCours::nouveau(total, maximum)
    };
    let initial = sommer(&categories);
    // Pour un élève non éligible, le repêchage n'existe pas : ni note, ni colonne.
    let repechage_ferme =
        bareme.repechage.is_some() && !bareme.ouvre_le_repechage(&categories, initial.as_ref());
    if repechage_ferme {
        categories.retain(|c| c.nature != Nature::Repechage);
    }
    let repeche = bareme
        .repechage
        .is_some_and(|regle| appliquer_repechage(&mut categories, regle));
    let total = if repeche {
        sommer(&categories)
    } else {
        initial.clone()
    };
    ResultatCours {
        manquantes: categories
            .iter()
            .filter(|c| c.nature != Nature::Repechage)
            .map(|c| c.manquantes)
            .sum(),
        absences: categories
            .iter()
            .filter(|c| c.nature != Nature::Repechage)
            .map(|c| c.absences)
            .sum(),
        avant_repechage: if repeche { initial } else { None },
        categories,
        total,
        repechage_ferme,
    }
}

/// Le repêchage remplace l'examen (ou, sans examen, l'ensemble du cours), au
/// même maximum : le total reste comparable à celui des autres élèves.
fn appliquer_repechage(categories: &mut [TotalCategorie], regle: RegleRepechage) -> bool {
    let (mut points, mut maximum) = (Decimal::ZERO, Decimal::ZERO);
    for categorie in categories.iter().filter(|c| c.nature == Nature::Repechage) {
        if let Some(obtenus) = categorie.points {
            points += obtenus;
            maximum += categorie.maximum;
        }
    }
    if maximum <= Decimal::ZERO {
        return false;
    }
    let part = points / maximum;
    let cible = if categories.iter().any(|c| c.nature == Nature::Examen) {
        Nature::Examen
    } else {
        Nature::Continu
    };
    let bloc = categories.iter().filter(|c| c.nature == cible);
    let (obtenus, maximum_bloc) = bloc
        .filter(|c| c.points.is_some())
        .fold((Decimal::ZERO, Decimal::ZERO), |(obtenus, max), c| {
            (obtenus + c.points.unwrap_or_default(), max + c.maximum)
        });
    if regle == RegleRepechage::Meilleure
        && maximum_bloc > Decimal::ZERO
        && comparable(part) <= comparable(obtenus / maximum_bloc)
    {
        return false;
    }
    // Sans note d'examen, le repêchage compte sur le maximum de l'examen.
    let maximum_retenu = if maximum_bloc > Decimal::ZERO {
        maximum_bloc
    } else {
        categories
            .iter()
            .filter(|c| c.nature == cible)
            .map(|c| c.maximum)
            .sum()
    };
    let maximum_retenu = if maximum_retenu > Decimal::ZERO {
        maximum_retenu
    } else {
        maximum
    };
    let mut premiere = true;
    for categorie in categories.iter_mut() {
        if categorie.nature == cible {
            categorie.retenue = false;
        } else if categorie.nature == Nature::Repechage && categorie.points.is_some() {
            // Une seule colonne porte le résultat rectifié.
            categorie.retenue = premiere;
            if premiere {
                categorie.points = Some(part * maximum_retenu);
                categorie.maximum = maximum_retenu;
            }
            premiere = false;
        }
    }
    true
}

/// Total général pondéré (§ 10.7) : Σ(total × coefficient) / Σ(maximum × coefficient).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotalGeneral {
    pub points: Decimal,
    pub maximum: Decimal,
    pub pourcentage: Decimal,
    pub cours: usize,
}

/// `lignes` : (total, maximum, coefficient effectif) de chaque cours noté.
pub fn total_general(
    lignes: impl IntoIterator<Item = (Decimal, Decimal, Decimal)>,
) -> Option<TotalGeneral> {
    let (mut points, mut maximum, mut cours) = (Decimal::ZERO, Decimal::ZERO, 0);
    for (total, max, coefficient) in lignes {
        points += total * coefficient;
        maximum += max * coefficient;
        cours += 1;
    }
    (maximum > Decimal::ZERO).then(|| TotalGeneral {
        points: canonique(points),
        maximum: canonique(maximum),
        pourcentage: canonique(points * Decimal::ONE_HUNDRED / maximum),
        cours,
    })
}

/// Clé de départage des ex æquo : nom, prénom, post-nom, sans casse ni accents.
/// Le matricule rend l'ordre stable entre homonymes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CleAlphabetique(String, String, String, String);

impl CleAlphabetique {
    pub fn nouvelle(nom: &str, prenom: &str, post_nom: Option<&str>, matricule: &str) -> Self {
        Self(
            normaliser(nom),
            normaliser(prenom),
            normaliser(post_nom.unwrap_or_default()),
            matricule.to_string(),
        )
    }
}

/// Rangs par pourcentage décroissant ; à égalité, l'ordre alphabétique décide
/// et chaque élève garde un rang distinct. Un élève sans résultat n'est pas
/// classé.
pub fn classer(candidats: &[(Option<Decimal>, &CleAlphabetique)]) -> Vec<Option<i32>> {
    let mut ordre: Vec<(Decimal, &CleAlphabetique, usize)> = candidats
        .iter()
        .enumerate()
        .filter_map(|(position, (valeur, cle))| {
            valeur.map(|valeur| (comparable(valeur), *cle, position))
        })
        .collect();
    ordre.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    let mut rangs = vec![None; candidats.len()];
    for (rang, (_, _, position)) in ordre.into_iter().enumerate() {
        rangs[position] = i32::try_from(rang + 1).ok();
    }
    rangs
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statistiques {
    pub effectif: usize,
    pub moyenne: Decimal,
    pub minimum: Decimal,
    pub maximum: Decimal,
    /// Nombre de valeurs dans chaque intervalle `[borne, borne suivante[`, la
    /// dernière borne étant incluse.
    pub repartition: Vec<usize>,
}

/// Statistiques d'une série de pourcentages. `bornes` est croissante.
pub fn statistiques(valeurs: &[Decimal], bornes: &[Decimal]) -> Option<Statistiques> {
    let minimum = valeurs.iter().min().copied()?;
    let maximum = valeurs.iter().max().copied()?;
    let somme: Decimal = valeurs.iter().sum();
    let mut repartition = vec![0; bornes.len().saturating_sub(1)];
    for valeur in valeurs {
        let valeur = comparable(*valeur);
        let intervalle = bornes
            .windows(2)
            .position(|b| valeur >= b[0] && valeur < b[1]);
        let derniere = bornes.last().is_some_and(|borne| valeur == *borne);
        if let Some(case) = intervalle.or(derniere.then(|| bornes.len().saturating_sub(2)))
            && let Some(nombre) = repartition.get_mut(case)
        {
            *nombre += 1;
        }
    }
    Some(Statistiques {
        effectif: valeurs.len(),
        moyenne: canonique(somme / Decimal::from(valeurs.len())),
        minimum,
        maximum,
        repartition,
    })
}

#[derive(Debug, Clone)]
pub struct CoursClasse {
    pub id: Uuid,
    /// Coefficient effectif : celui de la classe, sinon celui de l'offre.
    pub coefficient: Decimal,
    /// `None` : aucun barème ne couvre ce cours, il n'est pas calculé.
    pub bareme: Option<Bareme>,
}

#[derive(Debug, Clone)]
pub struct EleveClasse {
    pub inscription: Uuid,
    pub cle: CleAlphabetique,
    /// Entrée dans la classe : rien n'est attendu de l'élève avant cette date.
    pub entree: NaiveDate,
}

/// Évaluation publiée d'un cours de la classe.
#[derive(Debug, Clone)]
pub struct EvaluationClasse {
    pub id: Uuid,
    pub cours: Uuid,
    pub periode: Uuid,
    pub categorie: Uuid,
    pub maximum: Decimal,
    pub poids: Decimal,
    pub date: NaiveDate,
}

/// Note enregistrée. `evaluation` peut appartenir à l'ancienne classe d'un élève
/// qui a changé de classe : elle compte alors pour le même cours (`cours`).
#[derive(Debug, Clone)]
pub struct NoteClasse {
    pub inscription: Uuid,
    pub evaluation: Uuid,
    pub cours: Uuid,
    pub epreuve: Epreuve,
}

#[derive(Debug, Clone, Default)]
pub struct Classe {
    pub cours: Vec<CoursClasse>,
    pub eleves: Vec<EleveClasse>,
    pub evaluations: Vec<EvaluationClasse>,
    pub notes: Vec<NoteClasse>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneResultat {
    pub inscription: Uuid,
    pub cours: Uuid,
    pub coefficient: Decimal,
    pub resultat: ResultatCours,
    /// Rang de l'élève dans ce cours.
    pub rang: Option<i32>,
}

/// Résultats de toute une classe sur une période ou un semestre. Déterministe :
/// mêmes données, mêmes résultats.
pub fn calculer_classe(classe: &Classe, etendue: &Etendue) -> Vec<LigneResultat> {
    let mut attendues: HashMap<Uuid, Vec<&EvaluationClasse>> = HashMap::new();
    for evaluation in &classe.evaluations {
        if etendue.contient(evaluation.periode) {
            attendues
                .entry(evaluation.cours)
                .or_default()
                .push(evaluation);
        }
    }
    let mut notes: HashMap<(Uuid, Uuid), Vec<&NoteClasse>> = HashMap::new();
    for note in &classe.notes {
        if etendue.contient(note.epreuve.periode) {
            notes
                .entry((note.inscription, note.cours))
                .or_default()
                .push(note);
        }
    }

    let mut lignes = Vec::with_capacity(classe.cours.len() * classe.eleves.len());
    for cours in &classe.cours {
        let Some(bareme) = &cours.bareme else {
            continue;
        };
        let natures: BTreeMap<Uuid, Nature> = bareme
            .categories
            .iter()
            .map(|categorie| (categorie.id, categorie.nature))
            .collect();
        let evaluations = attendues.get(&cours.id).map(Vec::as_slice).unwrap_or(&[]);
        let debut = lignes.len();
        for eleve in &classe.eleves {
            let saisies = notes
                .get(&(eleve.inscription, cours.id))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let mut epreuves: Vec<Epreuve> = saisies.iter().map(|note| note.epreuve).collect();
            for evaluation in evaluations {
                // Le repêchage ne concerne que les élèves qui le passent.
                let attendue = evaluation.date >= eleve.entree
                    && natures.get(&evaluation.categorie) != Some(&Nature::Repechage)
                    && !saisies.iter().any(|note| note.evaluation == evaluation.id);
                if attendue {
                    epreuves.push(Epreuve {
                        periode: evaluation.periode,
                        categorie: evaluation.categorie,
                        maximum: evaluation.maximum,
                        poids: evaluation.poids,
                        note: Note::Manquante,
                    });
                }
            }
            lignes.push(LigneResultat {
                inscription: eleve.inscription,
                cours: cours.id,
                coefficient: cours.coefficient,
                resultat: resultat_cours(bareme, etendue, &epreuves),
                rang: None,
            });
        }
        let candidats: Vec<_> = lignes[debut..]
            .iter()
            .zip(&classe.eleves)
            .map(|(ligne, eleve)| {
                let pourcentage = ligne.resultat.total.as_ref().map(|total| total.pourcentage);
                (pourcentage, &eleve.cle)
            })
            .collect();
        let rangs = classer(&candidats);
        for (ligne, rang) in lignes[debut..].iter_mut().zip(rangs) {
            ligne.rang = rang;
        }
    }
    lignes
}

/// Résultat général d'un élève et son rang dans la classe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classement {
    pub inscription: Uuid,
    pub general: Option<TotalGeneral>,
    pub rang: Option<i32>,
}

/// Total général et rang de chaque élève, dans l'ordre de `eleves`.
pub fn classer_classe(eleves: &[EleveClasse], lignes: &[LigneResultat]) -> Vec<Classement> {
    let mut par_eleve: HashMap<Uuid, Vec<(Decimal, Decimal, Decimal)>> = HashMap::new();
    for ligne in lignes {
        if let Some(total) = &ligne.resultat.total {
            par_eleve.entry(ligne.inscription).or_default().push((
                total.total,
                total.maximum,
                ligne.coefficient,
            ));
        }
    }
    let generaux: Vec<Option<TotalGeneral>> = eleves
        .iter()
        .map(|eleve| {
            total_general(
                par_eleve
                    .get(&eleve.inscription)
                    .into_iter()
                    .flatten()
                    .copied(),
            )
        })
        .collect();
    let candidats: Vec<_> = generaux
        .iter()
        .zip(eleves)
        .map(|(general, eleve)| (general.as_ref().map(|g| g.pourcentage), &eleve.cle))
        .collect();
    classer(&candidats)
        .into_iter()
        .zip(generaux.iter().zip(eleves))
        .map(|(rang, (general, eleve))| Classement {
            inscription: eleve.inscription,
            general: general.clone(),
            rang,
        })
        .collect()
}

#[cfg(test)]
#[path = "calcul_tests.rs"]
mod tests;
