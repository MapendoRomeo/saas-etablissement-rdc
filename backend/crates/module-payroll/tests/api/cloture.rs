//! Clôture d'une paie versée (FR-HR-008) : plus aucun versement ni échec, jamais rouverte,
//! et pourtant corrigée à côté.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::outils::{CYCLES, MOTIF_BANCAIRE, Paie, uuid};

async fn cloturer(paie: &Paie, cycle: Uuid, compte: &Compte) -> (StatusCode, Value) {
    let version = paie.version(cycle).await;
    let chemin = format!("{CYCLES}/{cycle}/close");
    paie.poster(&chemin, compte, json!({ "version": version }))
        .await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_paie_cloturee_ne_recoit_plus_ni_versement_ni_echec_mais_se_corrige() {
    let paie = Paie::nouvelle().await;
    let (_, contrat) = paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle_verse().await;
    let fiche = paie.fiches(cycle).await[0];
    let chemin = format!("{CYCLES}/{cycle}");
    let corps = paie.voir(&chemin).await;
    assert_eq!(corps["actions"]["close"]["allowed"], true);

    let perimee = json!({ "version": 1 });
    let (statut, corps) = paie
        .poster(&format!("{chemin}/close"), &paie.directeur, perimee)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("VERSION_CONFLICT"))
    );
    let (statut, corps) = cloturer(&paie, cycle, &paie.directeur).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "closed");
    assert_eq!(corps["closed_by"]["user_id"], json!(paie.directeur.user_id));
    assert!(corps["closed_at"].is_string());
    assert_eq!(paie.banc.audits("payroll.run_closed").await, 1);
    let corps = paie.voir(&chemin).await;
    for action in ["close", "fail_payslip", "pay", "pay_payslip"] {
        assert_eq!(corps["actions"][action]["visible"], false, "{action}");
    }
    assert_eq!(corps["actions"]["correct"]["allowed"], true);

    // Aucune des deux écritures d'une fiche, ni une seconde clôture.
    let motif = json!({ "reason": MOTIF_BANCAIRE });
    let versement = json!({ "payment_method_id": paie.mode, "reference": "VIR-2026-0080" });
    for (action, corps) in [("payment/fail", motif), ("payment", versement)] {
        let cle = Uuid::now_v7().to_string();
        let (statut, corps) = paie
            .sur_la_fiche(fiche, action, &paie.payeuse, corps, &cle)
            .await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &json!("PAYROLL_CLOSED")),
            "{action}"
        );
    }
    let (statut, corps) = cloturer(&paie, cycle, &paie.payeuse).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_CLOSED"))
    );
    // Même hors de l'API : ni retour en arrière, ni échec, ni nouveau versement.
    for sql in [
        "UPDATE payroll_runs SET closed_at = NULL, closed_by = NULL WHERE id = $1",
        "UPDATE payslip_payments SET status = 'failed', failure_reason = 'x', failed_by = recorded_by,
                failed_at = now()
          WHERE payslip_id IN (SELECT f.id FROM payslips f JOIN payroll_items i
                                 ON i.id = f.payroll_item_id WHERE i.payroll_run_id = $1)",
        "INSERT INTO payslip_payments (id, tenant_id, payslip_id, status, payment_method_id,
             payment_method_name, reference, payment_date, recorded_by, failure_reason, failed_by,
             failed_at)
         SELECT gen_random_uuid(), v.tenant_id, v.payslip_id, 'failed', v.payment_method_id,
                v.payment_method_name, v.reference, v.payment_date, v.recorded_by, 'x',
                v.recorded_by, now()
           FROM payslip_payments v JOIN payslips f ON f.id = v.payslip_id
           JOIN payroll_items i ON i.id = f.payroll_item_id WHERE i.payroll_run_id = $1",
    ] {
        let direct = sqlx::query(sql).bind(cycle).execute(&paie.banc.admin).await;
        assert!(direct.is_err(), "accepté : {sql}");
    }

    // Le correctif part bien de ce que la paie clôturée a réglé.
    paie.pourcentage(contrat, "PRIME", "earning", "10").await;
    let raison = json!({ "reason": "Prime oubliée" });
    let (statut, corps) = paie
        .poster(&format!("{chemin}/correct"), &paie.comptable, raison)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let correctif = uuid(&corps["id"]);
    paie.calculer(correctif).await;
    let ligne = &paie.lignes(correctif).await[0];
    assert_eq!(
        (&ligne["already_settled_minor"], &ligne["net_minor"]),
        (&json!(40_000), &json!(4_000))
    );
    assert_eq!(paie.voir(&chemin).await["status"], "closed");

    // La paie d'origine dit où en est son correctif, versement incomplet et clôture compris.
    let etat = async || paie.voir(&chemin).await["corrections"][0]["status"].clone();
    paie.approuver(correctif).await;
    paie.verser_sauf(correctif, &[uuid(&ligne["id"])]).await;
    assert_eq!(etat().await, "partially_paid");
    paie.verser_fiche(paie.fiches(correctif).await[0]).await;
    assert_eq!(etat().await, "paid");
    let (statut, corps) = cloturer(&paie, correctif, &paie.payeuse).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(etat().await, "closed");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_paie_ne_se_cloture_qu_une_fois_tous_ses_salaires_verses() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let (statut, corps) = cloturer(&paie, cycle, &paie.payeuse).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_RUN_STATUS")),
        "approuvée, pas versée"
    );
    let ligne = uuid(&paie.lignes(cycle).await[0]["id"]);
    paie.verser_sauf(cycle, &[ligne]).await;
    let (statut, corps) = cloturer(&paie, cycle, &paie.payeuse).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_HAS_UNPAID"))
    );
    let direct = sqlx::query(
        "UPDATE payroll_runs SET closed_at = now(), closed_by = created_by WHERE id = $1",
    )
    .bind(cycle)
    .execute(&paie.banc.admin)
    .await;
    assert!(direct.is_err(), "la base refuse aussi");
    paie.verser_fiche(paie.fiches(cycle).await[0]).await;
    let enseignant = paie.banc.compte("ENSEIGNANT").await;
    let (statut, _) = cloturer(&paie, cycle, &enseignant).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, corps) = cloturer(&paie, cycle, &paie.payeuse).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let closes = paie.voir(&format!("{CYCLES}?status=closed")).await;
    assert_eq!(
        (&closes["total"], &closes["items"][0]["id"]),
        (&json!(1), &json!(cycle))
    );

    // Une annulation complète reste possible, par un cycle inverse qu'un autre approuve.
    paie.annuler(cycle).await;
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(corps["status"], "cancelled");
    assert!(corps["closed_at"].is_string(), "la clôture reste lisible");
}
