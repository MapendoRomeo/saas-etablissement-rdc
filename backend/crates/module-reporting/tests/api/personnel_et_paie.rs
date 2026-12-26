//! Paie filtrée et ses colonnes (FR-PAY-009), longues listes du personnel
//! (US-25-01), accueil de qui verse.

use socle::banc::textes_du_pdf;

use super::*;

/// Lignes d'un tableau, dans l'ordre : la valeur d'une seule colonne.
fn colonne<'a>(rapport: &'a Value, code: &str, cle: &str) -> Vec<&'a Value> {
    tableau(rapport, code)["rows"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| &ligne["values"][cle])
        .collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_paie_se_filtre_par_employe_fonction_et_etat() {
    let (banc, ecole) = banc().await;
    // Octobre : une enseignante, versée. Novembre : cent vingt surveillants, à approuver.
    paie(&banc, &ecole).await;
    grande_paie(&banc).await;
    let comptable = banc.compte("COMPTABLE").await;
    let tout = lire(&banc, "payroll", &comptable).await;
    assert_eq!(
        colonne(&tout, "runs", "run"),
        ["Octobre 2026", "Novembre 2026"]
    );
    assert_eq!(
        tout["options"]["functions"],
        json!(["Enseignant", "Surveillant"])
    );
    let employes = tout["options"]["employees"].as_array().expect("employés");
    assert_eq!(employes.len(), 121);

    let fonction = lire(&banc, "payroll?function=Surveillant", &comptable).await;
    assert_eq!(colonne(&fonction, "runs", "run"), ["Novembre 2026"]);
    assert_eq!(fonction["filters"][1], "Fonction : Surveillant");
    let etat = lire(&banc, "payroll?status=calculated", &comptable).await;
    assert_eq!(colonne(&etat, "runs", "run"), ["Novembre 2026"]);
    assert_eq!(etat["filters"][1], "État : À approuver");
    // Un état choisi montre ses paies, même si rien n'est encore versé.
    assert_eq!(colonne(&etat, "by_function", "employees"), [&json!(120)]);
    let detail = tableau(&etat, "by_employee");
    assert_eq!(detail["page"]["total"], 120);
    assert_eq!(detail["rows"].as_array().expect("lignes").len(), 100);

    let grace = employes
        .iter()
        .find(|employe| employe["name"] == "Kalala Grâce")
        .expect("enseignante");
    let chemin = format!("payroll?employee_id={}", grace["id"].as_str().expect("id"));
    let employe = lire(&banc, &chemin, &comptable).await;
    assert_eq!(employe["filters"][1], "Employé : Kalala Grâce");
    assert_eq!(colonne(&employe, "runs", "employees"), [&json!(1)]);
    assert_eq!(colonne(&employe, "by_employee", "name"), ["Kalala Grâce"]);
    assert_eq!(
        tableau(&employe, "by_employee")["page"]["total"],
        1,
        "la page compte ce que le filtre garde"
    );
    // L'export reprend les mêmes filtres.
    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/payroll/export?format=csv&table=by_employee&status=calculated"),
            Some(&comptable),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let csv = String::from_utf8(octets).expect("UTF-8");
    assert_eq!(csv.lines().count(), 121);
    assert!(!csv.contains("Kalala"), "octobre est déjà versé");

    let aucun = lire(
        &banc,
        "payroll?function=Surveillant&status=paid",
        &comptable,
    )
    .await;
    assert_eq!(aucun["tables"], json!([]));
    assert_eq!(
        aucun["notices"][0],
        "Aucune paie ne correspond à ces filtres."
    );
    assert_eq!(
        refus(&banc, "payroll?status=inconnu", &comptable).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let absent = format!("payroll?employee_id={}", Uuid::now_v7());
    assert_eq!(
        refus(&banc, &absent, &comptable).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_paie_montre_son_contrat_son_salaire_de_base_et_son_taux() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let cycle = paie(&banc, &ecole).await;
    // Le même mois, un salaire de 280 000 CDF au taux de 2 800, encore à approuver.
    let francs = Uuid::now_v7();
    sql(
        &banc,
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, exchange_rate_id, status, created_by)
         SELECT $1, $2, 'Novembre 2026', DATE '2026-11-01', DATE '2026-11-30', 'USD', x.id,
                'calculated', $3 FROM exchange_rates x WHERE x.tenant_id = $1",
        &[francs, banc.directeur.user_id],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO payroll_items (tenant_id, id, payroll_run_id, employee_id, contract_id,
                                    currency, base_salary_minor, gross_minor, deductions_minor,
                                    net_minor, base_net_minor)
         SELECT $1, gen_random_uuid(), $2, employee_id, id, 'CDF', 280000, 300000, 20000, 280000,
                10000 FROM contracts WHERE tenant_id = $1",
        &[francs],
    )
    .await;
    let comptable = banc.compte("COMPTABLE").await;
    let octobre = lire(&banc, &format!("payroll?run_id={cycle}"), &comptable).await;
    let fiche = ligne(tableau(&octobre, "by_employee"), "name", "Kalala Grâce");
    assert_eq!(
        (&fiche["contract"], &fiche["base_salary"], &fiche["status"]),
        (
            &json!("Durée déterminée"),
            &montant(30_000, "USD"),
            &json!("Versé")
        )
    );
    assert_eq!(
        fiche["exchange_rate"],
        Value::Null,
        "payée dans la devise de l'école"
    );

    let novembre = lire(&banc, &format!("payroll?run_id={francs}"), &comptable).await;
    let fiche = ligne(tableau(&novembre, "by_employee"), "name", "Kalala Grâce");
    assert_eq!(fiche["base_salary"], montant(280_000, "CDF"));
    assert_eq!(
        (&fiche["exchange_rate"], &fiche["equivalent"]),
        (&json!("2800"), &montant(10_000, "USD"))
    );
    let cycle = ligne(tableau(&novembre, "runs"), "run", "Novembre 2026");
    assert_eq!(cycle["exchange_rate"], "2800");
}

/// FR-PAY-008 : la somme remise, son taux et l'arrondi se lisent dans le rapport et
/// l'export ; un cycle clôturé le dit.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_salaire_remis_en_francs_montre_la_somme_le_taux_et_l_arrondi() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    // 270,00 USD, versés en octobre dans la devise du contrat.
    let cycle = paie(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;
    let avant = lire(&banc, &format!("payroll?run_id={cycle}"), &comptable).await;
    let codes: Vec<&Value> = avant["tables"]
        .as_array()
        .expect("tableaux")
        .iter()
        .map(|tableau| &tableau["code"])
        .collect();
    assert_eq!(codes, ["runs", "by_function", "by_employee"]);
    assert_eq!(
        ligne(tableau(&avant, "by_employee"), "name", "Kalala Grâce").get("paid"),
        None,
        "sans change, le détail garde ses colonnes"
    );

    // Le même salaire remis en francs, à un autre taux que celui des cycles : 757 485 CDF,
    // portés au billet de 50 suivant. Puis la paie est clôturée.
    let (taux, fiche) = (Uuid::now_v7(), Uuid::now_v7());
    sql(
        &banc,
        "INSERT INTO exchange_rates (tenant_id, id, from_currency, to_currency, rate, effective_at,
                                     source, status, entered_by, validated_by, validated_at)
         VALUES ($1, $2, 'USD', 'CDF', 2805.5, now() - interval '1 hour', 'BCC', 'locked', $3, $3,
                 now())",
        &[taux, banc.directeur.user_id],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO payslips (tenant_id, id, payroll_item_id, number, snapshot, checksum)
         SELECT $1, $2, i.id, 'FDP-T-1', '{}', repeat('0', 64)
           FROM payroll_items i WHERE i.tenant_id = $1 AND i.payroll_run_id = $3",
        &[fiche, cycle],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO payslip_payments
             (tenant_id, id, payslip_id, status, payment_method_id, payment_method_name, reference,
              payment_date, recorded_by, currency, amount_minor, exchange_rate_id, rounding_minor)
         SELECT $1, gen_random_uuid(), $2, 'paid', m.id, m.name, 'BORD-7', DATE '2026-10-31', $4,
                'CDF', 757500, $3, 15
           FROM payment_methods m WHERE m.tenant_id = $1 AND m.code = 'ESP'",
        &[fiche, taux, banc.directeur.user_id],
    )
    .await;
    sql(
        &banc,
        "UPDATE payroll_runs SET closed_by = $3, closed_at = now() WHERE tenant_id = $1 AND id = $2",
        &[cycle, banc.directeur.user_id],
    )
    .await;

    let rapport = lire(&banc, "payroll", &comptable).await;
    let remise = ligne(tableau(&rapport, "payouts"), "run", "Octobre 2026");
    assert_eq!(
        remise,
        &json!({
            "run": "Octobre 2026", "status": "Clôturé", "employees": 1,
            "net": montant(27_000, "USD"), "paid": montant(757_500, "CDF"),
            "paid_rate": "2805.5", "rounding": montant(15, "CDF"),
        })
    );
    let definitions = rapport["definitions"].to_string();
    assert!(
        definitions.contains("billet de 50 CDF suivant"),
        "{definitions}"
    );
    // Clôturée, la paie compte toujours dans ce qui est versé.
    let totaux = &tableau(&rapport, "runs")["totals"][0]["values"];
    assert_eq!(totaux["net"], montant(27_000, "USD"));
    let clos = lire(&banc, "payroll?status=closed", &comptable).await;
    assert_eq!(colonne(&clos, "runs", "status"), ["Clôturé"]);
    assert_eq!(clos["filters"][1], "État : Clôturé");
    let detail = ligne(tableau(&clos, "by_employee"), "name", "Kalala Grâce");
    assert_eq!(
        (&detail["net"], &detail["paid"], &detail["paid_rate"]),
        (
            &montant(27_000, "USD"),
            &montant(757_500, "CDF"),
            &json!("2805.5")
        )
    );
    assert_eq!(detail["rounding"], montant(15, "CDF"));

    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/payroll/export?format=csv&table=by_employee"),
            Some(&comptable),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let csv = String::from_utf8(octets).expect("UTF-8");
    let entete = csv.lines().next().expect("en-tête");
    for titre in [
        "Somme remise (CDF)",
        "Taux du versement (CDF pour 1 USD)",
        "Arrondi aux billets (CDF)",
    ] {
        assert!(entete.contains(titre), "{entete}");
    }
    let salaire = csv.lines().nth(1).expect("salaire");
    assert!(salaire.ends_with(";757500;2805,5;15"), "{salaire}");
    let pdf = classeur::exporter(
        &banc,
        "payroll/export?format=pdf&status=closed",
        &comptable,
        "application/pdf",
    )
    .await;
    let imprime = textes_du_pdf(&pdf).join(" ").replace('\u{a0}', " ");
    for attendu in [
        "Salaires remis dans une autre devise",
        "757 500 CDF",
        "15 CDF",
    ] {
        assert!(
            imprime.contains(attendu),
            "« {attendu} » absent de {imprime}"
        );
    }
}

/// US-25-01 : cent enseignants au plus à la fois, et tous à l'export.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_longues_listes_du_personnel_se_lisent_par_pages() {
    let (banc, _) = banc().await;
    // Cent vingt enseignants de plus, chacun avec un contrat qui se termine bientôt.
    sql(
        &banc,
        "WITH types AS (
             INSERT INTO contract_types (tenant_id, id, code, name)
             VALUES ($1, gen_random_uuid(), 'CDD', 'Durée déterminée') RETURNING id),
         personnes AS (
             INSERT INTO persons (id, tenant_id, last_name, first_name, search_name)
             SELECT gen_random_uuid(), $1, 'Maître', to_char(n, 'FM000'),
                    'zz maitre ' || to_char(n, 'FM000')
               FROM generate_series(1, 120) n RETURNING id, first_name),
         employes AS (
             INSERT INTO employees (id, tenant_id, person_id, employee_number, function_title,
                                    hire_date)
             SELECT gen_random_uuid(), $1, id, 'ENS-' || first_name, 'Enseignant',
                    DATE '2024-09-02' FROM personnes RETURNING id, person_id, employee_number),
         contrats AS (
             INSERT INTO contracts (tenant_id, id, employee_id, contract_type_id, start_date,
                                    end_date, base_salary_minor, currency, status, created_by)
             SELECT $1, gen_random_uuid(), e.id, t.id, DATE '2025-09-01', current_date + 20, 100,
                    'USD', 'active', $2 FROM employes e, types t)
         INSERT INTO teachers (id, tenant_id, person_id, employee_id, code, teacher_type)
         SELECT gen_random_uuid(), $1, person_id, id, employee_number, 'secondary' FROM employes",
        &[banc.directeur.user_id],
    )
    .await;
    let premiere = lire(&banc, "staff", &banc.directeur).await;
    let charge = tableau(&premiere, "teaching_load");
    let total = charge["page"]["total"].as_i64().expect("total");
    assert_eq!(
        charge["page"],
        json!({ "parameter": "page", "page": 1, "page_size": 100, "total": total })
    );
    assert!(total > 120, "{total}");
    let echeances = &tableau(&premiere, "expiring")["page"];
    assert_eq!(
        echeances,
        &json!({ "parameter": "expiring_page", "page": 1, "page_size": 100, "total": 120 })
    );
    // Les totaux par fonction couvrent toute l'école, quelle que soit la page.
    let fonctions = tableau(&premiere, "by_function");
    assert_eq!(fonctions["page"], Value::Null);
    let tous = fonctions["totals"][0]["values"]["total"].clone();

    let suite = lire(&banc, "staff?page=2", &banc.directeur).await;
    let mut noms = colonne(&premiere, "teaching_load", "teacher");
    noms.extend(colonne(&suite, "teaching_load", "teacher"));
    assert_eq!(noms.len() as i64, total, "ni trou ni doublon");
    let distincts: std::collections::BTreeSet<String> =
        noms.iter().map(|nom| nom.to_string()).collect();
    assert_eq!(distincts.len() as i64, total);
    // Chaque liste tourne ses pages seule.
    assert_eq!(tableau(&suite, "expiring")["page"]["page"], 1);
    let fins = lire(&banc, "staff?expiring_page=2", &banc.directeur).await;
    assert_eq!(colonne(&fins, "expiring", "name").len(), 20);
    assert_eq!(tableau(&fins, "teaching_load")["page"]["page"], 1);
    assert_eq!(
        tableau(&fins, "by_function")["totals"][0]["values"]["total"],
        tous
    );

    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/staff/export?format=csv&table=teaching_load&page=2"),
            Some(&banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let csv = String::from_utf8(octets).expect("UTF-8");
    assert_eq!(csv.lines().count() as i64, total + 1, "l'export est entier");
}

/// Une annulation demandée arrête le versement : rien n'est plus « à verser ».
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_paie_dont_l_annulation_est_demandee_ne_se_propose_plus_a_verser() {
    let (banc, _) = banc().await;
    let cycle = grande_paie(&banc).await;
    let approbateur = banc.compte_sans_role().await.user_id;
    sql(
        &banc,
        "UPDATE payroll_runs SET status = 'approved', approved_by = $3, approved_at = now()
         WHERE tenant_id = $1 AND id = $2",
        &[cycle, approbateur],
    )
    .await;
    let comptable = banc.compte("COMPTABLE").await;
    let accueil = lire(&banc, "dashboard", &comptable).await;
    let a_verser = action(&accueil, "payroll_to_pay").expect("paie à verser");
    assert_eq!(a_verser["title"], "1 paie approuvée à verser");

    let inverse = Uuid::now_v7();
    sql(
        &banc,
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, status, created_by, reverses_run_id,
                                   correction_reason)
         SELECT tenant_id, $3, period_label || ', annulation', period_start, period_end,
                base_currency, 'calculated', created_by, id, 'Primes erronées'
           FROM payroll_runs WHERE tenant_id = $1 AND id = $2",
        &[cycle, inverse],
    )
    .await;
    let accueil = lire(&banc, "dashboard", &comptable).await;
    assert!(action(&accueil, "payroll_to_pay").is_none());

    // Annulation refusée : la paie est de nouveau à verser.
    sql(
        &banc,
        "UPDATE payroll_runs SET status = 'cancelled', cancel_reason = 'Refusée',
                cancelled_by = $3, cancelled_at = now()
         WHERE tenant_id = $1 AND id = $2",
        &[inverse, approbateur],
    )
    .await;
    let accueil = lire(&banc, "dashboard", &comptable).await;
    assert!(action(&accueil, "payroll_to_pay").is_some());
}
