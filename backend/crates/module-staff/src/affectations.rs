//! Affectations pédagogiques (US-08-03, US-08-04) : un titulaire par classe,
//! un enseignant par cours de classe. Remplacer termine l'affectation en place
//! et crée la nouvelle dans la même transaction ; rien n'est effacé. Remplacer pour
//! quelques jours est un autre geste, dans `remplacements`.
//!
//! L'accès aux élèves et aux notes suit les dates (FR-TCH-003) : une affectation peut
//! finir plus tard, ou commencer plus tard (`planned`). Celle en place court alors
//! jusqu'à la veille, sans qu'on ait à la clore. Avant la rentrée, une affectation prend
//! la date de début de l'année et ouvre l'accès tout de suite.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{Days, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use socle::{
    Acteur, AppState, Corps, ErreurApi, Operation, Pagination, PaginationLarge, Perimetre,
    Resultat, page,
};
use uuid::Uuid;

use crate::annees::{self, Annee, Visee};
use crate::avis;
use crate::commun::{
    Auteurs, Controle, Filtres, Identifiant, Personne, aujourd_hui, exiger_version, jour,
    regle_champ,
};
use crate::enseignants::LECTURE;
use crate::remplacements::{self, Critere};
use crate::simultanes;

pub const GESTION: &str = "assignment.manage";

/// Classes que l'acteur peut voir et celles qu'il peut modifier : un rôle
/// borné à un campus ou à un niveau ne touche pas aux autres classes.
pub struct Portee {
    lecture: Perimetre,
    gestion: Perimetre,
}

impl Portee {
    pub async fn charger(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let gestion = op.perimetre(GESTION).await?;
        let mut lecture = op.perimetre("teacher.read").await?;
        if gestion.complet {
            lecture = Perimetre::tout();
        } else if !lecture.complet {
            lecture.classes.extend(&gestion.classes);
        }
        Ok(Self { lecture, gestion })
    }

    pub fn voit(&self, classe: Uuid) -> bool {
        self.lecture.complet || self.lecture.classes.contains(&classe)
    }

    pub fn gere(&self, classe: Uuid) -> bool {
        self.gestion.complet || self.gestion.classes.contains(&classe)
    }

    /// Classes visibles ; `None` : toutes.
    pub fn classes_lisibles(&self) -> Option<Vec<Uuid>> {
        (!self.lecture.complet).then(|| self.lecture.classes.clone())
    }
}

/// Distingue un champ absent d'un champ explicitement nul.
fn presente<'de, D: Deserializer<'de>>(lecteur: D) -> Result<Option<Option<Uuid>>, D::Error> {
    Option::<Uuid>::deserialize(lecteur).map(Some)
}

#[derive(sqlx::FromRow)]
pub struct Enseignant {
    pub id: Uuid,
    #[sqlx(flatten)]
    pub personne: Personne,
    pub teacher_type: String,
    affectable: bool,
}

/// Enseignant verrouillé en partage : une fin de collaboration simultanée
/// attend, puis retire aussi l'affectation créée ici.
pub async fn enseignant_affectable(
    op: &mut Operation<'_>,
    id: Uuid,
) -> Result<Enseignant, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let enseignant: Enseignant = sqlx::query_as(
        "SELECT t.id, t.teacher_type, p.id AS person_id, p.last_name, p.middle_name, p.first_name,
                t.status = 'active' AND coalesce(e.status IN ('active', 'on_leave'), true)
                    AS affectable
         FROM teachers t
         JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         LEFT JOIN employees e ON e.tenant_id = t.tenant_id AND e.id = t.employee_id
         WHERE t.tenant_id = $1 AND t.id = $2
         FOR SHARE OF t",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Enseignant introuvable."))?;
    if enseignant.affectable {
        Ok(enseignant)
    } else {
        Err(ErreurApi::conflit(
            "TEACHER_NOT_ASSIGNABLE",
            format!(
                "{} n'est pas en activité et ne peut pas recevoir d'affectation.",
                enseignant.personne.affiche()
            ),
        ))
    }
}

/// Classe visée par une écriture, avec son année.
#[derive(sqlx::FromRow)]
struct Cible {
    class_id: Uuid,
    class_name: String,
    class_status: String,
    level_code: String,
}

impl Cible {
    /// Hors du périmètre de gestion, la classe est réputée absente.
    async fn exiger_modifiable(
        &self,
        op: &mut Operation<'_>,
        annee: &Annee,
    ) -> Result<(), ErreurApi> {
        if !Portee::charger(op).await?.gere(self.class_id) {
            return Err(ErreurApi::introuvable("Classe introuvable."));
        }
        if self.class_status == "archived" {
            return Err(ErreurApi::conflit(
                "CLASS_ARCHIVED",
                "Cette classe est archivée : ses affectations ne changent plus.",
            ));
        }
        annee.exiger_ouverte()
    }

    /// Signalement non bloquant : le profil de l'enseignant ne correspond pas
    /// au niveau de la classe.
    fn alerte_niveau(&self, enseignant: &Enseignant) -> Option<Value> {
        if niveau_adapte(&enseignant.teacher_type, &self.level_code) {
            return None;
        }
        Some(json!({
            "code": "LEVEL_MISMATCH",
            "message": format!(
                "Le profil de {} n'est pas déclaré pour le niveau de {}.",
                enseignant.personne.affiche(), self.class_name
            ),
        }))
    }
}

pub fn niveau_adapte(profil: &str, niveau: &str) -> bool {
    match profil {
        "secondary" => niveau == "secondaire",
        "fundamental" => niveau != "secondaire",
        _ => true,
    }
}

#[derive(sqlx::FromRow)]
struct EnPlace {
    id: Uuid,
    teacher_id: Uuid,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
}

/// Dates retenues pour une nouvelle affectation.
#[derive(Debug, PartialEq, Eq)]
struct Dates {
    debut: NaiveDate,
    fin: Option<NaiveDate>,
    /// Elle commence plus tard : celle en place court jusqu'à la veille.
    prevue: bool,
    /// Dernier jour de l'affectation en place, quand elle s'arrête tout de suite.
    precedente: Option<NaiveDate>,
}

/// Règles communes à la création d'une affectation : dates admises, version
/// attendue par l'écran, doublon.
fn regler(
    annee: &Annee,
    aujourd_hui: NaiveDate,
    (debut, fin): (Option<NaiveDate>, Option<NaiveDate>),
    en_place: Option<&EnPlace>,
    attendue: Option<Option<Uuid>>,
    enseignant: Uuid,
) -> Result<Dates, ErreurApi> {
    if attendue.is_some_and(|attendue| attendue != en_place.map(|affectation| affectation.id)) {
        return Err(ErreurApi::version_perimee());
    }
    let limite = annee.date_par_defaut(aujourd_hui);
    let debut = debut.unwrap_or(limite);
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
    let prevue = debut > limite;
    if let Some(en_place) = en_place
        && en_place.teacher_id == enseignant
        && !(prevue && en_place.end_date.is_some_and(|fin| fin < debut))
    {
        return Err(ErreurApi::conflit(
            "ALREADY_ASSIGNED",
            "Cet enseignant tient déjà cette affectation.",
        ));
    }
    if let Some(fin) = fin {
        verifier_fin(fin, debut.max(limite), annee)?;
    }
    let precedente = match en_place {
        Some(en_place) if !prevue => {
            if debut < en_place.start_date {
                return Err(regle_champ(
                    "START_BEFORE_CURRENT",
                    "start_date",
                    format!(
                        "L'affectation en place commence le {}.",
                        jour(en_place.start_date)
                    ),
                ));
            }
            let veille = debut.checked_sub_days(Days::new(1)).unwrap_or(debut);
            Some(veille.max(en_place.start_date))
        }
        _ => None,
    };
    Ok(Dates {
        debut,
        fin,
        prevue,
        precedente,
    })
}

impl Dates {
    const fn statut(&self) -> &'static str {
        if self.prevue { "planned" } else { "active" }
    }
}

fn verifier_fin(fin: NaiveDate, premiere: NaiveDate, annee: &Annee) -> Result<(), ErreurApi> {
    if (premiere..=annee.end_date).contains(&fin) {
        return Ok(());
    }
    Err(regle_champ(
        "END_DATE_OUT_OF_RANGE",
        "end_date",
        format!(
            "Choisissez une date du {} au {}.",
            jour(premiere),
            jour(annee.end_date)
        ),
    ))
}

/// Cours ou classe dont on change l'affectation.
#[derive(Debug, Clone, Copy)]
enum Poste {
    Classe(Uuid),
    Cours { cours: Uuid, classe: Uuid },
}

impl Poste {
    const fn id(self) -> Uuid {
        match self {
            Self::Classe(id) | Self::Cours { cours: id, .. } => id,
        }
    }

    /// Statuts mis d'accord avec les dates avant d'écrire : ce qui est « actif » en base
    /// est alors ce qui est en vigueur.
    async fn accorder(self, op: &mut Operation<'_>, jour: NaiveDate) -> Result<(), ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        sqlx::query("SELECT accorder_affectations($1, $2, $3)")
            .bind(tenant_id)
            .bind(jour)
            .bind(self.id())
            .execute(&mut **op)
            .await?;
        Ok(())
    }

    /// Un seul changement prévu à la fois.
    async fn refuser_deja_prevu(self, op: &mut Operation<'_>) -> Result<(), ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        let requete = match self {
            Self::Classe(_) => {
                "SELECT a.start_date,
                        concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
                 FROM homeroom_assignments a
                 JOIN teachers t ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id
                 JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
                 WHERE a.tenant_id = $1 AND a.class_id = $2 AND a.status = 'planned'"
            }
            Self::Cours { .. } => {
                "SELECT a.start_date,
                        concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
                 FROM teaching_assignments a
                 JOIN teachers t ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id
                 JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
                 WHERE a.tenant_id = $1 AND a.class_subject_id = $2 AND a.status = 'planned'"
            }
        };
        let prevu: Option<(NaiveDate, String)> = sqlx::query_as(requete)
            .bind(tenant_id)
            .bind(self.id())
            .fetch_optional(&mut **op)
            .await?;
        match prevu {
            None => Ok(()),
            Some((debut, nom)) => Err(ErreurApi::conflit(
                "ASSIGNMENT_PLANNED",
                format!(
                    "{nom} est déjà prévu à partir du {}. Annulez d'abord ce changement.",
                    jour(debut)
                ),
            )),
        }
    }

    /// Un nouvel enseignant prend la place de tout le monde : un remplacement en cours ou à
    /// venir s'arrête avec lui. S'il ne commence que plus tard, le remplacement qui court
    /// au-delà s'arrête d'abord à la main : rien ne disparaît sans qu'on l'ait voulu.
    async fn regler_remplacements(
        self,
        op: &mut Operation<'_>,
        dates: &Dates,
        aujourd_hui: NaiveDate,
    ) -> Result<(), ErreurApi> {
        let (classe, cours) = match self {
            Self::Classe(classe) => (classe, None),
            Self::Cours { cours, classe } => (classe, Some(cours)),
        };
        let critere = Critere {
            classe: Some(classe),
            ..Critere::default()
        };
        let mut ouverts = remplacements::ouverts(op, critere, aujourd_hui).await?;
        ouverts.retain(|ligne| ligne.class_subject_id == cours);
        if !dates.prevue {
            return remplacements::arreter(op, &ouverts, aujourd_hui, false).await;
        }
        match ouverts.iter().find(|ligne| ligne.end_date >= dates.debut) {
            None => Ok(()),
            Some(ligne) => Err(ErreurApi::conflit(
                "REPLACEMENT_IN_PROGRESS",
                format!(
                    "Un remplacement court jusqu'au {}. Arrêtez-le d'abord, ou choisissez une \
                     date plus tardive.",
                    jour(ligne.end_date)
                ),
            )),
        }
    }
}

#[derive(sqlx::FromRow)]
struct LigneAffectation {
    id: Uuid,
    class_id: Uuid,
    class_name: String,
    class_subject_id: Option<Uuid>,
    subject_id: Option<Uuid>,
    subject_name: Option<String>,
    weekly_hours: Option<Decimal>,
    teacher_id: Uuid,
    #[sqlx(flatten)]
    personne: Personne,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    status: String,
    version: i64,
    created_by: Uuid,
}

impl LigneAffectation {
    fn en_json(&self, auteurs: &Auteurs) -> Value {
        let mut valeur = json!({
            "id": self.id,
            "class": { "id": self.class_id, "display_name": self.class_name },
            "teacher": { "id": self.teacher_id, "display_name": self.personne.affiche() },
            "start_date": self.start_date,
            "end_date": self.end_date,
            "status": self.status,
            "version": self.version,
            "created_by": auteurs.en_json(self.created_by),
        });
        if let Some(cours) = self.class_subject_id {
            valeur["class_subject_id"] = json!(cours);
            valeur["subject"] = json!({ "id": self.subject_id, "name": self.subject_name });
            valeur["weekly_hours"] = json!(self.weekly_hours);
        }
        valeur
    }
}

// Paramètres communs aux deux listes : $1 établissement, $2 affectation,
// $3 année, $4 classe, $5 enseignant, $6 cours, $7 statut (nul : tous), $8 et
// $9 classes visibles.
macro_rules! filtre_affectations {
    () => {
        " WHERE a.tenant_id = $1
            AND ($2::uuid IS NULL OR a.id = $2)
            AND ($3::uuid IS NULL OR a.academic_year_id = $3)
            AND ($4::uuid IS NULL OR c.id = $4)
            AND ($5::uuid IS NULL OR a.teacher_id = $5)
            AND ($7::text IS NULL OR a.status = $7)
            AND ($8::boolean OR c.id = ANY($9::uuid[]))"
    };
}

macro_rules! titulariats {
    () => {
        concat!(
            "SELECT a.id, c.id AS class_id, c.display_name AS class_name,
                    NULL::uuid AS class_subject_id, NULL::uuid AS subject_id,
                    NULL::text AS subject_name, NULL::numeric AS weekly_hours, a.teacher_id,
                    p.id AS person_id, p.last_name, p.middle_name, p.first_name,
                    a.start_date, a.end_date, a.status, a.version, a.created_by
             FROM homeroom_assignments a
             JOIN classes c ON c.tenant_id = a.tenant_id AND c.id = a.class_id
             JOIN teachers t ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id
             JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id",
            filtre_affectations!(),
            " AND $6::uuid IS NULL"
        )
    };
}

macro_rules! cours {
    () => {
        concat!(
            "SELECT a.id, c.id AS class_id, c.display_name AS class_name,
                    k.id AS class_subject_id, s.id AS subject_id, s.name AS subject_name,
                    coalesce(a.weekly_hours, k.weekly_hours_override, o.weekly_hours)
                        AS weekly_hours,
                    a.teacher_id, p.id AS person_id, p.last_name, p.middle_name, p.first_name,
                    a.start_date, a.end_date, a.status, a.version, a.created_by
             FROM teaching_assignments a
             JOIN class_subjects k ON k.tenant_id = a.tenant_id AND k.id = a.class_subject_id
             JOIN subject_offerings o ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
             JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
             JOIN classes c ON c.tenant_id = k.tenant_id AND c.id = k.class_id
             JOIN teachers t ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id
             JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id",
            filtre_affectations!(),
            " AND ($6::uuid IS NULL OR k.id = $6)"
        )
    };
}

const TITULARIATS: &str = titulariats!();
const COURS: &str = cours!();

/// Décompte et page d'une des deux listes, tirés de la même requête.
struct Liste {
    total: &'static str,
    page: &'static str,
}

const LISTE_TITULARIATS: Liste = Liste {
    total: concat!("SELECT count(*) FROM (", titulariats!(), ") x"),
    page: concat!(
        titulariats!(),
        " ORDER BY class_name, a.start_date DESC, a.created_at DESC, a.id LIMIT $10 OFFSET $11"
    ),
};

const LISTE_COURS: Liste = Liste {
    total: concat!("SELECT count(*) FROM (", cours!(), ") x"),
    page: concat!(
        cours!(),
        " ORDER BY class_name, subject_name, a.start_date DESC, a.created_at DESC, a.id
          LIMIT $10 OFFSET $11"
    ),
};

#[derive(Debug, Deserialize)]
pub struct FiltresAffectations {
    year_id: Option<Uuid>,
    class_id: Option<Uuid>,
    teacher_id: Option<Uuid>,
    class_subject_id: Option<Uuid>,
    /// `active` par défaut ; `all` ajoute l'historique.
    status: Option<String>,
}

async fn lister(
    acteur: &Acteur,
    etat: &AppState,
    filtres: FiltresAffectations,
    pagination: PaginationLarge,
    requetes: Liste,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(etat, &LECTURE).await?;
    let statut = match filtres.status.as_deref() {
        None | Some("active") => Some("active"),
        Some("all") => None,
        Some(autre) if ["planned", "suspended", "replaced", "ended"].contains(&autre) => {
            Some(autre)
        }
        Some(_) => {
            return Err(ErreurApi::validation(vec![
                "status : statut inconnu.".into(),
            ]));
        }
    };
    let pagination = Pagination::from(pagination);
    let annee = annees::charger(&mut op, filtres.year_id).await?;
    let visibles = Portee::charger(&mut op).await?.lecture;
    macro_rules! lier {
        ($requete:expr) => {
            $requete
                .bind(acteur.tenant_id())
                .bind(None::<Uuid>)
                .bind(annee.id)
                .bind(filtres.class_id)
                .bind(filtres.teacher_id)
                .bind(filtres.class_subject_id)
                .bind(statut)
                .bind(visibles.complet)
                .bind(&visibles.classes)
        };
    }
    let total: i64 = lier!(sqlx::query_scalar(requetes.total))
        .fetch_one(&mut *op)
        .await?;
    let lignes: Vec<LigneAffectation> = lier!(sqlx::query_as(requetes.page))
        .bind(pagination.limite())
        .bind(pagination.decalage())
        .fetch_all(&mut *op)
        .await?;
    let comptes: Vec<Uuid> = lignes.iter().map(|ligne| ligne.created_by).collect();
    let auteurs = Auteurs::charger(&mut op, &comptes).await?;
    op.valider().await?;
    let items = lignes.iter().map(|ligne| ligne.en_json(&auteurs)).collect();
    let mut corps = page::<Value>(items, total, &pagination);
    corps["year"] = annee.en_json();
    Ok(Json(corps).into_response())
}

/// `GET /staff/assignments/homeroom`
pub async fn lister_titulariats(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresAffectations>,
    Filtres(pagination): Filtres<PaginationLarge>,
) -> Resultat {
    lister(&acteur, &etat, filtres, pagination, LISTE_TITULARIATS).await
}

/// `GET /staff/assignments/courses`
pub async fn lister_cours(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresAffectations>,
    Filtres(pagination): Filtres<PaginationLarge>,
) -> Resultat {
    lister(&acteur, &etat, filtres, pagination, LISTE_COURS).await
}

async fn relire(
    op: &mut Operation<'_>,
    requete: &'static str,
    id: Uuid,
) -> Result<LigneAffectation, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    Ok(sqlx::query_as(requete)
        .bind(tenant_id)
        .bind(id)
        .bind(None::<Uuid>)
        .bind(None::<Uuid>)
        .bind(None::<Uuid>)
        .bind(None::<Uuid>)
        .bind(None::<String>)
        .bind(true)
        .bind(Vec::<Uuid>::new())
        .fetch_one(&mut **op)
        .await?)
}

async fn une(op: &mut Operation<'_>, requete: &'static str, id: Uuid) -> Result<Value, ErreurApi> {
    let ligne = relire(op, requete, id).await?;
    let auteurs = Auteurs::charger(op, &[ligne.created_by]).await?;
    Ok(ligne.en_json(&auteurs))
}

/// Prévient l'enseignant qui reçoit (`recue`) ou quitte cette affectation.
async fn prevenir(
    op: &mut Operation<'_>,
    requete: &'static str,
    id: Uuid,
    recue: bool,
) -> Result<(), ErreurApi> {
    let ligne = relire(op, requete, id).await?;
    let classe = &ligne.class_name;
    let date = jour(if recue {
        ligne.start_date
    } else {
        ligne.end_date.unwrap_or(ligne.start_date)
    });
    let fin = match ligne.end_date {
        Some(fin) if recue => format!(", jusqu'au {}", jour(fin)),
        _ => String::new(),
    };
    let corps = match (&ligne.subject_name, recue) {
        (Some(matiere), true) => {
            format!(
                "Le cours {matiere} de la classe {classe} vous est confié à partir du {date}{fin}."
            )
        }
        (Some(matiere), false) => {
            format!(
                "Le cours {matiere} de la classe {classe} ne vous est plus confié après le {date}."
            )
        }
        (None, true) => {
            format!("Vous êtes titulaire de la classe {classe} à partir du {date}{fin}.")
        }
        (None, false) => {
            format!("Vous n'êtes plus titulaire de la classe {classe} après le {date}.")
        }
    };
    // Une affectation à venir n'ouvre pas encore la classe.
    avis::prevenir(
        op,
        ligne.personne.person_id,
        &corps,
        (recue && ligne.status == "active").then_some(ligne.class_id),
    )
    .await
}

/// Ce que l'audit retient d'une affectation.
fn pour_audit(affectation: &Value) -> Value {
    json!({
        "class": affectation["class"],
        "subject": affectation["subject"],
        "teacher": affectation["teacher"],
        "start_date": affectation["start_date"],
        "end_date": affectation["end_date"],
        "weekly_hours": affectation["weekly_hours"],
        "status": affectation["status"],
    })
}

#[derive(Debug, Deserialize)]
pub struct NouveauTitulaire {
    class_id: Option<Uuid>,
    teacher_id: Option<Uuid>,
    /// Aujourd'hui par défaut ; peut être à venir.
    start_date: Option<NaiveDate>,
    /// Absente : jusqu'à la fin de l'année.
    end_date: Option<NaiveDate>,
    /// Affectation que l'écran affichait (`null` : aucune). Si elle a changé
    /// entre-temps, l'écriture est refusée.
    #[serde(default, deserialize_with = "presente")]
    replaces_id: Option<Option<Uuid>>,
}

/// `POST /staff/assignments/homeroom`
pub async fn designer_titulaire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<NouveauTitulaire>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, GESTION).await?;
    let mut controle = Controle::default();
    let classe = controle.present("class_id", saisie.class_id, "Choisissez la classe.");
    let enseignant = controle.present("teacher_id", saisie.teacher_id, "Choisissez l'enseignant.");
    controle.verifier()?;
    let (classe, enseignant) = (classe.unwrap_or_default(), enseignant.unwrap_or_default());
    let annee = annees::tenir(&mut op, Visee::Classe(classe)).await?;
    let cible: Cible = sqlx::query_as(
        "SELECT c.id AS class_id, c.display_name AS class_name, c.status AS class_status,
                l.level_code
         FROM classes c
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         WHERE c.tenant_id = $1 AND c.id = $2
         FOR NO KEY UPDATE OF c",
    )
    .bind(acteur.tenant_id())
    .bind(classe)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Classe introuvable."))?;
    cible.exiger_modifiable(&mut op, &annee).await?;
    let enseignant = enseignant_affectable(&mut op, enseignant).await?;
    let aujourd_hui = aujourd_hui(&mut op).await?;
    let poste = Poste::Classe(classe);
    poste.accorder(&mut op, aujourd_hui).await?;
    let en_place: Option<EnPlace> = sqlx::query_as(
        "SELECT id, teacher_id, start_date, end_date FROM homeroom_assignments
         WHERE tenant_id = $1 AND class_id = $2 AND status = 'active' FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(classe)
    .fetch_optional(&mut *op)
    .await?;
    let dates = regler(
        &annee,
        aujourd_hui,
        (saisie.start_date, saisie.end_date),
        en_place.as_ref(),
        saisie.replaces_id,
        enseignant.id,
    )?;
    if dates.prevue {
        poste.refuser_deja_prevu(&mut op).await?;
    }
    poste
        .regler_remplacements(&mut op, &dates, aujourd_hui)
        .await?;

    let avant = match (&en_place, dates.precedente) {
        (Some(affectation), Some(fin)) => {
            let avant = une(&mut op, TITULARIATS, affectation.id).await?;
            sqlx::query(
                "UPDATE homeroom_assignments
                 SET status = 'replaced', end_date = $3, version = version + 1, updated_at = now()
                 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(acteur.tenant_id())
            .bind(affectation.id)
            .bind(fin)
            .execute(&mut *op)
            .await?;
            Some(avant)
        }
        _ => None,
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO homeroom_assignments
             (id, tenant_id, academic_year_id, class_id, teacher_id, start_date, end_date, status,
              created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(classe)
    .bind(enseignant.id)
    .bind(dates.debut)
    .bind(dates.fin)
    .bind(dates.statut())
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[(
                "homeroom_assignments_actif_unique",
                "CONCURRENT_UPDATE",
                "Un titulaire vient d'être désigné pour cette classe. Rechargez la page.",
            )],
        )
    })?;
    let mut corps = une(&mut op, TITULARIATS, id).await?;
    op.auditer(
        "assignment.homeroom_set",
        "homeroom_assignment",
        Some(id),
        avant.as_ref().map(pour_audit).as_ref(),
        Some(&pour_audit(&corps)),
    )
    .await?;
    let remplacee = en_place
        .filter(|_| !dates.prevue)
        .map(|affectation| affectation.id);
    if let Some(remplacee) = remplacee {
        prevenir(&mut op, TITULARIATS, remplacee, false).await?;
    }
    prevenir(&mut op, TITULARIATS, id, true).await?;
    op.valider().await?;
    corps["replaced_id"] = json!(remplacee);
    corps["warnings"] = json!(
        cible
            .alerte_niveau(&enseignant)
            .into_iter()
            .collect::<Vec<_>>()
    );
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct NouveauCours {
    class_subject_id: Option<Uuid>,
    teacher_id: Option<Uuid>,
    /// Aujourd'hui par défaut ; peut être à venir.
    start_date: Option<NaiveDate>,
    /// Absente : jusqu'à la fin de l'année.
    end_date: Option<NaiveDate>,
    /// Heures confiées si elles diffèrent de celles du cours.
    weekly_hours: Option<Decimal>,
    #[serde(default, deserialize_with = "presente")]
    replaces_id: Option<Option<Uuid>>,
}

#[derive(sqlx::FromRow)]
struct CibleCours {
    #[sqlx(flatten)]
    classe: Cible,
    active: bool,
    subject_name: String,
}

/// `POST /staff/assignments/courses`
pub async fn affecter_cours(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<NouveauCours>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, GESTION).await?;
    let mut controle = Controle::default();
    let cours = controle.present(
        "class_subject_id",
        saisie.class_subject_id,
        "Choisissez le cours.",
    );
    let enseignant = controle.present("teacher_id", saisie.teacher_id, "Choisissez l'enseignant.");
    let heures = controle.heures("weekly_hours", saisie.weekly_hours);
    controle.verifier()?;
    let (cours, enseignant) = (cours.unwrap_or_default(), enseignant.unwrap_or_default());
    let annee = annees::tenir(&mut op, Visee::Cours(cours)).await?;
    let cible: CibleCours = sqlx::query_as(
        "SELECT c.id AS class_id, c.display_name AS class_name, c.status AS class_status,
                l.level_code, k.active, s.name AS subject_name
         FROM class_subjects k
         JOIN classes c ON c.tenant_id = k.tenant_id AND c.id = k.class_id
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         JOIN subject_offerings o ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
         JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
         WHERE k.tenant_id = $1 AND k.id = $2
         FOR NO KEY UPDATE OF k",
    )
    .bind(acteur.tenant_id())
    .bind(cours)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable("Cours introuvable."))?;
    cible.classe.exiger_modifiable(&mut op, &annee).await?;
    if !cible.active {
        return Err(ErreurApi::conflit(
            "COURSE_INACTIVE",
            format!(
                "Le cours {} n'est plus donné dans cette classe.",
                cible.subject_name
            ),
        ));
    }
    let enseignant = enseignant_affectable(&mut op, enseignant).await?;
    let aujourd_hui = aujourd_hui(&mut op).await?;
    let poste = Poste::Cours {
        cours,
        classe: cible.classe.class_id,
    };
    poste.accorder(&mut op, aujourd_hui).await?;
    let en_place: Option<EnPlace> = sqlx::query_as(
        "SELECT id, teacher_id, start_date, end_date FROM teaching_assignments
         WHERE tenant_id = $1 AND class_subject_id = $2 AND status = 'active' FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(cours)
    .fetch_optional(&mut *op)
    .await?;
    let dates = regler(
        &annee,
        aujourd_hui,
        (saisie.start_date, saisie.end_date),
        en_place.as_ref(),
        saisie.replaces_id,
        enseignant.id,
    )?;
    if dates.prevue {
        poste.refuser_deja_prevu(&mut op).await?;
    }
    poste
        .regler_remplacements(&mut op, &dates, aujourd_hui)
        .await?;

    let avant = match (&en_place, dates.precedente) {
        (Some(affectation), Some(fin)) => {
            let avant = une(&mut op, COURS, affectation.id).await?;
            sqlx::query(
                "UPDATE teaching_assignments
                 SET status = 'ended', end_date = $3, version = version + 1, updated_at = now()
                 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(acteur.tenant_id())
            .bind(affectation.id)
            .bind(fin)
            .execute(&mut *op)
            .await?;
            Some(avant)
        }
        _ => None,
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO teaching_assignments
             (id, tenant_id, academic_year_id, class_subject_id, teacher_id, weekly_hours,
              start_date, end_date, status, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(cours)
    .bind(enseignant.id)
    .bind(heures)
    .bind(dates.debut)
    .bind(dates.fin)
    .bind(dates.statut())
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await
    .map_err(|erreur| {
        ErreurApi::contrainte(
            erreur,
            &[(
                "teaching_assignments_actif_unique",
                "CONCURRENT_UPDATE",
                "Ce cours vient d'être confié à quelqu'un. Rechargez la page.",
            )],
        )
    })?;
    let mut corps = une(&mut op, COURS, id).await?;
    op.auditer(
        "assignment.course_set",
        "teaching_assignment",
        Some(id),
        avant.as_ref().map(pour_audit).as_ref(),
        Some(&pour_audit(&corps)),
    )
    .await?;
    let remplacee = en_place
        .filter(|_| !dates.prevue)
        .map(|affectation| affectation.id);
    if let Some(remplacee) = remplacee {
        prevenir(&mut op, COURS, remplacee, false).await?;
    }
    prevenir(&mut op, COURS, id, true).await?;
    let mut alertes: Vec<Value> = cible
        .classe
        .alerte_niveau(&enseignant)
        .into_iter()
        .collect();
    // L'emploi du temps garde l'enseignant inscrit lors de sa saisie.
    let ancien_planifie: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM timetable_entries te
           JOIN timetables tt ON tt.tenant_id = te.tenant_id AND tt.id = te.timetable_id
           LEFT JOIN academic_periods pe
             ON pe.tenant_id = tt.tenant_id AND pe.id = tt.academic_period_id
          WHERE te.tenant_id = $1 AND te.class_subject_id = $2 AND te.teacher_id <> $3
            AND tt.status IN ('draft', 'published')
            -- La grille d'une période close dit vrai : il y enseignait.
            AND (pe.id IS NULL OR pe.status IN ('planned', 'open')))",
    )
    .bind(acteur.tenant_id())
    .bind(cours)
    .bind(enseignant.id)
    .fetch_one(&mut *op)
    .await?;
    // Un changement à venir ne périme rien aujourd'hui.
    if ancien_planifie && !dates.prevue {
        alertes.push(json!({
            "code": "TIMETABLE_OUTDATED",
            "message": "L'emploi du temps de cette classe prévoit encore l'ancien enseignant.",
        }));
    }
    let nom = enseignant.personne.affiche();
    alertes.extend(simultanes::alerte(&mut op, cours, enseignant.id, &nom, None).await?);
    op.valider().await?;
    corps["replaced_id"] = json!(remplacee);
    corps["warnings"] = json!(alertes);
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

#[derive(Debug, Deserialize)]
pub struct FinAffectation {
    end_date: Option<NaiveDate>,
}

/// Affectation qu'on termine ou qu'on corrige, verrouillée.
#[derive(sqlx::FromRow)]
struct Existante {
    objet: Uuid,
    class_id: Uuid,
    academic_year_id: Uuid,
    start_date: NaiveDate,
    status: String,
    version: i64,
}

/// Les deux sortes d'affectation : mêmes règles, deux tables.
struct Table {
    lire: &'static str,
    clore: &'static str,
    corriger: &'static str,
    /// Lecture d'une ligne pour la réponse, l'audit et l'avis.
    ligne: &'static str,
    ressource: &'static str,
    action_fin: &'static str,
    action_correction: &'static str,
}

const TABLE_TITULARIATS: Table = Table {
    lire: "SELECT class_id AS objet, class_id, academic_year_id, start_date, status, version
           FROM homeroom_assignments WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    clore: "UPDATE homeroom_assignments
            SET status = $3, end_date = coalesce($4, end_date), version = version + 1,
                updated_at = now()
            WHERE tenant_id = $1 AND id = $2",
    corriger: "UPDATE homeroom_assignments
               SET end_date = $3, version = version + 1, updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND $4::numeric IS NULL",
    ligne: TITULARIATS,
    ressource: "homeroom_assignment",
    action_fin: "assignment.homeroom_ended",
    action_correction: "assignment.homeroom_set",
};

const TABLE_COURS: Table = Table {
    lire: "SELECT k.id AS objet, k.class_id, a.academic_year_id, a.start_date, a.status, a.version
           FROM teaching_assignments a
           JOIN class_subjects k ON k.tenant_id = a.tenant_id AND k.id = a.class_subject_id
           WHERE a.tenant_id = $1 AND a.id = $2 FOR UPDATE OF a",
    clore: "UPDATE teaching_assignments
            SET status = $3, end_date = coalesce($4, end_date), version = version + 1,
                updated_at = now()
            WHERE tenant_id = $1 AND id = $2",
    corriger: "UPDATE teaching_assignments
               SET end_date = $3, weekly_hours = $4, version = version + 1, updated_at = now()
               WHERE tenant_id = $1 AND id = $2",
    ligne: COURS,
    ressource: "teaching_assignment",
    action_fin: "assignment.course_ended",
    action_correction: "assignment.course_set",
};

/// Affectation à écrire, avec l'année encore ouverte et la date du jour ramenée dedans.
/// Hors du périmètre de gestion, elle est réputée absente.
async fn existante(
    op: &mut Operation<'_>,
    table: &Table,
    id: Uuid,
) -> Result<(Existante, Annee, NaiveDate), ErreurApi> {
    let absente = || ErreurApi::introuvable("Affectation introuvable.");
    let tenant_id = op.acteur.tenant_id();
    let aujourd_hui = aujourd_hui(op).await?;
    let lire = || sqlx::query_as(table.lire).bind(tenant_id).bind(id);
    let vue: Existante = lire()
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(absente)?;
    if !Portee::charger(op).await?.gere(vue.class_id) {
        return Err(absente());
    }
    sqlx::query("SELECT accorder_affectations($1, $2, $3)")
        .bind(tenant_id)
        .bind(aujourd_hui)
        .bind(vue.objet)
        .execute(&mut **op)
        .await?;
    // Mise d'accord avec ses dates, elle n'a été modifiée par personne : la version à
    // comparer est celle que l'écran a pu lire.
    let affectation = Existante {
        version: vue.version,
        ..lire().fetch_one(&mut **op).await?
    };
    if !matches!(
        affectation.status.as_str(),
        "planned" | "active" | "suspended"
    ) {
        return Err(ErreurApi::conflit(
            "ASSIGNMENT_NOT_ACTIVE",
            "Cette affectation est déjà terminée.",
        ));
    }
    let annee = annees::charger(op, Some(affectation.academic_year_id)).await?;
    annee.exiger_ouverte()?;
    let limite = annee
        .date_par_defaut(aujourd_hui)
        .max(affectation.start_date);
    Ok((affectation, annee, limite))
}

/// Termine une affectation : tout de suite, à une date passée, ou plus tard. Un
/// changement qui n'a pas commencé est annulé.
async fn terminer(
    acteur: &Acteur,
    etat: &AppState,
    id: Uuid,
    saisie: FinAffectation,
    table: &Table,
) -> Resultat {
    let mut op = acteur.ouvrir(etat, GESTION).await?;
    let (affectation, annee, limite) = existante(&mut op, table, id).await?;
    let (statut, fin) = if affectation.status == "planned" {
        ("cancelled", None)
    } else {
        let fin = saisie.end_date.unwrap_or(limite);
        // Suspendue, elle n'est pas en cours : lui promettre une fin n'aurait pas de sens.
        let derniere = if affectation.status == "active" {
            annee.end_date.max(limite)
        } else {
            limite
        };
        if fin < affectation.start_date || fin > derniere {
            return Err(regle_champ(
                "END_DATE_OUT_OF_RANGE",
                "end_date",
                format!(
                    "Choisissez une date du {} au {}.",
                    jour(affectation.start_date),
                    jour(derniere)
                ),
            ));
        }
        let statut = if fin > limite { "active" } else { "ended" };
        (statut, Some(fin))
    };
    let avant = une(&mut op, table.ligne, id).await?;
    sqlx::query(table.clore)
        .bind(acteur.tenant_id())
        .bind(id)
        .bind(statut)
        .bind(fin)
        .execute(&mut *op)
        .await?;
    let corps = une(&mut op, table.ligne, id).await?;
    op.auditer(
        table.action_fin,
        table.ressource,
        Some(id),
        Some(&pour_audit(&avant)),
        Some(&pour_audit(&corps)),
    )
    .await?;
    if statut == "cancelled" {
        prevenir_annulation(&mut op, table.ligne, id).await?;
    } else {
        prevenir(&mut op, table.ligne, id, false).await?;
    }
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// Le changement annoncé n'aura pas lieu.
async fn prevenir_annulation(
    op: &mut Operation<'_>,
    requete: &'static str,
    id: Uuid,
) -> Result<(), ErreurApi> {
    let ligne = relire(op, requete, id).await?;
    let (classe, date) = (&ligne.class_name, jour(ligne.start_date));
    let corps = match &ligne.subject_name {
        Some(matiere) => format!(
            "Changement annulé : le cours {matiere} de la classe {classe}, prévu à partir du \
             {date}, ne vous sera pas confié."
        ),
        None => format!(
            "Changement annulé : vous ne serez pas titulaire de la classe {classe} à partir du \
             {date}."
        ),
    };
    avis::prevenir(op, ligne.personne.person_id, &corps, None).await
}

/// `POST /staff/assignments/homeroom/{id}/end`
pub async fn terminer_titulariat(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<FinAffectation>,
) -> Resultat {
    terminer(&acteur, &etat, id, saisie, &TABLE_TITULARIATS).await
}

/// `POST /staff/assignments/courses/{id}/end`
pub async fn terminer_cours(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<FinAffectation>,
) -> Resultat {
    terminer(&acteur, &etat, id, saisie, &TABLE_COURS).await
}

#[derive(Debug, Deserialize)]
pub struct Correction {
    /// Vide : jusqu'à la fin de l'année.
    end_date: Option<NaiveDate>,
    /// Vide : les heures du cours. Sans objet pour un titulaire.
    weekly_hours: Option<Decimal>,
    version: i64,
}

/// Corrige les heures ou la fin prévue d'une affectation, sans la refaire.
async fn corriger(
    acteur: &Acteur,
    etat: &AppState,
    id: Uuid,
    saisie: Correction,
    table: &Table,
) -> Resultat {
    let mut op = acteur.ouvrir(etat, GESTION).await?;
    let mut controle = Controle::default();
    let heures = controle.heures("weekly_hours", saisie.weekly_hours);
    controle.verifier()?;
    let (affectation, annee, limite) = existante(&mut op, table, id).await?;
    exiger_version(saisie.version, affectation.version)?;
    if let Some(fin) = saisie.end_date {
        verifier_fin(fin, limite, &annee)?;
    }
    let avant = une(&mut op, table.ligne, id).await?;
    sqlx::query(table.corriger)
        .bind(acteur.tenant_id())
        .bind(id)
        .bind(saisie.end_date)
        .bind(heures)
        .execute(&mut *op)
        .await?;
    let corps = une(&mut op, table.ligne, id).await?;
    op.auditer(
        table.action_correction,
        table.ressource,
        Some(id),
        Some(&pour_audit(&avant)),
        Some(&pour_audit(&corps)),
    )
    .await?;
    if avant["end_date"] != corps["end_date"] {
        prevenir(&mut op, table.ligne, id, true).await?;
    }
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// `PUT /staff/assignments/homeroom/{id}`
pub async fn corriger_titulariat(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(mut saisie): Corps<Correction>,
) -> Resultat {
    saisie.weekly_hours = None;
    corriger(&acteur, &etat, id, saisie, &TABLE_TITULARIATS).await
}

/// `PUT /staff/assignments/courses/{id}`
pub async fn corriger_cours(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Correction>,
) -> Resultat {
    corriger(&acteur, &etat, id, saisie, &TABLE_COURS).await
}

/// Affectation touchée par un changement de situation de l'employé.
#[derive(Debug, sqlx::FromRow)]
pub struct Touchee {
    pub id: Uuid,
    pub class_id: Uuid,
    pub class_name: String,
    pub subject_id: Option<Uuid>,
    pub subject_name: Option<String>,
    pub weekly_hours: Option<Decimal>,
    pub status: String,
    /// Une affectation suspendue se reprend si le cours est resté libre et sa fin à venir.
    pub restorable: bool,
}

impl Touchee {
    pub fn en_json(&self) -> Value {
        let mut valeur = json!({
            "assignment_id": self.id,
            "class": { "id": self.class_id, "display_name": self.class_name },
        });
        if self.subject_id.is_some() {
            valeur["subject"] = json!({ "id": self.subject_id, "name": self.subject_name });
            valeur["weekly_hours"] = json!(self.weekly_hours);
        }
        valeur
    }
}

#[derive(Debug, Default)]
pub struct Retrait {
    pub cours: Vec<Touchee>,
    pub titulariats: Vec<Touchee>,
}

impl Retrait {
    /// Ce cours, ou cette classe comme titulaire quand la matière est vide.
    pub fn contient(&self, classe: Uuid, matiere: Option<Uuid>) -> bool {
        let postes = if matiere.is_some() {
            &self.cours
        } else {
            &self.titulariats
        };
        postes
            .iter()
            .any(|poste| poste.class_id == classe && poste.subject_id == matiere)
    }

    pub fn pour_audit(&self) -> Value {
        json!({
            "courses": self.cours.iter().map(Touchee::en_json).collect::<Vec<_>>(),
            "homerooms": self.titulariats.iter().map(Touchee::en_json).collect::<Vec<_>>(),
        })
    }
}

/// Affectations en cours, prévues ou suspendues de l'employé, toutes années comprises.
pub async fn en_cours(op: &mut Operation<'_>, employe: Uuid) -> Result<Retrait, ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    let cours = sqlx::query_as(
        "SELECT a.id, c.id AS class_id, c.display_name AS class_name, s.id AS subject_id,
                s.name AS subject_name, a.status,
                coalesce(a.weekly_hours, k.weekly_hours_override, o.weekly_hours) AS weekly_hours,
                a.status = 'suspended' AND k.active AND c.status <> 'archived'
                    AND y.status IN ('planned', 'active')
                    AND (a.end_date IS NULL
                         OR a.end_date >= (SELECT (now() AT TIME ZONE timezone)::date
                                             FROM tenant_courant()))
                    AND NOT EXISTS (SELECT 1 FROM teaching_assignments autre
                                     WHERE autre.tenant_id = a.tenant_id
                                       AND autre.class_subject_id = a.class_subject_id
                                       AND autre.status = 'active') AS restorable
         FROM teaching_assignments a
         JOIN teachers t ON t.tenant_id = a.tenant_id AND t.id = a.teacher_id
         JOIN academic_years y ON y.tenant_id = a.tenant_id AND y.id = a.academic_year_id
         JOIN class_subjects k ON k.tenant_id = a.tenant_id AND k.id = a.class_subject_id
         JOIN classes c ON c.tenant_id = k.tenant_id AND c.id = k.class_id
         JOIN subject_offerings o ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
         JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
         WHERE a.tenant_id = $1 AND t.employee_id = $2
           AND a.status IN ('active', 'suspended', 'planned')
         ORDER BY c.display_name, s.name",
    )
    .bind(tenant_id)
    .bind(employe)
    .fetch_all(&mut **op)
    .await?;
    let titulariats = sqlx::query_as(
        "SELECT h.id, c.id AS class_id, c.display_name AS class_name, NULL::uuid AS subject_id,
                NULL::text AS subject_name, NULL::numeric AS weekly_hours, h.status,
                false AS restorable
         FROM homeroom_assignments h
         JOIN teachers t ON t.tenant_id = h.tenant_id AND t.id = h.teacher_id
         JOIN classes c ON c.tenant_id = h.tenant_id AND c.id = h.class_id
         WHERE h.tenant_id = $1 AND t.employee_id = $2 AND h.status IN ('active', 'planned')
         ORDER BY c.display_name",
    )
    .bind(tenant_id)
    .bind(employe)
    .fetch_all(&mut **op)
    .await?;
    Ok(Retrait { cours, titulariats })
}

/// Change le statut de plusieurs cours affectés ; `fin` nulle pour une
/// suspension ou une reprise. Une affectation prévue est annulée : elle n'a pas eu
/// lieu.
pub async fn changer_cours(
    op: &mut Operation<'_>,
    ids: &[Uuid],
    statut: &str,
    fin: Option<NaiveDate>,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "UPDATE teaching_assignments
         SET status = CASE WHEN status = 'planned' THEN 'cancelled' ELSE $3 END,
             end_date = CASE WHEN status = 'planned' OR $4::date IS NULL THEN end_date
                             ELSE greatest(start_date, least(end_date, $4)) END,
             version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = ANY($2) AND status IN ('active', 'suspended', 'planned')",
    )
    .bind(tenant_id)
    .bind(ids)
    .bind(statut)
    .bind(fin)
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Termine les titulariats donnés.
pub async fn terminer_titulariats(
    op: &mut Operation<'_>,
    ids: &[Uuid],
    fin: NaiveDate,
) -> Result<(), ErreurApi> {
    let tenant_id = op.acteur.tenant_id();
    sqlx::query(
        "UPDATE homeroom_assignments
         SET status = CASE WHEN status = 'planned' THEN 'cancelled' ELSE 'ended' END,
             end_date = CASE WHEN status = 'planned' THEN end_date
                             ELSE greatest(start_date, $3::date) END,
             version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND id = ANY($2) AND status IN ('active', 'planned')",
    )
    .bind(tenant_id)
    .bind(ids)
    .bind(fin)
    .execute(&mut **op)
    .await?;
    Ok(())
}

pub fn identifiants(affectations: &[Touchee]) -> Vec<Uuid> {
    affectations
        .iter()
        .map(|affectation| affectation.id)
        .collect()
}

/// Termine toutes les affectations de l'employé (fin de contrat).
pub async fn retirer(
    op: &mut Operation<'_>,
    employe: Uuid,
    fin: NaiveDate,
) -> Result<Retrait, ErreurApi> {
    let retrait = en_cours(op, employe).await?;
    changer_cours(op, &identifiants(&retrait.cours), "ended", Some(fin)).await?;
    terminer_titulariats(op, &identifiants(&retrait.titulariats), fin).await?;
    let jour_meme = aujourd_hui(op).await?;
    let remplacements = remplacements::de_l_employe(op, employe, jour_meme).await?;
    remplacements::arreter(op, &remplacements.assures, jour_meme, true).await?;
    if !(retrait.cours.is_empty() && retrait.titulariats.is_empty()) {
        let personne: Uuid =
            sqlx::query_scalar("SELECT person_id FROM employees WHERE tenant_id = $1 AND id = $2")
                .bind(op.acteur.tenant_id())
                .bind(employe)
                .fetch_one(&mut **op)
                .await?;
        let corps = format!(
            "Vos cours et vos classes vous sont retirés après le {}, à la fin de votre contrat.",
            jour(fin)
        );
        avis::prevenir(op, personne, &corps, None).await?;
    }
    Ok(retrait)
}

#[derive(Debug, Deserialize)]
pub struct FiltresVue {
    year_id: Option<Uuid>,
    class_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct LigneClasse {
    id: Uuid,
    display_name: String,
    grade_id: Uuid,
    grade_name: String,
    homeroom_id: Option<Uuid>,
    homeroom_since: Option<NaiveDate>,
    homeroom_until: Option<NaiveDate>,
    homeroom_version: Option<i64>,
    teacher_id: Option<Uuid>,
    teacher_name: Option<String>,
    /// Changement prévu, `{id, start_date, end_date, version, teacher}`.
    next: Option<Value>,
}

#[derive(sqlx::FromRow)]
struct LigneCours {
    id: Uuid,
    class_id: Uuid,
    subject_id: Uuid,
    subject_code: String,
    subject_name: String,
    is_optional: bool,
    weekly_hours: Option<Decimal>,
    assignment_id: Option<Uuid>,
    assignment_status: Option<String>,
    assignment_since: Option<NaiveDate>,
    assignment_until: Option<NaiveDate>,
    assignment_hours: Option<Decimal>,
    assignment_version: Option<i64>,
    teacher_id: Option<Uuid>,
    teacher_name: Option<String>,
    /// Changement prévu, `{id, start_date, end_date, version, teacher}`.
    next: Option<Value>,
}

impl LigneCours {
    fn est_pourvu(&self) -> bool {
        self.assignment_status.as_deref() == Some("active")
    }

    fn en_json(&self, remplacements: &[Value]) -> Value {
        json!({
            "class_subject_id": self.id,
            "subject": {
                "id": self.subject_id, "code": self.subject_code, "name": self.subject_name,
            },
            "is_optional": self.is_optional,
            "weekly_hours": self.weekly_hours,
            "assignment": self.assignment_id.map(|id| json!({
                "id": id,
                "status": self.assignment_status,
                "start_date": self.assignment_since,
                "end_date": self.assignment_until,
                // Heures propres à cette personne ; nul : celles du cours.
                "weekly_hours": self.assignment_hours,
                "version": self.assignment_version,
                "teacher": { "id": self.teacher_id, "display_name": self.teacher_name },
            })),
            "next": self.next,
            "replacements": remplacements,
        })
    }
}

/// `GET /staff/assignments/overview` : par classe, le titulaire et l'enseignant de
/// chaque cours aujourd'hui, le changement prévu, et les remplacements en cours ou à
/// venir. Un cours dont l'enseignant est suspendu compte comme non pourvu.
pub async fn vue_par_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Filtres(filtres): Filtres<FiltresVue>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &LECTURE).await?;
    let annee = annees::charger(&mut op, filtres.year_id).await?;
    let portee = Portee::charger(&mut op).await?;
    let aujourd_hui = aujourd_hui(&mut op).await?;
    // Une année passée ou à venir se montre à son dernier ou à son premier jour.
    let jour = annee.date_par_defaut(aujourd_hui);
    let classes: Vec<LigneClasse> = sqlx::query_as(
        "SELECT c.id, c.display_name, g.id AS grade_id, g.name AS grade_name,
                h.id AS homeroom_id, h.start_date AS homeroom_since,
                h.end_date AS homeroom_until, h.version AS homeroom_version, h.teacher_id,
                concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
                    AS teacher_name,
                (SELECT jsonb_build_object('id', n.id, 'start_date', n.start_date,
                            'end_date', n.end_date, 'version', n.version,
                            'teacher', jsonb_build_object('id', n.teacher_id, 'display_name',
                                concat_ws(' ', np.last_name, nullif(np.middle_name, ''),
                                          np.first_name)))
                   FROM homeroom_assignments n
                   JOIN teachers nt ON nt.tenant_id = n.tenant_id AND nt.id = n.teacher_id
                   JOIN persons np ON np.tenant_id = nt.tenant_id AND np.id = nt.person_id
                  WHERE n.tenant_id = c.tenant_id AND n.class_id = c.id
                    AND n.status = 'planned' AND n.start_date > $4) AS next
         FROM classes c
         JOIN grades g ON g.tenant_id = c.tenant_id AND g.id = c.grade_id
         JOIN cycles y ON y.tenant_id = g.tenant_id AND y.id = g.cycle_id
         JOIN tenant_education_levels l
           ON l.tenant_id = y.tenant_id AND l.id = y.education_level_id
         LEFT JOIN classes_affectees($1, $4) h ON h.class_id = c.id
         LEFT JOIN teachers t ON t.tenant_id = h.tenant_id AND t.id = h.teacher_id
         LEFT JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND c.status <> 'archived'
           AND ($3::uuid IS NULL OR c.id = $3)
         ORDER BY array_position(ARRAY['maternelle', 'primaire', 'secondaire'], l.level_code),
                  y.sequence, g.sequence, c.display_name",
    )
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(filtres.class_id)
    .bind(jour)
    .fetch_all(&mut *op)
    .await?;
    let cours: Vec<LigneCours> = sqlx::query_as(
        "SELECT k.id, k.class_id, s.id AS subject_id, s.code AS subject_code,
                s.name AS subject_name, k.is_optional,
                coalesce(a.weekly_hours, k.weekly_hours_override, o.weekly_hours) AS weekly_hours,
                a.id AS assignment_id,
                CASE a.status WHEN 'planned' THEN 'active' ELSE a.status END AS assignment_status,
                a.start_date AS assignment_since, a.end_date AS assignment_until,
                a.weekly_hours AS assignment_hours, a.version AS assignment_version, a.teacher_id,
                concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
                    AS teacher_name,
                (SELECT jsonb_build_object('id', n.id, 'start_date', n.start_date,
                            'end_date', n.end_date, 'version', n.version,
                            'teacher', jsonb_build_object('id', n.teacher_id, 'display_name',
                                concat_ws(' ', np.last_name, nullif(np.middle_name, ''),
                                          np.first_name)))
                   FROM teaching_assignments n
                   JOIN teachers nt ON nt.tenant_id = n.tenant_id AND nt.id = n.teacher_id
                   JOIN persons np ON np.tenant_id = nt.tenant_id AND np.id = nt.person_id
                  WHERE n.tenant_id = k.tenant_id AND n.class_subject_id = k.id
                    AND n.status = 'planned' AND n.start_date > $4) AS next
         FROM class_subjects k
         JOIN classes c ON c.tenant_id = k.tenant_id AND c.id = k.class_id
         JOIN subject_offerings o ON o.tenant_id = k.tenant_id AND o.id = k.subject_offering_id
         JOIN subjects s ON s.tenant_id = o.tenant_id AND s.id = o.subject_id
         LEFT JOIN LATERAL (
             SELECT * FROM (
                 SELECT v.* FROM cours_affectes($1, $4) v WHERE v.class_subject_id = k.id
                 UNION ALL
                 SELECT x.* FROM teaching_assignments x
                  WHERE x.tenant_id = k.tenant_id AND x.class_subject_id = k.id
                    AND x.status = 'suspended') x
             ORDER BY x.status = 'suspended', x.start_date DESC LIMIT 1
         ) a ON true
         LEFT JOIN teachers t ON t.tenant_id = k.tenant_id AND t.id = a.teacher_id
         LEFT JOIN persons p ON p.tenant_id = t.tenant_id AND p.id = t.person_id
         WHERE k.tenant_id = $1 AND c.academic_year_id = $2 AND c.status <> 'archived'
           AND k.active AND ($3::uuid IS NULL OR c.id = $3)
         ORDER BY k.is_optional, s.name",
    )
    .bind(acteur.tenant_id())
    .bind(annee.id)
    .bind(filtres.class_id)
    .bind(jour)
    .fetch_all(&mut *op)
    .await?;
    let critere = Critere {
        annee: Some(annee.id),
        classe: filtres.class_id,
        ..Critere::default()
    };
    let mut remplacements: HashMap<(Uuid, Option<Uuid>), Vec<Value>> = HashMap::new();
    // Du plus proche au plus lointain, l'ordre où on les attend.
    for ligne in remplacements::ouverts(&mut op, critere, aujourd_hui)
        .await?
        .iter()
        .rev()
    {
        remplacements
            .entry((ligne.class_id, ligne.class_subject_id))
            .or_default()
            .push(ligne.en_json(aujourd_hui));
    }
    op.valider().await?;
    let remplacements_de = |classe: Uuid, cours: Option<Uuid>| -> &[Value] {
        remplacements
            .get(&(classe, cours))
            .map_or(&[], Vec::as_slice)
    };

    let mut par_classe: HashMap<Uuid, Vec<LigneCours>> = HashMap::new();
    for ligne in cours {
        par_classe.entry(ligne.class_id).or_default().push(ligne);
    }
    let (mut nombre_cours, mut a_pourvoir, mut sans_titulaire) = (0, 0, 0);
    let items: Vec<Value> = classes
        .iter()
        .filter(|classe| portee.voit(classe.id))
        .map(|classe| {
            let cours = par_classe.remove(&classe.id).unwrap_or_default();
            let vacants = cours.iter().filter(|cours| !cours.est_pourvu()).count();
            nombre_cours += cours.len();
            a_pourvoir += vacants;
            sans_titulaire += usize::from(classe.homeroom_id.is_none());
            json!({
                "class": { "id": classe.id, "display_name": classe.display_name },
                "grade": { "id": classe.grade_id, "name": classe.grade_name },
                "editable": portee.gere(classe.id),
                "homeroom": classe.homeroom_id.map(|id| json!({
                    "id": id,
                    "start_date": classe.homeroom_since,
                    "end_date": classe.homeroom_until,
                    "version": classe.homeroom_version,
                    "teacher": { "id": classe.teacher_id, "display_name": classe.teacher_name },
                })),
                "homeroom_next": classe.next,
                "homeroom_replacements": remplacements_de(classe.id, None),
                "courses": cours
                    .iter()
                    .map(|cours| cours.en_json(remplacements_de(classe.id, Some(cours.id))))
                    .collect::<Vec<_>>(),
                "unassigned_count": vacants,
            })
        })
        .collect();
    Ok(Json(json!({
        "year": annee.en_json(),
        "summary": {
            "classes": items.len(),
            "courses": nombre_cours,
            "unassigned_courses": a_pourvoir,
            "classes_without_homeroom": sans_titulaire,
        },
        "items": items,
    }))
    .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(texte: &str) -> NaiveDate {
        texte.parse().expect("date")
    }

    fn annee() -> Annee {
        Annee {
            id: Uuid::nil(),
            name: "2026-2027".into(),
            status: "active".into(),
            start_date: date("2026-09-07"),
            end_date: date("2027-07-02"),
        }
    }

    fn en_place(debut: &str) -> EnPlace {
        EnPlace {
            id: Uuid::from_u128(1),
            teacher_id: Uuid::from_u128(2),
            start_date: date(debut),
            end_date: None,
        }
    }

    #[test]
    fn un_remplacement_termine_la_veille_sans_preceder_le_debut() {
        let nouveau = Uuid::from_u128(3);
        let ancien = en_place("2026-09-07");
        let jour = date("2026-12-24");
        let regler =
            |ancien| regler(&annee(), jour, (None, None), Some(ancien), None, nouveau).expect("ok");
        let dates = regler(&ancien);
        assert_eq!(
            (dates.debut, dates.precedente, dates.statut()),
            (jour, Some(date("2026-12-23")), "active")
        );
        // Correction le jour même : les deux affectations portent cette date.
        assert_eq!(regler(&en_place("2026-12-24")).precedente, Some(jour));
    }

    #[test]
    fn dates_doublon_et_affectation_changee_sont_refuses() {
        let nouveau = Uuid::from_u128(3);
        let jour = date("2026-12-24");
        let ancien = en_place("2026-10-01");
        let refus = |debut: Option<&str>, fin: Option<&str>, attendue, enseignant| {
            regler(
                &annee(),
                jour,
                (debut.map(date), fin.map(date)),
                Some(&ancien),
                attendue,
                enseignant,
            )
            .expect_err("refus")
            .code()
            .to_string()
        };
        for hors_annee in ["2027-07-03", "2026-08-01"] {
            assert_eq!(
                refus(Some(hors_annee), None, None, nouveau),
                "START_DATE_OUT_OF_RANGE"
            );
        }
        assert_eq!(
            refus(Some("2026-09-15"), None, None, nouveau),
            "START_BEFORE_CURRENT"
        );
        // Finie avant d'avoir servi, ou après l'année.
        for fin in ["2026-12-23", "2027-07-03"] {
            assert_eq!(
                refus(Some("2026-12-01"), Some(fin), None, nouveau),
                "END_DATE_OUT_OF_RANGE"
            );
        }
        assert_eq!(
            refus(Some("2027-01-11"), Some("2027-01-10"), None, nouveau),
            "END_DATE_OUT_OF_RANGE"
        );
        assert_eq!(
            refus(None, None, None, ancien.teacher_id),
            "ALREADY_ASSIGNED"
        );
        assert_eq!(refus(None, None, Some(None), nouveau), "VERSION_CONFLICT");
    }

    #[test]
    fn une_affectation_a_venir_laisse_celle_en_place_courir() {
        let ancien = en_place("2026-09-07");
        let jour = date("2026-12-24");
        let prevue = |en_place: &EnPlace, enseignant| {
            regler(
                &annee(),
                jour,
                (Some(date("2027-01-11")), None),
                Some(en_place),
                None,
                enseignant,
            )
        };
        let dates = prevue(&ancien, Uuid::from_u128(3)).expect("prévue");
        assert_eq!((dates.precedente, dates.statut()), (None, "planned"));
        // La même personne ne reprend qu'après une fin déjà fixée.
        assert!(prevue(&ancien, ancien.teacher_id).is_err());
        let finie = EnPlace {
            end_date: Some(date("2026-12-31")),
            ..en_place("2026-09-07")
        };
        assert!(prevue(&finie, finie.teacher_id).is_ok());
    }

    #[test]
    fn avant_la_rentree_l_affectation_prend_la_date_de_debut_de_l_annee() {
        let dates = regler(
            &annee(),
            date("2026-08-10"),
            (None, None),
            None,
            Some(None),
            Uuid::from_u128(3),
        )
        .expect("préparation");
        assert_eq!(
            (dates.debut, dates.statut()),
            (date("2026-09-07"), "active")
        );
    }

    #[test]
    fn le_profil_est_compare_au_niveau_de_la_classe() {
        assert!(niveau_adapte("both", "maternelle"));
        assert!(niveau_adapte("fundamental", "primaire"));
        assert!(!niveau_adapte("fundamental", "secondaire"));
        assert!(!niveau_adapte("secondary", "primaire"));
    }
}
