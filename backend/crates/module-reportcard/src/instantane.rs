//! Instantané (`snapshot`) d'un bulletin : tout ce qu'il affiche, figé.
//!
//! C'est la source de vérité du bulletin publié (DM-INV-025) : l'aperçu web et
//! le PDF n'utilisent rien d'autre. Les nombres y sont des chaînes décimales
//! non arrondies ; l'arrondi à une décimale est fait à l'affichage.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::calcul::{Issue, RegleAnnuelle, RegleDecision, Statistiques, Total};

/// Version de la structure ci-dessous, à augmenter si un champ change de sens.
pub const SCHEMA: u32 = 1;
/// Formule du total général, écrite dans chaque bulletin.
pub const FORMULE: &str = "Σ(total × coefficient) ÷ Σ(maximum × coefficient) × 100";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Genre {
    /// Période interne à un semestre.
    Periodic,
    Semester,
    Annual,
}

impl Genre {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Periodic => "periodic",
            Self::Semester => "semester",
            Self::Annual => "annual",
        }
    }

    pub fn lire(code: &str) -> Option<Self> {
        [Self::Periodic, Self::Semester, Self::Annual]
            .into_iter()
            .find(|genre| genre.code() == code)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instantane {
    pub schema: u32,
    pub format_code: String,
    pub template_version: i32,
    /// Empreinte du modèle et de ses réglages (§ 14.1). Absente d'un bulletin composé
    /// avant elle : il garde la sienne, et se réimprime tel qu'il a été remis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_checksum: Option<String>,
    /// Sens du papier, seulement s'il n'est pas en portrait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<Orientation>,
    /// Une place est réservée à la photo de l'élève. L'image, elle, n'est pas gardée ici :
    /// c'est celle d'un enfant, et l'école peut la retirer pour de bon.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub student_photo: bool,
    pub conformity_status: String,
    #[serde(rename = "type")]
    pub genre: Genre,
    pub number: String,
    pub revision: i32,
    pub amendment: Option<Avenant>,
    pub ministry: String,
    pub school: Ecole,
    pub year: Reference,
    pub period: Option<Periode>,
    pub class: Classe,
    pub class_size: i32,
    pub student: Eleve,
    /// Un tableau par période : un seul, ou un par semestre pour l'année.
    pub blocks: Vec<Bloc>,
    pub result: Resultat,
    pub annual: Option<Annuel>,
    pub rules: Regles,
    pub decision: Option<Decision>,
    pub statistics: Option<Statistiques>,
    pub attendance: Assiduite,
    pub conduct: Option<String>,
    pub application: Option<String>,
    pub signatures: Vec<Signature>,
    pub footer_note: Option<String>,
    /// Date d'édition dans le fuseau de l'établissement.
    pub issued_on: NaiveDate,
    pub generated_at: DateTime<Utc>,
    pub generated_by: String,
    pub publication: Option<Publication>,
    /// Mène à la page publique de vérification ; tiré au sort à la publication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_code: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Landscape,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Avenant {
    pub supersedes_id: Uuid,
    pub supersedes_number: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ecole {
    pub name: String,
    pub code: Option<String>,
    pub approval_number: Option<String>,
    pub education_province: Option<String>,
    pub district: Option<String>,
    pub commune: Option<String>,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub motto: Option<String>,
    /// Logo du jour de l'émission. Absent, il ne s'écrit pas : l'empreinte d'un
    /// bulletin émis sans logo reste la même.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_image_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Periode {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classe {
    pub id: Uuid,
    pub display_name: String,
    pub level: String,
    pub cycle: String,
    pub grade: String,
    pub section: Option<String>,
    pub campus: Option<String>,
    pub homeroom_teacher: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eleve {
    pub id: Uuid,
    pub enrollment_id: Uuid,
    pub matricule: String,
    pub permit_number: Option<String>,
    pub display_name: String,
    pub gender: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub birth_place: Option<String>,
}

/// Colonne de notes : un travail journalier par période, l'examen, le
/// repêchage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colonne {
    pub kind: String,
    pub label: String,
    pub category_id: Uuid,
    pub category: String,
    pub period_id: Option<Uuid>,
}

/// Note d'une colonne. `score` absent : aucune note, affichée « — ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Case {
    pub score: Option<Decimal>,
    pub max: Decimal,
    /// `false` si la colonne n'entre pas dans le total (sans note, ou examen
    /// remplacé par le repêchage).
    pub counted: bool,
    pub missing: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ligne {
    pub class_subject_id: Uuid,
    pub name: String,
    pub is_optional: bool,
    pub coefficient: Decimal,
    /// Une case par colonne du bloc ; `None` si le cours n'a pas cette colonne.
    pub cells: Vec<Option<Case>>,
    /// `None` : aucune note exploitable, le cours ne compte pas.
    pub result: Option<ResultatCours>,
    pub missing_marks: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatCours {
    pub total: Decimal,
    pub max: Decimal,
    pub percentage: Decimal,
    pub weighted_points: Decimal,
    pub weighted_max: Decimal,
    pub rank: Option<i32>,
    pub appreciation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bloc {
    pub period: Reference,
    pub columns: Vec<Colonne>,
    pub subjects: Vec<Ligne>,
    pub total: Option<Total>,
}

/// Résultat général du bulletin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resultat {
    pub points: Decimal,
    pub max: Decimal,
    pub percentage: Decimal,
    pub rank: Option<i32>,
    /// Élèves classés : ceux qui ont au moins un résultat.
    pub ranked_count: i32,
    pub appreciation: Option<String>,
    pub subject_count: i32,
    pub missing_marks: u32,
    /// Cours actifs sans aucune note.
    pub ungraded_subjects: u32,
}

impl Resultat {
    pub fn incomplet(&self) -> bool {
        self.missing_marks > 0 || self.ungraded_subjects > 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annuel {
    pub rule: RegleAnnuelle,
    pub semesters: Vec<Semestre>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Semestre {
    pub period_id: Uuid,
    pub name: String,
    pub percentage: Option<Decimal>,
}

/// Règles de calcul écrites dans le bulletin (DM-INV-038).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Regles {
    pub formula: String,
    pub ranking_basis: String,
    pub tie_break: String,
    pub rounding_decimals: u32,
    pub show_rank: bool,
}

impl Regles {
    pub fn reference(show_rank: bool) -> Self {
        Self {
            formula: FORMULE.to_owned(),
            ranking_basis: "weighted_percentage".to_owned(),
            tie_break: "alphabetical".to_owned(),
            rounding_decimals: 1,
            show_rank,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub rule: RegleDecision,
    pub outcome: Issue,
    pub label: String,
    pub failed_subjects: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assiduite {
    pub absent: i64,
    pub justified: i64,
    pub late: i64,
    /// Appels validés sur la période ; zéro : présences non suivies.
    pub calls: i64,
    /// Part des absences qui sont des cours manqués, non des journées. Nulle, elle ne
    /// s'écrit pas : l'empreinte d'un bulletin déjà émis reste la même.
    #[serde(default, skip_serializing_if = "est_nul")]
    pub absent_lessons: i64,
    #[serde(default, skip_serializing_if = "est_nul")]
    pub justified_lessons: i64,
}

fn est_nul(nombre: &i64) -> bool {
    *nombre == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    pub title: String,
    pub name: Option<String>,
    /// Signature enregistrée par l'école, absente si l'on signe à la main.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_id: Option<Uuid>,
    /// La case porte une date ; celle du sceau, non.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publication {
    pub published_at: DateTime<Utc>,
    pub published_by: String,
}

impl Instantane {
    pub fn valeur(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Cours obligatoires sans aucune note, sur toute l'étendue du bulletin.
    pub fn cours_sans_note(&self) -> Vec<&str> {
        let Some(premier) = self.blocks.first() else {
            return Vec::new();
        };
        premier
            .subjects
            .iter()
            .enumerate()
            .filter(|(rang, ligne)| {
                !ligne.is_optional
                    && self.blocks.iter().all(|bloc| {
                        bloc.subjects
                            .get(*rang)
                            .is_none_or(|ligne| ligne.result.is_none())
                    })
            })
            .map(|(_, ligne)| ligne.name.as_str())
            .collect()
    }

    /// Même bulletin, hors numéro, dates et appréciations saisies à la main :
    /// sert à savoir si les résultats ont changé depuis la génération. Un bulletin
    /// composé avant que le modèle ait une empreinte n'est pas dépassé pour autant :
    /// ce que la mise en page a gagné depuis ne compte pas.
    pub fn memes_resultats(&self, autre: &Self) -> bool {
        let ancien = self.template_checksum.is_none() || autre.template_checksum.is_none();
        let epurer = |bulletin: &Self| Self {
            template_checksum: bulletin.template_checksum.clone().filter(|_| !ancien),
            orientation: bulletin.orientation.filter(|_| !ancien),
            student_photo: bulletin.student_photo && !ancien,
            signatures: bulletin
                .signatures
                .iter()
                .map(|signature| Signature {
                    dated: signature.dated && !ancien,
                    ..signature.clone()
                })
                .collect(),
            verification_code: None,
            number: String::new(),
            revision: 0,
            amendment: None,
            conduct: None,
            application: None,
            issued_on: NaiveDate::MIN,
            generated_at: DateTime::<Utc>::MIN_UTC,
            generated_by: String::new(),
            publication: None,
            ..bulletin.clone()
        };
        epurer(self) == epurer(autre)
    }
}

/// Empreinte SHA-256 d'un instantané, calculée sur sa forme canonique (clés
/// triées, sans espace) : elle ne dépend ni de l'ordre d'écriture, ni du
/// stockage `jsonb` qui réordonne les clés.
pub fn empreinte(valeur: &Value) -> String {
    let mut texte = String::new();
    canoniser(valeur, &mut texte);
    hex::encode(Sha256::digest(texte.as_bytes()))
}

fn canoniser(valeur: &Value, sortie: &mut String) {
    match valeur {
        Value::Object(objet) => {
            let mut cles: Vec<&String> = objet.keys().collect();
            cles.sort_unstable();
            sortie.push('{');
            for (rang, cle) in cles.into_iter().enumerate() {
                if rang > 0 {
                    sortie.push(',');
                }
                sortie.push_str(&Value::String(cle.clone()).to_string());
                sortie.push(':');
                canoniser(&objet[cle], sortie);
            }
            sortie.push('}');
        }
        Value::Array(liste) => {
            sortie.push('[');
            for (rang, element) in liste.iter().enumerate() {
                if rang > 0 {
                    sortie.push(',');
                }
                canoniser(element, sortie);
            }
            sortie.push(']');
        }
        autre => sortie.push_str(&autre.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn l_empreinte_ignore_l_ordre_des_cles_et_voit_tout_changement() {
        let a: Value = serde_json::from_str(r#"{"b":[1,{"y":null,"x":"é"}],"a":true}"#).expect("a");
        let b: Value = serde_json::from_str(r#"{"a":true,"b":[1,{"x":"é","y":null}]}"#).expect("b");
        assert_eq!(empreinte(&a), empreinte(&b));
        assert_eq!(empreinte(&a).len(), 64);
        assert_ne!(
            empreinte(&a),
            empreinte(&json!({"a": true, "b": [1, {"x": "e", "y": null}]}))
        );
        // L'ordre d'une liste, lui, a un sens.
        assert_ne!(empreinte(&json!([1, 2])), empreinte(&json!([2, 1])));
        // SHA-256 de « {} », valeur de référence.
        assert_eq!(
            empreinte(&json!({})),
            "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
        );
    }
}
