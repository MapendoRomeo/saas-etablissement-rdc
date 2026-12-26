//! Le lien d'un message reçu sur un téléphone n'accorde aucun droit : la page qu'il
//! ouvre revérifie ceux de la personne (US-16-03, US-21-07, US-22-07).

mod commun;

use axum::http::StatusCode;
use sqlx::types::Uuid;

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_lien_d_un_message_n_ouvre_la_page_qu_avec_le_droit_de_la_voir() {
    let banc = commun::banc().await;
    let ecole = banc.ecole().await;
    let enfant = ecole.eleves_a[0].id;
    let (id, lien) = (
        Uuid::now_v7(),
        format!("/famille/{enfant}?onglet=bulletins"),
    );
    sqlx::query(
        "INSERT INTO notifications
             (id, tenant_id, recipient_user_id, notification_type, title, body, link)
         VALUES ($1, $2, $3, 'reportcard.published', 'Bulletin publié',
                 'Un bulletin est disponible.', $4)",
    )
    .bind(id)
    .bind(banc.tenant)
    .bind(ecole.parent.user_id)
    .bind(&lien)
    .execute(&banc.admin)
    .await
    .expect("notification");
    let message = format!("/api/v1/notifications/{id}");
    let page = format!("/api/v1/family/children/{enfant}/report-cards");

    let (statut, corps) = banc.appeler("GET", &message, &ecole.parent, None).await;
    assert_eq!((statut, &corps["link"]), (StatusCode::OK, &lien.into()));
    let (statut, _) = banc.appeler("GET", &page, &ecole.parent, None).await;
    assert_eq!(statut, StatusCode::OK);

    // Le parent perd son lien avec l'élève après avoir reçu le message : celui-ci
    // reste dans sa boîte, sans détail, et la page ne s'ouvre plus.
    sqlx::query(
        "UPDATE guardian_students SET status = 'ended' WHERE tenant_id = $1 AND student_id = $2",
    )
    .bind(banc.tenant)
    .bind(enfant)
    .execute(&banc.admin)
    .await
    .expect("fin du lien");
    let (statut, _) = banc.appeler("GET", &message, &ecole.parent, None).await;
    assert_eq!(statut, StatusCode::OK);
    let (statut, _) = banc.appeler("GET", &page, &ecole.parent, None).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);

    // Sans session, ni l'un ni l'autre.
    for chemin in [&message, &page] {
        let (statut, _, _) = banc.appeler_brut("GET", chemin, None, None, &[]).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{chemin}");
    }
}
