//! Membres du personnel : liste, fiche, création et modification (US-08-01).
//!
//! Un employé n'a pas forcément de compte. La `version` exposée additionne
//! celles de l'employé et de la personne : toutes deux ne font que croître,
//! une modification de l'une ou de l'autre périme donc la fiche lue.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::commun::{
    Controle, Filtres, Identifiant, Personne, aujourd_hui, conflit_champ, exiger_partout,
    exiger_version, jour, partout, recherche, regle_champ,
};
use crate::contrats::{self, SaisieContrat};
use crate::enseignants::{self, SaisieProfil};
use crate::personnes::{self, SaisieIdentite};
use crate::{acces, comptes};

pub const STATUTS: [&str; 5] = ["active", "on_leave", "suspended", "terminated", "archived"];

#[derive(Debug, Deserialize)]
pub struct FiltresListe {
    q: Option<String>,
    status: Option<String>,
    function: Option<String>,
    sort: Option<String>,
}

#[derive(sqlx::FromRow)]
struct LigneListe {
    id: Uuid,
    employee_number: String,
    function_title: String,
    hire_date: NaiveDate,
    status: String,
    #[sqlx(flatten)]
    personne: Personne,
    phone: Option<String>,
    has_account: bool,
    teacher_id: Option<Uuid>,
    contract_id: Option<Uuid>,
    contract_type: Option<String>,
    contract_status: Option<String>,
    contract_start: Option<NaiveDate>,
    contract_end: Option<NaiveDate>,
}

impl LigneListe {
    fn en_json(&self, contrats_visibles: bool, aujourd_hui: NaiveDate) -> Value {
        let mut valeur = json!({
            "id": self.id,
            "employee_number": self.employee_number,
            "person": self.personne.en_json(),
            "display_name": self.personne.affiche(),
            "function_title": self.function_title,
            "hire_date": self.hire_date,
            "status": self.status,
            "phone": self.phone,
            "has_account": self.has_account,
            "teacher_id": self.teacher_id,
        });
        if contrats_visibles {
            valeur["contract"] =
                match (self.contract_id, &self.contract_status, self.contract_start) {
                    (Some(id), Some(statut), Some(debut)) => json!({
                        "id": id,
                        "contract_type": self.contract_type,
                        "start_date": debut,
                        "end_date": self.contract_end,
                        "state": contrats::situation(statut, debut, self.contract_end, aujourd_hui),
                    }),
                    _ => Value::Null,
                };
        }
        valeur
    }
}

macro_rules! filtre_liste {
    () => {
        " WHERE e.tenant_id = $1
            AND (e.status = $2 OR ($2::text IS NULL AND e.status <> 'archived'))
            AND ($3::text IS NULL OR e.function_title = $3)
            AND ($4::text IS NULL OR strpos(lower(e.employee_number), $5) > 0
                 OR NOT EXISTS (SELECT 1 FROM unnest(string_to_array($4, ' ')) AS mot
                                 WHERE strpos(p.search_name, mot) = 0))"
    };
}

const LISTE: &str = concat!(
    "SELECT e.id, e.employee_number, e.function_title, e.hire_date, e.status,
            p.id AS person_id, p.last_name, p.middle_name, p.first_name, p.phone,
            p.user_id IS NOT NULL AS has_account, t.id AS teacher_id,
            c.id AS contract_id, c.type_name AS contract_type, c.status AS contract_status,
            c.start_date AS contract_start, c.end_date AS contract_end
     FROM employees e
     JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
     LEFT JOIN teachers t ON t.tenant_id = e.tenant_id AND t.person_id = e.person_id
     LEFT JOIN LATERAL (
         SELECT k.id, k.status, k.start_date, k.end_date, y.name AS type_name
         FROM contracts k
         JOIN contract_types y ON y.tenant_id = k.tenant_id AND y.id = k.contract_type_id
         WHERE k.tenant_id = e.tenant_id AND k.employee_id = e.id
           AND k.status IN ('active', 'suspended')
         ORDER BY daterange(k.start_date, k.end_date, '[]') @> $6::date DESC, k.start_date DESC
         LIMIT 1
     ) c ON true",
    filtre_liste!(),
    " ORDER BY
         CASE WHEN $7 = 'hire_date' THEN e.hire_date END ASC,
         CASE WHEN $7 = '-hire_date' THEN e.hire_date END DESC,
         CASE WHEN $7 = 'function_title' THEN e.function_title END ASC,
         CASE WHEN $7 = '-function_title' THEN e.function_title END DESC,
         CASE WHEN $7 = '-last_name' THEN p.search_name END DESC,
         p.search_name, e.id
       LIMIT $8 OFFSET $9"
);

const COMPTE: &str = concat!(
    "SELECT count(*) FROM employees e
     JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id",
    filtre_liste!()
);

/// `GET /staff/employees` : les archivés n'apparaissent que sur demande.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresListe>,
    Filtres(pagination): Filtres<Pagination>,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "employee.read").await?;
    if filtres
        .status
        .as_deref()
        .is_some_and(|statut| !STATUTS.contains(&statut))
    {
        return Err(ErreurApi::validation(vec![
            "status : statut inconnu.".into(),
        ]));
    }
    let mots = recherche(filtres.q.as_deref());
    let numero = filtres.q.as_deref().map(|q| q.trim().to_lowercase());
    let jour = aujourd_hui(&mut op).await?;
    let total: i64 = sqlx::query_scalar(COMPTE)
        .bind(acteur.tenant_id())
        .bind(&filtres.status)
        .bind(&filtres.function)
        .bind(&mots)
        .bind(&numero)
        .fetch_one(&mut *op)
        .await?;
    let lignes: Vec<LigneListe> = sqlx::query_as(LISTE)
        .bind(acteur.tenant_id())
        .bind(&filtres.status)
        .bind(&filtres.function)
        .bind(&mots)
        .bind(&numero)
        .bind(jour)
        .bind(filtres.sort.as_deref().unwrap_or("last_name"))
        .bind(pagination.limite())
        .bind(pagination.decalage())
        .fetch_all(&mut *op)
        .await?;
    let contrats_visibles = partout(&mut op, "contract.read").await?;
    op.valider().await?;
    let items: Vec<Value> = lignes
        .iter()
        .map(|ligne| ligne.en_json(contrats_visibles, jour))
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

/// `GET /staff/functions` : fonctions déjà utilisées, pour le filtre et la
/// saisie assistée.
pub async fn lister_fonctions(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "employee.read").await?;
    let fonctions: Vec<(String, i64)> = sqlx::query_as(
        "SELECT function_title, count(*) FROM employees
         WHERE tenant_id = $1 AND status <> 'archived'
         GROUP BY function_title ORDER BY lower(function_title)",
    )
    .bind(acteur.tenant_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = fonctions
        .iter()
        .map(|(name, count)| json!({ "name": name, "count": count }))
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(sqlx::FromRow)]
struct LigneFiche {
    id: Uuid,
    employee_number: String,
    function_title: String,
    hire_date: NaiveDate,
    end_date: Option<NaiveDate>,
    status: String,
    status_reason: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    #[sqlx(flatten)]
    personne: Personne,
    gender: Option<String>,
    birth_date: Option<NaiveDate>,
    birth_place: Option<String>,
    nationality: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    address: Option<String>,
    has_account: bool,
    is_guardian: bool,
    teacher_id: Option<Uuid>,
    teacher_code: Option<String>,
    teacher_type: Option<String>,
    teacher_qualifications: Option<String>,
    teacher_status: Option<String>,
    teacher_version: Option<i64>,
}

/// Fiche complète. État civil, contrat et compte n'y figurent que selon les
/// droits de l'acteur ; un montant exige `salary.read`.
pub async fn fiche(op: &mut Operation<'_>, id: Uuid) -> Result<Value, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let ligne: LigneFiche = sqlx::query_as(
        "SELECT e.id, e.employee_number, e.function_title, e.hire_date, e.end_date, e.status,
                e.status_reason, e.version + p.version AS version, e.created_at,
                greatest(e.updated_at, p.updated_at) AS updated_at,
                p.id AS person_id, p.last_name, p.middle_name, p.first_name, p.gender,
                p.birth_date, p.birth_place, p.nationality, p.phone, p.email, p.address,
                p.user_id IS NOT NULL AS has_account,
                EXISTS (SELECT 1 FROM guardians g
                         WHERE g.tenant_id = p.tenant_id AND g.person_id = p.id
                           AND g.status = 'active') AS is_guardian,
                t.id AS teacher_id, t.code AS teacher_code, t.teacher_type,
                t.qualifications AS teacher_qualifications, t.status AS teacher_status,
                t.version AS teacher_version
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         LEFT JOIN teachers t ON t.tenant_id = e.tenant_id AND t.person_id = e.person_id
         WHERE e.tenant_id = $1 AND e.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Employé introuvable."))?;

    let mut valeur = json!({
        "id": ligne.id,
        "employee_number": ligne.employee_number,
        "person": ligne.personne.en_json(),
        "display_name": ligne.personne.affiche(),
        "phone": ligne.phone,
        "email": ligne.email,
        "function_title": ligne.function_title,
        "hire_date": ligne.hire_date,
        "end_date": ligne.end_date,
        "status": ligne.status,
        "has_account": ligne.has_account,
        "is_guardian": ligne.is_guardian,
        "teacher": ligne.teacher_id.map(|teacher_id| json!({
            "id": teacher_id,
            "code": ligne.teacher_code,
            "teacher_type": ligne.teacher_type,
            "qualifications": ligne.teacher_qualifications,
            "status": ligne.teacher_status,
            "version": ligne.teacher_version,
        })),
        "version": ligne.version,
        "created_at": ligne.created_at,
        "updated_at": ligne.updated_at,
    });
    // État civil, adresse et motif d'un changement de statut ne regardent que
    // qui gère le personnel : `employee.read` sert aussi à la bibliothèque.
    let mut dossier = false;
    for permission in ["employee.update", "employee.archive", "contract.read"] {
        dossier = dossier || partout(op, permission).await?;
    }
    if dossier {
        valeur["gender"] = json!(ligne.gender);
        valeur["birth_date"] = json!(ligne.birth_date);
        valeur["birth_place"] = json!(ligne.birth_place);
        valeur["nationality"] = json!(ligne.nationality);
        valeur["address"] = json!(ligne.address);
        valeur["status_reason"] = json!(ligne.status_reason);
    }
    if partout(op, "user.read").await? {
        let compte = acces::compte_de(op, ligne.personne.person_id).await?;
        valeur["account"] = compte.map_or(Value::Null, |compte| {
            json!({
                "user_id": compte.user_id,
                "email": compte.email,
                "status": compte.statut,
                "active_sessions": compte.sessions,
            })
        });
    }
    if partout(op, "contract.read").await? {
        valeur["current_contract"] = contrats::courant(op, id).await?.unwrap_or(Value::Null);
    }
    Ok(valeur)
}

/// `GET /staff/employees/{id}`
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir_etablissement(&etat, "employee.read").await?;
    let fiche = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(fiche).into_response())
}

#[derive(Debug, Deserialize)]
pub struct NouvelEmploye {
    /// Personne déjà connue (parent d'élève, enseignant bénévole).
    person_id: Option<Uuid>,
    #[serde(flatten)]
    identite: SaisieIdentite,
    employee_number: Option<String>,
    function_title: Option<String>,
    hire_date: Option<NaiveDate>,
    teacher: Option<SaisieProfil>,
    contract: Option<SaisieContrat>,
    /// Compte existant de l'établissement à rattacher.
    user_id: Option<Uuid>,
    /// L'utilisateur confirme qu'il s'agit d'un homonyme.
    #[serde(default)]
    allow_duplicate: bool,
}

/// `POST /staff/employees` : employé, et si demandé profil enseignant,
/// contrat et compte, en une transaction.
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<NouvelEmploye>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "employee.create")
        .await?;
    if saisie.teacher.is_some() {
        exiger_partout(&mut op, "teacher.manage").await?;
    }
    if let Some(contrat) = &saisie.contract {
        contrat.exiger_droits(&mut op).await?;
    }
    if saisie.user_id.is_some() {
        exiger_partout(&mut op, "user.read").await?;
    }
    let jour_courant = aujourd_hui(&mut op).await?;

    let mut controle = Controle::default();
    let identite = match saisie.person_id {
        Some(_) => None,
        None => Some(saisie.identite.valider(&mut controle, jour_courant)),
    };
    let function_title = controle.requis(
        "function_title",
        saisie.function_title.as_deref(),
        120,
        "Indiquez la fonction.",
    );
    let hire_date = controle.present(
        "hire_date",
        saisie.hire_date,
        "Indiquez la date d'embauche.",
    );
    if let (Some(embauche), Some(naissance)) = (
        hire_date,
        identite.as_ref().and_then(|identite| identite.birth_date),
    ) && embauche <= naissance
    {
        controle.refuser("hire_date", "L'embauche suit la date de naissance.");
    }
    let numero_saisi = controle.code("employee_number", saisie.employee_number.as_deref());
    let profil = saisie
        .teacher
        .as_ref()
        .map(|profil| profil.valider(&mut controle, "teacher."));
    let contrat = saisie
        .contract
        .as_ref()
        .and_then(|contrat| contrat.valider(&mut controle, "contract.", hire_date));
    controle.verifier()?;
    let hire_date = hire_date.unwrap_or(jour_courant);

    let person_id = match (saisie.person_id, &identite) {
        (Some(personne), _) => {
            personnes::completer(&mut op, personne, &saisie.identite, jour_courant).await?;
            refuser_deja_employe(&mut op, personne).await?;
            personne
        }
        (None, Some(identite)) => {
            if !saisie.allow_duplicate {
                personnes::refuser_doublon(&mut op, identite).await?;
            }
            personnes::creer(&mut op, identite).await?
        }
        (None, None) => return Err(ErreurApi::introuvable("Personne introuvable.")),
    };
    let employee_number = match numero_saisi {
        Some(numero) => {
            if numero_pris(&mut op, &numero).await? {
                return Err(conflit_champ(
                    "EMPLOYEE_NUMBER_TAKEN",
                    "employee_number",
                    "Ce numéro est déjà attribué.",
                ));
            }
            numero
        }
        None => numero_libre(&mut op, jour_courant.year()).await?,
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO employees (id, tenant_id, person_id, employee_number, function_title, hire_date)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(person_id)
    .bind(&employee_number)
    .bind(&function_title)
    .bind(hire_date)
    .execute(&mut *op)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[
                (
                    "employees_person_unique",
                    "EMPLOYEE_EXISTS",
                    "Cette personne a déjà une fiche d'employé.",
                ),
                (
                    "employees_number_unique",
                    "EMPLOYEE_NUMBER_TAKEN",
                    "Ce numéro d'employé est déjà attribué.",
                ),
            ],
        )
    })?;
    let nom: Personne = sqlx::query_as(
        "SELECT id AS person_id, last_name, middle_name, first_name FROM persons
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(person_id)
    .fetch_one(&mut *op)
    .await?;
    op.auditer(
        "employee.created",
        "employee",
        Some(id),
        None,
        Some(&json!({
            "employee_number": employee_number,
            "display_name": nom.affiche(),
            "function_title": function_title,
            "hire_date": hire_date,
            "existing_person": saisie.person_id.is_some(),
        })),
    )
    .await?;

    if let Some(profil) = &profil {
        enseignants::enregistrer(&mut op, person_id, Some((id, &employee_number)), profil).await?;
    } else {
        // Un enseignant bénévole qui devient salarié garde son profil.
        enseignants::relier_employe(&mut op, person_id, id).await?;
    }
    if let Some(contrat) = &contrat {
        contrats::inserer(&mut op, id, contrat).await?;
    }
    if let Some(compte) = saisie.user_id {
        comptes::rattacher_compte(&mut op, person_id, compte).await?;
    }
    let fiche = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(fiche)).into_response())
}

async fn refuser_deja_employe(op: &mut Operation<'_>, personne: Uuid) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let existant: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM employees WHERE tenant_id = $1 AND person_id = $2")
            .bind(tenant_id)
            .bind(personne)
            .fetch_optional(&mut **op)
            .await?;
    match existant {
        None => Ok(()),
        Some(employe) => Err(ErreurApi::conflit(
            "EMPLOYEE_EXISTS",
            "Cette personne a déjà une fiche d'employé.",
        )
        .avec_donnees(json!({ "employee_id": employe }))),
    }
}

async fn numero_pris(op: &mut Operation<'_>, numero: &str) -> Result<bool, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employees WHERE tenant_id = $1 AND employee_number = $2)",
    )
    .bind(tenant_id)
    .bind(numero)
    .fetch_one(&mut **op)
    .await?)
}

/// Numéro suivant de la séquence ; saute ceux qu'un registre antérieur a déjà
/// attribués à la main.
async fn numero_libre(op: &mut Operation<'_>, annee: i32) -> Result<String, ErreurApi> {
    for _ in 0..200 {
        let numero = op.numero("employee", annee).await?;
        if !numero_pris(op, &numero).await? {
            return Ok(numero);
        }
    }
    Err(conflit_champ(
        "EMPLOYEE_NUMBER_TAKEN",
        "employee_number",
        "La numérotation automatique est occupée. Saisissez un numéro.",
    ))
}

#[derive(Debug, Deserialize)]
pub struct ModificationEmploye {
    #[serde(flatten)]
    identite: SaisieIdentite,
    /// Absent : le numéro ne change pas.
    employee_number: Option<String>,
    function_title: Option<String>,
    hire_date: Option<NaiveDate>,
    version: i64,
}

#[derive(sqlx::FromRow)]
struct Avant {
    person_id: Uuid,
    employee_number: String,
    status: String,
    function_title: String,
    hire_date: NaiveDate,
    version: i64,
    last_name: String,
    middle_name: Option<String>,
    first_name: String,
    gender: Option<String>,
    birth_date: Option<NaiveDate>,
    birth_place: Option<String>,
    nationality: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    premier_contrat: Option<NaiveDate>,
}

/// `PUT /staff/employees/{id}` : identité, coordonnées, numéro, fonction, embauche. Les
/// fiches de paie déjà émises gardent le numéro qu'elles portaient.
pub async fn modifier(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<ModificationEmploye>,
) -> Resultat {
    let mut op = acteur
        .ouvrir_etablissement(&etat, "employee.update")
        .await?;
    let avant: Avant = sqlx::query_as(
        "SELECT e.person_id, e.employee_number, e.status, e.function_title, e.hire_date,
                e.version + p.version AS version,
                p.last_name, p.middle_name, p.first_name, p.gender, p.birth_date, p.birth_place,
                p.nationality, p.phone, p.email,
                (SELECT min(c.start_date) FROM contracts c
                  WHERE c.tenant_id = e.tenant_id AND c.employee_id = e.id) AS premier_contrat
         FROM employees e
         JOIN persons p ON p.tenant_id = e.tenant_id AND p.id = e.person_id
         WHERE e.tenant_id = $1 AND e.id = $2
         FOR UPDATE OF e, p",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Employé introuvable."))?;
    exiger_version(saisie.version, avant.version)?;
    if avant.status == "archived" {
        return Err(ErreurApi::conflit(
            "EMPLOYEE_ARCHIVED",
            "Une fiche archivée ne se modifie pas. Restaurez-la d'abord.",
        ));
    }

    let jour_courant = aujourd_hui(&mut op).await?;
    let mut controle = Controle::default();
    let identite = saisie.identite.valider(&mut controle, jour_courant);
    let function_title = controle.requis(
        "function_title",
        saisie.function_title.as_deref(),
        120,
        "Indiquez la fonction.",
    );
    let hire_date = controle.present(
        "hire_date",
        saisie.hire_date,
        "Indiquez la date d'embauche.",
    );
    if let (Some(embauche), Some(naissance)) = (hire_date, identite.birth_date)
        && embauche <= naissance
    {
        controle.refuser("hire_date", "L'embauche suit la date de naissance.");
    }
    let employee_number = controle
        .code("employee_number", saisie.employee_number.as_deref())
        .unwrap_or_else(|| avant.employee_number.clone());
    controle.verifier()?;
    if employee_number != avant.employee_number && numero_pris(&mut op, &employee_number).await? {
        return Err(conflit_champ(
            "EMPLOYEE_NUMBER_TAKEN",
            "employee_number",
            "Ce numéro est déjà attribué.",
        ));
    }
    let hire_date = hire_date.unwrap_or(avant.hire_date);
    if let Some(debut) = avant.premier_contrat
        && hire_date > debut
    {
        return Err(regle_champ(
            "HIRE_DATE_AFTER_CONTRACT",
            "hire_date",
            format!("Un contrat commence le {}, avant cette date.", jour(debut)),
        ));
    }

    personnes::remplacer(&mut op, avant.person_id, &identite).await?;
    sqlx::query(
        "UPDATE employees SET function_title = $3, hire_date = $4, employee_number = $5,
                version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(&function_title)
    .bind(hire_date)
    .bind(&employee_number)
    .execute(&mut *op)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[(
                "employees_number_unique",
                "EMPLOYEE_NUMBER_TAKEN",
                "Ce numéro vient d'être attribué.",
            )],
        )
    })?;
    let mut apres = identite.pour_audit();
    apres["employee_number"] = json!(employee_number);
    apres["function_title"] = json!(function_title);
    apres["hire_date"] = json!(hire_date);
    op.auditer(
        "employee.updated",
        "employee",
        Some(id),
        Some(&json!({
            "last_name": avant.last_name,
            "middle_name": avant.middle_name,
            "first_name": avant.first_name,
            "employee_number": avant.employee_number,
            "gender": avant.gender,
            "birth_date": avant.birth_date,
            "birth_place": avant.birth_place,
            "nationality": avant.nationality,
            "phone": avant.phone,
            "email": avant.email,
            "function_title": avant.function_title,
            "hire_date": avant.hire_date,
        })),
        Some(&apres),
    )
    .await?;
    let fiche = fiche(&mut op, id).await?;
    op.valider().await?;
    Ok(Json(fiche).into_response())
}
