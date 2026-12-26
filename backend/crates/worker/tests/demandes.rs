//! Le ménage horaire efface une demande d'inscription d'école à laquelle la plateforme a
//! répondu depuis plus de quatre-vingt-dix jours : elle porte des données personnelles
//! (FR-SAAS-002, NFR-007). PostgreSQL requis.

use std::time::{Duration, Instant};

use axum::Router;
use socle::banc::Banc;
use tokio::sync::watch;
use uuid::Uuid;
use worker::boucle::entretenir;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "PostgreSQL requis"]
async fn le_menage_efface_une_demande_repondue_depuis_longtemps_et_garde_les_autres() {
    let banc = Banc::nouveau(Router::new()).await;
    let deposer = async |statut: &str, jours: i32| -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO school_applications
                 (id, reference, tracking_hash, school_name, levels, province, city, address,
                  student_estimate, contact_name, contact_role, contact_email, contact_phone,
                  status, decision_reason, decided_by, decided_at)
             SELECT id,
                    upper(translate(
                        substr(id::text, 1, 4) || '-' || substr(id::text, 5, 4), '01', 'xy')),
                    encode(sha256(convert_to(id::text, 'UTF8')), 'hex'), 'École du Lac',
                    ARRAY['primaire'], 'Sud-Kivu', 'Bukavu', '12, avenue des Palmiers', 420,
                    'Aline Mapendo', 'Directrice', id || '@ecole.example', '0812345678', $1,
                    'Hors du pays', $2, now() - make_interval(days => $3)
             FROM gen_random_uuid() id
             RETURNING id",
        )
        .bind(statut)
        .bind(banc.directeur.user_id)
        .bind(jours)
        .fetch_one(&banc.admin)
        .await
        .expect("demande")
    };
    let echue = deposer("refused", 91).await;
    let recente = deposer("refused", 89).await;
    let sans_reponse = deposer("on_hold", 91).await;
    let en_attente = deposer("on_hold", 89).await;
    let gardee = async |id: Uuid| -> bool {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM school_applications WHERE id = $1)")
            .bind(id)
            .fetch_one(&banc.admin)
            .await
            .expect("lecture")
    };

    let (arreter, arret) = watch::channel(false);
    let worker = tokio::spawn(entretenir(banc.etat.tenant_db.clone(), None, arret));
    let debut = Instant::now();
    while gardee(echue).await || gardee(sans_reponse).await {
        assert!(debut.elapsed() < Duration::from_secs(120), "demande gardée");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    arreter.send_replace(true);
    tokio::time::timeout(Duration::from_secs(120), worker)
        .await
        .expect("arrêt")
        .expect("tâche terminée sans panique");
    assert!(gardee(recente).await && gardee(en_attente).await);
}
