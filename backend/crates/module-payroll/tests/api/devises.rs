//! Devise réellement remise (FR-PAY-004, FR-PAY-008, BR-PAY-08) : taux du jour figé,
//! arrondi au billet, reprise à un autre taux.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Compte, textes_du_pdf};
use uuid::Uuid;

use crate::outils::{CYCLES, Paie, garder_apercu, montants_visibles, uuid};

/// Paie approuvée de Kabila (400,01 USD) et de Mbuyi (1 000 020 CDF).
async fn deux_devises(paie: &Paie, kabila: Option<Uuid>) -> Uuid {
    let dollars = paie.employe("Kabila", "Aline", kabila).await;
    paie.contrat(dollars, 40_001, "USD").await;
    let francs = paie.employe("Mbuyi", "Benoît", None).await;
    paie.contrat(francs, 1_000_020, "CDF").await;
    paie.taux("2850").await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    cycle
}

async fn verser_en(
    paie: &Paie,
    cycle: Uuid,
    devise: &str,
    ajouts: &[(&str, Value)],
) -> (StatusCode, Value) {
    let mut corps = paie.versement(cycle).await;
    corps["currency"] = json!(devise);
    for (champ, valeur) in ajouts {
        corps[*champ] = valeur.clone();
    }
    let cle = Uuid::now_v7().to_string();
    paie.verser_avec(cycle, &paie.payeuse, corps, &cle).await
}

async fn imprimer(paie: &Paie, fiche: Uuid, compte: &Compte) -> String {
    let chemin = format!("/api/v1/payroll/payslips/{fiche}/pdf");
    let (statut, _, octets) = paie
        .banc
        .appeler_brut("GET", &chemin, Some(compte), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    garder_apercu("fiche-remise-en-francs.pdf", &octets);
    textes_du_pdf(&octets).join(" ").replace('\u{a0}', " ")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_salaire_en_dollars_se_verse_en_francs_au_taux_du_jour_et_l_arrondi_se_voit() {
    let paie = Paie::nouvelle().await;
    let aline = paie.banc.compte("ENSEIGNANT").await;
    let cycle = deux_devises(&paie, Some(aline.user_id)).await;

    // L'écran montre les sommes avant d'enregistrer ; le serveur les a calculées.
    let chemin = format!("{CYCLES}/{cycle}/payout?currency=CDF");
    let (statut, apercu) = paie.lire(&chemin, &paie.payeuse).await;
    assert_eq!(statut, StatusCode::OK, "{apercu}");
    assert_eq!(apercu["rounding_unit_minor"], 50);
    assert_eq!(apercu["exchange_rate"]["rate"], "2850");
    assert_eq!(
        apercu["totals"],
        json!([
            { "contract_currency": "USD", "currency": "CDF", "employee_count": 1,
              "net_minor": 40_001, "amount_minor": 1_140_050, "rounding_minor": 21 },
            { "contract_currency": "CDF", "currency": "CDF", "employee_count": 1,
              "net_minor": 1_000_020, "amount_minor": 1_000_020, "rounding_minor": 0 },
        ]),
        "400,01 USD font 1 140 029 F, remis en billets de 50 ; un salaire en francs part tel quel"
    );
    let taux = apercu["exchange_rate"]["id"].clone();

    let ajouts = [("exchange_rate_id", taux.clone())];
    let (statut, corps) = verser_en(&paie, cycle, "CDF", &ajouts).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let parties = corps["payouts"].as_array().expect("sommes parties");
    assert_eq!(parties.len(), 2, "{corps}");
    assert_eq!(parties[0]["exchange_rate"], Value::Null, "rien à convertir");
    assert_eq!(parties[0]["amount_minor"], 1_000_020);
    assert_eq!(
        (
            &parties[1]["currency"],
            &parties[1]["amount_minor"],
            &parties[1]["net_minor"],
            &parties[1]["rounding_minor"],
            &parties[1]["exchange_rate"]["id"],
        ),
        (
            &json!("CDF"),
            &json!(1_140_050),
            &json!(40_001),
            &json!(21),
            &taux
        )
    );

    // Sur la ligne de l'employé, sur sa fiche et sur son PDF : les deux montants, le taux.
    let lignes = paie.lignes(cycle).await;
    let versement = &lignes[0]["payslip"]["payments"][0];
    assert_eq!(
        (
            &versement["currency"],
            &versement["amount_minor"],
            &versement["rounding_minor"],
            &versement["exchange_rate"]["rate"],
        ),
        (&json!("CDF"), &json!(1_140_050), &json!(21), &json!("2850"))
    );
    let autre = &lignes[1]["payslip"]["payments"][0];
    assert_eq!(
        (
            &autre["currency"],
            &autre["amount_minor"],
            &autre["exchange_rate"]
        ),
        (&json!("CDF"), &json!(1_000_020), &Value::Null)
    );
    let fiche = uuid(&lignes[0]["payslip"]["id"]);
    let (_, mienne) = paie
        .lire(&format!("/api/v1/payroll/payslips/{fiche}"), &aline)
        .await;
    assert_eq!(mienne["currency"], "USD", "la fiche reste celle du contrat");
    assert_eq!(mienne["payment"]["amount_minor"], 1_140_050);
    assert_eq!(mienne["payment"]["currency"], "CDF");
    let imprime = imprimer(&paie, fiche, &aline).await;
    for attendu in [
        "Somme remise : 1 140 050 CDF, soit 400,01 USD au taux de 1 USD pour 2 850 CDF",
        "21 CDF de plus",
    ] {
        assert!(
            imprime.contains(attendu),
            "« {attendu} » absent de {imprime}"
        );
    }

    // Le taux ne change plus, le journal le cite sans aucun montant.
    let statut: String = sqlx::query_scalar("SELECT status FROM exchange_rates WHERE id = $1")
        .bind(uuid(&taux))
        .fetch_one(&paie.banc.admin)
        .await
        .expect("taux");
    assert_eq!(statut, "locked");
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events WHERE tenant_id = $1 AND action = 'payroll.run_paid'",
    )
    .bind(paie.banc.tenant)
    .fetch_one(&paie.banc.admin)
    .await
    .expect("audit");
    assert_eq!(
        (&trace["currency"], &trace["exchange_rate_id"]),
        (&json!("CDF"), &taux)
    );
    assert_eq!(montants_visibles(&trace), Vec::<String>::new());

    // Sans `salary.read`, ni la somme remise ni l'écart ne se lisent.
    let (_, corps) = paie
        .lire(&format!("{CYCLES}/{cycle}/items"), &paie.directeur)
        .await;
    assert_eq!(montants_visibles(&corps), Vec::<String>::new());
    let (_, corps) = paie
        .lire(&format!("{CYCLES}/{cycle}"), &paie.directeur)
        .await;
    assert_eq!(montants_visibles(&corps["payouts"]), Vec::<String>::new());
    let (statut, _) = paie.lire(&chemin, &paie.directeur).await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "l'aperçu est à qui verse");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_virement_revenu_se_verse_de_nouveau_a_un_autre_taux_sans_toucher_au_premier() {
    let paie = Paie::nouvelle().await;
    let cycle = deux_devises(&paie, None).await;
    let (statut, corps) = verser_en(&paie, cycle, "CDF", &[]).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let fiche = paie.fiches(cycle).await[0];
    let ancien = paie.lignes(cycle).await[0]["payslip"]["payments"][0]["exchange_rate"].clone();
    paie.signaler_retour(fiche).await;
    let nouveau = paie.taux("2900").await;

    let verser = async |taux: Value| {
        let corps = json!({
            "payment_method_id": paie.mode, "reference": "VIR-2026-0070", "currency": "CDF",
            "exchange_rate_id": taux,
        });
        let cle = Uuid::now_v7().to_string();
        paie.sur_la_fiche(fiche, "payment", &paie.payeuse, corps, &cle)
            .await
    };
    // L'écran ouvert avant le nouveau taux ne l'applique pas sans le dire.
    let (statut, corps) = verser(ancien["id"].clone()).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("EXCHANGE_RATE_CHANGED"))
    );
    let chemin = format!("/api/v1/payroll/payslips/{fiche}/payout?currency=CDF");
    let (_, apercu) = paie.lire(&chemin, &paie.payeuse).await;
    assert_eq!(apercu["exchange_rate"]["id"], json!(nouveau));
    assert_eq!(apercu["totals"][0]["amount_minor"], 1_160_050);
    let (statut, corps) = verser(json!(nouveau)).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let tentatives: Vec<(&Value, &Value, &Value)> = corps["payments"]
        .as_array()
        .expect("tentatives")
        .iter()
        .map(|t| {
            (
                &t["status"],
                &t["amount_minor"],
                &t["exchange_rate"]["rate"],
            )
        })
        .collect();
    assert_eq!(
        tentatives,
        [
            (&json!("paid"), &json!(1_160_050), &json!("2900")),
            (&json!("failed"), &json!(1_140_050), &json!("2850")),
        ],
        "chaque tentative garde son taux"
    );
    // Les deux taux se lisent séparément dans les sommes parties.
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    let taux: Vec<&Value> = corps["payouts"]
        .as_array()
        .expect("sommes")
        .iter()
        .map(|somme| &somme["exchange_rate"]["rate"])
        .collect();
    assert_eq!(taux, [&Value::Null, &json!("2900")]);
    for sql in [
        "UPDATE payslip_payments SET amount_minor = 1 WHERE payslip_id = $1",
        "UPDATE payslip_payments SET exchange_rate_id = NULL WHERE payslip_id = $1",
    ] {
        let direct = sqlx::query(sql).bind(fiche).execute(&paie.banc.admin).await;
        assert!(direct.is_err(), "accepté : {sql}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_taux_en_vigueur_ce_jour_la_rien_ne_se_verse_dans_une_autre_devise() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let (statut, corps) = verser_en(&paie, cycle, "CDF", &[]).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("EXCHANGE_RATE_REQUIRED")
        ),
        "{corps}"
    );
    // Validé hier, il ne vaut pas pour un versement plus ancien.
    paie.taux("2850").await;
    let avant = [("payment_date", json!(paie.debut))];
    let (statut, corps) = verser_en(&paie, cycle, "CDF", &avant).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("EXCHANGE_RATE_REQUIRED")
        )
    );
    let chemin = format!("{CYCLES}/{cycle}");
    assert_eq!(paie.voir(&chemin).await["status"], "approved");
    let (statut, corps) = verser_en(&paie, cycle, "EUR", &[]).await;
    assert!(statut.is_client_error(), "devise inconnue : {corps}");
    // Dans la devise du contrat, aucun taux n'est demandé ni figé.
    let (statut, corps) = verser_en(&paie, cycle, "USD", &[]).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["payouts"][0]["exchange_rate"], Value::Null);
    assert_eq!(corps["payouts"][0]["amount_minor"], 40_000);
}
