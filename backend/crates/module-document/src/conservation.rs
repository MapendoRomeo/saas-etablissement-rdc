//! Conservation des fichiers (FR-DOC-006), exécutée chaque heure par le worker.
//!
//! Supprimer un document le retire aussitôt des écrans. Son fichier reste un temps
//! dans le stockage, puis en est effacé ; la fiche et le journal d'audit demeurent :
//! on sait toujours ce qui a existé, qui l'a supprimé, et quand le contenu a
//! disparu.
//!
//! Un envoi que personne n'a confirmé (navigateur fermé trop tôt) n'est ni analysé ni
//! servi : il ne reste qu'une journée. Rien d'autre n'est effacé : les durées légales
//! attendent l'avis juridique (Q29).

use kernel::TenantId;
use serde_json::json;
use socle::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use tenant_db::TenantDb;
use uuid::Uuid;

use crate::analyse::chemin_publie;
use crate::fichier::TypeFichier;
use crate::stockage::Stockage;

/// Délai par défaut, et plancher : la base refuse aussi un effacement plus tôt.
pub const DELAI_MIN_JOURS: i32 = 30;
const DELAI_MAX_JOURS: i32 = 3650;
const VARIABLE: &str = "DOCUMENTS_CONSERVATION_JOURS";
/// Après ce délai, un envoi jamais confirmé est abandonné. Son adresse d'envoi ne
/// vaut qu'un quart d'heure : plus rien ne peut y arriver.
pub(crate) const ABANDON_SECONDES: i32 = 24 * 3600;
/// Fichiers effacés par établissement et par passage.
const LOT: i64 = 200;

/// Lit `DOCUMENTS_CONSERVATION_JOURS`, trente jours si elle est absente.
pub fn delai_depuis_env() -> Result<i32, String> {
    lire_delai(&std::env::var(VARIABLE).unwrap_or_default())
}

fn lire_delai(valeur: &str) -> Result<i32, String> {
    let valeur = valeur.trim();
    if valeur.is_empty() {
        return Ok(DELAI_MIN_JOURS);
    }
    valeur
        .parse()
        .ok()
        .filter(|jours| (DELAI_MIN_JOURS..=DELAI_MAX_JOURS).contains(jours))
        .ok_or_else(|| {
            format!(
                "{VARIABLE} doit être un nombre de jours entre {DELAI_MIN_JOURS} et \
                 {DELAI_MAX_JOURS}"
            )
        })
}

/// Fichiers effacés dans toutes les écoles.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Bilan {
    pub supprimes: usize,
    pub abandonnes: usize,
}

/// Efface du stockage les fichiers des documents supprimés depuis plus de `jours`
/// jours et ceux des envois jamais confirmés, dans toutes les écoles. Rejouable : un
/// passage interrompu reprend où il s'était arrêté.
pub async fn faire_le_menage(
    db: &TenantDb,
    stockage: &Stockage,
    jours: i32,
) -> Result<Bilan, sqlx::Error> {
    let etablissements: Vec<Uuid> = sqlx::query_scalar("SELECT etablissements_tous()")
        .fetch_all(db.pool())
        .await?;
    let mut bilan = Bilan::default();
    for tenant_id in etablissements {
        let supprimes = effacer_etablissement(db, stockage, tenant_id, jours).await?;
        bilan.supprimes += supprimes.effaces;
        let abandonnes = effacer_abandonnes(db, stockage, tenant_id).await?;
        bilan.abandonnes += abandonnes.effaces;
        // Le stockage ne répond plus : les autres écoles attendent le prochain passage.
        if supprimes.interrompu || abandonnes.interrompu {
            break;
        }
    }
    Ok(bilan)
}

/// Le ménage n'a pas d'auteur : le journal le dit.
fn contexte(tenant_id: Uuid) -> ContexteAudit<'static> {
    ContexteAudit {
        tenant_id,
        acteur: None,
        request_id: "conservation",
        ip: None,
        appareil: Some("worker"),
    }
}

/// Résultat d'un passage dans une école.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Passage {
    pub effaces: usize,
    pub interrompu: bool,
}

pub async fn effacer_etablissement(
    db: &TenantDb,
    stockage: &Stockage,
    tenant_id: Uuid,
    jours: i32,
) -> Result<Passage, sqlx::Error> {
    let tenant = TenantId::from_uuid(tenant_id);
    let mut tx = db.begin(tenant, None).await?;
    let echus: Vec<(Uuid, String, String, i32)> = sqlx::query_as(
        "SELECT id, storage_path, mime_type, extract(year FROM created_at)::int FROM documents
         WHERE tenant_id = $1 AND status = 'deleted' AND purged_at IS NULL
           AND deleted_at <= now() - make_interval(hours => 24 * $2)
         ORDER BY deleted_at LIMIT $3",
    )
    .bind(tenant_id)
    .bind(jours.max(DELAI_MIN_JOURS))
    .bind(LOT)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut passage = Passage::default();
    for (id, chemin, mime, annee) in echus {
        // Supprimé pendant son analyse : la copie destinée aux lecteurs a pu être
        // écrite sans que la fiche la cite.
        let copie = TypeFichier::depuis_mime(&mime)
            .filter(|_| chemin.starts_with("depot/"))
            .map(|type_fichier| chemin_publie(annee, id, type_fichier));
        for chemin in [Some(chemin), copie].into_iter().flatten() {
            if let Err(erreur) = stockage.vider(tenant, &chemin).await {
                tracing::error!(document_id = %id, %erreur, "document_supprime_non_efface");
                passage.interrompu = true;
                return Ok(passage);
            }
        }
        let mut tx = db.begin(tenant, None).await?;
        let marque = sqlx::query(
            "UPDATE documents SET purged_at = now(), updated_at = now()
             WHERE tenant_id = $1 AND id = $2 AND status = 'deleted' AND purged_at IS NULL",
        )
        .bind(tenant_id)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if marque {
            ecrire_evenement(
                &mut tx,
                &contexte(tenant_id),
                EntreeAudit {
                    action: "document.purged",
                    ressource_type: "document",
                    ressource_id: Some(id),
                    avant: None,
                    apres: None,
                    metadata: &json!({ "retention_days": jours.max(DELAI_MIN_JOURS) }),
                },
            )
            .await?;
            passage.effaces += 1;
        }
        tx.commit().await?;
    }
    Ok(passage)
}

/// Vide les envois restés sans confirmation, puis clôt leur fiche.
pub async fn effacer_abandonnes(
    db: &TenantDb,
    stockage: &Stockage,
    tenant_id: Uuid,
) -> Result<Passage, sqlx::Error> {
    let tenant = TenantId::from_uuid(tenant_id);
    let mut tx = db.begin(tenant, None).await?;
    let abandonnes: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, storage_path FROM documents
         WHERE tenant_id = $1 AND status = 'pending'
           AND created_at <= now() - make_interval(secs => $2)
         ORDER BY created_at LIMIT $3",
    )
    .bind(tenant_id)
    .bind(f64::from(ABANDON_SECONDES))
    .bind(LOT)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut passage = Passage::default();
    for (id, chemin) in abandonnes {
        if let Err(erreur) = stockage.vider(tenant, &chemin).await {
            tracing::error!(document_id = %id, %erreur, "document_abandonne_non_efface");
            passage.interrompu = true;
            break;
        }
        if clore_abandonne(db, tenant, id).await? {
            passage.effaces += 1;
        }
    }
    Ok(passage)
}

/// Clôt la fiche d'un envoi jamais confirmé ; `false` si elle a changé entre-temps.
pub(crate) async fn clore_abandonne(
    db: &TenantDb,
    tenant: TenantId,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin(tenant, None).await?;
    let close = sqlx::query(
        "UPDATE documents SET status = 'deleted', deleted_at = now(), updated_at = now()
         WHERE tenant_id = $1 AND id = $2 AND status = 'pending'",
    )
    .bind(tenant.as_uuid())
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if close {
        ecrire_evenement(
            &mut tx,
            &contexte(tenant.as_uuid()),
            EntreeAudit {
                action: "document.deleted",
                ressource_type: "document",
                ressource_id: Some(id),
                avant: Some(&json!({ "status": "pending" })),
                apres: None,
                metadata: &json!({ "reason": "upload_never_confirmed" }),
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(close)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_delai_vaut_trente_jours_et_jamais_moins() {
        assert_eq!(lire_delai(""), Ok(30));
        assert_eq!(lire_delai(" 90 "), Ok(90));
        for refuse in ["0", "29", "-1", "3651", "trente", "30.5"] {
            let motif = lire_delai(refuse).expect_err(refuse);
            assert!(motif.contains("entre 30 et 3650"), "{motif}");
        }
    }
}
