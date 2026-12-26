//! Données d'une classe et enregistrement de ses résultats (US-11-05).
//!
//! Seules les notes publiées comptent, sauf pour le carnet d'un cours, qui montre où en
//! est l'enseignant ([`Comptees`]). Une classe entière se charge, se calcule
//! et s'enregistre en un nombre constant de requêtes, quel que soit son effectif.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::acces::EvaluationCiblee;
use crate::bareme::{self, BaremeConfigure};
use crate::calcul::{
    self, Classe, CleAlphabetique, CoursClasse, EleveClasse, Epreuve, Etendue, EvaluationClasse,
    LigneResultat, Note, NoteClasse, ResultatCours, canonique,
};
use crate::erreurs::Echec;

#[derive(sqlx::FromRow)]
pub struct InfoClasse {
    pub id: Uuid,
    pub display_name: String,
    pub academic_year_id: Uuid,
    pub grade_id: Uuid,
    pub section_id: Option<Uuid>,
    pub year_status: String,
}

#[derive(sqlx::FromRow)]
pub struct InfoPeriode {
    pub id: Uuid,
    pub name: String,
    pub status: String,
    pub period_type: String,
    pub parent_period_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
pub struct InfoCours {
    pub id: Uuid,
    pub subject_id: Uuid,
    pub subject_name: String,
    pub coefficient: Decimal,
    pub is_optional: bool,
    pub teacher_id: Option<Uuid>,
    pub teacher_last_name: Option<String>,
    pub teacher_middle_name: Option<String>,
    pub teacher_first_name: Option<String>,
}

#[derive(sqlx::FromRow)]
pub struct InfoEleve {
    pub enrollment_id: Uuid,
    pub student_id: Uuid,
    pub matricule: String,
    pub last_name: String,
    pub middle_name: Option<String>,
    pub first_name: String,
    pub entree: NaiveDate,
}

#[derive(sqlx::FromRow)]
pub struct InfoEvaluation {
    pub id: Uuid,
    pub class_subject_id: Uuid,
    pub period_id: Uuid,
    pub category_id: Uuid,
    pub max_score: Decimal,
    pub weight: Decimal,
    pub evaluation_date: NaiveDate,
    pub publiee: bool,
    /// Son jour est arrivé : avant, aucune note n'y est attendue.
    passee: bool,
}

#[derive(sqlx::FromRow)]
pub struct InfoNote {
    pub enrollment_id: Uuid,
    pub evaluation_id: Uuid,
    pub cours: Uuid,
    pub period_id: Uuid,
    pub category_id: Uuid,
    pub max_score: Decimal,
    pub weight: Decimal,
    pub score: Option<Decimal>,
    pub is_absent: bool,
}

/// Une classe, un semestre et ses périodes : de quoi calculer sans relire.
pub struct Dossier {
    pub classe: InfoClasse,
    /// Semestre (ou période sans parent) puis ses périodes, dans l'ordre.
    pub periodes: Vec<InfoPeriode>,
    pub cours: Vec<InfoCours>,
    pub eleves: Vec<InfoEleve>,
    pub evaluations: Vec<InfoEvaluation>,
    pub baremes: Vec<BaremeConfigure>,
    pub calcul: Classe,
}

/// Notes prises en compte par un calcul.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comptees {
    /// Ce qui entre au bulletin.
    Publiees,
    /// Aussi les évaluations encore en saisie : une moyenne provisoire, jamais
    /// enregistrée.
    Toutes,
}

pub fn classe_introuvable() -> Echec {
    Echec::introuvable("Classe introuvable.")
}

impl Dossier {
    /// `cours` limite le chargement à un cours ; `None` : toute la classe.
    pub async fn charger(
        op: &mut Operation<'_>,
        classe: Uuid,
        periode: Uuid,
        cours: Option<Uuid>,
        comptees: Comptees,
    ) -> Result<Self, Echec> {
        let toutes = comptees == Comptees::Toutes;
        let tenant = op.acteur.tenant_id();
        let classe: InfoClasse = sqlx::query_as(
            "SELECT c.id, c.display_name, c.academic_year_id, c.grade_id, c.section_id,
                    y.status AS year_status
             FROM classes c
             JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
             WHERE c.tenant_id = $1 AND c.id = $2",
        )
        .bind(tenant)
        .bind(classe)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(classe_introuvable)?;
        let periodes: Vec<InfoPeriode> = sqlx::query_as(
            "SELECT p.id, p.name, p.status, p.period_type, p.parent_period_id
             FROM academic_periods p
             JOIN academic_periods demandee
               ON demandee.tenant_id = p.tenant_id AND demandee.id = $2
              AND coalesce(demandee.parent_period_id, demandee.id) IN (p.id, p.parent_period_id)
             WHERE p.tenant_id = $1 AND p.academic_year_id = $3
             ORDER BY p.parent_period_id IS NOT NULL, p.start_date, p.sequence",
        )
        .bind(tenant)
        .bind(periode)
        .bind(classe.academic_year_id)
        .fetch_all(&mut **op)
        .await?;
        if periodes.is_empty() {
            return Err(Echec::introuvable("Période introuvable."));
        }
        let cours: Vec<InfoCours> = sqlx::query_as(
            "SELECT cs.id, m.id AS subject_id, m.name AS subject_name,
                    coalesce(cs.coefficient_override, o.coefficient) AS coefficient,
                    cs.is_optional, t.id AS teacher_id, pe.last_name AS teacher_last_name,
                    pe.middle_name AS teacher_middle_name, pe.first_name AS teacher_first_name
             FROM class_subjects cs
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             LEFT JOIN teaching_assignments ta ON ta.tenant_id = cs.tenant_id
                  AND ta.class_subject_id = cs.id AND ta.status = 'active'
             LEFT JOIN teachers t ON t.tenant_id = ta.tenant_id AND t.id = ta.teacher_id
             LEFT JOIN persons pe ON pe.tenant_id = t.tenant_id AND pe.id = t.person_id
             WHERE cs.tenant_id = $1 AND cs.class_id = $2 AND cs.active
               AND ($3::uuid IS NULL OR cs.id = $3)
             ORDER BY cs.is_optional, m.name, cs.id",
        )
        .bind(tenant)
        .bind(classe.id)
        .bind(cours)
        .fetch_all(&mut **op)
        .await?;
        let baremes = bareme::charger(
            op,
            classe.academic_year_id,
            classe.grade_id,
            classe.section_id,
        )
        .await?;
        let eleves: Vec<InfoEleve> = sqlx::query_as(
            "SELECT i.id AS enrollment_id, s.id AS student_id, s.matricule, p.last_name,
                    p.middle_name, p.first_name,
                    coalesce((SELECT max(h.start_date) FROM enrollment_class_history h
                              WHERE h.tenant_id = i.tenant_id AND h.enrollment_id = i.id
                                AND h.class_id = i.class_id), i.enrollment_date) AS entree
             FROM enrollments i
             JOIN students s ON s.tenant_id = i.tenant_id AND s.id = i.student_id
             JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
             WHERE i.tenant_id = $1 AND i.class_id = $2 AND i.status IN ('active', 'completed')
             ORDER BY p.search_name, s.matricule",
        )
        .bind(tenant)
        .bind(classe.id)
        .fetch_all(&mut **op)
        .await?;
        let ids_cours: Vec<Uuid> = cours.iter().map(|cours| cours.id).collect();
        let ids_periodes: Vec<Uuid> = periodes.iter().map(|periode| periode.id).collect();
        let ids_eleves: Vec<Uuid> = eleves.iter().map(|eleve| eleve.enrollment_id).collect();
        let evaluations: Vec<InfoEvaluation> = sqlx::query_as(
            "SELECT e.id, e.class_subject_id, e.period_id, e.category_id, e.max_score, e.weight,
                    e.evaluation_date, e.status = 'published' AS publiee,
                    e.evaluation_date <= (now() AT TIME ZONE t.timezone)::date AS passee
             FROM evaluations e CROSS JOIN tenant_courant() t
             WHERE e.tenant_id = $1 AND e.class_subject_id = ANY($2) AND e.period_id = ANY($3)
             ORDER BY e.evaluation_date, e.id",
        )
        .bind(tenant)
        .bind(&ids_cours)
        .bind(&ids_periodes)
        .fetch_all(&mut **op)
        .await?;
        // Un élève qui change de classe garde ses notes : elles suivent l'offre
        // de matière, commune aux classes du même grade et de la même section.
        let notes: Vec<InfoNote> = sqlx::query_as(
            "SELECT n.enrollment_id, n.evaluation_id, actuel.id AS cours, e.period_id,
                    e.category_id, e.max_score, e.weight, n.score, n.is_absent
             FROM marks n
             JOIN evaluations e ON e.tenant_id = n.tenant_id AND e.id = n.evaluation_id
                  AND (e.status = 'published' OR $5) AND e.period_id = ANY($4)
             JOIN class_subjects origine
               ON origine.tenant_id = e.tenant_id AND origine.id = e.class_subject_id
             JOIN class_subjects actuel ON actuel.tenant_id = origine.tenant_id
                  AND actuel.subject_offering_id = origine.subject_offering_id
                  AND actuel.id = ANY($3)
             WHERE n.tenant_id = $1 AND n.enrollment_id = ANY($2)
             ORDER BY n.enrollment_id, e.evaluation_date, e.id",
        )
        .bind(tenant)
        .bind(&ids_eleves)
        .bind(&ids_cours)
        .bind(&ids_periodes)
        .bind(toutes)
        .fetch_all(&mut **op)
        .await?;

        let calcul = Classe {
            cours: cours
                .iter()
                .map(|cours| CoursClasse {
                    id: cours.id,
                    coefficient: cours.coefficient,
                    bareme: bareme::choisir(&baremes, cours.subject_id)
                        .map(BaremeConfigure::regles),
                })
                .collect(),
            eleves: eleves
                .iter()
                .map(|eleve| EleveClasse {
                    inscription: eleve.enrollment_id,
                    cle: CleAlphabetique::nouvelle(
                        &eleve.last_name,
                        &eleve.first_name,
                        eleve.middle_name.as_deref(),
                        &eleve.matricule,
                    ),
                    entree: eleve.entree,
                })
                .collect(),
            evaluations: evaluations
                .iter()
                .filter(|evaluation| evaluation.publiee || (toutes && evaluation.passee))
                .map(|evaluation| EvaluationClasse {
                    id: evaluation.id,
                    cours: evaluation.class_subject_id,
                    periode: evaluation.period_id,
                    categorie: evaluation.category_id,
                    maximum: evaluation.max_score,
                    poids: evaluation.weight,
                    date: evaluation.evaluation_date,
                })
                .collect(),
            notes: notes
                .into_iter()
                .map(|note| NoteClasse {
                    inscription: note.enrollment_id,
                    evaluation: note.evaluation_id,
                    cours: note.cours,
                    epreuve: Epreuve {
                        periode: note.period_id,
                        categorie: note.category_id,
                        maximum: note.max_score,
                        poids: note.weight,
                        note: Note::depuis(note.score, note.is_absent),
                    },
                })
                .collect(),
        };
        Ok(Self {
            classe,
            periodes,
            cours,
            eleves,
            evaluations,
            baremes,
            calcul,
        })
    }

    pub fn periode(&self, id: Uuid) -> Option<&InfoPeriode> {
        self.periodes.iter().find(|periode| periode.id == id)
    }

    /// Une période sans parent agrège ses périodes internes.
    pub fn etendue(&self, periode: Uuid) -> Etendue {
        match self.periode(periode) {
            Some(info) if info.parent_period_id.is_some() => {
                Etendue::periode(periode, info.parent_period_id)
            }
            _ => Etendue::semestre(
                periode,
                self.periodes
                    .iter()
                    .filter(|p| p.parent_period_id == Some(periode))
                    .map(|p| p.id)
                    .collect(),
            ),
        }
    }

    pub fn calculer(&self, periode: Uuid) -> Vec<LigneResultat> {
        calcul::calculer_classe(&self.calcul, &self.etendue(periode))
    }

    pub fn bareme(&self, cours: &InfoCours) -> Option<&BaremeConfigure> {
        bareme::choisir(&self.baremes, cours.subject_id)
    }

    /// Détail par catégorie, tel qu'il est enregistré et lu par les bulletins.
    fn categories(&self, cours: &InfoCours, resultat: &ResultatCours) -> Value {
        let bareme = self.bareme(cours);
        resultat
            .categories
            .iter()
            .map(|total| {
                let categorie = bareme.and_then(|bareme| bareme.categorie(total.categorie));
                json!({
                    "category_id": total.categorie,
                    "code": categorie.map(|c| c.code.as_str()),
                    "name": categorie.map(|c| c.nom.as_str()),
                    "kind": total.nature.code(),
                    "period_id": total.periode,
                    "score": total.points.map(canonique),
                    "max_score": total.maximum,
                    "counted": total.retenue,
                    "evaluation_count": total.epreuves,
                    "missing": total.manquantes,
                    "absences": total.absences,
                })
            })
            .collect()
    }

    /// Remplace les résultats enregistrés de ces périodes.
    async fn enregistrer(
        &self,
        op: &mut Operation<'_>,
        calculs: &[(Uuid, Vec<LigneResultat>)],
    ) -> Result<usize, ErreurApi> {
        let tenant = op.acteur.tenant_id();
        let periodes: Vec<Uuid> = calculs.iter().map(|(periode, _)| *periode).collect();
        let cours: HashMap<Uuid, &InfoCours> =
            self.cours.iter().map(|cours| (cours.id, cours)).collect();
        sqlx::query(
            "DELETE FROM subject_results
             WHERE tenant_id = $1 AND period_id = ANY($2) AND class_subject_id = ANY($3)",
        )
        .bind(tenant)
        .bind(&periodes)
        .bind(cours.keys().copied().collect::<Vec<_>>())
        .execute(&mut **op)
        .await?;

        let mut lignes = Colonnes::default();
        for (periode, resultats) in calculs {
            for ligne in resultats {
                let (Some(total), Some(cours)) = (&ligne.resultat.total, cours.get(&ligne.cours))
                else {
                    continue;
                };
                lignes.inscriptions.push(ligne.inscription);
                lignes.cours.push(ligne.cours);
                lignes.periodes.push(*periode);
                lignes
                    .categories
                    .push(self.categories(cours, &ligne.resultat).to_string());
                lignes.totaux.push(total.total);
                lignes.maxima.push(total.maximum);
                lignes.pourcentages.push(total.pourcentage);
                lignes.coefficients.push(ligne.coefficient);
                lignes.points.push(total.total * ligne.coefficient);
                lignes
                    .maxima_ponderes
                    .push(total.maximum * ligne.coefficient);
                lignes.rangs.push(ligne.rang);
                lignes
                    .manquantes
                    .push(i32::try_from(ligne.resultat.manquantes).unwrap_or(i32::MAX));
            }
        }
        sqlx::query(
            "INSERT INTO subject_results
                 (id, tenant_id, enrollment_id, class_subject_id, period_id, category_totals, total,
                  max_total, percentage, coefficient, weighted_points, weighted_max, rank,
                  missing_marks)
             SELECT gen_random_uuid(), $1, x.*
             FROM (SELECT u.inscription, u.cours, u.periode, u.categories::jsonb, u.total,
                          u.maximum, u.pourcentage, u.coefficient, u.points, u.maximum_pondere,
                          u.rang, u.manquantes
                   FROM unnest($2::uuid[], $3::uuid[], $4::uuid[], $5::text[], $6::numeric[],
                               $7::numeric[], $8::numeric[], $9::numeric[], $10::numeric[],
                               $11::numeric[], $12::int[], $13::int[])
                        AS u(inscription, cours, periode, categories, total, maximum, pourcentage,
                             coefficient, points, maximum_pondere, rang, manquantes)) x",
        )
        .bind(tenant)
        .bind(&lignes.inscriptions)
        .bind(&lignes.cours)
        .bind(&lignes.periodes)
        .bind(&lignes.categories)
        .bind(&lignes.totaux)
        .bind(&lignes.maxima)
        .bind(&lignes.pourcentages)
        .bind(&lignes.coefficients)
        .bind(&lignes.points)
        .bind(&lignes.maxima_ponderes)
        .bind(&lignes.rangs)
        .bind(&lignes.manquantes)
        .execute(&mut **op)
        .await?;
        Ok(lignes.inscriptions.len())
    }

    /// Calcule et enregistre le semestre et ses périodes : la ligne du semestre
    /// reste ainsi toujours cohérente avec celles des périodes. Une période
    /// verrouillée garde ses résultats. La classe est à [`reserver`] avant le
    /// chargement du dossier.
    pub async fn recalculer(&self, op: &mut Operation<'_>) -> Result<usize, ErreurApi> {
        let calculs: Vec<(Uuid, Vec<LigneResultat>)> = self
            .periodes
            .iter()
            .filter(|periode| periode.status != "locked")
            .map(|periode| (periode.id, self.calculer(periode.id)))
            .collect();
        if calculs.is_empty() {
            return Ok(0);
        }
        self.enregistrer(op, &calculs).await
    }
}

/// Colonnes de l'insertion groupée, dans le même ordre.
#[derive(Default)]
struct Colonnes {
    inscriptions: Vec<Uuid>,
    cours: Vec<Uuid>,
    periodes: Vec<Uuid>,
    categories: Vec<String>,
    totaux: Vec<Decimal>,
    maxima: Vec<Decimal>,
    pourcentages: Vec<Decimal>,
    coefficients: Vec<Decimal>,
    points: Vec<Decimal>,
    maxima_ponderes: Vec<Decimal>,
    rangs: Vec<Option<i32>>,
    manquantes: Vec<i32>,
}

/// Réserve les résultats d'une classe jusqu'à la fin de la transaction, **avant**
/// d'en lire les notes : un calcul qui attend son tour relit ainsi celles que le
/// précédent vient de valider, au lieu de les écraser avec sa lecture ancienne.
pub async fn reserver(op: &mut Operation<'_>, classe: Uuid) -> Result<(), ErreurApi> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('resultats:' || $1::text, 0))")
        .bind(classe)
        .execute(&mut **op)
        .await?;
    Ok(())
}

/// Met à jour les résultats d'un cours après une publication ou une correction,
/// dans la classe de l'évaluation et dans la classe actuelle des élèves partis
/// avec leur note.
pub async fn actualiser_cours(
    op: &mut Operation<'_>,
    evaluation: &EvaluationCiblee,
) -> Result<(), ErreurApi> {
    let ailleurs: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT actuel.class_id, actuel.id
         FROM marks n
         JOIN enrollments i ON i.tenant_id = n.tenant_id AND i.id = n.enrollment_id
              AND i.status IN ('active', 'completed') AND i.class_id <> $4
         JOIN class_subjects origine ON origine.tenant_id = n.tenant_id AND origine.id = $3
         JOIN class_subjects actuel ON actuel.tenant_id = i.tenant_id
              AND actuel.class_id = i.class_id AND actuel.active
              AND actuel.subject_offering_id = origine.subject_offering_id
         WHERE n.tenant_id = $1 AND n.evaluation_id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(evaluation.id)
    .bind(evaluation.class_subject_id)
    .bind(evaluation.class_id)
    .fetch_all(&mut **op)
    .await?;
    let mut cours: BTreeMap<Uuid, Uuid> = ailleurs.into_iter().collect();
    cours.insert(evaluation.class_id, evaluation.class_subject_id);
    // Toujours dans le même ordre : deux mises à jour ne s'attendent pas l'une
    // l'autre.
    for classe in cours.keys() {
        reserver(op, *classe).await?;
    }
    for (classe, cours) in cours {
        let dossier = Dossier::charger(
            op,
            classe,
            evaluation.period_id,
            Some(cours),
            Comptees::Publiees,
        )
        .await?;
        dossier.recalculer(op).await?;
    }
    Ok(())
}
