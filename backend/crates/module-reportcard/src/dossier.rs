//! Lecture de tout ce qu'il faut pour les bulletins d'une classe, en un nombre
//! constant de requêtes quel que soit l'effectif.

use std::collections::HashMap;

use chrono::NaiveDate;
use kernel::texte::{nom_affiche, normaliser};
use rust_decimal::Decimal;
use serde::Deserialize;
use socle::{ErreurApi, Operation};
use sqlx::types::Json;
use uuid::Uuid;

use crate::acces::classe_introuvable;
use crate::calcul::{CleAlphabetique, Conditions, Libelles, RegleDecision, canonique};
use crate::instantane::{Assiduite, Genre};
use crate::modele::Modele;

#[derive(Debug, sqlx::FromRow)]
pub struct Etablissement {
    pub nom_tenant: String,
    pub jour: NaiveDate,
    pub name: Option<String>,
    pub school_code: Option<String>,
    pub approval_number: Option<String>,
    pub education_province: Option<String>,
    pub district: Option<String>,
    pub commune: Option<String>,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub motto: Option<String>,
    pub logo_image_id: Option<Uuid>,
    pub signature_image_id: Option<Uuid>,
    pub signatory_name: Option<String>,
    pub signatory_title: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct Classe {
    pub id: Uuid,
    pub display_name: String,
    pub academic_year_id: Uuid,
    pub year_name: String,
    pub grade_id: Uuid,
    pub grade_name: String,
    pub section_id: Option<Uuid>,
    pub section_name: Option<String>,
    pub cycle_name: String,
    pub level_code: String,
    pub campus_name: Option<String>,
    titulaire_nom: Option<String>,
    titulaire_post_nom: Option<String>,
    titulaire_prenom: Option<String>,
}

impl Classe {
    pub fn titulaire(&self) -> Option<String> {
        let nom = self.titulaire_nom.as_deref()?;
        let prenom = self.titulaire_prenom.as_deref().unwrap_or_default();
        Some(nom_affiche(nom, self.titulaire_post_nom.as_deref(), prenom))
    }

    pub fn niveau(&self) -> &'static str {
        match self.level_code.as_str() {
            "maternelle" => "Enseignement maternel",
            "primaire" => "Enseignement primaire",
            _ => "Enseignement secondaire",
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Periode {
    pub id: Uuid,
    pub parent_period_id: Option<Uuid>,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
}

impl Periode {
    /// Notes figées : la publication exige que plus rien ne puisse changer.
    pub fn close(&self) -> bool {
        matches!(self.status.as_str(), "closed" | "locked")
    }
}

#[derive(Debug, sqlx::FromRow)]
pub struct Cours {
    pub id: Uuid,
    pub name: String,
    pub is_optional: bool,
    pub coefficient: Decimal,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Eleve {
    pub enrollment_id: Uuid,
    pub student_id: Uuid,
    pub matricule: String,
    pub permit_number: Option<String>,
    pub last_name: String,
    pub middle_name: Option<String>,
    pub first_name: String,
    pub gender: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub birth_place: Option<String>,
}

impl Eleve {
    pub fn nom(&self) -> String {
        nom_affiche(
            &self.last_name,
            self.middle_name.as_deref(),
            &self.first_name,
        )
    }

    pub fn cle(&self) -> CleAlphabetique {
        CleAlphabetique::nouvelle(
            &self.last_name,
            &self.first_name,
            self.middle_name.as_deref(),
            &self.matricule,
        )
    }
}

/// Élément de `subject_results.category_totals`, écrit par le module
/// Évaluations.
#[derive(Debug, Clone, Deserialize)]
pub struct TotalCategorie {
    pub category_id: Uuid,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub period_id: Option<Uuid>,
    #[serde(default)]
    pub score: Option<Decimal>,
    pub max_score: Decimal,
    #[serde(default)]
    pub counted: bool,
    #[serde(default)]
    pub missing: u32,
}

#[derive(Debug, sqlx::FromRow)]
pub struct Resultat {
    pub enrollment_id: Uuid,
    pub class_subject_id: Uuid,
    pub period_id: Uuid,
    pub category_totals: Json<Vec<TotalCategorie>>,
    pub total: Decimal,
    pub max_total: Decimal,
    pub percentage: Decimal,
    pub coefficient: Decimal,
    pub weighted_points: Decimal,
    pub weighted_max: Decimal,
    pub rank: Option<i32>,
    pub missing_marks: i32,
}

/// Dernière version du bulletin d'un élève pour ce type et cette période.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Existant {
    pub id: Uuid,
    pub enrollment_id: Uuid,
    pub number: String,
    pub revision: i32,
    pub status: String,
    pub conduct: Option<String>,
    pub application: Option<String>,
    pub snapshot: serde_json::Value,
    pub version: i64,
}

impl Existant {
    pub fn en_preparation(&self) -> bool {
        matches!(self.status.as_str(), "draft" | "generated" | "reviewed")
    }
}

/// Palier d'appréciation : `[min, max[`, 100 compris.
#[derive(Debug, sqlx::FromRow)]
pub struct Palier {
    pub min_percentage: Decimal,
    pub max_percentage: Decimal,
    pub label: String,
}

#[derive(Debug, sqlx::FromRow)]
struct LigneDecision {
    id: Uuid,
    name: String,
    pass_percentage: Decimal,
    conditions: Json<Conditions>,
    decision_labels: Json<Libelles>,
}

#[derive(Debug, sqlx::FromRow)]
struct LigneAssiduite {
    enrollment_id: Uuid,
    absent: i64,
    justified: i64,
    late: i64,
    calls: i64,
    absent_lessons: i64,
    justified_lessons: i64,
}

#[derive(Debug)]
pub struct Dossier {
    pub genre: Genre,
    pub etablissement: Etablissement,
    pub classe: Classe,
    /// Période du bulletin ; `None` pour l'année.
    pub periode: Option<Periode>,
    /// Périodes dont le bulletin montre les résultats : la sienne, ou chaque
    /// semestre de l'année.
    pub blocs: Vec<Periode>,
    /// Toutes les périodes de l'année.
    periodes: Vec<Periode>,
    /// Périodes élémentaires de l'année, dans l'ordre : TJ1, TJ2, TJ3…
    pub elementaires: Vec<Uuid>,
    pub cours: Vec<Cours>,
    pub eleves: Vec<Eleve>,
    /// Résultats par (inscription, période, cours).
    pub resultats: HashMap<(Uuid, Uuid, Uuid), Resultat>,
    pub assiduite: HashMap<Uuid, Assiduite>,
    pub paliers: Vec<Palier>,
    pub decision: Option<RegleDecision>,
    pub modele: Modele,
    pub existants: HashMap<Uuid, Existant>,
}

impl Dossier {
    /// `periode` absente : bulletin annuel. `inscriptions` ajoute des élèves qui
    /// ne sont plus inscrits, pour corriger un bulletin déjà publié.
    pub async fn charger(
        op: &mut Operation<'_>,
        classe: Uuid,
        periode: Option<Uuid>,
        inscriptions: &[Uuid],
    ) -> Result<Self, ErreurApi> {
        let tenant = op.acteur.tenant_id();
        let classe: Classe = sqlx::query_as(
            "SELECT c.id, c.display_name, c.academic_year_id, y.name AS year_name, c.grade_id,
                    g.name AS grade_name, c.section_id, s.name AS section_name,
                    cy.name AS cycle_name, l.level_code, ca.name AS campus_name,
                    p.last_name AS titulaire_nom, p.middle_name AS titulaire_post_nom,
                    p.first_name AS titulaire_prenom
             FROM classes c
             JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
             JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
             JOIN cycles cy ON cy.tenant_id = g.tenant_id AND cy.id = g.cycle_id
             JOIN tenant_education_levels l
               ON l.tenant_id = cy.tenant_id AND l.id = cy.education_level_id
             LEFT JOIN sections s ON s.tenant_id = c.tenant_id AND s.id = c.section_id
             LEFT JOIN campuses ca ON ca.tenant_id = c.tenant_id AND ca.id = c.campus_id
             LEFT JOIN homeroom_assignments h
               ON h.tenant_id = c.tenant_id AND h.class_id = c.id AND h.status = 'active'
             LEFT JOIN teachers t ON t.tenant_id = h.tenant_id AND t.id = h.teacher_id
             LEFT JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
             WHERE c.tenant_id = $1 AND c.id = $2",
        )
        .bind(tenant)
        .bind(classe)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(classe_introuvable)?;

        let periodes: Vec<Periode> = sqlx::query_as(
            "SELECT id, parent_period_id, name, start_date, end_date, status
             FROM academic_periods WHERE tenant_id = $1 AND academic_year_id = $2
             ORDER BY start_date, parent_period_id NULLS FIRST, sequence",
        )
        .bind(tenant)
        .bind(classe.academic_year_id)
        .fetch_all(&mut **op)
        .await?;
        let (genre, periode, blocs) = etendue(&periodes, periode)?;
        let elementaires = periodes
            .iter()
            .filter(|p| {
                !periodes
                    .iter()
                    .any(|autre| autre.parent_period_id == Some(p.id))
            })
            .map(|p| p.id)
            .collect();

        let etablissement: Etablissement = sqlx::query_as(
            "SELECT t.name AS nom_tenant, (now() AT TIME ZONE t.timezone)::date AS jour,
                    s.name, s.school_code, s.approval_number, s.education_province, s.district,
                    s.commune, s.address, s.phone, s.email, s.motto, s.logo_image_id,
                    s.signature_image_id, s.signatory_name, s.signatory_title
             FROM tenant_courant() t LEFT JOIN schools s ON s.tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut **op)
        .await?;

        let mut cours: Vec<Cours> = sqlx::query_as(
            "SELECT cs.id, m.name, cs.is_optional,
                    coalesce(cs.coefficient_override, o.coefficient) AS coefficient
             FROM class_subjects cs
             JOIN subject_offerings o ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             WHERE cs.tenant_id = $1 AND cs.class_id = $2 AND cs.active",
        )
        .bind(tenant)
        .bind(classe.id)
        .fetch_all(&mut **op)
        .await?;
        // Cours obligatoires puis optionnels, par ordre alphabétique français.
        cours.sort_by_cached_key(|cours| (cours.is_optional, normaliser(&cours.name), cours.id));

        let eleves: Vec<Eleve> = sqlx::query_as(
            "SELECT e.id AS enrollment_id, s.id AS student_id, s.matricule, s.permit_number,
                    p.last_name, p.middle_name, p.first_name, p.gender, p.birth_date, p.birth_place
             FROM enrollments e
             JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
             JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
             WHERE e.tenant_id = $1
               AND ((e.class_id = $2 AND e.status IN ('active', 'completed')) OR e.id = ANY($3))
             ORDER BY p.search_name, e.id",
        )
        .bind(tenant)
        .bind(classe.id)
        .bind(inscriptions)
        .fetch_all(&mut **op)
        .await?;
        let inscriptions: Vec<Uuid> = eleves.iter().map(|eleve| eleve.enrollment_id).collect();
        let ids_blocs: Vec<Uuid> = blocs.iter().map(|bloc| bloc.id).collect();

        let resultats: Vec<Resultat> = sqlx::query_as(
            "SELECT enrollment_id, class_subject_id, period_id, category_totals, total, max_total,
                    percentage, coefficient, weighted_points, weighted_max, rank, missing_marks
             FROM subject_results
             WHERE tenant_id = $1 AND period_id = ANY($2) AND enrollment_id = ANY($3)",
        )
        .bind(tenant)
        .bind(&ids_blocs)
        .bind(&inscriptions)
        .fetch_all(&mut **op)
        .await?;

        let (debut, fin) = (
            blocs.iter().map(|bloc| bloc.start_date).min(),
            blocs.iter().map(|bloc| bloc.end_date).max(),
        );
        // Une feuille encore ouverte ne compte pas, et une journée ne se compte
        // qu'une fois, comme dans l'historique d'assiduité.
        let assiduite: Vec<LigneAssiduite> = sqlx::query_as(
            "SELECT r.enrollment_id,
                    count(*) FILTER (WHERE r.status = 'absent') AS absent,
                    count(*) FILTER (WHERE r.status = 'absent_justified') AS justified,
                    count(*) FILTER (WHERE r.status = 'late') AS late,
                    count(*) AS calls,
                    count(*) FILTER (WHERE r.status = 'absent' AND a.session_type = 'course')
                        AS absent_lessons,
                    count(*) FILTER (WHERE r.status = 'absent_justified'
                                       AND a.session_type = 'course') AS justified_lessons
             FROM attendance_records r
             JOIN appels_comptes($1) a ON a.tenant_id = r.tenant_id AND a.id = r.session_id
             WHERE r.tenant_id = $1 AND r.enrollment_id = ANY($2)
               AND a.session_date BETWEEN $3 AND $4
             GROUP BY r.enrollment_id",
        )
        .bind(tenant)
        .bind(&inscriptions)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut **op)
        .await?;

        let paliers: Vec<Palier> = sqlx::query_as(
            "SELECT min_percentage, max_percentage, label FROM appreciation_scales
             WHERE tenant_id = $1 ORDER BY min_percentage",
        )
        .bind(tenant)
        .fetch_all(&mut **op)
        .await?;

        // La règle la plus précise l'emporte : grade et section, grade, section,
        // puis règle générale de l'année.
        let decision: Option<LigneDecision> = sqlx::query_as(
            "SELECT id, name, pass_percentage, conditions, decision_labels FROM decision_rules
             WHERE tenant_id = $1 AND academic_year_id = $2 AND active
               AND (grade_id IS NULL OR grade_id = $3)
               AND (section_id IS NULL OR section_id = $4)
             ORDER BY (grade_id IS NOT NULL) DESC, (section_id IS NOT NULL) DESC LIMIT 1",
        )
        .bind(tenant)
        .bind(classe.academic_year_id)
        .bind(classe.grade_id)
        .bind(classe.section_id)
        .fetch_optional(&mut **op)
        .await?;

        let modele = Modele::charger(op).await?;
        let existants: Vec<Existant> = sqlx::query_as(
            "SELECT DISTINCT ON (enrollment_id) id, enrollment_id, number, revision, status,
                    conduct, application, snapshot, version
             FROM report_cards
             WHERE tenant_id = $1 AND enrollment_id = ANY($2) AND report_card_type = $3
               AND period_id IS NOT DISTINCT FROM $4
             ORDER BY enrollment_id, revision DESC",
        )
        .bind(tenant)
        .bind(&inscriptions)
        .bind(genre.code())
        .bind(periode.as_ref().map(|periode| periode.id))
        .fetch_all(&mut **op)
        .await?;

        Ok(Self {
            genre,
            etablissement,
            classe,
            periode,
            blocs,
            periodes,
            elementaires,
            cours,
            eleves,
            resultats: resultats
                .into_iter()
                .map(|r| ((r.enrollment_id, r.period_id, r.class_subject_id), r))
                .collect(),
            assiduite: assiduite
                .into_iter()
                .map(|ligne| {
                    let bilan = Assiduite {
                        absent: ligne.absent,
                        justified: ligne.justified,
                        late: ligne.late,
                        calls: ligne.calls,
                        absent_lessons: ligne.absent_lessons,
                        justified_lessons: ligne.justified_lessons,
                    };
                    (ligne.enrollment_id, bilan)
                })
                .collect(),
            paliers,
            decision: decision.map(|ligne| RegleDecision {
                id: ligne.id,
                name: ligne.name,
                pass_percentage: canonique(ligne.pass_percentage),
                conditions: ligne.conditions.0,
                labels: ligne.decision_labels.0,
            }),
            modele,
            existants: existants
                .into_iter()
                .map(|e| (e.enrollment_id, e))
                .collect(),
        })
    }

    pub fn resultat(&self, inscription: Uuid, periode: Uuid, cours: Uuid) -> Option<&Resultat> {
        self.resultats.get(&(inscription, periode, cours))
    }

    pub fn appreciation(&self, pourcentage: Decimal) -> Option<String> {
        self.paliers
            .iter()
            .rfind(|palier| {
                pourcentage >= palier.min_percentage
                    && (pourcentage < palier.max_percentage
                        || palier.max_percentage == Decimal::ONE_HUNDRED)
            })
            .map(|palier| palier.label.clone())
    }

    /// Périodes couvertes encore ouvertes à la saisie, y compris celles qui
    /// composent un semestre.
    pub fn periodes_ouvertes(&self) -> Vec<&Periode> {
        let couverte = |id: Uuid| self.blocs.iter().any(|bloc| bloc.id == id);
        self.periodes
            .iter()
            .filter(|p| couverte(p.id) || p.parent_period_id.is_some_and(couverte))
            .filter(|periode| !periode.close())
            .collect()
    }
}

/// Type de bulletin et périodes dont il montre les résultats.
fn etendue(
    periodes: &[Periode],
    demandee: Option<Uuid>,
) -> Result<(Genre, Option<Periode>, Vec<Periode>), ErreurApi> {
    match demandee {
        None => {
            let semestres: Vec<Periode> = periodes
                .iter()
                .filter(|periode| periode.parent_period_id.is_none())
                .cloned()
                .collect();
            Ok((Genre::Annual, None, semestres))
        }
        Some(id) => {
            let periode = periodes
                .iter()
                .find(|periode| periode.id == id)
                .cloned()
                .ok_or_else(|| ErreurApi::introuvable("Période introuvable pour cette classe."))?;
            let genre = if periode.parent_period_id.is_some() {
                Genre::Periodic
            } else {
                Genre::Semester
            };
            Ok((genre, Some(periode.clone()), vec![periode]))
        }
    }
}
