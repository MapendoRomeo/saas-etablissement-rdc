//! Remplacer un enseignant pour quelques jours ou quelques semaines (FR-TCH-005,
//! FR-TTB-006, BR-TCH-04). L'affectation d'origine n'est pas touchée : pendant ces
//! dates, le remplaçant tient le cours ou la classe et la personne remplacée en garde
//! la lecture ; le lendemain, tout lui revient sans que personne n'ait rien à faire.
//!
//! La règle des dates est en base (`remplacements_en_vigueur`) et le droit d'accès
//! dans `socle::perimetre`. Ici, on crée, on arrête et on raconte.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{Days, NaiveDate};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{
    Acteur, AppState, Corps, ErreurApi, Operation, Pagination, PaginationLarge, Resultat, page,
};
use uuid::Uuid;

use crate::affectations::{GESTION, Portee, enseignant_affectable, niveau_adapte};
use crate::annees::{self, Annee};
use crate::avis;
use crate::commun::{Auteurs, Controle, Filtres, Identifiant, aujourd_hui, jour, regle_champ};
use crate::enseignants::LECTURE;
use crate::simultanes;

/// Un enseignant du secondaire a rarement plus de vingt cours : au-delà, c'est une erreur.
const MAX_OBJETS: usize = 100;

/// Cours et classes cités dans un avis ; au-delà, un nombre suffit.
const CITES: usize = 5;

/// Remplacement, avec les noms à montrer.
#[derive(Debug, sqlx::FromRow)]
pub struct Ligne {
    pub id: Uuid,
    year_name: String,
    academic_year_id: Uuid,
    pub class_id: Uuid,
    class_name: String,
    pub class_subject_id: Option<Uuid>,
    pub subject_id: Option<Uuid>,
    subject_name: Option<String>,
    pub replaced_id: Uuid,
    replaced_person: Uuid,
    replaced_name: String,
    pub substitute_id: Uuid,
    substitute_person: Uuid,
    substitute_name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    reason: String,
    status: String,
    stopped_at: Option<chrono::DateTime<chrono::Utc>>,
    created_by: Uuid,
}

impl Ligne {
    /// « Mathématiques, 1re A », ou la classe pour un titulaire.
    fn objet(&self) -> String {
        objet(self.subject_name.as_deref(), &self.class_name)
    }

    fn etat(&self, aujourd_hui: NaiveDate) -> &'static str {
        if self.status == "cancelled" {
            "cancelled"
        } else if self.end_date < aujourd_hui {
            "past"
        } else if self.start_date > aujourd_hui {
            "upcoming"
        } else {
            "current"
        }
    }

    pub fn en_json(&self, aujourd_hui: NaiveDate) -> Value {
        json!({
            "id": self.id,
            "year": { "id": self.academic_year_id, "name": self.year_name },
            "class": { "id": self.class_id, "display_name": self.class_name },
            "class_subject_id": self.class_subject_id,
            "subject": self.subject_id.map(|id| json!({ "id": id, "name": self.subject_name })),
            "replaced": { "id": self.replaced_id, "display_name": self.replaced_name },
            "substitute": { "id": self.substitute_id, "display_name": self.substitute_name },
            "start_date": self.start_date,
            "end_date": self.end_date,
            "state": self.etat(aujourd_hui),
            "stopped_at": self.stopped_at,
        })
    }

    /// Ce que l'audit retient.
    fn pour_audit(&self) -> Value {
        json!({
            "class": self.class_name,
            "subject": self.subject_name,
            "replaced": self.replaced_name,
            "substitute": self.substitute_name,
            "start_date": self.start_date,
            "end_date": self.end_date,
            "reason": self.reason,
            "status": self.status,
        })
    }
}

fn objet(matiere: Option<&str>, classe: &str) -> String {
    match matiere {
        Some(matiere) => format!("{matiere}, {classe}"),
        None => format!("titulaire de {classe}"),
    }
}

/// « le 12/01/2027 », ou « du 12/01/2027 au 20/01/2027 ».
fn periode(debut: NaiveDate, fin: NaiveDate) -> String {
    if debut == fin {
        format!("le {}", jour(debut))
    } else {
        format!("du {} au {}", jour(debut), jour(fin))
    }
}

fn enumerer(objets: &[String]) -> String {
    let mut texte = objets
        .iter()
        .take(CITES)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ; ");
    if objets.len() > CITES {
        texte.push_str(&format!(" ; et {} autres", objets.len() - CITES));
    }
    texte
}

// $1 établissement, $2 remplacement, $3 année, $4 classe, $5 enseignant (remplacé ou
// remplaçant), $6 et $7 classes visibles, $8 état (`open`, `past`, `all`), $9 aujourd'hui.
macro_rules! remplacements {
    ($colonnes:literal, $suite:literal) => {
        concat!(
            "SELECT ",
            $colonnes,
            " FROM assignment_replacements r
              JOIN academic_years y ON y.tenant_id = r.tenant_id AND y.id = r.academic_year_id
              JOIN classes c ON c.tenant_id = r.tenant_id AND c.id = r.class_id
              LEFT JOIN class_subjects k
                ON k.tenant_id = r.tenant_id AND k.id = r.class_subject_id
              LEFT JOIN subject_offerings o
                ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
              LEFT JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
              JOIN teachers t ON t.tenant_id = r.tenant_id AND t.id = r.replaced_id
              JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
              JOIN teachers u ON u.tenant_id = r.tenant_id AND u.id = r.substitute_id
              JOIN persons q ON q.tenant_id = u.tenant_id AND q.id = u.person_id
              WHERE r.tenant_id = $1
                AND ($2::uuid IS NULL OR r.id = $2)
                AND ($3::uuid IS NULL OR r.academic_year_id = $3)
                AND ($4::uuid IS NULL OR r.class_id = $4)
                AND ($5::uuid IS NULL OR $5 IN (r.replaced_id, r.substitute_id))
                AND ($6::boolean OR r.class_id = ANY($7::uuid[]))
                AND CASE $8::text
                        WHEN 'open' THEN r.status = 'active' AND r.end_date >= $9::date
                        WHEN 'past' THEN r.status = 'cancelled' OR r.end_date < $9::date
                        ELSE true END ",
            $suite
        )
    };
}

const PAGE: &str = remplacements!(
    "r.id, y.name AS year_name, r.academic_year_id, r.class_id, c.display_name AS class_name,
     r.class_subject_id, s.id AS subject_id, s.name AS subject_name,
     r.replaced_id, p.id AS replaced_person,
     concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name) AS replaced_name,
     r.substitute_id, q.id AS substitute_person,
     concat_ws(' ', q.last_name, nullif(q.middle_name, ''), q.first_name) AS substitute_name,
     r.start_date, r.end_date, r.reason, r.status, r.stopped_at, r.created_by",
    "ORDER BY r.start_date DESC, c.display_name, s.name NULLS FIRST, r.id LIMIT $10 OFFSET $11"
);
const TOTAL: &str = remplacements!("count(*)", "");

/// Ce que cherche une lecture.
#[derive(Debug, Default)]
pub struct Critere<'a> {
    pub id: Option<Uuid>,
    pub annee: Option<Uuid>,
    pub classe: Option<Uuid>,
    pub enseignant: Option<Uuid>,
    /// Classes visibles ; `None` : toutes.
    pub visibles: Option<&'a [Uuid]>,
    /// `open` : en cours ou à venir ; `past` ; vide : tous.
    pub etat: &'static str,
}

pub async fn chercher(
    op: &mut Operation<'_>,
    critere: &Critere<'_>,
    aujourd_hui: NaiveDate,
    (limite, decalage): (i64, i64),
) -> Result<Vec<Ligne>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(PAGE)
        .bind(tenant_id)
        .bind(critere.id)
        .bind(critere.annee)
        .bind(critere.classe)
        .bind(critere.enseignant)
        .bind(critere.visibles.is_none())
        .bind(critere.visibles.unwrap_or_default())
        .bind(critere.etat)
        .bind(aujourd_hui)
        .bind(limite)
        .bind(decalage)
        .fetch_all(&mut **op)
        .await?)
}

/// Remplacements en cours ou à venir qui répondent au critère.
pub async fn ouverts(
    op: &mut Operation<'_>,
    critere: Critere<'_>,
    aujourd_hui: NaiveDate,
) -> Result<Vec<Ligne>, ErreurApi> {
    let critere = Critere {
        etat: "open",
        ..critere
    };
    chercher(op, &critere, aujourd_hui, (i64::MAX, 0)).await
}

/// Remplacements ouverts qui concernent un employé : ceux qu'il assure, et ceux où on
/// le remplace.
pub struct DeLEmploye {
    pub assures: Vec<Ligne>,
    pub subis: Vec<Ligne>,
}

pub async fn de_l_employe(
    op: &mut Operation<'_>,
    employe: Uuid,
    aujourd_hui: NaiveDate,
) -> Result<DeLEmploye, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let profil: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM teachers WHERE tenant_id = $1 AND employee_id = $2")
            .bind(tenant_id)
            .bind(employe)
            .fetch_optional(&mut **op)
            .await?;
    let Some(profil) = profil else {
        return Ok(DeLEmploye {
            assures: Vec::new(),
            subis: Vec::new(),
        });
    };
    let critere = Critere {
        enseignant: Some(profil),
        ..Critere::default()
    };
    let (assures, subis) = ouverts(op, critere, aujourd_hui)
        .await?
        .into_iter()
        .partition(|ligne| ligne.substitute_id == profil);
    Ok(DeLEmploye { assures, subis })
}

#[derive(Debug, Deserialize)]
pub struct FiltresRemplacements {
    year_id: Option<Uuid>,
    class_id: Option<Uuid>,
    /// Remplacé ou remplaçant.
    teacher_id: Option<Uuid>,
    /// `open` par défaut : en cours et à venir ; `past` ; `all`.
    state: Option<String>,
}

/// `GET /staff/replacements`
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresRemplacements>,
    Filtres(pagination): Filtres<PaginationLarge>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &LECTURE).await?;
    let etat = match filtres.state.as_deref() {
        None | Some("open") => "open",
        Some("past") => "past",
        Some("all") => "",
        Some(_) => {
            return Err(ErreurApi::validation(vec!["state : état inconnu.".into()]));
        }
    };
    let pagination = Pagination::from(pagination);
    let portee = Portee::charger(&mut op).await?;
    let visibles = portee.classes_lisibles();
    let critere = Critere {
        id: None,
        annee: filtres.year_id,
        classe: filtres.class_id,
        enseignant: filtres.teacher_id,
        visibles: visibles.as_deref(),
        etat,
    };
    let jour = aujourd_hui(&mut op).await?;
    let total: i64 = sqlx::query_scalar(TOTAL)
        .bind(acteur.tenant_id())
        .bind(critere.id)
        .bind(critere.annee)
        .bind(critere.classe)
        .bind(critere.enseignant)
        .bind(critere.visibles.is_none())
        .bind(critere.visibles.unwrap_or_default())
        .bind(critere.etat)
        .bind(jour)
        .fetch_one(&mut *op)
        .await?;
    let bornes = (pagination.limite(), pagination.decalage());
    let lignes = chercher(&mut op, &critere, jour, bornes).await?;
    let comptes: Vec<Uuid> = lignes.iter().map(|ligne| ligne.created_by).collect();
    let auteurs = Auteurs::charger(&mut op, &comptes).await?;
    op.valider().await?;
    let items: Vec<Value> = lignes
        .iter()
        .map(|ligne| {
            let geree = portee.gere(ligne.class_id);
            let mut valeur = ligne.en_json(jour);
            // Un motif peut toucher à la santé : le lire demande de gérer cette classe, pas
            // seulement de consulter les enseignants.
            if geree {
                valeur["reason"] = json!(ligne.reason);
            }
            valeur["created_by"] = auteurs.en_json(ligne.created_by);
            valeur["editable"] = json!(geree && matches!(ligne.etat(jour), "current" | "upcoming"));
            valeur
        })
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct NouveauRemplacement {
    substitute_id: Option<Uuid>,
    start_date: Option<NaiveDate>,
    /// Dernier jour, compris. Absent : un seul jour.
    end_date: Option<NaiveDate>,
    reason: Option<String>,
    /// Cours de classe confiés au remplaçant.
    #[serde(default)]
    courses: Vec<Uuid>,
    /// Classes dont le titulaire est remplacé.
    #[serde(default)]
    homerooms: Vec<Uuid>,
}

/// Cours ou classe à confier, verrouillé jusqu'à la fin de l'écriture.
#[derive(sqlx::FromRow)]
struct Cible {
    class_id: Uuid,
    class_name: String,
    class_status: String,
    academic_year_id: Uuid,
    level_code: String,
    class_subject_id: Option<Uuid>,
    subject_name: Option<String>,
    active: bool,
}

impl Cible {
    fn objet(&self) -> String {
        objet(self.subject_name.as_deref(), &self.class_name)
    }
}

/// Personne affectée le premier jour du remplacement.
#[derive(sqlx::FromRow)]
struct EnPlace {
    teacher_id: Uuid,
    nom: String,
    end_date: Option<NaiveDate>,
    /// Un changement d'enseignant prévu pendant le remplacement.
    suite: Option<NaiveDate>,
}

/// Cours et classes visés, dans un ordre fixe : deux écritures simultanées se suivent.
async fn cibles(
    op: &mut Operation<'_>,
    cours: &[Uuid],
    classes: &[Uuid],
) -> Result<Vec<Cible>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    // L'année d'abord, comme toute écriture d'affectation : elle ne se clôt pas entre-temps.
    sqlx::query(
        "SELECT 1 FROM academic_years y
         WHERE y.tenant_id = $1 AND y.id IN (
             SELECT c.academic_year_id FROM classes c
             WHERE c.tenant_id = $1 AND (c.id = ANY($3) OR c.id IN (
                 SELECT k.class_id FROM class_subjects k
                 WHERE k.tenant_id = $1 AND k.id = ANY($2))))
         ORDER BY y.id FOR SHARE",
    )
    .bind(tenant_id)
    .bind(cours)
    .bind(classes)
    .execute(&mut **op)
    .await?;
    let mut cibles: Vec<Cible> = sqlx::query_as(
        "SELECT c.id AS class_id, c.display_name AS class_name, c.status AS class_status,
                c.academic_year_id, l.level_code, NULL::uuid AS class_subject_id,
                NULL::text AS subject_name, true AS active
         FROM classes c
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         WHERE c.tenant_id = $1 AND c.id = ANY($2)
         ORDER BY c.id FOR NO KEY UPDATE OF c",
    )
    .bind(tenant_id)
    .bind(classes)
    .fetch_all(&mut **op)
    .await?;
    cibles.extend(
        sqlx::query_as::<_, Cible>(
            "SELECT c.id AS class_id, c.display_name AS class_name, c.status AS class_status,
                    c.academic_year_id, l.level_code, k.id AS class_subject_id,
                    s.name AS subject_name, k.active
             FROM class_subjects k
             JOIN classes c ON c.tenant_id = k.tenant_id AND c.id = k.class_id
             JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
             JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
             JOIN tenant_education_levels l
               ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
             JOIN subject_offerings o
               ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
             JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
             WHERE k.tenant_id = $1 AND k.id = ANY($2)
             ORDER BY k.id FOR NO KEY UPDATE OF k",
        )
        .bind(tenant_id)
        .bind(cours)
        .fetch_all(&mut **op)
        .await?,
    );
    Ok(cibles)
}

/// Qui tient ce cours ou cette classe au premier jour. Un enseignant suspendu se remplace
/// aussi : son affectation l'attend.
async fn en_place(
    op: &mut Operation<'_>,
    cible: &Cible,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Option<EnPlace>, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let (requete, objet) = match cible.class_subject_id {
        Some(cours) => (
            "SELECT t.id AS teacher_id, a.end_date,
                    concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name) AS nom,
                    (SELECT s.start_date FROM teaching_assignments s
                      WHERE s.tenant_id = $1 AND s.class_subject_id = $2 AND s.status = 'planned'
                        AND s.start_date > $3 AND s.start_date <= $4) AS suite
             FROM (SELECT teacher_id, end_date, start_date, status, class_subject_id
                     FROM cours_affectes($1, $3)
                   UNION ALL
                   SELECT teacher_id, end_date, start_date, status, class_subject_id
                     FROM teaching_assignments
                    WHERE tenant_id = $1 AND class_subject_id = $2 AND status = 'suspended') a
             JOIN teachers t ON t.tenant_id = $1 AND t.id = a.teacher_id
             JOIN persons p ON p.tenant_id = $1 AND p.id = t.person_id
             WHERE a.class_subject_id = $2
             ORDER BY a.status = 'suspended', a.start_date DESC LIMIT 1",
            cours,
        ),
        None => (
            "SELECT t.id AS teacher_id, a.end_date,
                    concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name) AS nom,
                    (SELECT s.start_date FROM homeroom_assignments s
                      WHERE s.tenant_id = $1 AND s.class_id = $2 AND s.status = 'planned'
                        AND s.start_date > $3 AND s.start_date <= $4) AS suite
             FROM classes_affectees($1, $3) a
             JOIN teachers t ON t.tenant_id = $1 AND t.id = a.teacher_id
             JOIN persons p ON p.tenant_id = $1 AND p.id = t.person_id
             WHERE a.class_id = $2",
            cible.class_id,
        ),
    };
    Ok(sqlx::query_as(requete)
        .bind(tenant_id)
        .bind(objet)
        .bind(debut)
        .bind(fin)
        .fetch_optional(&mut **op)
        .await?)
}

/// Refuse une période hors de l'année, ou déjà finie.
fn verifier_periode(
    annee: &Annee,
    aujourd_hui: NaiveDate,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<(), ErreurApi> {
    if debut < annee.start_date || debut > annee.end_date {
        return Err(regle_champ(
            "START_DATE_OUT_OF_RANGE",
            "start_date",
            format!(
                "Choisissez une date du {} au {}.",
                jour(annee.start_date),
                jour(annee.end_date)
            ),
        ));
    }
    let premiere = debut.max(aujourd_hui.min(annee.end_date));
    if fin < premiere || fin > annee.end_date {
        return Err(regle_champ(
            "END_DATE_OUT_OF_RANGE",
            "end_date",
            format!(
                "Choisissez une date du {} au {}.",
                jour(premiere),
                jour(annee.end_date)
            ),
        ));
    }
    Ok(())
}

/// `POST /staff/replacements` : un remplaçant, une période, un ou plusieurs cours et
/// classes. Un seul cours un seul jour est le même geste.
pub async fn creer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<NouveauRemplacement>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, GESTION).await?;
    let mut controle = Controle::default();
    let remplacant = controle.present(
        "substitute_id",
        saisie.substitute_id,
        "Choisissez le remplaçant.",
    );
    let debut = controle.present(
        "start_date",
        saisie.start_date,
        "Indiquez le premier jour du remplacement.",
    );
    let motif = controle.requis(
        "reason",
        saisie.reason.as_deref(),
        300,
        "Indiquez le motif.",
    );
    let nombre = saisie.courses.len() + saisie.homerooms.len();
    if nombre == 0 {
        controle.refuser("courses", "Choisissez au moins un cours ou une classe.");
    } else if nombre > MAX_OBJETS {
        controle.refuser("courses", "Cent cours au plus en une fois.");
    }
    controle.verifier()?;
    let (remplacant, debut) = (remplacant.unwrap_or_default(), debut.unwrap_or_default());
    let fin = saisie.end_date.unwrap_or(debut);

    let cibles = cibles(&mut op, &saisie.courses, &saisie.homerooms).await?;
    let portee = Portee::charger(&mut op).await?;
    let attendues: BTreeSet<Uuid> = saisie
        .courses
        .iter()
        .chain(&saisie.homerooms)
        .copied()
        .collect();
    if cibles.len() != attendues.len() || cibles.iter().any(|cible| !portee.gere(cible.class_id)) {
        return Err(ErreurApi::introuvable("Cours ou classe introuvable."));
    }
    let annee = annees::charger(&mut op, cibles.first().map(|c| c.academic_year_id)).await?;
    if cibles.iter().any(|c| c.academic_year_id != annee.id) {
        return Err(ErreurApi::validation(vec![
            "courses : choisissez des cours de la même année.".into(),
        ]));
    }
    annee.exiger_ouverte()?;
    for cible in &cibles {
        if cible.class_status == "archived" {
            return Err(ErreurApi::conflit(
                "CLASS_ARCHIVED",
                "Cette classe est archivée : ses affectations ne changent plus.",
            ));
        }
        if !cible.active {
            return Err(ErreurApi::conflit(
                "COURSE_INACTIVE",
                format!("{} : ce cours n'est plus donné.", cible.objet()),
            ));
        }
    }
    let aujourd_hui = aujourd_hui(&mut op).await?;
    verifier_periode(&annee, aujourd_hui, debut, fin)?;
    let enseignant = enseignant_affectable(&mut op, remplacant).await?;
    let nom = enseignant.personne.affiche();

    let mut alertes = Vec::new();
    let mut crees = Vec::with_capacity(cibles.len());
    for cible in &cibles {
        let Some(en_place) = en_place(&mut op, cible, debut, fin).await? else {
            return Err(ErreurApi::conflit(
                "NO_TEACHER_TO_REPLACE",
                format!(
                    "{} : personne n'y est affecté à cette date. Affectez plutôt un enseignant, \
                     avec une date de fin si besoin.",
                    cible.objet()
                ),
            ));
        };
        if en_place.teacher_id == remplacant {
            return Err(ErreurApi::conflit(
                "SUBSTITUTE_IS_TEACHER",
                format!("{} : {nom} en a déjà la charge.", cible.objet()),
            ));
        }
        // Le remplacement ne peut pas courir plus loin que l'affectation remplacée.
        let borne = [
            en_place.end_date,
            en_place
                .suite
                .and_then(|suite| suite.checked_sub_days(Days::new(1))),
        ]
        .into_iter()
        .flatten()
        .min();
        if let Some(borne) = borne.filter(|borne| *borne < fin) {
            return Err(regle_champ(
                "REPLACEMENT_BEYOND_ASSIGNMENT",
                "end_date",
                format!(
                    "{} : l'affectation de {} s'arrête le {}. Choisissez ce jour au plus tard.",
                    cible.objet(),
                    en_place.nom,
                    jour(borne)
                ),
            ));
        }
        refuser_chevauchement(&mut op, cible, debut, fin).await?;
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO assignment_replacements
                 (id, tenant_id, academic_year_id, class_id, class_subject_id, replaced_id,
                  substitute_id, start_date, end_date, reason, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(acteur.tenant_id())
        .bind(annee.id)
        .bind(cible.class_id)
        .bind(cible.class_subject_id)
        .bind(en_place.teacher_id)
        .bind(remplacant)
        .bind(debut)
        .bind(fin)
        .bind(&motif)
        .bind(acteur.user_id())
        .execute(&mut *op)
        .await
        .map_err(|erreur| {
            ErreurApi::contrainte(
                erreur,
                &[(
                    "assignment_replacements_sans_chevauchement",
                    "REPLACEMENT_OVERLAP",
                    "Un remplacement vient d'être prévu à ces dates. Rechargez la page.",
                )],
            )
        })?;
        crees.push(id);
        if !niveau_adapte(&enseignant.teacher_type, &cible.level_code) {
            alertes.push(json!({
                "code": "LEVEL_MISMATCH",
                "message": format!(
                    "Le profil de {nom} n'est pas déclaré pour le niveau de {}.", cible.class_name
                ),
            }));
        }
        if let Some(cours) = cible.class_subject_id {
            alertes.extend(
                simultanes::alerte(&mut op, cours, remplacant, &nom, Some((debut, fin))).await?,
            );
        }
    }
    // Deux cours d'une même classe se signalent une seule fois.
    let mut dites = BTreeSet::new();
    alertes.retain(|alerte| dites.insert(alerte["message"].to_string()));

    let mut lignes = Vec::with_capacity(crees.len());
    for id in crees {
        let critere = Critere {
            id: Some(id),
            ..Critere::default()
        };
        lignes.extend(chercher(&mut op, &critere, aujourd_hui, (1, 0)).await?);
    }
    for ligne in &lignes {
        op.auditer(
            "assignment.replaced",
            "assignment_replacement",
            Some(ligne.id),
            None,
            Some(&ligne.pour_audit()),
        )
        .await?;
    }
    annoncer(&mut op, &lignes, aujourd_hui).await?;
    op.valider().await?;
    let items: Vec<Value> = lignes
        .iter()
        .map(|ligne| ligne.en_json(aujourd_hui))
        .collect();
    Ok((
        StatusCode::CREATED,
        Json(json!({ "items": items, "warnings": alertes })),
    )
        .into_response())
}

/// Un seul remplaçant à la fois : le message dit lequel, et quand.
async fn refuser_chevauchement(
    op: &mut Operation<'_>,
    cible: &Cible,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let existant: Option<(NaiveDate, NaiveDate, String)> = sqlx::query_as(
        "SELECT r.start_date, r.end_date,
                concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
         FROM assignment_replacements r
         JOIN teachers t ON t.tenant_id = r.tenant_id AND t.id = r.substitute_id
         JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE r.tenant_id = $1 AND r.status = 'active' AND r.class_id = $2
           AND r.class_subject_id IS NOT DISTINCT FROM $3
           AND r.start_date <= $5 AND r.end_date >= $4
         ORDER BY r.start_date LIMIT 1",
    )
    .bind(tenant_id)
    .bind(cible.class_id)
    .bind(cible.class_subject_id)
    .bind(debut)
    .bind(fin)
    .fetch_optional(&mut **op)
    .await?;
    match existant {
        None => Ok(()),
        Some((debut, fin, remplacant)) => Err(ErreurApi::conflit(
            "REPLACEMENT_OVERLAP",
            format!(
                "{} : {remplacant} assure déjà un remplacement {}.",
                cible.objet(),
                periode(debut, fin)
            ),
        )),
    }
}

/// Prévient le remplaçant et chaque personne remplacée, une fois chacun.
async fn annoncer(
    op: &mut Operation<'_>,
    lignes: &[Ligne],
    aujourd_hui: NaiveDate,
) -> Result<(), ErreurApi> {
    let Some(premiere) = lignes.first() else {
        return Ok(());
    };
    let dates = periode(premiere.start_date, premiere.end_date);
    let mut par_remplace: BTreeMap<Uuid, Vec<&Ligne>> = BTreeMap::new();
    for ligne in lignes {
        par_remplace
            .entry(ligne.replaced_person)
            .or_default()
            .push(ligne);
    }
    for (personne, lignes) in &par_remplace {
        let objets: Vec<String> = lignes.iter().map(|ligne| ligne.objet()).collect();
        let corps = format!(
            "{} vous remplace {dates} : {}. Vous gardez la lecture, puis tout vous revient.",
            premiere.substitute_name,
            enumerer(&objets)
        );
        avis::prevenir(op, *personne, &corps, None).await?;
    }
    let mut noms: Vec<&str> = lignes.iter().map(|l| l.replaced_name.as_str()).collect();
    noms.sort_unstable();
    noms.dedup();
    let objets: Vec<String> = lignes.iter().map(Ligne::objet).collect();
    let corps = format!(
        "Vous remplacez {} {dates} : {}.",
        noms.join(", "),
        enumerer(&objets)
    );
    // Avant le premier jour, la classe ne s'ouvre pas encore.
    let classe = (premiere.start_date <= aujourd_hui).then_some(premiere.class_id);
    avis::prevenir(op, premiere.substitute_person, &corps, classe).await
}

/// Arrête des remplacements dès aujourd'hui : ceux à venir n'auront pas lieu, ceux en
/// cours ont fini hier. Les jours déjà assurés restent dans l'historique. `rendus` : tout
/// revient à la personne remplacée. Sinon, quelqu'un prend sa place pour de bon, et l'avis
/// de cette affectation-là lui dit ce qu'elle devient.
pub async fn arreter(
    op: &mut Operation<'_>,
    lignes: &[Ligne],
    aujourd_hui: NaiveDate,
    rendus: bool,
) -> Result<(), ErreurApi> {
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    for ligne in lignes {
        sqlx::query(
            "UPDATE assignment_replacements
             SET status = CASE WHEN start_date >= $3 THEN 'cancelled' ELSE status END,
                 end_date = CASE WHEN start_date >= $3 THEN end_date ELSE $3::date - 1 END,
                 stopped_by = $4, stopped_at = now(), updated_at = now()
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant_id)
        .bind(ligne.id)
        .bind(aujourd_hui)
        .bind(auteur)
        .execute(&mut **op)
        .await?;
        let mut apres = ligne.pour_audit();
        if ligne.start_date >= aujourd_hui {
            apres["status"] = json!("cancelled");
        } else {
            apres["end_date"] = json!(aujourd_hui.pred_opt());
        }
        op.auditer(
            "assignment.replacement_stopped",
            "assignment_replacement",
            Some(ligne.id),
            Some(&ligne.pour_audit()),
            Some(&apres),
        )
        .await?;
    }
    let mut par_personne: BTreeMap<(Uuid, bool, bool), Vec<&Ligne>> = BTreeMap::new();
    for ligne in lignes {
        let commence = ligne.start_date <= aujourd_hui;
        for (personne, remplacant) in [
            (ligne.replaced_person, false),
            (ligne.substitute_person, true),
        ] {
            if !remplacant && !rendus {
                continue;
            }
            par_personne
                .entry((personne, remplacant, commence))
                .or_default()
                .push(ligne);
        }
    }
    for ((personne, remplacant, commence), lignes) in par_personne {
        let objets: Vec<String> = lignes.iter().map(|ligne| ligne.objet()).collect();
        let objets = enumerer(&objets);
        let corps = match (commence, remplacant) {
            (true, true) => format!("Votre remplacement est arrêté dès aujourd'hui : {objets}."),
            (true, false) => {
                format!("Le remplacement est arrêté, tout vous revient dès aujourd'hui : {objets}.")
            }
            (false, true) => format!("Vous n'aurez pas à assurer ce remplacement : {objets}."),
            (false, false) => {
                format!("Le remplacement prévu est annulé, vous gardez tout : {objets}.")
            }
        };
        avis::prevenir(op, personne, &corps, None).await?;
    }
    Ok(())
}

/// `POST /staff/replacements/{id}/cancel` : avant ou pendant.
pub async fn annuler(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, GESTION).await?;
    sqlx::query(
        "SELECT id FROM assignment_replacements WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    let aujourd_hui = aujourd_hui(&mut op).await?;
    let critere = Critere {
        id: Some(id),
        ..Critere::default()
    };
    let lignes = chercher(&mut op, &critere, aujourd_hui, (1, 0)).await?;
    let portee = Portee::charger(&mut op).await?;
    let ligne = lignes
        .first()
        .filter(|ligne| portee.gere(ligne.class_id))
        .ok_or_else(|| ErreurApi::introuvable("Remplacement introuvable."))?;
    if !matches!(ligne.etat(aujourd_hui), "current" | "upcoming") {
        return Err(ErreurApi::conflit(
            "REPLACEMENT_OVER",
            "Ce remplacement est déjà terminé.",
        ));
    }
    arreter(&mut op, &lignes, aujourd_hui, true).await?;
    let lignes = chercher(&mut op, &critere, aujourd_hui, (1, 0)).await?;
    op.valider().await?;
    let corps = lignes.first().map(|ligne| ligne.en_json(aujourd_hui));
    Ok(Json(corps).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(texte: &str) -> NaiveDate {
        texte.parse().expect("date")
    }

    #[test]
    fn la_periode_reste_dans_l_annee_et_n_est_pas_deja_finie() {
        let annee = Annee {
            id: Uuid::nil(),
            name: "2026-2027".into(),
            status: "active".into(),
            start_date: date("2026-09-07"),
            end_date: date("2027-07-02"),
        };
        let jour = date("2026-12-24");
        let refus = |debut: &str, fin: &str| {
            verifier_periode(&annee, jour, date(debut), date(fin))
                .err()
                .map(|erreur| erreur.code().to_string())
        };
        // Saisi après coup : hier compris, tant que le dernier jour n'est pas passé.
        assert_eq!(refus("2026-12-23", "2026-12-24"), None);
        assert_eq!(refus("2027-01-11", "2027-01-11"), None);
        for (debut, fin, attendu) in [
            ("2026-08-31", "2026-12-31", "START_DATE_OUT_OF_RANGE"),
            ("2027-07-05", "2027-07-05", "START_DATE_OUT_OF_RANGE"),
            ("2026-12-01", "2026-12-23", "END_DATE_OUT_OF_RANGE"),
            ("2027-01-11", "2027-01-10", "END_DATE_OUT_OF_RANGE"),
            ("2027-06-01", "2027-07-03", "END_DATE_OUT_OF_RANGE"),
        ] {
            assert_eq!(refus(debut, fin).as_deref(), Some(attendu), "{debut} {fin}");
        }
    }

    #[test]
    fn un_avis_cite_quelques_cours_et_compte_les_autres() {
        assert_eq!(
            periode(date("2027-01-11"), date("2027-01-11")),
            "le 11/01/2027"
        );
        let objets: Vec<String> = (1..=7)
            .map(|rang| objet(Some("Français"), &format!("{rang}e A")))
            .collect();
        let texte = enumerer(&objets);
        assert!(texte.starts_with("Français, 1e A ; "), "{texte}");
        assert!(texte.ends_with(" ; et 2 autres"), "{texte}");
        assert_eq!(objet(None, "1re A"), "titulaire de 1re A");
    }
}
