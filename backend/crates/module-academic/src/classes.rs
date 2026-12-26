//! Classes d'une année scolaire (US-06-06) : création avec ses cours
//! obligatoires, effectif, archivage. Les lectures suivent le périmètre de
//! `academic.class.read` ; hors périmètre, la classe est introuvable.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use kernel::texte::normaliser;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use uuid::Uuid;

use crate::commun::{
    Controle, CorpsFacultatif, Filtres, Identifiant, VersionLue, annee_de_lecture,
    annee_modifiable, conflit_champ, exiger_version, facultatif, regle_champ, tri,
};
use crate::cours::{Cible, appliquer_offre};
use crate::modeles::Nommee;
use crate::regles_classes;

const LECTURE: &str = "academic.class.read";
const ECRITURE: &str = "academic.class.manage";
const TRIS: [&str; 5] = [
    "display_name",
    "homeroom_teacher",
    "course_count",
    "status",
    "student_count",
];

#[derive(Debug, sqlx::FromRow)]
pub struct Classe {
    pub id: Uuid,
    pub display_name: String,
    /// Choisi à la main : un nouveau modèle ne l'écrase pas sans le dire.
    custom_name: bool,
    pub academic_year_id: Uuid,
    year_name: String,
    year_status: String,
    level_code: String,
    pub grade_id: Uuid,
    grade_name: String,
    pub section_id: Option<Uuid>,
    section_name: Option<String>,
    campus_id: Option<Uuid>,
    campus_name: Option<String>,
    /// Sur un seul site, le nom du campus n'apprend rien à l'écran.
    several_campuses: bool,
    parallel_code: String,
    capacity: Option<i32>,
    pub status: String,
    pub version: i64,
    student_count: i64,
    course_count: i64,
    teacher_id: Option<Uuid>,
    teacher_name: String,
}

impl Classe {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "display_name": self.display_name,
            "custom_name": self.custom_name,
            "academic_year_id": self.academic_year_id,
            "year": {
                "id": self.academic_year_id, "name": self.year_name, "status": self.year_status,
            },
            "level_code": self.level_code,
            "grade": { "id": self.grade_id, "name": self.grade_name },
            "section": reference(self.section_id, self.section_name.as_deref()),
            "campus": reference(self.campus_id, self.campus_name.as_deref()),
            "several_campuses": self.several_campuses,
            "parallel_code": self.parallel_code,
            "capacity": self.capacity,
            "status": self.status,
            "student_count": self.student_count,
            "course_count": self.course_count,
            "homeroom_teacher": self.teacher_id.map(|id| json!({
                "id": id, "display_name": self.teacher_name,
            })),
            "version": self.version,
        })
    }

    /// Champs suivis par l'audit.
    fn trace(&self) -> Value {
        json!({
            "display_name": self.display_name,
            "academic_year_id": self.academic_year_id,
            "grade_id": self.grade_id,
            "section_id": self.section_id,
            "campus_id": self.campus_id,
            "parallel_code": self.parallel_code,
            "capacity": self.capacity,
            "status": self.status,
        })
    }
}

fn reference(id: Option<Uuid>, nom: Option<&str>) -> Value {
    id.map_or(Value::Null, |id| json!({ "id": id, "name": nom }))
}

/// Critères de lecture ; `visibles` absent = tout l'établissement.
#[derive(Debug, Default)]
struct Criteres {
    id: Option<Uuid>,
    annee: Option<Uuid>,
    grade: Option<Uuid>,
    section: Option<Uuid>,
    /// `None` : non archivées ; `all` : toutes ; sinon un statut précis.
    statut: Option<String>,
    visibles: Option<Vec<Uuid>>,
}

async fn charger(op: &mut Operation<'_>, criteres: &Criteres) -> Result<Vec<Classe>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT c.id, c.display_name, c.custom_name, c.academic_year_id, y.name AS year_name,
                y.status AS year_status, l.level_code, c.grade_id, g.name AS grade_name,
                c.section_id, s.name AS section_name, c.campus_id, k.name AS campus_name,
                (SELECT count(*) > 1 FROM campuses WHERE tenant_id = $1 AND active)
                    AS several_campuses,
                c.parallel_code, c.capacity, c.status, c.version,
                (SELECT count(*) FROM enrollments e
                  WHERE e.tenant_id = c.tenant_id AND e.class_id = c.id
                    AND e.status = 'active') AS student_count,
                (SELECT count(*) FROM class_subjects cs
                  WHERE cs.tenant_id = c.tenant_id AND cs.class_id = c.id
                    AND cs.active) AS course_count,
                t.id AS teacher_id,
                concat_ws(' ', p.last_name, nullif(btrim(p.middle_name), ''), p.first_name)
                    AS teacher_name
         FROM classes c
         JOIN academic_years y ON y.tenant_id = c.tenant_id AND y.id = c.academic_year_id
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles cy ON cy.tenant_id = g.tenant_id AND cy.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = cy.tenant_id AND l.id = cy.education_level_id
         LEFT JOIN sections s ON s.tenant_id = c.tenant_id AND s.id = c.section_id
         LEFT JOIN campuses k ON k.tenant_id = c.tenant_id AND k.id = c.campus_id
         LEFT JOIN homeroom_assignments h
           ON h.tenant_id = c.tenant_id AND h.class_id = c.id AND h.status = 'active'
         LEFT JOIN teachers t ON t.tenant_id = h.tenant_id AND t.id = h.teacher_id
         LEFT JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE c.tenant_id = $1
           AND ($2::uuid IS NULL OR c.id = $2)
           AND ($3::uuid IS NULL OR c.academic_year_id = $3)
           AND ($4::uuid IS NULL OR c.grade_id = $4)
           AND ($5::uuid IS NULL OR c.section_id = $5)
           AND CASE WHEN $6::text IS NULL THEN c.status <> 'archived'
                    WHEN $6 = 'all' THEN true ELSE c.status = $6 END
           AND ($7::uuid[] IS NULL OR c.id = ANY($7))
         ORDER BY array_position(ARRAY['maternelle', 'primaire', 'secondaire'], l.level_code),
                  cy.sequence, g.sequence, g.name, s.sequence NULLS FIRST, s.name,
                  c.parallel_code",
    )
    .bind(tenant_id)
    .bind(criteres.id)
    .bind(criteres.annee)
    .bind(criteres.grade)
    .bind(criteres.section)
    .bind(criteres.statut.as_deref())
    .bind(criteres.visibles.as_deref())
    .fetch_all(&mut **op)
    .await?)
}

/// Classes couvertes par `permission` ; `None` = toutes. Un élève voit la
/// classe où il est inscrit.
async fn classes_visibles(
    op: &mut Operation<'_>,
    permission: &str,
) -> Result<Option<Vec<Uuid>>, ErreurApi> {
    let perimetre = op.perimetre(permission).await?;
    if perimetre.complet {
        return Ok(None);
    }
    let mut classes = perimetre.classes_visibles();
    if !perimetre.eleves.is_empty() {
        let tenant_id = op.acteur.tenant_id();
        classes.extend(
            sqlx::query_scalar::<_, Uuid>(
                "SELECT class_id FROM enrollments
                 WHERE tenant_id = $1 AND student_id = ANY($2) AND status = 'active'",
            )
            .bind(tenant_id)
            .bind(&perimetre.eleves)
            .fetch_all(&mut **op)
            .await?,
        );
    }
    Ok(Some(classes))
}

/// Classe lisible par l'acteur, sinon `404`.
pub async fn exiger_classe(
    op: &mut Operation<'_>,
    permission: &str,
    id: Uuid,
) -> Result<Classe, ErreurApi> {
    let criteres = Criteres {
        id: Some(id),
        statut: Some("all".into()),
        visibles: classes_visibles(op, permission).await?,
        ..Criteres::default()
    };
    charger(op, &criteres)
        .await?
        .pop()
        .ok_or_else(|| ErreurApi::introuvable("Classe introuvable."))
}

/// Classe modifiable par l'acteur, verrouillée avec son année. Refuse une
/// année clôturée.
pub async fn verrouiller_classe(op: &mut Operation<'_>, id: Uuid) -> Result<Classe, ErreurApi> {
    let classe = exiger_classe(op, ECRITURE, id).await?;
    annee_modifiable(op, Some(classe.academic_year_id)).await?;
    // FOR UPDATE attend aussi les inscriptions en cours dans cette classe.
    sqlx::query("SELECT 1 FROM classes WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
        .bind(op.acteur.tenant_id())
        .bind(id)
        .execute(&mut **op)
        .await?;
    exiger_classe(op, ECRITURE, id).await
}

#[derive(Debug, Deserialize)]
pub struct FiltresClasses {
    #[serde(default, deserialize_with = "facultatif")]
    year_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    grade_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    section_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    status: Option<String>,
    #[serde(default)]
    q: String,
    sort: Option<String>,
}

/// L'ordre de la scolarité départage deux classes égales.
fn trier(classes: &mut [Classe], (champ, decroissant): (&str, bool)) {
    classes.sort_by(|a, b| {
        let ordre = match champ {
            "homeroom_teacher" => normaliser(&a.teacher_name).cmp(&normaliser(&b.teacher_name)),
            "course_count" => a.course_count.cmp(&b.course_count),
            "status" => a.status.cmp(&b.status),
            "student_count" => a.student_count.cmp(&b.student_count),
            _ => normaliser(&a.display_name).cmp(&normaliser(&b.display_name)),
        };
        if decroissant { ordre.reverse() } else { ordre }
    });
}

/// `GET /academics/classes` : hors classes archivées, sauf `status=archived`
/// ou `status=all`.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresClasses>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let ordre = tri(filtres.sort.as_deref(), &TRIS)?;
    let annee = annee_de_lecture(&mut op, filtres.year_id).await?;
    let criteres = Criteres {
        id: None,
        annee: Some(annee),
        grade: filtres.grade_id,
        section: filtres.section_id,
        statut: filtres.status,
        visibles: classes_visibles(&mut op, LECTURE).await?,
    };
    let recherche = normaliser(&filtres.q);
    let mut classes = charger(&mut op, &criteres).await?;
    if let Some(ordre) = ordre {
        trier(&mut classes, ordre);
    }
    let items: Vec<Value> = classes
        .iter()
        .filter(|classe| normaliser(&classe.display_name).contains(&recherche))
        .map(Classe::json)
        .collect();
    op.valider().await?;
    Ok(Json(json!({ "items": items })).into_response())
}

/// `GET /academics/classes/{id}`
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let classe = exiger_classe(&mut op, LECTURE, id).await?;
    op.valider().await?;
    Ok(Json(classe.json()).into_response())
}

#[derive(Debug, Deserialize)]
pub struct SaisieClasse {
    #[serde(default, deserialize_with = "facultatif")]
    academic_year_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    grade_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    section_id: Option<Uuid>,
    #[serde(default, deserialize_with = "facultatif")]
    campus_id: Option<Uuid>,
    #[serde(default)]
    parallel_code: String,
    /// Absent ou vide : composé selon le modèle de l'école.
    #[serde(default)]
    display_name: Option<String>,
    capacity: Option<i64>,
    #[serde(default, deserialize_with = "facultatif")]
    status: Option<String>,
    version: Option<i64>,
}

/// Saisie contrôlée d'une classe.
struct Fiche {
    grade: Uuid,
    section: Option<Uuid>,
    campus: Option<Uuid>,
    parallele: String,
    nom: String,
    nom_choisi: bool,
    capacite: Option<i32>,
}

#[derive(Debug, sqlx::FromRow)]
struct GradeEtSection {
    grade_name: String,
    grade_code: String,
    ouvert: bool,
    requires_section: bool,
    section_name: Option<String>,
    section_code: Option<String>,
    section_active: Option<bool>,
    section_offerte: bool,
}

/// Contrôle la saisie. `actuelle` : classe modifiée, dont le grade et la
/// section restent acceptés même s'ils ont été désactivés depuis.
async fn controler(
    op: &mut Operation<'_>,
    saisie: &SaisieClasse,
    actuelle: Option<&Classe>,
) -> Result<Fiche, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let mut controle = Controle::default();
    let grade_id = saisie.grade_id.or(actuelle.map(|classe| classe.grade_id));
    let parallele = controle.texte(
        "parallel_code",
        &saisie.parallel_code,
        20,
        "Indiquez le parallèle (A, B, Bis…).",
    );
    let capacite = match saisie.capacity {
        Some(places) if !(1..=500).contains(&places) => {
            controle.refuser("capacity", "La capacité va de 1 à 500 places.");
            None
        }
        places => places.and_then(|places| i32::try_from(places).ok()),
    };
    if grade_id.is_none() {
        controle.refuser("grade_id", "Choisissez le grade.");
    }
    let lien: Option<GradeEtSection> = sqlx::query_as(
        "SELECT g.name AS grade_name, g.code AS grade_code, g.active AND cy.active AS ouvert,
                g.requires_section, s.name AS section_name, s.code AS section_code,
                s.active AS section_active,
                EXISTS (SELECT 1 FROM grade_sections gs
                         WHERE gs.tenant_id = g.tenant_id AND gs.grade_id = g.id
                           AND gs.section_id = $3) AS section_offerte
         FROM grades g
         JOIN cycles cy ON cy.tenant_id = g.tenant_id AND cy.id = g.cycle_id
         LEFT JOIN sections s ON s.tenant_id = g.tenant_id AND s.id = $3
         WHERE g.tenant_id = $1 AND g.id = $2",
    )
    .bind(tenant_id)
    .bind(grade_id)
    .bind(saisie.section_id)
    .fetch_optional(&mut **op)
    .await?;
    if grade_id.is_some() && lien.is_none() {
        controle.refuser("grade_id", "Grade introuvable.");
    }
    if saisie.section_id.is_some() && lien.as_ref().is_some_and(|l| l.section_name.is_none()) {
        controle.refuser("section_id", "Section introuvable.");
    }
    // Une classe a toujours un campus : sans choix explicite, le sien, même fermé
    // depuis, à défaut le principal.
    let campus: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM campuses
         WHERE tenant_id = $1
           AND CASE WHEN $2::uuid IS NOT NULL THEN id = $2 AND (active OR id = $3)
                    WHEN $3::uuid IS NOT NULL THEN id = $3
                    ELSE active AND is_main END",
    )
    .bind(tenant_id)
    .bind(saisie.campus_id)
    .bind(actuelle.and_then(|classe| classe.campus_id))
    .fetch_optional(&mut **op)
    .await?;
    if saisie.campus_id.is_some() && campus.is_none() {
        controle.refuser("campus_id", "Choisissez un campus ouvert.");
    }
    let nom_saisi = saisie.display_name.as_deref().unwrap_or_default();
    let nom_saisi = nom_saisi.split_whitespace().collect::<Vec<_>>().join(" ");
    if nom_saisi.chars().count() > 100 {
        controle.refuser("display_name", "100 caractères au plus.");
    }
    controle.verifier()?;
    let (Some(grade), Some(lien)) = (grade_id, lien) else {
        return Err(ErreurApi::introuvable("Grade introuvable."));
    };

    let inchangee =
        actuelle.is_some_and(|c| c.grade_id == grade && c.section_id == saisie.section_id);
    if !inchangee {
        if !lien.ouvert {
            return Err(regle_champ(
                "GRADE_INACTIVE",
                "grade_id",
                "Ce grade est désactivé : il n'accepte plus de nouvelle classe.",
            ));
        }
        match saisie.section_id {
            None if lien.requires_section => {
                return Err(regle_champ(
                    "SECTION_REQUIRED",
                    "section_id",
                    &format!("Choisissez une section : {} l'exige.", lien.grade_name),
                ));
            }
            Some(_) if !lien.section_offerte => {
                return Err(regle_champ(
                    "SECTION_NOT_OFFERED",
                    "section_id",
                    &format!("Cette section n'est pas proposée en {}.", lien.grade_name),
                ));
            }
            Some(_) if lien.section_active == Some(false) => {
                return Err(regle_champ(
                    "SECTION_INACTIVE",
                    "section_id",
                    "Cette section est désactivée : elle n'accepte plus de nouvelle classe.",
                ));
            }
            _ => {}
        }
    }
    // Un modèle changé depuis ne renomme pas une classe au détour d'une autre
    // modification : tant que rien de ce qui compose le nom ne bouge, il reste.
    let garde = actuelle.filter(|classe| {
        nom_saisi == classe.display_name
            || (nom_saisi.is_empty()
                && !classe.custom_name
                && inchangee
                && classe.parallel_code == parallele)
    });
    let (nom, nom_choisi) = if let Some(classe) = garde {
        (classe.display_name.clone(), classe.custom_name)
    } else {
        let compose = regles_classes::charger(op)
            .await?
            .modele()?
            .composer(&Nommee {
                annee: &lien.grade_name,
                annee_code: &lien.grade_code,
                section: lien
                    .section_name
                    .as_deref()
                    .zip(lien.section_code.as_deref()),
                parallele: &parallele,
            });
        if nom_saisi.is_empty() || nom_saisi == compose {
            (compose, false)
        } else {
            (nom_saisi, true)
        }
    };
    Ok(Fiche {
        grade,
        section: saisie.section_id,
        campus,
        parallele,
        nom,
        nom_choisi,
        capacite,
    })
}

#[derive(Debug, sqlx::FromRow)]
struct Voisine {
    id: Uuid,
    display_name: String,
    grade_id: Uuid,
    section_id: Option<Uuid>,
    campus_id: Option<Uuid>,
    parallel_code: String,
    status: String,
}

/// Unicité (année, grade, section, parallèle) et du nom dans le campus. L'année
/// est verrouillée : deux créations simultanées se suivent. La comparaison
/// ignore casse et accents, quelle que soit la locale de la base.
async fn refuser_doublon(
    op: &mut Operation<'_>,
    annee: Uuid,
    fiche: &Fiche,
    classe: Option<Uuid>,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let voisines: Vec<Voisine> = sqlx::query_as(
        "SELECT id, display_name, grade_id, section_id, campus_id, parallel_code, status
         FROM classes
         WHERE tenant_id = $1 AND academic_year_id = $2 AND ($3::uuid IS NULL OR id <> $3)",
    )
    .bind(tenant_id)
    .bind(annee)
    .bind(classe)
    .fetch_all(&mut **op)
    .await?;
    let (parallele, nom) = (normaliser(&fiche.parallele), normaliser(&fiche.nom));
    let meme_classe = voisines.iter().find(|voisine| {
        voisine.grade_id == fiche.grade
            && voisine.section_id == fiche.section
            && normaliser(&voisine.parallel_code) == parallele
    });
    let meme_nom = || {
        voisines.iter().find(|voisine| {
            voisine.status != "archived"
                && voisine.campus_id == fiche.campus
                && normaliser(&voisine.display_name) == nom
        })
    };
    let (voisine, erreur) = if let Some(voisine) = meme_classe {
        let suite = if voisine.status == "archived" {
            "existe déjà, archivée : rouvrez-la."
        } else {
            "existe déjà pour cette année."
        };
        let message = format!("La classe « {} » {suite}", voisine.display_name);
        (
            voisine,
            conflit_champ("CLASS_ALREADY_EXISTS", "parallel_code", &message),
        )
    } else if let Some(voisine) = meme_nom() {
        let message = format!("La classe « {} » porte déjà ce nom.", voisine.display_name);
        (
            voisine,
            conflit_champ("CLASS_NAME_TAKEN", "display_name", &message),
        )
    } else {
        return Ok(());
    };
    Err(erreur.avec_donnees(json!({ "class": {
        "id": voisine.id, "display_name": voisine.display_name, "status": voisine.status,
    }})))
}

/// `POST /academics/classes` : crée la classe et ses cours obligatoires.
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<SaisieClasse>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let annee = annee_modifiable(&mut op, saisie.academic_year_id).await?;
    let fiche = controler(&mut op, &saisie, None).await?;
    let statut = match saisie.status.as_deref() {
        None | Some("active") => "active",
        Some("planned") => "planned",
        Some(_) => {
            return Err(ErreurApi::validation(vec![
                "status : Une nouvelle classe est ouverte ou en préparation.".into(),
            ]));
        }
    };
    refuser_doublon(&mut op, annee, &fiche, None).await?;

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO classes
             (id, tenant_id, academic_year_id, grade_id, section_id, campus_id, parallel_code,
              display_name, capacity, status, custom_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(annee)
    .bind(fiche.grade)
    .bind(fiche.section)
    .bind(fiche.campus)
    .bind(&fiche.parallele)
    .bind(&fiche.nom)
    .bind(fiche.capacite)
    .bind(statut)
    .bind(fiche.nom_choisi)
    .execute(&mut *op)
    .await?;
    // Un rôle limité à un campus, un niveau ou une section ne crée de classe
    // que dans cette portée.
    let perimetre = op.perimetre(ECRITURE).await?;
    if !perimetre.couvre_classe(id) {
        return Err(ErreurApi::interdit());
    }
    appliquer_offre(&mut op, annee, fiche.grade, Cible::Classe(id)).await?;
    let classe = exiger_classe(&mut op, ECRITURE, id).await?;
    let mut trace = classe.trace();
    trace["course_count"] = json!(classe.course_count);
    op.auditer(
        "academic.class_created",
        "class",
        Some(id),
        None,
        Some(&trace),
    )
    .await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(classe.json())).into_response())
}

/// `true` si la classe a déjà des inscriptions, un titulaire, des présences ou
/// un cours utilisé : son grade et sa section ne changent plus.
async fn est_utilisee(op: &mut Operation<'_>, classe: Uuid) -> Result<bool, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM enrollments WHERE tenant_id = $1 AND class_id = $2)
             OR EXISTS (SELECT 1 FROM enrollment_class_history
                         WHERE tenant_id = $1 AND class_id = $2)
             OR EXISTS (SELECT 1 FROM homeroom_assignments
                         WHERE tenant_id = $1 AND class_id = $2)
             OR EXISTS (SELECT 1 FROM timetables WHERE tenant_id = $1 AND class_id = $2)
             OR EXISTS (SELECT 1 FROM attendance_sessions
                         WHERE tenant_id = $1 AND class_id = $2)
             OR EXISTS (SELECT 1 FROM class_subjects cs
                         WHERE cs.tenant_id = $1 AND cs.class_id = $2
                           AND (EXISTS (SELECT 1 FROM teaching_assignments a
                                         WHERE a.tenant_id = $1 AND a.class_subject_id = cs.id)
                             OR EXISTS (SELECT 1 FROM evaluations e
                                         WHERE e.tenant_id = $1 AND e.class_subject_id = cs.id)))",
    )
    .bind(tenant_id)
    .bind(classe)
    .fetch_one(&mut **op)
    .await?)
}

/// `PUT /academics/classes/{id}` : rouvre aussi une classe archivée
/// (`status: active`).
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<SaisieClasse>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let actuelle = verrouiller_classe(&mut op, id).await?;
    exiger_version(saisie.version, actuelle.version)?;
    if saisie
        .academic_year_id
        .is_some_and(|annee| annee != actuelle.academic_year_id)
    {
        return Err(ErreurApi::validation(vec![
            "academic_year_id : Une classe ne change pas d'année.".into(),
        ]));
    }
    let statut = match saisie.status.as_deref() {
        None => actuelle.status.as_str(),
        Some(statut @ ("planned" | "active" | "locked")) => statut,
        Some("archived") if actuelle.status == "archived" => "archived",
        Some(_) => {
            return Err(ErreurApi::validation(vec![
                "status : Statut inconnu ; une classe s'archive par l'action dédiée.".into(),
            ]));
        }
    };
    let fiche = controler(&mut op, &saisie, Some(&actuelle)).await?;
    let deplacee = fiche.grade != actuelle.grade_id || fiche.section != actuelle.section_id;
    if deplacee && est_utilisee(&mut op, id).await? {
        return Err(ErreurApi::conflit(
            "CLASS_IN_USE",
            "Le grade et la section ne changent plus : la classe a déjà des élèves, \
             un titulaire ou des cours utilisés.",
        ));
    }
    refuser_doublon(&mut op, actuelle.academic_year_id, &fiche, Some(id)).await?;

    if deplacee {
        // Classe encore vierge : ses cours repartent de la nouvelle offre.
        sqlx::query("DELETE FROM class_subjects WHERE tenant_id = $1 AND class_id = $2")
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *op)
            .await?;
    }
    sqlx::query(
        "UPDATE classes
         SET grade_id = $3, section_id = $4, campus_id = $5, parallel_code = $6,
             display_name = $7, capacity = $8, status = $9, custom_name = $10,
             version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(fiche.grade)
    .bind(fiche.section)
    .bind(fiche.campus)
    .bind(&fiche.parallele)
    .bind(&fiche.nom)
    .bind(fiche.capacite)
    .bind(statut)
    .bind(fiche.nom_choisi)
    .execute(&mut *op)
    .await?;
    if deplacee {
        appliquer_offre(
            &mut op,
            actuelle.academic_year_id,
            fiche.grade,
            Cible::Classe(id),
        )
        .await?;
    }
    if !op.perimetre(ECRITURE).await?.couvre_classe(id) {
        return Err(ErreurApi::interdit());
    }
    let classe = exiger_classe(&mut op, ECRITURE, id).await?;
    op.auditer(
        "academic.class_updated",
        "class",
        Some(id),
        Some(&actuelle.trace()),
        Some(&classe.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(classe.json()).into_response())
}

/// `POST /academics/classes/{id}/archive` : la classe quitte les listes, son
/// historique reste. Refusé tant que des élèves y sont inscrits.
pub async fn archiver(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    CorpsFacultatif(lue): CorpsFacultatif<VersionLue>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, ECRITURE).await?;
    let actuelle = verrouiller_classe(&mut op, id).await?;
    if lue.version.is_some() {
        exiger_version(lue.version, actuelle.version)?;
    }
    if actuelle.status == "archived" {
        op.valider().await?;
        return Ok(Json(actuelle.json()).into_response());
    }
    if actuelle.student_count > 0 {
        return Err(ErreurApi::conflit(
            "CLASS_HAS_STUDENTS",
            format!(
                "{} élève(s) sont encore inscrits : changez-les de classe ou terminez leur \
                 inscription avant d'archiver.",
                actuelle.student_count
            ),
        ));
    }
    sqlx::query(
        "UPDATE classes SET status = 'archived', version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    let classe = exiger_classe(&mut op, ECRITURE, id).await?;
    op.auditer(
        "academic.class_archived",
        "class",
        Some(id),
        Some(&actuelle.trace()),
        Some(&classe.trace()),
    )
    .await?;
    op.valider().await?;
    Ok(Json(classe.json()).into_response())
}

#[derive(Debug, sqlx::FromRow)]
struct EleveInscrit {
    enrollment_id: Uuid,
    student_id: Uuid,
    matricule: String,
    display_name: String,
    gender: Option<String>,
    birth_date: Option<chrono::NaiveDate>,
    enrollment_date: chrono::NaiveDate,
}

/// `GET /academics/classes/{id}/students` : inscriptions actives, par ordre
/// alphabétique. Un élève n'y voit que lui-même.
pub async fn lister_eleves(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    exiger_classe(&mut op, LECTURE, id).await?;
    op.exiger("student.read")?;
    let perimetre = op.perimetre("student.read").await?;
    let eleves: Vec<EleveInscrit> = sqlx::query_as(
        "SELECT e.id AS enrollment_id, st.id AS student_id, st.matricule,
                concat_ws(' ', p.last_name, nullif(btrim(p.middle_name), ''), p.first_name)
                    AS display_name,
                p.gender, p.birth_date, e.enrollment_date
         FROM enrollments e
         JOIN students st ON st.tenant_id = e.tenant_id AND st.id = e.student_id
         JOIN persons p ON p.tenant_id = st.tenant_id AND p.id = st.person_id
         WHERE e.tenant_id = $1 AND e.class_id = $2 AND e.status = 'active'
           AND ($3 OR st.id = ANY($4))
         ORDER BY p.search_name, st.matricule",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(perimetre.couvre_classe(id))
    .bind(&perimetre.eleves)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = eleves
        .iter()
        .map(|eleve| {
            json!({
                "enrollment_id": eleve.enrollment_id,
                "student": {
                    "id": eleve.student_id,
                    "matricule": eleve.matricule,
                    "display_name": eleve.display_name,
                },
                "gender": eleve.gender,
                "birth_date": eleve.birth_date,
                "enrollment_date": eleve.enrollment_date,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}
