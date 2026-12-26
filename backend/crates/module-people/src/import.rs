//! Importer ses élèves depuis un fichier (FR-STD-014, US-07-07, US-23-01).
//!
//! Déposer, relire, corriger, confirmer. Le fichier déposé devient un brouillon : ses
//! lignes attendent dans des tables à part, et aucun élève n'existe avant la
//! confirmation. Les lignes bonnes s'importent ensemble, ou pas du tout ; les autres
//! restent à corriger. Un import s'annule en bloc tant que ses élèves n'ont pas servi.

use std::collections::{BTreeMap, HashMap};

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Utc};
use kernel::texte::nom_affiche;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::{
    Acteur, AppState, CleIdempotence, Corps, ErreurApi, Operation, Pagination, Resultat, page,
};
use sqlx::FromRow;
use tracing::Instrument;
use uuid::Uuid;

use self::analyse::{Analyse, Classe, Doublon, Etat, Ligne, Reperes};
use self::colonnes::Valeurs;
use self::modele::Format;
use crate::commun::{Controle, Identifiant, classe_ref};
use crate::doublons;
use crate::eleves::lignes_des_eleves;

mod analyse;
mod classeur;
mod colonnes;
mod ecriture;
mod fichier;
mod modele;

/// Un brouillon oublié porte des noms d'enfants : ses lignes s'effacent après ce délai.
const OUBLI_JOURS: i32 = 30;
const PORTEE: &str = "people.student_import";

/// Le droit de créer un élève et de l'inscrire, et pour toute l'école : un fichier ne
/// s'arrête pas aux classes d'un rôle limité. Pas `ouvrir_etablissement` : le site en
/// déduirait qu'un tel rôle ne crée aucun élève (`PERMISSIONS_COMMUNES`).
async fn ouvrir<'a>(acteur: &'a Acteur, etat: &'a AppState) -> Result<Operation<'a>, ErreurApi> {
    let mut op = acteur.ouvrir(etat, "student.create").await?;
    op.exiger("enrollment.create")?;
    for permission in ["student.create", "enrollment.create"] {
        if !op.perimetre(permission).await?.complet {
            return Err(ErreurApi::interdit());
        }
    }
    Ok(op)
}

#[derive(FromRow)]
struct Import {
    id: Uuid,
    academic_year_id: Uuid,
    year_name: String,
    file_name: String,
    ignored_columns: Vec<String>,
    status: String,
    imported_count: i32,
    pending_count: i64,
    created_at: DateTime<Utc>,
    created_by: Uuid,
    created_by_label: Option<String>,
    confirmed_at: Option<DateTime<Utc>>,
    cancelled_at: Option<DateTime<Utc>>,
    version: i64,
    /// Un import confirmé du même fichier, octet pour octet.
    already_imported_at: Option<DateTime<Utc>>,
}

macro_rules! imports {
    ($suite:literal) => {
        concat!(
            "SELECT i.id, i.academic_year_id, y.name AS year_name, i.file_name, i.ignored_columns,
                    i.status, i.imported_count, i.created_at, i.created_by,
                    l.label AS created_by_label, i.confirmed_at, i.cancelled_at, i.version,
                    (SELECT count(*) FROM student_import_rows r
                      WHERE r.tenant_id = i.tenant_id AND r.import_id = i.id
                        AND r.student_id IS NULL AND r.decision IS DISTINCT FROM 'skip')
                      AS pending_count,
                    (SELECT max(a.confirmed_at) FROM student_imports a
                      WHERE a.tenant_id = i.tenant_id AND a.id <> i.id AND a.status = 'imported'
                        AND a.file_sha256 = i.file_sha256) AS already_imported_at
             FROM student_imports i
             JOIN academic_years y ON y.tenant_id = i.tenant_id AND y.id = i.academic_year_id
             LEFT JOIN LATERAL libelles_comptes(ARRAY[i.created_by]) l ON true
             WHERE i.tenant_id = $1 ",
            $suite
        )
    };
}

impl Import {
    async fn charger(op: &mut Operation<'_>, id: Uuid) -> Result<Self, ErreurApi> {
        sqlx::query_as(imports!("AND i.id = $2"))
            .bind(op.acteur.tenant_id())
            .bind(id)
            .fetch_optional(&mut **op)
            .await?
            .ok_or_else(|| ErreurApi::introuvable("Import introuvable."))
    }

    /// Un seul geste à la fois sur un import, et un import annulé ne bouge plus.
    async fn verrouiller(op: &mut Operation<'_>, id: Uuid) -> Result<Self, ErreurApi> {
        sqlx::query("SELECT 1 FROM student_imports WHERE tenant_id = $1 AND id = $2 FOR UPDATE")
            .bind(op.acteur.tenant_id())
            .bind(id)
            .execute(&mut **op)
            .await?;
        let import = Self::charger(op, id).await?;
        if import.status == "cancelled" {
            return Err(ErreurApi::conflit(
                "IMPORT_CANCELLED",
                "Cet import a été annulé. Déposez le fichier de nouveau.",
            ));
        }
        Ok(import)
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "file_name": self.file_name,
            "status": self.status,
            "academic_year": { "id": self.academic_year_id, "name": self.year_name },
            "created_at": self.created_at,
            "created_by": { "user_id": self.created_by, "label": self.created_by_label },
            "confirmed_at": self.confirmed_at,
            "cancelled_at": self.cancelled_at,
            "imported_count": self.imported_count,
            "pending_count": self.pending_count,
        })
    }
}

/// Un import lu avec l'école du moment.
struct Lecture {
    import: Import,
    lignes: Vec<Ligne>,
    analyses: Vec<Analyse>,
    reperes: Reperes,
    capacite_bloquante: bool,
}

impl Lecture {
    async fn nouvelle(op: &mut Operation<'_>, import: Import) -> Result<Self, ErreurApi> {
        let tenant = op.acteur.tenant_id();
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT id, line, content, decision, student_id, version FROM student_import_rows
             WHERE tenant_id = $1 AND import_id = $2 ORDER BY line",
        )
        .bind(tenant)
        .bind(import.id)
        .fetch_all(&mut **op)
        .await?;
        let reperes = reperes(op, import.academic_year_id, &lignes).await?;
        let mut analyses = analyse::lire(&lignes, &reperes);
        let candidats = analyse::candidats(&analyses);
        // Sans élève à comparer, l'école n'a pas à être relue.
        let semblables = if candidats.is_empty() {
            Vec::new()
        } else {
            doublons::probables(op, candidats).await?
        };
        let semblables = semblables
            .into_iter()
            .map(|eleves| {
                eleves
                    .into_iter()
                    .map(|eleve| Doublon::Eleve(eleve.eleve, eleve.motifs))
                    .collect()
            })
            .collect();
        analyse::conclure(&lignes, &mut analyses, semblables, &reperes);
        let capacite_bloquante = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM class_settings
                             WHERE tenant_id = $1 AND capacity_policy = 'block')",
        )
        .bind(tenant)
        .fetch_one(&mut **op)
        .await?;
        Ok(Self {
            import,
            lignes,
            analyses,
            reperes,
            capacite_bloquante,
        })
    }

    fn a_l_etat(&self, etat: Etat) -> impl Iterator<Item = (&Ligne, &Analyse)> {
        self.lignes
            .iter()
            .zip(&self.analyses)
            .filter(move |(_, analyse)| analyse.etat == etat)
    }

    /// Noms de classe que l'école ne connaît pas, avec leur nombre de lignes : un seul
    /// geste les corrige toutes.
    fn classes_inconnues(&self) -> Vec<Value> {
        let mut inconnues: BTreeMap<&str, usize> = BTreeMap::new();
        for (ligne, _) in self.a_l_etat(Etat::Erreur) {
            if let Some(nom) = ligne.content.get("class")
                && self.reperes.classe(nom).is_none()
            {
                *inconnues.entry(nom).or_default() += 1;
            }
        }
        inconnues
            .iter()
            .map(|(nom, nombre)| json!({ "label": nom, "count": nombre }))
            .collect()
    }

    /// Classes que cet import remplirait au-delà de leurs places.
    fn classes_pleines(&self) -> Vec<Value> {
        let mut entrees: HashMap<Uuid, i64> = HashMap::new();
        for classe in self
            .a_l_etat(Etat::Prete)
            .filter_map(|(_, analyse)| analyse.fiche.classe)
        {
            *entrees.entry(classe).or_default() += 1;
        }
        self.reperes
            .classes
            .iter()
            .filter_map(|classe| {
                let demandees = *entrees.get(&classe.id)?;
                let capacite = i64::from(classe.capacite?);
                (classe.effectif + demandees > capacite).then(|| {
                    json!({
                        "class": classe_ref(Some(classe.id), Some(&classe.nom)),
                        "capacity": capacite,
                        "student_count": classe.effectif,
                        "requested": demandees,
                    })
                })
            })
            .collect()
    }

    fn resume(&self) -> Value {
        let mut nombres = json!({ "total": self.lignes.len() });
        for etat in Etat::TOUS {
            nombres[etat.code()] = json!(self.a_l_etat(etat).count());
        }
        let mut corps = self.import.json();
        corps["version"] = json!(self.import.version);
        corps["ignored_columns"] = json!(self.import.ignored_columns);
        corps["already_imported_at"] = json!(self.import.already_imported_at);
        corps["counts"] = nombres;
        // Ce que des lignes prêtes ont de particulier : personne n'en relit quatre cents.
        let pretes = || self.a_l_etat(Etat::Prete).map(|(_, analyse)| analyse);
        corps["noticed"] = json!(pretes().filter(|a| !a.avis.is_empty()).count());
        corps["without_class"] = json!(pretes().filter(|a| a.fiche.classe.is_none()).count());
        corps["unknown_classes"] = json!(self.classes_inconnues());
        corps["full_classes"] = json!(self.classes_pleines());
        corps["capacity_blocked"] = json!(self.capacite_bloquante);
        corps
    }

    /// Lignes voulues, avec les fiches des élèves qu'elles citent.
    async fn json_des_lignes(
        &self,
        op: &mut Operation<'_>,
        voulues: &[(&Ligne, &Analyse)],
    ) -> Result<Vec<Value>, ErreurApi> {
        let mut cites: Vec<Uuid> = Vec::new();
        for (ligne, analyse) in voulues {
            cites.extend(ligne.student_id);
            cites.extend(analyse.doublons.iter().filter_map(|doublon| match doublon {
                Doublon::Eleve(id, _) => Some(*id),
                Doublon::Ligne(..) => None,
            }));
        }
        let eleves = lignes_des_eleves(op, &cites).await?;
        Ok(voulues
            .iter()
            .map(|(ligne, analyse)| ligne_json(ligne, analyse, &eleves))
            .collect())
    }
}

fn ligne_json(ligne: &Ligne, analyse: &Analyse, eleves: &HashMap<Uuid, Value>) -> Value {
    let texte = |cle: &str| ligne.content.get(cle).map_or("", String::as_str);
    let eleve = ligne.student_id.and_then(|id| eleves.get(&id));
    let nom = eleve.map_or_else(
        || {
            json!(nom_affiche(
                texte("last_name"),
                Some(texte("middle_name")),
                texte("first_name")
            ))
        },
        |eleve| eleve["display_name"].clone(),
    );
    let constats = |liste: &[analyse::Constat]| -> Vec<Value> {
        liste.iter().map(analyse::Constat::json).collect()
    };
    let doublons: Vec<Value> = analyse
        .doublons
        .iter()
        .map(|doublon| match doublon {
            Doublon::Eleve(id, motifs) => {
                json!({ "student": eleves.get(id), "line": null, "reasons": motifs })
            }
            Doublon::Ligne(numero, nom, motifs) => json!({
                "student": null, "line": numero, "display_name": nom, "reasons": motifs,
            }),
        })
        .collect();
    json!({
        "line": ligne.line,
        "version": ligne.version,
        "state": analyse.etat.code(),
        "decision": ligne.decision,
        "display_name": nom,
        "values": ligne.content.0,
        "errors": constats(&analyse.erreurs),
        "notices": constats(&analyse.avis),
        "duplicates": doublons,
        "student": eleve,
    })
}

async fn classes_ouvertes(op: &mut Operation<'_>, annee: Uuid) -> Result<Vec<Classe>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT c.id, c.display_name AS nom, c.capacity AS capacite,
                (SELECT count(*) FROM enrollments e
                  WHERE e.tenant_id = c.tenant_id AND e.class_id = c.id AND e.status = 'active')
                  AS effectif
         FROM classes c
         WHERE c.tenant_id = $1 AND c.academic_year_id = $2 AND c.status = 'active'
         ORDER BY c.display_name, c.id",
    )
    .bind(op.acteur.tenant_id())
    .bind(annee)
    .fetch_all(&mut **op)
    .await?)
}

async fn categories(op: &mut Operation<'_>) -> Result<Vec<analyse::Categorie>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT id, code, name AS nom FROM student_categories
         WHERE tenant_id = $1 AND active ORDER BY name, id",
    )
    .bind(op.acteur.tenant_id())
    .fetch_all(&mut **op)
    .await?)
}

async fn reperes(
    op: &mut Operation<'_>,
    annee: Uuid,
    lignes: &[Ligne],
) -> Result<Reperes, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let saisis: Vec<&str> = lignes
        .iter()
        .filter_map(|ligne| ligne.content.get("matricule").map(String::as_str))
        .collect();
    let pris: Vec<(String, Uuid, String, Option<String>, String)> = sqlx::query_as(
        "SELECT s.matricule, s.id, p.last_name, p.middle_name, p.first_name
         FROM students s JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.tenant_id = $1 AND s.matricule = ANY($2)",
    )
    .bind(tenant)
    .bind(&saisis)
    .fetch_all(&mut **op)
    .await?;
    let tuteurs = sqlx::query_as(
        "SELECT g.id, p.search_name AS recherche, p.phone AS telephone, p.email
         FROM guardians g JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
         WHERE g.tenant_id = $1 AND g.status = 'active' ORDER BY g.created_at, g.id",
    )
    .bind(tenant)
    .fetch_all(&mut **op)
    .await?;
    let matricules = pris
        .into_iter()
        .map(|(matricule, id, nom, post_nom, prenom)| {
            let nom = nom_affiche(&nom, post_nom.as_deref(), &prenom);
            (matricule, (id, nom))
        })
        .collect();
    Ok(Reperes::nouveaux(
        classes_ouvertes(op, annee).await?,
        categories(op).await?,
        matricules,
        tuteurs,
    ))
}

/// Année des classes du fichier : celle demandée, sinon l'année en cours, sinon la
/// prochaine.
async fn annee_ouverte(
    op: &mut Operation<'_>,
    voulue: Option<&str>,
) -> Result<(Uuid, String), ErreurApi> {
    let mut controle = Controle::default();
    let voulue = controle.uuid("year_id", voulue);
    controle.terminer()?;
    sqlx::query_as(
        "SELECT id, name FROM academic_years
         WHERE tenant_id = $1 AND status IN ('active', 'planned') AND ($2::uuid IS NULL OR id = $2)
         ORDER BY status = 'active' DESC, start_date LIMIT 1",
    )
    .bind(op.acteur.tenant_id())
    .bind(voulue)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| {
        ErreurApi::conflit(
            "NO_OPEN_YEAR",
            "Aucune année scolaire n'est ouverte. Créez-la, avec ses classes, avant d'importer des élèves.",
        )
    })
}

/// Efface les lignes laissées de côté trop longtemps, et les brouillons qu'elles vident.
async fn oublier(op: &mut Operation<'_>) -> Result<(), ErreurApi> {
    for instruction in [
        "DELETE FROM student_import_rows r USING student_imports i
         WHERE r.tenant_id = $1 AND i.tenant_id = $1 AND i.id = r.import_id
           AND r.student_id IS NULL AND i.updated_at < now() - make_interval(days => $2)",
        "DELETE FROM student_imports
         WHERE tenant_id = $1 AND status = 'draft'
           AND updated_at < now() - make_interval(days => $2)",
    ] {
        sqlx::query(instruction)
            .bind(op.acteur.tenant_id())
            .bind(OUBLI_JOURS)
            .execute(&mut **op)
            .await?;
    }
    Ok(())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ChoixModele {
    /// `xlsx` (par défaut) ou `csv`.
    format: Option<String>,
    year_id: Option<String>,
}

/// `GET /students/imports/template` : le modèle à remplir, avec un exemple et les classes
/// et catégories de l'école.
pub async fn modele(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(choix): Query<ChoixModele>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let format = lire_format(choix.format.as_deref())?;
    let (annee, nom) = annee_ouverte(&mut op, choix.year_id.as_deref()).await?;
    let classes = classes_ouvertes(&mut op, annee).await?;
    let categories = categories(&mut op).await?;
    op.valider().await?;
    let octets = modele::modele(format, &nom, &classes, &categories);
    Ok(modele::fichier("modele-eleves", format, octets))
}

fn lire_format(code: Option<&str>) -> Result<Format, ErreurApi> {
    let mut controle = Controle::default();
    let code = controle.choix("format", code, &Format::CODES);
    controle.terminer()?;
    Ok(Format::depuis(code.as_deref()))
}

/// `GET /students/imports` : les imports de l'école, du plus récent au plus ancien.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM student_imports WHERE tenant_id = $1")
            .bind(acteur.tenant_id())
            .fetch_one(&mut *op)
            .await?;
    let imports: Vec<Import> = sqlx::query_as(imports!(
        "ORDER BY i.created_at DESC, i.id DESC LIMIT $2 OFFSET $3"
    ))
    .bind(acteur.tenant_id())
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = imports.iter().map(Import::json).collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Depot {
    file_name: String,
    /// Fichier Excel (.xlsx) ou CSV, de 750 Ko au plus, écrit en base 64.
    content_base64: String,
    /// Année des classes ; l'année en cours par défaut.
    year_id: Option<String>,
}

/// `POST /students/imports` : lit le fichier et en garde un brouillon. Aucun élève n'est
/// créé.
pub async fn deposer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Depot>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let octets = STANDARD.decode(&saisie.content_base64).map_err(|_| {
        fichier::illisible("Ce fichier est arrivé incomplet. Déposez-le de nouveau.")
    })?;
    let tableau = colonnes::interpreter(fichier::lire(&octets)?)?;
    let (annee, nom_annee) = annee_ouverte(&mut op, saisie.year_id.as_deref()).await?;
    oublier(&mut op).await?;
    // Le chemin d'un poste ne regarde personne d'autre.
    let nom = saisie.file_name.rsplit(['/', '\\']).next();
    let nom = nom.map(fichier::nettoyer).unwrap_or_default();
    let nom: String = nom.chars().take(200).collect();
    let nom = if nom.is_empty() {
        "fichier".into()
    } else {
        nom
    };
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO student_imports
             (id, tenant_id, academic_year_id, file_name, file_sha256, ignored_columns, created_by)
         VALUES ($1, $2, $3, $4, encode($5, 'hex'), $6, $7)",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(annee)
    .bind(&nom)
    .bind(Sha256::digest(&octets).to_vec())
    .bind(&tableau.ignorees)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    let lignes: Vec<Value> = tableau
        .lignes
        .iter()
        .map(
            |(numero, valeurs)| json!({ "id": Uuid::now_v7(), "line": numero, "content": valeurs }),
        )
        .collect();
    sqlx::query(
        "INSERT INTO student_import_rows (id, tenant_id, import_id, line, content)
         SELECT id, $1, $2, line, content
         FROM jsonb_populate_recordset(NULL::student_import_rows, $3)",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(sqlx::types::Json(&lignes))
    .execute(&mut *op)
    .await?;
    op.auditer(
        "student_import.deposited",
        "student_import",
        Some(id),
        None,
        Some(&json!({ "file_name": nom, "lines": lignes.len(), "academic_year": nom_annee })),
    )
    .await?;
    let import = Import::charger(&mut op, id).await?;
    let corps = Lecture::nouvelle(&mut op, import).await?.resume();
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

/// `GET /students/imports/{id}` : ce que contient le fichier, et ce qui reste à régler.
pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let import = Import::charger(&mut op, id).await?;
    let corps = Lecture::nouvelle(&mut op, import).await?.resume();
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filtres {
    /// `ready`, `duplicate`, `error`, `skipped` ou `imported` ; `noticed` : les lignes
    /// prêtes qui portent une remarque.
    state: Option<String>,
}

const REMARQUEE: &str = "noticed";

/// `GET /students/imports/{id}/rows` : chaque ligne, ses erreurs, ses avis et ses doublons
/// probables.
pub async fn lignes(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let mut controle = Controle::default();
    let etats = Etat::TOUS.map(Etat::code);
    let voulu = controle.choix(
        "state",
        filtres.state.as_deref(),
        &[&etats[..], &[REMARQUEE][..]].concat(),
    );
    controle.terminer()?;
    let import = Import::charger(&mut op, id).await?;
    let lecture = Lecture::nouvelle(&mut op, import).await?;
    let retenues: Vec<(&Ligne, &Analyse)> = lecture
        .lignes
        .iter()
        .zip(&lecture.analyses)
        .filter(|(_, analyse)| match voulu.as_deref() {
            None => true,
            Some(REMARQUEE) => analyse.etat == Etat::Prete && !analyse.avis.is_empty(),
            Some(code) => analyse.etat.code() == code,
        })
        .collect();
    let total = i64::try_from(retenues.len()).unwrap_or(i64::MAX);
    let montrees: Vec<(&Ligne, &Analyse)> = retenues
        .into_iter()
        .skip(usize::try_from(pagination.decalage()).unwrap_or(usize::MAX))
        .take(usize::try_from(pagination.limite()).unwrap_or_default())
        .collect();
    let items = lecture.json_des_lignes(&mut op, &montrees).await?;
    op.valider().await?;
    Ok(Json(page(items, total, &pagination)).into_response())
}

/// Note qu'un import a bougé : qui l'a sous les yeux le relit avant de confirmer.
async fn toucher(op: &mut Operation<'_>, id: Uuid) -> Result<(), ErreurApi> {
    sqlx::query(
        "UPDATE student_imports SET updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(id)
    .execute(&mut **op)
    .await?;
    Ok(())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Correction {
    /// Numéro de la ligne dans le fichier.
    line: i32,
    version: i64,
    /// Colonnes à changer, par leur clé ; un texte vide efface.
    values: BTreeMap<String, String>,
    /// `create` : créer malgré un doublon probable ; `skip` : laisser de côté ; vide :
    /// revenir sur sa décision. Absente : inchangée.
    decision: Option<String>,
}

/// `PUT /students/imports/{id}/rows` : corrige une ligne, ou décide d'un doublon. Rend la
/// ligne relue, avec ce qui reste à corriger.
pub async fn corriger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Correction>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let mut controle = Controle::default();
    for cle in saisie.values.keys() {
        if colonnes::connue(cle).is_none() {
            controle.signaler("values", &format!("Colonne inconnue : {cle}."));
        }
    }
    let decision = controle.choix("decision", saisie.decision.as_deref(), &["create", "skip"]);
    controle.terminer()?;
    let import = Import::verrouiller(&mut op, id).await?;
    let ligne: Option<Ligne> = sqlx::query_as(
        "SELECT id, line, content, decision, student_id, version FROM student_import_rows
         WHERE tenant_id = $1 AND import_id = $2 AND line = $3",
    )
    .bind(acteur.tenant_id())
    .bind(import.id)
    .bind(saisie.line)
    .fetch_optional(&mut *op)
    .await?;
    let ligne = ligne.ok_or_else(|| ErreurApi::introuvable("Ligne introuvable."))?;
    if ligne.student_id.is_some() {
        return Err(ErreurApi::conflit(
            "ROW_IMPORTED",
            "Cet élève est déjà importé. Modifiez sa fiche.",
        ));
    }
    if ligne.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    let mut valeurs: Valeurs = ligne.content.0.clone();
    for (cle, texte) in &saisie.values {
        let texte = fichier::nettoyer(texte);
        if texte.is_empty() {
            valeurs.remove(cle);
        } else {
            valeurs.insert(cle.clone(), texte);
        }
    }
    let identite = ["last_name", "middle_name", "first_name", "birth_date"];
    let decision = if saisie.decision.is_some() {
        decision
    } else if identite
        .iter()
        .any(|cle| valeurs.get(*cle) != ligne.content.get(*cle))
    {
        // La décision portait sur un autre nom : le doublon se juge de nouveau.
        ligne.decision.filter(|decision| decision == "skip")
    } else {
        ligne.decision
    };
    sqlx::query(
        "UPDATE student_import_rows SET content = $3, decision = $4, version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(ligne.id)
    .bind(sqlx::types::Json(&valeurs))
    .bind(&decision)
    .execute(&mut *op)
    .await?;
    toucher(&mut op, import.id).await?;
    let lecture = Lecture::nouvelle(&mut op, import).await?;
    let relue: Vec<(&Ligne, &Analyse)> = lecture
        .lignes
        .iter()
        .zip(&lecture.analyses)
        .filter(|(autre, _)| autre.id == ligne.id)
        .collect();
    let corps = lecture.json_des_lignes(&mut op, &relue).await?.pop();
    op.valider().await?;
    Ok(Json(corps).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Correspondance {
    /// Nom de classe écrit dans le fichier.
    label: String,
    /// Classe de l'école qu'il désigne ; vide : ces élèves restent sans classe.
    class_id: Option<String>,
}

/// `PUT /students/imports/{id}/classes` : dit une fois à quelle classe correspond un nom
/// du fichier, pour toutes ses lignes.
pub async fn associer_classe(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Corps(saisie): Corps<Correspondance>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let mut controle = Controle::default();
    let classe = controle.uuid("class_id", saisie.class_id.as_deref());
    controle.terminer()?;
    let import = Import::verrouiller(&mut op, id).await?;
    let nom = match classe {
        None => None,
        Some(classe) => Some(
            classes_ouvertes(&mut op, import.academic_year_id)
                .await?
                .into_iter()
                .find(|ouverte| ouverte.id == classe)
                .map(|ouverte| ouverte.nom)
                .ok_or_else(|| ErreurApi::introuvable("Classe introuvable."))?,
        ),
    };
    let nombre = sqlx::query(
        "UPDATE student_import_rows
         SET content = CASE WHEN $4::text IS NULL THEN content - 'class'
                            ELSE jsonb_set(content, '{class}', to_jsonb($4::text)) END,
             version = version + 1
         WHERE tenant_id = $1 AND import_id = $2 AND content->>'class' = $3
           AND student_id IS NULL",
    )
    .bind(acteur.tenant_id())
    .bind(import.id)
    .bind(&saisie.label)
    .bind(&nom)
    .execute(&mut *op)
    .await?
    .rows_affected();
    if nombre > 0 {
        toucher(&mut op, import.id).await?;
    }
    op.valider().await?;
    Ok(Json(json!({ "count": nombre })).into_response())
}

/// `GET /students/imports/{id}/file` : les lignes qui restent, annotées, à corriger dans
/// un tableur puis à déposer de nouveau.
pub async fn annote(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    Query(choix): Query<ChoixModele>,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let format = lire_format(choix.format.as_deref())?;
    let import = Import::charger(&mut op, id).await?;
    let lecture = Lecture::nouvelle(&mut op, import).await?;
    let restantes: Vec<(&Ligne, &Analyse)> = lecture
        .lignes
        .iter()
        .zip(&lecture.analyses)
        .filter(|(_, analyse)| !matches!(analyse.etat, Etat::Importee | Etat::Ecartee))
        .collect();
    let cites: Vec<Uuid> = restantes
        .iter()
        .flat_map(|(_, analyse)| &analyse.doublons)
        .filter_map(|doublon| match doublon {
            Doublon::Eleve(eleve, _) => Some(*eleve),
            Doublon::Ligne(..) => None,
        })
        .collect();
    let eleves = lignes_des_eleves(&mut op, &cites).await?;
    op.valider().await?;
    if restantes.is_empty() {
        return Err(ErreurApi::conflit(
            "IMPORT_EMPTY",
            "Il ne reste aucune ligne à corriger ni à importer.",
        ));
    }
    let lignes: Vec<(String, &Valeurs)> = restantes
        .iter()
        .map(|(ligne, analyse)| (annotation(analyse, &eleves), &ligne.content.0))
        .collect();
    let octets = modele::annote(format, &lecture.import.file_name, &lignes);
    Ok(modele::fichier("eleves-a-corriger", format, octets))
}

/// Ce qu'il faut corriger sur une ligne, en une phrase par colonne.
fn annotation(analyse: &Analyse, eleves: &HashMap<Uuid, Value>) -> String {
    let mut phrases: Vec<String> = analyse
        .erreurs
        .iter()
        .map(|constat| format!("{} : {}", constat.titre(), constat.message))
        .collect();
    if analyse.etat != Etat::Prete {
        phrases.extend(analyse.doublons.iter().map(|doublon| match doublon {
            Doublon::Eleve(id, _) => {
                let eleve = eleves.get(id).unwrap_or(&Value::Null);
                format!(
                    "Doublon probable : {}, matricule {}.",
                    eleve["display_name"]
                        .as_str()
                        .unwrap_or("un élève de l'école"),
                    eleve["matricule"].as_str().unwrap_or("inconnu")
                )
            }
            Doublon::Ligne(numero, nom, _) => {
                format!("Doublon probable : {nom}, ligne {numero} du premier fichier.")
            }
        }));
    }
    phrases.join(" ")
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Confirmation {
    /// Version de l'import relu à l'écran.
    version: i64,
    /// Nombre d'élèves annoncé à l'écran : s'il a changé, rien n'est écrit.
    count: usize,
    /// Entrée dans l'école et dans la classe ; aujourd'hui par défaut.
    enrollment_date: Option<String>,
    confirm_capacity: bool,
}

/// Mène `travail` à son terme même si la requête s'interrompt : délai dépassé, page
/// fermée, réseau perdu. Sur un petit serveur, deux mille élèves prennent plus de temps
/// qu'une requête n'en a ; tout défaire à la dernière seconde bloquerait l'école. L'écran
/// retrouve le résultat en renvoyant la même demande.
async fn jusqu_au_bout(travail: impl Future<Output = Resultat> + Send + 'static) -> Resultat {
    match tokio::spawn(travail.in_current_span()).await {
        Ok(resultat) => resultat,
        Err(panne) => Err(ErreurApi::interne(&panne)),
    }
}

/// `POST /students/imports/{id}/confirm` : enregistre toutes les lignes prêtes, en une
/// transaction. Les autres restent à corriger ; `pending_count` les compte. Un envoi coupé
/// va au bout : la même clé d'idempotence en rend le résultat.
pub async fn confirmer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
    cle: CleIdempotence,
    Corps(saisie): Corps<Confirmation>,
) -> Resultat {
    jusqu_au_bout(async move {
        let op = ouvrir(&acteur, &etat).await?;
        importer(op, id, &cle, &saisie).await
    })
    .await
}

/// Deux imports de la même école, ou un import et une annulation, passent l'un après
/// l'autre : le second voit les élèves et les tuteurs que laisse le premier.
async fn attendre_son_tour(op: &mut Operation<'_>) -> Result<(), ErreurApi> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('people.import:' || $1, 0))")
        .bind(op.acteur.tenant_id().to_string())
        .execute(&mut **op)
        .await?;
    Ok(())
}

async fn importer(
    mut op: Operation<'_>,
    id: Uuid,
    cle: &CleIdempotence,
    saisie: &Confirmation,
) -> Resultat {
    let tenant = op.acteur.tenant_id();
    if let Some(reponse) = op.reprendre(PORTEE, cle, &(id, saisie)).await? {
        return Ok(reponse);
    }
    let mut controle = Controle::default();
    let date = controle.date_passee("enrollment_date", saisie.enrollment_date.as_deref());
    controle.terminer()?;
    attendre_son_tour(&mut op).await?;
    let import = Import::verrouiller(&mut op, id).await?;
    if import.version != saisie.version {
        return Err(ErreurApi::version_perimee());
    }
    let lecture = Lecture::nouvelle(&mut op, import).await?;
    let fiches: Vec<_> = lecture
        .a_l_etat(Etat::Prete)
        .map(|(ligne, analyse)| (ligne, &analyse.fiche))
        .collect();
    if fiches.is_empty() {
        return Err(ErreurApi::regle(
            "IMPORT_EMPTY",
            "Aucune ligne n'est prête. Corrigez au moins une ligne avant de confirmer.",
        ));
    }
    if fiches.len() != saisie.count {
        return Err(ErreurApi::conflit(
            "IMPORT_CHANGED",
            "L'école a changé depuis l'aperçu : des lignes ne sont plus prêtes, ou le sont devenues. Relisez-le, puis confirmez de nouveau.",
        ));
    }
    let nombre = i32::try_from(fiches.len()).unwrap_or(i32::MAX);
    op.auditer(
        "student_import.confirmed",
        "student_import",
        Some(id),
        None,
        Some(&json!({
            "file_name": lecture.import.file_name, "students": nombre,
            "academic_year": lecture.import.year_name, "enrollment_date": date,
            "left_aside": lecture.lignes.len() - fiches.len(),
        })),
    )
    .await?;
    // Les lignes qui restent gardent aussi le leur : il ne s'attribue à personne d'autre.
    let ecrits: Vec<&str> = lecture
        .lignes
        .iter()
        .filter_map(|ligne| ligne.content.get("matricule").map(String::as_str))
        .collect();
    let choix = ecriture::Choix {
        date,
        depasser: saisie.confirm_capacity,
        matricules_ecrits: &ecrits,
    };
    ecriture::enregistrer(&mut op, id, &fiches, &choix).await?;
    sqlx::query(
        "UPDATE student_imports
         SET status = 'imported', confirmed_at = now(), imported_count = imported_count + $3,
             updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(nombre)
    .execute(&mut *op)
    .await?;
    // Sans relire les lignes qui restent : l'écran les redemande, et la réponse part.
    let corps = Import::charger(&mut op, id).await?.json();
    let reponse = op.memoriser(PORTEE, cle, StatusCode::OK, corps).await?;
    op.valider().await?;
    Ok(reponse)
}

/// `POST /students/imports/{id}/cancel` : retire tous les élèves de cet import, tant
/// qu'aucun n'a servi.
pub async fn annuler(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    jusqu_au_bout(async move {
        let op = ouvrir(&acteur, &etat).await?;
        defaire(op, id).await
    })
    .await
}

async fn defaire(mut op: Operation<'_>, id: Uuid) -> Resultat {
    let tenant = op.acteur.tenant_id();
    attendre_son_tour(&mut op).await?;
    let import = Import::verrouiller(&mut op, id).await?;
    if import.status != "imported" {
        return Err(ErreurApi::conflit(
            "IMPORT_NOT_CONFIRMED",
            "Cet import n'a encore créé aucun élève. Abandonnez-le si vous n'en voulez plus.",
        ));
    }
    let (eleves, tuteurs) = ecriture::retirer(&mut op, id).await?;
    sqlx::query(
        "UPDATE student_imports
         SET status = 'cancelled', cancelled_at = now(), updated_at = now(), version = version + 1
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .execute(&mut *op)
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "students": eleves, "guardians": tuteurs })).into_response())
}

/// `DELETE /students/imports/{id}` : oublie les lignes qui restent. Les élèves déjà
/// importés ne bougent pas.
pub async fn abandonner(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(id): Identifiant,
) -> Resultat {
    let mut op = ouvrir(&acteur, &etat).await?;
    let import = Import::verrouiller(&mut op, id).await?;
    let nombre = sqlx::query(
        "DELETE FROM student_import_rows
         WHERE tenant_id = $1 AND import_id = $2 AND student_id IS NULL",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?
    .rows_affected();
    if import.status == "draft" {
        sqlx::query("DELETE FROM student_imports WHERE tenant_id = $1 AND id = $2")
            .bind(acteur.tenant_id())
            .bind(id)
            .execute(&mut *op)
            .await?;
    } else {
        toucher(&mut op, id).await?;
    }
    op.auditer(
        "student_import.abandoned",
        "student_import",
        Some(id),
        Some(&json!({ "file_name": import.file_name, "lines": nombre })),
        None,
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
