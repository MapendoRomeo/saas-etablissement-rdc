//! US-08-02 : contrats, révisions salariales et confidentialité des montants.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use crate::outils::{
    banc, compter, details, employe, employe_de, id, limiter, lire, refuser, reussir, type_contrat,
};

const NON_BROUILLON: (StatusCode, &str) = (StatusCode::CONFLICT, "CONTRACT_NOT_DRAFT");
const CHEVAUCHE: (StatusCode, &str) = (StatusCode::CONFLICT, "CONTRACT_OVERLAP");

fn contrat(type_contrat: Uuid, debut: &str, fin: Value) -> Value {
    json!({
        "contract_type_id": type_contrat, "start_date": debut, "end_date": fin,
        "weekly_hours": 18, "base_salary_minor": 40000, "currency": "USD",
    })
}

/// Cycle de novembre 2026 en brouillon, avec la ligne de paie de l'employé.
async fn cycle_de_paie(banc: &Banc, employe: Uuid, contrat: Uuid) -> Uuid {
    let cycle = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO payroll_runs
             (id, tenant_id, period_label, period_start, period_end, base_currency, created_by)
         VALUES ($1, $2, 'Novembre 2026', DATE '2026-11-01', DATE '2026-11-30', 'USD', $3)",
    )
    .bind(cycle)
    .bind(banc.tenant)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("cycle de paie");
    sqlx::query(
        "INSERT INTO payroll_items
             (id, tenant_id, payroll_run_id, employee_id, contract_id, currency,
              base_salary_minor, gross_minor, deductions_minor, net_minor, base_net_minor)
         VALUES ($1, $2, $3, $4, $5, 'USD', 46000, 46000, 0, 46000, 46000)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(cycle)
    .bind(employe)
    .bind(contrat)
    .execute(&banc.admin)
    .await
    .expect("ligne de paie");
    cycle
}

async fn avancer(banc: &Banc, cycle: Uuid, statut: &str) {
    sqlx::query("UPDATE payroll_runs SET status = $2 WHERE id = $1")
        .bind(cycle)
        .bind(statut)
        .execute(&banc.admin)
        .await
        .expect("statut du cycle de paie");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_contrats_en_vigueur_ne_se_chevauchent_pas() {
    let banc = banc().await;
    let cdd = type_contrat(&banc, "CDD").await;
    let paul = id(&employe(&banc, "Kasongo", "Paul", "Gardien").await);
    let chemin = format!("/employees/{paul}/contracts");
    let premier = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        contrat(cdd, "2025-01-01", json!("2025-12-31")),
    )
    .await;
    assert_eq!(premier["status"], "draft");
    assert_eq!(premier["state"], "draft");
    let action = |contrat: &Value, action: &str| format!("/contracts/{}/{action}", id(contrat));

    // Un brouillon se corrige ; sans salaire saisi, le montant est gardé.
    let mut saisie = contrat(cdd, "2025-01-01", json!("2026-06-30"));
    let objet = saisie.as_object_mut().expect("objet");
    objet.remove("base_salary_minor");
    objet.remove("currency");
    objet.insert("version".into(), premier["version"].clone());
    let premier = reussir(
        &banc,
        &banc.directeur,
        "PUT",
        &format!("/contracts/{}", id(&premier)),
        saisie.clone(),
    )
    .await;
    assert_eq!(premier["end_date"], "2026-06-30");
    assert_eq!(
        premier["base_salary"],
        json!({ "amount_minor": 40000, "currency": "USD" })
    );
    assert_eq!(banc.audits("contract.updated").await, 1);

    let actif = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &action(&premier, "activate"),
        json!({ "version": premier["version"] }),
    )
    .await;
    assert_eq!(actif["status"], "active");
    assert_eq!(actif["state"], "expired", "terme dépassé sans clôture");
    saisie["version"] = actif["version"].clone();
    refuser(
        &banc,
        &banc.directeur,
        "PUT",
        &format!("/contracts/{}", id(&premier)),
        saisie,
        NON_BROUILLON,
    )
    .await;

    // Le suivant ne peut pas commencer avant la fin du premier.
    let trop_tot = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        contrat(cdd, "2026-06-30", Value::Null),
    )
    .await;
    let refus = refuser(
        &banc,
        &banc.directeur,
        "POST",
        &action(&trop_tot, "activate"),
        json!({ "version": trop_tot["version"] }),
        CHEVAUCHE,
    )
    .await;
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|m| m.contains("30/06/2026"))
    );
    let mut suivant = contrat(cdd, "2026-07-01", Value::Null);
    suivant["activate"] = json!(true);
    let suivant = reussir(&banc, &banc.directeur, "POST", &chemin, suivant).await;
    assert_eq!(suivant["state"], "in_force");
    // La base refuse aussi le chevauchement, sans passer par l'API.
    let brut = sqlx::query("UPDATE contracts SET status = 'active' WHERE id = $1")
        .bind(id(&trop_tot))
        .execute(&banc.admin)
        .await
        .expect_err("contrainte d'exclusion");
    assert!(brut.to_string().contains("contracts_sans_chevauchement"));

    let liste = lire(&banc, &banc.directeur, &chemin).await;
    let etats: Vec<&str> = liste["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|ligne| ligne["state"].as_str())
        .collect();
    assert_eq!(etats, ["in_force", "draft", "expired"]);
    let fiche = lire(&banc, &banc.directeur, &format!("/employees/{paul}")).await;
    assert_eq!(fiche["current_contract"]["id"], suivant["id"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_montants_ne_sortent_jamais_sans_salary_read() {
    const MONTANT: i64 = 987_654_321;
    const REVISE: i64 = 987_659_999;
    let banc = banc().await;
    let ecole = banc.ecole().await;
    // La direction crée des contrats et lit l'audit, mais pas les salaires.
    let direction = banc.compte("DIRECTEUR").await;
    let comptable = banc.compte("COMPTABLE").await;
    let bibliothecaire = banc.compte("BIBLIOTHECAIRE").await;
    let prefet = banc.compte("PREFET_ETUDES").await;
    let cdi = type_contrat(&banc, "CDI").await;
    let employe = employe_de(&banc, &ecole.enseignant).await;

    let mut reponses: Vec<String> = Vec::new();
    let mut saisie = contrat(cdi, "2024-09-02", Value::Null);
    saisie["base_salary_minor"] = json!(MONTANT);
    let chemin = format!("/employees/{employe}/contracts");
    let cree = reussir(&banc, &direction, "POST", &chemin, saisie).await;
    assert_eq!(cree["salary_visible"], false);
    assert!(cree.get("base_salary").is_none() && cree.get("current_salary").is_none());
    let contrat = id(&cree);
    let actif = reussir(
        &banc,
        &direction,
        "POST",
        &format!("/contracts/{contrat}/activate"),
        json!({ "version": cree["version"] }),
    )
    .await;
    reponses.extend([cree.to_string(), actif.to_string()]);

    let revision = json!({
        "effective_date": "2026-10-01", "base_salary_minor": REVISE,
        "reason": format!("Porté à {REVISE} centimes"),
    });
    let revisions = format!("/contracts/{contrat}/salary-revisions");
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN");
    for compte in [&direction, &bibliothecaire, &prefet] {
        refuser(&banc, compte, "GET", &revisions, Value::Null, interdit).await;
        refuser(
            &banc,
            compte,
            "POST",
            &revisions,
            revision.clone(),
            interdit,
        )
        .await;
    }
    let revise = reussir(&banc, &comptable, "POST", &revisions, revision).await;
    assert_eq!(revise["salary"]["amount_minor"], REVISE);
    assert_eq!(banc.audits("salary.revised").await, 1);

    // Le comptable lit le salaire d'origine, l'actuel et l'historique.
    let vu = lire(&banc, &comptable, &format!("/contracts/{contrat}")).await;
    assert_eq!(
        vu["base_salary"],
        json!({ "amount_minor": MONTANT, "currency": "USD" })
    );
    assert_eq!(
        vu["current_salary"],
        json!({ "amount_minor": REVISE, "currency": "USD", "effective_date": "2026-10-01" })
    );
    let historique = lire(&banc, &comptable, &revisions).await;
    assert_eq!(historique["items"].as_array().map(Vec::len), Some(2));

    // Aucune lecture des autres rôles, aucune liste, aucun audit ne les montre.
    let lectures: [(&Compte, Vec<String>); 3] = [
        (
            &direction,
            vec![
                "/staff/employees".into(),
                format!("/staff/employees/{employe}"),
                format!("/staff{chemin}"),
                format!("/staff/contracts/{contrat}"),
                format!("/staff/employees/{employe}/status-impact?status=terminated"),
                "/staff/teachers".into(),
                format!("/staff/teachers/{}/workload", ecole.enseignant_id),
                "/staff/assignments/overview".into(),
                "/audit/events?page_size=100".into(),
            ],
        ),
        (
            &bibliothecaire,
            vec![
                "/staff/teachers".into(),
                format!("/staff/teachers/{}", ecole.enseignant_id),
            ],
        ),
        (
            &prefet,
            vec![
                "/staff/teachers".into(),
                format!("/staff/teachers/{}/workload", ecole.enseignant_id),
            ],
        ),
    ];
    for (compte, chemins) in lectures {
        for chemin in chemins {
            let (statut, corps) = banc
                .appeler("GET", &format!("/api/v1{chemin}"), compte, None)
                .await;
            assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
            reponses.push(corps.to_string());
        }
    }
    let (_, _, csv) = banc
        .appeler_brut(
            "GET",
            "/api/v1/audit/events/export",
            Some(&direction),
            None,
            &[],
        )
        .await;
    let csv = String::from_utf8_lossy(&csv).into_owned();
    assert!(
        csv.contains("salary.revised"),
        "la révision figure à l'audit"
    );
    reponses.push(csv);
    let termine = reussir(
        &banc,
        &direction,
        "POST",
        &format!("/contracts/{contrat}/end"),
        json!({ "end_date": "2026-12-01", "reason": "Départ", "version": actif["version"] }),
    )
    .await;
    reponses.push(termine.to_string());
    for reponse in &reponses {
        for montant in [MONTANT, REVISE] {
            assert!(
                !reponse.contains(&montant.to_string()),
                "{montant} : {reponse}"
            );
        }
    }
    let audits: Vec<String> = sqlx::query_scalar(
        "SELECT concat(before_data::text, after_data::text, metadata::text) FROM audit_events
         WHERE tenant_id = $1",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("audit");
    assert!(audits.iter().all(|ligne| !ligne.contains("98765")));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_ne_voit_aucun_contrat() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let agent = id(&employe(&banc, "Mukendi", "Paul", "Intendant").await);
    let cdi = type_contrat(&banc, "CDI").await;
    let contrats = format!("/employees/{agent}/contracts");
    let mut saisie = contrat(cdi, "2026-09-01", Value::Null);
    saisie["activate"] = json!(true);
    let actif = id(&reussir(&banc, &banc.directeur, "POST", &contrats, saisie.clone()).await);
    // Une comptable du primaire, par exemple : `contract.read` et `salary.read`,
    // mais pour une partie des classes seulement.
    let limitee = banc.compte("COMPTABLE").await;
    limiter(&banc, &limitee, ecole.classe_a).await;
    for chemin in [
        contrats.clone(),
        format!("/contracts/{actif}"),
        format!("/contracts/{actif}/salary-revisions"),
    ] {
        let (statut, corps) = banc
            .appeler("GET", &format!("/api/v1/staff{chemin}"), &limitee, None)
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin} : {corps}");
    }
    refuser(
        &banc,
        &limitee,
        "POST",
        &format!("/contracts/{actif}/salary-revisions"),
        json!({ "effective_date": "2027-01-01", "base_salary_minor": 90000, "reason": "Hausse" }),
        (StatusCode::FORBIDDEN, "FORBIDDEN"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_revisions_s_ajoutent_dans_l_ordre_sans_toucher_a_la_paie_faite() {
    let banc = banc().await;
    let comptable = banc.compte("COMPTABLE").await;
    let cdi = type_contrat(&banc, "CDI").await;
    let paul = id(&employe(&banc, "Kasongo", "Paul", "Gardien").await);
    let mut saisie = contrat(cdi, "2025-01-01", Value::Null);
    let brouillon = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{paul}/contracts"),
        saisie.clone(),
    )
    .await;
    let chemin = format!("/contracts/{}/salary-revisions", id(&brouillon));
    let revision = |date: &str, montant: i64| {
        json!({
            "effective_date": date, "base_salary_minor": montant, "currency": "USD",
            "reason": "Ancienneté",
        })
    };
    refuser(
        &banc,
        &comptable,
        "POST",
        &chemin,
        revision("2025-06-01", 1),
        (StatusCode::CONFLICT, "CONTRACT_NOT_ACTIVE"),
    )
    .await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/contracts/{}/activate", id(&brouillon)),
        json!({ "version": brouillon["version"] }),
    )
    .await;
    reussir(
        &banc,
        &comptable,
        "POST",
        &chemin,
        revision("2025-06-01", 45_000),
    )
    .await;
    let regle = |code| (StatusCode::UNPROCESSABLE_ENTITY, code);
    for (date, code) in [
        ("2024-12-31", "REVISION_OUTSIDE_CONTRACT"),
        ("2025-05-31", "REVISION_ORDER"),
    ] {
        refuser(
            &banc,
            &comptable,
            "POST",
            &chemin,
            revision(date, 1),
            regle(code),
        )
        .await;
    }
    let refus = refuser(
        &banc,
        &comptable,
        "POST",
        &chemin,
        json!({ "base_salary_minor": -5, "currency": "CDF" }),
        regle("VALIDATION_ERROR"),
    )
    .await;
    for champ in ["effective_date", "base_salary_minor", "currency", "reason"] {
        assert!(details(&refus).contains(champ), "{champ}");
    }
    // Une correction du même jour s'ajoute : la dernière saisie l'emporte.
    reussir(
        &banc,
        &comptable,
        "POST",
        &chemin,
        revision("2025-06-01", 46_000),
    )
    .await;
    let vu = lire(&banc, &comptable, &format!("/contracts/{}", id(&brouillon))).await;
    assert_eq!(vu["current_salary"]["amount_minor"], 46_000);
    assert_eq!(vu["base_salary"]["amount_minor"], 40_000);

    // Une paie approuvée attend son versement : rien ne change à cette date.
    let novembre = cycle_de_paie(&banc, paul, id(&brouillon)).await;
    avancer(&banc, novembre, "approved").await;
    let retroactive = |date: &str, montant: i64| {
        let mut corps = revision(date, montant);
        corps["retroactive"] = json!(true);
        corps
    };
    for corps in [
        revision("2026-11-30", 50_000),
        retroactive("2026-11-30", 50_000),
    ] {
        refuser(
            &banc,
            &comptable,
            "POST",
            &chemin,
            corps,
            (StatusCode::CONFLICT, "SALARY_PERIOD_APPROVED"),
        )
        .await;
    }
    // Une fois versée, il faut le demander explicitement, avec un motif.
    avancer(&banc, novembre, "paid").await;
    let refus = refuser(
        &banc,
        &comptable,
        "POST",
        &chemin,
        revision("2026-11-01", 50_000),
        (StatusCode::CONFLICT, "SALARY_PERIOD_PAID"),
    )
    .await;
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|m| m.contains("cycle de paie correctif"))
    );
    assert_eq!(refus["data"]["paid_until"], "2026-11-30");
    assert_eq!(refus["data"]["runs"][0]["id"], json!(novembre));
    let mut sans_motif = retroactive("2026-11-01", 50_000);
    sans_motif["reason"] = json!("  ");
    refuser(
        &banc,
        &comptable,
        "POST",
        &chemin,
        sans_motif,
        regle("VALIDATION_ERROR"),
    )
    .await;
    let acceptee = reussir(
        &banc,
        &comptable,
        "POST",
        &chemin,
        retroactive("2026-11-01", 50_000),
    )
    .await;
    assert_eq!(acceptee["retroactive"], true);
    assert_eq!(
        acceptee["runs_to_correct"][0]["period_label"],
        "Novembre 2026"
    );
    let audit: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'salary.revised' AND resource_id = $2",
    )
    .bind(banc.tenant)
    .bind(id(&acceptee))
    .fetch_one(&banc.admin)
    .await
    .expect("audit de la révision");
    assert_eq!(
        (audit["retroactive"].clone(), audit["paid_until"].clone()),
        (json!(true), json!("2026-11-30"))
    );
    // Après la période versée, une révision ordinaire suffit.
    reussir(
        &banc,
        &comptable,
        "POST",
        &chemin,
        revision("2026-12-01", 52_000),
    )
    .await;

    // Ajout seul : le rôle applicatif ne peut ni modifier ni effacer.
    let mut tx = banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let erreur = sqlx::query("UPDATE salary_revisions SET base_salary_minor = 1")
        .execute(&mut *tx)
        .await
        .expect_err("écriture refusée");
    assert!(erreur.to_string().contains("permission denied"));
    drop(tx);

    // Personne ne révise son propre salaire.
    let clerc = id(&employe(&banc, "Ngoy", "Aline", "Comptable").await);
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{clerc}/account"),
        json!({ "user_id": comptable.user_id }),
    )
    .await;
    saisie["activate"] = json!(true);
    let sien = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{clerc}/contracts"),
        saisie,
    )
    .await;
    refuser(
        &banc,
        &comptable,
        "POST",
        &format!("/contracts/{}/salary-revisions", id(&sien)),
        revision("2026-12-01", 90_000),
        (StatusCode::CONFLICT, "SELF_SALARY_REVISION"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_fin_d_un_contrat_retire_les_affectations_sauf_relais() {
    const ACTIVES: &str = "SELECT
        (SELECT count(*) FROM teaching_assignments
          WHERE tenant_id = $1 AND teacher_id = $2 AND status = 'active')
      + (SELECT count(*) FROM homeroom_assignments
          WHERE tenant_id = $1 AND teacher_id = $2 AND status = 'active')";
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let cdd = type_contrat(&banc, "CDD").await;
    let mut contrats = Vec::new();
    for compte in [&ecole.enseignant, &ecole.enseignant_b] {
        let employe = employe_de(&banc, compte).await;
        let mut saisie = contrat(cdd, "2025-09-01", json!("2026-12-31"));
        saisie["activate"] = json!(true);
        let cree = reussir(
            &banc,
            &banc.directeur,
            "POST",
            &format!("/employees/{employe}/contracts"),
            saisie,
        )
        .await;
        contrats.push((employe, cree));
    }
    let fin = |date: &str, contrat: &Value| json!({ "end_date": date, "reason": "Accord des parties", "version": contrat["version"] });
    let chemin = |contrat: &Value| format!("/contracts/{}/end", id(contrat));
    let regle = |code| (StatusCode::UNPROCESSABLE_ENTITY, code);

    // Une fin à venir est notée, sans toucher aux cours.
    let (_, premier) = &contrats[0];
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(premier),
        fin("2027-01-15", premier),
        regle("END_AFTER_TERM"),
    )
    .await;
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(premier),
        fin("2025-08-01", premier),
        regle("END_BEFORE_START"),
    )
    .await;
    let clos = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(premier),
        fin("2026-12-01", premier),
    )
    .await;
    assert_eq!(clos["status"], "terminated", "rompu avant le terme");
    assert_eq!(
        clos["effects"],
        json!({ "courses_ended": 2, "homerooms_ended": 0 })
    );
    assert_eq!(
        compter(&banc.admin, ACTIVES, banc.tenant, ecole.enseignant_id).await,
        0
    );
    let historique: i64 = compter(
        &banc.admin,
        "SELECT count(*) FROM teaching_assignments WHERE tenant_id = $1 AND teacher_id = $2
           AND status = 'ended' AND end_date = DATE '2026-12-01'",
        banc.tenant,
        ecole.enseignant_id,
    )
    .await;
    assert_eq!(historique, 2, "affectations terminées, pas effacées");
    assert_eq!(banc.audits("contract.ended").await, 1);
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(premier),
        fin("2026-12-01", &clos),
        (StatusCode::CONFLICT, "CONTRACT_NOT_ACTIVE"),
    )
    .await;

    // Un contrat qui prend la suite garde les affectations en place.
    let (employe, second) = &contrats[1];
    let mut suite = contrat(cdd, "2027-01-01", Value::Null);
    suite["activate"] = json!(true);
    let suite = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/contracts"),
        suite,
    )
    .await;
    assert_eq!(suite["state"], "upcoming");
    let clos = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(second),
        fin("2026-12-10", second),
    )
    .await;
    assert_eq!(
        clos["effects"],
        json!({ "courses_ended": 0, "homerooms_ended": 0 })
    );
    assert_eq!(
        compter(&banc.admin, ACTIVES, banc.tenant, ecole.enseignant_b_id).await,
        2
    );
    // Annuler un contrat qui n'a pas commencé le remet en brouillon.
    let annule = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(&suite),
        fin("2026-12-20", &suite),
    )
    .await;
    assert_eq!(
        (annule["status"].clone(), annule["end_date"].clone()),
        (json!("draft"), Value::Null)
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_types_de_contrat_sont_ceux_de_l_ecole() {
    let banc = banc().await;
    let direction = banc.compte("DIRECTEUR").await;
    assert_eq!(
        lire(&banc, &direction, "/contract-types").await["items"],
        json!([])
    );
    let cdi = type_contrat(&banc, "cdi").await;
    refuser(
        &banc,
        &direction,
        "POST",
        "/contract-types",
        json!({ "code": "CDI", "name": "Autre" }),
        (StatusCode::CONFLICT, "CONTRACT_TYPE_EXISTS"),
    )
    .await;
    let refus = refuser(
        &banc,
        &direction,
        "POST",
        "/contract-types",
        json!({}),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert!(details(&refus).contains("code : ") && details(&refus).contains("name : "));
    let inactif = reussir(
        &banc,
        &direction,
        "PUT",
        &format!("/contract-types/{cdi}"),
        json!({ "code": "CDI", "name": "Durée indéterminée", "active": false, "version": 1 }),
    )
    .await;
    assert_eq!(
        (&inactif["active"], &inactif["version"]),
        (&json!(false), &json!(2))
    );
    assert_eq!(banc.audits("contract_type.saved").await, 2);
    // Une seconde personne partait de l'ancienne version : rien n'est écrasé.
    refuser(
        &banc,
        &direction,
        "PUT",
        &format!("/contract-types/{cdi}"),
        json!({ "code": "CDI", "name": "Contrat sans terme", "version": 1 }),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;
    // Après le premier type, l'école en ajoute d'autres quand elle veut.
    let vacation = type_contrat(&banc, "vacation").await;
    let liste = lire(&banc, &direction, "/contract-types").await;
    assert_eq!(liste["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(liste["items"][0]["id"], json!(vacation));
    // Un type inactif n'est plus proposé à un nouveau contrat.
    let paul = id(&employe(&banc, "Kasongo", "Paul", "Gardien").await);
    let refus = refuser(
        &banc,
        &direction,
        "POST",
        &format!("/employees/{paul}/contracts"),
        contrat(cdi, "2026-09-01", Value::Null),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert!(details(&refus).contains("contract_type_id : "));
}
