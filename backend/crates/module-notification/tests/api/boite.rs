use axum::http::StatusCode;
use serde_json::Value;
use uuid::Uuid;

use crate::{banc, deposer};

fn titres(corps: &Value) -> Vec<&str> {
    corps["items"]
        .as_array()
        .expect("liste")
        .iter()
        .map(|n| n["title"].as_str().expect("titre"))
        .collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_boite_est_personnelle_paginee_et_triee() {
    let banc = banc().await;
    let (parent, comptable) = (banc.compte("PARENT").await, banc.compte("COMPTABLE").await);
    for titre in ["Première", "Deuxième", "Troisième"] {
        assert_eq!(
            deposer(&banc, &[parent.user_id], "reportcard.published", titre).await,
            1
        );
    }
    deposer(
        &banc,
        &[comptable.user_id],
        "expense.submitted",
        "Pour la comptable",
    )
    .await;

    let (statut, corps) = banc
        .appeler(
            "GET",
            "/api/v1/notifications?page=1&page_size=2",
            &parent,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(titres(&corps), ["Troisième", "Deuxième"]);
    assert_eq!((&corps["total"], &corps["unread"]), (&3.into(), &3.into()));
    let premiere = &corps["items"][0];
    assert_eq!(premiere["notification_type"], "reportcard.published");
    assert_eq!(premiere["type_label"], "Bulletin publié");
    assert_eq!(premiere["link"], "/famille");
    assert!(premiere["read_at"].is_null() && premiere["created_at"].is_string());

    let (_, suite) = banc
        .appeler(
            "GET",
            "/api/v1/notifications?page=2&page_size=2",
            &parent,
            None,
        )
        .await;
    assert_eq!(titres(&suite), ["Première"]);
    let (_, filtre) = banc
        .appeler(
            "GET",
            "/api/v1/notifications?type=payment.recorded",
            &parent,
            None,
        )
        .await;
    assert_eq!(filtre["total"], 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_lecture_met_a_jour_le_compteur_et_reste_consultable() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    for titre in ["A", "B", "C"] {
        deposer(&banc, &[parent.user_id], "payment.recorded", titre).await;
    }
    let (_, liste) = banc
        .appeler("GET", "/api/v1/notifications", &parent, None)
        .await;
    let chemin = format!(
        "/api/v1/notifications/{}/read",
        liste["items"][0]["id"].as_str().expect("identifiant")
    );
    let (statut, lue) = banc.appeler("POST", &chemin, &parent, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(lue["read_at"].is_string());
    let (_, relue) = banc.appeler("POST", &chemin, &parent, None).await;
    assert_eq!(
        relue["read_at"], lue["read_at"],
        "la date de lecture ne change pas"
    );

    let (_, compte) = banc
        .appeler("GET", "/api/v1/notifications/count", &parent, None)
        .await;
    assert_eq!(compte["unread"], 2);
    let (_, non_lues) = banc
        .appeler("GET", "/api/v1/notifications?unread=true", &parent, None)
        .await;
    assert_eq!(titres(&non_lues), ["B", "A"]);

    let (statut, toutes) = banc
        .appeler("POST", "/api/v1/notifications/read-all", &parent, None)
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(
        (&toutes["updated"], &toutes["unread"]),
        (&2.into(), &0.into())
    );
    let (_, apres) = banc
        .appeler("GET", "/api/v1/notifications", &parent, None)
        .await;
    assert_eq!(
        apres["total"], 3,
        "une notification lue reste dans la boîte"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_notification_d_un_autre_est_introuvable_et_intacte() {
    let banc = banc().await;
    let (parent, autre_parent) = (banc.compte("PARENT").await, banc.compte("PARENT").await);
    let (_, etranger) = banc.autre_etablissement().await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Privée").await;
    let id: Uuid = sqlx::query_scalar(
        "SELECT id FROM notifications WHERE tenant_id = $1 AND recipient_user_id = $2",
    )
    .bind(banc.tenant)
    .bind(parent.user_id)
    .fetch_one(&banc.admin)
    .await
    .expect("notification");

    // Le propriétaire de l'établissement n'a pas davantage accès à la boîte
    // d'un parent.
    for intrus in [&autre_parent, &banc.directeur, &etranger] {
        let (statut, corps) = banc
            .appeler(
                "POST",
                &format!("/api/v1/notifications/{id}/read"),
                intrus,
                None,
            )
            .await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::NOT_FOUND, &"NOT_FOUND".into())
        );
        let (_, liste) = banc
            .appeler("GET", "/api/v1/notifications", intrus, None)
            .await;
        assert_eq!(liste["total"], 0);
        banc.appeler("POST", "/api/v1/notifications/read-all", intrus, None)
            .await;
    }
    let (_, compte) = banc
        .appeler("GET", "/api/v1/notifications/count", &parent, None)
        .await;
    assert_eq!(
        compte["unread"], 1,
        "la lecture globale d'un autre ne touche pas la mienne"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_boite_exige_une_session() {
    let banc = banc().await;
    for (methode, chemin) in [
        ("GET", "/api/v1/notifications"),
        ("GET", "/api/v1/notifications/count"),
        ("POST", "/api/v1/notifications/read-all"),
        ("GET", "/api/v1/notifications/preferences"),
    ] {
        let (statut, _, _) = banc.appeler_brut(methode, chemin, None, None, &[]).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{methode} {chemin}");
    }
}
