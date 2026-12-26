//! Calculs du bulletin (domain-model § 10.7), sans base de données.
//!
//! Les résultats par cours viennent du module Évaluations, déjà pondérés et non
//! arrondis. Ce fichier en tire le total général, le rang, la synthèse annuelle
//! et la décision, avec les conventions de ce module : seize décimales
//! conservées, dix comparées, une seule affichée.

use kernel::texte::normaliser;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const PRECISION: u32 = 16;
/// Au-delà, l'écart entre deux élèves vient de la division, pas des notes.
const PRECISION_COMPARAISON: u32 = 10;

pub fn canonique(valeur: Decimal) -> Decimal {
    valeur.round_dp(PRECISION).normalize()
}

fn comparable(valeur: Decimal) -> Decimal {
    valeur.round_dp(PRECISION_COMPARAISON).normalize()
}

/// Arrondi au plus proche (demi supérieur), avec exactement ces décimales.
pub fn arrondir(valeur: Decimal, decimales: u32) -> Decimal {
    let mut arrondi = comparable(valeur)
        .round_dp_with_strategy(decimales, RoundingStrategy::MidpointAwayFromZero);
    arrondi.rescale(decimales);
    arrondi
}

/// Nombre affiché en français : 73,8888… % s'écrit « 73,9 ».
pub fn afficher(valeur: Decimal, decimales: u32) -> String {
    arrondir(valeur, decimales).to_string().replace('.', ",")
}

/// Maximum ou coefficient : sans décimale inutile (« 40 », « 1,5 »).
pub fn afficher_court(valeur: Decimal) -> String {
    comparable(valeur).to_string().replace('.', ",")
}

/// Total pondéré et pourcentage : Σ(total × coefficient) / Σ(maximum × coefficient).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Total {
    pub points: Decimal,
    pub max: Decimal,
    pub percentage: Decimal,
}

/// `lignes` : points et maximum pondérés de chaque cours noté. `None` si rien
/// n'est noté : un élève sans note n'a pas zéro, il n'a pas de résultat.
pub fn totaliser(lignes: impl IntoIterator<Item = (Decimal, Decimal)>) -> Option<Total> {
    let (points, max) = lignes
        .into_iter()
        .fold((Decimal::ZERO, Decimal::ZERO), |(points, max), ligne| {
            (points + ligne.0, max + ligne.1)
        });
    (max > Decimal::ZERO).then(|| Total {
        points: canonique(points),
        max: canonique(max),
        percentage: canonique(points * Decimal::ONE_HUNDRED / max),
    })
}

/// Règle de synthèse annuelle choisie dans le modèle (DM-INV-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegleAnnuelle {
    /// Σ points pondérés ÷ Σ maxima pondérés, tous semestres confondus.
    AnnualWeightedPercentage,
    /// Moyenne simple des pourcentages semestriels.
    AverageSemesterPercentages,
}

impl RegleAnnuelle {
    pub fn lire(code: &str) -> Option<Self> {
        match code {
            "annual_weighted_percentage" => Some(Self::AnnualWeightedPercentage),
            "average_semester_percentages" => Some(Self::AverageSemesterPercentages),
            _ => None,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::AnnualWeightedPercentage => "annual_weighted_percentage",
            Self::AverageSemesterPercentages => "average_semester_percentages",
        }
    }

    /// Une école en trimestres ne lit pas « semestriels » : le mot suit le nombre de
    /// parties de l'année.
    pub const fn libelle(self, parties: usize) -> &'static str {
        match (self, parties) {
            (Self::AnnualWeightedPercentage, _) => "pourcentage pondéré annuel",
            (Self::AverageSemesterPercentages, 2) => "moyenne des pourcentages semestriels",
            (Self::AverageSemesterPercentages, 3) => "moyenne des pourcentages trimestriels",
            (Self::AverageSemesterPercentages, _) => {
                "moyenne des pourcentages de chaque partie de l'année"
            }
        }
    }
}

/// Synthèse de l'année à partir des totaux de chaque semestre. Un semestre sans
/// résultat (arrivée en cours d'année) n'entre pas dans le calcul.
pub fn synthese_annuelle(regle: RegleAnnuelle, semestres: &[Option<Total>]) -> Option<Total> {
    let notes: Vec<&Total> = semestres.iter().flatten().collect();
    let mut total = totaliser(notes.iter().map(|total| (total.points, total.max)))?;
    if regle == RegleAnnuelle::AverageSemesterPercentages {
        let somme: Decimal = notes.iter().map(|total| total.percentage).sum();
        total.percentage = canonique(somme / Decimal::from(notes.len()));
    }
    Some(total)
}

/// Départage des ex æquo : nom, prénom, post-nom, puis matricule entre
/// homonymes, sans casse ni accents (DM-INV-042).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CleAlphabetique([String; 4]);

impl CleAlphabetique {
    pub fn nouvelle(nom: &str, prenom: &str, post_nom: Option<&str>, matricule: &str) -> Self {
        Self([
            normaliser(nom),
            normaliser(prenom),
            normaliser(post_nom.unwrap_or_default()),
            matricule.to_owned(),
        ])
    }
}

/// Rangs par pourcentage décroissant. Un élève sans résultat n'est pas classé.
pub fn classer(candidats: &[(Option<Decimal>, CleAlphabetique)]) -> Vec<Option<i32>> {
    let mut ordre: Vec<(Decimal, &CleAlphabetique, usize)> = candidats
        .iter()
        .enumerate()
        .filter_map(|(position, (valeur, cle))| Some((comparable((*valeur)?), cle, position)))
        .collect();
    ordre.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    let mut rangs = vec![None; candidats.len()];
    for (rang, (_, _, position)) in ordre.into_iter().enumerate() {
        rangs[position] = i32::try_from(rang + 1).ok();
    }
    rangs
}

/// Moyenne, minimum et maximum des pourcentages de la classe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Statistiques {
    pub average: Decimal,
    pub minimum: Decimal,
    pub maximum: Decimal,
}

pub fn statistiques(pourcentages: &[Decimal]) -> Option<Statistiques> {
    let somme: Decimal = pourcentages.iter().sum();
    Some(Statistiques {
        average: canonique(somme / Decimal::from(pourcentages.len().max(1))),
        minimum: *pourcentages.iter().min()?,
        maximum: *pourcentages.iter().max()?,
    })
}

/// Conditions facultatives d'une règle de décision, saisies par l'école.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conditions {
    /// Sous ce pourcentage, un cours est compté en échec.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_subject_percentage: Option<Decimal>,
    /// Nombre de cours en échec toléré.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_failed_subjects: Option<u32>,
    /// À partir de ce pourcentage, la décision est « sous condition ».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional_min_percentage: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Libelles {
    pub passed: String,
    pub failed: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditional: Option<String>,
}

/// Règle de décision de l'école, copiée telle quelle dans le bulletin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleDecision {
    pub id: Uuid,
    pub name: String,
    pub pass_percentage: Decimal,
    pub conditions: Conditions,
    pub labels: Libelles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    Passed,
    Conditional,
    Failed,
}

impl RegleDecision {
    /// Cours sous le seuil par cours de la règle ; zéro si elle n'en fixe pas.
    pub fn echecs(&self, cours: &[Decimal]) -> usize {
        self.conditions.min_subject_percentage.map_or(0, |seuil| {
            cours
                .iter()
                .filter(|cours| comparable(**cours) < seuil)
                .count()
        })
    }

    /// Une condition que l'école n'a pas saisie ne s'applique pas : sans nombre
    /// maximal, les échecs sont comptés mais n'empêchent pas la réussite.
    pub fn decider(&self, general: Decimal, cours: &[Decimal]) -> Issue {
        let general = comparable(general);
        let toleres = self
            .conditions
            .max_failed_subjects
            .is_none_or(|maximum| self.echecs(cours) <= maximum as usize);
        if general >= self.pass_percentage && toleres {
            return Issue::Passed;
        }
        let sous_condition = self
            .conditions
            .conditional_min_percentage
            .is_some_and(|seuil| general >= seuil);
        if sous_condition && self.labels.conditional.is_some() {
            Issue::Conditional
        } else {
            Issue::Failed
        }
    }

    pub fn libelle(&self, issue: Issue) -> &str {
        match issue {
            Issue::Passed => &self.labels.passed,
            Issue::Conditional => self
                .labels
                .conditional
                .as_deref()
                .unwrap_or(&self.labels.failed),
            Issue::Failed => &self.labels.failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(texte: &str) -> Decimal {
        texte.parse().expect("décimal")
    }

    fn cle(nom: &str, prenom: &str, post_nom: Option<&str>) -> CleAlphabetique {
        CleAlphabetique::nouvelle(nom, prenom, post_nom, "")
    }

    /// Exemple chiffré du domain-model § 10.7.
    #[test]
    fn le_total_suit_l_exemple_du_modele() {
        let total = totaliser([
            (dec("32"), dec("40")),
            (dec("12"), dec("20")),
            (dec("22.5"), dec("30")),
        ])
        .expect("des notes");
        assert_eq!((total.points, total.max), (dec("66.5"), dec("90")));
        assert_eq!(afficher(total.percentage, 1), "73,9");
        assert_eq!(totaliser([]), None);
    }

    #[test]
    fn l_arrondi_n_est_applique_qu_une_fois() {
        // 73,85 exact monte ; 73,8499999999 reste sous le demi.
        assert_eq!(afficher(dec("73.85"), 1), "73,9");
        assert_eq!(afficher(dec("73.8499999999"), 1), "73,8");
        // Un tiers de points répété trois fois vaut bien l'entier.
        assert_eq!(afficher(dec("49.9999999999999999"), 1), "50,0");
        assert_eq!(afficher(dec("8"), 1), "8,0");
        assert_eq!(
            (afficher_court(dec("40.00")), afficher_court(dec("1.50"))),
            ("40".into(), "1,5".into())
        );
    }

    #[test]
    fn les_ex_aequo_suivent_nom_prenom_post_nom() {
        let candidats = [
            (Some(dec("60")), cle("Mbuyi", "Aline", Some("Zola"))),
            (Some(dec("70")), cle("Zola", "Yves", None)),
            (Some(dec("60.00000000001")), cle("Élongo", "Marc", None)),
            (Some(dec("60")), cle("mbuyi", "Aline", Some("Banza"))),
            (None, cle("Absent", "Total", None)),
        ];
        assert_eq!(
            classer(&candidats),
            [Some(4), Some(1), Some(2), Some(3), None]
        );
    }

    #[test]
    fn les_deux_regles_annuelles_different_si_les_maxima_different() {
        let semestres = [
            totaliser([(dec("30"), dec("40"))]),
            totaliser([(dec("40"), dec("80"))]),
        ];
        let ponderee = synthese_annuelle(RegleAnnuelle::AnnualWeightedPercentage, &semestres);
        let moyenne = synthese_annuelle(RegleAnnuelle::AverageSemesterPercentages, &semestres);
        assert_eq!(afficher(ponderee.expect("total").percentage, 1), "58,3");
        assert_eq!(moyenne.expect("total").percentage, dec("62.5"));
        let arrivee_tardive = [None, semestres[1].clone()];
        assert_eq!(
            synthese_annuelle(RegleAnnuelle::AverageSemesterPercentages, &arrivee_tardive)
                .expect("total")
                .percentage,
            dec("50")
        );
        assert_eq!(
            synthese_annuelle(RegleAnnuelle::AnnualWeightedPercentage, &[None, None]),
            None
        );
    }

    fn regle(conditions: Conditions, conditional: Option<&str>) -> RegleDecision {
        RegleDecision {
            id: Uuid::nil(),
            name: "Règle".into(),
            pass_percentage: dec("55"),
            conditions,
            labels: Libelles {
                passed: "Réussi".into(),
                failed: "Non réussi".into(),
                conditional: conditional.map(Into::into),
            },
        }
    }

    #[test]
    fn la_decision_ne_depend_que_de_la_regle_configuree() {
        let simple = regle(Conditions::default(), None);
        assert_eq!(simple.decider(dec("55"), &[dec("10")]), Issue::Passed);
        assert_eq!(simple.decider(dec("54.9999"), &[]), Issue::Failed);

        // Un seuil par cours sans nombre maximal d'échecs n'interdit rien.
        let sans_maximum = regle(
            Conditions {
                min_subject_percentage: Some(dec("50")),
                ..Conditions::default()
            },
            None,
        );
        assert_eq!(sans_maximum.decider(dec("60"), &[dec("10")]), Issue::Passed);
        assert_eq!(sans_maximum.echecs(&[dec("10"), dec("50")]), 1);

        let stricte = regle(
            Conditions {
                min_subject_percentage: Some(dec("50")),
                max_failed_subjects: Some(1),
                conditional_min_percentage: Some(dec("50")),
            },
            Some("Réussi sous condition"),
        );
        assert_eq!(
            stricte.decider(dec("60"), &[dec("49"), dec("70")]),
            Issue::Passed
        );
        let deux_echecs = stricte.decider(dec("60"), &[dec("49"), dec("30")]);
        assert_eq!(deux_echecs, Issue::Conditional);
        assert_eq!(stricte.libelle(deux_echecs), "Réussi sous condition");
        assert_eq!(stricte.decider(dec("49.9"), &[dec("49")]), Issue::Failed);
    }
}
