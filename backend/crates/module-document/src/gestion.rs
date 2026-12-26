//! Consultation, téléchargement, suppression et relance d'analyse.

use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use chrono::{DateTime, Utc};
use kernel::TenantId;
use kernel::texte::normaliser;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::Services;
use crate::acces::{DEPOT, Droits, LECTURE, SUPPRESSION};
use crate::analyse::EVENEMENT_RECU;
use crate::fichier::{TAILLE_MAX, TypeFichier};
use crate::stockage::VALIDITE_LECTURE;

const INTROUVABLE: &str = "Ce document est introuvable.";

pub struct Categorie {
    pub code: &'static str,
    pub libelle: &'static str,
    /// Entités auxquelles la catégorie s'applique ; vide : toutes.
    pub entites: &'static [&'static str],
}

pub const CATEGORIES: &[Categorie] = &[
    categorie("identity", "Pièce d'identité", &["student", "employee"]),
    categorie("medical", "Document médical", &["student", "justification"]),
    categorie("school_record", "Dossier scolaire", &["student"]),
    categorie(
        "certificate",
        "Attestation ou certificat",
        &["student", "employee", "school"],
    ),
    categorie("diploma", "Diplôme ou titre", &["employee"]),
    categorie("contract", "Contrat signé", &["contract", "employee"]),
    categorie(
        "absence",
        "Justificatif d'absence",
        &["justification", "student"],
    ),
    categorie(
        "receipt",
        "Pièce comptable",
        &["expense", "payment", "discount"],
    ),
    categorie("discount_proof", "Justificatif de remise", &["discount"]),
    // Un bordereau de virement nomme chacun et son salaire : sans cette catégorie, il
    // se rangeait dans « Autre document », ouvert à toute l'équipe.
    categorie(
        "payroll_proof",
        "Preuve de paiement des salaires",
        &["school"],
    ),
    categorie(
        "regulation",
        "Règlement ou circulaire",
        &["school", "class"],
    ),
    categorie("course_material", "Support de cours", &["class"]),
    categorie("other", "Autre document", &[]),
];

const fn categorie(
    code: &'static str,
    libelle: &'static str,
    entites: &'static [&'static str],
) -> Categorie {
    Categorie {
        code,
        libelle,
        entites,
    }
}

/// Identité, santé, contrat et salaires (FR-DOC-004) : toujours réservés, et
/// signalés partout où ils apparaissent.
pub fn est_sensible(owner_type: &str, categorie: &str) -> bool {
    matches!(
        categorie,
        "identity" | "medical" | "contract" | "payroll_proof"
    ) || owner_type == "contract"
}

/// Codes dans l'ordre où leurs libellés se lisent, pour trier une liste.
fn categories_par_libelle() -> Vec<&'static str> {
    let mut categories: Vec<&Categorie> = CATEGORIES.iter().collect();
    categories.sort_by_key(|c| normaliser(c.libelle));
    categories.iter().map(|c| c.code).collect()
}

fn libelle_categorie(code: &str) -> &str {
    CATEGORIES
        .iter()
        .find(|c| c.code == code)
        .map_or(code, |c| c.libelle)
}

#[derive(Debug, sqlx::FromRow)]
pub struct Document {
    pub id: Uuid,
    pub owner_type: String,
    pub owner_id: Option<Uuid>,
    pub owner_label: Option<String>,
    /// Année d'une remise : sa liste s'ouvre par année.
    pub owner_year_id: Option<Uuid>,
    pub category: String,
    pub title: String,
    pub original_filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub storage_path: String,
    pub access_level: String,
    pub status: String,
    pub scan_result: Option<String>,
    pub scan_error: Option<String>,
    pub scanned_at: Option<DateTime<Utc>>,
    pub uploaded_by: Uuid,
    pub created_at: DateTime<Utc>,
}

/// Colonnes de [`Document`], entité liée comprise.
macro_rules! selection {
    () => {
        "SELECT d.id, d.owner_type, d.owner_id, d.category, d.title, d.original_filename,
                d.mime_type, d.size_bytes, d.storage_path, d.access_level, d.status,
                d.scan_result, d.scan_error, d.scanned_at, d.uploaded_by, d.created_at,
                d.search_text,
                CASE d.owner_type
                    WHEN 'class' THEN (SELECT c.display_name FROM classes c
                         WHERE c.tenant_id = d.tenant_id AND c.id = d.owner_id)
                    WHEN 'expense' THEN (SELECT x.number FROM expenses x
                         WHERE x.tenant_id = d.tenant_id AND x.id = d.owner_id)
                    WHEN 'payment' THEN y.number
                    ELSE nullif(concat_ws(' ', p.last_name, nullif(p.middle_name, ''),
                                          p.first_name), '')
                END AS owner_label, r.academic_year_id AS owner_year_id
         FROM documents d
         LEFT JOIN absence_justifications j ON d.owner_type = 'justification'
              AND j.tenant_id = d.tenant_id AND j.id = d.owner_id
         LEFT JOIN enrollments i ON i.tenant_id = j.tenant_id AND i.id = j.enrollment_id
         LEFT JOIN contracts k ON d.owner_type = 'contract'
              AND k.tenant_id = d.tenant_id AND k.id = d.owner_id
         LEFT JOIN payments y ON d.owner_type = 'payment'
              AND y.tenant_id = d.tenant_id AND y.id = d.owner_id
         LEFT JOIN discounts r ON d.owner_type = 'discount'
              AND r.tenant_id = d.tenant_id AND r.id = d.owner_id
         LEFT JOIN students s ON s.tenant_id = d.tenant_id
              AND s.id = CASE d.owner_type WHEN 'student' THEN d.owner_id
                                           WHEN 'justification' THEN i.student_id
                                           WHEN 'payment' THEN y.student_id
                                           WHEN 'discount' THEN r.student_id END
         LEFT JOIN employees m ON m.tenant_id = d.tenant_id
              AND m.id = CASE d.owner_type WHEN 'employee' THEN d.owner_id
                                           WHEN 'contract' THEN k.employee_id END
         LEFT JOIN persons p ON p.tenant_id = d.tenant_id
              AND p.id = coalesce(s.person_id, m.person_id)"
    };
}

/// État d'analyse présenté au client : `(code, message)`.
fn etat_analyse(document: &Document, services: &Services) -> (&'static str, &'static str) {
    match document.status.as_str() {
        "pending" => ("awaiting_upload", "Le fichier n'a pas encore été reçu."),
        "available" => ("clean", "Fichier contrôlé, prêt à être téléchargé."),
        "uploaded" if services.analyseur.is_none() => (
            "unavailable",
            "En attente : aucun antivirus n'est configuré. Le document reste bloqué.",
        ),
        "uploaded" if document.scan_error.is_some() => (
            "failed",
            "L'analyse antivirus n'a pas abouti. Le document reste bloqué.",
        ),
        "uploaded" => ("pending", "Analyse antivirus en cours."),
        _ => match document.scan_result.as_deref() {
            Some(resultat) if resultat.starts_with("infected") => (
                "infected",
                "Fichier bloqué : un contenu malveillant a été détecté.",
            ),
            Some("type_mismatch") => (
                "rejected",
                "Fichier refusé : son contenu ne correspond pas au type annoncé.",
            ),
            Some("size_mismatch") => (
                "rejected",
                "Fichier refusé : sa taille diffère de celle annoncée.",
            ),
            _ => (
                "rejected",
                "Fichier refusé : il est endommagé ou incomplet.",
            ),
        },
    }
}

/// Ce que l'acteur peut faire, au-delà de lire.
pub struct Capacites {
    pub acteur: Uuid,
    pub equipe: bool,
    pub deposer: bool,
    pub supprimer: bool,
    /// Supprimer aussi ce qui vaut pour toutes les classes.
    pub supprimer_partout: bool,
}

impl Capacites {
    pub fn de(op: &Operation<'_>, droits: &Droits) -> Self {
        Self {
            acteur: op.acteur.user_id(),
            equipe: droits.equipe(),
            deposer: op.peut(DEPOT),
            supprimer: op.peut(SUPPRESSION),
            supprimer_partout: droits.vaut_partout(SUPPRESSION),
        }
    }

    /// L'auteur d'un dépôt peut le retirer tant que personne n'a pu le lire.
    fn peut_supprimer(&self, document: &Document) -> bool {
        let permise = if document.owner_type == "school" {
            self.supprimer_partout
        } else {
            self.supprimer
        };
        permise
            || (self.deposer
                && document.uploaded_by == self.acteur
                && document.status != "available")
    }
}

pub async fn presenter(
    op: &mut Operation<'_>,
    documents: Vec<Document>,
    capacites: &Capacites,
    services: &Services,
) -> Result<Vec<Value>, ErreurApi> {
    let auteurs: Vec<Uuid> = documents.iter().map(|d| d.uploaded_by).collect();
    // Le nom des membres de l'équipe n'est pas communiqué aux familles.
    let libelles: HashMap<Uuid, String> = if capacites.equipe {
        sqlx::query_as("SELECT user_id, label FROM libelles_comptes($1)")
            .bind(&auteurs)
            .fetch_all(&mut **op)
            .await?
            .into_iter()
            .collect()
    } else {
        HashMap::new()
    };
    Ok(documents
        .iter()
        .map(|document| {
            let (etat, message) = etat_analyse(document, services);
            json!({
                "id": document.id,
                "title": document.title,
                "category": document.category,
                "category_label": libelle_categorie(&document.category),
                "original_filename": document.original_filename,
                "mime_type": document.mime_type,
                "size_bytes": document.size_bytes,
                "access_level": document.access_level,
                "sensitive": est_sensible(&document.owner_type, &document.category),
                "status": document.status,
                "scan": { "state": etat, "message": message },
                "owner": {
                    "type": document.owner_type,
                    "id": document.owner_id,
                    "label": document.owner_label,
                    "year_id": document.owner_year_id,
                },
                "uploaded_by": capacites.equipe.then(|| json!({
                    "user_id": document.uploaded_by,
                    "label": libelles.get(&document.uploaded_by),
                })),
                "created_at": document.created_at,
                "scanned_at": document.scanned_at,
                "can_download": document.status == "available" && services.stockage.is_some(),
                "can_delete": capacites.peut_supprimer(document),
                "can_rescan": etat == "failed" && capacites.deposer,
            })
        })
        .collect())
}

/// Document visible par l'acteur, verrouillé jusqu'à la fin de la transaction.
/// Un document supprimé ou hors périmètre est introuvable.
pub async fn charger(
    op: &mut Operation<'_>,
    droits: &Droits,
    id: Uuid,
) -> Result<Document, ErreurApi> {
    let (tenant_id, user_id) = (op.acteur.tenant_id(), op.acteur.user_id());
    sqlx::query_as(concat!(
        selection!(),
        " WHERE d.tenant_id = $1 AND d.id = $6 AND d.status <> 'deleted'
           AND (d.status <> 'pending' OR d.uploaded_by = $7) AND ",
        crate::condition_acces!(),
        " FOR UPDATE OF d"
    ))
    .bind(tenant_id)
    .bind(&droits.eleves)
    .bind(&droits.classes)
    .bind(droits.complet)
    .bind(&droits.permissions)
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut **op)
    .await?
    .ok_or_else(|| ErreurApi::introuvable(INTROUVABLE))
}

#[derive(Debug, Deserialize)]
pub struct Filtres {
    owner_type: Option<String>,
    owner_id: Option<Uuid>,
    category: Option<String>,
    status: Option<String>,
    #[serde(default)]
    q: String,
    sort: Option<String>,
}

/// Un motif `LIKE` par mot : l'ordre des mots saisis n'importe pas.
fn motifs(recherche: &str) -> Vec<String> {
    normaliser(recherche)
        .split(' ')
        .filter(|mot| !mot.is_empty())
        .take(8)
        .map(|mot| format!("%{}%", mot.replace('\\', "\\\\").replace('%', "\\%")))
        .collect()
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Query(filtres): Query<Filtres>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    // Les dépôts non finalisés ne concernent que leur auteur. Pour sa famille, les
    // documents d'un élève sont aussi ceux que l'école partage avec sa classe.
    macro_rules! filtre {
        () => {
            concat!(
                " WHERE d.tenant_id = $1 AND d.status <> 'deleted'
                   AND (d.status <> 'pending' OR d.uploaded_by = $6)
                   AND (($7::text IS NULL OR d.owner_type = $7)
                            AND ($8::uuid IS NULL OR d.owner_id = $8)
                        OR ($7 = 'student' AND $8 = ANY($2)
                            AND d.owner_type = 'class' AND d.access_level = 'family'
                            AND EXISTS (SELECT 1 FROM enrollments e
                                 WHERE e.tenant_id = d.tenant_id AND e.student_id = $8
                                   AND e.class_id = d.owner_id AND e.status = 'active')))
                   AND ($9::text IS NULL OR d.category = $9)
                   AND ($10::text IS NULL OR d.status = $10)
                   AND concat_ws(' ', d.search_text, p.search_name) LIKE ALL ($11)
                   AND ",
                crate::condition_acces!()
            )
        };
    }
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let droits = Droits::charger(&mut op, LECTURE).await?;
    let motifs = motifs(&filtres.q);
    let total: i64 = sqlx::query_scalar(concat!(
        "SELECT count(*) FROM (",
        selection!(),
        filtre!(),
        ") trouves"
    ))
    .bind(acteur.tenant_id())
    .bind(&droits.eleves)
    .bind(&droits.classes)
    .bind(droits.complet)
    .bind(&droits.permissions)
    .bind(acteur.user_id())
    .bind(&filtres.owner_type)
    .bind(filtres.owner_id)
    .bind(&filtres.category)
    .bind(&filtres.status)
    .bind(&motifs)
    .fetch_one(&mut *op)
    .await?;
    // Sans tri demandé : du plus récent au plus ancien. Un titre se range sans
    // tenir compte des accents, une catégorie selon son libellé.
    let documents: Vec<Document> = sqlx::query_as(concat!(
        "SELECT * FROM (",
        selection!(),
        filtre!(),
        ") t ORDER BY
             CASE $12 WHEN 'title' THEN t.search_text
                      WHEN 'owner' THEN lower(t.owner_label) END ASC NULLS LAST,
             CASE $12 WHEN '-title' THEN t.search_text
                      WHEN '-owner' THEN lower(t.owner_label) END DESC NULLS LAST,
             CASE $12 WHEN 'category' THEN array_position($13::text[], t.category)
                      WHEN 'size_bytes' THEN t.size_bytes END ASC NULLS LAST,
             CASE $12 WHEN '-category' THEN array_position($13::text[], t.category)
                      WHEN '-size_bytes' THEN t.size_bytes END DESC NULLS LAST,
             CASE $12 WHEN 'created_at' THEN t.created_at END ASC,
             t.created_at DESC, t.id DESC
         LIMIT $14 OFFSET $15"
    ))
    .bind(acteur.tenant_id())
    .bind(&droits.eleves)
    .bind(&droits.classes)
    .bind(droits.complet)
    .bind(&droits.permissions)
    .bind(acteur.user_id())
    .bind(&filtres.owner_type)
    .bind(filtres.owner_id)
    .bind(&filtres.category)
    .bind(&filtres.status)
    .bind(&motifs)
    .bind(filtres.sort.unwrap_or_default())
    .bind(categories_par_libelle())
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let capacites = Capacites::de(&op, &droits);
    let items = presenter(&mut op, documents, &capacites, &services).await?;
    op.valider().await?;
    Ok(Json(page(items, total, &pagination)).into_response())
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let droits = Droits::charger(&mut op, LECTURE).await?;
    let document = charger(&mut op, &droits, id).await?;
    let capacites = Capacites::de(&op, &droits);
    let vue = presenter(&mut op, vec![document], &capacites, &services)
        .await?
        .pop();
    op.valider().await?;
    Ok(Json(vue).into_response())
}

/// Règles de dépôt et services en place, pour les formulaires des clients. Une
/// catégorie réservée n'est proposée qu'à qui pourrait relire son dépôt.
pub async fn reglages(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let droits = Droits::charger(&mut op, LECTURE).await?;
    let (codes, entites): (Vec<&str>, Vec<&str>) = CATEGORIES
        .iter()
        .flat_map(|c| c.entites.iter().map(move |entite| (c.code, *entite)))
        .filter(|(code, entite)| est_sensible(entite, code))
        .unzip();
    let ouvertes: HashSet<(String, String)> = sqlx::query_as(concat!(
        "SELECT d.category, d.owner_type
           FROM unnest($1::text[], $2::text[]) AS d(category, owner_type)
          WHERE ",
        crate::permission_sensible!(),
        " = ANY($3)"
    ))
    .bind(codes)
    .bind(entites)
    .bind(&droits.permissions)
    .fetch_all(&mut *op)
    .await?
    .into_iter()
    .collect();
    op.valider().await?;
    let categories: Vec<Value> = CATEGORIES
        .iter()
        .filter_map(|c| {
            let entites: Vec<&str> = c
                .entites
                .iter()
                .copied()
                .filter(|entite| {
                    !est_sensible(entite, c.code)
                        || ouvertes.contains(&(c.code.to_string(), entite.to_string()))
                })
                .collect();
            // Une liste vide veut dire « toutes les entités » : une catégorie
            // fermée à la personne s'omet.
            (c.entites.is_empty() || !entites.is_empty()).then(|| {
                json!({
                    "code": c.code,
                    "label": c.libelle,
                    "owner_types": entites,
                    "sensitive": est_sensible("", c.code),
                })
            })
        })
        .collect();
    Ok(Json(json!({
        "max_size_bytes": TAILLE_MAX,
        "mime_types": TypeFichier::TOUS.iter()
            .map(|t| json!({ "code": t.mime(), "label": t.libelle() }))
            .collect::<Vec<_>>(),
        "categories": categories,
        "storage_available": services.stockage.is_some(),
        "scanner_available": services.analyseur.is_some(),
    }))
    .into_response())
}

pub fn stockage_indisponible(message: &'static str) -> ErreurApi {
    ErreurApi::nouvelle(
        StatusCode::SERVICE_UNAVAILABLE,
        "STORAGE_UNAVAILABLE",
        message,
    )
}

pub const SANS_STOCKAGE: &str = "Le stockage des documents n'est pas configuré. Le dépôt et le téléchargement sont indisponibles.";

/// URL de lecture courte, pour un document analysé seulement. L'émission est
/// auditée : elle vaut téléchargement.
pub async fn telecharger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, LECTURE).await?;
    let droits = Droits::charger(&mut op, LECTURE).await?;
    let document = charger(&mut op, &droits, id).await?;
    if document.status != "available" {
        let (etat_courant, message) = etat_analyse(&document, &services);
        let code = match etat_courant {
            "awaiting_upload" => "DOCUMENT_NOT_UPLOADED",
            "infected" | "rejected" => "DOCUMENT_QUARANTINED",
            "unavailable" => "DOCUMENT_SCAN_UNAVAILABLE",
            _ => "DOCUMENT_SCAN_PENDING",
        };
        return Err(ErreurApi::conflit(code, message));
    }
    let stockage = services
        .stockage
        .as_ref()
        .ok_or_else(|| stockage_indisponible(SANS_STOCKAGE))?;
    let url = stockage
        .url_lecture(
            TenantId::from_uuid(acteur.tenant_id()),
            &document.storage_path,
        )
        .map_err(|erreur| ErreurApi::interne(&erreur))?;
    op.auditer(
        "document.downloaded",
        "document",
        Some(id),
        None,
        Some(&json!({
            "category": document.category,
            "access_level": document.access_level,
            "sensitive": est_sensible(&document.owner_type, &document.category),
            "owner_type": document.owner_type,
            "owner_id": document.owner_id,
        })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(json!({
        "url": url,
        "expires_in": VALIDITE_LECTURE,
        "original_filename": document.original_filename,
        "mime_type": document.mime_type,
    }))
    .into_response())
}

/// Suppression logique (FR-DOC-006) : le fichier est effacé du stockage après le
/// délai de [`crate::conservation`] ; la fiche et l'audit subsistent.
pub async fn supprimer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir_avec_une(&etat, &[SUPPRESSION, DEPOT]).await?;
    let permission = if op.peut(SUPPRESSION) {
        SUPPRESSION
    } else {
        DEPOT
    };
    let droits = Droits::charger(&mut op, permission).await?;
    let document = charger(&mut op, &droits, id).await?;
    if !Capacites::de(&op, &droits).peut_supprimer(&document) {
        return Err(ErreurApi::interdit());
    }
    let reference: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM schools WHERE tenant_id = $1 AND logo_document_id = $2)
             OR EXISTS (SELECT 1 FROM contracts WHERE tenant_id = $1 AND signed_document_id = $2)
             OR EXISTS (SELECT 1 FROM expenses WHERE tenant_id = $1 AND document_id = $2)
             OR EXISTS (SELECT 1 FROM payroll_payments
                         WHERE tenant_id = $1 AND document_id = $2)
             OR EXISTS (SELECT 1 FROM payslip_payments
                         WHERE tenant_id = $1 AND document_id = $2)
             OR EXISTS (SELECT 1 FROM contract_salary_components
                         WHERE tenant_id = $1 AND document_id = $2)
             OR EXISTS (SELECT 1 FROM employee_advances
                         WHERE tenant_id = $1 AND document_id = $2)
             OR EXISTS (SELECT 1 FROM payroll_variables
                         WHERE tenant_id = $1 AND document_id = $2)
             OR EXISTS (SELECT 1 FROM payroll_run_inclusions
                         WHERE tenant_id = $1 AND document_id = $2)
             OR EXISTS (SELECT 1 FROM absence_justifications
                         WHERE tenant_id = $1 AND document_id = $2)",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .fetch_one(&mut *op)
    .await?;
    if reference {
        return Err(ErreurApi::conflit(
            "DOCUMENT_IN_USE",
            "Ce document sert de pièce à un contrat, une dépense, un élément ou un versement de \
             paie, un justificatif ou à l'identité de l'école. Remplacez-le d'abord.",
        ));
    }
    sqlx::query(
        "UPDATE documents
            SET status = 'deleted', deleted_at = now(), deleted_by = $3, updated_at = now()
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .execute(&mut *op)
    .await?;
    op.auditer(
        "document.deleted",
        "document",
        Some(id),
        Some(&json!({
            "title": document.title,
            "category": document.category,
            "status": document.status,
            "owner_type": document.owner_type,
            "owner_id": document.owner_id,
        })),
        None,
    )
    .await?;
    op.valider().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Relance une analyse abandonnée après toutes ses reprises.
pub async fn relancer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, DEPOT).await?;
    let droits = Droits::charger(&mut op, DEPOT).await?;
    let mut document = charger(&mut op, &droits, id).await?;
    if document.status != "uploaded" || document.scan_error.is_none() {
        return Err(ErreurApi::conflit(
            "DOCUMENT_SCAN_NOT_FAILED",
            "Seule une analyse qui a échoué peut être relancée.",
        ));
    }
    if services.analyseur.is_none() {
        return Err(ErreurApi::nouvelle(
            StatusCode::SERVICE_UNAVAILABLE,
            "SCANNER_UNAVAILABLE",
            "Aucun antivirus n'est configuré. L'analyse ne peut pas être relancée.",
        ));
    }
    sqlx::query(
        "UPDATE documents SET scan_error = NULL, updated_at = now()
          WHERE tenant_id = $1 AND id = $2",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .execute(&mut *op)
    .await?;
    sqlx::query("SELECT outbox_publier($1, $2)")
        .bind(EVENEMENT_RECU)
        .bind(json!({ "document_id": id }))
        .execute(&mut *op)
        .await?;
    document.scan_error = None;
    let capacites = Capacites::de(&op, &droits);
    let vue = presenter(&mut op, vec![document], &capacites, &services)
        .await?
        .pop();
    op.valider().await?;
    Ok(Json(vue).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_recherche_decoupe_les_mots_et_neutralise_les_jokers() {
        assert_eq!(motifs("  Kabila  ÉLÈVE "), ["%kabila%", "%eleve%"]);
        assert_eq!(motifs("100%"), ["%100\\%%"]);
        assert!(motifs("  ").is_empty());
    }

    #[test]
    fn les_categories_se_rangent_selon_leur_libelle() {
        let ordre = categories_par_libelle();
        assert_eq!(ordre.len(), CATEGORIES.len());
        // « Attestation… », « Autre document », « Contrat signé », « Diplôme… ».
        assert_eq!(ordre[..4], ["certificate", "other", "contract", "diploma"]);
    }

    #[test]
    fn identite_sante_et_contrats_sont_sensibles_ou_qu_ils_soient_ranges() {
        for (entite, categorie, attendu) in [
            ("student", "identity", true),
            ("employee", "identity", true),
            ("justification", "medical", true),
            ("employee", "contract", true),
            ("contract", "other", true),
            ("school", "payroll_proof", true),
            ("school", "regulation", false),
            ("student", "certificate", false),
            ("class", "course_material", false),
        ] {
            assert_eq!(est_sensible(entite, categorie), attendu, "{categorie}");
        }
    }

    #[test]
    fn les_categories_ne_visent_que_des_entites_connues() {
        const ENTITES: [&str; 9] = [
            "school",
            "student",
            "employee",
            "contract",
            "expense",
            "justification",
            "class",
            "payment",
            "discount",
        ];
        for categorie in CATEGORIES {
            assert!(
                categorie.entites.iter().all(|e| ENTITES.contains(e)),
                "{}",
                categorie.code
            );
        }
    }
}
