//! Battement du worker, exposé par l'API pour l'alerte `WorkerArrete` (US-25-05).
//! Seul de son exécutable : il coupe la file à toute la base.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use module_document::Services;
use module_notification::envoi::Envois;
use socle::banc::Banc;
use tokio::sync::watch;
use worker::boucle::{Taches, traiter_evenements};

async fn dernier_battement(banc: &Banc) -> Option<f64> {
    sqlx::query_scalar("SELECT worker_dernier_battement()")
        .fetch_one(banc.etat.pool())
        .await
        .expect("battement")
}

async fn executer(banc: &Banc, sql: &'static str) {
    sqlx::query(sql).execute(&banc.admin).await.expect(sql);
}

async fn vieillir(banc: &Banc) {
    let sql = "UPDATE worker_heartbeat SET beat_at = now() - interval '1 hour'";
    executer(banc, sql).await;
}

/// Lance la boucle, attend que `fini` soit vrai, puis l'arrête.
async fn tourner(banc: &Banc, mut fini: impl AsyncFnMut() -> bool) {
    let db = banc.etat.tenant_db.clone();
    let taches = Arc::new(Taches {
        db: db.clone(),
        envois: Envois::depuis_env(db).expect("envois"),
        documents: Services::default(),
        etat: banc.etat.clone(),
    });
    let (arreter, arret) = watch::channel(false);
    let boucle = tokio::spawn(traiter_evenements(taches, Duration::from_millis(20), arret));
    let debut = Instant::now();
    while !fini().await {
        assert!(debut.elapsed() < Duration::from_secs(60), "toujours rien");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    arreter.send_replace(true);
    boucle.await.expect("boucle terminée sans panique");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn le_worker_bat_quand_il_lit_la_file_et_se_tait_quand_il_ne_peut_plus() {
    let banc = Banc::nouveau(Router::new()).await;
    executer(&banc, "DELETE FROM worker_heartbeat").await;
    assert_eq!(dernier_battement(&banc).await, None);
    // Un seul battement ferait sonner l'alerte trois minutes plus tard : le suivant
    // vient de lui-même.
    let mut vieilli = false;
    tourner(&banc, async || {
        let recent = dernier_battement(&banc).await.is_some_and(|age| age < 5.0);
        if recent && !vieilli {
            vieillir(&banc).await;
            vieilli = true;
            return false;
        }
        recent
    })
    .await;

    // Le processus tourne, mais la file lui échappe : il ne doit pas paraître sain.
    vieillir(&banc).await;
    executer(
        &banc,
        "REVOKE EXECUTE ON FUNCTION outbox_reclamer(integer) FROM app_rw",
    )
    .await;
    let debut = Instant::now();
    tourner(&banc, async || debut.elapsed() > Duration::from_millis(500)).await;
    let sans_file = dernier_battement(&banc).await;
    executer(
        &banc,
        "GRANT EXECUTE ON FUNCTION outbox_reclamer(integer) TO app_rw",
    )
    .await;
    assert!(sans_file.is_some_and(|age| age > 3600.0), "{sans_file:?}");
}
