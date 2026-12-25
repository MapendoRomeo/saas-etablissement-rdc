//! Permissions, isolation entre établissements et périmètre (contrats § 6,
//! points 3 à 5).

use axum::http::StatusCode;
use serde_json::json;

use crate::commun::{
    CAISSES, CATEGORIES, DEPENSES, GUICHET, MODES, PAIEMENTS, RECUS, REMBOURSEMENTS, SESSIONS,
    Scene, id, refuse,
};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_permission_financiere_tout_est_interdit() {
    let scene = Scene::nouvelle().await;
    let sans_role = scene.banc.compte_sans_role().await;
    let interdit = StatusCode::FORBIDDEN;
    for compte in [&scene.ecole.enseignant, &scene.ecole.eleve, &sans_role] {
        for chemin in [
            MODES,
            CAISSES,
            SESSIONS,
            PAIEMENTS,
            GUICHET,
            REMBOURSEMENTS,
            DEPENSES,
            CATEGORIES,
        ] {
            refuse(scene.lire(chemin, compte).await, interdit, "FORBIDDEN");
        }
    }
    // Un parent lit les paiements de ses enfants, jamais la trésorerie.
    let parent = &scene.ecole.parent;
    let caissiers = format!("{CAISSES}/cashiers");
    for chemin in [
        MODES, CAISSES, &caissiers, SESSIONS, GUICHET, DEPENSES, CATEGORIES,
    ] {
        refuse(scene.lire(chemin, parent).await, interdit, "FORBIDDEN");
    }
    let direction = scene.banc.compte("DIRECTEUR").await;
    for compte in [parent, &direction] {
        refuse(
            scene
                .poster_cle(PAIEMENTS, compte, scene.especes(1_000, "USD", &[]))
                .await,
            interdit,
            "FORBIDDEN",
        );
        refuse(
            scene
                .poster(
                    MODES,
                    compte,
                    json!({ "name": "Virement", "kind": "transfer" }),
                )
                .await,
            interdit,
            "FORBIDDEN",
        );
    }
    let (statut, _, _) = scene
        .banc
        .appeler_brut("GET", PAIEMENTS, None, None, &[])
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_ni_n_utilise_rien() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 5_000).await;
    let paiement = scene
        .encaisser(scene.especes(5_000, "USD", &[(facture, 5_000)]))
        .await;
    let (_, remboursement) = scene
        .poster_cle(
            REMBOURSEMENTS,
            &scene.comptable,
            json!({ "payment_id": id(&paiement), "amount_minor": 1_000, "reason": "Trop-perçu constaté" }),
        )
        .await;
    let categorie = scene
        .creer(CATEGORIES, json!({ "name": "Transport" }))
        .await;
    let depense = scene
        .creer(
            DEPENSES,
            json!({
                "category_id": id(&categorie), "description": "Carburant", "amount_minor": 900,
                "currency": "USD", "expense_date": "2026-12-01", "submit": true,
            }),
        )
        .await;
    let (_, courantes) = scene
        .lire(&format!("{SESSIONS}/current"), &scene.comptable)
        .await;
    let session = id(&courantes["items"][0]);
    let (_, intrus) = scene.banc.autre_etablissement().await;
    let absent = StatusCode::NOT_FOUND;
    let recu = paiement["receipt"]["id"].as_str().expect("reçu");
    for chemin in [
        format!("{PAIEMENTS}/{}", id(&paiement)),
        format!("{RECUS}/{recu}"),
        format!("{RECUS}/{recu}/pdf"),
        format!("{REMBOURSEMENTS}/{}", id(&remboursement)),
        format!("{DEPENSES}/{}", id(&depense)),
        format!("{SESSIONS}/{session}"),
        format!("{GUICHET}?student_id={}", scene.ecole.eleves_a[0].id),
    ] {
        refuse(scene.lire(&chemin, &intrus).await, absent, "NOT_FOUND");
    }
    let motif = json!({ "reason": "Tentative étrangère", "note": "Tentative étrangère" });
    for chemin in [
        format!("{PAIEMENTS}/{}/reverse", id(&paiement)),
        format!("{REMBOURSEMENTS}/{}/approve", id(&remboursement)),
        format!("{REMBOURSEMENTS}/{}/reject", id(&remboursement)),
        format!("{DEPENSES}/{}/approve", id(&depense)),
        format!("{DEPENSES}/{}/reject", id(&depense)),
    ] {
        refuse(
            scene.poster(&chemin, &intrus, motif.clone()).await,
            absent,
            "NOT_FOUND",
        );
    }
    refuse(
        scene
            .poster(
                &format!("{SESSIONS}/{session}/close"),
                &intrus,
                json!({ "closing_balance_minor": 0 }),
            )
            .await,
        absent,
        "NOT_FOUND",
    );
    refuse(
        scene
            .poster_cle(
                PAIEMENTS,
                &intrus,
                scene.especes(1_000, "USD", &[(facture, 1_000)]),
            )
            .await,
        absent,
        "NOT_FOUND",
    );
    refuse(
        scene
            .banc
            .appeler(
                "PUT",
                &format!("{MODES}/{}", scene.especes),
                &intrus,
                Some(json!({ "name": "Pris", "kind": "cash", "version": 1 })),
            )
            .await,
        absent,
        "NOT_FOUND",
    );
    for chemin in [PAIEMENTS, REMBOURSEMENTS, DEPENSES, SESSIONS] {
        let (statut, page) = scene.lire(chemin, &intrus).await;
        assert_eq!(
            (statut, &page["total"]),
            (StatusCode::OK, &json!(0)),
            "{chemin}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_listes_d_un_parent_se_limitent_a_ses_enfants() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(2, "USD", 5_000).await;
    let mut corps = scene.especes(6_000, "USD", &[(facture, 5_000)]);
    corps["student_id"] = json!(scene.ecole.eleves_a[2].id);
    let paiement = scene.encaisser(corps).await;
    scene
        .poster_cle(
            REMBOURSEMENTS,
            &scene.comptable,
            json!({ "payment_id": id(&paiement), "amount_minor": 1_000, "reason": "Trop-perçu constaté" }),
        )
        .await;
    let parent = &scene.ecole.parent;
    for chemin in [PAIEMENTS, REMBOURSEMENTS] {
        let (statut, page) = scene.lire(chemin, parent).await;
        assert_eq!(
            (statut, &page["total"]),
            (StatusCode::OK, &json!(0)),
            "{chemin}"
        );
    }
    let (_, page) = scene.lire(PAIEMENTS, parent).await;
    assert_eq!(
        page["totals"],
        json!([]),
        "les totaux suivent le même périmètre"
    );
    let (_, credits) = scene.lire(&format!("{PAIEMENTS}/credits"), parent).await;
    assert_eq!(credits["items"], json!([]));
}
