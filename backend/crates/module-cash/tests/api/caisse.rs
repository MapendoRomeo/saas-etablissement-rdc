//! Sessions de caisse (US-13-09).

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use crate::commun::{PAIEMENTS, SESSIONS, Scene, refuse};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_cloture_calcule_l_attendu_et_exige_l_explication_d_un_ecart() {
    let scene = Scene::nouvelle().await;
    let session = scene.ouvrir(scene.caisse_usd, 2_000).await;
    let facture = scene.facture(0, "USD", 10_000).await;
    scene
        .encaisser(scene.especes(6_000, "USD", &[(facture, 6_000)]))
        .await;

    let (statut, courantes) = scene
        .lire(&format!("{SESSIONS}/current"), &scene.comptable)
        .await;
    assert_eq!(statut, StatusCode::OK);
    let situation = &courantes["items"][0];
    assert_eq!(situation["cash_payments_minor"], 6_000);
    assert_eq!(situation["expected_balance_minor"], 8_000);
    assert_eq!(situation["by_method"][0]["amount_minor"], 6_000);

    let cloture = format!("{SESSIONS}/{session}/close");
    for notes in [json!(null), json!("ok")] {
        let corps = refuse(
            scene
                .poster(
                    &cloture,
                    &scene.comptable,
                    json!({ "closing_balance_minor": 7_500, "notes": notes }),
                )
                .await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "CASH_DIFFERENCE_UNEXPLAINED",
        );
        assert_eq!(corps["data"]["expected_balance_minor"], 8_000);
        assert_eq!(corps["data"]["difference_minor"], -500);
    }
    let (statut, fermee) = scene
        .poster(
            &cloture,
            &scene.comptable,
            json!({ "closing_balance_minor": 7_500, "notes": "Billet de 5 USD refusé par la banque" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{fermee}");
    assert_eq!(fermee["difference_minor"], -500);
    assert_eq!(
        fermee["closed_by"]["user_id"],
        json!(scene.comptable.user_id)
    );

    refuse(
        scene
            .poster(
                &cloture,
                &scene.comptable,
                json!({ "closing_balance_minor": 7_500 }),
            )
            .await,
        StatusCode::CONFLICT,
        "CASH_SESSION_CLOSED",
    );
    refuse(
        scene
            .poster_cle(
                PAIEMENTS,
                &scene.comptable,
                scene.especes(1_000, "USD", &[(facture, 1_000)]),
            )
            .await,
        StatusCode::CONFLICT,
        "CASH_SESSION_REQUIRED",
    );
    assert_eq!(scene.banc.audits("cash_session.opened").await, 1);
    assert_eq!(scene.banc.audits("cash_session.closed").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_caisse_ne_s_ouvre_qu_une_fois_a_la_fois() {
    let scene = Scene::nouvelle().await;
    let ouvrir = json!({ "cash_register_id": scene.caisse_cdf, "opening_balance_minor": 0 });
    let chemin = format!("{SESSIONS}/open");
    let (a, b) = tokio::join!(
        scene.poster(&chemin, &scene.comptable, ouvrir.clone()),
        scene.poster(&chemin, &scene.collegue, ouvrir.clone()),
    );
    let mut statuts = [a.0, b.0];
    statuts.sort();
    assert_eq!(statuts, [StatusCode::CREATED, StatusCode::CONFLICT]);
    refuse(
        scene.poster(&chemin, &scene.comptable, ouvrir).await,
        StatusCode::CONFLICT,
        "CASH_SESSION_ALREADY_OPEN",
    );
    refuse(
        scene
            .poster(
                &chemin,
                &scene.comptable,
                json!({ "cash_register_id": scene.caisse_usd, "opening_balance_minor": -1 }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    refuse(
        scene
            .poster(
                &chemin,
                &scene.comptable,
                json!({ "cash_register_id": Uuid::now_v7(), "opening_balance_minor": 0 }),
            )
            .await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_direction_consulte_les_clotures_sans_pouvoir_les_faire() {
    let scene = Scene::nouvelle().await;
    let session = scene.ouvrir(scene.caisse_cdf, 50_000).await;
    let (statut, _) = scene
        .poster(
            &format!("{SESSIONS}/{session}/close"),
            &scene.comptable,
            json!({ "closing_balance_minor": 50_000 }),
        )
        .await;
    assert_eq!(
        statut,
        StatusCode::OK,
        "sans écart, aucune explication n'est exigée"
    );
    let direction = scene.banc.compte("DIRECTEUR").await;
    let (statut, historique) = scene
        .lire(&format!("{SESSIONS}?status=closed"), &direction)
        .await;
    assert_eq!((statut, &historique["total"]), (StatusCode::OK, &json!(1)));
    let (statut, fiche) = scene
        .lire(&format!("{SESSIONS}/{session}"), &direction)
        .await;
    assert_eq!(
        (statut, &fiche["difference_minor"]),
        (StatusCode::OK, &json!(0))
    );
    refuse(
        scene
            .poster(
                &format!("{SESSIONS}/open"),
                &direction,
                json!({ "cash_register_id": scene.caisse_cdf, "opening_balance_minor": 0 }),
            )
            .await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
}
