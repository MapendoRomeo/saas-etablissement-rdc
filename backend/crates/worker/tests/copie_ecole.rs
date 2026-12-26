//! La copie des données d'une école archivée, de bout en bout dans le worker : préparée
//! par la boucle des événements, annoncée par e-mail à son propriétaire, effacée par le
//! ménage horaire une fois échue (FR-SAAS-005, BR-SBS-05). PostgreSQL requis ; le stockage
//! est une doublure.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{Method, Uri};
use kernel::TenantId;
use module_document::Services;
use module_document::stockage::Stockage;
use module_notification::envoi::{Courrier, Envois};
use module_reporting::ecole::EVENEMENT_COPIE;
use serde_json::json;
use socle::banc::{Banc, fichiers_de_l_archive};
use tenant_db::storage::StorageConfig;
use tokio::net::TcpListener;
use tokio::sync::watch;
use uuid::Uuid;
use worker::boucle::{Taches, entretenir, traiter_evenements};

/// Dernier contenu écrit à chaque adresse.
type Objets = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

async fn ranger(State(objets): State<Objets>, methode: Method, uri: Uri, corps: Bytes) {
    assert_eq!(methode, Method::PUT);
    let mut objets = objets.lock().expect("verrou");
    objets.insert(uri.path().to_string(), corps.to_vec());
}

async fn stockage() -> (Arc<Stockage>, Objets) {
    let objets = Objets::default();
    let ecoute = TcpListener::bind("127.0.0.1:0").await.expect("port");
    let adresse = ecoute.local_addr().expect("adresse");
    let app = Router::new()
        .fallback(ranger)
        .layer(DefaultBodyLimit::disable())
        .with_state(objets.clone());
    tokio::spawn(async move { axum::serve(ecoute, app).await });
    let config = StorageConfig::nouveau(
        &format!("http://{adresse}"),
        "us-east-1",
        "documents-test",
        "acces-de-test",
        "secret-de-test-non-reel",
    )
    .expect("configuration");
    (Arc::new(Stockage::nouveau(config).expect("client")), objets)
}

async fn etat(banc: &Banc, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM school_exports WHERE id = $1")
        .bind(id)
        .fetch_one(&banc.admin)
        .await
        .expect("copie")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn la_copie_d_une_ecole_archivee_se_prepare_s_annonce_par_e_mail_puis_s_efface() {
    let banc = Banc::nouveau(Router::new()).await;
    // La file est commune à la base de test : les restes des autres suites écriraient aussi
    // dans la doublure.
    sqlx::query(
        "UPDATE outbox_events SET status = 'done', processed_at = now() WHERE status <> 'dead'",
    )
    .execute(&banc.admin)
    .await
    .expect("file vidée");
    banc.ecole().await;
    sqlx::query("UPDATE users SET email_verified_at = now() WHERE id = $1")
        .bind(banc.directeur.user_id)
        .execute(&banc.admin)
        .await
        .expect("adresse vérifiée");
    sqlx::query("UPDATE tenants SET status = 'archived' WHERE id = $1")
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("école archivée");
    let db = banc.etat.tenant_db.clone();
    let id = Uuid::now_v7();
    let mut tx = db
        .begin(TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    sqlx::query(
        "INSERT INTO school_exports (id, tenant_id, requested_by, origin, with_documents)
         VALUES ($1, $2, $3, 'owner', true)",
    )
    .bind(id)
    .bind(banc.tenant)
    .bind(banc.directeur.user_id)
    .execute(&mut *tx)
    .await
    .expect("demande");
    sqlx::query("SELECT outbox_publier($1, $2)")
        .bind(EVENEMENT_COPIE)
        .bind(json!({ "export_id": id }))
        .execute(&mut *tx)
        .await
        .expect("événement");
    tx.commit().await.expect("validation");

    let (stockage, objets) = stockage().await;
    let taches = Arc::new(Taches {
        db: db.clone(),
        envois: Envois {
            db: db.clone(),
            courrier: Some(Courrier::Autre(banc.emails.clone())),
            telephones: Vec::new(),
            url_web: Some("https://ecole.example".to_string()),
        },
        documents: Services {
            stockage: Some(stockage.clone()),
            ..Services::default()
        },
        etat: banc.etat.clone(),
    });
    let (arreter, arret) = watch::channel(false);
    let boucle = tokio::spawn(traiter_evenements(
        taches,
        Duration::from_millis(50),
        arret.clone(),
    ));
    let debut = Instant::now();
    let message = loop {
        let recus = banc.emails.messages();
        if let Some(message) = recus
            .into_iter()
            .find(|message| message.destinataire == banc.directeur.email)
        {
            break message;
        }
        assert!(debut.elapsed() < Duration::from_secs(90), "copie attendue");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(etat(&banc, id).await, "completed");
    assert!(
        message.sujet.starts_with("Copie des données prête"),
        "{}",
        message.sujet
    );
    assert!(
        message
            .corps_texte
            .contains("https://ecole.example/donnees-ecole"),
        "{}",
        message.corps_texte
    );
    let chemin = {
        let objets = objets.lock().expect("verrou");
        let (chemin, archive) = objets.first_key_value().expect("archive");
        assert_eq!(objets.len(), 1);
        assert!(chemin.ends_with(&format!("{id}-1.zip")), "{chemin}");
        let fichiers = fichiers_de_l_archive(archive);
        assert!(
            fichiers.contains_key("LISEZ-MOI.txt") && fichiers.contains_key("3-eleves/eleves.csv")
        );
        chemin.clone()
    };

    sqlx::query("UPDATE school_exports SET expires_at = now() WHERE id = $1")
        .bind(id)
        .execute(&banc.admin)
        .await
        .expect("échéance");
    let menage = tokio::spawn(entretenir(db, Some(stockage), arret));
    while !objets.lock().expect("verrou")[&chemin].is_empty() {
        assert!(debut.elapsed() < Duration::from_secs(150), "archive gardée");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    arreter.send_replace(true);
    for tache in [boucle, menage] {
        tokio::time::timeout(Duration::from_secs(60), tache)
            .await
            .expect("arrêt")
            .expect("tâche terminée sans panique");
    }
}
