//! Qui est payé par un cycle : employés écartés dès sa création (FR-HR-008), et somme
//! exceptionnelle motivée à une personne sans contrat ce mois-là (BR-PAY-02).

use axum::http::StatusCode;
use chrono::Months;
use serde_json::{Value, json};
use socle::banc::textes_du_pdf;
use uuid::Uuid;

use crate::outils::{CYCLES, Paie, codes, garder_apercu, montants_visibles, uuid};

const MOTIF: &str = "Surveillance des examens d'État";

fn somme(employe: Uuid, montant: i64) -> Value {
    json!({
        "inclusions": [{
            "employee_id": employe, "amount_minor": montant, "currency": "USD", "reason": MOTIF,
        }],
    })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_personne_sans_contrat_recoit_une_somme_motivee_et_sa_fiche_le_dit() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let vacataire = paie.employe("Mbuyi", "Benoît", None).await;
    let cycle = paie.cycle().await;
    let corps = paie.calculer(cycle).await;
    assert_eq!(codes(&corps, "blocking"), ["NO_CONTRACT"]);

    let corps = paie.calculer_avec(cycle, somme(vacataire, 12_500)).await;
    assert!(codes(&corps, "blocking").is_empty(), "{corps}");
    assert!(codes(&corps, "warning").contains(&"EXCEPTIONAL_PAYMENT".to_string()));
    let prevue = &corps["exceptional_payments"][0];
    assert_eq!(
        (
            &prevue["employee"]["id"],
            &prevue["reason"],
            &prevue["amount_minor"]
        ),
        (&json!(vacataire), &json!(MOTIF), &json!(12_500))
    );
    // Recalculer sans la citer ne la retire pas.
    let corps = paie.calculer(cycle).await;
    assert_eq!(
        corps["exceptional_payments"].as_array().map(Vec::len),
        Some(1)
    );
    let lignes = paie.lignes(cycle).await;
    let ligne = &lignes[1];
    assert_eq!(
        (
            &ligne["contract_id"],
            &ligne["net_minor"],
            &ligne["base_salary_minor"]
        ),
        (&Value::Null, &json!(12_500), &json!(0))
    );
    assert_eq!(ligne["lines"][0]["label"], "Versement exceptionnel");
    assert_eq!(ligne["lines"][0]["note"], MOTIF);

    // Qui approuve lit le motif, jamais la somme.
    let (_, vue) = paie
        .lire(&format!("{CYCLES}/{cycle}"), &paie.directeur)
        .await;
    assert_eq!(vue["exceptional_payments"][0]["reason"], MOTIF);
    assert_eq!(
        montants_visibles(&vue["exceptional_payments"]),
        Vec::<String>::new()
    );

    paie.approuver(cycle).await;
    paie.verser(cycle).await;
    let fiche = paie.fiches(cycle).await[1];
    let corps = paie
        .voir(&format!("/api/v1/payroll/payslips/{fiche}"))
        .await;
    assert_eq!(
        (&corps["format"], &corps["contract"]),
        (&json!("FDP-3"), &Value::Null)
    );
    let (_, _, octets) = paie
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/payroll/payslips/{fiche}/pdf"),
            Some(&paie.comptable),
            None,
            &[],
        )
        .await;
    garder_apercu("fiche-sans-contrat.pdf", &octets);
    let imprime = textes_du_pdf(&octets).join(" ");
    for attendu in [
        "Versement exceptionnel",
        MOTIF,
        "Aucun ce mois-là",
        "Somme convenue hors contrat",
    ] {
        assert!(
            imprime.contains(attendu),
            "« {attendu} » absent de {imprime}"
        );
    }
    // Approuvée, la somme ne change plus, même en base.
    let direct = sqlx::query("DELETE FROM payroll_run_inclusions WHERE payroll_run_id = $1")
        .bind(cycle)
        .execute(&paie.banc.admin)
        .await;
    assert!(direct.is_err());

    // Un correctif la reprend : rien n'est trop perçu, et seul un écart se verse.
    let raison = json!({ "reason": "Une journée de surveillance oubliée" });
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{cycle}/correct"),
            &paie.comptable,
            raison,
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let correctif = uuid(&corps["id"]);
    let corps = paie.calculer(correctif).await;
    assert_eq!(corps["employee_count"], 0, "aucun écart : {corps}");
    paie.calculer_avec(correctif, somme(vacataire, 15_000))
        .await;
    let ligne = &paie.lignes(correctif).await[0];
    assert_eq!(
        (
            &ligne["already_settled_minor"],
            &ligne["net_minor"],
            &ligne["overpaid_minor"]
        ),
        (&json!(12_500), &json!(2_500), &json!(0))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_somme_exceptionnelle_demande_un_motif_et_l_absence_de_contrat() {
    let paie = Paie::nouvelle().await;
    let (sous_contrat, _) = paie.salarie("Kabila", 40_000).await;
    let vacataire = paie.employe("Mbuyi", "Benoît", None).await;
    let cycle = paie.cycle().await;
    let chemin = format!("{CYCLES}/{cycle}/calculate");
    let essayer = async |corps: Value| paie.poster(&chemin, &paie.comptable, corps).await;
    let (statut, corps) = essayer(somme(sous_contrat, 10_000)).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("PAYROLL_HAS_CONTRACT")
        )
    );
    let mut sans_motif = somme(vacataire, 0);
    sans_motif["inclusions"][0]["reason"] = json!(" ");
    let (statut, corps) = essayer(sans_motif).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let details = corps["details"].to_string();
    assert!(
        details.contains("inclusions.0.reason") && details.contains("inclusions.0.amount_minor"),
        "{details}"
    );
    let (_, voisin) = paie.banc.autre_etablissement().await;
    let (statut, _) = essayer(somme(voisin.user_id, 10_000)).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "hors de l'école");

    // Écartée, puis payée : l'un remplace l'autre. Puis un contrat arrive : à corriger.
    let ecartee = json!({ "exclusions": [{ "employee_id": vacataire, "reason": "Bénévole" }] });
    let corps = paie.calculer_avec(cycle, ecartee).await;
    assert_eq!(corps["exclusions"].as_array().map(Vec::len), Some(1));
    let corps = paie.calculer_avec(cycle, somme(vacataire, 10_000)).await;
    assert_eq!(corps["exclusions"], json!([]));
    paie.contrat(vacataire, 30_000, "USD").await;
    let corps = paie.calculer(cycle).await;
    assert_eq!(codes(&corps, "blocking"), ["EXCEPTIONAL_WITH_CONTRACT"]);
    let retrait = json!({ "withdrawn_inclusions": [vacataire] });
    let corps = paie.calculer_avec(cycle, retrait).await;
    assert_eq!(corps["exceptional_payments"], json!([]));
    assert!(codes(&corps, "blocking").is_empty());
    assert_eq!(paie.lignes(cycle).await[1]["net_minor"], 30_000);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cycle_se_prepare_sans_les_employes_ecartes_chacun_avec_son_motif() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let (ecarte, _) = paie.salarie("Mbuyi", 60_000).await;
    let mut corps = paie.mois();
    corps["exclusions"] = json!([{ "employee_id": ecarte, "reason": " " }]);
    let (statut, refus) = paie.poster(CYCLES, &paie.comptable, corps.clone()).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        refus["details"].to_string().contains("exclusions.0.reason"),
        "{refus}"
    );
    corps["exclusions"][0]["reason"] = json!("Payé par la mission");
    let (statut, corps) = paie.poster(CYCLES, &paie.comptable, corps).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["exclusions"][0]["reason"], "Payé par la mission");
    let cycle = uuid(&corps["id"]);
    let corps = paie.calculer(cycle).await;
    assert_eq!(
        (&corps["employee_count"], &corps["excluded_count"]),
        (&json!(1), &json!(1))
    );
}

/// Le constat conseille d'écarter un employé suspendu : le suivre suffit à le faire taire.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_employe_suspendu_se_signale_puis_s_ecarte() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let (suspendu, _) = paie.salarie("Mbuyi", 60_000).await;
    sqlx::query("UPDATE employees SET status = 'suspended' WHERE id = $1")
        .bind(suspendu)
        .execute(&paie.banc.admin)
        .await
        .expect("suspension");
    let cycle = paie.cycle().await;
    let corps = paie.calculer(cycle).await;
    let constat = corps["findings"]
        .as_array()
        .expect("constats")
        .iter()
        .find(|constat| constat["code"] == "EMPLOYEE_SUSPENDED")
        .expect("constat");
    assert_eq!(
        (&constat["severity"], &constat["employee"]["id"]),
        (&json!("warning"), &json!(suspendu))
    );
    let ecarte = json!({ "employee_id": suspendu, "reason": "Suspendu sans solde" });
    let corps = paie
        .calculer_avec(cycle, json!({ "exclusions": [ecarte] }))
        .await;
    assert!(!codes(&corps, "warning").contains(&"EMPLOYEE_SUSPENDED".to_string()));
    assert_eq!(corps["employee_count"], 1);
}

/// Un second correctif part de ce que le premier a réglé : la somme qu'il a relevée, ou
/// ajoutée, ne redevient pas une dette.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_second_correctif_ne_reclame_pas_la_somme_qu_un_premier_a_versee() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let relevee = paie.employe("Mbuyi", "Benoît", None).await;
    let ecartee = paie.employe("Ngoy", "Henri", None).await;
    let cycle = paie.cycle().await;
    paie.calculer_avec(
        cycle,
        json!({ "exclusions": [{ "employee_id": ecartee, "reason": "Bénévole" }] }),
    )
    .await;
    paie.calculer_avec(cycle, somme(relevee, 12_500)).await;
    paie.approuver(cycle).await;
    paie.verser(cycle).await;
    let corriger = async || {
        let raison = json!({ "reason": "Une journée de surveillance oubliée" });
        let chemin = format!("{CYCLES}/{cycle}/correct");
        let (statut, corps) = paie.poster(&chemin, &paie.comptable, raison).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        uuid(&corps["id"])
    };
    let premier = corriger().await;
    paie.calculer_avec(premier, somme(relevee, 15_000)).await;
    paie.calculer_avec(premier, somme(ecartee, 8_000)).await;
    paie.approuver(premier).await;
    paie.verser(premier).await;

    let second = corriger().await;
    let corps = paie.calculer(second).await;
    assert_eq!(codes(&corps, "warning"), ["EMPTY_RUN"], "{corps}");
    assert_eq!(corps["employee_count"], 0, "tout est déjà réglé : {corps}");
    let mut sommes: Vec<i64> = corps["exceptional_payments"]
        .as_array()
        .expect("sommes")
        .iter()
        .filter_map(|somme| somme["amount_minor"].as_i64())
        .collect();
    sommes.sort_unstable();
    assert_eq!(sommes, [8_000, 15_000], "celles du premier correctif");
    assert_eq!(corps["exclusions"], json!([]), "payée, donc plus écartée");
}

/// BR-PAY-05 : le cycle vient de la comptable, la somme de la propriétaire ; elle ne
/// l'approuve pas elle-même.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn qui_ajoute_une_somme_exceptionnelle_ne_l_approuve_pas() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let vacataire = paie.employe("Mbuyi", "Benoît", None).await;
    let proprietaire = &paie.banc.directeur;
    let cycle = paie.cycle().await;
    let chemin = format!("{CYCLES}/{cycle}");
    let (statut, corps) = paie
        .poster(
            &format!("{chemin}/calculate"),
            proprietaire,
            somme(vacataire, 12_500),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let action = &corps["actions"]["approve"];
    assert_eq!(action["allowed"], false);
    assert!(
        action["reason"]
            .as_str()
            .is_some_and(|raison| raison.contains("somme exceptionnelle")),
        "dit avant le bouton : {action}"
    );
    let (statut, corps) = paie.approuver_par(cycle, proprietaire).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("SEPARATION_OF_DUTIES"))
    );
    // Une école de deux personnes n'est pas bloquée : l'auteur du cycle saisit la somme.
    paie.calculer_avec(cycle, somme(vacataire, 12_500)).await;
    let (statut, corps) = paie.approuver_par(cycle, proprietaire).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

/// Un solde se verse souvent après le départ : la personne se retrouve encore.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_personne_partie_se_retrouve_et_recoit_une_somme_exceptionnelle() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let partie = paie.employe("Mbuyi", "Benoît", None).await;
    let depart = paie.debut - Months::new(1);
    let debut = depart - Months::new(6);
    paie.contrat_date(partie, (debut, Some(depart)), 30_000, "USD", "ended")
        .await;
    sqlx::query("UPDATE employees SET status = 'terminated', end_date = $2 WHERE id = $1")
        .bind(partie)
        .bind(depart)
        .execute(&paie.banc.admin)
        .await
        .expect("départ");
    const RECHERCHE: &str = "/api/v1/payroll/employees?q=mbuyi";
    assert_eq!(paie.voir(RECHERCHE).await["total"], 0);
    let corps = paie.voir(&format!("{RECHERCHE}&include_left=true")).await;
    assert_eq!(
        (&corps["items"][0]["id"], &corps["items"][0]["status"]),
        (&json!(partie), &json!("terminated"))
    );
    let cycle = paie.cycle().await;
    let corps = paie.calculer_avec(cycle, somme(partie, 5_000)).await;
    assert!(codes(&corps, "blocking").is_empty(), "{corps}");
    paie.approuver(cycle).await;
    paie.verser(cycle).await;
    assert_eq!(paie.lignes(cycle).await[1]["net_minor"], 5_000);
}
