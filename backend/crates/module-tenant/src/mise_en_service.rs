//! `GET /school/setup` : avancement réel de la mise en service, lu dans les
//! tables à chaque appel. Les étapes qui dépendent d'une année portent sur
//! l'année active ou, à défaut, sur la prochaine année planifiée.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use serde::Serialize;
use serde_json::json;
use socle::{Acteur, AppState, Resultat};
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
}

#[derive(Debug, sqlx::FromRow)]
struct Releve {
    annee_id: Option<Uuid>,
    annee_nom: Option<String>,
    annee_active: bool,
    annees: i64,
    periodes: i64,
    grades: i64,
    matieres: i64,
    classes: i64,
    classes_sans_cours: i64,
    baremes: i64,
    grades_sans_bareme: i64,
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
        },
        Etape {
            code: "periods",
            label: "Périodes d'évaluation",
            done: releve.periodes > 0,
            count: releve.periodes,
            href: "/configuration/annees",
            detail: None,
            requires: &["year"],
        },
        Etape {
            code: "structure",
            label: "Cycles et années d'études",
            done: releve.grades > 0,
            count: releve.grades,
            href: "/configuration/structure",
            detail: None,
            requires: &[],
        },
        Etape {
            code: "subjects",
            label: "Matières",
            done: releve.matieres > 0,
            count: releve.matieres,
            href: "/configuration/matieres",
            detail: None,
            requires: &[],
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
        },
        Etape {
            code: "fees",
            label: "Frais scolaires",
            done: releve.frais > 0,
            count: releve.frais,
            href: "/configuration/finances",
            detail: None,
            requires: &["year"],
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
        },
    ]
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
    op.valider().await?;
    let steps = etapes(&ecole, &releve);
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
