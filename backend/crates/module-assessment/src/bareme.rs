//! Barème applicable à un cours : le plus précis l'emporte.
//!
//! Ordre de priorité, du plus précis au plus général : matière et section,
//! matière, section, grade. Une valeur propre à une branche prime ainsi sur la
//! règle de la section (domain-model § 10.8).

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use socle::{ErreurApi, Operation};
use sqlx::types::Json;
use uuid::Uuid;

use crate::calcul::{Bareme, CategorieBareme, Nature, RegleAbsence, RegleRepechage};

#[derive(Debug, Clone)]
pub struct CategorieConfiguree {
    pub id: Uuid,
    pub code: String,
    pub nom: String,
    pub nature: Nature,
    pub maximum: Decimal,
    /// Périodes ou semestres dont le maximum diffère.
    pub par_periode: Vec<(Uuid, Decimal)>,
}

#[derive(Debug, Clone)]
pub struct BaremeConfigure {
    pub id: Uuid,
    pub section: Option<Uuid>,
    pub matiere: Option<Uuid>,
    /// Pourcentage de réussite d'un cours.
    pub seuil: Decimal,
    pub absence: RegleAbsence,
    pub repechage: Option<RegleRepechage>,
    /// Pourcentage du cours à partir duquel le repêchage n'est plus ouvert.
    pub repechage_sous: Option<Decimal>,
    /// Dans l'ordre du bulletin.
    pub categories: Vec<CategorieConfiguree>,
}

impl BaremeConfigure {
    pub fn regles(&self) -> Bareme {
        Bareme {
            categories: self
                .categories
                .iter()
                .map(|categorie| CategorieBareme {
                    id: categorie.id,
                    nature: categorie.nature,
                    maximum: categorie.maximum,
                    par_periode: categorie.par_periode.clone(),
                })
                .collect(),
            absence: self.absence,
            repechage: self.repechage,
            repechage_sous: self.repechage_sous,
        }
    }

    pub fn categorie(&self, id: Uuid) -> Option<&CategorieConfiguree> {
        self.categories.iter().find(|categorie| categorie.id == id)
    }
}

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    section_id: Option<Uuid>,
    subject_id: Option<Uuid>,
    pass_threshold: Decimal,
    absence_rule: String,
    remedial_enabled: bool,
    remedial_rule: String,
    remedial_max_percentage: Option<Decimal>,
    category_id: Option<Uuid>,
    code: Option<String>,
    name: Option<String>,
    kind: Option<String>,
    max_score: Option<Decimal>,
    par_periode: Option<Json<BTreeMap<Uuid, Decimal>>>,
}

/// Barèmes actifs d'une classe (année, grade, section), en une requête.
pub async fn charger(
    op: &mut Operation<'_>,
    annee: Uuid,
    grade: Uuid,
    section: Option<Uuid>,
) -> Result<Vec<BaremeConfigure>, ErreurApi> {
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT s.id, s.section_id, s.subject_id, s.pass_threshold, s.absence_rule,
                s.remedial_enabled, s.remedial_rule, s.remedial_max_percentage,
                k.id AS category_id, k.code, k.name, k.kind, w.max_score,
                (SELECT jsonb_object_agg(x.period_id, x.max_score::text)
                 FROM category_period_maxima x
                 WHERE x.tenant_id = w.tenant_id AND x.category_id = w.category_id
                   AND x.assessment_scheme_id = w.assessment_scheme_id) AS par_periode
         FROM assessment_schemes s
         LEFT JOIN category_weights w
           ON w.tenant_id = s.tenant_id AND w.assessment_scheme_id = s.id
         LEFT JOIN evaluation_categories k ON k.tenant_id = w.tenant_id AND k.id = w.category_id
         WHERE s.tenant_id = $1 AND s.academic_year_id = $2 AND s.grade_id = $3 AND s.active
           AND (s.section_id IS NULL OR s.section_id = $4)
         ORDER BY s.id, w.sequence, k.sequence, k.code",
    )
    .bind(op.acteur.tenant_id())
    .bind(annee)
    .bind(grade)
    .bind(section)
    .fetch_all(&mut **op)
    .await?;
    let mut baremes: Vec<BaremeConfigure> = Vec::new();
    for ligne in lignes {
        if baremes.last().is_none_or(|bareme| bareme.id != ligne.id) {
            // Les valeurs admises sont garanties par des contraintes en base.
            let (Some(absence), Some(repechage)) = (
                RegleAbsence::lire(&ligne.absence_rule),
                RegleRepechage::lire(&ligne.remedial_rule),
            ) else {
                return Err(ErreurApi::interne(&"règle de barème inconnue"));
            };
            baremes.push(BaremeConfigure {
                id: ligne.id,
                section: ligne.section_id,
                matiere: ligne.subject_id,
                seuil: ligne.pass_threshold,
                absence,
                repechage: ligne.remedial_enabled.then_some(repechage),
                repechage_sous: ligne.remedial_max_percentage,
                categories: Vec::new(),
            });
        }
        let categorie = match (
            ligne.category_id,
            ligne.code,
            ligne.name,
            ligne.kind.as_deref().and_then(Nature::lire),
            ligne.max_score,
        ) {
            (Some(id), Some(code), Some(nom), Some(nature), Some(maximum)) => CategorieConfiguree {
                id,
                code,
                nom,
                nature,
                maximum,
                par_periode: ligne
                    .par_periode
                    .map(|Json(maxima)| maxima.into_iter().collect())
                    .unwrap_or_default(),
            },
            _ => continue,
        };
        if let Some(bareme) = baremes.last_mut() {
            bareme.categories.push(categorie);
        }
    }
    Ok(baremes)
}

/// Barème qui s'applique à une matière, parmi ceux de la classe.
pub fn choisir(baremes: &[BaremeConfigure], matiere: Uuid) -> Option<&BaremeConfigure> {
    baremes
        .iter()
        .filter(|bareme| bareme.matiere.is_none_or(|propre| propre == matiere))
        .max_by_key(|bareme| (bareme.matiere.is_some(), bareme.section.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bareme(id: u128, section: bool, matiere: Option<u128>) -> BaremeConfigure {
        BaremeConfigure {
            id: Uuid::from_u128(id),
            section: section.then(|| Uuid::from_u128(50)),
            matiere: matiere.map(Uuid::from_u128),
            seuil: Decimal::from(50),
            absence: RegleAbsence::Exclure,
            repechage: None,
            repechage_sous: None,
            categories: Vec::new(),
        }
    }

    #[test]
    fn le_bareme_le_plus_precis_l_emporte() {
        let baremes = [
            bareme(1, false, None),
            bareme(2, true, None),
            bareme(3, false, Some(7)),
            bareme(4, true, Some(7)),
        ];
        let choix = |baremes: &[BaremeConfigure], matiere: u128| {
            choisir(baremes, Uuid::from_u128(matiere)).map(|bareme| bareme.id.as_u128())
        };
        assert_eq!(choix(&baremes, 7), Some(4), "matière et section");
        assert_eq!(choix(&baremes[..3], 7), Some(3), "matière avant section");
        assert_eq!(choix(&baremes, 8), Some(2), "section");
        assert_eq!(choix(&baremes[..1], 8), Some(1), "grade");
        assert_eq!(choix(&baremes[2..3], 8), None, "autre matière");
    }
}
