//! Niveaux, cycles, grades et sections (US-06-04, US-06-05).
//!
//! Rien ne se supprime : un élément utilisé garde son historique, un élément
//! inutile se désactive et n'est plus proposé aux nouvelles classes.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Controle, Identifiant, conflit_champ, exiger_version, facultatif, verrouiller_structure,
};
use crate::modeles::{NIVEAUX, cycles_usuels, nom_niveau};

const LECTURE: &[&str] = &["academic.class.read", "academic.structure.manage"];
const ECRITURE: &str = "academic.structure.manage";

#[derive(Debug, Serialize, sqlx::FromRow)]
struct Cycle {
    id: Uuid,
    education_level_id: Uuid,
    code: String,
    name: String,
    sequence: i32,
    active: bool,
    version: i64,
    /// Années clôturées qui s'en servent : un nouveau nom s'y lira aussi (BR-ACD-09).
    closed_years: Vec<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct Grade {
    id: Uuid,
    cycle_id: Uuid,
    code: String,
    name: String,
    sequence: i32,
    requires_section: bool,
    active: bool,
    version: i64,
    section_ids: Vec<Uuid>,
    /// Classes non archivées d'une année en préparation ou en cours.
    class_count: i64,
    closed_years: Vec<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct Section {
    id: Uuid,
    education_level_id: Uuid,
    code: String,
    name: String,
    sequence: i32,
    active: bool,
    version: i64,
    grade_ids: Vec<Uuid>,
    class_count: i64,
    closed_years: Vec<String>,
}

async fn charger_cycles(op: &mut Operation<'_>, id: Option<Uuid>) -> Result<Vec<Cycle>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT k.id, k.education_level_id, k.code, k.name, k.sequence, k.active, k.version,
                ARRAY(SELECT y.name FROM academic_years y
                       WHERE y.tenant_id = k.tenant_id AND y.status IN ('closed', 'archived')
                         AND EXISTS (SELECT 1 FROM classes c
                                       JOIN grades g
                                         ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
                                      WHERE c.tenant_id = y.tenant_id
                                        AND c.academic_year_id = y.id AND g.cycle_id = k.id)
                       ORDER BY y.start_date DESC) AS closed_years
         FROM cycles k
         WHERE k.tenant_id = $1 AND ($2::uuid IS NULL OR k.id = $2)
         ORDER BY k.sequence, k.name",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?)
}

async fn charger_grades(op: &mut Operation<'_>, id: Option<Uuid>) -> Result<Vec<Grade>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT g.id, g.cycle_id, g.code, g.name, g.sequence, g.requires_section, g.active,
                g.version,
                ARRAY(SELECT gs.section_id FROM grade_sections gs
                       JOIN sections s ON s.tenant_id = gs.tenant_id AND s.id = gs.section_id
                       WHERE gs.tenant_id = g.tenant_id AND gs.grade_id = g.id
                       ORDER BY s.sequence, s.name) AS section_ids,
                (SELECT count(*) FROM classes c
                  JOIN academic_years y
                    ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
                  WHERE c.tenant_id = g.tenant_id AND c.grade_id = g.id
                    AND c.status <> 'archived' AND y.status IN ('planned', 'active'))
                    AS class_count,
                ARRAY(SELECT y.name FROM academic_years y
                       WHERE y.tenant_id = g.tenant_id AND y.status IN ('closed', 'archived')
                         AND EXISTS (SELECT 1 FROM classes c
                                      WHERE c.tenant_id = y.tenant_id
                                        AND c.academic_year_id = y.id AND c.grade_id = g.id)
                       ORDER BY y.start_date DESC) AS closed_years
         FROM grades g
         WHERE g.tenant_id = $1 AND ($2::uuid IS NULL OR g.id = $2)
         ORDER BY g.sequence, g.name",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?)
}

async fn charger_sections(
    op: &mut Operation<'_>,
    id: Option<Uuid>,
) -> Result<Vec<Section>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT s.id, s.education_level_id, s.code, s.name, s.sequence, s.active, s.version,
                ARRAY(SELECT gs.grade_id FROM grade_sections gs
                       JOIN grades g ON g.tenant_id = gs.tenant_id AND g.id = gs.grade_id
                       WHERE gs.tenant_id = s.tenant_id AND gs.section_id = s.id
                       ORDER BY g.sequence, g.name) AS grade_ids,
                (SELECT count(*) FROM classes c
                  JOIN academic_years y
                    ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
                  WHERE c.tenant_id = s.tenant_id AND c.section_id = s.id
                    AND c.status <> 'archived' AND y.status IN ('planned', 'active'))
                    AS class_count,
                ARRAY(SELECT y.name FROM academic_years y
                       WHERE y.tenant_id = s.tenant_id AND y.status IN ('closed', 'archived')
                         AND EXISTS (SELECT 1 FROM classes c
                                      WHERE c.tenant_id = y.tenant_id
                                        AND c.academic_year_id = y.id AND c.section_id = s.id)
                       ORDER BY y.start_date DESC) AS closed_years
         FROM sections s
         WHERE s.tenant_id = $1 AND ($2::uuid IS NULL OR s.id = $2)
         ORDER BY s.sequence, s.name",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_all(&mut **op)
    .await?)
}

/// Niveaux activés par l'établissement, dans l'ordre de la scolarité.
async fn charger_niveaux(op: &mut Operation<'_>) -> Result<Vec<(Uuid, String)>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut niveaux: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, level_code FROM tenant_education_levels WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_all(&mut **op)
            .await?;
    niveaux.sort_by_key(|(_, code)| NIVEAUX.iter().position(|n| n == code));
    Ok(niveaux)
}

async fn arbre(op: &mut Operation<'_>) -> Result<Value, ErreurApi> {
    let niveaux = charger_niveaux(op).await?;
    let cycles = charger_cycles(op, None).await?;
    let grades = charger_grades(op, None).await?;
    let sections = charger_sections(op, None).await?;
    let levels: Vec<Value> = niveaux
        .iter()
        .map(|(niveau_id, code)| {
            let cycles: Vec<Value> = cycles
                .iter()
                .filter(|cycle| cycle.education_level_id == *niveau_id)
                .map(|cycle| {
                    let mut noeud = json!(cycle);
                    noeud["grades"] = json!(
                        grades
                            .iter()
                            .filter(|grade| grade.cycle_id == cycle.id)
                            .collect::<Vec<_>>()
                    );
                    noeud
                })
                .collect();
            json!({ "id": niveau_id, "code": code, "name": nom_niveau(code), "cycles": cycles })
        })
        .collect();
    Ok(json!({ "levels": levels, "sections": sections }))
}

/// `GET /academics/structure`
pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, LECTURE).await?;
    let structure = arbre(&mut op).await?;
    op.valider().await?;
    Ok(Json(structure).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieInitialisation {
    #[serde(default)]
    levels: Vec<String>,
}

/// `POST /academics/structure/initialize` : ajoute les cycles et grades usuels
/// absents. Ce que l'école a déjà créé, renommé ou déplacé n'est pas touché.
pub async fn initialiser(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieInitialisation>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let tenant_id = acteur.tenant_id();
    let actifs = charger_niveaux(&mut op).await?;

    let mut controle = Controle::default();
    if saisie.levels.is_empty() {
        controle.refuser("levels", "Choisissez au moins un niveau.");
    }
    for code in &saisie.levels {
        if !NIVEAUX.contains(&code.as_str()) {
            controle.refuser("levels", &format!("Le niveau « {code} » est inconnu."));
        } else if !actifs.iter().any(|(_, actif)| actif == code) {
            controle.refuser(
                "levels",
                &format!(
                    "Le niveau « {} » n'est pas activé dans l'établissement.",
                    nom_niveau(code)
                ),
            );
        }
    }
    controle.verifier()?;

    let (cycles, grades) = (
        charger_cycles(&mut op, None).await?,
        charger_grades(&mut op, None).await?,
    );
    let (mut nouveaux_cycles, mut nouveaux_grades) = (0, 0);
    for (niveau_id, code) in actifs
        .iter()
        .filter(|(_, code)| saisie.levels.contains(code))
    {
        // Un grade que l'école a déplacé d'un cycle à l'autre ne revient pas.
        let du_niveau: Vec<Uuid> = cycles
            .iter()
            .filter(|cycle| cycle.education_level_id == *niveau_id)
            .map(|cycle| cycle.id)
            .collect();
        let existe = |code: &str, nom: &str| {
            grades.iter().any(|grade| {
                du_niveau.contains(&grade.cycle_id)
                    && (grade.code == code || normaliser(&grade.name) == normaliser(nom))
            })
        };
        for (rang, usuel) in cycles_usuels(code).iter().enumerate() {
            let absents: Vec<(i32, &str, &str)> = (1..)
                .zip(usuel.grades)
                .filter(|(_, (code, nom))| !existe(code, nom))
                .map(|(rang, (code, nom))| (rang, *code, *nom))
                .collect();
            if absents.is_empty() {
                continue;
            }
            nouveaux_cycles += sqlx::query(
                "INSERT INTO cycles (id, tenant_id, education_level_id, code, name, sequence)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT ON CONSTRAINT cycles_code_unique DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(tenant_id)
            .bind(niveau_id)
            .bind(usuel.code)
            .bind(usuel.nom)
            .bind(i32::try_from(rang + 1).unwrap_or(1))
            .execute(&mut *op)
            .await?
            .rows_affected();
            nouveaux_grades += sqlx::query(
                "INSERT INTO grades
                     (id, tenant_id, cycle_id, code, name, sequence, requires_section)
                 SELECT u.id, $1, c.id, u.code, u.nom, u.rang, $4
                 FROM unnest($5::uuid[], $6::text[], $7::text[], $8::int[])
                      AS u (id, code, nom, rang)
                 JOIN cycles c ON c.tenant_id = $1 AND c.education_level_id = $2 AND c.code = $3",
            )
            .bind(tenant_id)
            .bind(niveau_id)
            .bind(usuel.code)
            .bind(usuel.section_exigee)
            .bind(absents.iter().map(|_| Uuid::now_v7()).collect::<Vec<_>>())
            .bind(absents.iter().map(|(_, code, _)| *code).collect::<Vec<_>>())
            .bind(absents.iter().map(|(_, _, nom)| *nom).collect::<Vec<_>>())
            .bind(absents.iter().map(|(rang, _, _)| *rang).collect::<Vec<_>>())
            .execute(&mut *op)
            .await?
            .rows_affected();
        }
    }
    let ajouts = json!({ "cycles": nouveaux_cycles, "grades": nouveaux_grades });
    if nouveaux_cycles + nouveaux_grades > 0 {
        op.auditer(
            "academic.structure_initialized",
            "tenant",
            Some(tenant_id),
            None,
            Some(&json!({ "levels": saisie.levels, "created": ajouts })),
        )
        .await?;
    }
    let mut structure = arbre(&mut op).await?;
    structure["created"] = ajouts;
    op.valider().await?;
    Ok(Json(structure).into_response())
}

fn code_pris(erreur: sqlx::Error, contrainte: &str, message: &str) -> ErreurApi {
    let concernee = erreur
        .as_database_error()
        .and_then(|bd| bd.constraint())
        .is_some_and(|nom| nom == contrainte);
    if concernee {
        conflit_champ("CODE_ALREADY_USED", "code", message)
    } else {
        erreur.into()
    }
}

// --- Cycles ---------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SaisieCycle {
    #[serde(default, deserialize_with = "facultatif")]
    education_level_id: Option<Uuid>,
    #[serde(default)]
    code: String,
    #[serde(default)]
    name: String,
    sequence: Option<i32>,
    active: Option<bool>,
    version: Option<i64>,
}

const CYCLE_CODE_PRIS: &str = "Un autre cycle de ce niveau porte déjà ce code.";

/// `POST /academics/cycles`
pub async fn creer_cycle(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieCycle>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let niveaux = charger_niveaux(&mut op).await?;
    let mut controle = Controle::default();
    let code = controle.code("code", &saisie.code);
    let nom = controle.texte("name", &saisie.name, 100, "Indiquez le nom du cycle.");
    let rang = controle.rang("sequence", saisie.sequence);
    let niveau = saisie
        .education_level_id
        .filter(|id| niveaux.iter().any(|(actif, _)| actif == id));
    if niveau.is_none() {
        controle.refuser(
            "education_level_id",
            "Choisissez un niveau activé dans l'établissement.",
        );
    }
    controle.verifier()?;

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO cycles (id, tenant_id, education_level_id, code, name, sequence, active)
         VALUES ($1, $2, $3, $4, $5,
                 coalesce($6, (SELECT coalesce(max(sequence), 0) + 1 FROM cycles
                                WHERE tenant_id = $2 AND education_level_id = $3)), $7)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(niveau)
    .bind(&code)
    .bind(&nom)
    .bind(rang)
    .bind(saisie.active.unwrap_or(true))
    .execute(&mut *op)
    .await
    .map_err(|err| code_pris(err, "cycles_code_unique", CYCLE_CODE_PRIS))?;
    let cycle = cycle_par_id(&mut op, id).await?;
    op.auditer(
        "academic.cycle_saved",
        "cycle",
        Some(id),
        None,
        Some(&cycle),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(cycle)).into_response())
}

async fn cycle_par_id(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    charger_cycles(op, Some(id))
        .await?
        .first()
        .map(|cycle| json!(cycle))
        .ok_or_else(|| ErreurApi::introuvable("Cycle introuvable."))
}

/// `PUT /academics/cycles/{id}`
pub async fn modifier_cycle(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieCycle>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let actuel = charger_cycles(&mut op, Some(id))
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Cycle introuvable."))?;
    exiger_version(saisie.version, actuel.version)?;
    let mut controle = Controle::default();
    let code = controle.code("code", &saisie.code);
    let nom = controle.texte("name", &saisie.name, 100, "Indiquez le nom du cycle.");
    let rang = controle.rang("sequence", saisie.sequence);
    if saisie
        .education_level_id
        .is_some_and(|niveau| niveau != actuel.education_level_id)
    {
        controle.refuser(
            "education_level_id",
            "Un cycle ne change pas de niveau : créez-en un autre.",
        );
    }
    controle.verifier()?;

    sqlx::query(
        "UPDATE cycles
         SET code = $3, name = $4, sequence = coalesce($5, sequence),
             active = coalesce($6, active), version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&code)
    .bind(&nom)
    .bind(rang)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(|err| code_pris(err, "cycles_code_unique", CYCLE_CODE_PRIS))?;
    let cycle = cycle_par_id(&mut op, id).await?;
    op.auditer(
        "academic.cycle_saved",
        "cycle",
        Some(id),
        Some(&json!(actuel)),
        Some(&cycle),
    )
    .await?;
    op.valider().await?;
    Ok(Json(cycle).into_response())
}

// --- Grades ---------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SaisieGrade {
    #[serde(default, deserialize_with = "facultatif")]
    cycle_id: Option<Uuid>,
    #[serde(default)]
    code: String,
    #[serde(default)]
    name: String,
    sequence: Option<i32>,
    requires_section: Option<bool>,
    /// Sections proposées ; absent en modification : inchangées.
    section_ids: Option<Vec<Uuid>>,
    active: Option<bool>,
    version: Option<i64>,
}

const GRADE_CODE_PRIS: &str = "Un autre grade de ce cycle porte déjà ce code.";

/// Niveau d'un cycle : `(identifiant, code)`.
async fn niveau_du_cycle(
    op: &mut Operation<'_>,
    cycle: Option<Uuid>,
) -> Result<Option<(Uuid, String)>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT l.id, l.level_code FROM cycles c
         JOIN tenant_education_levels l
           ON l.tenant_id = c.tenant_id AND l.id = c.education_level_id
         WHERE c.tenant_id = $1 AND c.id = $2",
    )
    .bind(tenant_id)
    .bind(cycle)
    .fetch_optional(&mut **op)
    .await?)
}

/// `true` si toutes les sections citées appartiennent au niveau.
async fn sections_du_niveau(
    op: &mut Operation<'_>,
    niveau: Uuid,
    sections: &[Uuid],
) -> Result<bool, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT NOT EXISTS (
             SELECT 1 FROM unnest($3::uuid[]) AS u (id)
             WHERE NOT EXISTS (SELECT 1 FROM sections s
                                WHERE s.tenant_id = $1 AND s.education_level_id = $2
                                  AND s.id = u.id))",
    )
    .bind(tenant_id)
    .bind(niveau)
    .bind(sections)
    .fetch_one(&mut **op)
    .await?)
}

/// Contrôle les sections d'un grade selon son niveau (BR-ACD-04).
async fn controler_sections(
    op: &mut Operation<'_>,
    controle: &mut Controle,
    niveau: &(Uuid, String),
    requises: bool,
    sections: &[Uuid],
) -> Result<(), ErreurApi> {
    if niveau.1 != "secondaire" {
        if requises {
            controle.refuser(
                "requires_section",
                "Seul le secondaire est organisé en sections.",
            );
        }
        if !sections.is_empty() {
            controle.refuser(
                "section_ids",
                "Seul le secondaire est organisé en sections.",
            );
        }
    } else if !sections_du_niveau(op, niveau.0, sections).await? {
        controle.refuser("section_ids", "Une des sections choisies est introuvable.");
    }
    Ok(())
}

/// Refuse de retirer une section d'un grade où elle a encore des classes.
async fn refuser_retrait_utilise(
    op: &mut Operation<'_>,
    grades: &[Uuid],
    sections: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let utilise: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT s.name, g.name, count(*)
         FROM classes c
         JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN sections s ON s.tenant_id = c.tenant_id AND s.id = c.section_id
         WHERE c.tenant_id = $1 AND c.grade_id = ANY($2) AND c.section_id = ANY($3)
           AND c.status <> 'archived' AND y.status IN ('planned', 'active')
         GROUP BY s.id, s.name, g.id, g.name
         ORDER BY g.name, s.name LIMIT 1",
    )
    .bind(tenant_id)
    .bind(grades)
    .bind(sections)
    .fetch_optional(&mut **op)
    .await?;
    match utilise {
        None => Ok(()),
        Some((section, grade, nombre)) => Err(ErreurApi::conflit(
            "SECTION_IN_USE",
            format!(
                "La section {section} a encore {nombre} classe(s) en {grade} : \
                 archivez-les avant de la retirer de ce grade."
            ),
        )),
    }
}

/// Rattache des couples (grade, section) en une requête.
async fn rattacher(
    op: &mut Operation<'_>,
    grades: &[Uuid],
    sections: &[Uuid],
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "INSERT INTO grade_sections (id, tenant_id, grade_id, section_id)
         SELECT gen_random_uuid(), $1, g.id, s.id
         FROM unnest($2::uuid[]) AS g (id) CROSS JOIN unnest($3::uuid[]) AS s (id)
         ON CONFLICT ON CONSTRAINT grade_sections_unique DO NOTHING",
    )
    .bind(tenant_id)
    .bind(grades)
    .bind(sections)
    .execute(&mut **op)
    .await?;
    Ok(())
}

async fn grade_par_id(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    charger_grades(op, Some(id))
        .await?
        .first()
        .map(|grade| json!(grade))
        .ok_or_else(|| ErreurApi::introuvable("Grade introuvable."))
}

/// `POST /academics/grades`
pub async fn creer_grade(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieGrade>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let mut controle = Controle::default();
    let code = controle.code("code", &saisie.code);
    let nom = controle.texte("name", &saisie.name, 100, "Indiquez le nom du grade.");
    let rang = controle.rang("sequence", saisie.sequence);
    let requise = saisie.requires_section.unwrap_or(false);
    let sections = saisie.section_ids.unwrap_or_default();
    match niveau_du_cycle(&mut op, saisie.cycle_id).await? {
        None => controle.refuser("cycle_id", "Choisissez le cycle du grade."),
        Some(niveau) => {
            controler_sections(&mut op, &mut controle, &niveau, requise, &sections).await?;
        }
    }
    controle.verifier()?;

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO grades
             (id, tenant_id, cycle_id, code, name, sequence, requires_section, active)
         VALUES ($1, $2, $3, $4, $5,
                 coalesce($6, (SELECT coalesce(max(sequence), 0) + 1 FROM grades
                                WHERE tenant_id = $2 AND cycle_id = $3)), $7, $8)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(saisie.cycle_id)
    .bind(&code)
    .bind(&nom)
    .bind(rang)
    .bind(requise)
    .bind(saisie.active.unwrap_or(true))
    .execute(&mut *op)
    .await
    .map_err(|err| code_pris(err, "grades_code_unique", GRADE_CODE_PRIS))?;
    rattacher(&mut op, &[id], &sections).await?;
    let grade = grade_par_id(&mut op, id).await?;
    op.auditer(
        "academic.grade_saved",
        "grade",
        Some(id),
        None,
        Some(&grade),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(grade)).into_response())
}

/// `PUT /academics/grades/{id}`
pub async fn modifier_grade(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieGrade>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let actuel = charger_grades(&mut op, Some(id))
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Grade introuvable."))?;
    exiger_version(saisie.version, actuel.version)?;

    let mut controle = Controle::default();
    let code = controle.code("code", &saisie.code);
    let nom = controle.texte("name", &saisie.name, 100, "Indiquez le nom du grade.");
    let rang = controle.rang("sequence", saisie.sequence);
    let cycle = saisie.cycle_id.unwrap_or(actuel.cycle_id);
    let requise = saisie.requires_section.unwrap_or(actuel.requires_section);
    let sections = saisie
        .section_ids
        .unwrap_or_else(|| actuel.section_ids.clone());
    let niveau_actuel = niveau_du_cycle(&mut op, Some(actuel.cycle_id)).await?;
    match niveau_du_cycle(&mut op, Some(cycle)).await? {
        Some(niveau) if Some(&niveau) == niveau_actuel.as_ref() => {
            controler_sections(&mut op, &mut controle, &niveau, requise, &sections).await?;
        }
        Some(_) => controle.refuser("cycle_id", "Un grade ne change pas de niveau."),
        None => controle.refuser("cycle_id", "Choisissez le cycle du grade."),
    }
    controle.verifier()?;

    if requise && !actuel.requires_section {
        let sans_section: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM classes c
             JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
             WHERE c.tenant_id = $1 AND c.grade_id = $2 AND c.section_id IS NULL
               AND c.status <> 'archived' AND y.status IN ('planned', 'active')",
        )
        .bind(tenant_id)
        .bind(id)
        .fetch_one(&mut *op)
        .await?;
        if sans_section > 0 {
            return Err(conflit_champ(
                "GRADE_IN_USE",
                "requires_section",
                &format!("{sans_section} classe(s) de ce grade n'ont pas de section."),
            ));
        }
    }
    let retirees: Vec<Uuid> = actuel
        .section_ids
        .iter()
        .copied()
        .filter(|section| !sections.contains(section))
        .collect();
    refuser_retrait_utilise(&mut op, &[id], &retirees).await?;

    sqlx::query(
        "UPDATE grades
         SET cycle_id = $3, code = $4, name = $5, sequence = coalesce($6, sequence),
             requires_section = $7, active = coalesce($8, active),
             version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(cycle)
    .bind(&code)
    .bind(&nom)
    .bind(rang)
    .bind(requise)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(|err| code_pris(err, "grades_code_unique", GRADE_CODE_PRIS))?;
    sqlx::query(
        "DELETE FROM grade_sections
         WHERE tenant_id = $1 AND grade_id = $2 AND section_id = ANY($3)",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(&retirees)
    .execute(&mut *op)
    .await?;
    rattacher(&mut op, &[id], &sections).await?;
    let grade = grade_par_id(&mut op, id).await?;
    op.auditer(
        "academic.grade_saved",
        "grade",
        Some(id),
        Some(&json!(actuel)),
        Some(&grade),
    )
    .await?;
    op.valider().await?;
    Ok(Json(grade).into_response())
}

// --- Sections -------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SaisieSection {
    #[serde(default)]
    code: String,
    #[serde(default)]
    name: String,
    sequence: Option<i32>,
    /// Grades qui proposent la section ; absent en modification : inchangés.
    grade_ids: Option<Vec<Uuid>>,
    active: Option<bool>,
    version: Option<i64>,
}

const SECTION_CODE_PRIS: &str = "Une autre section porte déjà ce code.";

/// Contrôles communs à la création et à la modification.
async fn controler_section(
    op: &mut Operation<'_>,
    saisie: &SaisieSection,
    niveau: Option<Uuid>,
    section: Option<Uuid>,
    grades: &[Uuid],
) -> Result<(String, String, Option<i32>), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut controle = Controle::default();
    let code = controle.code("code", &saisie.code);
    let nom = controle.texte("name", &saisie.name, 100, "Indiquez le nom de la section.");
    let rang = controle.rang("sequence", saisie.sequence);
    let grades_valides: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS (
             SELECT 1 FROM unnest($3::uuid[]) AS u (id)
             WHERE NOT EXISTS (SELECT 1 FROM grades g
                                JOIN cycles c ON c.tenant_id = g.tenant_id AND c.id = g.cycle_id
                                WHERE g.tenant_id = $1 AND g.id = u.id
                                  AND c.education_level_id = $2))",
    )
    .bind(tenant_id)
    .bind(niveau)
    .bind(grades)
    .fetch_one(&mut **op)
    .await?;
    if !grades_valides {
        controle.refuser("grade_ids", "Choisissez des grades du secondaire.");
    }
    controle.verifier()?;

    let noms: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sections WHERE tenant_id = $1 AND id <> $2")
            .bind(tenant_id)
            .bind(section.unwrap_or_default())
            .fetch_all(&mut **op)
            .await?;
    if noms
        .iter()
        .any(|autre| normaliser(autre) == normaliser(&nom))
    {
        return Err(conflit_champ(
            "NAME_ALREADY_USED",
            "name",
            "Une autre section porte déjà ce nom.",
        ));
    }
    Ok((code, nom, rang))
}

async fn section_par_id(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    charger_sections(op, Some(id))
        .await?
        .first()
        .map(|section| json!(section))
        .ok_or_else(|| ErreurApi::introuvable("Section introuvable."))
}

/// `POST /academics/sections` : une section appartient au secondaire.
pub async fn creer_section(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieSection>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let secondaire = charger_niveaux(&mut op)
        .await?
        .into_iter()
        .find(|(_, code)| code == "secondaire")
        .map(|(id, _)| id)
        .ok_or_else(|| {
            ErreurApi::regle(
                "SECONDARY_NOT_ACTIVE",
                "Activez le secondaire avant de créer une section.",
            )
        })?;
    let grades = saisie.grade_ids.clone().unwrap_or_default();
    let (code, nom, rang) =
        controler_section(&mut op, &saisie, Some(secondaire), None, &grades).await?;

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO sections (id, tenant_id, education_level_id, code, name, sequence, active)
         VALUES ($1, $2, $3, $4, $5,
                 coalesce($6, (SELECT coalesce(max(sequence), 0) + 1 FROM sections
                                WHERE tenant_id = $2)), $7)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(secondaire)
    .bind(&code)
    .bind(&nom)
    .bind(rang)
    .bind(saisie.active.unwrap_or(true))
    .execute(&mut *op)
    .await
    .map_err(|err| code_pris(err, "sections_code_unique", SECTION_CODE_PRIS))?;
    rattacher(&mut op, &grades, &[id]).await?;
    let section = section_par_id(&mut op, id).await?;
    op.auditer(
        "academic.section_saved",
        "section",
        Some(id),
        None,
        Some(&section),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(section)).into_response())
}

/// `PUT /academics/sections/{id}`
pub async fn modifier_section(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieSection>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, ECRITURE).await?;
    verrouiller_structure(&mut op).await?;
    let actuelle = charger_sections(&mut op, Some(id))
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Section introuvable."))?;
    exiger_version(saisie.version, actuelle.version)?;
    let grades = saisie
        .grade_ids
        .clone()
        .unwrap_or_else(|| actuelle.grade_ids.clone());
    let niveau = Some(actuelle.education_level_id);
    let (code, nom, rang) = controler_section(&mut op, &saisie, niveau, Some(id), &grades).await?;
    let retires: Vec<Uuid> = actuelle
        .grade_ids
        .iter()
        .copied()
        .filter(|grade| !grades.contains(grade))
        .collect();
    refuser_retrait_utilise(&mut op, &retires, &[id]).await?;

    sqlx::query(
        "UPDATE sections
         SET code = $3, name = $4, sequence = coalesce($5, sequence),
             active = coalesce($6, active), version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(&code)
    .bind(&nom)
    .bind(rang)
    .bind(saisie.active)
    .execute(&mut *op)
    .await
    .map_err(|err| code_pris(err, "sections_code_unique", SECTION_CODE_PRIS))?;
    sqlx::query(
        "DELETE FROM grade_sections
         WHERE tenant_id = $1 AND section_id = $2 AND grade_id = ANY($3)",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(&retires)
    .execute(&mut *op)
    .await?;
    rattacher(&mut op, &grades, &[id]).await?;
    let section = section_par_id(&mut op, id).await?;
    op.auditer(
        "academic.section_saved",
        "section",
        Some(id),
        Some(&json!(actuelle)),
        Some(&section),
    )
    .await?;
    op.valider().await?;
    Ok(Json(section).into_response())
}
