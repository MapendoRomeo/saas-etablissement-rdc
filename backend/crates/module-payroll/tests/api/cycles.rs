//! Préparation, calcul, approbation et versement (US-14-02 à US-14-05).

use axum::http::StatusCode;
use chrono::Days;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{CYCLES, Paie, codes, uuid};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cycle_va_du_calcul_au_versement_avec_trois_personnes() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let (_, second) = paie.salarie("Mbuyi", 60_000).await;
    paie.pourcentage(contrat, "PRIME", "earning", "10").await;
    let retenue = paie
        .rubrique(json!({
            "code": "RET", "name": "Retenue d'essai", "kind": "deduction", "base": "gross",
            "calculation_type": "percentage", "default_percentage": "5",
        }))
        .await;
    paie.rattacher(contrat, json!({ "component_id": retenue }))
        .await;
    paie.rattacher(second, json!({ "component_id": retenue }))
        .await;
    let avance = paie.avance(employe, 10_000).await;

    let cycle = paie.cycle().await;
    let corps = paie.calculer(cycle).await;
    assert_eq!(corps["status"], "calculated");
    assert_eq!(corps["employee_count"], 2);
    // Kabila : 400 + 40 − 22 − 100 = 318,00 ; Mbuyi : 600 − 30 = 570,00.
    assert_eq!(corps["total_net_base_minor"], 31_800 + 57_000);
    assert_eq!(corps["total_gross_base_minor"], 44_000 + 60_000);
    assert!(codes(&corps, "blocking").is_empty());
    assert!(codes(&corps, "warning").is_empty(), "{}", corps["findings"]);
    let lignes = paie.lignes(cycle).await;
    assert_eq!(lignes[0]["net_minor"], 31_800);
    let detail: Vec<(String, i64)> = lignes[0]["lines"]
        .as_array()
        .expect("rubriques")
        .iter()
        .map(|ligne| {
            (
                ligne["kind"].as_str().unwrap_or_default().to_string(),
                ligne["amount_minor"].as_i64().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        detail,
        [
            ("base".to_string(), 40_000),
            ("earning".to_string(), 4_000),
            ("deduction".to_string(), 2_200),
            ("advance".to_string(), 10_000)
        ]
    );
    let repartition = corps["breakdown"].as_array().expect("répartition");
    let retenues = repartition
        .iter()
        .find(|ligne| ligne["label"] == "Retenue d'essai")
        .expect("rubrique");
    assert_eq!(
        (&retenues["employee_count"], &retenues["amount_minor"]),
        (&json!(2), &json!(5_200))
    );

    assert_eq!(
        paie.reste(avance).await.0,
        10_000,
        "rien n'est imputé au calcul"
    );
    let corps = paie.approuver(cycle).await;
    assert_eq!(corps["status"], "approved");
    assert_eq!(paie.reste(avance).await.0, 10_000, "ni à l'approbation");
    let corps = paie.verser(cycle).await;
    assert_eq!(corps["status"], "paid");
    assert_eq!(corps["payment"]["reference"], "VIR-2026-0042");
    assert_eq!(corps["payment"]["base_amount_minor"], 88_800);
    assert_eq!(
        paie.reste(avance).await,
        (0, "repaid".into()),
        "au versement seulement"
    );

    let fiches = paie.lignes(cycle).await;
    assert!(
        fiches
            .iter()
            .all(|ligne| ligne["payslip"]["number"].is_string())
    );
    for (action, attendu) in [
        ("payroll.run_created", 1),
        ("payroll.run_calculated", 1),
        ("payroll.run_approved", 1),
        ("payroll.run_paid", 1),
    ] {
        assert_eq!(paie.banc.audits(action).await, attendu, "{action}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_mois_n_a_qu_un_cycle_et_la_periode_est_un_mois_civil() {
    let paie = Paie::nouvelle().await;
    let premier = paie.cycle().await;
    let (statut, corps) = paie.poster(CYCLES, &paie.comptable, paie.mois()).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_PERIOD_EXISTS"))
    );
    for (debut, fin) in [
        (paie.debut + Days::new(1), paie.fin),
        (paie.debut, paie.fin - Days::new(1)),
        (
            paie.debut + chrono::Months::new(6),
            paie.fin + chrono::Months::new(6),
        ),
    ] {
        let (statut, corps) = paie
            .poster(
                CYCLES,
                &paie.comptable,
                json!({ "period_start": debut, "period_end": fin }),
            )
            .await;
        assert_eq!(
            statut,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{debut} → {fin} : {corps}"
        );
    }

    // Annulé, le cycle libère le mois ; sa trace et son motif restent.
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{premier}/cancel"),
            &paie.comptable,
            json!({ "reason": "Créé par erreur" }),
        )
        .await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &json!("cancelled"))
    );
    assert_eq!(corps["cancel_reason"], "Créé par erreur");
    paie.cycle().await;
    let liste = paie.voir(CYCLES).await;
    assert_eq!(liste["total"], 2);
    let annules = paie.voir(&format!("{CYCLES}?status=cancelled")).await;
    assert_eq!(annules["total"], 1);
    assert_eq!(paie.banc.audits("payroll.run_cancelled").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_anomalies_nomment_l_employe_et_bloquent_l_approbation() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let (negatif, contrat) = paie.salarie("Mbuyi", 40_000).await;
    let fixe = paie
        .rubrique(json!({
            "code": "PRET", "name": "Remboursement de prêt", "kind": "deduction",
            "calculation_type": "fixed",
        }))
        .await;
    let ligne = paie
        .rattacher(
            contrat,
            json!({ "component_id": fixe, "amount_minor": 50_000 }),
        )
        .await;
    let sans_contrat = paie.employe("Ngoy", "Henri", None).await;

    let cycle = paie.cycle().await;
    let corps = paie.calculer(cycle).await;
    let mut bloquantes = codes(&corps, "blocking");
    bloquantes.sort();
    assert_eq!(bloquantes, ["NET_NEGATIVE", "NO_CONTRACT"]);
    let constat = corps["findings"]
        .as_array()
        .expect("constats")
        .iter()
        .find(|constat| constat["code"] == "NET_NEGATIVE")
        .expect("anomalie");
    assert_eq!(uuid(&constat["employee"]["id"]), negatif);
    assert_eq!(constat["employee"]["display_name"], "Mbuyi Essai");
    assert_eq!(constat["amounts"]["missing_minor"], 10_000);
    assert_eq!(
        corps["employee_count"], 1,
        "seules les paies justes sont enregistrées"
    );
    let (statut, corps) = paie.approuver_par(cycle, &paie.directeur).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("PAYROLL_HAS_ANOMALIES")
        )
    );

    // Une exclusion demande un motif ; la rubrique fautive se retire.
    let chemin = format!("{CYCLES}/{cycle}/calculate");
    let sans_motif = json!({ "exclusions": [{ "employee_id": sans_contrat, "reason": " " }] });
    let (statut, _) = paie.poster(&chemin, &paie.comptable, sans_motif).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let (statut, _) = paie
        .banc
        .appeler(
            "DELETE",
            &format!(
                "/api/v1/payroll/contracts/{contrat}/components/{}",
                ligne["id"].as_str().expect("id")
            ),
            &paie.comptable,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let corps = paie
        .calculer_avec(
            cycle,
            json!({ "exclusions": [{ "employee_id": sans_contrat, "reason": "Bénévole" }] }),
        )
        .await;
    assert!(
        codes(&corps, "blocking").is_empty(),
        "{}",
        corps["findings"]
    );
    assert_eq!(corps["exclusions"][0]["reason"], "Bénévole");
    assert_eq!(corps["employee_count"], 2);
    // L'exclusion tient tant qu'elle n'est pas retirée.
    assert_eq!(paie.calculer(cycle).await["excluded_count"], 1);
    paie.approuver(cycle).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cycle_sans_retenue_est_signale_sans_etre_complete() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    let corps = paie.calculer(cycle).await;
    assert_eq!(codes(&corps, "warning"), ["NO_DEDUCTION"]);
    assert_eq!(corps["total_net_base_minor"], 40_000, "aucun taux supposé");
    paie.approuver(cycle).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_rubrique_obligatoire_absente_et_un_prorata_sont_signales() {
    let paie = Paie::nouvelle().await;
    let employe = paie.employe("Kabila", "Aline", None).await;
    let embauche = paie.debut + Days::new(9);
    let contrat = paie
        .contrat_date(employe, (embauche, None), 40_000, "USD", "active")
        .await;
    paie.rubrique(json!({
        "code": "OBL", "name": "Caisse d'essai", "kind": "deduction",
        "calculation_type": "percentage", "default_percentage": "2", "mandatory": true,
    }))
    .await;
    let cycle = paie.cycle().await;
    let corps = paie.calculer(cycle).await;
    let mut avertissements = codes(&corps, "warning");
    avertissements.sort();
    assert_eq!(
        avertissements,
        ["MANDATORY_COMPONENT_MISSING", "NO_DEDUCTION", "PRORATED"]
    );
    let couverts = paie.jours() - 9;
    let attendu = (2 * 40_000 * couverts + paie.jours()) / (2 * paie.jours());
    let lignes = paie.lignes(cycle).await;
    assert_eq!(lignes[0]["base_salary_minor"], attendu);
    assert_eq!(lignes[0]["days_covered"], couverts);
    assert!(
        lignes[0]["lines"][0]["note"]
            .as_str()
            .is_some_and(|note| note.starts_with(&format!("{couverts} jours sur"))),
        "le prorata est justifié : {}",
        lignes[0]["lines"][0]
    );
    assert_eq!(uuid(&lignes[0]["contract_id"]), contrat);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_revision_salariale_en_vigueur_est_payee() {
    let paie = Paie::nouvelle().await;
    let (_, contrat) = paie.salarie("Kabila", 40_000).await;
    for (effet, salaire) in [
        (paie.debut - Days::new(40), 45_000_i64),
        (paie.fin + Days::new(1), 90_000),
    ] {
        sqlx::query(
            "INSERT INTO salary_revisions
                 (id, tenant_id, contract_id, effective_date, base_salary_minor, currency, reason,
                  approved_by)
             VALUES ($1, $2, $3, $4, $5, 'USD', 'Révision', $6)",
        )
        .bind(Uuid::now_v7())
        .bind(paie.banc.tenant)
        .bind(contrat)
        .bind(effet)
        .bind(salaire)
        .bind(paie.directeur.user_id)
        .execute(&paie.banc.admin)
        .await
        .expect("révision");
    }
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    assert_eq!(paie.lignes(cycle).await[0]["net_minor"], 45_000);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_employe_est_paye_dans_la_devise_de_son_contrat_au_taux_fige() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let francs = paie.employe("Mbuyi", "Benoît", None).await;
    paie.contrat(francs, 1_000_000, "CDF").await;
    let cycle = paie.cycle().await;
    let chemin = format!("{CYCLES}/{cycle}/calculate");
    let (statut, corps) = paie.poster(&chemin, &paie.comptable, json!({})).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("EXCHANGE_RATE_REQUIRED")
        )
    );

    let taux = paie.taux("2850").await;
    let corps = paie.calculer(cycle).await;
    assert_eq!(uuid(&corps["exchange_rate"]["id"]), taux);
    let lignes = paie.lignes(cycle).await;
    assert_eq!(
        (&lignes[1]["currency"], &lignes[1]["net_minor"]),
        (&json!("CDF"), &json!(1_000_000))
    );
    // 1 000 000 / 2 850 = 350,877… dollars → 350,88.
    assert_eq!(lignes[1]["base_net_minor"], 35_088);
    assert_eq!(corps["total_net_base_minor"], 40_000 + 35_088);
    let devises: Vec<&Value> = corps["totals"]
        .as_array()
        .expect("totaux")
        .iter()
        .map(|total| &total["currency"])
        .collect();
    assert_eq!(devises, ["CDF", "USD"], "jamais additionnées sans taux");
    let statut: String = sqlx::query_scalar("SELECT status FROM exchange_rates WHERE id = $1")
        .bind(taux)
        .fetch_one(&paie.banc.admin)
        .await
        .expect("taux");
    assert_eq!(statut, "locked");

    // Un nouveau taux ne change pas un cycle déjà calculé puis approuvé.
    paie.taux("3000").await;
    paie.approuver(cycle).await;
    assert_eq!(paie.lignes(cycle).await[1]["base_net_minor"], 35_088);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_calcul_depasse_est_refuse_a_l_approbation() {
    let paie = Paie::nouvelle().await;
    let (_, contrat) = paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.pourcentage(contrat, "RET", "deduction", "5").await;
    let (statut, corps) = paie.approuver_par(cycle, &paie.directeur).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_OUTDATED"))
    );

    let ancienne = paie.version(cycle).await;
    paie.calculer(cycle).await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/approve"),
            &paie.directeur,
            json!({ "version": ancienne }),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("VERSION_CONFLICT"))
    );
    let corps = paie.approuver(cycle).await;
    assert_eq!(corps["status"], "approved");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn createur_approbateur_et_payeur_sont_distincts() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let proprietaire = &paie.banc.directeur;
    let (_, corps) = paie.poster(CYCLES, proprietaire, paie.mois()).await;
    let cycle = uuid(&corps["id"]);
    let corps = paie.calculer(cycle).await;
    assert_eq!(
        corps["actions"]["approve"]["visible"], false,
        "la comptable n'approuve pas"
    );
    let (_, corps) = paie.lire(&format!("{CYCLES}/{cycle}"), proprietaire).await;
    assert_eq!(corps["actions"]["approve"]["allowed"], false);
    assert!(
        corps["actions"]["approve"]["reason"].is_string(),
        "expliqué avant le bouton"
    );

    let separation = (StatusCode::CONFLICT, json!("SEPARATION_OF_DUTIES"));
    let (statut, corps) = paie.approuver_par(cycle, proprietaire).await;
    assert_eq!((statut, corps["code"].clone()), separation);
    // Un second propriétaire approuve : il ne peut ensuite pas verser.
    let approbateur = paie.banc.compte("PROMOTEUR").await;
    let (statut, corps) = paie.approuver_par(cycle, &approbateur).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    for compte in [&approbateur, proprietaire] {
        let cle = Uuid::now_v7().to_string();
        let (statut, corps) = paie.verser_par(cycle, compte, &cle).await;
        assert_eq!((statut, corps["code"].clone()), separation);
    }
    paie.verser(cycle).await;

    // La base refuse aussi, si l'API était contournée.
    let direct = sqlx::query(
        "INSERT INTO payroll_runs
             (id, tenant_id, period_label, period_start, period_end, base_currency, status,
              created_by, approved_by, paid_by)
         VALUES ($1, $2, 'x', $3, $4, 'USD', 'paid', $5, $6, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(paie.banc.tenant)
    .bind(paie.debut - chrono::Months::new(3))
    .bind(paie.debut - chrono::Months::new(2))
    .bind(proprietaire.user_id)
    .bind(approbateur.user_id)
    .execute(&paie.banc.admin)
    .await;
    assert!(direct.is_err_and(|err| err.to_string().contains("payroll_runs_payeur_check")));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn approuver_sa_propre_paie_demande_une_exception_motivee() {
    let paie = Paie::nouvelle().await;
    let direction = paie
        .employe("Kalala", "Grâce", Some(paie.directeur.user_id))
        .await;
    paie.contrat(direction, 60_000, "USD").await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let (statut, corps) = paie.approuver_par(cycle, &paie.directeur).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("PAYROLL_APPROVER_BENEFICIARY")
        )
    );
    let motif = "Seule personne habilitée dans l'établissement";
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/approve"),
            &paie.directeur,
            json!({ "version": paie.version(cycle).await, "exception_reason": motif }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["approval_exception_reason"], motif);
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'payroll.run_approved'",
    )
    .bind(paie.banc.tenant)
    .fetch_one(&paie.banc.admin)
    .await
    .expect("audit");
    assert_eq!(trace["exception_reason"], motif);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_versement_est_unique_meme_en_concurrence_et_se_rejoue_sans_doublon() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let (statut, corps) = paie
        .verser_par(cycle, &paie.payeuse, &Uuid::now_v7().to_string())
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_RUN_STATUS"))
    );
    paie.approuver(cycle).await;

    let corps = paie.versement(cycle).await;
    let (sans_cle, _) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/pay"),
            &paie.payeuse,
            corps.clone(),
        )
        .await;
    assert_eq!(sans_cle, StatusCode::BAD_REQUEST);
    let (cle, autre) = (Uuid::now_v7().to_string(), Uuid::now_v7().to_string());
    let ((a, corps_a), (b, corps_b), (c, corps_c)) = tokio::join!(
        paie.verser_avec(cycle, &paie.payeuse, corps.clone(), &cle),
        paie.verser_avec(cycle, &paie.payeuse, corps.clone(), &cle),
        paie.verser_avec(cycle, &paie.payeuse, corps.clone(), &autre),
    );
    let mut statuts = [a, b, c].map(|statut| statut.as_u16());
    statuts.sort_unstable();
    // Selon l'ordre d'arrivée : la clé répétée rejoue la même réponse, l'autre
    // clé est refusée ; ou l'autre clé gagne et les deux premières sont refusées.
    assert!(
        statuts == [200, 200, 409] || statuts == [200, 409, 409],
        "{statuts:?} : {corps_a} {corps_b} {corps_c}"
    );
    let (versements, fiches): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM payroll_payments WHERE payroll_run_id = $1),
                (SELECT count(*) FROM payslips f JOIN payroll_items i ON i.id = f.payroll_item_id
                  WHERE i.payroll_run_id = $1)",
    )
    .bind(cycle)
    .fetch_one(&paie.banc.admin)
    .await
    .expect("décompte");
    assert_eq!((versements, fiches), (1, 1));
    assert_eq!(
        paie.reste(avance).await,
        (0, "repaid".into()),
        "imputée une seule fois"
    );
    assert_eq!(paie.banc.audits("payroll.run_paid").await, 1);

    let gagnante = if a == StatusCode::OK { &cle } else { &autre };
    let (statut, rejouee) = paie
        .verser_avec(cycle, &paie.payeuse, corps.clone(), gagnante)
        .await;
    assert_eq!(
        (statut, &rejouee["status"]),
        (StatusCode::OK, &json!("paid"))
    );
    let mut change = corps;
    change["reference"] = json!("AUTRE-REF");
    let (statut, corps) = paie
        .verser_avec(cycle, &paie.payeuse, change, gagnante)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("IDEMPOTENCY_KEY_REUSED"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_informations_de_versement_sont_controlees() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let corps = json!({
        "version": paie.version(cycle).await, "payment_method_id": Uuid::now_v7(),
        "reference": "", "payment_date": paie.debut - Days::new(1),
        "document_id": Uuid::now_v7(),
    });
    let cle = Uuid::now_v7().to_string();
    let (statut, corps) = paie.verser_avec(cycle, &paie.payeuse, corps, &cle).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let details = corps["details"].to_string();
    for champ in [
        "payment_method_id",
        "reference",
        "payment_date",
        "document_id",
    ] {
        assert!(details.contains(champ), "{champ} absent de {details}");
    }
    // Un refus libère la clé : la même sert à la saisie corrigée.
    let (statut, corps) = paie.verser_par(cycle, &paie.payeuse, &cle).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_avance_modifiee_apres_l_approbation_arrete_tout_le_versement() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    sqlx::query("UPDATE employee_advances SET remaining_minor = 1000 WHERE id = $1")
        .bind(avance)
        .execute(&paie.banc.admin)
        .await
        .expect("avance modifiée");
    let (statut, corps) = paie
        .verser_par(cycle, &paie.payeuse, &Uuid::now_v7().to_string())
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_ADVANCE_CHANGED"))
    );
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(
        (&corps["status"], &corps["payment"]),
        (&json!("approved"), &Value::Null)
    );
    assert!(
        paie.lignes(cycle).await[0]["payslip"].is_null(),
        "aucune fiche émise"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cycle_approuve_est_immuable_et_s_annule_seulement_par_l_approbateur() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/calculate"),
            &paie.comptable,
            json!({}),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_RUN_STATUS"))
    );
    for sql in [
        "UPDATE payroll_runs SET total_net_base_minor = 1 WHERE id = $1",
        "UPDATE payroll_runs SET status = 'calculated' WHERE id = $1",
        "UPDATE payroll_items SET net_minor = 1, gross_minor = 1 WHERE payroll_run_id = $1",
        "DELETE FROM payroll_item_details WHERE payroll_item_id IN
             (SELECT id FROM payroll_items WHERE payroll_run_id = $1)",
    ] {
        let resultat = sqlx::query(sql).bind(cycle).execute(&paie.banc.admin).await;
        assert!(
            resultat.is_err_and(|err| err.to_string().contains("immuable")),
            "accepté : {sql}"
        );
    }

    let chemin = format!("{CYCLES}/{cycle}/cancel");
    let motif = json!({ "reason": "Prime oubliée" });
    let (statut, _) = paie.poster(&chemin, &paie.comptable, motif.clone()).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, corps) = paie.poster(&chemin, &paie.directeur, motif.clone()).await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &json!("cancelled"))
    );

    let verse = paie.cycle_verse().await;
    let (statut, corps) = paie
        .poster(&format!("{CYCLES}/{verse}/cancel"), &paie.directeur, motif)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_ALREADY_PAID"))
    );
}
