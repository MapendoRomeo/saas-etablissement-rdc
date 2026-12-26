//! Conservation (FR-DOC-006) : le fichier d'un document supprimé s'efface après un
//! délai, jamais avant ; celui d'un envoi jamais confirmé, après un jour. La fiche et
//! le journal restent, et rien d'autre ne bouge.

use axum::http::StatusCode;
use module_document::conservation::{Passage, effacer_abandonnes, effacer_etablissement};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::faux_services::Clamd;
use crate::{Atelier, CHEMIN, PDF, identifiant, saisie};

/// Contenu rangé sous `documents/` ou `depot/` pour ce document.
fn contenu(atelier: &Atelier, id: Uuid, dossier: &str) -> Vec<u8> {
    let cle = atelier
        .s3
        .cles()
        .into_iter()
        .find(|cle| cle.contains(&format!("/{dossier}/")) && cle.contains(&id.to_string()))
        .expect("objet");
    atelier.s3.objet(&cle).expect("objet").contenu
}

async fn supprimer(atelier: &Atelier, id: Uuid, heures: i32) {
    let banc = &atelier.banc;
    let (statut, _) = banc
        .appeler("DELETE", &format!("{CHEMIN}/{id}"), &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    vieillir(atelier, id, heures).await;
}

async fn vieillir(atelier: &Atelier, id: Uuid, heures: i32) {
    sqlx::query(
        "UPDATE documents SET deleted_at = now() - make_interval(hours => $2) WHERE id = $1",
    )
    .bind(id)
    .bind(heures)
    .execute(&atelier.banc.admin)
    .await
    .expect("vieillissement");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_fichier_d_un_document_supprime_s_efface_apres_trente_jours_jamais_avant() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let deposer = async || {
        atelier
            .deposer_et_analyser(
                &banc.directeur,
                saisie("student", Some(ecole.eleves_a[0].id), "identity"),
            )
            .await
    };
    let (echu, recent, garde) = (deposer().await, deposer().await, deposer().await);
    supprimer(&atelier, echu, 30 * 24 + 1).await;
    supprimer(&atelier, recent, 30 * 24 - 1).await;

    let db = &banc.etat.tenant_db;
    let stockage = atelier.services.stockage.as_deref().expect("stockage");
    let etat = async |id: Uuid| -> (String, bool) {
        sqlx::query_as("SELECT status, purged_at IS NOT NULL FROM documents WHERE id = $1")
            .bind(id)
            .fetch_one(&banc.admin)
            .await
            .expect("fiche conservée")
    };
    let passer = async |jours: i32| {
        effacer_etablissement(db, stockage, banc.tenant, jours)
            .await
            .expect("ménage")
    };
    let efface = |effaces| Passage {
        effaces,
        interrompu: false,
    };
    // Un délai plus long s'applique ; un délai plus court ne descend pas sous trente
    // jours.
    assert_eq!(passer(60).await, efface(0));
    assert_eq!(contenu(&atelier, echu, "documents"), PDF);
    assert_eq!(passer(1).await, efface(1));
    assert!(contenu(&atelier, echu, "documents").is_empty());
    for intact in [recent, garde] {
        assert_eq!(contenu(&atelier, intact, "documents"), PDF);
    }
    assert_eq!(etat(echu).await, ("deleted".to_string(), true));
    assert_eq!(etat(recent).await, ("deleted".to_string(), false));
    assert_eq!(etat(garde).await, ("available".to_string(), false));

    // Un second passage ne recommence pas, et le journal dit les deux gestes.
    assert_eq!(passer(30).await, efface(0));
    assert_eq!(banc.audits("document.purged").await, 1);
    assert_eq!(banc.audits("document.deleted").await, 2);
    let trace: (Option<Uuid>, Uuid) = sqlx::query_as(
        "SELECT actor_user_id, resource_id FROM audit_events
          WHERE tenant_id = $1 AND action = 'document.purged'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("journal");
    assert_eq!(trace, (None, echu));

    // La base refuse elle-même un effacement trop tôt.
    let refus = sqlx::query("UPDATE documents SET purged_at = now() WHERE id = $1")
        .bind(recent)
        .execute(&banc.admin)
        .await
        .expect_err("trop tôt");
    assert!(
        refus.to_string().contains("documents_efface_check"),
        "{refus}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_envoi_jamais_confirme_est_vide_et_clos_apres_un_jour() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    // Le fichier arrive au stockage, puis le navigateur se ferme.
    let envoyer = async || -> Uuid {
        let (_, corps) = atelier
            .demander(&banc.directeur, saisie("school", None, "regulation"))
            .await;
        let url = corps["upload"]["url"].as_str().expect("URL");
        assert_eq!(atelier.envoyer(url, PDF).await, 200);
        identifiant(&corps["document"])
    };
    let (hier, recent) = (envoyer().await, envoyer().await);
    let confirme = atelier
        .deposer(&banc.directeur, saisie("school", None, "regulation"), PDF)
        .await;
    for (id, heures) in [(hier, 25), (recent, 23), (confirme, 25)] {
        sqlx::query(
            "UPDATE documents SET created_at = now() - make_interval(hours => $2) WHERE id = $1",
        )
        .bind(id)
        .bind(heures)
        .execute(&banc.admin)
        .await
        .expect("vieillissement");
    }
    let stockage = atelier.services.stockage.as_deref().expect("stockage");
    let passer = async || {
        effacer_abandonnes(&banc.etat.tenant_db, stockage, banc.tenant)
            .await
            .expect("ménage")
    };
    assert_eq!(
        passer().await,
        Passage {
            effaces: 1,
            interrompu: false
        }
    );
    assert!(contenu(&atelier, hier, "depot").is_empty());
    for garde in [recent, confirme] {
        assert_eq!(contenu(&atelier, garde, "depot"), PDF);
    }
    for (id, attendu) in [
        (hier, "deleted"),
        (recent, "pending"),
        (confirme, "uploaded"),
    ] {
        let statut: String = sqlx::query_scalar("SELECT status FROM documents WHERE id = $1")
            .bind(id)
            .fetch_one(&banc.admin)
            .await
            .expect("fiche conservée");
        assert_eq!(statut, attendu);
    }
    // Un second passage ne recommence pas ; le journal dit pourquoi, sans auteur.
    assert_eq!(passer().await, Passage::default());
    let traces: Vec<(Option<Uuid>, Uuid, Value)> = sqlx::query_as(
        "SELECT actor_user_id, resource_id, metadata FROM audit_events
          WHERE tenant_id = $1 AND action = 'document.deleted'",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("journal");
    assert_eq!(traces.len(), 1);
    assert_eq!((traces[0].0, traces[0].1), (None, hier));
    assert_eq!(traces[0].2["reason"], json!("upload_never_confirmed"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_document_supprime_pendant_son_analyse_ne_laisse_aucune_copie() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let id = atelier
        .deposer_et_analyser(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    // La copie est écrite, mais la fiche a été supprimée juste avant de la citer.
    sqlx::query(
        "UPDATE documents SET status = 'deleted', storage_path = 'depot/' || id::text
          WHERE id = $1",
    )
    .bind(id)
    .execute(&banc.admin)
    .await
    .expect("suppression pendant l'analyse");
    vieillir(&atelier, id, 31 * 24).await;
    assert_eq!(contenu(&atelier, id, "documents"), PDF);
    let stockage = atelier.services.stockage.as_deref().expect("stockage");
    effacer_etablissement(&banc.etat.tenant_db, stockage, banc.tenant, 30)
        .await
        .expect("ménage");
    for dossier in ["documents", "depot"] {
        assert!(contenu(&atelier, id, dossier).is_empty(), "{dossier}");
    }
}
