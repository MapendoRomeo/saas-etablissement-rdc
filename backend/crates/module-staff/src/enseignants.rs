//! Profils enseignants : rattachés à une personne, et à un employé si elle est
//! rémunérée (DM-Q06). Un bénévole n'a donc pas de fiche d'employé.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{
    Controle, Filtres, Identifiant, Personne, aujourd_hui, conflit_champ, exiger_version, partout,
    recherche,
};
use crate::comptes;
use crate::personnes::{self, SaisieIdentite};

/// Lecture ouverte à qui gère les affectations : il choisit un enseignant.
pub const LECTURE: [&str; 2] = ["teacher.read", "assignment.manage"];

const TYPES: [&str; 3] = ["fundamental", "secondary", "both"];

#[derive(Debug, Deserialize)]
pub struct SaisieProfil {
    code: Option<String>,
    teacher_type: Option<String>,
    qualifications: Option<String>,
}

#[derive(Debug)]
pub struct Profil {
    code: Option<String>,
    teacher_type: String,
    qualifications: Option<String>,
}

impl SaisieProfil {
    pub fn valider(&self, controle: &mut Controle, prefixe: &'static str) -> Profil {
        let mut local = Controle::de(prefixe);
        let teacher_type = local.requis(
            "teacher_type",
            self.teacher_type.as_deref(),
            20,
            "Choisissez le niveau enseigné.",
        );
        if !teacher_type.is_empty() && !TYPES.contains(&teacher_type.as_str()) {
            local.refuser(
                "teacher_type",
                "Choisissez fondamental, secondaire ou les deux.",
            );
        }
        let profil = Profil {
            code: local.code("code", self.code.as_deref()),
            qualifications: local.libre("qualifications", self.qualifications.as_deref(), 1000),
            teacher_type,
        };
        controle.absorber(local);
        profil
    }
}

const CODE_PRIS: [(&str, &str, &str); 2] = [
    (
        "teachers_code_unique",
        "TEACHER_CODE_TAKEN",
        "Ce code d'enseignant est déjà attribué.",
    ),
    (
        "teachers_person_unique",
        "TEACHER_EXISTS",
        "Cette personne a déjà un profil enseignant.",
    ),
];

/// Crée le profil d'une personne. Sans code saisi : le numéro d'employé, ou le
/// prochain `ENS-…` pour un bénévole.
pub async fn enregistrer(
    op: &mut Operation<'_>,
    personne: Uuid,
    employe: Option<(Uuid, &str)>,
    profil: &Profil,
) -> Result<Uuid, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let existant: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM teachers WHERE tenant_id = $1 AND person_id = $2)",
    )
    .bind(tenant_id)
    .bind(personne)
    .fetch_one(&mut **op)
    .await?;
    if existant {
        return Err(ErreurApi::conflit(
            "TEACHER_EXISTS",
            "Cette personne a déjà un profil enseignant.",
        ));
    }
    let code = match (&profil.code, employe) {
        (Some(code), _) => code.clone(),
        (None, Some((_, numero))) => numero.to_string(),
        (None, None) => sqlx::query_scalar(
            "SELECT 'ENS-' || lpad((coalesce(max(substring(code FROM '^ENS-([0-9]{1,8})$')::int),
                                                 0) + 1)::text, 4, '0')
                 FROM teachers WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_one(&mut **op)
        .await?,
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO teachers
             (id, tenant_id, person_id, employee_id, code, teacher_type, qualifications)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(personne)
    .bind(employe.map(|(employe, _)| employe))
    .bind(&code)
    .bind(&profil.teacher_type)
    .bind(&profil.qualifications)
    .execute(&mut **op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, &CODE_PRIS))?;
    op.auditer(
        "teacher.saved",
        "teacher",
        Some(id),
        None,
        Some(&json!({
            "code": code,
            "teacher_type": profil.teacher_type,
            "qualifications": profil.qualifications,
            "employee_id": employe.map(|(employe, _)| employe),
        })),
    )
    .await?;
    Ok(id)
}

/// Relie le profil d'un bénévole à la fiche d'employé qu'on vient de créer.
pub async fn relier_employe(
    op: &mut Operation<'_>,
    personne: Uuid,
    employe: Uuid,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let relie: Option<Uuid> = sqlx::query_scalar(
        "UPDATE teachers SET employee_id = $3, version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND person_id = $2 AND employee_id IS NULL
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(personne)
    .bind(employe)
    .fetch_optional(&mut **op)
    .await?;
    if let Some(enseignant) = relie {
        op.auditer(
            "teacher.saved",
            "teacher",
            Some(enseignant),
            Some(&json!({ "employee_id": null })),
            Some(&json!({ "employee_id": employe })),
        )
        .await?;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct FiltresEnseignants {
    q: Option<String>,
    status: Option<String>,
    /// `true` : seulement ceux qu'on peut affecter aujourd'hui.
    assignable: Option<bool>,
    year_id: Option<Uuid>,
    /// `last_name` par défaut ; voir [`TRIS`].
    sort: Option<String>,
}

#[derive(sqlx::FromRow)]
struct LigneEnseignant {
    id: Uuid,
    code: String,
    teacher_type: String,
    qualifications: Option<String>,
    status: String,
    version: i64,
    #[sqlx(flatten)]
    personne: Personne,
    employee_id: Option<Uuid>,
    employee_number: Option<String>,
    employee_status: Option<String>,
    has_account: bool,
    assignable: bool,
    course_count: i64,
    homeroom_count: i64,
    assigned_hours: Decimal,
    contract_hours: Option<Decimal>,
}

impl LigneEnseignant {
    fn en_json(&self) -> Value {
        json!({
            "id": self.id,
            "person": self.personne.en_json(),
            "display_name": self.personne.affiche(),
            "code": self.code,
            "teacher_type": self.teacher_type,
            "qualifications": self.qualifications,
            "status": self.status,
            "employee": self.employee_id.map(|id| json!({
                "id": id,
                "employee_number": self.employee_number,
                "status": self.employee_status,
            })),
            "has_account": self.has_account,
            "assignable": self.assignable,
            "course_count": self.course_count,
            "homeroom_count": self.homeroom_count,
            "assigned_hours": self.assigned_hours,
            "contract_hours": self.contract_hours,
            "version": self.version,
        })
    }
}

macro_rules! enseignants {
    ($suite:literal) => {
        concat!(
            "WITH annee AS (
                 SELECT id FROM academic_years
                 WHERE tenant_id = $1 AND (id = $6 OR ($6::uuid IS NULL AND status = 'active'))
             ), charge AS (
                 SELECT a.teacher_id, count(*) AS cours,
                        sum(coalesce(a.weekly_hours, k.weekly_hours_override, o.weekly_hours, 0))
                            AS heures
                 FROM teaching_assignments a
                 JOIN annee ON annee.id = a.academic_year_id
                 JOIN class_subjects k ON k.tenant_id = a.tenant_id AND k.id = a.class_subject_id
                 JOIN subject_offerings o
                   ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
                 WHERE a.tenant_id = $1 AND a.status = 'active'
                 GROUP BY a.teacher_id
             ), titulariats AS (
                 SELECT h.teacher_id, count(*) AS classes
                 FROM homeroom_assignments h JOIN annee ON annee.id = h.academic_year_id
                 WHERE h.tenant_id = $1 AND h.status = 'active'
                 GROUP BY h.teacher_id
             ), enseignants AS (
                 SELECT t.id, t.code, t.teacher_type, t.qualifications, t.status, t.version,
                        p.id AS person_id, p.last_name, p.middle_name, p.first_name, p.search_name,
                        p.user_id IS NOT NULL AS has_account,
                        e.id AS employee_id, e.employee_number, e.status AS employee_status,
                        t.status = 'active' AND coalesce(e.status IN ('active', 'on_leave'), true)
                            AS assignable,
                        coalesce(charge.cours, 0) AS course_count,
                        coalesce(titulariats.classes, 0) AS homeroom_count,
                        coalesce(charge.heures, 0) AS assigned_hours,
                        (SELECT c.weekly_hours FROM contracts c
                          WHERE c.tenant_id = t.tenant_id AND c.employee_id = t.employee_id
                            AND c.status = 'active'
                            AND daterange(c.start_date, c.end_date, '[]') @> $7::date
                          LIMIT 1) AS contract_hours
                 FROM teachers t
                 JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
                 LEFT JOIN employees e ON e.tenant_id = t.tenant_id AND e.id = t.employee_id
                 LEFT JOIN charge ON charge.teacher_id = t.id
                 LEFT JOIN titulariats ON titulariats.teacher_id = t.id
                 WHERE t.tenant_id = $1
             )
             SELECT ",
            $suite,
            " FROM enseignants
              WHERE ($2::uuid IS NULL OR id = $2)
                AND (status = $3 OR ($3::text IS NULL AND ($2::uuid IS NOT NULL OR status <> 'archived')))
                AND ($4::text IS NULL OR NOT EXISTS (
                     SELECT 1 FROM unnest(string_to_array($4, ' ')) AS mot
                      WHERE strpos(search_name, mot) = 0 AND strpos(lower(code), mot) = 0))
                AND ($5::boolean IS NULL OR assignable = $5)"
        )
    };
}

const LISTE: &str = concat!(
    enseignants!("*"),
    " ORDER BY
        CASE WHEN $10 = 'code' THEN code END ASC,
        CASE WHEN $10 = '-code' THEN code END DESC,
        CASE WHEN $10 = 'assigned_hours' THEN assigned_hours END ASC,
        CASE WHEN $10 = '-assigned_hours' THEN assigned_hours END DESC,
        CASE WHEN $10 = '-last_name' THEN search_name END DESC,
        search_name, id
      LIMIT $8 OFFSET $9"
);
const COMPTE: &str = enseignants!("count(*)");

/// `GET /staff/teachers`
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresEnseignants>,
    Filtres(pagination): Filtres<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &LECTURE).await?;
    let tri = filtres.sort.as_deref().unwrap_or("last_name");
    if !TRIS.contains(&tri) {
        return Err(ErreurApi::validation(vec!["sort : tri inconnu.".into()]));
    }
    let jour = aujourd_hui(&mut op).await?;
    let mots = recherche(filtres.q.as_deref());
    let total: i64 = sqlx::query_scalar(COMPTE)
        .bind(acteur.tenant_id())
        .bind(None::<Uuid>)
        .bind(&filtres.status)
        .bind(&mots)
        .bind(filtres.assignable)
        .bind(filtres.year_id)
        .bind(jour)
        .fetch_one(&mut *op)
        .await?;
    let lignes: Vec<LigneEnseignant> = sqlx::query_as(LISTE)
        .bind(acteur.tenant_id())
        .bind(None::<Uuid>)
        .bind(&filtres.status)
        .bind(&mots)
        .bind(filtres.assignable)
        .bind(filtres.year_id)
        .bind(jour)
        .bind(pagination.limite())
        .bind(pagination.decalage())
        .bind(tri)
        .fetch_all(&mut *op)
        .await?;
    op.valider().await?;
    let items: Vec<Value> = lignes.iter().map(LigneEnseignant::en_json).collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

/// Colonnes de tri de la liste (FR-API-003), `-` devant pour l'ordre inverse.
const TRIS: [&str; 6] = [
    "last_name",
    "-last_name",
    "code",
    "-code",
    "assigned_hours",
    "-assigned_hours",
];

/// Profil complet. Le compte et l'invitation en attente n'y figurent qu'avec
/// `user.read` pour tout l'établissement ; les coordonnées d'un enseignant sans fiche
/// d'employé, qui ne se lisent nulle part ailleurs, qu'avec `teacher.manage`.
pub async fn profil(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let jour = aujourd_hui(op).await?;
    let ligne: Option<LigneEnseignant> = sqlx::query_as(LISTE)
        .bind(tenant_id)
        .bind(id)
        .bind(None::<String>)
        .bind(None::<String>)
        .bind(None::<bool>)
        .bind(None::<Uuid>)
        .bind(jour)
        .bind(1_i64)
        .bind(0_i64)
        .bind("last_name")
        .fetch_optional(&mut **op)
        .await?;
    let ligne = ligne.ok_or_else(|| ErreurApi::introuvable("Enseignant introuvable."))?;
    let mut valeur = ligne.en_json();
    if partout(op, "user.read").await?
        && let Value::Object(compte) = comptes::etat_du_compte(op, ligne.personne.person_id).await?
        && let Some(valeur) = valeur.as_object_mut()
    {
        valeur.extend(compte);
    }
    if ligne.employee_id.is_none() && partout(op, "teacher.manage").await? {
        let (phone, email, address): (Option<String>, Option<String>, Option<String>) =
            sqlx::query_as(
                "SELECT phone, email, address FROM persons WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant_id)
            .bind(ligne.personne.person_id)
            .fetch_one(&mut **op)
            .await?;
        valeur["contact"] = json!({ "phone": phone, "email": email, "address": address });
    }
    Ok(valeur)
}

/// `GET /staff/teachers/{id}`
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &LECTURE).await?;
    let profil = profil(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(profil).into_response())
}

#[derive(Debug, Deserialize)]
pub struct NouvelEnseignant {
    employee_id: Option<Uuid>,
    person_id: Option<Uuid>,
    #[serde(flatten)]
    identite: SaisieIdentite,
    #[serde(flatten)]
    profil: SaisieProfil,
    #[serde(default)]
    allow_duplicate: bool,
}

/// `POST /staff/teachers` : depuis un employé, une personne connue, ou une
/// identité saisie (bénévole).
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<NouvelEnseignant>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "teacher.manage").await?;
    let mut controle = Controle::default();
    let profil_saisi = saisie.profil.valider(&mut controle, "");
    let tenant_id = acteur.tenant_id();

    let (person_id, employe) = if let Some(employe) = saisie.employee_id {
        controle.verifier()?;
        let trouve: (Uuid, String, String) = sqlx::query_as(
            "SELECT person_id, employee_number, status FROM employees
             WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(tenant_id)
        .bind(employe)
        .fetch_optional(&mut *op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Employé introuvable."))?;
        let (personne, numero, statut) = trouve;
        if !matches!(statut.as_str(), "active" | "on_leave") {
            return Err(ErreurApi::conflit(
                "EMPLOYEE_NOT_ACTIVE",
                "Cet employé n'est plus en activité.",
            ));
        }
        (personne, Some((employe, numero)))
    } else if let Some(personne) = saisie.person_id {
        controle.verifier()?;
        let jour = aujourd_hui(&mut op).await?;
        personnes::completer(&mut op, personne, &saisie.identite, jour).await?;
        let employe: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, employee_number FROM employees WHERE tenant_id = $1 AND person_id = $2",
        )
        .bind(tenant_id)
        .bind(personne)
        .fetch_optional(&mut *op)
        .await?;
        (personne, employe)
    } else {
        let jour = aujourd_hui(&mut op).await?;
        let identite = saisie.identite.valider(&mut controle, jour);
        controle.verifier()?;
        if !saisie.allow_duplicate {
            personnes::refuser_doublon(&mut op, &identite).await?;
        }
        (personnes::creer(&mut op, &identite).await?, None)
    };
    let id = enregistrer(
        &mut op,
        person_id,
        employe.as_ref().map(|(id, numero)| (*id, numero.as_str())),
        &profil_saisi,
    )
    .await?;
    let profil = profil(&mut op, id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(profil)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct ModificationEnseignant {
    #[serde(flatten)]
    profil: SaisieProfil,
    status: Option<String>,
    version: i64,
}

#[derive(sqlx::FromRow)]
struct Avant {
    code: String,
    teacher_type: String,
    qualifications: Option<String>,
    status: String,
    version: i64,
    employee_status: Option<String>,
    affectations: i64,
}

/// `PUT /staff/teachers/{id}`. Un profil ne se désactive qu'une fois ses
/// cours et ses classes confiés à quelqu'un d'autre.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<ModificationEnseignant>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "teacher.manage").await?;
    let avant: Avant = sqlx::query_as(
        "SELECT t.code, t.teacher_type, t.qualifications, t.status, t.version,
                e.status AS employee_status,
                (SELECT count(*) FROM teaching_assignments a
                  WHERE a.tenant_id = t.tenant_id AND a.teacher_id = t.id
                    AND a.status IN ('active', 'planned'))
                + (SELECT count(*) FROM homeroom_assignments h
                    WHERE h.tenant_id = t.tenant_id AND h.teacher_id = t.id
                      AND h.status IN ('active', 'planned'))
                + (SELECT count(*) FROM assignment_replacements r
                    WHERE r.tenant_id = t.tenant_id AND r.substitute_id = t.id
                      AND r.status = 'active'
                      AND r.end_date >= (SELECT (now() AT TIME ZONE timezone)::date
                                           FROM tenant_courant()))
                    AS affectations
         FROM teachers t
         LEFT JOIN employees e ON e.tenant_id = t.tenant_id AND e.id = t.employee_id
         WHERE t.tenant_id = $1 AND t.id = $2
         FOR UPDATE OF t",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Enseignant introuvable."))?;
    exiger_version(saisie.version, avant.version)?;

    let mut controle = Controle::default();
    let profil_saisi = saisie.profil.valider(&mut controle, "");
    let status = saisie.status.as_deref().unwrap_or(&avant.status);
    if !matches!(status, "active" | "inactive") && status != avant.status {
        controle.refuser("status", "Choisissez actif ou inactif.");
    }
    controle.verifier()?;
    let code = profil_saisi.code.as_deref().unwrap_or(&avant.code);
    if status != avant.status {
        if status == "inactive" && avant.affectations > 0 {
            return Err(conflit_champ(
                "TEACHER_HAS_ASSIGNMENTS",
                "status",
                "Confiez d'abord ses cours et ses classes à un autre enseignant.",
            ));
        }
        let en_activite = avant
            .employee_status
            .as_deref()
            .is_none_or(|statut| matches!(statut, "active" | "on_leave"));
        if status == "active" && !en_activite {
            return Err(conflit_champ(
                "EMPLOYEE_NOT_ACTIVE",
                "status",
                "Cet employé n'est pas en activité : changez d'abord son statut.",
            ));
        }
    }
    sqlx::query(
        "UPDATE teachers SET code = $3, teacher_type = $4, qualifications = $5, status = $6,
                version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(code)
    .bind(&profil_saisi.teacher_type)
    .bind(&profil_saisi.qualifications)
    .bind(status)
    .execute(&mut *op)
    .await
    .map_err(|erreur| ErreurApi::contrainte(erreur, &CODE_PRIS))?;
    op.auditer(
        "teacher.saved",
        "teacher",
        Some(id),
        Some(&json!({
            "code": avant.code,
            "teacher_type": avant.teacher_type,
            "qualifications": avant.qualifications,
            "status": avant.status,
        })),
        Some(&json!({
            "code": code,
            "teacher_type": profil_saisi.teacher_type,
            "qualifications": profil_saisi.qualifications,
            "status": status,
        })),
    )
    .await?;
    let profil = profil(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(profil).into_response())
}
