//! Reçus : instantané immuable, PDF reproductible, accès des familles
//! (US-13-05, US-21-08).

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use crate::commun::{PAIEMENTS, RECUS, Scene, id, refuse};

fn recu_de(paiement: &serde_json::Value) -> String {
    let recu = paiement["receipt"]["id"].as_str().expect("reçu");
    format!("{RECUS}/{recu}")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_pdf_se_reimprime_a_l_identique_depuis_l_instantane() {
    let scene = Scene::ouverte().await;
    let taux = scene.taux("2847.55").await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let mut corps = scene.especes(100_000, "CDF", &[(facture, 3_500)]);
    corps["exchange_rate_id"] = json!(taux);
    let paiement = scene.encaisser(corps).await;
    let chemin = recu_de(&paiement);

    let (statut, recu) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::OK, "{recu}");
    let instantane = &recu["snapshot"];
    assert_eq!(instantane["amount_minor"], 100_000);
    assert_eq!(instantane["currency"], "CDF");
    assert_eq!(instantane["exchange_rate"]["rate"], "2847.55");
    assert_eq!(instantane["allocations"][0]["amount_invoice_minor"], 3_500);
    assert_eq!(instantane["allocations"][0]["balance_after_minor"], 6_500);
    assert_eq!(
        instantane["credit_minor"],
        paiement["credit"]["amount_minor"]
    );
    assert_eq!(instantane["student"]["display_name"], "Kabila Aline");
    assert_eq!(instantane["class_name"], "1re Électronique A");
    assert_eq!(instantane["payer_name"], "Irène Kabila");
    assert_eq!(instantane["method"]["name"], "Espèces");

    let imprimer = || {
        let chemin = format!("{chemin}/pdf");
        let scene = &scene;
        async move {
            let (statut, entetes, octets) = scene
                .banc
                .appeler_brut("GET", &chemin, Some(&scene.comptable), None, &[])
                .await;
            assert_eq!(statut, StatusCode::OK);
            assert_eq!(entetes["content-type"], "application/pdf");
            octets
        }
    };
    let premier = imprimer().await;
    assert!(premier.starts_with(b"%PDF-"));
    // Le solde de la facture et le nom du mode changent ; le reçu, non.
    scene
        .encaisser(scene.especes(1_000, "USD", &[(facture, 1_000)]))
        .await;
    sqlx::query("UPDATE payment_methods SET name = 'Autre nom' WHERE id = $1")
        .bind(scene.especes)
        .execute(&scene.banc.admin)
        .await
        .expect("mode renommé");
    assert_eq!(premier, imprimer().await, "mêmes octets à la réimpression");
    assert_eq!(scene.banc.audits("receipt.downloaded").await, 2);
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-conversion.pdf"), &premier).expect("écriture");
    }

    let (statut, _) = scene
        .poster(
            &format!("{PAIEMENTS}/{}/reverse", id(&paiement)),
            &scene.comptable,
            json!({ "reason": "Chèque sans provision" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let annule = imprimer().await;
    assert_ne!(
        premier, annule,
        "un reçu annulé porte la mention d'annulation"
    );
    if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
        std::fs::write(format!("{dossier}/recu-annule.pdf"), &annule).expect("écriture");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_recu_ne_se_modifie_pas_et_une_alteration_bloque_l_impression() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 1_000).await;
    let paiement = scene
        .encaisser(scene.especes(1_000, "USD", &[(facture, 1_000)]))
        .await;
    let mut tx = scene
        .banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(scene.banc.tenant), None)
        .await
        .expect("transaction applicative");
    let refus = sqlx::query("UPDATE receipts SET number = 'REC-FAUX'")
        .execute(&mut *tx)
        .await
        .expect_err("l'application n'a pas le droit de modifier un reçu");
    assert!(refus.to_string().contains("permission denied"), "{refus}");
    drop(tx);
    // Altération par un administrateur de la base : l'empreinte la révèle.
    sqlx::query(
        "UPDATE receipts SET snapshot = jsonb_set(snapshot, '{amount_minor}', '900000')
         WHERE tenant_id = $1",
    )
    .bind(scene.banc.tenant)
    .execute(&scene.banc.admin)
    .await
    .expect("altération");
    let (statut, corps) = scene
        .lire(&format!("{}/pdf", recu_de(&paiement)), &scene.comptable)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::INTERNAL_SERVER_ERROR, &json!("INTERNAL_ERROR"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_aussi_parent_ouvre_le_recu_de_son_enfant() {
    let scene = Scene::ouverte().await;
    let mut recus = Vec::new();
    for rang in [2, 3] {
        let facture = scene.facture(rang, "USD", 1_000).await;
        let mut corps = scene.especes(1_000, "USD", &[(facture, 1_000)]);
        corps["student_id"] = json!(scene.ecole.eleves_a[rang].id);
        recus.push(format!("{}/pdf", recu_de(&scene.encaisser(corps).await)));
    }
    // Lien vérifié, sans rôle PARENT : c'est le rattachement d'un compte existant.
    let agent = &scene.ecole.enseignant;
    let tuteur = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO guardians (id, tenant_id, person_id)
         SELECT $1, tenant_id, id FROM persons WHERE tenant_id = $2 AND user_id = $3",
    )
    .bind(tuteur)
    .bind(scene.banc.tenant)
    .bind(agent.user_id)
    .execute(&scene.banc.admin)
    .await
    .expect("tuteur");
    sqlx::query(
        "INSERT INTO guardian_students
             (id, tenant_id, guardian_id, student_id, verified_by, relationship_type, verified_at)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'father', now())",
    )
    .bind(scene.banc.tenant)
    .bind(tuteur)
    .bind(scene.ecole.eleves_a[2].id)
    .bind(scene.banc.directeur.user_id)
    .execute(&scene.banc.admin)
    .await
    .expect("lien vérifié");
    for (recu, attendu) in recus.iter().zip([StatusCode::OK, StatusCode::FORBIDDEN]) {
        let (statut, _, _) = scene
            .banc
            .appeler_brut("GET", recu, Some(agent), None, &[])
            .await;
        assert_eq!(statut, attendu, "{recu}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_n_ouvre_que_les_recus_de_ses_enfants() {
    let scene = Scene::ouverte().await;
    let sienne = scene.facture(0, "USD", 1_000).await;
    let recu_enfant = scene
        .encaisser(scene.especes(1_000, "USD", &[(sienne, 1_000)]))
        .await;
    // `eleves_a[1]` : lien parental non vérifié ; `eleves_a[2]` : aucun lien.
    let mut autres = Vec::new();
    for rang in [1, 2] {
        let facture = scene.facture(rang, "USD", 1_000).await;
        let mut corps = scene.especes(1_000, "USD", &[(facture, 1_000)]);
        corps["student_id"] = json!(scene.ecole.eleves_a[rang].id);
        autres.push(scene.encaisser(corps).await);
    }
    let parent = &scene.ecole.parent;
    for chemin in [
        recu_de(&recu_enfant),
        format!("{}/pdf", recu_de(&recu_enfant)),
    ] {
        let (statut, _, _) = scene
            .banc
            .appeler_brut("GET", &chemin, Some(parent), None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK, "{chemin}");
    }
    assert_eq!(scene.banc.audits("receipt.downloaded").await, 1);
    for paiement in &autres {
        let recu = recu_de(paiement);
        for chemin in [
            recu.clone(),
            format!("{recu}/pdf"),
            format!("{PAIEMENTS}/{}", id(paiement)),
        ] {
            refuse(
                scene.lire(&chemin, parent).await,
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
            );
        }
    }
    let (_, page) = scene.lire(PAIEMENTS, parent).await;
    assert_eq!(page["total"], 1);
    let (_, fiche) = scene
        .lire(&format!("{PAIEMENTS}/{}", id(&recu_enfant)), parent)
        .await;
    assert_eq!(
        fiche["cash_session"],
        json!(null),
        "donnée interne de l'école"
    );
    assert_eq!(
        scene.banc.audits("receipt.downloaded").await,
        1,
        "un refus n'est pas un téléchargement"
    );
}
