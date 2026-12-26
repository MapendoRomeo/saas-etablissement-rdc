//! Cycle inverse (US-14-07) : une paie approuvée s'annule par des montants
//! opposés, qu'une autre personne approuve.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::textes_du_pdf;
use uuid::Uuid;

use crate::outils::{AVANCES, CYCLES, MES_FICHES, Paie, montants_visibles, uuid};

/// Sommes des deux cycles, par devise : net, brut, retenues, avances, rubriques.
async fn cumul(paie: &Paie, cycles: [Uuid; 2]) -> Vec<(String, i64, i64, i64, i64, i64)> {
    sqlx::query_as(
        "SELECT i.currency, sum(i.net_minor)::bigint, sum(i.gross_minor)::bigint,
                sum(i.deductions_minor)::bigint, sum(i.advances_minor)::bigint,
                sum((SELECT coalesce(sum(d.amount_minor), 0) FROM payroll_item_details d
                      WHERE d.payroll_item_id = i.id))::bigint
         FROM payroll_items i WHERE i.payroll_run_id = ANY($1) GROUP BY 1 ORDER BY 1",
    )
    .bind(cycles)
    .fetch_all(&paie.banc.admin)
    .await
    .expect("cumul")
}

fn nul(devise: &str) -> (String, i64, i64, i64, i64, i64) {
    (devise.into(), 0, 0, 0, 0, 0)
}

async fn rendre(paie: &Paie, dette: Uuid, montant: i64, cle: &str) -> (StatusCode, Value) {
    paie.banc
        .appeler_avec(
            "POST",
            &format!("{AVANCES}/{dette}/repay"),
            &paie.payeuse,
            Some(json!({ "amount_minor": montant, "reference": "REC-2026-0007" })),
            &[
                ("Idempotency-Key", cle),
                ("X-Step-Up-Token", &paie.banc.confirmation(&paie.payeuse)),
            ],
        )
        .await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn annuler_une_paie_approuvee_cree_un_cycle_inverse_qu_une_autre_personne_approuve() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let francs = paie.employe("Mbuyi", "Benoît", None).await;
    paie.contrat(francs, 1_000_000, "CDF").await;
    paie.taux("2850").await;
    paie.pourcentage(contrat, "RET", "deduction", "5").await;
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;

    let chemin = format!("{CYCLES}/{cycle}/cancel");
    let (statut, _) = paie
        .poster(&chemin, &paie.directeur, json!({ "reason": " " }))
        .await;
    assert_eq!(
        statut,
        StatusCode::UNPROCESSABLE_ENTITY,
        "un motif est exigé"
    );
    let (statut, corps) = paie
        .poster(
            &chemin,
            &paie.banc.directeur,
            json!({ "reason": "Primes erronées" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let inverse = uuid(&corps["id"]);
    assert_eq!(corps["status"], "calculated");
    assert_eq!(uuid(&corps["reverses_run_id"]), cycle);
    assert_eq!(uuid(&corps["reverses"]["id"]), cycle);
    assert_eq!(corps["correction_reason"], "Primes erronées");
    assert_eq!(corps["actions"]["calculate"]["visible"], false);
    let lignes = paie.lignes(inverse).await;
    assert_eq!(lignes.len(), 2, "les mêmes personnes");
    assert_eq!(lignes[0]["net_minor"], -33_000);
    assert_eq!(lignes[0]["lines"][0]["amount_minor"], -40_000);
    assert_eq!(
        cumul(&paie, [cycle, inverse]).await,
        [nul("CDF"), nul("USD")]
    );

    // Demandée, l'annulation ne change rien ; elle suspend seulement le versement.
    let origine = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(origine["status"], "approved");
    assert_eq!(uuid(&origine["reversal"]["id"]), inverse);
    assert_eq!(origine["actions"]["cancel"]["visible"], false);
    let cle = Uuid::now_v7().to_string();
    let (statut, corps) = paie.verser_par(cycle, &paie.payeuse, &cle).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_REVERSAL_PENDING"))
    );
    let (statut, corps) = paie
        .poster(
            &chemin,
            &paie.comptable,
            json!({ "reason": "Une seconde fois" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_REVERSAL_PENDING"))
    );
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{inverse}/calculate"),
            &paie.comptable,
            json!({}),
        )
        .await;
    assert_eq!(statut, StatusCode::CONFLICT, "rien à recalculer : {corps}");

    // Ni la personne qui la demande, ni une session non confirmée.
    let (statut, corps) = paie.approuver_par(inverse, &paie.banc.directeur).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
    let (statut, corps) = paie
        .banc
        .appeler(
            "POST",
            &format!("{CYCLES}/{inverse}/approve"),
            &paie.directeur,
            Some(json!({ "version": paie.version(inverse).await })),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::UNAUTHORIZED, &json!("STEP_UP_REQUIRED"))
    );
    assert_eq!(paie.reste(avance).await.0, 5_000);

    let corps = paie.approuver(inverse).await;
    assert_eq!(corps["status"], "applied");
    assert_eq!(corps["recovery"], json!([]), "rien n'avait été versé");
    let origine = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(
        (&origine["status"], &origine["cancel_reason"]),
        (&json!("cancelled"), &json!("Primes erronées"))
    );
    assert_eq!(
        origine["cancelled_by"]["user_id"],
        json!(paie.directeur.user_id)
    );
    let avances = paie.voir(AVANCES).await;
    assert_eq!(avances["total"], 1, "aucune dette");
    assert_eq!(
        (
            &avances["items"][0]["reserved_minor"],
            &avances["items"][0]["remaining_minor"]
        ),
        (&json!(0), &json!(5_000)),
        "l'avance est de nouveau à retenir"
    );
    assert_eq!(
        paie.banc
            .notifications(&paie.banc.directeur, "payroll.run_reversed")
            .await
            .len(),
        1
    );
    for (action, attendu) in [
        ("payroll.run_created", 2),
        ("payroll.run_approved", 2),
        ("payroll.run_cancelled", 1),
    ] {
        assert_eq!(paie.banc.audits(action).await, attendu, "{action}");
    }
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'payroll.run_cancelled'",
    )
    .bind(paie.banc.tenant)
    .fetch_one(&paie.banc.admin)
    .await
    .expect("audit");
    assert_eq!(uuid(&trace["reversed_by_run_id"]), inverse);
    assert_eq!(trace["reason"], "Primes erronées");

    // Définitive : ni versée, ni annulée, ni retouchée ; et le mois est libre.
    let cle = Uuid::now_v7().to_string();
    let (statut, _) = paie.verser_par(inverse, &paie.payeuse, &cle).await;
    assert_eq!(statut, StatusCode::CONFLICT);
    let (statut, _) = paie
        .poster(
            &format!("{CYCLES}/{inverse}/cancel"),
            &paie.directeur,
            json!({ "reason": "Je me ravise" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    let direct = sqlx::query("DELETE FROM payroll_runs WHERE id = $1")
        .bind(inverse)
        .execute(&paie.banc.admin)
        .await;
    assert!(direct.is_err_and(|err| err.to_string().contains("immuable")));
    let nouveau = paie.cycle_verse().await;
    assert_eq!(paie.lignes(nouveau).await[0]["advances_minor"], 5_000);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_paie_versee_puis_annulee_devient_une_somme_a_recuperer() {
    let paie = Paie::nouvelle().await;
    let aline = paie.banc.compte("ENSEIGNANT").await;
    let kabila = paie.employe("Kabila", "Aline", Some(aline.user_id)).await;
    paie.contrat(kabila, 40_000, "USD").await;
    paie.salarie("Mbuyi", 60_000).await;
    let avance = paie.avance(kabila, 5_000).await;
    let cycle = paie.cycle_verse().await;
    let fiche = paie.fiches(cycle).await[0];
    let avant: (Value, String) =
        sqlx::query_as("SELECT snapshot, checksum FROM payslips WHERE id = $1")
            .bind(fiche)
            .fetch_one(&paie.banc.admin)
            .await
            .expect("fiche");

    let inverse = paie.demander_annulation(cycle).await;
    // La personne qui approuve sait ce que sa décision fera rendre.
    let corps = paie.voir(&format!("{CYCLES}/{inverse}")).await;
    assert_eq!(
        corps["recovery"],
        json!([{ "currency": "USD", "employee_count": 2, "amount_minor": 95_000,
                 "recovered_minor": 0, "repaid_minor": 0, "remaining_minor": 95_000 }])
    );
    let (_, corps) = paie
        .lire(&format!("{CYCLES}/{inverse}"), &paie.directeur)
        .await;
    assert_eq!(corps["recovery"][0]["employee_count"], 2);
    assert_eq!(
        montants_visibles(&corps["recovery"]),
        Vec::<String>::new(),
        "sans `salary.read`, combien de personnes, pas ce qu'elles ont reçu"
    );
    assert_eq!(
        paie.voir(AVANCES).await["total"],
        1,
        "aucune dette à la demande"
    );
    paie.approuver(inverse).await;
    assert_eq!(cumul(&paie, [cycle, inverse]).await, [nul("USD")]);
    assert_eq!(
        paie.reste(avance).await,
        (5_000, "approved".into()),
        "l'avance retenue est rétablie"
    );
    let dettes = paie
        .voir(&format!("{AVANCES}?origin_run_id={inverse}"))
        .await;
    let montants: Vec<&Value> = dettes["items"]
        .as_array()
        .expect("dettes")
        .iter()
        .map(|dette| &dette["remaining_minor"])
        .collect();
    assert!(
        montants.contains(&&json!(35_000)) && montants.contains(&&json!(60_000)),
        "ce que chacun a reçu : {montants:?}"
    );

    // La fiche reste consultable, marquée annulée, sans que son contenu bouge.
    let (_, miennes) = paie.lire(MES_FICHES, &aline).await;
    assert_eq!(miennes["items"][0]["payment_status"], "cancelled");
    let chemin = format!("/api/v1/payroll/payslips/{fiche}");
    let (_, detail) = paie.lire(&chemin, &aline).await;
    assert_eq!(detail["payment_status"], "cancelled");
    assert!(detail["cancelled_on"].is_string());
    let (statut, _, octets) = paie
        .banc
        .appeler_brut("GET", &format!("{chemin}/pdf"), Some(&aline), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    let imprime = textes_du_pdf(&octets).join(" ");
    assert!(imprime.contains("FICHE ANNULÉE"), "{imprime}");
    let apres: (Value, String) =
        sqlx::query_as("SELECT snapshot, checksum FROM payslips WHERE id = $1")
            .bind(fiche)
            .fetch_one(&paie.banc.admin)
            .await
            .expect("fiche");
    assert_eq!(apres, avant, "empreinte inchangée");
    for (action, corps) in [
        (
            "payment",
            json!({ "payment_method_id": paie.mode, "reference": "VIR-9" }),
        ),
        ("payment/fail", json!({ "reason": "Compte clôturé" })),
    ] {
        let cle = Uuid::now_v7().to_string();
        let (statut, corps) = paie
            .sur_la_fiche(fiche, action, &paie.payeuse, corps, &cle)
            .await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &json!("PAYSLIP_CANCELLED"))
        );
    }

    // Le cycle qui le remplace ne verse que la différence : l'avance d'abord,
    // puis ce qui a été reçu, dans la limite du net.
    let nouveau = paie.cycle_verse().await;
    let lignes = paie.lignes(nouveau).await;
    assert_eq!(
        (&lignes[0]["advances_minor"], &lignes[0]["net_minor"]),
        (&json!(40_000), &json!(0))
    );
    assert_eq!(lignes[1]["net_minor"], 0);
    let corps = paie.voir(&format!("{CYCLES}/{inverse}")).await;
    let somme = &corps["recovery"][0];
    assert_eq!(
        (&somme["recovered_minor"], &somme["remaining_minor"]),
        (&json!(95_000), &json!(0)),
        "{somme}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cycle_partiellement_verse_puis_annule_ne_reclame_que_ce_qui_est_parti() {
    let paie = Paie::nouvelle().await;
    let (kabila, _) = paie.salarie("Kabila", 40_000).await;
    let (mbuyi, _) = paie.salarie("Mbuyi", 60_000).await;
    let (promise, retenue) = (
        paie.avance(kabila, 5_000).await,
        paie.avance(mbuyi, 10_000).await,
    );
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let refusee = uuid(&paie.lignes(cycle).await[0]["id"]);
    paie.verser_sauf(cycle, &[refusee]).await;

    let inverse = paie.annuler(cycle).await;
    let corps = paie.voir(&format!("{CYCLES}/{inverse}")).await;
    assert_eq!(corps["recovery"][0]["amount_minor"], 50_000, "{corps}");
    assert_eq!(cumul(&paie, [cycle, inverse]).await, [nul("USD")]);
    let dettes = paie
        .voir(&format!("{AVANCES}?origin_run_id={inverse}"))
        .await;
    assert_eq!(dettes["total"], 1);
    assert_eq!(uuid(&dettes["items"][0]["employee"]["id"]), mbuyi);
    // L'avance jamais retenue n'est plus promise ; l'autre redevient due.
    for (avance, montant) in [(promise, 5_000), (retenue, 10_000)] {
        assert_eq!(paie.reste(avance).await, (montant, "approved".into()));
    }
    let avances = paie.voir(AVANCES).await;
    for avance in avances["items"].as_array().expect("avances") {
        assert_eq!(avance["reserved_minor"], 0, "{avance}");
    }
    assert_eq!(
        paie.voir(CYCLES).await["unpaid_runs"],
        json!([]),
        "plus rien à verser"
    );
    let lignes = paie.lignes(cycle).await;
    assert!(
        lignes
            .iter()
            .all(|ligne| ligne["payslip"]["payment_status"] == "cancelled")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_somme_a_recuperer_se_note_remboursee_avec_sa_reference() {
    let paie = Paie::nouvelle().await;
    let payeuse = paie
        .employe("Tshala", "Marie", Some(paie.payeuse.user_id))
        .await;
    paie.contrat(payeuse, 30_000, "USD").await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle_verse().await;
    let inverse = paie.annuler(cycle).await;
    let dettes = paie
        .voir(&format!("{AVANCES}?origin_run_id={inverse}"))
        .await;
    let dette = |nom: &str| {
        let ligne = dettes["items"]
            .as_array()
            .expect("dettes")
            .iter()
            .find(|dette| {
                dette["employee"]["display_name"]
                    .as_str()
                    .is_some_and(|n| n.starts_with(nom))
            })
            .expect("dette");
        uuid(&ligne["id"])
    };
    let kabila = dette("Kabila");
    let cle = Uuid::now_v7().to_string();
    let (statut, corps) = rendre(&paie, dette("Tshala"), 30_000, &cle).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES")),
        "jamais sa propre dette"
    );
    let (statut, corps) = rendre(&paie, kabila, 40_001, &Uuid::now_v7().to_string()).await;
    assert_eq!(
        (statut, &corps["code"], &corps["data"]["repayable_minor"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("ADVANCE_REPAYMENT_TOO_HIGH"),
            &json!(40_000)
        )
    );
    // Double clic : un seul remboursement.
    let cle = Uuid::now_v7().to_string();
    let ((a, premier), (b, second)) = tokio::join!(
        rendre(&paie, kabila, 15_000, &cle),
        rendre(&paie, kabila, 15_000, &cle)
    );
    assert_eq!(
        (a, b),
        (StatusCode::CREATED, StatusCode::CREATED),
        "{premier} {second}"
    );
    assert_eq!(premier["remaining_minor"], 25_000);
    assert_eq!(premier["repayments"][0]["reference"], "REC-2026-0007");
    let corps = paie.voir(&format!("{CYCLES}/{inverse}")).await;
    let somme = &corps["recovery"][0];
    assert_eq!(
        (
            &somme["amount_minor"],
            &somme["repaid_minor"],
            &somme["remaining_minor"]
        ),
        (&json!(70_000), &json!(15_000), &json!(55_000))
    );
    let (statut, corps) = rendre(&paie, kabila, 25_000, &Uuid::now_v7().to_string()).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(paie.reste(kabila).await, (0, "repaid".into()));
    assert_eq!(paie.banc.audits("payroll.advance_repaid").await, 2);
    // Remboursée, elle n'est plus retenue.
    let nouveau = paie.cycle_verse().await;
    assert_eq!(paie.lignes(nouveau).await[0]["net_minor"], 40_000);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_demande_d_annulation_se_retire_et_le_cycle_se_verse() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let inverse = paie.demander_annulation(cycle).await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{inverse}/cancel"),
            &paie.directeur,
            json!({ "reason": "Le calcul était juste" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &json!("cancelled"))
    );
    assert_eq!(paie.verser(cycle).await["status"], "paid");
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(corps["reversal"], Value::Null);
    // Un correctif attend aussi la décision d'une annulation demandée.
    paie.demander_annulation(cycle).await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/correct"),
            &paie.comptable,
            json!({ "reason": "Prime oubliée" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_REVERSAL_PENDING"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_correctif_s_annule_avant_l_original_avec_le_trop_percu_qu_il_constatait() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let origine = paie.cycle_verse().await;
    paie.pourcentage(contrat, "ABS", "deduction", "15").await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{origine}/correct"),
            &paie.comptable,
            json!({ "reason": "Absence non retenue" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let correctif = uuid(&corps["id"]);
    paie.calculer(correctif).await;
    paie.approuver(correctif).await;
    paie.verser(correctif).await;
    let dette = paie.voir(&format!("{AVANCES}?employee_id={employe}")).await;
    let dette = uuid(&dette["items"][0]["id"]);
    assert_eq!(paie.reste(dette).await, (6_000, "approved".into()));

    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{origine}/cancel"),
            &paie.comptable,
            json!({ "reason": "Tout refaire" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_HAS_CORRECTION"))
    );
    let inverse = paie.annuler(correctif).await;
    assert_eq!(cumul(&paie, [correctif, inverse]).await, [nul("USD")]);
    assert_eq!(paie.reste(dette).await.1, "cancelled");
    paie.annuler(origine).await;

    // Un montant négatif n'entre dans aucun autre cycle, même en base.
    let ordinaire = paie.cycle().await;
    let direct = sqlx::query(
        "INSERT INTO payroll_items (id, tenant_id, payroll_run_id, employee_id, contract_id,
             currency, base_salary_minor, gross_minor, deductions_minor, net_minor, base_net_minor)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'USD', -100, -100, 0, -100, -100)",
    )
    .bind(paie.banc.tenant)
    .bind(ordinaire)
    .bind(employe)
    .bind(contrat)
    .execute(&paie.banc.admin)
    .await;
    assert!(
        direct.is_err_and(|err| err.to_string().contains("payroll_montant_negatif")
            || err.to_string().contains("montants négatifs"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_trop_percu_deja_retenu_empeche_d_annuler_le_correctif_qui_l_a_constate() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let origine = paie.cycle_verse().await;
    paie.pourcentage(contrat, "ABS", "deduction", "15").await;
    let (_, corps) = paie
        .poster(
            &format!("{CYCLES}/{origine}/correct"),
            &paie.comptable,
            json!({ "reason": "Absence non retenue" }),
        )
        .await;
    let correctif = uuid(&corps["id"]);
    paie.calculer(correctif).await;
    paie.approuver(correctif).await;
    paie.verser(correctif).await;
    let dette = paie.voir(&format!("{AVANCES}?employee_id={employe}")).await;
    let dette = uuid(&dette["items"][0]["id"]);
    let (statut, corps) = rendre(&paie, dette, 2_000, &Uuid::now_v7().to_string()).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{correctif}/cancel"),
            &paie.comptable,
            json!({ "reason": "Correctif erroné" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_DEBT_STARTED"))
    );
    let message = corps["message"].as_str().expect("message");
    assert!(message.contains("remboursé"), "{message}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_employe_est_prevenu_que_sa_fiche_est_annulee() {
    let paie = Paie::nouvelle().await;
    let aline = paie.banc.compte("ENSEIGNANT").await;
    let employe = paie.employe("Kabila", "Aline", Some(aline.user_id)).await;
    paie.contrat(employe, 40_000, "USD").await;
    paie.salarie("Mbuyi", 60_000).await;
    let avis = async || {
        paie.banc
            .notifications(&aline, "payroll.payslip_updated")
            .await
    };

    // Approuvée, jamais versée : aucune fiche n'existe, il n'y a rien à dire.
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    paie.annuler(cycle).await;
    assert!(avis().await.is_empty());

    let cycle = paie.cycle_verse().await;
    let inverse = paie.demander_annulation(cycle).await;
    assert!(avis().await.is_empty(), "une demande n'annule rien");
    paie.approuver(inverse).await;
    let recus = avis().await;
    assert_eq!(recus.len(), 1, "{recus:?}");
    let (texte, lien, _) = &recus[0];
    assert!(texte.starts_with("Fiche de paie annulée"), "{texte}");
    assert!(
        !texte.contains("Primes du mois erronées"),
        "motif : {texte}"
    );
    assert!(!texte.contains("400"), "montant : {texte}");
    assert_eq!(lien.as_deref(), Some("/compte/fiches-de-paie"));
    let (_, miennes) = paie.lire(MES_FICHES, &aline).await;
    assert_eq!(miennes["items"][0]["payment_status"], "cancelled");
}
