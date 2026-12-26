//! Modes de paiement, caisses et catégories (US-13-01).

use axum::http::StatusCode;
use serde_json::json;

use crate::commun::{
    CAISSES, CATEGORIES, DEPENSES, GUICHET, MODES, PAIEMENTS, SESSIONS, Scene, id, refuse,
};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_mode_de_paiement_se_cree_se_modifie_et_se_desactive() {
    let scene = Scene::nouvelle().await;
    let mode = scene
        .creer(
            MODES,
            json!({ "name": "Virement  bancaire", "kind": "transfer" }),
        )
        .await;
    assert_eq!(mode["code"], "VIREMENT_BANCAIRE");
    assert_eq!(mode["name"], "Virement bancaire");
    assert_eq!(
        (&mode["active"], &mode["used"]),
        (&json!(true), &json!(false))
    );

    let chemin = format!("{MODES}/{}", id(&mode));
    let saisie = json!({
        "name": "Virement", "kind": "transfer", "requires_reference": true,
        "active": false, "version": 1,
    });
    let (statut, modifie) = scene
        .banc
        .appeler("PUT", &chemin, &scene.comptable, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{modifie}");
    assert_eq!(
        (&modifie["active"], &modifie["version"]),
        (&json!(false), &json!(2))
    );
    refuse(
        scene
            .banc
            .appeler("PUT", &chemin, &scene.comptable, Some(saisie))
            .await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );
    let (_, actifs) = scene
        .lire(&format!("{MODES}?active=true"), &scene.comptable)
        .await;
    assert_eq!(actifs["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(scene.banc.audits("payment_method.saved").await, 4);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_mode_desactive_n_encaisse_plus_tant_qu_il_n_est_pas_reactive() {
    let scene = Scene::ouverte().await;
    let regler = async |active: bool, version: i64| {
        let saisie = json!({
            "name": "Espèces", "kind": "cash", "active": active, "version": version,
        });
        let chemin = format!("{MODES}/{}", scene.especes);
        let (statut, mode) = scene
            .banc
            .appeler("PUT", &chemin, &scene.comptable, Some(saisie))
            .await;
        assert_eq!(statut, StatusCode::OK, "{mode}");
        let (_, guichet) = scene.lire(GUICHET, &scene.comptable).await;
        let modes = guichet["methods"].as_array().expect("modes du guichet");
        assert_eq!(
            modes.iter().any(|mode| id(mode) == scene.especes),
            active,
            "le guichet ne propose que les modes actifs : {guichet}"
        );
    };

    regler(false, 1).await;
    refuse(
        scene
            .poster_cle(
                PAIEMENTS,
                &scene.comptable,
                scene.especes(1_000, "USD", &[]),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "PAYMENT_METHOD_INACTIVE",
    );
    assert_eq!(
        scene
            .compter("SELECT count(*) FROM payments WHERE tenant_id = $1")
            .await,
        0
    );

    regler(true, 2).await;
    scene.encaisser(scene.especes(1_000, "USD", &[])).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_encaisse_sans_changer_la_configuration() {
    let scene = Scene::nouvelle().await;
    let limite = scene.comptable_limite().await;
    for chemin in [MODES, CAISSES] {
        let (statut, liste) = scene.lire(chemin, &limite).await;
        assert_eq!(statut, StatusCode::OK, "{chemin} : {liste}");
    }
    let (mode, caisse) = (
        json!({ "name": "Carte", "kind": "card", "version": 1 }),
        json!({ "name": "Guichet pris", "currency": "USD", "version": 1 }),
    );
    for (methode, chemin, corps) in [
        ("POST", MODES.to_string(), mode.clone()),
        ("PUT", format!("{MODES}/{}", scene.mobile), mode),
        ("POST", CAISSES.to_string(), caisse.clone()),
        ("PUT", format!("{CAISSES}/{}", scene.caisse_usd), caisse),
    ] {
        let reponse = scene
            .banc
            .appeler(methode, &chemin, &limite, Some(corps))
            .await;
        refuse(reponse, StatusCode::FORBIDDEN, "FORBIDDEN");
    }
    // Ouvrir sa session et encaisser pour un élève de sa classe reste possible.
    let ouverture = json!({ "cash_register_id": scene.caisse_usd, "opening_balance_minor": 0 });
    let (statut, session) = scene
        .poster(&format!("{SESSIONS}/open"), &limite, ouverture)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{session}");
    let (statut, paiement) = scene
        .poster_cle(PAIEMENTS, &limite, scene.especes(1_000, "USD", &[]))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{paiement}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_saisies_de_configuration_invalides_sont_expliquees() {
    let scene = Scene::nouvelle().await;
    let corps = refuse(
        scene
            .poster(
                MODES,
                &scene.comptable,
                json!({ "name": " ", "kind": "bitcoin" }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    let details = corps["details"].to_string();
    assert!(
        details.contains("name : ") && details.contains("kind : "),
        "{details}"
    );
    refuse(
        scene
            .poster(
                MODES,
                &scene.comptable,
                json!({ "name": "Espèces", "kind": "cash" }),
            )
            .await,
        StatusCode::CONFLICT,
        "CODE_ALREADY_USED",
    );
    refuse(
        scene
            .poster(
                CAISSES,
                &scene.comptable,
                json!({ "name": "Euros", "currency": "EUR" }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_mode_ou_une_caisse_utilises_gardent_leur_nature() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 5_000).await;
    let paiement = scene
        .encaisser(scene.especes(5_000, "USD", &[(facture, 5_000)]))
        .await;
    let (statut, _) = scene
        .banc
        .appeler(
            "PUT",
            &format!("{MODES}/{}", scene.especes),
            &scene.comptable,
            Some(json!({ "name": "Cash", "kind": "transfer", "version": 1 })),
        )
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    refuse(
        scene
            .banc
            .appeler(
                "PUT",
                &format!("{CAISSES}/{}", scene.caisse_usd),
                &scene.comptable,
                Some(json!({ "name": "Guichet", "currency": "CDF", "version": 1 })),
            )
            .await,
        StatusCode::CONFLICT,
        "CASH_REGISTER_IN_USE",
    );
    refuse(
        scene
            .banc
            .appeler(
                "PUT",
                &format!("{CAISSES}/{}", scene.caisse_usd),
                &scene.comptable,
                Some(
                    json!({ "name": "Guichet", "currency": "USD", "active": false, "version": 1 }),
                ),
            )
            .await,
        StatusCode::CONFLICT,
        "CASH_SESSION_OPEN",
    );
    // Renommer reste possible et ne réécrit pas le reçu déjà émis.
    let (statut, _) = scene
        .banc
        .appeler(
            "PUT",
            &format!("{MODES}/{}", scene.especes),
            &scene.comptable,
            Some(json!({ "name": "Argent liquide", "kind": "cash", "version": 1 })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let recu = paiement["receipt"]["id"]
        .as_str()
        .expect("reçu")
        .to_string();
    let (_, recu) = scene
        .lire(
            &format!("/api/v1/finance/receipts/{recu}"),
            &scene.comptable,
        )
        .await;
    assert_eq!(recu["snapshot"]["method"]["name"], "Espèces");
    assert_eq!(scene.banc.audits("cash_register.saved").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_caisse_desactivee_ne_s_ouvre_plus() {
    let scene = Scene::nouvelle().await;
    let traces = scene.banc.audits("cash_register.saved").await;
    let (statut, caisse) = scene
        .banc
        .appeler(
            "PUT",
            &format!("{CAISSES}/{}", scene.caisse_usd),
            &scene.comptable,
            Some(json!({ "name": "Guichet", "currency": "USD", "active": false, "version": 1 })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{caisse}");
    assert_eq!(caisse["active"], false);
    assert_eq!(scene.banc.audits("cash_register.saved").await, traces + 1);
    refuse(
        scene
            .banc
            .appeler(
                "POST",
                "/api/v1/finance/cash-sessions/open",
                &scene.comptable,
                Some(json!({ "cash_register_id": scene.caisse_usd, "opening_balance_minor": 0 })),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "CASH_REGISTER_INACTIVE",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_categorie_desactivee_ne_recoit_plus_de_depense() {
    let scene = Scene::nouvelle().await;
    let categorie = scene
        .creer(CATEGORIES, json!({ "name": "Fournitures de bureau" }))
        .await;
    let chemin = format!("{CATEGORIES}/{}", id(&categorie));
    let (statut, _) = scene
        .banc
        .appeler(
            "PUT",
            &chemin,
            &scene.comptable,
            Some(json!({ "name": "Fournitures", "active": false, "version": 1 })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let corps = refuse(
        scene
            .poster(
                DEPENSES,
                &scene.comptable,
                json!({
                    "category_id": id(&categorie), "description": "Craies", "amount_minor": 1_500,
                    "currency": "USD", "expense_date": "2026-12-01",
                }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    assert!(
        corps["details"][0]
            .as_str()
            .unwrap_or_default()
            .starts_with("category_id")
    );
    assert_eq!(scene.banc.audits("expense_category.saved").await, 2);
}
