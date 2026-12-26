//! Le ménage horaire efface du stockage le fichier d'un document supprimé depuis plus
//! de trente jours, et celui d'un envoi que personne n'a confirmé depuis un jour
//! (FR-DOC-006). PostgreSQL requis ; le stockage est une doublure.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, Uri};
use module_document::stockage::Stockage;
use socle::banc::Banc;
use tenant_db::storage::StorageConfig;
use tokio::net::TcpListener;
use tokio::sync::watch;
use uuid::Uuid;
use worker::boucle::entretenir;

type Ecritures = Arc<Mutex<Vec<(Method, String, usize)>>>;

/// Retient ce qui est écrit, sans rien garder.
async fn retenir(State(recues): State<Ecritures>, methode: Method, uri: Uri, corps: Bytes) {
    let ecriture = (methode, uri.path().to_string(), corps.len());
    recues.lock().expect("verrou").push(ecriture);
}

async fn doublure() -> (StorageConfig, Ecritures) {
    let recues = Ecritures::default();
    let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("port");
    let adresse = ecoute.local_addr().expect("adresse");
    let app = Router::new().fallback(retenir).with_state(recues.clone());
    tokio::spawn(async move { axum::serve(ecoute, app).await });
    let config = StorageConfig::nouveau(
        &format!("http://{adresse}"),
        "us-east-1",
        "documents-test",
        "acces-de-test",
        "secret-de-test-non-reel",
    )
    .expect("configuration");
    (config, recues)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn le_menage_efface_le_fichier_d_un_document_supprime_et_garde_les_autres() {
    let banc = Banc::nouveau(Router::new()).await;
    let deposer = async |statut: &str, jours: i32| -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO documents
                 (id, tenant_id, owner_type, category, title, original_filename, mime_type,
                  size_bytes, storage_path, uploaded_by, status, scan_result, scanned_at,
                  checksum_sha256, deleted_at)
             SELECT id, $1, 'school', 'other', 'Pièce', 'piece.pdf', 'application/pdf', 10,
                    'documents/2026/' || id || '.pdf', $2, $3, 'clean', now(), 'essai',
                    CASE $3 WHEN 'deleted' THEN now() - make_interval(days => $4) END
             FROM gen_random_uuid() id
             RETURNING id",
        )
        .bind(banc.tenant)
        .bind(banc.directeur.user_id)
        .bind(statut)
        .bind(jours)
        .fetch_one(&banc.admin)
        .await
        .expect("document")
    };
    let echu = deposer("deleted", 31).await;
    let recent = deposer("deleted", 29).await;
    let garde = deposer("available", 0).await;
    let envoyer = async |statut: &str, heures: i32| -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO documents
                 (id, tenant_id, owner_type, category, title, original_filename, mime_type,
                  size_bytes, storage_path, uploaded_by, status, created_at)
             SELECT id, $1, 'school', 'other', 'Pièce', 'piece.pdf', 'application/pdf', 10,
                    'depot/' || id, $2, $3, now() - make_interval(hours => $4)
             FROM gen_random_uuid() id
             RETURNING id",
        )
        .bind(banc.tenant)
        .bind(banc.directeur.user_id)
        .bind(statut)
        .bind(heures)
        .fetch_one(&banc.admin)
        .await
        .expect("envoi")
    };
    let abandonne = envoyer("pending", 25).await;
    let en_cours = envoyer("pending", 1).await;
    let confirme = envoyer("uploaded", 25).await;
    let statut = async |id: Uuid| -> String {
        sqlx::query_scalar("SELECT status FROM documents WHERE id = $1")
            .bind(id)
            .fetch_one(&banc.admin)
            .await
            .expect("fiche conservée")
    };
    let efface = async |id: Uuid| -> bool {
        sqlx::query_scalar("SELECT purged_at IS NOT NULL FROM documents WHERE id = $1")
            .bind(id)
            .fetch_one(&banc.admin)
            .await
            .expect("fiche conservée")
    };

    let (config, ecritures) = doublure().await;
    let stockage = Some(Arc::new(Stockage::nouveau(config).expect("client")));
    let (arreter, arret) = watch::channel(false);
    let worker = tokio::spawn(entretenir(banc.etat.tenant_db.clone(), stockage, arret));
    let debut = Instant::now();
    while !efface(echu).await || statut(abandonne).await != "deleted" {
        assert!(debut.elapsed() < Duration::from_secs(60), "fichier gardé");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    arreter.send_replace(true);
    tokio::time::timeout(Duration::from_secs(60), worker)
        .await
        .expect("arrêt")
        .expect("tâche terminée sans panique");
    assert!(!efface(recent).await && !efface(garde).await);
    assert_eq!(statut(en_cours).await, "pending");
    assert_eq!(statut(confirme).await, "uploaded");
    let racine = format!("/documents-test/tenants/{}", banc.tenant);
    assert_eq!(
        *ecritures.lock().expect("verrou"),
        [
            (
                Method::PUT,
                format!("{racine}/documents/2026/{echu}.pdf"),
                0
            ),
            (Method::PUT, format!("{racine}/depot/{abandonne}"), 0),
        ],
        "deux objets, remplacés par du vide"
    );
}
