//! Exports préparés par le worker (US-17-04), au-delà de ce que l'API remet
//! aussitôt.
//!
//! 1. La demande inscrit un travail dans `export_jobs` et publie un événement.
//! 2. Le worker prend le travail, relit les droits du demandeur, construit le
//!    fichier et le range sous `exports/`, dans l'espace de l'établissement.
//! 3. Le demandeur, et lui seul, le télécharge par URL signée tant que ses
//!    droits n'ont pas changé.
//! 4. Au bout de sept jours, l'entretien du worker efface le fichier ; la trace
//!    de l'export reste.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::{Extension, Json};
use chrono::{DateTime, TimeDelta, Utc};
use kernel::TenantId;
use module_document::analyse::{Demande, Issue};
use module_document::fichier::disposition;
use module_document::gestion::stockage_indisponible;
use module_document::stockage::{Stockage, VALIDITE_LECTURE};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::mfa::exiger_confirmation;
use socle::notifier::{Notification, notifier};
use socle::observability::RequestContext;
use socle::session::ContexteSession;
use socle::{Acteur, AppState, CleIdempotence, Corps, ErreurApi, Resultat};
use tenant_db::TenantDb;
use uuid::Uuid;

use crate::contexte::{Contexte, Filtres};
use crate::export::{Commande, FormatExport, TypeRapport};

/// Publié avec la demande, traité par le worker.
pub const EVENEMENT_EXPORT: &str = "report.export_requested";

const CONSERVATION_JOURS: i32 = 7;
const ESSAIS_MAX: i32 = 3;
/// Délai de traitement d'un événement par le worker : passé ce temps, celui qui
/// avait pris le travail ne le finira pas.
const PRISE_SECONDES: i32 = 240;
/// Fichiers qu'une même personne peut avoir en préparation.
const EN_ATTENTE_MAX: i64 = 3;

/// Stockage des fichiers préparés ; il peut manquer.
pub type Fichiers = Option<Arc<Stockage>>;

const SANS_STOCKAGE: &str = "Le stockage des fichiers n'est pas configuré : un gros export ne peut \
                             pas être préparé. Réduisez l'intervalle de dates ou choisissez une \
                             classe.";

/// Raison d'un échec, en clair ; le détail technique reste dans les journaux.
fn raison(code: &str) -> &'static str {
    match code {
        "FORBIDDEN" => "Vos droits ont changé depuis la demande : le fichier n'a pas été préparé.",
        "NOT_FOUND" => "L'année, la classe ou le cycle demandé ne vous est plus accessible.",
        "REPORT_EMPTY" => "Il n'y a rien à exporter avec ces filtres.",
        "EXPORT_TOO_LARGE" => {
            "Ce fichier serait trop long. Réduisez l'intervalle de dates ou choisissez une classe."
        }
        _ => "Le fichier n'a pas pu être préparé après plusieurs essais. Recommencez plus tard.",
    }
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    format: String,
    table: Option<String>,
    #[serde(default)]
    filters: HashMap<String, String>,
}

/// `POST /reports/{report}/exports`.
pub async fn demander(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path(code): Path<String>,
    cle: CleIdempotence,
    entetes: HeaderMap,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    const PORTEE: &str = "report.export";
    let format = FormatExport::lire(&saisie.format)?;
    let mut filtres = Filtres::lire(&saisie.filters)?;
    let mut op = acteur.ouvrir(&etat, "report.export").await?;
    TypeRapport::lire(&code)?.exiger(&op)?;
    if fichiers.is_none() {
        return Err(stockage_indisponible(SANS_STOCKAGE));
    }
    // Des milliers de personnes dans un fichier : une session laissée ouverte ne
    // suffit pas (architecture § 7.4).
    exiger_confirmation(&op, &etat, &entetes)?;
    let requete = json!({
        "report": code, "format": format.code(), "table": saisie.table, "filters": filtres.en_json(),
    });
    if let Some(reponse) = op.reprendre(PORTEE, &cle, &requete).await? {
        return Ok(reponse);
    }
    // Des demandes simultanées se suivent : chacune compte celles d'avant.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("exports/{}", acteur.user_id()))
        .execute(&mut *op)
        .await?;
    let en_attente: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM export_jobs
         WHERE tenant_id = $1 AND requested_by = $2 AND status IN ('queued', 'running')",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .fetch_one(&mut *op)
    .await?;
    if en_attente >= EN_ATTENTE_MAX {
        return Err(ErreurApi::conflit(
            "TOO_MANY_EXPORTS",
            format!(
                "Vous avez déjà {EN_ATTENTE_MAX} fichiers en préparation. Attendez que l'un \
                 d'eux soit prêt."
            ),
        ));
    }
    // L'année active peut changer avant le passage du worker.
    filtres.annee = Some(Contexte::charger(&mut op, filtres.annee).await?.annee_id);

    let id = Uuid::now_v7();
    let trace = filtres.en_json();
    sqlx::query(
        "INSERT INTO export_jobs
             (id, tenant_id, requested_by, report_type, format, table_code, filters, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'queued')",
    )
    .bind(id)
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(&code)
    .bind(format.code())
    .bind(&saisie.table)
    .bind(&trace)
    .execute(&mut *op)
    .await?;
    sqlx::query("SELECT outbox_publier($1, $2)")
        .bind(EVENEMENT_EXPORT)
        .bind(json!({ "export_id": id }))
        .execute(&mut *op)
        .await?;
    op.auditer(
        "report.export_requested",
        "report",
        Some(id),
        None,
        Some(&json!({
            "report": code, "format": format.code(), "table": saisie.table, "filters": trace,
        })),
    )
    .await?;
    let reponse = op
        .memoriser(
            PORTEE,
            &cle,
            StatusCode::ACCEPTED,
            json!({ "id": id, "status": "queued" }),
        )
        .await?;
    op.valider().await?;
    Ok(reponse)
}

#[derive(sqlx::FromRow)]
struct Export {
    id: Uuid,
    report_type: String,
    table_code: Option<String>,
    format: String,
    filters: Value,
    etat: String,
    row_count: Option<i32>,
    size_bytes: Option<i64>,
    file_name: Option<String>,
    error: Option<String>,
    requested_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
    disponible: bool,
}

/// `GET /reports/exports` : mes cinquante derniers exports. Seuls ceux préparés
/// en arrière-plan ont une échéance ; ils passent devant, pour que des exports
/// remis aussitôt n'en chassent pas un fichier encore disponible.
pub async fn lister(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "report.export").await?;
    let exports: Vec<Export> = sqlx::query_as(
        "SELECT id, report_type, table_code, format, filters, row_count, size_bytes, file_name,
                error, requested_at, completed_at, expires_at,
                CASE WHEN expires_at <= now() THEN 'expired' ELSE status END AS etat,
                storage_path IS NOT NULL AND expires_at > now() AS disponible
         FROM export_jobs WHERE tenant_id = $1 AND requested_by = $2
         ORDER BY (status <> 'completed' OR expires_at IS NOT NULL) DESC, requested_at DESC
         LIMIT 50",
    )
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;
    let items: Vec<Value> = exports
        .into_iter()
        .map(|export| {
            json!({
                "id": export.id, "report": export.report_type, "table": export.table_code,
                "format": export.format, "filters": export.filters, "status": export.etat,
                "row_count": export.row_count, "size_bytes": export.size_bytes,
                "file_name": export.file_name, "error": export.error.as_deref().map(raison),
                "requested_at": export.requested_at, "completed_at": export.completed_at,
                "expires_at": export.expires_at, "downloadable": export.disponible,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

/// `GET /reports/exports/{id}/download` : URL signée de courte durée, pour le
/// demandeur seulement. L'émission est auditée : elle vaut téléchargement.
pub async fn telecharger(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(fichiers): Extension<Fichiers>,
    Path(id): Path<Uuid>,
) -> Resultat {
    /// Rapport, état, échec, chemin, nom, droits, non échu.
    type Range = (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
    );
    let mut op = acteur.ouvrir(&etat, "report.export").await?;
    let range: Option<Range> = sqlx::query_as(
        "SELECT report_type, status, error, storage_path, file_name, rights_hash,
                coalesce(expires_at > now(), false)
         FROM export_jobs WHERE tenant_id = $1 AND id = $2 AND requested_by = $3 FOR UPDATE",
    )
    .bind(acteur.tenant_id())
    .bind(id)
    .bind(acteur.user_id())
    .fetch_optional(&mut *op)
    .await?;
    let Some((code, statut, echec, chemin, nom, droits, valable)) = range else {
        return Err(ErreurApi::introuvable("Export introuvable."));
    };
    let rapport = TypeRapport::lire(&code)?;
    rapport.exiger(&op)?;
    match statut.as_str() {
        "completed" => {}
        "failed" => {
            let code = echec.unwrap_or_default();
            return Err(ErreurApi::conflit("EXPORT_FAILED", raison(&code)));
        }
        _ => {
            return Err(ErreurApi::conflit(
                "EXPORT_NOT_READY",
                "Ce fichier est encore en préparation.",
            ));
        }
    }
    let (Some(chemin), true) = (chemin, valable) else {
        return Err(ErreurApi::conflit(
            "EXPORT_EXPIRED",
            "Ce fichier n'est plus disponible. Préparez-le de nouveau.",
        ));
    };
    if droits != Some(rapport.empreinte_des_droits(&mut op).await?) {
        return Err(ErreurApi::conflit(
            "EXPORT_RIGHTS_CHANGED",
            "Vos droits ont changé depuis la préparation de ce fichier. Préparez-le de nouveau.",
        ));
    }
    let stockage = fichiers
        .as_ref()
        .ok_or_else(|| stockage_indisponible(SANS_STOCKAGE))?;
    let expire = Utc::now() + TimeDelta::seconds(i64::from(VALIDITE_LECTURE));
    let url = stockage
        .url_lecture(TenantId::from_uuid(acteur.tenant_id()), &chemin)
        .map_err(|erreur| ErreurApi::interne(&erreur))?;
    sqlx::query("UPDATE export_jobs SET downloaded_at = now() WHERE tenant_id = $1 AND id = $2")
        .bind(acteur.tenant_id())
        .bind(id)
        .execute(&mut *op)
        .await?;
    op.auditer(
        "report.export_downloaded",
        "report",
        Some(id),
        None,
        Some(&json!({ "report": code, "file_name": nom })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(json!({ "url": url, "expires_at": expire, "file_name": nom })).into_response())
}

#[derive(sqlx::FromRow)]
struct Travail {
    id: Uuid,
    requested_by: Uuid,
    report_type: String,
    format: String,
    table_code: Option<String>,
    filters: Value,
    attempts: i32,
    annee: i32,
}

impl Travail {
    fn commande(&self) -> Result<Commande, ErreurApi> {
        let filtres: HashMap<String, String> = serde_json::from_value(self.filters.clone())
            .map_err(|erreur| ErreurApi::interne(&erreur))?;
        Ok(Commande {
            rapport: TypeRapport::lire(&self.report_type)?,
            format: FormatExport::lire(&self.format)?,
            tableau: self.table_code.clone(),
            filtres: Filtres::lire(&filtres)?,
        })
    }

    /// Le demandeur, tel qu'il est maintenant : `Acteur::ouvrir` relit ses droits.
    fn acteur(&self, demande: &Demande<'_>) -> Acteur {
        Acteur {
            session: ContexteSession {
                user_id: self.requested_by,
                session_id: Uuid::nil(),
                tenant_id: demande.tenant_id,
                membership_id: Uuid::nil(),
                tenant_name: String::new(),
                email: String::new(),
            },
            contexte: RequestContext {
                request_id: format!("evenement:{}", demande.event_id),
                trace_id: String::new(),
                ip: None,
                appareil: Some("worker".to_string()),
            },
        }
    }
}

/// Le même à chaque essai : une reprise remplace le fichier, sans en laisser un
/// autre derrière elle.
fn chemin(annee: i32, id: Uuid, format: &str) -> String {
    format!("exports/{annee}/{id}.{format}")
}

enum Prise {
    Libre(Travail),
    /// Un autre worker le prépare.
    Occupee,
    /// Chaque essai a interrompu son worker avant de conclure.
    Epuisee,
    /// Déjà prêt, en échec ou disparu.
    Close,
}

enum Echec {
    /// Recommencer donnerait le même refus : code d'erreur de l'API.
    Definitif(String),
    /// Panne : l'essai suivant peut réussir.
    Passager(String),
}

impl From<ErreurApi> for Echec {
    fn from(erreur: ErreurApi) -> Self {
        match erreur.code() {
            code @ ("INTERNAL_ERROR" | "CONCURRENT_UPDATE") => Self::Passager(code.to_string()),
            code => Self::Definitif(code.to_string()),
        }
    }
}

fn base(erreur: sqlx::Error) -> String {
    format!("base de données : {erreur}")
}

fn export_demande(demande: &Demande<'_>) -> Result<Uuid, String> {
    demande
        .payload
        .get("export_id")
        .and_then(|valeur| valeur.as_str()?.parse().ok())
        .ok_or_else(|| "export_id absent de l'événement".to_string())
}

/// Prépare le fichier demandé. Une erreur demande un nouvel essai.
pub async fn traiter(
    etat: &AppState,
    fichiers: &Fichiers,
    demande: &Demande<'_>,
) -> Result<Issue, String> {
    let id = export_demande(demande)?;
    let reporter = |delai_secondes, motif: &str| {
        Ok(Issue::Reporte {
            delai_secondes,
            motif: motif.to_string(),
        })
    };
    let db = &etat.tenant_db;
    let Some(stockage) = fichiers else {
        // Passé un jour, un échec dit vaut mieux qu'une attente sans fin, qui
        // retiendrait aussi les demandes suivantes de la personne.
        if attend_depuis_un_jour(db, demande.tenant_id, id)
            .await
            .map_err(base)?
        {
            tracing::error!(export_id = %id, "export_abandonne_sans_stockage");
            echouer(db, None, demande.tenant_id, id, "EXPORT_FAILED")
                .await
                .map_err(base)?;
            return Ok(Issue::Termine);
        }
        return reporter(600, "stockage S3 non configuré");
    };
    let travail = match prendre(db, demande.tenant_id, id).await.map_err(base)? {
        Prise::Libre(travail) => travail,
        Prise::Occupee => return reporter(60, "export déjà en préparation"),
        Prise::Epuisee => {
            echouer(db, Some(stockage), demande.tenant_id, id, "EXPORT_FAILED")
                .await
                .map_err(base)?;
            return Ok(Issue::Termine);
        }
        Prise::Close => return Ok(Issue::Termine),
    };
    let code = match preparer(etat, stockage, &travail.acteur(demande), &travail).await {
        Ok(()) => return Ok(Issue::Termine),
        Err(Echec::Passager(motif)) if travail.attempts < ESSAIS_MAX => {
            remettre_en_file(db, demande.tenant_id, id)
                .await
                .map_err(base)?;
            return Err(motif);
        }
        Err(Echec::Passager(motif)) => {
            tracing::error!(export_id = %id, %motif, "export_abandonne");
            "EXPORT_FAILED".to_string()
        }
        Err(Echec::Definitif(code)) => code,
    };
    echouer(db, Some(stockage), demande.tenant_id, id, &code)
        .await
        .map_err(base)?;
    Ok(Issue::Termine)
}

/// À appeler quand la file abandonne l'événement.
pub async fn abandonner(
    db: &TenantDb,
    fichiers: &Fichiers,
    demande: &Demande<'_>,
) -> Result<(), String> {
    let id = export_demande(demande)?;
    echouer(
        db,
        fichiers.as_deref(),
        demande.tenant_id,
        id,
        "EXPORT_FAILED",
    )
    .await
    .map_err(base)
}

async fn attend_depuis_un_jour(
    db: &TenantDb,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM export_jobs WHERE tenant_id = $1 AND id = $2
                           AND requested_at < now() - interval '1 day')",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
}

async fn prendre(db: &TenantDb, tenant_id: Uuid, id: Uuid) -> Result<Prise, sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    let ligne: Option<(String, i32, bool)> = sqlx::query_as(
        "SELECT status, attempts,
                coalesce(started_at > now() - make_interval(secs => $3), false)
         FROM export_jobs WHERE tenant_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(PRISE_SECONDES)
    .fetch_optional(&mut *tx)
    .await?;
    match ligne {
        Some((statut, _, true)) if statut == "running" => return Ok(Prise::Occupee),
        Some((statut, essais, _)) if statut == "queued" || statut == "running" => {
            if essais >= ESSAIS_MAX {
                return Ok(Prise::Epuisee);
            }
        }
        _ => return Ok(Prise::Close),
    }
    let travail = sqlx::query_as(
        "UPDATE export_jobs SET status = 'running', started_at = now(), attempts = attempts + 1
         WHERE tenant_id = $1 AND id = $2
         RETURNING id, requested_by, report_type, format, table_code, filters, attempts,
                   extract(year FROM requested_at)::int AS annee",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Prise::Libre(travail))
}

/// Rend le travail à l'essai suivant.
async fn remettre_en_file(db: &TenantDb, tenant_id: Uuid, id: Uuid) -> Result<(), sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    sqlx::query(
        "UPDATE export_jobs SET status = 'queued'
         WHERE tenant_id = $1 AND id = $2 AND status = 'running'",
    )
    .bind(tenant_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// Arrête le travail sur un échec et prévient la personne, à qui l'écran promet
/// une réponse ; sans effet s'il est déjà conclu.
async fn echouer(
    db: &TenantDb,
    stockage: Option<&Stockage>,
    tenant_id: Uuid,
    id: Uuid,
    code: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = db.begin(TenantId::from_uuid(tenant_id), None).await?;
    let echoue: Option<(Uuid, i32, i32, String)> = sqlx::query_as(
        "UPDATE export_jobs SET status = 'failed', error = $3, completed_at = now()
         WHERE tenant_id = $1 AND id = $2 AND status IN ('queued', 'running')
         RETURNING requested_by, attempts, extract(year FROM requested_at)::int, format",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(code)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((demandeur, ..)) = &echoue {
        notifier(
            &mut tx,
            tenant_id,
            &[*demandeur],
            &Notification {
                type_code: "report.ready",
                titre: "Fichier non préparé",
                corps: raison(code),
                lien: Some("/rapports#fichiers"),
                donnees: json!({ "export_id": id }),
            },
        )
        .await?;
    }
    tx.commit().await?;
    // Un essai précédent a pu s'interrompre après l'écriture du fichier, et plus
    // aucune ligne ne mènerait l'entretien jusqu'à lui.
    if let (Some(stockage), Some((_, essais, annee, format))) = (stockage, echoue)
        && essais > 1
    {
        effacer(stockage, tenant_id, &chemin(annee, id, &format)).await;
    }
    Ok(())
}

async fn preparer(
    etat: &AppState,
    stockage: &Stockage,
    acteur: &Acteur,
    travail: &Travail,
) -> Result<(), Echec> {
    let commande = travail.commande()?;
    let mut op = acteur.ouvrir(etat, "report.export").await?;
    let droits = commande.rapport.empreinte_des_droits(&mut op).await?;
    let fichier = commande
        .produire(&mut op, commande.format.plafond_differe())
        .await?;
    // La connexion n'est pas retenue pendant l'envoi.
    op.valider().await?;

    let trace = commande.trace(&fichier);
    let titre = fichier.titre;
    let chemin = chemin(travail.annee, travail.id, &travail.format);
    let range = Range {
        chemin: &chemin,
        nom: &fichier.nom,
        lignes: i32::try_from(fichier.lignes).unwrap_or(i32::MAX),
        taille: i64::try_from(fichier.octets.len()).unwrap_or(i64::MAX),
        empreinte: hex::encode(Sha256::digest(&fichier.octets)),
        droits,
    };
    stockage
        .ecrire(
            TenantId::from_uuid(acteur.tenant_id()),
            &chemin,
            fichier.octets,
            commande.format.type_mime(),
            &disposition(&fichier.nom),
        )
        .await
        .map_err(|erreur| Echec::Passager(erreur.to_string()))?;
    let conclusion = ranger(etat, acteur, travail, &range, titre, &trace)
        .await
        .map_err(Echec::from);
    // Après une panne, la validation a pu aboutir sans que la réponse revienne :
    // vider le fichier livrerait un export vide. L'essai suivant le remplace.
    if matches!(conclusion, Err(Echec::Definitif(_))) {
        effacer(stockage, acteur.tenant_id(), &chemin).await;
    }
    conclusion
}

struct Range<'a> {
    chemin: &'a str,
    nom: &'a str,
    lignes: i32,
    taille: i64,
    empreinte: String,
    droits: String,
}

async fn ranger(
    etat: &AppState,
    acteur: &Acteur,
    travail: &Travail,
    range: &Range<'_>,
    titre: &str,
    trace: &Value,
) -> Result<(), ErreurApi> {
    let mut op = acteur.ouvrir(etat, "report.export").await?;
    let conclu = sqlx::query(
        "UPDATE export_jobs
            SET status = 'completed', error = NULL, storage_path = $4, file_name = $5,
                row_count = $6, size_bytes = $7, sha256 = $8, rights_hash = $9,
                completed_at = now(), expires_at = now() + make_interval(days => $10)
          WHERE tenant_id = $1 AND id = $2 AND status = 'running' AND attempts = $3",
    )
    .bind(acteur.tenant_id())
    .bind(travail.id)
    .bind(travail.attempts)
    .bind(range.chemin)
    .bind(range.nom)
    .bind(range.lignes)
    .bind(range.taille)
    .bind(&range.empreinte)
    .bind(&range.droits)
    .bind(CONSERVATION_JOURS)
    .execute(&mut *op)
    .await?
    .rows_affected()
        == 1;
    if !conclu {
        // Un autre worker a repris le travail : c'est lui qui conclut.
        return Ok(());
    }
    op.auditer(
        "report.exported",
        "report",
        Some(travail.id),
        None,
        Some(trace),
    )
    .await?;
    op.notifier(
        &[travail.requested_by],
        &Notification {
            type_code: "report.ready",
            titre: "Fichier prêt",
            corps: &format!(
                "L'export « {titre} » que vous avez demandé est prêt. Il sera effacé dans \
                 {CONSERVATION_JOURS} jours."
            ),
            lien: Some("/rapports#fichiers"),
            donnees: json!({ "export_id": travail.id }),
        },
    )
    .await?;
    op.valider().await
}

/// Un effacement manqué n'expose rien : aucune ligne ne mène plus au fichier.
async fn effacer(stockage: &Stockage, tenant_id: Uuid, chemin: &str) {
    if let Err(erreur) = stockage.vider(TenantId::from_uuid(tenant_id), chemin).await {
        tracing::warn!(%tenant_id, chemin, %erreur, "export_non_efface");
    }
}

/// Efface les fichiers arrivés à échéance et renvoie leur nombre. La ligne ne
/// perd son chemin qu'après l'effacement : un échec est repris au passage
/// suivant.
pub async fn effacer_echus(db: &TenantDb, fichiers: &Fichiers) -> Result<usize, sqlx::Error> {
    let Some(stockage) = fichiers else {
        return Ok(0);
    };
    let etablissements: Vec<Uuid> = sqlx::query_scalar("SELECT etablissements_tous()")
        .fetch_all(db.pool())
        .await?;
    let mut effaces = 0;
    for tenant_id in etablissements {
        let tenant = TenantId::from_uuid(tenant_id);
        let mut tx = db.begin(tenant, None).await?;
        let echus: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, storage_path FROM export_jobs
             WHERE tenant_id = $1 AND storage_path IS NOT NULL AND expires_at <= now()
             ORDER BY expires_at LIMIT 200",
        )
        .bind(tenant_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        for (id, chemin) in echus {
            if let Err(erreur) = stockage.vider(tenant, &chemin).await {
                tracing::error!(export_id = %id, %erreur, "exports_echus_non_effaces");
                return Ok(effaces);
            }
            let mut tx = db.begin(tenant, None).await?;
            sqlx::query(
                "UPDATE export_jobs SET storage_path = NULL WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            effaces += 1;
        }
    }
    Ok(effaces)
}
