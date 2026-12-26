//! Traitement des documents reçus, exécuté par le worker (US-15-02).
//!
//! 1. Contenu relu depuis `depot/` : taille, signature et structure.
//! 2. Analyse antivirus. Sans analyseur, l'événement est reporté : le document
//!    reste « reçu », donc non téléchargeable.
//! 3. Copie nettoyée de ses métadonnées sous `documents/`, puis passage à
//!    « disponible » ; le dépôt est vidé.
//!
//! Une reprise repart du début sans effet de bord : seul le passage de
//! « reçu » à un état final est enregistré, une fois.

use kernel::TenantId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use socle::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use socle::notifier::{Notification, comptes_des_eleves, notifier};
use sqlx::PgConnection;
use tenant_db::TenantDb;
use uuid::Uuid;

use crate::Services;
use crate::antivirus::Verdict;
use crate::conservation::{ABANDON_SECONDES, clore_abandonne};
use crate::fichier::{TAILLE_MAX, TypeFichier, disposition, nettoyer};
use crate::stockage::ErreurStockage;

/// Publié à la demande d'URL : fait oublier un dépôt jamais finalisé.
pub const EVENEMENT_DEMANDE: &str = "document.upload_requested";
/// Publié à la finalisation : contrôle et analyse antivirus.
pub const EVENEMENT_RECU: &str = "document.uploaded";

/// Attente avant de représenter un document si un service n'est pas configuré.
const REPORT_SECONDES: i32 = 600;

/// Issue d'un traitement qui n'a pas échoué.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    Termine,
    /// À représenter plus tard, sans compter une tentative.
    Reporte {
        delai_secondes: i32,
        motif: String,
    },
}

/// Événement de la file, réduit à ce dont ce module a besoin.
#[derive(Debug, Clone)]
pub struct Demande<'a> {
    pub event_id: Uuid,
    pub event_type: &'a str,
    pub tenant_id: Uuid,
    pub payload: &'a Value,
}

impl Demande<'_> {
    fn document(&self) -> Option<Uuid> {
        self.payload.get("document_id")?.as_str()?.parse().ok()
    }
}

#[derive(sqlx::FromRow)]
struct Recu {
    id: Uuid,
    owner_type: String,
    owner_id: Option<Uuid>,
    original_filename: String,
    mime_type: String,
    size_bytes: i64,
    storage_path: String,
    access_level: String,
    uploaded_by: Uuid,
    annee: i32,
}

/// Décision finale sur un document.
enum Decision {
    Disponible {
        chemin: String,
        taille: i64,
        empreinte: String,
    },
    Bloque(String),
}

/// Emplacement servi aux lecteurs ; seul le worker y écrit.
pub(crate) fn chemin_publie(annee: i32, id: Uuid, type_fichier: TypeFichier) -> String {
    format!("documents/{annee}/{id}.{}", type_fichier.extension())
}

fn base(erreur: sqlx::Error) -> String {
    format!("base de données : {erreur}")
}

pub async fn traiter(
    db: &TenantDb,
    services: &Services,
    demande: &Demande<'_>,
) -> Result<Issue, String> {
    let id = demande
        .document()
        .ok_or_else(|| "document_id absent de l'événement".to_string())?;
    match demande.event_type {
        EVENEMENT_DEMANDE => oublier(db, services, demande.tenant_id, id).await,
        EVENEMENT_RECU => analyser(db, services, demande, id).await,
        autre => Err(format!("événement inconnu : {autre}")),
    }
}

/// Vide puis clôt un dépôt que personne n'a confirmé. Le ménage horaire
/// ([`crate::conservation`]) rattrape ceux dont l'événement s'est perdu.
async fn oublier(
    db: &TenantDb,
    services: &Services,
    tenant_id: Uuid,
    id: Uuid,
) -> Result<Issue, String> {
    let tenant = TenantId::from_uuid(tenant_id);
    let mut tx = db.begin(tenant, None).await.map_err(base)?;
    let ouvert: Option<(String, f64)> = sqlx::query_as(
        "SELECT storage_path, (extract(epoch FROM created_at - now()) + $3)::float8
           FROM documents WHERE tenant_id = $1 AND id = $2 AND status = 'pending'",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(ABANDON_SECONDES)
    .fetch_optional(&mut *tx)
    .await
    .map_err(base)?;
    tx.commit().await.map_err(base)?;
    // Finalisé ou supprimé entre-temps.
    let Some((chemin, restantes)) = ouvert else {
        return Ok(Issue::Termine);
    };
    if restantes > 0.0 {
        return Ok(Issue::Reporte {
            delai_secondes: restantes.ceil().min(f64::from(ABANDON_SECONDES)) as i32,
            motif: "dépôt en attente de finalisation".to_string(),
        });
    }
    if let Some(stockage) = &services.stockage {
        stockage
            .vider(tenant, &chemin)
            .await
            .map_err(|erreur| format!("stockage : {erreur}"))?;
    }
    clore_abandonne(db, tenant, id).await.map_err(base)?;
    Ok(Issue::Termine)
}

async fn analyser(
    db: &TenantDb,
    services: &Services,
    demande: &Demande<'_>,
    id: Uuid,
) -> Result<Issue, String> {
    let tenant = TenantId::from_uuid(demande.tenant_id);
    let mut tx = db.begin(tenant, None).await.map_err(base)?;
    let recu: Option<Recu> = sqlx::query_as(
        "SELECT id, owner_type, owner_id, original_filename, mime_type, size_bytes, storage_path,
                access_level, uploaded_by, extract(year FROM created_at)::int AS annee
         FROM documents WHERE tenant_id = $1 AND id = $2 AND status = 'uploaded'",
    )
    .bind(demande.tenant_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(base)?;
    tx.commit().await.map_err(base)?;
    let Some(recu) = recu else {
        return Ok(Issue::Termine);
    };
    let reporter = |motif: &str| {
        Ok(Issue::Reporte {
            delai_secondes: REPORT_SECONDES,
            motif: motif.to_string(),
        })
    };
    let Some(stockage) = &services.stockage else {
        return reporter("stockage S3 non configuré");
    };
    let Some(analyseur) = &services.analyseur else {
        return reporter("antivirus non configuré (CLAMAV_ADDR)");
    };

    let max = usize::try_from(TAILLE_MAX).unwrap_or(usize::MAX);
    let decision = match stockage.lire(tenant, &recu.storage_path, max).await {
        Err(ErreurStockage::TropGrand) => Decision::Bloque("size_mismatch".to_string()),
        Err(erreur) => return Err(erreur.to_string()),
        Ok(contenu) => match verifier(&recu, &contenu) {
            Err(resultat) => Decision::Bloque(resultat.to_string()),
            Ok((type_fichier, propre)) => {
                match analyseur
                    .analyser(&contenu)
                    .await
                    .map_err(|e| e.to_string())?
                {
                    Verdict::Infecte(signature) => {
                        Decision::Bloque(format!("infected: {signature}"))
                    }
                    Verdict::Sain => {
                        let chemin = chemin_publie(recu.annee, recu.id, type_fichier);
                        let taille = i64::try_from(propre.len()).unwrap_or(TAILLE_MAX);
                        let empreinte = hex::encode(Sha256::digest(&propre));
                        stockage
                            .ecrire(
                                tenant,
                                &chemin,
                                propre,
                                type_fichier.mime(),
                                &disposition(&recu.original_filename),
                            )
                            .await
                            .map_err(|erreur| erreur.to_string())?;
                        Decision::Disponible {
                            chemin,
                            taille,
                            empreinte,
                        }
                    }
                }
            }
        },
    };

    let mut tx = db.begin(tenant, None).await.map_err(base)?;
    let enregistre = enregistrer(&mut tx, demande, &recu, &decision)
        .await
        .map_err(base)?;
    tx.commit().await.map_err(base)?;
    if enregistre && let Err(erreur) = stockage.vider(tenant, &recu.storage_path).await {
        // Le dépôt n'est jamais servi : un effacement manqué n'expose rien.
        tracing::warn!(document_id = %id, %erreur, "document_depot_non_efface");
    }
    Ok(Issue::Termine)
}

fn verifier(recu: &Recu, contenu: &[u8]) -> Result<(TypeFichier, Vec<u8>), &'static str> {
    if i64::try_from(contenu.len()).ok() != Some(recu.size_bytes) {
        return Err("size_mismatch");
    }
    let type_fichier = TypeFichier::detecter(contenu)
        .filter(|reel| reel.mime() == recu.mime_type)
        .ok_or("type_mismatch")?;
    let propre = nettoyer(type_fichier, contenu).ok_or("corrupted")?;
    Ok((type_fichier, propre))
}

/// `false` si un autre traitement a déjà conclu, ou si le document a été
/// supprimé pendant l'analyse.
async fn enregistrer(
    conn: &mut PgConnection,
    demande: &Demande<'_>,
    recu: &Recu,
    decision: &Decision,
) -> Result<bool, sqlx::Error> {
    let tenant_id = demande.tenant_id;
    let (statut, resultat) = match decision {
        Decision::Disponible { .. } => ("available", "clean"),
        Decision::Bloque(resultat) => ("quarantined", resultat.as_str()),
    };
    let (chemin, taille, empreinte) = match decision {
        Decision::Disponible {
            chemin,
            taille,
            empreinte,
        } => (chemin.as_str(), *taille, Some(empreinte.as_str())),
        Decision::Bloque(_) => (recu.storage_path.as_str(), recu.size_bytes, None),
    };
    let modifie = sqlx::query(
        "UPDATE documents
            SET status = $3, scan_result = $4, scan_error = NULL, scanned_at = now(),
                storage_path = $5, size_bytes = $6, checksum_sha256 = $7, updated_at = now()
          WHERE tenant_id = $1 AND id = $2 AND status = 'uploaded'",
    )
    .bind(tenant_id)
    .bind(recu.id)
    .bind(statut)
    .bind(resultat)
    .bind(chemin)
    .bind(taille)
    .bind(empreinte)
    .execute(&mut *conn)
    .await?
    .rows_affected()
        == 1;
    if !modifie {
        return Ok(false);
    }
    let reference = format!("evenement:{}", demande.event_id);
    ecrire_evenement(
        &mut *conn,
        &ContexteAudit {
            tenant_id,
            acteur: None,
            request_id: &reference,
            ip: None,
            appareil: Some("worker"),
        },
        EntreeAudit {
            action: "document.scanned",
            ressource_type: "document",
            ressource_id: Some(recu.id),
            avant: None,
            apres: Some(&json!({ "status": statut, "result": resultat })),
            metadata: &json!({}),
        },
    )
    .await?;
    prevenir(conn, tenant_id, recu, decision).await?;
    Ok(true)
}

/// La famille apprend qu'un document lui est partagé ; l'auteur, que le sien
/// est bloqué. Aucun titre : il peut être sensible.
async fn prevenir(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    recu: &Recu,
    decision: &Decision,
) -> Result<(), sqlx::Error> {
    let donnees = json!({ "document_id": recu.id });
    match decision {
        Decision::Disponible { .. } => {
            let (Some(entite), "family") = (recu.owner_id, recu.access_level.as_str()) else {
                return Ok(());
            };
            let eleves = if recu.owner_type == "class" {
                sqlx::query_scalar(
                    "SELECT DISTINCT student_id FROM enrollments
                      WHERE tenant_id = $1 AND class_id = $2 AND status = 'active'",
                )
                .bind(tenant_id)
                .bind(entite)
                .fetch_all(&mut *conn)
                .await?
            } else {
                vec![entite]
            };
            let comptes = comptes_des_eleves(conn, tenant_id, &eleves).await?;
            notifier(
                conn,
                tenant_id,
                &comptes,
                &Notification {
                    type_code: "document.available",
                    titre: "Nouveau document",
                    corps: "L'établissement partage un nouveau document avec vous.",
                    lien: Some("/documents"),
                    donnees,
                },
            )
            .await?;
        }
        Decision::Bloque(_) => {
            notifier(
                conn,
                tenant_id,
                &[recu.uploaded_by],
                &Notification {
                    type_code: "document.rejected",
                    titre: "Document refusé",
                    corps: "Un document que vous avez déposé n'a pas passé les contrôles. \
                            Consultez-le pour en connaître la raison.",
                    lien: Some("/documents"),
                    donnees,
                },
            )
            .await?;
        }
    }
    Ok(())
}

/// À appeler quand la file abandonne l'événement : le document reste bloqué et
/// l'écran propose de relancer l'analyse.
pub async fn abandonner(db: &TenantDb, demande: &Demande<'_>, motif: &str) -> Result<(), String> {
    let (Some(id), EVENEMENT_RECU) = (demande.document(), demande.event_type) else {
        return Ok(());
    };
    let tenant_id = demande.tenant_id;
    let mut tx = db
        .begin(TenantId::from_uuid(tenant_id), None)
        .await
        .map_err(base)?;
    sqlx::query(
        "UPDATE documents SET scan_error = left($3, 300), updated_at = now()
          WHERE tenant_id = $1 AND id = $2 AND status = 'uploaded'",
    )
    .bind(tenant_id)
    .bind(id)
    .bind(motif)
    .execute(&mut *tx)
    .await
    .map_err(base)?;
    tx.commit().await.map_err(base)
}
