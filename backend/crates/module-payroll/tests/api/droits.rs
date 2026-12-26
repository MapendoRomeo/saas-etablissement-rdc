//! Permissions, montants masqués, isolation entre établissements, périmètre et
//! confirmation renforcée.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::outils::{AVANCES, CYCLES, MES_FICHES, Paie, RUBRIQUES, montants_visibles, uuid};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_salary_read_aucun_montant_n_est_rendu() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    paie.rubrique(json!({
        "code": "TRANSP", "name": "Transport", "kind": "earning", "calculation_type": "fixed",
        "default_amount_minor": 3_000, "currency": "USD",
    }))
    .await;
    paie.pourcentage(contrat, "RET", "deduction", "5").await;
    paie.avance(employe, 5_000).await;
    let (_, negatif) = paie.salarie("Mbuyi", 1_000).await;
    let fixe = paie
        .rubrique(json!({
            "code": "PRET", "name": "Prêt", "kind": "deduction", "calculation_type": "fixed",
        }))
        .await;
    paie.rattacher(
        negatif,
        json!({ "component_id": fixe, "amount_minor": 9_000 }),
    )
    .await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;

    // La direction approuve : elle voit la masse salariale du cycle
    // (UC-PAY-002), et rien qui se rapporte à un salarié.
    let direction = &paie.directeur;
    for chemin in [CYCLES.to_string(), format!("{CYCLES}/{cycle}")] {
        let (statut, corps) = paie.lire(&chemin, direction).await;
        assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
        assert_eq!(corps["totals_visible"], true, "{chemin}");
        assert_eq!(corps["amounts_visible"], false, "{chemin}");
        let detail = corps.get("items").map_or(&corps, |cycles| &cycles[0]);
        // 400 USD, moins 5 % de retenue et 50 USD d'avance ; l'autre salarié,
        // dont les retenues dépassent le brut, ne touche rien.
        assert_eq!(detail["totals"][0]["net_minor"], 33_000, "{chemin}");
        assert_eq!(detail["total_net_base_minor"], 33_000, "{chemin}");
        for rubrique in detail["breakdown"].as_array().into_iter().flatten() {
            assert_eq!(rubrique["amount_minor"], Value::Null, "{rubrique}");
        }
        assert_eq!(montants_visibles(&detail["findings"]), Vec::<String>::new());
    }
    for chemin in [
        format!("{CYCLES}/{cycle}/items"),
        RUBRIQUES.to_string(),
        AVANCES.to_string(),
        "/api/v1/payroll/employees".to_string(),
    ] {
        let (statut, corps) = paie.lire(&chemin, direction).await;
        assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
        assert_eq!(montants_visibles(&corps), Vec::<String>::new(), "{chemin}");
        assert_eq!(corps["amounts_visible"], false, "{chemin}");
        let (_, corps) = paie.lire(&chemin, &paie.comptable).await;
        assert!(
            !montants_visibles(&corps).is_empty(),
            "{chemin} : la comptable les voit"
        );
    }
    let (_, lignes) = paie
        .lire(&format!("{CYCLES}/{cycle}/items"), direction)
        .await;
    let ligne = &lignes["items"][0];
    assert_eq!(ligne["employee"]["display_name"], "Kabila Essai");
    assert_eq!(
        ligne["lines"][1]["label"], "Rubrique RET",
        "les rubriques restent lisibles"
    );
    let chemin = format!("/api/v1/payroll/contracts/{contrat}/components");
    let (statut, _) = paie.lire(&chemin, direction).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);

    // Le journal d'audit se lit sans `salary.read` : aucun montant n'y figure.
    let traces: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_array(before_data, after_data, metadata) FROM audit_events
         WHERE tenant_id = $1 AND action LIKE 'pay%'",
    )
    .bind(paie.banc.tenant)
    .fetch_all(&paie.banc.admin)
    .await
    .expect("audit");
    assert!(traces.len() >= 8);
    assert_eq!(
        montants_visibles(&Value::Array(traces)),
        Vec::<String>::new()
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_action_exige_sa_permission() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let retenue = paie.pourcentage(contrat, "RET", "deduction", "5").await;
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let enseignant = paie.banc.compte("ENSEIGNANT").await;
    let parent = paie.banc.compte("PARENT").await;
    let (comptable, direction) = (&paie.comptable, &paie.directeur);
    let version = paie.version(cycle).await;
    let motif = json!({ "reason": "Motif suffisant" });
    let interdits: Vec<(&Compte, &str, String, Option<Value>)> = vec![
        (&enseignant, "GET", CYCLES.into(), None),
        (&parent, "GET", CYCLES.into(), None),
        (&enseignant, "GET", format!("{CYCLES}/{cycle}/items"), None),
        (&enseignant, "GET", RUBRIQUES.into(), None),
        (&parent, "GET", AVANCES.into(), None),
        (&enseignant, "GET", "/api/v1/payroll/employees".into(), None),
        (direction, "POST", CYCLES.into(), Some(paie.mois())),
        (
            direction,
            "POST",
            format!("{CYCLES}/{cycle}/calculate"),
            Some(json!({})),
        ),
        (
            direction,
            "POST",
            format!("{CYCLES}/{cycle}/correct"),
            Some(motif.clone()),
        ),
        (
            comptable,
            "POST",
            format!("{CYCLES}/{cycle}/approve"),
            Some(json!({ "version": version })),
        ),
        (
            comptable,
            "POST",
            format!("{AVANCES}/{avance}/approve"),
            Some(json!({})),
        ),
        (
            &enseignant,
            "POST",
            format!("{CYCLES}/{cycle}/cancel"),
            Some(motif),
        ),
        (
            direction,
            "POST",
            format!("{RUBRIQUES}/{retenue}/apply"),
            Some(json!({ "effective_from": paie.debut })),
        ),
        (
            direction,
            "POST",
            RUBRIQUES.into(),
            Some(json!({ "code": "XX", "name": "Essai", "kind": "earning",
                          "calculation_type": "fixed" })),
        ),
    ];
    for (compte, methode, chemin, corps) in interdits {
        let (statut, reponse) = paie.banc.appeler(methode, &chemin, compte, corps).await;
        assert_eq!(
            statut,
            StatusCode::FORBIDDEN,
            "{methode} {chemin} : {reponse}"
        );
    }
    paie.approuver(cycle).await;
    let (statut, _) = paie
        .verser_par(cycle, direction, &Uuid::now_v7().to_string())
        .await;
    assert_eq!(
        statut,
        StatusCode::FORBIDDEN,
        "approuver ne permet pas de verser"
    );
    // Sans fiche d'employé, la liste personnelle est vide, jamais celle d'un autre.
    for compte in [&enseignant, &parent] {
        let (statut, corps) = paie.lire(MES_FICHES, compte).await;
        assert_eq!((statut, &corps["items"]), (StatusCode::OK, &json!([])));
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_et_ne_touche_rien() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let retenue = paie.pourcentage(contrat, "RET", "deduction", "5").await;
    let lien = paie
        .voir(&format!("/api/v1/payroll/contracts/{contrat}/components"))
        .await["items"][0]["id"]
        .clone();
    let avance = paie.avance(employe, 5_000).await;
    let cycle = paie.cycle_verse().await;
    let fiche = paie.lignes(cycle).await[0]["payslip"]["id"].clone();
    let (_, etranger) = paie.banc.autre_etablissement().await;
    let (lien, fiche) = (uuid(&lien), uuid(&fiche));
    let motif = json!({ "reason": "Motif suffisant" });
    let composants = format!("/api/v1/payroll/contracts/{contrat}/components");
    let essais: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", format!("{CYCLES}/{cycle}"), None),
        ("GET", format!("{CYCLES}/{cycle}/items"), None),
        (
            "POST",
            format!("{CYCLES}/{cycle}/calculate"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("{CYCLES}/{cycle}/approve"),
            Some(json!({ "version": 1 })),
        ),
        (
            "POST",
            format!("{CYCLES}/{cycle}/cancel"),
            Some(motif.clone()),
        ),
        (
            "POST",
            format!("{CYCLES}/{cycle}/correct"),
            Some(motif.clone()),
        ),
        ("GET", composants.clone(), None),
        (
            "POST",
            composants.clone(),
            Some(json!({ "component_id": retenue, "effective_from": paie.debut })),
        ),
        ("DELETE", format!("{composants}/{lien}"), None),
        (
            "POST",
            format!("{composants}/{lien}/end"),
            Some(json!({ "effective_to": paie.fin })),
        ),
        (
            "POST",
            format!("{AVANCES}/{avance}/approve"),
            Some(json!({})),
        ),
        ("POST", format!("{AVANCES}/{avance}/cancel"), Some(motif)),
        ("GET", format!("/api/v1/payroll/payslips/{fiche}"), None),
        ("GET", format!("/api/v1/payroll/payslips/{fiche}/pdf"), None),
        (
            "PUT",
            format!("{RUBRIQUES}/{retenue}"),
            Some(json!({ "code": "RET", "name": "Vol", "kind": "deduction",
                          "calculation_type": "percentage", "version": 1 })),
        ),
        (
            "POST",
            format!("{RUBRIQUES}/{retenue}/apply"),
            Some(json!({ "effective_from": paie.debut })),
        ),
    ];
    for (methode, chemin, corps) in essais {
        let (statut, reponse) = paie.banc.appeler(methode, &chemin, &etranger, corps).await;
        assert_eq!(
            statut,
            StatusCode::NOT_FOUND,
            "{methode} {chemin} : {reponse}"
        );
    }
    let versement = paie.versement(cycle).await;
    let (statut, _) = paie
        .verser_avec(cycle, &etranger, versement, &Uuid::now_v7().to_string())
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    for (chemin, corps) in [
        (
            format!("/api/v1/payroll/payslips/{fiche}/payment"),
            json!({ "payment_method_id": paie.mode, "reference": "VIR-9" }),
        ),
        (
            format!("/api/v1/payroll/payslips/{fiche}/payment/fail"),
            json!({ "reason": "Compte clôturé" }),
        ),
        (
            format!("{AVANCES}/{avance}/repay"),
            json!({ "amount_minor": 100, "reference": "REC-9" }),
        ),
    ] {
        let cle = Uuid::now_v7().to_string();
        let entetes = [
            ("Idempotency-Key", cle.as_str()),
            ("X-Step-Up-Token", &paie.banc.confirmation(&etranger)),
        ];
        let (statut, reponse) = paie
            .banc
            .appeler_avec("POST", &chemin, &etranger, Some(corps), &entetes)
            .await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin} : {reponse}");
    }
    let (statut, corps) = paie
        .poster(
            AVANCES,
            &etranger,
            json!({ "employee_id": employe, "amount_minor": 100, "currency": "USD",
                    "reason": "Autre école" }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    for chemin in [
        CYCLES,
        RUBRIQUES,
        AVANCES,
        MES_FICHES,
        "/api/v1/payroll/employees",
    ] {
        let (statut, corps) = paie.lire(chemin, &etranger).await;
        assert_eq!(
            (statut, &corps["items"]),
            (StatusCode::OK, &json!([])),
            "{chemin}"
        );
    }
    // Écarter l'employé d'un autre établissement est refusé.
    let (_, corps) = paie.poster(CYCLES, &etranger, paie.mois()).await;
    let (statut, _) = paie
        .poster(
            &format!("{CYCLES}/{}/calculate", uuid(&corps["id"])),
            &etranger,
            json!({ "exclusions": [{ "employee_id": employe, "reason": "Hors école" }] }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_n_ouvre_pas_la_paie() {
    let paie = Paie::nouvelle().await;
    let (employe, contrat) = paie.salarie("Kabila", 40_000).await;
    let verse = paie.cycle_verse().await;
    let fiche: Uuid = sqlx::query_scalar("SELECT id FROM payslips WHERE tenant_id = $1")
        .bind(paie.banc.tenant)
        .fetch_one(&paie.banc.admin)
        .await
        .expect("fiche");
    let limitee = paie.comptable_limitee().await;
    for chemin in [
        CYCLES.to_string(),
        format!("{CYCLES}/{verse}"),
        format!("{CYCLES}/{verse}/items"),
        RUBRIQUES.to_string(),
        AVANCES.to_string(),
        "/api/v1/payroll/employees".to_string(),
        format!("/api/v1/payroll/contracts/{contrat}/components"),
    ] {
        let (statut, corps) = paie.lire(&chemin, &limitee).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin} : {corps}");
    }
    for (chemin, corps) in [
        (CYCLES, paie.mois()),
        (
            AVANCES,
            json!({ "employee_id": employe, "amount_minor": 100, "currency": "USD",
                    "reason": "Hors de sa portée" }),
        ),
    ] {
        let (statut, corps) = paie.poster(chemin, &limitee, corps).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{chemin} : {corps}");
    }
    let (statut, corps) = paie
        .lire(&format!("/api/v1/payroll/payslips/{fiche}"), &limitee)
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");
    // Ses propres fiches ne dépendent d'aucun rôle.
    let (statut, _) = paie.lire(MES_FICHES, &limitee).await;
    assert_eq!(statut, StatusCode::OK);

    // Un second rôle, sans `salary.read`, n'hérite pas des montants du premier.
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         VALUES (gen_random_uuid(), $1, $2, 'system', 'DIRECTEUR', $3)",
    )
    .bind(paie.banc.tenant)
    .bind(limitee.membership_id)
    .bind(paie.banc.directeur.user_id)
    .execute(&paie.banc.admin)
    .await
    .expect("second rôle");
    let (statut, corps) = paie.lire("/api/v1/payroll/employees", &limitee).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(montants_visibles(&corps), Vec::<String>::new());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn diriger_une_classe_ne_permet_pas_d_annuler_une_paie_approuvee() {
    let paie = Paie::nouvelle().await;
    let (employe, _) = paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    paie.approuver(cycle).await;
    let avance = paie.avance(employe, 5_000).await;
    // La comptable prépare la paie de l'école ; elle dirige aussi une classe.
    let attribution = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         VALUES ($1, $2, $3, 'system', 'DIRECTEUR', $4)",
    )
    .bind(attribution)
    .bind(paie.banc.tenant)
    .bind(paie.comptable.membership_id)
    .bind(paie.banc.directeur.user_id)
    .execute(&paie.banc.admin)
    .await
    .expect("second rôle");
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         VALUES (gen_random_uuid(), $1, $2, 'class', $3)",
    )
    .bind(paie.banc.tenant)
    .bind(attribution)
    .bind(paie.banc.ecole().await.classe_a)
    .execute(&paie.banc.admin)
    .await
    .expect("portée");
    let (statut, corps) = paie
        .poster(
            &format!("{AVANCES}/{avance}/cancel"),
            &paie.comptable,
            json!({ "reason": "Je reviens sur l'approbation" }),
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
    // Elle peut demander l'annulation de la paie, pas l'approuver.
    let inverse = paie.demander_annulation(cycle).await;
    let (statut, corps) = paie.approuver_par(inverse, &paie.comptable).await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
    let corps = paie.voir(&format!("{CYCLES}/{cycle}")).await;
    assert_eq!(corps["status"], "approved");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn verser_sans_voir_les_salaires_ne_les_revele_pas_par_une_dette() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let inverse = paie.annuler(paie.cycle_verse().await).await;
    let dettes = paie
        .voir(&format!("{AVANCES}?origin_run_id={inverse}"))
        .await;
    let dette = uuid(&dettes["items"][0]["id"]);
    // Rôle propre à l'école : il verse, sans la permission `salary.read`.
    let payeur = paie.banc.compte_sans_role().await;
    sqlx::query(
        "WITH r AS (
             INSERT INTO custom_roles
                 (id, tenant_id, code, name, description, created_by, updated_by)
             VALUES (gen_random_uuid(), $1, 'PAYEUR', 'Payeur', 'Rôle de test', $2, $2)
             RETURNING id, tenant_id),
         p AS (
             INSERT INTO custom_role_permissions (id, tenant_id, role_id, permission_code)
             SELECT gen_random_uuid(), tenant_id, id, x.code
             FROM r, unnest(ARRAY['payroll.read', 'payroll.pay']) AS x(code))
         INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
         SELECT gen_random_uuid(), tenant_id, $3, 'custom', id, $2 FROM r",
    )
    .bind(paie.banc.tenant)
    .bind(paie.banc.directeur.user_id)
    .bind(payeur.membership_id)
    .execute(&paie.banc.admin)
    .await
    .expect("rôle de l'école");
    let (statut, corps) = paie
        .banc
        .appeler_avec(
            "POST",
            &format!("{AVANCES}/{dette}/repay"),
            &payeur,
            Some(json!({ "amount_minor": 40_001, "reference": "REC-9" })),
            &[
                ("Idempotency-Key", &Uuid::now_v7().to_string()),
                ("X-Step-Up-Token", &paie.banc.confirmation(&payeur)),
            ],
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("ADVANCE_REPAYMENT_TOO_HIGH")
        )
    );
    assert_eq!(montants_visibles(&corps), Vec::<String>::new(), "{corps}");
}

async fn choisir_mot_de_passe(paie: &Paie, compte: &Compte, mot_de_passe: &str) {
    let hachage = iam::hash_password(mot_de_passe).expect("hachage");
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(compte.user_id)
        .bind(hachage)
        .execute(&paie.banc.admin)
        .await
        .expect("mot de passe");
}

async fn confirmer(paie: &Paie, compte: &Compte, mot_de_passe: &str) -> String {
    let (statut, corps) = paie
        .poster(
            "/api/v1/auth/step-up",
            compte,
            json!({ "password": mot_de_passe }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["step_up_token"].as_str().expect("jeton").to_string()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn approuver_et_verser_demandent_a_chacun_de_confirmer_son_identite() {
    let paie = Paie::nouvelle().await;
    paie.salarie("Kabila", 40_000).await;
    let cycle = paie.cycle().await;
    paie.calculer(cycle).await;
    let mot_de_passe = Uuid::now_v7().to_string();
    for compte in [&paie.directeur, &paie.payeuse] {
        choisir_mot_de_passe(&paie, compte, &mot_de_passe).await;
    }
    let approbation = json!({ "version": paie.version(cycle).await });
    let chemin = format!("{CYCLES}/{cycle}/approve");
    // Sans second facteur non plus, une session ouverte ne suffit pas.
    let (statut, corps) = paie
        .banc
        .appeler("POST", &chemin, &paie.directeur, Some(approbation.clone()))
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::UNAUTHORIZED, &json!("STEP_UP_REQUIRED"))
    );

    // Le jeton d'un autre compte ne vaut rien.
    let etranger = confirmer(&paie, &paie.payeuse, &mot_de_passe).await;
    let jeton = confirmer(&paie, &paie.directeur, &mot_de_passe).await;
    for (jeton, attendu) in [
        (&etranger, StatusCode::UNAUTHORIZED),
        (&jeton, StatusCode::OK),
    ] {
        let (statut, corps) = paie
            .banc
            .appeler_avec(
                "POST",
                &chemin,
                &paie.directeur,
                Some(approbation.clone()),
                &[("X-Step-Up-Token", jeton)],
            )
            .await;
        assert_eq!(statut, attendu, "{corps}");
    }

    let cle = Uuid::now_v7().to_string();
    let (statut, corps) = paie
        .banc
        .appeler_avec(
            "POST",
            &format!("{CYCLES}/{cycle}/pay"),
            &paie.payeuse,
            Some(paie.versement(cycle).await),
            &[("Idempotency-Key", &cle)],
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::UNAUTHORIZED, &json!("STEP_UP_REQUIRED"))
    );
    let (statut, corps) = paie
        .banc
        .appeler_avec(
            "POST",
            &format!("{CYCLES}/{cycle}/pay"),
            &paie.payeuse,
            Some(paie.versement(cycle).await),
            &[("Idempotency-Key", &cle), ("X-Step-Up-Token", &etranger)],
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}
