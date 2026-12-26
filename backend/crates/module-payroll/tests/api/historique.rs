//! Historique de paie d'un employé (FR-PAY-007, UC-HR-004), et toutes les fiches d'un
//! cycle dans un seul fichier.

use axum::http::StatusCode;
use chrono::Months;
use serde_json::{Value, json};
use socle::banc::textes_du_pdf;
use uuid::Uuid;

use crate::outils::{CYCLES, Paie, garder_apercu, uuid};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_au_premier_du_mois_se_lit_dans_l_historique_avec_la_paie() {
    let paie = Paie::nouvelle().await;
    let employe = paie.employe("Kabila", "Aline", None).await;
    let embauche = paie.debut - Months::new(2);
    let contrat = paie
        .contrat_date(employe, (embauche, None), 40_000, "USD", "active")
        .await;
    paie.salarie("Mbuyi", 60_000).await;
    // Révision au premier jour du mois payé : la fiche de paie n'en dit rien.
    sqlx::query(
        "INSERT INTO salary_revisions
             (id, tenant_id, contract_id, effective_date, base_salary_minor, currency, reason,
              approved_by)
         VALUES (gen_random_uuid(), $1, $2, $3, 45000, 'USD', 'Ancienneté', $4)",
    )
    .bind(paie.banc.tenant)
    .bind(contrat)
    .bind(paie.debut)
    .bind(paie.banc.directeur.user_id)
    .execute(&paie.banc.admin)
    .await
    .expect("révision");
    let cycle = paie.cycle_verse().await;

    let chemin = format!("/api/v1/payroll/employees/{employe}/history");
    let corps = paie.voir(&chemin).await;
    assert_eq!(
        corps["total"], 2,
        "le mois payé et celui de l'embauche : {corps}"
    );
    let recent = &corps["items"][0];
    assert_eq!(
        recent["month"],
        json!(paie.debut.format("%Y-%m").to_string())
    );
    let change = &recent["changes"][0];
    assert_eq!(
        (
            &change["kind"],
            &change["date"],
            &change["from_minor"],
            &change["to_minor"],
            &change["reason"],
        ),
        (
            &json!("salary_changed"),
            &json!(paie.debut),
            &json!(40_000),
            &json!(45_000),
            &json!("Ancienneté")
        )
    );
    let paye = &recent["pays"][0];
    assert_eq!(
        (&paye["run_id"], &paye["net_minor"], &paye["payment_status"]),
        (&json!(cycle), &json!(45_000), &json!("paid"))
    );
    assert_eq!(paye["contract_type"], "Durée indéterminée");
    let ancien = &corps["items"][1];
    assert_eq!(ancien["pays"], json!([]), "embauché, pas encore payé");
    assert_eq!(
        (
            &ancien["changes"][0]["kind"],
            &ancien["changes"][0]["to_minor"]
        ),
        (&json!("contract_started"), &json!(40_000))
    );
    // Page par page ; une paie annulée y reste, avec son état.
    let seconde = paie.voir(&format!("{chemin}?page=2&page_size=1")).await;
    assert_eq!(seconde["items"], json!([ancien]));
    assert_eq!(seconde["total"], 2);
    paie.annuler(cycle).await;
    let corps = paie.voir(&chemin).await;
    let paies = corps["items"][0]["pays"].as_array().expect("paies");
    assert_eq!(paies.len(), 1, "sans le cycle inverse");
    assert_eq!(paies[0]["payment_status"], "cancelled");

    // Mêmes droits que les salaires.
    let (_, etranger) = paie.banc.autre_etablissement().await;
    let limitee = paie.comptable_limitee().await;
    for (compte, attendu) in [
        (&paie.directeur, StatusCode::FORBIDDEN),
        (&limitee, StatusCode::FORBIDDEN),
        (&etranger, StatusCode::NOT_FOUND),
    ] {
        let (statut, corps) = paie.lire(&chemin, compte).await;
        assert_eq!(statut, attendu, "{corps}");
    }
}

/// Un correctif ne verse que l'écart : sans ce qui était déjà réglé, son brut et son net
/// ne se répondent pas.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_historique_d_un_correctif_dit_ce_qui_etait_deja_regle() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let origine = paie.cycle_verse().await;
    paie.pourcentage(contrat, "PRIME", "earning", "10").await;
    let raison = json!({ "reason": "Prime oubliée" });
    let chemin = format!("{CYCLES}/{origine}/correct");
    let (statut, corps) = paie.poster(&chemin, &paie.comptable, raison).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let correctif = uuid(&corps["id"]);
    paie.calculer(correctif).await;
    paie.approuver(correctif).await;
    paie.verser(correctif).await;
    let corps = paie
        .voir(&format!("/api/v1/payroll/employees/{employe}/history"))
        .await;
    let paies = corps["items"][0]["pays"].as_array().expect("paies");
    assert_eq!(paies.len(), 2, "{corps}");
    let seconde = &paies[1];
    assert_eq!(
        (
            &seconde["correction"],
            &seconde["gross_minor"],
            &seconde["already_settled_minor"],
            &seconde["net_minor"],
        ),
        (&json!(true), &json!(44_000), &json!(40_000), &json!(4_000))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn toutes_les_fiches_d_un_cycle_s_impriment_dans_un_seul_fichier() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    paie.salarie("Mbuyi", 60_000).await;
    paie.avance(employe, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let chemin = format!("{CYCLES}/{cycle}/payslips/pdf");
    let imprimer = async |compte| {
        paie.banc
            .appeler_brut("GET", &chemin, Some(compte), None, &[])
            .await
    };
    let (statut, _, _) = imprimer(&paie.comptable).await;
    assert_eq!(statut, StatusCode::CONFLICT, "rien n'est encore émis");
    paie.verser(cycle).await;
    let (statut, entetes, octets) = imprimer(&paie.comptable).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(entetes["content-type"], "application/pdf");
    let cache = entetes["cache-control"].to_str().expect("en-tête");
    assert!(cache.contains("no-store"), "{cache}");
    garder_apercu("toutes-les-fiches.pdf", &octets);
    let imprime = textes_du_pdf(&octets).join(" ");
    let lignes = paie.lignes(cycle).await;
    for ligne in &lignes {
        for attendu in [
            ligne["payslip"]["number"].as_str(),
            ligne["employee"]["display_name"].as_str(),
        ] {
            let attendu = attendu.expect("texte");
            assert!(
                imprime.contains(attendu),
                "« {attendu} » absent de {imprime}"
            );
        }
    }
    assert_eq!(
        imprime.matches("Page 1/1").count(),
        2,
        "chaque fiche garde sa pagination : {imprime}"
    );
    let numeros: Value = sqlx::query_scalar(
        "SELECT after_data -> 'numbers' FROM audit_events
         WHERE tenant_id = $1 AND action = 'payslip.downloaded' AND resource_id = $2",
    )
    .bind(paie.banc.tenant)
    .bind(cycle)
    .fetch_one(&paie.banc.admin)
    .await
    .expect("audit");
    assert_eq!(numeros.as_array().map(Vec::len), Some(2));
    let (statut, _, _) = imprimer(&paie.directeur).await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "les salaires de tous");
    // Une seule fiche altérée, et rien ne s'imprime.
    let fiche: Uuid = uuid(&lignes[0]["payslip"]["id"]);
    let mut tx = paie.banc.admin.begin().await.expect("transaction");
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .expect("réplique");
    sqlx::query("UPDATE payslips SET checksum = repeat('0', 64) WHERE id = $1")
        .bind(fiche)
        .execute(&mut *tx)
        .await
        .expect("altération");
    tx.commit().await.expect("validation");
    let (statut, _, _) = imprimer(&paie.comptable).await;
    assert_eq!(statut, StatusCode::CONFLICT);
}
