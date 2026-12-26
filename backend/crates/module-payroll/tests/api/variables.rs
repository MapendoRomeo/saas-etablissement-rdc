//! Absences non payées et quantités du mois, reprises par la paie (US-14-02).

use axum::http::StatusCode;
use chrono::{Days, Months};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{
    CYCLES, Paie, RUBRIQUES, VARIABLES, codes, garder_apercu, montants_visibles, uuid,
};

/// Heures à 5,00 USD.
async fn heures(paie: &Paie) -> Uuid {
    paie.rubrique(json!({
        "code": "HSUP", "name": "Heures supplémentaires", "kind": "earning",
        "calculation_type": "per_unit", "default_amount_minor": 500, "currency": "USD",
        "unit_label": "heure",
    }))
    .await
}

async fn modifier(paie: &Paie, ligne: &Value, quantite: &str) -> (StatusCode, Value) {
    paie.banc
        .appeler(
            "PUT",
            &format!("{VARIABLES}/{}", uuid(&ligne["id"])),
            &paie.comptable,
            Some(json!({ "quantity": quantite, "version": ligne["version"] })),
        )
        .await
}

async fn retirer(paie: &Paie, ligne: &Value) -> (StatusCode, Value) {
    let chemin = format!(
        "{VARIABLES}/{}?version={}",
        uuid(&ligne["id"]),
        ligne["version"]
    );
    paie.banc
        .appeler("DELETE", &chemin, &paie.comptable, None)
        .await
}

async fn du_mois(paie: &Paie) -> Vec<Value> {
    let corps = paie
        .voir(&format!("{VARIABLES}?month={}", paie.mois_saisi()))
        .await;
    corps["items"].as_array().expect("lignes").clone()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_absences_et_les_heures_du_mois_sont_reprises_jusqu_a_la_fiche() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    paie.salarie("Mbuyi", 60_000).await;
    let retenue = paie
        .rubrique(json!({
            "code": "RET", "name": "Retenue d'essai", "kind": "deduction", "base": "gross",
            "calculation_type": "percentage", "default_percentage": "5",
        }))
        .await;
    paie.rattacher(contrat, json!({ "component_id": retenue }))
        .await;
    let rubrique = heures(&paie).await;
    paie.saisir(json!({ "employee_id": employe, "kind": "absence", "quantity": "1.5" }))
        .await;
    paie.saisir(json!({
        "employee_id": employe, "kind": "absence", "quantity": 0.5, "reason": "Convocation",
    }))
    .await;
    let saisie = paie
        .saisir(json!({
            "employee_id": employe, "kind": "quantity", "component_id": rubrique, "quantity": 6,
            "reason": "  Surveillance   des examens ",
        }))
        .await;
    assert_eq!(saisie["employee"]["display_name"], "Kabila Essai");
    assert_eq!(saisie["month"], json!(paie.mois_saisi()));
    assert_eq!(
        saisie["component"],
        json!({ "id": rubrique, "name": "Heures supplémentaires", "unit_label": "heure" })
    );
    assert_eq!(
        (&saisie["quantity"], &saisie["reason"], &saisie["locked"]),
        (
            &json!("6"),
            &json!("Surveillance des examens"),
            &json!(false)
        )
    );

    let mut creation = paie.mois();
    creation["working_days"] = json!("26");
    let (statut, corps) = paie.poster(CYCLES, &paie.comptable, creation).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["working_days"], "26");
    let cycle = uuid(&corps["id"]);
    let corps = paie.calculer(cycle).await;
    assert!(
        codes(&corps, "blocking").is_empty(),
        "{}",
        corps["findings"]
    );
    // 400,00 − 2 jours sur 26 (30,77) + 6 × 5,00 = 399,23 ; 5 % = 19,96.
    let ligne = &paie.lignes(cycle).await[0];
    assert_eq!(
        (
            &ligne["base_salary_minor"],
            &ligne["gross_minor"],
            &ligne["deductions_minor"],
            &ligne["net_minor"]
        ),
        (
            &json!(40_000),
            &json!(39_923),
            &json!(1_996),
            &json!(37_927)
        )
    );
    let details: Vec<Value> = ligne["lines"]
        .as_array()
        .expect("rubriques")
        .iter()
        .map(|l| json!([l["kind"], l["label"], l["quantity"], l["amount_minor"]]))
        .collect();
    assert_eq!(
        details,
        [
            json!(["base", "Salaire de base", null, 40_000]),
            json!(["absence", "Absences non payées", "2", 3_077]),
            json!(["earning", "Heures supplémentaires", "6", 3_000]),
            json!(["deduction", "Retenue d'essai", null, 1_996]),
        ]
    );
    assert_eq!(ligne["lines"][2]["note"], "Surveillance des examens");
    let natures: Vec<&Value> = corps["breakdown"]
        .as_array()
        .expect("répartition")
        .iter()
        .map(|poste| &poste["kind"])
        .collect();
    assert_eq!(natures, ["base", "absence", "earning", "deduction"]);

    // La direction approuve en voyant les jours et les heures, sans les montants.
    let (_, lignes) = paie
        .lire(&format!("{CYCLES}/{cycle}/items"), &paie.directeur)
        .await;
    assert_eq!(lignes["items"][0]["lines"][1]["quantity"], "2");
    assert_eq!(montants_visibles(&lignes), Vec::<String>::new());

    paie.approuver(cycle).await;
    paie.verser(cycle).await;
    let fiche = uuid(&paie.lignes(cycle).await[0]["payslip"]["id"]);
    let chemin = format!("/api/v1/payroll/payslips/{fiche}");
    let instantane = paie.voir(&chemin).await;
    assert_eq!(instantane["lines"][1]["label"], "Absences non payées");
    assert_eq!(instantane["lines"][1]["quantity"], "2");
    assert_eq!(instantane["totals"]["gross_minor"], 39_923);
    let (statut, _, octets) = paie
        .banc
        .appeler_brut(
            "GET",
            &format!("{chemin}/pdf"),
            Some(&paie.comptable),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert!(octets.starts_with(b"%PDF-"));
    garder_apercu("fiche-absences.pdf", &octets);
    assert_eq!(paie.banc.audits("payroll.variable_saved").await, 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_absence_attend_les_jours_de_travail_saisis_par_l_ecole() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    paie.salarie("Mbuyi", 60_000).await;
    paie.saisir(json!({ "employee_id": employe, "kind": "absence", "quantity": 1 }))
        .await;
    let cycle = paie.cycle().await;
    let corps = paie.calculer(cycle).await;
    assert_eq!(codes(&corps, "blocking"), ["WORKING_DAYS_REQUIRED"]);
    let constat = corps["findings"]
        .as_array()
        .expect("constats")
        .iter()
        .find(|constat| constat["code"] == "WORKING_DAYS_REQUIRED")
        .expect("anomalie");
    assert_eq!(uuid(&constat["employee"]["id"]), employe);
    assert_eq!(corps["working_days"], Value::Null);
    let (statut, corps) = paie.approuver_par(cycle, &paie.directeur).await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("PAYROLL_HAS_ANOMALIES")
        )
    );

    let chemin = format!("{CYCLES}/{cycle}/calculate");
    for jours in ["0", "32", "25.555"] {
        let (statut, corps) = paie
            .poster(&chemin, &paie.comptable, json!({ "working_days": jours }))
            .await;
        assert_eq!(
            statut,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{jours} : {corps}"
        );
        assert!(corps["details"].to_string().contains("working_days :"));
    }
    let corps = paie
        .calculer_avec(cycle, json!({ "working_days": "25" }))
        .await;
    assert!(codes(&corps, "blocking").is_empty());
    assert_eq!(corps["working_days"], "25");
    assert_eq!(paie.lignes(cycle).await[0]["net_minor"], 38_400);
    // Corrigés, puis conservés par les calculs suivants.
    paie.calculer_avec(cycle, json!({ "working_days": 20 }))
        .await;
    assert_eq!(paie.calculer(cycle).await["working_days"], "20");
    assert_eq!(paie.lignes(cycle).await[0]["net_minor"], 38_000);

    paie.approuver(cycle).await;
    let (statut, corps) = paie
        .poster(&chemin, &paie.comptable, json!({ "working_days": 26 }))
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_RUN_STATUS"))
    );
    let direct = sqlx::query("UPDATE payroll_runs SET working_days = 26 WHERE id = $1")
        .bind(cycle)
        .execute(&paie.banc.admin)
        .await;
    assert!(direct.is_err_and(|err| err.to_string().contains("immuable")));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ligne_reprise_par_une_paie_approuvee_est_figee_et_un_cycle_annule_la_libere() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let rubrique = heures(&paie).await;
    let saisie = json!({ "employee_id": employe, "kind": "quantity", "component_id": rubrique, "quantity": 6 });
    paie.saisir(saisie).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    assert_eq!(
        du_mois(&paie).await[0]["locked"],
        false,
        "calculer ne fige rien"
    );
    paie.approuver(cycle).await;

    let figee = du_mois(&paie).await.remove(0);
    assert_eq!(figee["locked"], true);
    for (statut, corps) in [
        modifier(&paie, &figee, "8").await,
        retirer(&paie, &figee).await,
    ] {
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &json!("PAYROLL_VARIABLE_LOCKED"))
        );
    }
    let (statut, corps) = paie
        .saisie(json!({
            "employee_id": employe, "kind": "absence", "quantity": 1,
        }))
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_RUN_STATUS")),
        "la paie approuvée ne la verrait pas"
    );
    for sql in [
        "UPDATE payroll_variables SET quantity = 60 WHERE payroll_run_id = $1",
        "DELETE FROM payroll_variables WHERE payroll_run_id = $1",
    ] {
        let direct = sqlx::query(sql).bind(cycle).execute(&paie.banc.admin).await;
        assert!(
            direct.is_err_and(|err| err.to_string().contains("immuable")),
            "accepté : {sql}"
        );
    }

    let inverse = paie.demander_annulation(cycle).await;
    assert_eq!(du_mois(&paie).await[0]["locked"], true, "pas à la demande");
    paie.approuver(inverse).await;
    let libre = du_mois(&paie).await.remove(0);
    assert_eq!(libre["locked"], false);
    let (statut, corps) = modifier(&paie, &libre, "8").await;
    assert_eq!(
        (statut, &corps["quantity"]),
        (StatusCode::OK, &json!("8")),
        "{corps}"
    );
    // Payée au nouveau cycle, elle ne change plus du tout.
    let cycle = paie.cycle_verse().await;
    assert_eq!(paie.lignes(cycle).await[0]["net_minor"], 44_000);
    let payee = du_mois(&paie).await.remove(0);
    let (statut, _) = retirer(&paie, &payee).await;
    assert_eq!(statut, StatusCode::CONFLICT);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_absence_ou_des_heures_changees_apres_le_calcul_periment_l_approbation() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let rubrique = heures(&paie).await;
    let heures = paie
        .saisir(json!({
            "employee_id": employe, "kind": "quantity", "component_id": rubrique, "quantity": 6,
        }))
        .await;
    let cycle = paie.cycle().await;
    paie.calculer_avec(cycle, json!({ "working_days": 26 }))
        .await;
    let perime = async || {
        let (statut, corps) = paie.approuver_par(cycle, &paie.directeur).await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &json!("PAYROLL_OUTDATED"))
        );
        paie.calculer(cycle).await;
    };
    let (statut, heures) = modifier(&paie, &heures, "7").await;
    assert_eq!(statut, StatusCode::OK, "{heures}");
    perime().await;
    // Le motif est imprimé sur la fiche : corrigé, c'est lui qui doit y paraître.
    let (statut, heures) = paie
        .banc
        .appeler(
            "PUT",
            &format!("{VARIABLES}/{}", uuid(&heures["id"])),
            &paie.comptable,
            Some(json!({ "quantity": "7", "reason": "Examens", "version": heures["version"] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{heures}");
    perime().await;
    assert_eq!(paie.lignes(cycle).await[0]["lines"][1]["note"], "Examens");
    let absence = paie
        .saisir(json!({ "employee_id": employe, "kind": "absence", "quantity": 1 }))
        .await;
    perime().await;
    let (statut, _) = retirer(&paie, &heures).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    perime().await;
    // Plafonnée au salaire, la retenue ne bouge plus ; les jours, si.
    let (_, absence) = modifier(&paie, &absence, "27").await;
    paie.calculer(cycle).await;
    modifier(&paie, &absence, "28").await;
    perime().await;
    let (_, corps) = paie.approuver_par(cycle, &paie.directeur).await;
    assert_eq!(corps["status"], "approved", "{corps}");
    assert_eq!(paie.banc.audits("payroll.variable_deleted").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_approbation_et_une_saisie_simultanees_ne_se_croisent_pas() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let rubrique = heures(&paie).await;
    let ligne = paie
        .saisir(json!({
            "employee_id": employe, "kind": "quantity", "component_id": rubrique, "quantity": 6,
        }))
        .await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let ((approbation, a), (saisie, b)) = tokio::join!(
        paie.approuver_par(cycle, &paie.directeur),
        modifier(&paie, &ligne, "60"),
    );
    let paye = &paie.lignes(cycle).await[0]["net_minor"];
    match (approbation, saisie) {
        // Approuvée d'abord : la ligne est figée à six heures.
        (StatusCode::OK, StatusCode::CONFLICT) => {
            assert_eq!(b["code"], "PAYROLL_VARIABLE_LOCKED");
            assert_eq!(paye, &json!(43_000));
        }
        // Modifiée d'abord : le calcul est périmé, rien n'est approuvé.
        (StatusCode::CONFLICT, StatusCode::OK) => assert_eq!(a["code"], "PAYROLL_OUTDATED"),
        autre => panic!("{autre:?} : {a} {b}"),
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_heures_d_un_employe_ecarte_sont_signalees_et_restent_libres() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let (ecarte, _) = paie.salarie("Mbuyi", 60_000).await;
    let ligne = paie
        .saisir(json!({ "employee_id": ecarte, "kind": "absence", "quantity": 2 }))
        .await;
    let cycle = paie.cycle().await;
    let corps = paie
        .calculer_avec(
            cycle,
            json!({ "exclusions": [{ "employee_id": ecarte, "reason": "Contrat contesté" }] }),
        )
        .await;
    assert!(
        codes(&corps, "blocking").is_empty(),
        "aucune absence à retenir : les jours de travail ne sont pas exigés"
    );
    let constat = corps["findings"]
        .as_array()
        .expect("constats")
        .iter()
        .find(|constat| constat["code"] == "VARIABLE_WITHOUT_PAY")
        .expect("signalement");
    assert_eq!(constat["severity"], "warning");
    assert_eq!(constat["employee"]["display_name"], "Mbuyi Essai");
    paie.approuver(cycle).await;
    paie.verser(cycle).await;
    let (statut, corps) = modifier(&paie, &ligne, "3").await;
    assert_eq!(
        (statut, &corps["locked"]),
        (StatusCode::OK, &json!(false)),
        "{corps}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_correctif_reprend_les_oublis_sans_appliquer_un_nouveau_prix_aux_heures_payees() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let (absente, _) = paie.salarie("Mbuyi", 60_000).await;
    let rubrique = heures(&paie).await;
    let six = json!({
        "employee_id": employe, "kind": "quantity", "component_id": rubrique, "quantity": 6,
    });
    paie.saisir(six.clone()).await;
    let origine = paie.cycle_verse().await;
    assert_eq!(paie.lignes(origine).await[0]["net_minor"], 43_000);

    let (statut, corps) = paie
        .banc
        .appeler(
            "PUT",
            &format!("{RUBRIQUES}/{rubrique}"),
            &paie.comptable,
            Some(json!({
                "code": "HSUP", "name": "Heures supplémentaires", "kind": "earning",
                "calculation_type": "per_unit", "default_amount_minor": 600, "currency": "USD",
                "unit_label": "heure", "version": 1,
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // Deux heures et une absence oubliées, saisies après le versement.
    let mut deux = six;
    deux["quantity"] = json!(2);
    paie.saisir(deux).await;
    paie.saisir(json!({ "employee_id": absente, "kind": "absence", "quantity": 1 }))
        .await;
    let (statut, corps) = paie
        .poster(
            &format!("{CYCLES}/{origine}/correct"),
            &paie.comptable,
            json!({ "reason": "Heures et absence oubliées" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let correctif = uuid(&corps["id"]);
    paie.calculer_avec(correctif, json!({ "working_days": 25 }))
        .await;
    let lignes = paie.lignes(correctif).await;
    // 6 × 5,00 déjà payées, 2 × 6,00 à verser.
    assert_eq!(
        (&lignes[0]["gross_minor"], &lignes[0]["net_minor"]),
        (&json!(44_200), &json!(1_200))
    );
    assert_eq!(lignes[1]["overpaid_minor"], 2_400, "600,00 / 25");
    paie.approuver(correctif).await;
    paie.verser(correctif).await;
    assert!(
        du_mois(&paie)
            .await
            .iter()
            .all(|ligne| ligne["locked"] == true)
    );
    // Un second correctif part de là : aucun écart, malgré le nouveau prix.
    let (_, corps) = paie
        .poster(
            &format!("{CYCLES}/{origine}/correct"),
            &paie.comptable,
            json!({ "reason": "Vérification" }),
        )
        .await;
    assert_eq!(corps["working_days"], "25", "ceux du dernier cycle versé");
    let second = uuid(&corps["id"]);
    let corps = paie.calculer(second).await;
    assert_eq!(codes(&corps, "warning"), ["EMPTY_RUN"]);
    let corps = paie
        .calculer_avec(
            second,
            json!({ "exclusions": [{ "employee_id": employe, "reason": "Rien à revoir" }] }),
        )
        .await;
    assert_eq!(
        codes(&corps, "warning"),
        ["EMPTY_RUN"],
        "ses heures sont déjà payées : elles n'attendent rien de ce correctif"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn annuler_une_paie_versee_joint_ses_heures_a_celles_saisies_depuis() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let rubrique = heures(&paie).await;
    let saisie = |quantite: i64, motif: &str| {
        json!({
            "employee_id": employe, "kind": "quantity", "component_id": rubrique,
            "quantity": quantite, "reason": motif,
        })
    };
    paie.saisir(saisie(6, "Surveillance des examens")).await;
    let cycle = paie.cycle_verse().await;
    // Oubliées, elles attendaient un correctif ; l'école préfère tout refaire.
    paie.saisir(saisie(2, "Réunion des parents")).await;
    paie.annuler(cycle).await;

    let lignes = du_mois(&paie).await;
    assert_eq!(lignes.len(), 1, "une ligne libre par rubrique : {lignes:?}");
    assert_eq!(
        (
            &lignes[0]["quantity"],
            &lignes[0]["reason"],
            &lignes[0]["locked"]
        ),
        (
            &json!("8"),
            &json!("Surveillance des examens ; Réunion des parents"),
            &json!(false)
        )
    );
    assert_eq!(
        paie.banc.audits("payroll.variable_saved").await,
        3,
        "la nouvelle quantité est tracée"
    );
    let nouveau = paie.cycle().await;
    paie.calculer(nouveau).await;
    // 400,00 et 8 × 5,00.
    assert_eq!(paie.lignes(nouveau).await[0]["gross_minor"], 44_000);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_saisies_impossibles_a_payer_sont_refusees_a_la_saisie() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let francs = paie.employe("Mbuyi", "Benoît", None).await;
    paie.contrat(francs, 900_000, "CDF").await;
    let sans_contrat = paie.employe("Ngoy", "Henri", None).await;
    let rubrique = heures(&paie).await;
    let fixe = paie
        .rubrique(json!({
            "code": "TRANSP", "name": "Transport", "kind": "earning",
            "calculation_type": "fixed", "default_amount_minor": 3_000, "currency": "USD",
        }))
        .await;
    let futur = (paie.fin + Months::new(3)).format("%Y-%m").to_string();
    let invalide = "VALIDATION_ERROR";
    for (corps, code, champ) in [
        (
            json!({ "kind": "absence", "quantity": 0 }),
            invalide,
            "quantity",
        ),
        (
            json!({ "kind": "absence", "quantity": 32 }),
            invalide,
            "quantity",
        ),
        (
            json!({ "kind": "absence", "quantity": "0.255" }),
            invalide,
            "quantity",
        ),
        (
            json!({ "kind": "absence", "quantity": 1, "component_id": rubrique }),
            invalide,
            "component_id",
        ),
        (
            json!({ "kind": "quantity", "quantity": 1 }),
            invalide,
            "component_id",
        ),
        (
            json!({ "kind": "quantity", "quantity": 1, "component_id": fixe }),
            invalide,
            "component_id",
        ),
        (
            json!({ "kind": "quantity", "quantity": 1, "component_id": Uuid::now_v7() }),
            invalide,
            "component_id",
        ),
        (
            json!({ "kind": "quantity", "quantity": 10_001, "component_id": rubrique }),
            invalide,
            "quantity",
        ),
        (json!({ "kind": "retard", "quantity": 1 }), invalide, "kind"),
        (
            json!({ "kind": "absence", "quantity": 1, "month": futur }),
            invalide,
            "month",
        ),
        (
            json!({ "kind": "absence", "quantity": 1, "month": "décembre" }),
            invalide,
            "month",
        ),
        (
            json!({ "kind": "absence", "quantity": 1, "employee_id": Uuid::now_v7() }),
            invalide,
            "employee_id",
        ),
        (
            json!({ "kind": "absence", "quantity": 1, "employee_id": sans_contrat }),
            "NO_ACTIVE_CONTRACT",
            "employee_id",
        ),
        (
            json!({ "kind": "quantity", "quantity": 1, "component_id": rubrique, "employee_id": francs }),
            "PAYROLL_CURRENCY_MISMATCH",
            "component_id",
        ),
    ] {
        let mut saisie = json!({ "employee_id": employe });
        for (cle, valeur) in corps.as_object().expect("objet") {
            saisie[cle] = valeur.clone();
        }
        let (statut, reponse) = paie.saisie(saisie).await;
        assert_eq!(
            (statut, &reponse["code"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!(code)),
            "{corps}"
        );
        assert!(
            reponse["details"][0]
                .as_str()
                .is_some_and(|detail| detail.starts_with(&format!("{champ} :"))),
            "{corps} : {reponse}"
        );
    }
    let six = json!({
        "employee_id": employe, "kind": "quantity", "component_id": rubrique, "quantity": 6,
    });
    let ligne = paie.saisir(six.clone()).await;
    let (statut, corps) = paie.saisie(six).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("PAYROLL_VARIABLE_EXISTS"))
    );
    let (statut, corps) = modifier(&paie, &ligne, "0").await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    let (statut, _) = modifier(&paie, &ligne, "7").await;
    assert_eq!(statut, StatusCode::OK);
    for (statut, corps) in [
        modifier(&paie, &ligne, "8").await,
        retirer(&paie, &ligne).await,
    ] {
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &json!("VERSION_CONFLICT")),
            "une autre personne l'a changée"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_absence_renvoyee_apres_une_coupure_n_est_retenue_qu_une_fois() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let absence = json!({
        "employee_id": employe, "month": paie.mois_saisi(), "kind": "absence", "quantity": 1,
    });
    let cle = Uuid::now_v7().to_string();
    let (statut, premiere) = paie
        .saisie_par(&paie.comptable, absence.clone(), &cle)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{premiere}");
    let renvoi = paie
        .saisie_par(&paie.comptable, absence.clone(), &cle)
        .await;
    assert_eq!(renvoi, (StatusCode::CREATED, premiere));
    assert_eq!(du_mois(&paie).await.len(), 1);
    assert_eq!(paie.banc.audits("payroll.variable_saved").await, 1);
    // Une vraie seconde absence s'ajoute ; sans clé, rien n'est enregistré.
    paie.saisir(absence.clone()).await;
    let (statut, corps) = paie.poster(VARIABLES, &paie.comptable, absence).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::BAD_REQUEST, &json!("IDEMPOTENCY_KEY_REQUIRED"))
    );
    assert_eq!(du_mois(&paie).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn qui_est_parti_dans_le_mois_se_choisit_encore_pour_sa_derniere_paie() {
    let paie = Paie::nouvelle().await;
    let parti = paie.employe("Ngoy", "Henri", None).await;
    let (debut, depart) = (paie.debut - Months::new(12), paie.debut + Days::new(9));
    paie.contrat_date(parti, (debut, Some(depart)), 40_000, "USD", "terminated")
        .await;
    sqlx::query("UPDATE employees SET status = 'terminated', end_date = $2 WHERE id = $1")
        .bind(parti)
        .bind(depart)
        .execute(&paie.banc.admin)
        .await
        .expect("départ");
    let choix = async |filtre: String| {
        let corps = paie
            .voir(&format!("/api/v1/payroll/employees{filtre}"))
            .await;
        let employes = corps["items"].as_array().expect("employés");
        employes.iter().map(|e| uuid(&e["id"])).collect::<Vec<_>>()
    };
    let suivant = (paie.fin + Months::new(1)).format("%Y-%m");
    assert!(choix(String::new()).await.is_empty(), "plus en poste");
    assert!(choix(format!("?month={suivant}")).await.is_empty());
    assert_eq!(
        choix(format!("?month={}", paie.mois_saisi())).await,
        [parti]
    );

    paie.saisir(json!({ "employee_id": parti, "kind": "absence", "quantity": 1 }))
        .await;
    let cycle = paie.cycle().await;
    paie.calculer_avec(cycle, json!({ "working_days": 25 }))
        .await;
    let ligne = &paie.lignes(cycle).await[0];
    assert_eq!(
        ligne["gross_minor"].as_i64(),
        ligne["base_salary_minor"].as_i64().map(|du| du - 1_600),
        "400,00 / 25"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seul_qui_prepare_la_paie_de_son_ecole_voit_et_saisit_les_absences() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let ligne = paie
        .saisir(json!({ "employee_id": employe, "kind": "absence", "quantity": 1 }))
        .await;
    let liste = format!("{VARIABLES}?month={}", paie.mois_saisi());
    let chemin = format!("{VARIABLES}/{}", uuid(&ligne["id"]));
    let nouvelle = json!({
        "employee_id": employe, "month": paie.mois_saisi(), "kind": "absence", "quantity": 1,
    });
    let modification = json!({ "quantity": 2, "version": 1 });
    let enseignant = paie.banc.compte("ENSEIGNANT").await;
    let limitee = paie.comptable_limitee().await;
    for compte in [&paie.directeur, &enseignant, &limitee] {
        for (methode, chemin, corps) in [
            ("GET", liste.clone(), None),
            ("POST", VARIABLES.to_string(), Some(nouvelle.clone())),
            ("PUT", chemin.clone(), Some(modification.clone())),
            ("DELETE", format!("{chemin}?version=1"), None),
        ] {
            let entetes = [("Idempotency-Key", "essai-des-droits")];
            let (statut, corps) = paie
                .banc
                .appeler_avec(methode, &chemin, compte, corps, &entetes)
                .await;
            assert_eq!(
                statut,
                StatusCode::FORBIDDEN,
                "{methode} {chemin} : {corps}"
            );
        }
    }

    // Une autre école ne voit rien, ne touche rien et ne vise pas nos employés.
    let (_, etranger) = paie.banc.autre_etablissement().await;
    let (statut, corps) = paie.lire(&liste, &etranger).await;
    assert_eq!((statut, &corps["items"]), (StatusCode::OK, &json!([])));
    for (methode, chemin, corps) in [
        ("PUT", chemin.clone(), Some(modification)),
        ("DELETE", format!("{chemin}?version=1"), None),
    ] {
        let (statut, _) = paie.banc.appeler(methode, &chemin, &etranger, corps).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{methode}");
    }
    let (statut, corps) = paie
        .saisie_par(&etranger, nouvelle, "essai-d-ailleurs")
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    assert_eq!(du_mois(&paie).await, [ligne]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_rubrique_a_l_unite_a_un_prix_une_unite_et_aucune_place_sur_un_contrat() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let (statut, corps) = paie
        .poster(
            RUBRIQUES,
            &paie.comptable,
            json!({
                "code": "VAC", "name": "Vacation", "kind": "earning",
                "calculation_type": "per_unit", "default_percentage": "5", "mandatory": true,
            }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let details = corps["details"].to_string();
    for champ in [
        "unit_label :",
        "mandatory :",
        "default_percentage :",
        "default_amount_minor :",
        "currency :",
    ] {
        assert!(details.contains(champ), "{champ} absent de {details}");
    }
    let (statut, corps) = paie
        .poster(
            RUBRIQUES,
            &paie.comptable,
            json!({
                "code": "TRANSP", "name": "Transport", "kind": "earning",
                "calculation_type": "fixed", "unit_label": "jour",
            }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");

    let rubrique = heures(&paie).await;
    for (chemin, corps) in [
        (
            format!("/api/v1/payroll/contracts/{contrat}/components"),
            json!({ "component_id": rubrique, "effective_from": paie.debut }),
        ),
        (
            format!("{RUBRIQUES}/{rubrique}/apply"),
            json!({ "effective_from": paie.debut }),
        ),
    ] {
        let (statut, corps) = paie.poster(&chemin, &paie.comptable, corps).await;
        assert_eq!(
            (statut, &corps["code"]),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                &json!("PAYROLL_COMPONENT_PER_UNIT")
            )
        );
    }

    // Des heures saisies en dollars ne deviennent pas des francs.
    paie.saisir(json!({
        "employee_id": employe, "kind": "quantity", "component_id": rubrique, "quantity": 6,
    }))
    .await;
    let catalogue = paie.voir(RUBRIQUES).await;
    assert_eq!(
        (
            &catalogue["items"][0]["used"],
            &catalogue["items"][0]["unit_label"]
        ),
        (&json!(true), &json!("heure"))
    );
    // Et six heures ne deviennent pas six jours.
    for (champ, valeur) in [("currency", "CDF"), ("unit_label", "jour")] {
        let mut changee = catalogue["items"][0].clone();
        changee[champ] = json!(valeur);
        let (statut, corps) = paie
            .banc
            .appeler(
                "PUT",
                &format!("{RUBRIQUES}/{rubrique}"),
                &paie.comptable,
                Some(changee),
            )
            .await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &json!("PAYROLL_COMPONENT_USED")),
            "{champ}"
        );
    }
}

/// Une journée d'absence par ligne, écrite directement en base.
async fn absences(paie: &Paie, employe: Uuid, nombre: i32) {
    sqlx::query(
        "INSERT INTO payroll_variables
             (id, tenant_id, employee_id, month, kind, quantity, created_by)
         SELECT gen_random_uuid(), $1, $2, $3, 'absence', 1, $4 FROM generate_series(1, $5)",
    )
    .bind(paie.banc.tenant)
    .bind(employe)
    .bind(paie.debut)
    .bind(paie.comptable.user_id)
    .bind(nombre)
    .execute(&paie.banc.admin)
    .await
    .expect("absences");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_lignes_du_mois_se_lisent_page_par_page_et_se_comptent_toutes() {
    let paie = Paie::nouvelle().await;
    let (kabila, _) = paie.salarie("Kabila", 40_000).await;
    let (mbuyi, _) = paie.salarie("Mbuyi", 60_000).await;
    let ngoy = paie.employe("Ngoy", "Élodie", None).await;
    paie.contrat(ngoy, 50_000, "USD").await;
    absences(&paie, kabila, 60).await;
    absences(&paie, mbuyi, 40).await;
    absences(&paie, ngoy, 1).await;
    let vacation = paie
        .rubrique(json!({
            "code": "VAC", "name": "Vacation", "kind": "earning", "calculation_type": "per_unit",
            "default_amount_minor": 900, "currency": "USD", "unit_label": "vacation",
        }))
        .await;
    for rubrique in [heures(&paie).await, vacation] {
        paie.saisir(json!({
            "employee_id": ngoy, "kind": "quantity", "component_id": rubrique, "quantity": 3,
        }))
        .await;
    }

    let chemin = format!("{VARIABLES}?month={}", paie.mois_saisi());
    let toutes = paie.banc.parcourir(&chemin, &paie.comptable, 103).await;
    let noms: Vec<&str> = toutes
        .iter()
        .filter_map(|ligne| ligne["employee"]["last_name"].as_str())
        .collect();
    assert!(noms.is_sorted(), "par ordre alphabétique");
    assert_eq!((noms[0], noms[102]), ("Kabila", "Ngoy"));

    // Le décompte porte sur le mois, pas sur ce que montre la page.
    let mois = json!({ "absences": 101, "quantities": 2, "hours": 1 });
    let seconde = paie.voir(&format!("{chemin}&page=2")).await;
    assert_eq!(seconde["items"].as_array().map(Vec::len), Some(3));
    assert_eq!(seconde["summary"], mois);
    let matricule = toutes[102]["employee"]["employee_number"]
        .as_str()
        .expect("matricule");
    for q in ["elodie%20ngoy", "%C3%89LODIE", matricule] {
        let trouvees = paie.voir(&format!("{chemin}&q={q}")).await;
        assert_eq!(trouvees["total"], 3, "{q}");
        assert_eq!(trouvees["items"][0]["employee"]["id"], json!(ngoy), "{q}");
        assert_eq!(trouvees["summary"], mois, "{q}");
    }
    let aucune = paie.voir(&format!("{chemin}&q=introuvable")).await;
    assert_eq!(
        (&aucune["total"], &aucune["items"], &aucune["summary"]),
        (&json!(0), &json!([]), &mois)
    );

    // Ce qu'un cycle reprendra : sans l'employé qu'il écarte.
    let cycle = paie.cycle().await;
    let ecarte = json!([{ "employee_id": kabila, "reason": "Payé par une autre école" }]);
    paie.calculer_avec(cycle, json!({ "exclusions": ecarte }))
        .await;
    let reprises = paie.voir(&format!("{chemin}&run_id={cycle}")).await;
    assert_eq!(reprises["total"], 43);
    assert_eq!(
        reprises["summary"],
        json!({ "absences": 41, "quantities": 2, "hours": 1 })
    );
    assert_eq!(paie.voir(&chemin).await["summary"], mois);

    // Une autre école : ni ligne, ni décompte.
    let (_, voisine) = paie.banc.autre_etablissement().await;
    let (statut, corps) = paie.lire(&chemin, &voisine).await;
    assert_eq!((statut, &corps["total"]), (StatusCode::OK, &json!(0)));
    assert_eq!(
        corps["summary"],
        json!({ "absences": 0, "quantities": 0, "hours": 0 })
    );
}
