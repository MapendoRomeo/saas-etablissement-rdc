//! Cycles correctifs (US-14-07) : seul l'écart se règle, l'original ne bouge
//! pas.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{AVANCES, CYCLES, Paie, codes, uuid};

async fn corriger(paie: &Paie, origine: Uuid) -> Uuid {
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{origine}/correct"),
            &paie.comptable,
            json!({ "reason": "Prime de fin de trimestre oubliée" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(uuid(&corps["corrects_run_id"]), origine);
    assert_eq!(
        corps["correction_reason"],
        "Prime de fin de trimestre oubliée"
    );
    uuid(&corps["id"])
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_correctif_ne_verse_que_le_complement_et_laisse_l_original_intact() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    paie.salarie("Mbuyi", 60_000).await;
    paie.avance(employe, 5_000).await;
    let origine = paie.cycle_verse().await;
    let avant = paie.lignes(origine).await;
    assert_eq!(avant[0]["net_minor"], 35_000);

    paie.pourcentage(contrat, "PRIME", "earning", "10").await;
    let correctif = corriger(&paie, origine).await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{origine}/correct"),
            &paie.comptable,
            json!({ "reason": "Une seconde fois" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_CORRECTION_OPEN"))
    );

    paie.calculer(correctif).await;
    let lignes = paie.lignes(correctif).await;
    assert_eq!(lignes.len(), 1, "Mbuyi est inchangé : absent du correctif");
    // Dû 440, déjà réglé 400 (350 versés et 50 d'avance retenue) : 40 à verser.
    assert_eq!(lignes[0]["gross_minor"], 44_000);
    assert_eq!(lignes[0]["already_settled_minor"], 40_000);
    assert_eq!(lignes[0]["net_minor"], 4_000);
    paie.approuver(correctif).await;
    let corps = paie.verser(correctif).await;
    assert_eq!(corps["payment"]["base_amount_minor"], 4_000);

    assert_eq!(
        paie.lignes(origine).await,
        avant,
        "le cycle d'origine n'a pas changé"
    );
    let fiche = paie.voir(&format!("{CYCLES}/{origine}")).await;
    assert_eq!(uuid(&fiche["corrections"][0]["id"]), correctif);

    // Un second correctif part de ce qui a été réglé en tout : aucun écart.
    let second = corriger(&paie, origine).await;
    let corps = paie.calculer(second).await;
    assert_eq!(corps["employee_count"], 0);
    assert_eq!(codes(&corps, "warning"), ["EMPTY_RUN"]);
    let (statut, corps) = paie.approuver_par(second, &paie.directeur).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("PAYROLL_EMPTY"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_trop_percu_devient_une_avance_retenue_au_cycle_suivant() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let origine = paie.cycle_verse().await;
    paie.pourcentage(contrat, "ABS", "deduction", "15").await;

    let correctif = corriger(&paie, origine).await;
    let corps = paie.calculer(correctif).await;
    assert!(codes(&corps, "warning").contains(&"OVERPAID".to_string()));
    let lignes = paie.lignes(correctif).await;
    assert_eq!(
        (&lignes[0]["net_minor"], &lignes[0]["overpaid_minor"]),
        (&json!(0), &json!(6_000))
    );
    paie.approuver(correctif).await;
    assert_eq!(
        paie.voir(AVANCES).await["total"],
        0,
        "rien avant le versement"
    );
    paie.verser(correctif).await;
    let avances = paie.voir(&format!("{AVANCES}?employee_id={employe}")).await;
    let dette = &avances["items"][0];
    assert_eq!(
        (&dette["status"], &dette["remaining_minor"]),
        (&json!("approved"), &json!(6_000))
    );
    assert_eq!(uuid(&dette["origin_run_id"]), correctif);
    assert_eq!(
        dette["can_cancel"], false,
        "une dette constatée ne s'efface pas"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_employe_oublie_est_paye_par_le_correctif_et_un_seul_correctif_part_de_l_origine() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let oublie = paie.employe("Ngoy", "Henri", None).await;
    let cycle = paie.cycle().await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/correct"),
            &paie.comptable,
            json!({ "reason": "Trop tôt pour corriger" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_RUN_STATUS"))
    );
    paie.calculer_avec(
        cycle,
        json!({ "exclusions": [{ "employee_id": oublie, "reason": "Contrat non signé" }] }),
    )
    .await;
    paie.approuver(cycle).await;
    paie.verser(cycle).await;

    paie.contrat(oublie, 30_000, "USD").await;
    let correctif = corriger(&paie, cycle).await;
    let corps = paie.calculer(correctif).await;
    assert_eq!(
        corps["excluded_count"], 1,
        "l'exclusion d'origine est reprise"
    );
    let corps = paie
        .calculer_avec(correctif, json!({ "exclusions": [] }))
        .await;
    assert_eq!(corps["exclusions"], json!([]));
    let lignes = paie.lignes(correctif).await;
    assert_eq!(lignes.len(), 1);
    assert_eq!(
        (&lignes[0]["net_minor"], &lignes[0]["already_settled_minor"]),
        (&json!(30_000), &json!(0))
    );
    paie.approuver(correctif).await;
    paie.verser(correctif).await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{correctif}/correct"),
            &paie.comptable,
            json!({ "reason": "Corriger un correctif" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_RUN_STATUS"))
    );
    let (_, fiche) = paie
        .lire(&format!("{CYCLES}/{correctif}"), &paie.payeuse)
        .await;
    assert_eq!(fiche["actions"]["correct"]["visible"], Value::Bool(false));
}
