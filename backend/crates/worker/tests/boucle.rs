//! La boucle du worker, de l'événement publié à sa clôture (PostgreSQL requis).

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use kernel::TenantId;
use module_document::Services;
use module_notification::envoi::{Courrier, Envois};
use serde_json::json;
use socle::banc::Banc;
use socle::notifier::Notification;
use tokio::sync::watch;
use uuid::Uuid;
use worker::boucle::{Taches, traiter_evenements};

async fn publier(banc: &Banc, type_evenement: &str) -> Uuid {
    let mut tx = banc
        .etat
        .tenant_db
        .begin(TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let sujet = Uuid::now_v7();
    let id = sqlx::query_scalar("SELECT outbox_publier($1, $2)")
        .bind(type_evenement)
        .bind(json!({ "document_id": sujet, "export_id": sujet }))
        .fetch_one(&mut *tx)
        .await
        .expect("événement");
    tx.commit().await.expect("validation");
    id
}

async fn etat(banc: &Banc, id: Uuid) -> (String, i32, Option<String>) {
    sqlx::query_as("SELECT status, attempts, last_error FROM outbox_events WHERE id = $1")
        .bind(id)
        .fetch_one(&banc.admin)
        .await
        .expect("événement")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn la_boucle_envoie_clot_reprend_et_s_arrete_proprement() {
    let banc = Banc::nouveau(Router::new()).await;
    // La file est commune à la base de test : on écarte les restes des autres
    // suites pour ne mesurer que ce scénario.
    sqlx::query(
        "UPDATE outbox_events SET status = 'done', processed_at = now() WHERE status <> 'dead'",
    )
    .execute(&banc.admin)
    .await
    .expect("file vidée");
    let parent = banc.compte("PARENT").await;
    sqlx::query("UPDATE users SET email_verified_at = now() WHERE id = $1")
        .bind(parent.user_id)
        .execute(&banc.admin)
        .await
        .expect("adresse vérifiée");

    let db = banc.etat.tenant_db.clone();
    let taches = Arc::new(Taches {
        db: db.clone(),
        envois: Envois {
            db: db.clone(),
            courrier: Some(Courrier::Autre(banc.emails.clone())),
            telephones: Vec::new(),
            url_web: None,
        },
        documents: Services::default(),
        etat: banc.etat.clone(),
    });
    let (arreter, arret) = watch::channel(false);
    let boucle = tokio::spawn(traiter_evenements(taches, Duration::from_millis(50), arret));

    let mut tx = db
        .begin(TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    // Plus d'événements que de traitements simultanés.
    for rang in 0..20 {
        socle::notifier::notifier(
            &mut tx,
            banc.tenant,
            &[parent.user_id],
            &Notification {
                type_code: "reportcard.published",
                titre: &format!("Bulletin {rang}"),
                corps: "Un bulletin est disponible.",
                lien: None,
                donnees: json!({}),
            },
        )
        .await
        .expect("dépôt");
    }
    tx.commit().await.expect("validation");
    let inconnu = publier(&banc, "essai.type_inconnu").await;
    let document_disparu = publier(&banc, "document.uploaded").await;
    let export = publier(&banc, "report.export_requested").await;

    let debut = Instant::now();
    loop {
        let restants: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox_events
              WHERE tenant_id = $1 AND status <> 'done'
                AND (last_error IS NULL
                     OR event_type NOT IN ('essai.type_inconnu', 'report.export_requested'))",
        )
        .bind(banc.tenant)
        .fetch_one(&banc.admin)
        .await
        .expect("restants");
        if restants == 0 {
            break;
        }
        assert!(
            debut.elapsed() < Duration::from_secs(60),
            "{restants} événements non traités"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(banc.emails.messages().len(), 20);
    assert_eq!(etat(&banc, document_disparu).await.0, "done");
    // Un gros export attend le stockage, sans perdre un de ses essais.
    assert_eq!(
        etat(&banc, export).await,
        (
            "pending".to_string(),
            0,
            Some("stockage S3 non configuré".to_string())
        )
    );
    let (statut, essais, motif) = etat(&banc, inconnu).await;
    assert_eq!((statut.as_str(), essais), ("pending", 1));
    assert!(motif.expect("motif").contains("essai.type_inconnu"));

    // Un événement dont chaque tentative a tué le worker finit par être
    // abandonné au lieu de tourner sans fin.
    sqlx::query("UPDATE outbox_events SET attempts = 8, available_at = now() WHERE id = $1")
        .bind(inconnu)
        .execute(&banc.admin)
        .await
        .expect("tentatives épuisées");
    while etat(&banc, inconnu).await.0 != "dead" {
        assert!(debut.elapsed() < Duration::from_secs(90), "abandon attendu");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    arreter.send_replace(true);
    tokio::time::timeout(Duration::from_secs(5), boucle)
        .await
        .expect("arrêt rapide")
        .expect("boucle terminée sans panique");
}
