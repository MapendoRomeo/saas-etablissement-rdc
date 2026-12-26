//! Tâches horaires : une facture en retard et un contrat à terme sont signalés
//! une seule fois, même avec deux workers (US-16-02), et le téléphone d'une session
//! échue est retiré (US-16-03). PostgreSQL requis.

use std::time::{Duration, Instant};

use axum::Router;
use socle::banc::{Banc, Compte, Ecole};
use tokio::sync::watch;
use uuid::Uuid;
use worker::boucle::entretenir;

/// Facture émise dont l'échéance est passée depuis cinq jours.
async fn facture_en_retard(banc: &Banc, ecole: &Ecole) {
    let facture = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO invoices
             (id, tenant_id, academic_year_id, student_id, enrollment_id, currency,
              subtotal_minor, total_minor, created_by)
         VALUES ($1, $2, $3, $4, $5, 'USD', 5000, 5000, $6)",
    )
    .bind(facture)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.eleves_a[0].id)
    .bind(ecole.eleves_a[0].inscription)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("facture");
    sqlx::query(
        "INSERT INTO invoice_installments
             (id, tenant_id, invoice_id, sequence, label, due_date, amount_minor)
         VALUES (gen_random_uuid(), $1, $2, 1, 'Tranche 1', current_date - 5, 5000)",
    )
    .bind(banc.tenant)
    .bind(facture)
    .execute(&banc.admin)
    .await
    .expect("échéance");
    sqlx::query(
        "UPDATE invoices SET status = 'issued', number = 'FAC-ESSAI-1', issued_by = $2,
                issue_date = current_date - 30, due_date = current_date - 5
         WHERE id = $1",
    )
    .bind(facture)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("émission");
}

/// Contrat de l'enseignant qui se termine dans dix jours.
async fn contrat_a_terme(banc: &Banc, ecole: &Ecole) {
    let type_contrat = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO contract_types (id, tenant_id, code, name) VALUES ($1, $2, 'CDD', 'CDD')",
    )
    .bind(type_contrat)
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("type de contrat");
    sqlx::query(
        "INSERT INTO contracts
             (id, tenant_id, employee_id, contract_type_id, start_date, end_date,
              base_salary_minor, currency, status, created_by)
         SELECT gen_random_uuid(), $1, t.employee_id, $2, current_date - 300, current_date + 10,
                40000, 'USD', 'active', $4
         FROM teachers t WHERE t.tenant_id = $1 AND t.id = $3",
    )
    .bind(banc.tenant)
    .bind(type_contrat)
    .bind(ecole.enseignant_id)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("contrat");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn deux_workers_ne_signalent_une_echeance_qu_une_fois() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    facture_en_retard(&banc, &ecole).await;
    contrat_a_terme(&banc, &ecole).await;

    let (arreter, arret) = watch::channel(false);
    let base = &banc.etat.tenant_db;
    let workers = [(); 2].map(|()| tokio::spawn(entretenir(base.clone(), None, arret.clone())));
    let recus = async || {
        (
            banc.notifications(&ecole.parent, "invoice.overdue")
                .await
                .len(),
            banc.notifications(&banc.directeur, "contract.expiring")
                .await
                .len(),
        )
    };
    let debut = Instant::now();
    while recus().await != (1, 1) {
        assert!(
            debut.elapsed() < Duration::from_secs(60),
            "échéances non signalées : {:?}",
            recus().await
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // L'arrêt attend la fin du passage en cours des deux workers.
    arreter.send_replace(true);
    for worker in workers {
        tokio::time::timeout(Duration::from_secs(60), worker)
            .await
            .expect("arrêt")
            .expect("tâche terminée sans panique");
    }
    assert_eq!(recus().await, (1, 1));

    // Un worker relancé ne répète rien.
    let (arreter, arret) = watch::channel(false);
    let relance = tokio::spawn(entretenir(base.clone(), None, arret));
    tokio::time::sleep(Duration::from_millis(500)).await;
    arreter.send_replace(true);
    tokio::time::timeout(Duration::from_secs(60), relance)
        .await
        .expect("arrêt")
        .expect("tâche terminée sans panique");
    assert_eq!(recus().await, (1, 1));
}

/// Une session échue ne change pas d'état : sans ce passage, le jeton de son téléphone
/// resterait en base pour toujours.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn le_jeton_d_une_session_echue_est_efface_et_lui_seul() {
    let banc = Banc::nouveau(Router::new()).await;
    let (echue, ouverte) = (banc.compte("PARENT").await, banc.compte("PARENT").await);
    for compte in [&echue, &ouverte] {
        sqlx::query(
            "INSERT INTO device_tokens
                 (id, tenant_id, user_id, session_id, platform, token, token_hash)
             SELECT gen_random_uuid(), s.tenant_id, s.user_id, s.id, 'android', s.id::text,
                    encode(sha256(convert_to(s.id::text, 'UTF8')), 'hex')
             FROM sessions s WHERE s.user_id = $1",
        )
        .bind(compte.user_id)
        .execute(&banc.admin)
        .await
        .expect("téléphone");
    }
    sqlx::query(
        "UPDATE sessions SET created_at = now() - interval '31 days',
                refresh_expires_at = now() - interval '1 day',
                expires_at = now() - interval '1 day' WHERE user_id = $1",
    )
    .bind(echue.user_id)
    .execute(&banc.admin)
    .await
    .expect("échéance de la session");

    let etat = async |compte: &Compte| -> (Option<String>, bool) {
        sqlx::query_as(
            "SELECT disabled_reason, token IS NOT NULL FROM device_tokens WHERE user_id = $1",
        )
        .bind(compte.user_id)
        .fetch_one(&banc.admin)
        .await
        .expect("téléphone")
    };
    let (arreter, arret) = watch::channel(false);
    let worker = tokio::spawn(entretenir(banc.etat.tenant_db.clone(), None, arret));
    let debut = Instant::now();
    while etat(&echue).await.1 {
        assert!(debut.elapsed() < Duration::from_secs(60), "jeton gardé");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(etat(&echue).await.0.as_deref(), Some("session_closed"));
    assert_eq!(etat(&ouverte).await, (None, true));
    arreter.send_replace(true);
    tokio::time::timeout(Duration::from_secs(60), worker)
        .await
        .expect("arrêt")
        .expect("tâche terminée sans panique");
}
