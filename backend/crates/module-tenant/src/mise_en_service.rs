//! `GET /school/setup` : avancement réel de la mise en service, lu dans les
//! tables à chaque appel. Les étapes qui dépendent d'une année portent sur
//! l'année active ou, à défaut, sur la prochaine année planifiée.
//!
//! Une période de saisie ne s'ouvre pas avant que l'école ait de quoi noter :
//! [`exiger_prete`] dit ce qui manque.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Serialize;
use serde_json::json;
use socle::{Acteur, AppState, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::ecole;

#[derive(Debug, Serialize)]
struct Etape {
    code: &'static str,
    label: &'static str,
    done: bool,
    /// Éléments déjà enregistrés pour cette étape.
    count: i64,
    /// Écran où l'étape se règle.
    href: &'static str,
    /// Ce qu'il reste à faire, ou ce qui est déjà en place.
    detail: Option<String>,
    /// Étapes à terminer avant celle-ci.
    requires: &'static [&'static str],
    /// Module d'abonnement dont l'étape dépend : sans lui, elle n'existe pas.
    #[serde(skip)]
    module: Option<&'static str>,
}

#[derive(Debug, sqlx::FromRow)]
struct Releve {
    annee_id: Option<Uuid>,
    annee_nom: Option<String>,
    annee_active: bool,
    annees: i64,
    periodes: i64,
    periodes_commencees: i64,
    prochaine_periode: Option<String>,
    grades: i64,
    matieres: i64,
    classes: i64,
    classes_sans_cours: i64,
    baremes: i64,
    grades_sans_bareme: i64,
    enseignants: i64,
    employes: i64,
    cours_sans_enseignant: i64,
    eleves: i64,
    eleves_sans_tuteur: i64,
    emplois_du_temps: i64,
    frais: i64,
    membres: i64,
    invitations: i64,
}

fn accord(nombre: i64, singulier: &str, pluriel: &str) -> String {
    if nombre == 1 {
        singulier.to_string()
    } else {
        format!("{nombre} {pluriel}")
    }
}

fn etapes(ecole: &ecole::Ecole, releve: &Releve) -> Vec<Etape> {
    let manquantes = ecole.manquantes();
    let annee = releve.annee_nom.as_deref();
    vec![
        Etape {
            code: "identity",
            label: "Identité de l'établissement",
            done: ecole.id.is_some() && manquantes.is_empty(),
            count: if ecole.id.is_some() {
                4 - manquantes.len() as i64
            } else {
                0
            },
            href: "/configuration/etablissement",
            detail: if ecole.id.is_none() {
                Some("Ces informations figurent sur les bulletins, factures et reçus.".into())
            } else if manquantes.is_empty() {
                None
            } else {
                Some(format!("Il manque : {}.", manquantes.join(", ")))
            },
            requires: &[],
            module: None,
        },
        Etape {
            code: "year",
            label: "Année scolaire",
            done: releve.annee_active,
            count: releve.annees,
            href: "/configuration/annees",
            detail: annee.map(|nom| {
                if releve.annee_active {
                    format!("L'année {nom} est active.")
                } else {
                    format!("L'année {nom} est planifiée : il reste à l'activer.")
                }
            }),
            requires: &[],
            module: None,
        },
        Etape {
            code: "periods",
            label: "Périodes d'évaluation",
            done: releve.periodes > 0,
            count: releve.periodes,
            href: "/configuration/annees",
            detail: None,
            requires: &["year"],
            module: None,
        },
        Etape {
            code: "structure",
            label: "Cycles et années d'études",
            done: releve.grades > 0,
            count: releve.grades,
            href: "/configuration/structure",
            detail: None,
            requires: &[],
            module: None,
        },
        Etape {
            code: "subjects",
            label: "Matières",
            done: releve.matieres > 0,
            count: releve.matieres,
            href: "/configuration/matieres",
            detail: None,
            requires: &[],
            module: None,
        },
        Etape {
            code: "classes",
            label: "Classes et cours",
            done: releve.classes > 0 && releve.classes_sans_cours == 0,
            count: releve.classes,
            href: "/scolarite/classes",
            detail: (releve.classes_sans_cours > 0).then(|| {
                accord(
                    releve.classes_sans_cours,
                    "Une classe n'a encore aucun cours.",
                    "classes n'ont encore aucun cours.",
                )
            }),
            requires: &["year", "structure", "subjects"],
            module: None,
        },
        Etape {
            code: "grading",
            label: "Barèmes de notation",
            done: releve.baremes > 0 && releve.grades_sans_bareme == 0,
            count: releve.baremes,
            href: "/configuration/notation",
            detail: (releve.baremes > 0 && releve.grades_sans_bareme > 0).then(|| {
                accord(
                    releve.grades_sans_bareme,
                    "Une année d'études ouverte n'a pas de barème.",
                    "années d'études ouvertes n'ont pas de barème.",
                )
            }),
            requires: &["year", "structure"],
            module: Some("assessment"),
        },
        Etape {
            code: "staff",
            label: "Personnel et enseignants",
            done: releve.enseignants > 0,
            count: releve.employes,
            href: "/personnel",
            detail: (releve.enseignants > 0 && releve.cours_sans_enseignant > 0).then(|| {
                accord(
                    releve.cours_sans_enseignant,
                    "Un cours n'a pas encore d'enseignant.",
                    "cours n'ont pas encore d'enseignant.",
                )
            }),
            requires: &[],
            module: None,
        },
        Etape {
            code: "students",
            label: "Élèves et parents",
            done: releve.eleves > 0 && releve.eleves_sans_tuteur < releve.eleves,
            count: releve.eleves,
            href: "/eleves",
            detail: (releve.eleves_sans_tuteur > 0).then(|| {
                accord(
                    releve.eleves_sans_tuteur,
                    "Un élève n'a pas encore de parent enregistré.",
                    "élèves n'ont pas encore de parent enregistré.",
                )
            }),
            requires: &["classes"],
            module: None,
        },
        Etape {
            code: "fees",
            label: "Frais scolaires",
            done: releve.frais > 0,
            count: releve.frais,
            href: "/configuration/finances",
            detail: None,
            requires: &["year"],
            module: Some("finance"),
        },
        Etape {
            code: "timetable",
            label: "Emploi du temps",
            done: releve.emplois_du_temps > 0,
            count: releve.emplois_du_temps,
            href: "/scolarite/emploi-du-temps",
            detail: (releve.emplois_du_temps > 0 && releve.emplois_du_temps < releve.classes).then(
                || {
                    accord(
                        releve.classes - releve.emplois_du_temps,
                        "Une classe n'a pas encore le sien.",
                        "classes n'ont pas encore le leur.",
                    )
                },
            ),
            requires: &["classes", "staff"],
            module: Some("timetable"),
        },
        Etape {
            code: "users",
            label: "Utilisateurs",
            done: releve.membres + releve.invitations > 1,
            count: releve.membres,
            href: "/administration/utilisateurs",
            detail: (releve.invitations > 0).then(|| {
                accord(
                    releve.invitations,
                    "Une invitation attend une réponse.",
                    "invitations attendent une réponse.",
                )
            }),
            requires: &[],
            module: None,
        },
        Etape {
            code: "first_period",
            label: "Première période ouverte",
            done: releve.periodes_commencees > 0,
            count: releve.periodes_commencees,
            href: "/configuration/annees",
            detail: releve
                .prochaine_periode
                .as_ref()
                .filter(|_| releve.periodes_commencees == 0)
                .map(|nom| format!("« {nom} » attend d'être ouverte à la saisie des notes.")),
            requires: &["year", "periods", "classes", "grading", "students"],
            module: Some("assessment"),
        },
    ]
}

/// Modules de l'abonnement ; tous, tant que l'école n'en a pas.
async fn modules(op: &mut Operation<'_>) -> Result<Vec<String>, ErreurApi> {
    let modules: sqlx::types::Json<Vec<String>> =
        sqlx::query_scalar("SELECT coalesce(saas_modules_etablissement() -> 'modules', '[]')")
            .fetch_one(&mut **op)
            .await?;
    Ok(modules.0)
}

/// Ce qu'il faut pour noter : une classe avec ses cours, un barème pour elle, des
/// élèves. Le reste (enseignants, parents, frais) peut suivre.
pub async fn exiger_prete(
    op: &mut Operation<'_>,
    annee: Uuid,
    periode: &str,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (cours, bareme, eleves): (bool, bool, bool) = sqlx::query_as(
        "WITH prets AS (
             SELECT c.id, c.grade_id, c.section_id FROM classes c
             WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND c.status <> 'archived'
               AND EXISTS (SELECT 1 FROM class_subjects s
                            WHERE s.tenant_id = c.tenant_id AND s.class_id = c.id AND s.active)
         )
         SELECT EXISTS (SELECT 1 FROM prets),
                EXISTS (SELECT 1 FROM prets c JOIN assessment_schemes b
                          ON b.tenant_id = $1 AND b.academic_year_id = $2 AND b.active
                         AND b.grade_id = c.grade_id
                         AND (b.section_id IS NULL OR b.section_id = c.section_id)),
                EXISTS (SELECT 1 FROM enrollments e
                         WHERE e.tenant_id = $1 AND e.academic_year_id = $2
                           AND e.status = 'active')",
    )
    .bind(tenant_id)
    .bind(annee)
    .fetch_one(&mut **op)
    .await?;
    let notation = modules(op).await?.iter().any(|code| code == "assessment");
    let manques: Vec<_> = [
        (
            cours,
            "classes",
            "Une classe et ses cours",
            "/scolarite/classes",
        ),
        (
            bareme || !notation,
            "grading",
            "Un barème de notation pour une classe",
            "/configuration/notation",
        ),
        (
            eleves,
            "students",
            "Des élèves inscrits",
            "/eleves/inscriptions",
        ),
    ]
    .into_iter()
    .filter(|(present, ..)| !present)
    .collect();
    if manques.is_empty() {
        return Ok(());
    }
    let noms: Vec<String> = manques
        .iter()
        .map(|(_, _, nom, _)| nom.to_lowercase())
        .collect();
    Err(ErreurApi::conflit(
        "PERIOD_NOT_READY",
        format!(
            "« {periode} » ne peut pas encore s'ouvrir. Il manque : {}.",
            noms.join(", ")
        ),
    )
    .avec_donnees(json!({
        "missing": manques
            .iter()
            .map(|(_, code, label, href)| json!({ "code": code, "label": label, "href": href }))
            .collect::<Vec<_>>(),
    })))
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "tenant.settings.read").await?;
    let ecole = ecole::charger(&mut op).await?;
    let releve: Releve = sqlx::query_as(
        "WITH annee AS (
             SELECT id, name, status FROM academic_years
             WHERE tenant_id = $1 AND status IN ('planned', 'active')
             ORDER BY (status = 'active') DESC, start_date
             LIMIT 1
         ), ouvertes AS (
             SELECT c.id, c.grade_id, c.section_id
             FROM classes c JOIN annee a ON a.id = c.academic_year_id
             WHERE c.tenant_id = $1 AND c.status <> 'archived'
         )
         SELECT (SELECT id FROM annee) AS annee_id,
                (SELECT name FROM annee) AS annee_nom,
                EXISTS (SELECT 1 FROM annee WHERE status = 'active') AS annee_active,
                (SELECT count(*) FROM academic_years WHERE tenant_id = $1) AS annees,
                (SELECT count(*) FROM academic_periods p JOIN annee a ON a.id = p.academic_year_id
                  WHERE p.tenant_id = $1
                    AND NOT EXISTS (SELECT 1 FROM academic_periods f
                                     WHERE f.tenant_id = p.tenant_id
                                       AND f.parent_period_id = p.id)) AS periodes,
                (SELECT count(*) FROM academic_periods p JOIN annee a ON a.id = p.academic_year_id
                  WHERE p.tenant_id = $1 AND p.status <> 'planned'
                    AND NOT EXISTS (SELECT 1 FROM academic_periods f
                                     WHERE f.tenant_id = p.tenant_id
                                       AND f.parent_period_id = p.id)) AS periodes_commencees,
                (SELECT p.name FROM academic_periods p JOIN annee a ON a.id = p.academic_year_id
                  WHERE p.tenant_id = $1 AND p.status = 'planned'
                    AND NOT EXISTS (SELECT 1 FROM academic_periods f
                                     WHERE f.tenant_id = p.tenant_id
                                       AND f.parent_period_id = p.id)
                  ORDER BY p.start_date LIMIT 1) AS prochaine_periode,
                (SELECT count(*) FROM grades WHERE tenant_id = $1 AND active) AS grades,
                (SELECT count(*) FROM subjects WHERE tenant_id = $1 AND active) AS matieres,
                (SELECT count(*) FROM ouvertes) AS classes,
                (SELECT count(*) FROM ouvertes o
                  WHERE NOT EXISTS (SELECT 1 FROM class_subjects s
                                     WHERE s.tenant_id = $1 AND s.class_id = o.id
                                       AND s.active)) AS classes_sans_cours,
                (SELECT count(*) FROM assessment_schemes b JOIN annee a ON a.id = b.academic_year_id
                  WHERE b.tenant_id = $1 AND b.active) AS baremes,
                (SELECT count(DISTINCT o.grade_id) FROM ouvertes o
                  WHERE NOT EXISTS (
                      SELECT 1 FROM assessment_schemes b JOIN annee a ON a.id = b.academic_year_id
                       WHERE b.tenant_id = $1 AND b.active AND b.grade_id = o.grade_id
                         AND b.subject_id IS NULL
                         AND (b.section_id IS NULL OR b.section_id = o.section_id)
                  )) AS grades_sans_bareme,
                (SELECT count(*) FROM teachers t
                  LEFT JOIN employees e ON e.tenant_id = t.tenant_id AND e.id = t.employee_id
                  WHERE t.tenant_id = $1 AND t.status = 'active'
                    AND coalesce(e.status IN ('active', 'on_leave'), true)) AS enseignants,
                (SELECT count(*) FROM employees
                  WHERE tenant_id = $1 AND status IN ('active', 'on_leave')) AS employes,
                (SELECT count(*) FROM ouvertes o
                   JOIN class_subjects s ON s.tenant_id = $1 AND s.class_id = o.id AND s.active
                  WHERE NOT EXISTS (SELECT 1 FROM teaching_assignments t
                                     WHERE t.tenant_id = $1 AND t.class_subject_id = s.id
                                       AND t.status = 'active')) AS cours_sans_enseignant,
                (SELECT count(*) FROM enrollments i JOIN annee a ON a.id = i.academic_year_id
                  WHERE i.tenant_id = $1 AND i.status = 'active') AS eleves,
                (SELECT count(*) FROM enrollments i JOIN annee a ON a.id = i.academic_year_id
                  WHERE i.tenant_id = $1 AND i.status = 'active'
                    AND NOT EXISTS (SELECT 1 FROM guardian_students g
                                     WHERE g.tenant_id = $1 AND g.student_id = i.student_id
                                       AND g.status = 'active'))
                    AS eleves_sans_tuteur,
                (SELECT count(DISTINCT t.class_id) FROM timetables t
                   JOIN ouvertes o ON o.id = t.class_id
                  WHERE t.tenant_id = $1 AND t.status = 'published') AS emplois_du_temps,
                (SELECT count(*) FROM fees f JOIN annee a ON a.id = f.academic_year_id
                  WHERE f.tenant_id = $1 AND f.active) AS frais,
                (SELECT count(*) FROM tenant_memberships
                  WHERE tenant_id = $1 AND status = 'active') AS membres,
                (SELECT count(*) FROM tenant_invitations
                  WHERE tenant_id = $1 AND status = 'pending' AND expires_at > now()) AS invitations",
    )
    .bind(acteur.tenant_id())
    .fetch_one(&mut *op)
    .await?;
    let modules = modules(&mut op).await?;
    op.valider().await?;
    let mut steps = etapes(&ecole, &releve);
    steps.retain(|etape| {
        etape
            .module
            .is_none_or(|requis| modules.iter().any(|ouvert| ouvert == requis))
    });
    let completed = steps.iter().all(|etape| etape.done);
    let year = releve.annee_id.map(|id| {
        json!({
            "id": id,
            "name": releve.annee_nom,
            "status": if releve.annee_active { "active" } else { "planned" },
        })
    });
    Ok(Json(json!({ "steps": steps, "completed": completed, "year": year })).into_response())
}
