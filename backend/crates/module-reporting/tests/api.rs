//! Tests d'intégration des tableaux de bord, rapports et exports (E-17).
//! Les données des autres modules sont insérées en SQL.

use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate, Weekday};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

const BASE: &str = "/api/v1/reports";

#[path = "api/change.rs"]
mod change;
#[path = "api/classeur.rs"]
mod classeur;
#[path = "api/personnel_et_paie.rs"]
mod personnel_et_paie;

async fn banc() -> (Banc, Ecole) {
    let banc = Banc::nouveau(module_reporting::routes()).await;
    let ecole = banc.ecole().await;
    (banc, ecole)
}

/// Exécute une préparation ; `$1` est l'établissement, `$2`… les références.
async fn sql(banc: &Banc, requete: &'static str, references: &[Uuid]) {
    let mut preparee = sqlx::query(requete).bind(banc.tenant);
    for reference in references {
        preparee = preparee.bind(*reference);
    }
    preparee
        .execute(&banc.admin)
        .await
        .unwrap_or_else(|err| panic!("préparation : {err}\n{requete}"));
}

async fn lire(banc: &Banc, chemin: &str, compte: &Compte) -> Value {
    let (statut, corps) = banc
        .appeler("GET", &format!("{BASE}/{chemin}"), compte, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{chemin} : {corps}");
    corps
}

async fn refus(banc: &Banc, chemin: &str, compte: &Compte) -> (StatusCode, String) {
    let (statut, corps) = banc
        .appeler("GET", &format!("{BASE}/{chemin}"), compte, None)
        .await;
    let code = corps["code"].as_str().unwrap_or_default().to_string();
    (statut, code)
}

async fn aujourdhui(banc: &Banc) -> NaiveDate {
    sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Africa/Kinshasa')::date")
        .fetch_one(&banc.admin)
        .await
        .expect("jour")
}

fn action<'a>(accueil: &'a Value, code: &str) -> Option<&'a Value> {
    accueil["actions"]
        .as_array()
        .expect("actions")
        .iter()
        .find(|action| action["code"] == code)
}

fn codes(liste: &Value) -> Vec<&str> {
    liste
        .as_array()
        .expect("liste")
        .iter()
        .filter_map(|element| element["code"].as_str())
        .collect()
}

fn chiffre<'a>(accueil: &'a Value, code: &str) -> &'a Value {
    accueil["indicators"]
        .as_array()
        .expect("indicateurs")
        .iter()
        .find(|indicateur| indicateur["code"] == code)
        .unwrap_or_else(|| panic!("indicateur {code} absent : {}", accueil["indicators"]))
}

fn tableau<'a>(rapport: &'a Value, code: &str) -> &'a Value {
    rapport["tables"]
        .as_array()
        .expect("tableaux")
        .iter()
        .find(|tableau| tableau["code"] == code)
        .unwrap_or_else(|| panic!("tableau {code} absent : {}", rapport["tables"]))
}

/// Valeurs de la première ligne où `cle` vaut `valeur`.
fn ligne<'a>(tableau: &'a Value, cle: &str, valeur: &str) -> &'a Value {
    tableau["rows"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| &ligne["values"])
        .find(|valeurs| valeurs[cle] == valeur)
        .unwrap_or_else(|| panic!("ligne {cle}={valeur} absente : {tableau}"))
}

fn montant(mineur: i64, devise: &str) -> Value {
    json!({ "amount_minor": mineur, "currency": devise })
}

/// Évaluation passée de la période ouverte en Mathématiques (classe A) : deux
/// notes saisies et une absence pour quatre élèves, donc une note manquante.
async fn evaluation(banc: &Banc, ecole: &Ecole) -> Uuid {
    let (categorie, evaluation) = (Uuid::now_v7(), Uuid::now_v7());
    let auteur = ecole.enseignant.user_id;
    sql(
        banc,
        "INSERT INTO evaluation_categories (tenant_id, id, academic_year_id, code, name, kind)
         VALUES ($1, $2, $3, 'TJ', 'Travaux journaliers', 'continuous')",
        &[categorie, ecole.annee],
    )
    .await;
    sql(
        banc,
        "INSERT INTO evaluations (tenant_id, id, academic_year_id, class_subject_id, period_id,
                                  category_id, title, evaluation_date, max_score, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, 'Interrogation', DATE '2026-11-20', 20, $7)",
        &[
            evaluation,
            ecole.annee,
            ecole.cours_a[0],
            ecole.periodes[1],
            categorie,
            auteur,
        ],
    )
    .await;
    for (rang, valeur) in ["15", "8", "absent"].into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, score, is_absent,
                                entered_by)
             VALUES ($1, $2, $3, $4, CASE WHEN $5 = 'absent' THEN NULL ELSE $5::numeric END,
                     $5 = 'absent', $6)",
        )
        .bind(Uuid::now_v7())
        .bind(banc.tenant)
        .bind(evaluation)
        .bind(ecole.eleves_a[rang].inscription)
        .bind(valeur)
        .bind(auteur)
        .execute(&banc.admin)
        .await
        .expect("note");
    }
    evaluation
}

/// Bulletin de la période 1.
async fn bulletin(
    banc: &Banc,
    ecole: &Ecole,
    (inscription, classe): (Uuid, Uuid),
    statut: &str,
    pourcentage: &str,
    rang: i32,
) {
    let modele: Uuid = sqlx::query_scalar(
        "INSERT INTO report_card_templates (id, tenant_id, name, created_by)
         VALUES (gen_random_uuid(), $1, 'Bulletin', $2)
         ON CONFLICT ON CONSTRAINT report_card_templates_unique DO UPDATE SET name = 'Bulletin'
         RETURNING id",
    )
    .bind(banc.tenant)
    .bind(banc.directeur.user_id)
    .fetch_one(&banc.admin)
    .await
    .expect("modèle");
    sqlx::query(
        "INSERT INTO report_cards
             (id, tenant_id, number, enrollment_id, academic_year_id, class_id, period_id,
              report_card_type, template_id, template_version, status, subject_count,
              general_total, general_max, general_percentage, rank, class_size, decision, snapshot,
              checksum, generated_by)
         VALUES (gen_random_uuid(), $1, gen_random_uuid()::text, $2, $3, $4, $5, 'periodic', $6, 1,
                 $7, 3, $8::numeric, 100, $8::numeric, $9, 4, 'Réussi', '{}', 'x', $10)",
    )
    .bind(banc.tenant)
    .bind(inscription)
    .bind(ecole.annee)
    .bind(classe)
    .bind(ecole.periodes[0])
    .bind(modele)
    .bind(statut)
    .bind(pourcentage)
    .bind(rang)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("bulletin");
}

/// Modes de paiement, taux, factures et paiements dans les deux devises :
/// - facture de 100 USD, première tranche de 50 échue, 20 USD réglés ;
/// - facture de 280 000 CDF, échue et impayée, d'un élève de la classe B ;
/// - aujourd'hui : 20 USD en espèces et 56 000 CDF par M-Pesa (20 USD figés).
struct Argent {
    especes: Uuid,
}

async fn argent(banc: &Banc, ecole: &Ecole) -> Argent {
    let auteur = banc.directeur.user_id;
    let (especes, mpesa, taux) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let (usd, cdf) = (Uuid::now_v7(), Uuid::now_v7());
    sql(
        banc,
        "INSERT INTO payment_methods (tenant_id, id, code, name, kind)
         VALUES ($1, $2, 'ESP', 'Espèces', 'cash'), ($1, $3, 'MPESA', 'M-Pesa', 'mobile_money')",
        &[especes, mpesa],
    )
    .await;
    sql(
        banc,
        "INSERT INTO exchange_rates (tenant_id, id, from_currency, to_currency, rate, effective_at,
                                     source, status, entered_by, validated_by, validated_at)
         VALUES ($1, $2, 'USD', 'CDF', 2800, now() - interval '1 day', 'BCC', 'locked', $3, $3,
                 now())",
        &[taux, auteur],
    )
    .await;
    for (facture, eleve) in [(usd, &ecole.eleves_a[0]), (cdf, &ecole.eleves_b[0])] {
        sql(
            banc,
            "INSERT INTO invoices (tenant_id, id, academic_year_id, student_id, enrollment_id,
                                   currency, created_by, issue_date)
             VALUES ($1, $2, $3, $4, $5, 'USD', $6, DATE '2026-09-10')",
            &[facture, ecole.annee, eleve.id, eleve.inscription, auteur],
        )
        .await;
    }
    sql(
        banc,
        "UPDATE invoices SET currency = 'CDF' WHERE tenant_id = $1 AND id = $2",
        &[cdf],
    )
    .await;
    sql(
        banc,
        "INSERT INTO invoice_installments
             (tenant_id, id, invoice_id, sequence, label, due_date, amount_minor)
         VALUES ($1, gen_random_uuid(), $2, 1, 'Tranche 1', current_date - 30, 5000),
                ($1, gen_random_uuid(), $2, 2, 'Tranche 2', current_date + 300, 5000),
                ($1, gen_random_uuid(), $3, 1, 'Tranche 1', current_date - 10, 280000)",
        &[usd, cdf],
    )
    .await;
    sql(
        banc,
        "UPDATE invoices SET status = 'issued', number = id::text, due_date = current_date + 300,
                subtotal_minor = CASE currency WHEN 'USD' THEN 10000 ELSE 280000 END,
                total_minor = CASE currency WHEN 'USD' THEN 10000 ELSE 280000 END
         WHERE tenant_id = $1 AND id IN ($2, $3)",
        &[usd, cdf],
    )
    .await;
    let paiement = Uuid::now_v7();
    sql(
        banc,
        "INSERT INTO payments (tenant_id, id, academic_year_id, number, student_id, payer_name,
                               amount_minor, currency, payment_method_id, base_currency,
                               base_amount_minor, cashier_user_id)
         VALUES ($1, $2, $3, 'PAI-1', $4, 'Mère', 2000, 'USD', $5, 'USD', 2000, $6)",
        &[paiement, ecole.annee, ecole.eleves_a[0].id, especes, auteur],
    )
    .await;
    sql(
        banc,
        "INSERT INTO payments (tenant_id, id, academic_year_id, number, student_id, payer_name,
                               amount_minor, currency, payment_method_id, base_currency,
                               base_amount_minor, exchange_rate_id, cashier_user_id)
         VALUES ($1, gen_random_uuid(), $2, 'PAI-2', $3, 'Père', 56000, 'CDF', $4, 'USD', 2000,
                 $5, $6)",
        &[ecole.annee, ecole.eleves_b[0].id, mpesa, taux, auteur],
    )
    .await;
    // Annulé : jamais compté.
    sql(
        banc,
        "INSERT INTO payments (tenant_id, id, academic_year_id, number, student_id, payer_name,
                               amount_minor, currency, payment_method_id, base_currency,
                               base_amount_minor, cashier_user_id, status, reversed_at,
                               reversed_by, reversal_reason)
         VALUES ($1, gen_random_uuid(), $2, 'PAI-3', $3, 'Erreur', 999900, 'USD', $4, 'USD',
                 999900, $5, 'reversed', now(), $5, 'Erreur de saisie')",
        &[ecole.annee, ecole.eleves_a[1].id, especes, auteur],
    )
    .await;
    sql(
        banc,
        "INSERT INTO payment_allocations (tenant_id, id, payment_id, invoice_id,
                                          amount_payment_minor, amount_invoice_minor,
                                          amount_base_minor)
         VALUES ($1, gen_random_uuid(), $2, $3, 2000, 2000, 2000)",
        &[paiement, usd],
    )
    .await;
    sqlx::query("SELECT finance_recalculer_facture($1, $2)")
        .bind(banc.tenant)
        .bind(usd)
        .execute(&banc.admin)
        .await
        .expect("recalcul");
    Argent { especes }
}

/// Appel validé en classe A (un absent, un justifié, un retard sur quatre) et
/// appel commencé, non validé, en classe B, au même jour.
async fn appels(banc: &Banc, ecole: &Ecole, jour: NaiveDate) {
    for (classe, eleves, statut) in [
        (ecole.classe_a, &ecole.eleves_a, "submitted"),
        (ecole.classe_b, &ecole.eleves_b, "open"),
    ] {
        let seance = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO attendance_sessions
                 (id, tenant_id, academic_year_id, class_id, session_date, status, taken_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(seance)
        .bind(banc.tenant)
        .bind(ecole.annee)
        .bind(classe)
        .bind(jour)
        .bind(statut)
        .bind(banc.directeur.user_id)
        .execute(&banc.admin)
        .await
        .expect("séance");
        for (eleve, pointage) in
            eleves
                .iter()
                .zip(["absent", "absent_justified", "late", "present"])
        {
            sqlx::query(
                "INSERT INTO attendance_records
                     (id, tenant_id, session_id, enrollment_id, status, minutes_late, recorded_by)
                 VALUES (gen_random_uuid(), $1, $2, $3, $4,
                         CASE WHEN $4 = 'late' THEN 12 END, $5)",
            )
            .bind(banc.tenant)
            .bind(seance)
            .bind(eleve.inscription)
            .bind(pointage)
            .bind(banc.directeur.user_id)
            .execute(&banc.admin)
            .await
            .expect("pointage");
        }
    }
}

/// Rôle personnalisé limité à une classe.
async fn compte_limite(banc: &Banc, classe: Uuid, permissions: &[&str]) -> Compte {
    let compte = banc.compte_sans_role().await;
    let role = Uuid::now_v7();
    let auteur = banc.directeur.user_id;
    sql(
        banc,
        "INSERT INTO custom_roles (tenant_id, id, code, name, description, created_by, updated_by)
         VALUES ($1, $2, 'R' || upper(replace($2::text, '-', '')), 'Limité', 'Une classe', $3, $3)",
        &[role, auteur],
    )
    .await;
    for permission in permissions {
        sqlx::query(
            "INSERT INTO custom_role_permissions (id, tenant_id, role_id, permission_code)
             VALUES (gen_random_uuid(), $1, $2, $3)",
        )
        .bind(banc.tenant)
        .bind(role)
        .bind(permission)
        .execute(&banc.admin)
        .await
        .expect("permission");
    }
    sql(
        banc,
        "INSERT INTO custom_role_scopes (id, tenant_id, role_id, scope_type, scope_id)
         VALUES (gen_random_uuid(), $1, $2, 'class', $3)",
        &[role, classe],
    )
    .await;
    sql(
        banc,
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
         VALUES (gen_random_uuid(), $1, $2, 'custom', $3, $4)",
        &[compte.membership_id, role, auteur],
    )
    .await;
    compte
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_direction_voit_ce_qui_demande_une_action_avec_son_lien() {
    let (banc, ecole) = banc().await;
    let comptable = banc.compte("COMPTABLE").await;
    evaluation(&banc, &ecole).await;
    let (b, inscription_b) = (ecole.classe_b, |rang: usize| {
        ecole.eleves_b[rang].inscription
    });
    bulletin(&banc, &ecole, (inscription_b(0), b), "reviewed", "70", 1).await;
    bulletin(&banc, &ecole, (inscription_b(1), b), "generated", "40", 2).await;
    argent(&banc, &ecole).await;
    let rubrique = Uuid::now_v7();
    sql(
        &banc,
        "INSERT INTO expense_categories (tenant_id, id, code, name) VALUES ($1, $2, 'F', 'Fournitures')",
        &[rubrique],
    )
    .await;
    // Une demande du comptable, une du directeur lui-même : il n'en décide qu'une.
    for auteur in [comptable.user_id, banc.directeur.user_id] {
        sql(
            &banc,
            "INSERT INTO expenses (tenant_id, id, academic_year_id, number, category_id,
                                   description, amount_minor, currency, base_amount_minor,
                                   expense_date, status, created_by)
             VALUES ($1, gen_random_uuid(), $2, gen_random_uuid()::text, $3, 'Craies', 500, 'USD',
                     500, current_date, 'submitted', $4)",
            &[ecole.annee, rubrique, auteur],
        )
        .await;
    }
    // De celle-ci il a déjà donné le premier des deux accords : le second n'est
    // pas à lui.
    sql(
        &banc,
        "INSERT INTO expenses (tenant_id, id, academic_year_id, number, category_id, description,
                               amount_minor, currency, base_amount_minor, expense_date, status,
                               created_by, approvals_required, first_approved_by, first_approved_at)
         VALUES ($1, gen_random_uuid(), $2, 'DEP-TOIT', $3, 'Toiture', 900000, 'USD', 900000,
                 current_date, 'submitted', $4, 2, $5, now())",
        &[
            ecole.annee,
            rubrique,
            comptable.user_id,
            banc.directeur.user_id,
        ],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO absence_justifications
             (tenant_id, id, enrollment_id, start_date, end_date, reason, submitted_by)
         VALUES ($1, gen_random_uuid(), $2, current_date, current_date, 'Fièvre', $3)",
        &[ecole.eleves_a[0].inscription, ecole.parent.user_id],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, status, created_by)
         VALUES ($1, gen_random_uuid(), 'Novembre', DATE '2026-11-01', DATE '2026-11-30', 'USD',
                 'calculated', $2)",
        &[comptable.user_id],
    )
    .await;
    let caisse = Uuid::now_v7();
    sql(
        &banc,
        "INSERT INTO cash_registers (tenant_id, id, code, name, currency)
         VALUES ($1, $2, 'C1', 'Caisse centrale', 'USD')",
        &[caisse],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO cash_sessions (tenant_id, id, cash_register_id, cashier_user_id, opened_at,
                                    opening_balance_minor)
         VALUES ($1, gen_random_uuid(), $2, $3, now() - interval '2 days', 0)",
        &[caisse, comptable.user_id],
    )
    .await;

    let accueil = lire(&banc, "dashboard", &banc.directeur).await;
    assert_eq!(accueil["view"], "management");
    let attendu = |code: &str, nombre: i64, lien: &str| {
        let action = action(&accueil, code)
            .unwrap_or_else(|| panic!("{code} absent : {}", accueil["actions"]));
        assert_eq!(action["count"], nombre, "{action}");
        assert_eq!(action["href"], lien, "{action}");
        action.clone()
    };
    let caisse = attendu("cash_session_open", 1, "/finances/caisse");
    assert_eq!(caisse["priority"], "high");
    assert_eq!(caisse["title"], "1 caisse non clôturée");
    attendu("payroll_to_approve", 1, "/personnel/paie");
    attendu(
        "expenses_to_approve",
        1,
        "/finances/depenses?status=submitted",
    );
    attendu(
        "justifications_to_review",
        1,
        "/scolarite/presences?onglet=justificatifs&status=pending",
    );
    let notes = attendu("marks_missing", 1, "/enseignement/notes-manquantes");
    assert_eq!(
        notes["detail"],
        "1 évaluation dans 1 classe · Période 2, jusqu'au 30/01/2027"
    );
    // Le lien ouvre la première classe concernée, sur la bonne période.
    let bulletins = format!(
        "/enseignement/bulletins?class_id={}&period_id={}",
        ecole.classe_b, ecole.periodes[0]
    );
    attendu("report_cards_to_publish", 1, &bulletins);
    attendu("report_cards_to_review", 1, &bulletins);
    // Classe B : titulaire désigné mais secondaire, ses trois cours restent à pourvoir.
    let cours = attendu("courses_without_teacher", 3, "/personnel/affectations");
    assert_eq!(cours["detail"], "1re Électronique B");
    let titulaire = attendu("classes_without_homeroom", 1, "/personnel/affectations");
    assert_eq!(titulaire["detail"], "1re Électronique A");
    let retard = attendu("invoices_overdue", 2, "/finances/factures?overdue=true");
    assert_eq!(
        retard["detail"], "2 élèves · 30,00 USD et 280\u{a0}000 CDF",
        "un montant par devise, première tranche seulement"
    );

    let jour = aujourdhui(&banc).await;
    let appel = action(&accueil, "attendance_missing");
    if jour.weekday() == Weekday::Sun {
        assert!(appel.is_none(), "aucun appel n'est attendu le dimanche");
    } else {
        assert_eq!(appel.expect("appels manquants")["count"], 2);
    }

    assert_eq!(chiffre(&accueil, "students")["value"], 6);
    assert_eq!(chiffre(&accueil, "results")["value"], Value::Null);
    let reste = chiffre(&accueil, "outstanding");
    assert_eq!(reste["amounts"][0]["currency"], "USD");
    assert_eq!(reste["amounts"][0]["amount_minor"], 8_000);
    assert_eq!(reste["amounts"][0]["rate"], "20.0000");
    assert_eq!(reste["amounts"][1]["amount_minor"], 280_000);
    for indicateur in accueil["indicators"].as_array().expect("indicateurs") {
        assert!(indicateur["definition"].is_string(), "{indicateur}");
        assert!(indicateur["href"].is_string(), "{indicateur}");
    }
    assert!(accueil["indicators"].as_array().expect("liste").len() <= 4);
}

/// L'écran des bulletins nomme l'année « annuel » : un autre mot ouvrait une page vide.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_annuel_a_publier_ouvre_l_ecran_de_l_annee() {
    let (banc, ecole) = banc().await;
    let cible = (ecole.eleves_b[0].inscription, ecole.classe_b);
    bulletin(&banc, &ecole, cible, "reviewed", "70", 1).await;
    sql(
        &banc,
        "UPDATE report_cards SET period_id = NULL, report_card_type = 'annual'
         WHERE tenant_id = $1",
        &[],
    )
    .await;
    let accueil = lire(&banc, "dashboard", &banc.directeur).await;
    let action = action(&accueil, "report_cards_to_publish").expect("à publier");
    assert_eq!(
        action["href"],
        format!(
            "/enseignement/bulletins?class_id={}&period_id=annuel",
            ecole.classe_b
        )
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_role_a_son_accueil_et_rien_de_plus() {
    let (banc, ecole) = banc().await;
    evaluation(&banc, &ecole).await;
    argent(&banc, &ecole).await;
    let jour = aujourdhui(&banc).await;
    appels(&banc, &ecole, jour).await;

    let prefet = lire(&banc, "dashboard", &banc.compte("PREFET_ETUDES").await).await;
    assert_eq!(prefet["view"], "management");
    assert!(action(&prefet, "invoices_overdue").is_none());
    assert!(action(&prefet, "marks_missing").is_some());
    assert!(codes(&prefet["indicators"]).contains(&"marks_entered"));
    assert!(!codes(&prefet["indicators"]).contains(&"outstanding"));
    // Trois saisies sur quatre attendues : une absence saisie compte.
    assert_eq!(chiffre(&prefet, "marks_entered")["value"], "75.0000");

    let comptable = lire(&banc, "dashboard", &banc.compte("COMPTABLE").await).await;
    assert_eq!(comptable["view"], "finance");
    for interdit in [
        "marks_missing",
        "attendance_missing",
        "classes_without_homeroom",
    ] {
        assert!(action(&comptable, interdit).is_none(), "{interdit}");
    }
    assert!(action(&comptable, "invoices_overdue").is_some());
    assert_eq!(comptable["chart"]["code"], "collections");
    assert_eq!(comptable["cash"]["exchange_rate"]["rate"], "2800");

    let surveillant = lire(&banc, "dashboard", &banc.compte("SURVEILLANT").await).await;
    assert_eq!(surveillant["view"], "attendance");
    assert_eq!(
        codes(&surveillant["indicators"]),
        ["attendance", "absences", "late"]
    );
    // Quatre pointages validés : un absent et un justifié, donc 50 % de présence.
    assert_eq!(chiffre(&surveillant, "attendance")["value"], "50.0000");
    assert_eq!(chiffre(&surveillant, "absences")["value"], 2);
    assert_eq!(surveillant["cash"], Value::Null);

    let enseignant = lire(&banc, "dashboard", &ecole.enseignant).await;
    assert_eq!(enseignant["view"], "teacher");
    assert_eq!(enseignant["indicators"], json!([]));
    assert_eq!(enseignant["chart"], Value::Null);
    assert_eq!(
        action(&enseignant, "marks_missing").expect("notes")["count"],
        1
    );
    // Il n'enseigne pas en classe B, dont l'appel n'est pas validé.
    assert!(action(&enseignant, "attendance_missing").is_none());
    let collegue = lire(&banc, "dashboard", &ecole.enseignant_b).await;
    assert!(action(&collegue, "marks_missing").is_none());

    for compte in [&ecole.parent, &ecole.eleve] {
        let famille = lire(&banc, "dashboard", compte).await;
        assert_eq!(famille["view"], "family");
        assert_eq!(famille["actions"], json!([]));
        assert_eq!(famille["indicators"], json!([]));
        assert_eq!(famille["day"], Value::Null);
    }
    let sans_role = lire(&banc, "dashboard", &banc.compte_sans_role().await).await;
    assert_eq!(sans_role["view"], "basic");
    assert_eq!(sans_role["actions"], json!([]));
    assert_eq!(sans_role["indicators"], json!([]));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_journee_de_l_enseignant_suit_l_emploi_du_temps_publie() {
    let (banc, ecole) = banc().await;
    let evaluation = evaluation(&banc, &ecole).await;
    let auteur = banc.directeur.user_id;
    let (horaire, premier, second) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sql(
        &banc,
        "INSERT INTO time_slots (tenant_id, id, day_of_week, start_time, end_time, label)
         SELECT $1, x.id, extract(isodow FROM now() AT TIME ZONE 'Africa/Kinshasa'), x.debut,
                x.debut + interval '50 minutes', 'Cours'
         FROM (VALUES ($2::uuid, TIME '07:30'), ($3, TIME '08:20')) x(id, debut)",
        &[premier, second],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO timetables (tenant_id, id, academic_year_id, class_id, status, created_by)
         VALUES ($1, $2, $3, $4, 'draft', $5)",
        &[horaire, ecole.annee, ecole.classe_a, auteur],
    )
    .await;
    for (cours, enseignant, creneau) in [
        (ecole.cours_a[0], ecole.enseignant_id, premier),
        (ecole.cours_a[2], ecole.enseignant_b_id, second),
    ] {
        sql(
            &banc,
            "INSERT INTO timetable_entries
                 (tenant_id, id, timetable_id, class_subject_id, teacher_id, time_slot_id)
             VALUES ($1, gen_random_uuid(), $2, $3, $4, $5)",
            &[horaire, cours, enseignant, creneau],
        )
        .await;
    }
    let brouillon = lire(&banc, "dashboard", &ecole.enseignant).await;
    assert_eq!(
        brouillon["day"]["courses"],
        json!([]),
        "brouillon invisible"
    );
    sql(
        &banc,
        "UPDATE timetables SET status = 'published' WHERE tenant_id = $1 AND id = $2",
        &[horaire],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO attendance_sessions
             (tenant_id, id, academic_year_id, class_id, session_date, session_type, time_slot_id,
              status, taken_by)
         VALUES ($1, gen_random_uuid(), $2, $3, (now() AT TIME ZONE 'Africa/Kinshasa')::date,
                 'course', $4, 'submitted', $5)",
        &[
            ecole.annee,
            ecole.classe_a,
            premier,
            ecole.enseignant.user_id,
        ],
    )
    .await;

    let journee = lire(&banc, "dashboard", &ecole.enseignant).await["day"].clone();
    let cours = journee["courses"].as_array().expect("cours");
    assert_eq!(cours.len(), 1, "seulement ses cours : {journee}");
    assert_eq!(cours[0]["start_time"], "07:30");
    assert_eq!(cours[0]["subject"], "Mathématiques");
    assert_eq!(cours[0]["attendance"], "done");
    assert_eq!(journee["classes"][0]["student_count"], 4);
    assert_eq!(journee["classes"][0]["is_homeroom"], false);
    assert_eq!(journee["evaluations_total"], 1);
    assert_eq!(
        journee["evaluations"][0]["href"],
        format!("/enseignement/evaluations/{evaluation}")
    );

    // Cette classe n'a que des appels de cours : rien n'y réclame celui de la journée,
    // jusqu'au jour où l'école en fait un.
    assert_eq!(journee["classes"][0]["attendance"], "done");
    sql(
        &banc,
        "INSERT INTO attendance_sessions
             (tenant_id, id, academic_year_id, class_id, session_date, status, taken_by)
         VALUES ($1, gen_random_uuid(), $2, $3,
                 (now() AT TIME ZONE 'Africa/Kinshasa')::date - 1, 'submitted', $4)",
        &[ecole.annee, ecole.classe_a, ecole.enseignant.user_id],
    )
    .await;
    let journee = lire(&banc, "dashboard", &ecole.enseignant).await["day"].clone();
    assert_eq!(journee["classes"][0]["attendance"], "missing");

    let titulaire = lire(&banc, "dashboard", &ecole.enseignant_b).await["day"].clone();
    assert_eq!(
        titulaire["classes"][0]["is_homeroom"], true,
        "titulaire d'abord"
    );
    assert_eq!(titulaire["courses"][0]["subject"], "Informatique");
    assert_eq!(titulaire["evaluations"], json!([]));

    // Remplacée aujourd'hui, Grâce n'a plus rien à faire ; son remplaçant a tout.
    let (joel, joel_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    for cours in &ecole.cours_a[..2] {
        banc.remplacer(
            (ecole.classe_a, Some(*cours)),
            ecole.enseignant_id,
            joel_id,
            (0, 0),
        )
        .await;
    }
    let journee = lire(&banc, "dashboard", &joel).await["day"].clone();
    assert_eq!(journee["courses"][0]["subject"], "Mathématiques");
    assert_eq!(journee["courses"][0]["replaces"], "Kalala Grâce");
    assert_eq!(journee["evaluations_total"], 1);
    assert_eq!(journee["classes"][0]["student_count"], 4);
    let journee = lire(&banc, "dashboard", &ecole.enseignant).await["day"].clone();
    assert_eq!(
        (&journee["courses"], &journee["classes"]),
        (&json!([]), &json!([])),
        "{journee}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_devises_ne_s_additionnent_jamais_sans_equivalent_fige() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;

    let accueil = lire(&banc, "dashboard", &comptable).await;
    let jour = chiffre(&accueil, "collected_today");
    assert_eq!(
        jour["amounts"],
        json!([
            { "currency": "USD", "amount_minor": 2_000 },
            { "currency": "CDF", "amount_minor": 56_000 },
        ])
    );
    assert_eq!(
        jour["equivalents"],
        json!([{ "currency": "USD", "amount_minor": 4_000 }]),
        "20 USD + 20 USD figés ; le paiement annulé n'est pas compté"
    );
    let par_mode = accueil["cash"]["by_method"].as_array().expect("modes");
    assert_eq!(par_mode.len(), 2);
    let points = accueil["chart"]["points"].as_array().expect("points");
    assert_eq!(points.len(), 8);
    assert_eq!(points[7]["value"], 4_000);

    let rapport = lire(&banc, "finance", &comptable).await;
    let synthese = tableau(&rapport, "summary");
    let usd = ligne(synthese, "currency", "USD");
    assert_eq!(usd["invoiced"], montant(10_000, "USD"));
    assert_eq!(usd["balance"], montant(8_000, "USD"));
    assert_eq!(usd["collected"], montant(2_000, "USD"));
    let cdf = ligne(synthese, "currency", "CDF");
    assert_eq!(cdf["invoiced"], montant(280_000, "CDF"));
    assert_eq!(cdf["collected"], montant(56_000, "CDF"));
    assert_eq!(synthese["totals"], json!([]), "aucun total entre devises");
    assert_eq!(
        tableau(&rapport, "equivalents")["totals"][0]["values"]["collected"],
        montant(4_000, "USD")
    );
    assert_eq!(
        ligne(tableau(&rapport, "by_method"), "method", "M-Pesa")["equivalent"],
        montant(2_000, "USD")
    );
    let classe = ligne(tableau(&rapport, "by_class"), "class", "1re Électronique A");
    assert_eq!(classe["overdue"], montant(3_000, "USD"));
    assert_eq!(classe["rate"], "20.0000");
    assert!(rapport["notices"].to_string().contains("1 paiement annulé"));

    let francs = lire(&banc, "finance?currency=CDF", &comptable).await;
    assert_eq!(
        tableau(&francs, "summary")["rows"]
            .as_array()
            .expect("lignes")
            .len(),
        1
    );
}

/// US-13-06 : une famille à qui l'école a accordé des dates n'est plus en retard.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_accueil_et_le_rapport_suivent_l_echeancier_accorde_a_une_famille() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;
    let accueil = lire(&banc, "dashboard", &comptable).await;
    assert_eq!(
        action(&accueil, "invoices_overdue").expect("retards")["count"],
        2
    );
    // Les 80 USD qui restent, dont 30 étaient en retard, en deux dates à venir.
    sql(
        &banc,
        "WITH accorde AS (
             INSERT INTO payment_plans (tenant_id, id, invoice_id, amount_minor, credited_minor,
                                        reason, granted_by)
             SELECT tenant_id, gen_random_uuid(), id, balance_minor, credited_minor,
                    'Perte d''emploi du père', created_by
               FROM invoices WHERE tenant_id = $1 AND currency = 'USD' RETURNING id)
         INSERT INTO payment_plan_installments (tenant_id, id, plan_id, sequence, due_date,
                                                amount_minor, before_minor)
         SELECT $1, gen_random_uuid(), accorde.id, v.rang, current_date + v.jours, v.montant, v.avant
           FROM accorde, (VALUES (1, 20, 3001, 0), (2, 50, 4999, 3001))
                AS v(rang, jours, montant, avant)",
        &[],
    )
    .await;

    let accueil = lire(&banc, "dashboard", &comptable).await;
    let retard = action(&accueil, "invoices_overdue").expect("reste la facture en francs");
    assert_eq!(retard["count"], 1);
    assert_eq!(retard["detail"], "1 élève · 280\u{a0}000 CDF");
    let rapport = lire(&banc, "finance", &comptable).await;
    let classe = ligne(tableau(&rapport, "by_class"), "class", "1re Électronique A");
    assert_eq!(classe["overdue"], montant(0, "USD"));
    assert_eq!(
        classe["balance"],
        montant(8_000, "USD"),
        "la dette ne change pas"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_avoirs_se_lisent_a_part_et_le_reste_du_suit() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;
    // Avoir de 10 USD sur la facture de 100 USD, dont 20 sont réglés.
    sql(
        &banc,
        "INSERT INTO credit_notes (tenant_id, id, invoice_id, number, currency, amount_minor,
                                   reason, issued_by)
         SELECT tenant_id, gen_random_uuid(), id, 'AV-1', currency, 1000, 'Transport abandonné',
                created_by
           FROM invoices WHERE tenant_id = $1 AND currency = 'USD'",
        &[],
    )
    .await;
    sqlx::query(
        "SELECT finance_recalculer_facture(tenant_id, id) FROM invoices
          WHERE tenant_id = $1 AND currency = 'USD'",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("recalcul");

    let rapport = lire(&banc, "finance", &comptable).await;
    let usd = ligne(tableau(&rapport, "summary"), "currency", "USD");
    assert_eq!(usd["invoiced"], montant(10_000, "USD"));
    assert_eq!(usd["credited"], montant(1_000, "USD"));
    assert_eq!(usd["balance"], montant(7_000, "USD"));
    let classe = ligne(tableau(&rapport, "by_class"), "class", "1re Électronique A");
    assert_eq!(classe["credited"], montant(1_000, "USD"));
    assert_eq!(classe["paid"], montant(2_000, "USD"));
    assert_eq!(classe["balance"], montant(7_000, "USD"));
    // 30 USD couvrent la tranche échue de 50 ; le taux porte sur 90 USD dus.
    assert_eq!(classe["overdue"], montant(2_000, "USD"));
    assert_eq!(classe["rate"], "22.2222");

    let accueil = lire(&banc, "dashboard", &comptable).await;
    let reste = &chiffre(&accueil, "outstanding")["amounts"][0];
    assert_eq!(
        (
            &reste["invoiced_minor"],
            &reste["credited_minor"],
            &reste["paid_minor"],
            &reste["amount_minor"],
            &reste["rate"],
        ),
        (
            &json!(10_000),
            &json!(1_000),
            &json!(2_000),
            &json!(7_000),
            &json!("22.2222"),
        )
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_filtres_financiers_reduisent_chaque_tableau() {
    let (banc, ecole) = banc().await;
    let argent = argent(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;

    let classe = lire(
        &banc,
        &format!("finance?class_id={}", ecole.classe_a),
        &comptable,
    )
    .await;
    let synthese = tableau(&classe, "summary");
    assert_eq!(synthese["rows"].as_array().expect("lignes").len(), 1);
    assert!(
        synthese["columns"]
            .as_array()
            .expect("colonnes")
            .iter()
            .all(|c| c["key"] != "expenses"),
        "une dépense n'a pas de classe"
    );
    assert!(classe["filters"].to_string().contains("1re Électronique A"));

    let especes = lire(
        &banc,
        &format!("finance?payment_method_id={}", argent.especes),
        &comptable,
    )
    .await;
    assert_eq!(
        tableau(&especes, "by_method")["rows"]
            .as_array()
            .expect("lignes")
            .len(),
        1
    );
    let avant = lire(&banc, "finance?from=2026-09-01&to=2026-09-30", &comptable).await;
    let usd = ligne(tableau(&avant, "summary"), "currency", "USD");
    assert_eq!(usd["invoiced"], montant(10_000, "USD"));
    assert_eq!(usd["collected"], montant(0, "USD"));
    assert_eq!(
        refus(
            &banc,
            &format!("finance?payment_method_id={}", Uuid::now_v7()),
            &comptable
        )
        .await,
        (StatusCode::NOT_FOUND, "NOT_FOUND".to_string())
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_effectifs_se_lisent_par_classe_sexe_et_section() {
    let (banc, ecole) = banc().await;
    sql(
        &banc,
        "UPDATE persons SET gender = CASE WHEN id = $2 THEN 'F' ELSE 'M' END
         WHERE tenant_id = $1 AND id IN ($2, $3, $4)",
        &[
            ecole.eleves_a[0].personne,
            ecole.eleves_a[1].personne,
            ecole.eleves_a[2].personne,
        ],
    )
    .await;
    sql(
        &banc,
        "UPDATE enrollments SET status = 'withdrawn', exit_date = current_date,
                exit_reason = 'Départ' WHERE tenant_id = $1 AND id = $2",
        &[ecole.eleves_b[1].inscription],
    )
    .await;
    let rapport = lire(&banc, "enrollments", &banc.directeur).await;
    let classes = tableau(&rapport, "by_class");
    let a = ligne(classes, "class", "1re Électronique A");
    assert_eq!(
        (&a["girls"], &a["boys"], &a["unspecified"], &a["total"]),
        (&json!(1), &json!(2), &json!(1), &json!(4))
    );
    assert_eq!(a["occupancy"], "10.0000");
    let b = ligne(classes, "class", "1re Électronique B");
    assert_eq!((&b["total"], &b["exits"]), (&json!(1), &json!(1)));
    assert_eq!(classes["totals"][0]["values"]["total"], 5);
    assert_eq!(
        ligne(tableau(&rapport, "by_section"), "name", "Électronique")["total"],
        5
    );
    assert_eq!(
        ligne(tableau(&rapport, "by_level"), "name", "Secondaire")["classes"],
        2
    );
    // Même chiffre que l'accueil.
    let accueil = lire(&banc, "dashboard", &banc.directeur).await;
    assert_eq!(chiffre(&accueil, "students")["value"], 5);
    assert_eq!(
        rapport["options"]["classes"]
            .as_array()
            .expect("classes")
            .len(),
        2
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_assiduite_ne_compte_que_les_appels_valides() {
    let (banc, ecole) = banc().await;
    let jour = NaiveDate::from_ymd_opt(2026, 10, 5).expect("date");
    appels(&banc, &ecole, jour).await;
    let rapport = lire(&banc, "attendance", &banc.directeur).await;
    let classes = tableau(&rapport, "by_class");
    assert_eq!(
        classes["rows"].as_array().expect("lignes").len(),
        1,
        "l'appel commencé en classe B n'est pas compté"
    );
    let a = ligne(classes, "class", "1re Électronique A");
    assert_eq!(a["records"], 4);
    assert_eq!(
        (&a["absent"], &a["justified"], &a["late"]),
        (&json!(1), &json!(1), &json!(1))
    );
    assert_eq!(a["rate"], "50.0000");
    assert_eq!(
        ligne(tableau(&rapport, "by_month"), "month", "2026-10")["sessions"],
        1
    );
    assert_eq!(rapport["lists"][0]["code"], "by_student");

    let detail = lire(
        &banc,
        &format!("attendance?class_id={}", ecole.classe_a),
        &banc.directeur,
    )
    .await;
    let eleve = ligne(tableau(&detail, "by_student"), "name", "Ilunga Chantal");
    assert_eq!(
        (&eleve["late"], &eleve["minutes_late"]),
        (&json!(1), &json!(12))
    );
    let ailleurs = lire(
        &banc,
        "attendance?from=2026-11-01&to=2026-11-30",
        &banc.directeur,
    )
    .await;
    assert_eq!(tableau(&ailleurs, "by_class")["rows"], json!([]));
}

/// Deux appels de cours validés en classe A, avec les mêmes statuts que
/// [`appels`] : un absent, un justifié, un retard sur quatre.
async fn appels_de_cours(banc: &Banc, ecole: &Ecole, jour: NaiveDate) {
    let inscriptions: Vec<Uuid> = ecole.eleves_a.iter().map(|e| e.inscription).collect();
    for debut in ["07:30", "08:20"] {
        sqlx::query(
            "WITH creneau AS (
                 INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
                 VALUES (gen_random_uuid(), $1, extract(isodow FROM $4::date), $5::time,
                         $5::time + interval '50 minutes', 'Cours')
                 RETURNING id
             ), seance AS (
                 INSERT INTO attendance_sessions
                     (id, tenant_id, academic_year_id, class_id, session_date, session_type,
                      time_slot_id, status, taken_by)
                 SELECT gen_random_uuid(), $1, $2, $3, $4, 'course', id, 'submitted', $6
                 FROM creneau RETURNING id
             )
             INSERT INTO attendance_records
                 (id, tenant_id, session_id, enrollment_id, status, recorded_by)
             SELECT gen_random_uuid(), $1, s.id, x.inscription, x.statut, $6
             FROM seance s, unnest($7::uuid[], ARRAY['absent', 'absent_justified', 'late',
                                                     'present']) AS x(inscription, statut)",
        )
        .bind(banc.tenant)
        .bind(ecole.annee)
        .bind(ecole.classe_a)
        .bind(jour)
        .bind(debut)
        .bind(banc.directeur.user_id)
        .bind(&inscriptions)
        .execute(&banc.admin)
        .await
        .expect("appel de cours");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_journee_appelee_aussi_par_cours_ne_se_compte_qu_une_fois() {
    let (banc, ecole) = banc().await;
    let jour = aujourdhui(&banc).await;
    let surveillant = banc.compte("SURVEILLANT").await;
    let classe_a = async || {
        let rapport = lire(&banc, "attendance", &banc.directeur).await;
        ligne(tableau(&rapport, "by_class"), "class", "1re Électronique A").clone()
    };

    // Une école qui ne fait que l'appel des cours : deux appels, huit pointages, mais
    // toujours deux élèves absents et un en retard.
    appels_de_cours(&banc, &ecole, jour).await;
    let a = classe_a().await;
    assert_eq!(
        (&a["sessions"], &a["records"], &a["absent"], &a["rate"]),
        (&json!(2), &json!(8), &json!(2), &json!("50.0000"))
    );
    let accueil = lire(&banc, "dashboard", &surveillant).await;
    assert_eq!(chiffre(&accueil, "attendance")["value"], "50.0000");
    assert_eq!(chiffre(&accueil, "absences")["value"], 2);
    assert_eq!(chiffre(&accueil, "absences")["details"][0], "1 justifiée");
    assert_eq!(chiffre(&accueil, "late")["value"], 1);

    // L'appel de la journée fait ensuite foi : les cours ne s'y ajoutent pas.
    appels(&banc, &ecole, jour).await;
    let a = classe_a().await;
    assert_eq!(
        (&a["sessions"], &a["records"], &a["absent"], &a["rate"]),
        (&json!(1), &json!(4), &json!(1), &json!("50.0000"))
    );
    let accueil = lire(&banc, "dashboard", &surveillant).await;
    assert_eq!(chiffre(&accueil, "absences")["value"], 2);
    assert_eq!(
        chiffre(&accueil, "attendance")["details"],
        json!(["2 absents", "1 appel validé"])
    );
    let detail = format!("attendance?class_id={}", ecole.classe_a);
    let detail = lire(&banc, &detail, &banc.directeur).await;
    let absent = ligne(tableau(&detail, "by_student"), "name", "Kabila Aline");
    assert_eq!(
        (&absent["records"], &absent["absent"]),
        (&json!(1), &json!(1))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_resultats_sont_ceux_des_bulletins_publies() {
    let (banc, ecole) = banc().await;
    let vide = lire(&banc, "results", &banc.directeur).await;
    assert_eq!(vide["tables"], json!([]));
    assert!(
        vide["notices"][0]
            .as_str()
            .expect("avis")
            .contains("Aucun bulletin")
    );

    let a = ecole.classe_a;
    for (rang, (statut, pourcentage)) in [
        ("published", "80"),
        ("published", "45.5"),
        ("reviewed", "99"),
    ]
    .into_iter()
    .enumerate()
    {
        let inscription = ecole.eleves_a[rang].inscription;
        bulletin(
            &banc,
            &ecole,
            (inscription, a),
            statut,
            pourcentage,
            rang as i32 + 1,
        )
        .await;
    }
    sql(
        &banc,
        "INSERT INTO decision_rules (tenant_id, id, academic_year_id, grade_id, name,
                                     pass_percentage, decision_labels)
         VALUES ($1, gen_random_uuid(), $2, NULL, 'Générale', 40, '{\"passed\":\"R\",\"failed\":\"A\"}'),
                ($1, gen_random_uuid(), $2, $3, 'Première', 50, '{\"passed\":\"R\",\"failed\":\"A\"}')",
        &[ecole.annee, ecole.grade],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO subject_results (tenant_id, id, enrollment_id, class_subject_id, period_id,
                                      total, max_total, percentage, coefficient, weighted_points,
                                      weighted_max)
         SELECT $1, gen_random_uuid(), e, c, $2, 15, 20, 75, 1, 15, 20
         FROM unnest(ARRAY[$3::uuid, $4]) e, unnest(ARRAY[$5::uuid, $6]) c",
        &[
            ecole.periodes[0],
            ecole.eleves_a[0].inscription,
            // Son bulletin n'est pas publié : ce résultat n'est pas compté.
            ecole.eleves_a[2].inscription,
            ecole.cours_a[0],
            ecole.cours_a[2],
        ],
    )
    .await;

    let rapport = lire(&banc, "results", &banc.directeur).await;
    assert_eq!(rapport["filters"][0], "Période 1");
    let classe = ligne(tableau(&rapport, "by_class"), "class", "1re Électronique A");
    assert_eq!(classe["published"], 2);
    assert_eq!(classe["average"], "62.7500");
    assert_eq!(
        classe["threshold"], "50.0000",
        "la règle du grade l'emporte"
    );
    assert_eq!(classe["pass_rate"], "50.0000");
    let maths = ligne(tableau(&rapport, "by_subject"), "subject", "Mathématiques");
    assert_eq!(maths["results"], 1);
    let tranche = ligne(
        tableau(&rapport, "distribution"),
        "range",
        "80 à moins de 90 %",
    );
    assert_eq!(tranche["count"], 1);
    let accueil = lire(&banc, "dashboard", &banc.directeur).await;
    assert_eq!(chiffre(&accueil, "results")["value"], "62.7500");

    let detail = lire(&banc, &format!("results?class_id={a}"), &banc.directeur).await;
    let eleves = tableau(&detail, "by_student")["rows"]
        .as_array()
        .expect("lignes")
        .clone();
    assert_eq!(eleves.len(), 2);
    assert_eq!(eleves[0]["values"]["rank"], 1);
    let annuel = lire(&banc, "results?period_id=annual", &banc.directeur).await;
    assert_eq!(annuel["tables"], json!([]));
    assert_eq!(
        refus(
            &banc,
            &format!("results?period_id={}", Uuid::now_v7()),
            &banc.directeur
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

/// Employé avec contrat, dans un cycle de paie versé.
async fn paie(banc: &Banc, ecole: &Ecole) -> Uuid {
    let (type_contrat, contrat, cycle) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let auteur = banc.directeur.user_id;
    let (approbateur, payeur) = (
        banc.compte_sans_role().await.user_id,
        banc.compte_sans_role().await.user_id,
    );
    let employe: Uuid =
        sqlx::query_scalar("SELECT employee_id FROM teachers WHERE tenant_id = $1 AND id = $2")
            .bind(banc.tenant)
            .bind(ecole.enseignant_id)
            .fetch_one(&banc.admin)
            .await
            .expect("employé");
    sql(
        banc,
        "INSERT INTO contract_types (tenant_id, id, code, name) VALUES ($1, $2, 'CDD', 'Durée déterminée')",
        &[type_contrat],
    )
    .await;
    sql(
        banc,
        "INSERT INTO contracts (tenant_id, id, employee_id, contract_type_id, start_date, end_date,
                                base_salary_minor, currency, status, created_by)
         VALUES ($1, $2, $3, $4, DATE '2026-09-01', current_date + 30, 30000, 'USD', 'active', $5)",
        &[contrat, employe, type_contrat, auteur],
    )
    .await;
    sql(
        banc,
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, status, created_by)
         VALUES ($1, $2, 'Octobre 2026', DATE '2026-10-01', DATE '2026-10-31', 'USD', 'calculated',
                 $3)",
        &[cycle, auteur],
    )
    .await;
    sql(
        banc,
        "INSERT INTO payroll_items (tenant_id, id, payroll_run_id, employee_id, contract_id,
                                    currency, base_salary_minor, gross_minor, deductions_minor,
                                    net_minor, base_net_minor)
         VALUES ($1, gen_random_uuid(), $2, $3, $4, 'USD', 30000, 30000, 3000, 27000, 27000)",
        &[cycle, employe, contrat],
    )
    .await;
    sql(
        banc,
        "UPDATE payroll_runs SET status = 'approved', approved_by = $3, approved_at = now()
         WHERE tenant_id = $1 AND id = $2",
        &[cycle, approbateur],
    )
    .await;
    sql(
        banc,
        "UPDATE payroll_runs SET status = 'paid', paid_by = $3, paid_at = now()
         WHERE tenant_id = $1 AND id = $2",
        &[cycle, payeur],
    )
    .await;
    cycle
}

/// Cycle de novembre à approuver : cent vingt employés, 300,00 USD chacun.
async fn grande_paie(banc: &Banc) -> Uuid {
    let cycle = Uuid::now_v7();
    let auteur = banc.directeur.user_id;
    sql(
        banc,
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, status, created_by)
         VALUES ($1, $2, 'Novembre 2026', DATE '2026-11-01', DATE '2026-11-30', 'USD',
                 'calculated', $3)",
        &[cycle, auteur],
    )
    .await;
    sql(
        banc,
        "WITH personnes AS (
             INSERT INTO persons (id, tenant_id, last_name, first_name, search_name)
             SELECT gen_random_uuid(), $1, 'Employé', to_char(n, 'FM000'),
                    'employe ' || to_char(n, 'FM000')
               FROM generate_series(1, 120) n
             RETURNING id, first_name),
         employes AS (
             INSERT INTO employees (id, tenant_id, person_id, employee_number, function_title,
                                    hire_date)
             SELECT gen_random_uuid(), $1, id, 'EMP-' || first_name, 'Surveillant',
                    DATE '2024-09-02'
               FROM personnes
             RETURNING id),
         contrats AS (
             INSERT INTO contracts (tenant_id, id, employee_id, contract_type_id, start_date,
                                    base_salary_minor, currency, status, created_by)
             SELECT $1, gen_random_uuid(), e.id, y.id, DATE '2026-09-01', 30000, 'USD', 'active',
                    $3
               FROM employes e, contract_types y WHERE y.tenant_id = $1
             RETURNING id, employee_id)
         INSERT INTO payroll_items (tenant_id, id, payroll_run_id, employee_id, contract_id,
                                    currency, base_salary_minor, gross_minor, deductions_minor,
                                    net_minor, base_net_minor)
         SELECT $1, gen_random_uuid(), $2, employee_id, id, 'USD', 30000, 30000, 0, 30000, 30000
           FROM contrats",
        &[cycle, auteur],
    )
    .await;
    cycle
}

/// US-25-01 : cent lignes au plus à l'écran, et rien de perdu au-delà.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_detail_d_un_cycle_se_lit_page_par_page_et_s_exporte_entier() {
    let (banc, ecole) = banc().await;
    paie(&banc, &ecole).await;
    let cycle = grande_paie(&banc).await;
    let comptable = banc.compte("COMPTABLE").await;
    let ouvrir = async |page: &str| {
        let chemin = format!("payroll?run_id={cycle}{page}");
        let rapport = lire(&banc, &chemin, &comptable).await;
        let detail = tableau(&rapport, "by_employee");
        let noms: Vec<String> = detail["rows"]
            .as_array()
            .expect("lignes")
            .iter()
            .filter_map(|ligne| ligne["values"]["name"].as_str().map(str::to_string))
            .collect();
        // Le cycle et sa répartition restent entiers, quelle que soit la page.
        let entier = ligne(tableau(&rapport, "runs"), "run", "Novembre 2026");
        assert_eq!(entier["employees"], 120, "{chemin}");
        assert_eq!(entier["net"], montant(3_600_000, "USD"), "{chemin}");
        let fonction = tableau(&rapport, "by_function");
        assert_eq!(
            ligne(fonction, "function", "Surveillant")["net"],
            montant(3_600_000, "USD"),
            "{chemin}"
        );
        assert_eq!(fonction["page"], Value::Null);
        (noms, detail["page"].clone())
    };
    let page = |page: i64, taille: i64| json!({ "parameter": "page", "page": page, "page_size": taille, "total": 120 });

    let (premiers, annonce) = ouvrir("").await;
    assert_eq!((premiers.len(), annonce), (100, page(1, 100)));
    assert_eq!(ouvrir("&page_size=1000").await.0, premiers);
    let mut tous = Vec::new();
    for rang in 1..=3 {
        let (noms, annonce) = ouvrir(&format!("&page={rang}&page_size=50")).await;
        assert_eq!(annonce, page(rang, 50));
        tous.extend(noms);
    }
    assert_eq!((tous.len(), &tous[..100]), (120, &premiers[..]));
    assert!(tous.is_sorted(), "{tous:?}");
    assert_eq!(ouvrir("&page=9").await, (Vec::new(), page(9, 100)));

    // L'export ignore la page de l'écran.
    let (statut, _, csv) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/payroll/export?table=by_employee&run_id={cycle}&page=2&page_size=5"),
            Some(&banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let csv = String::from_utf8(csv).expect("texte");
    assert_eq!(csv.matches("EMP-").count(), 120);
}

/// US-14-05 : un virement refusé sort des totaux et reste signalé à qui verse.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_salaire_reste_du_sort_du_total_verse_et_se_signale_a_l_accueil() {
    let (banc, ecole) = banc().await;
    let cycle = paie(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;
    let accueil = lire(&banc, "dashboard", &comptable).await;
    assert!(action(&accueil, "payslips_to_pay").is_none());
    sql(
        &banc,
        "WITH fiche AS (
             INSERT INTO payslips (tenant_id, id, payroll_item_id, number, snapshot, checksum)
             SELECT tenant_id, gen_random_uuid(), id, 'FDP-1', '{}', 'x'
               FROM payroll_items WHERE tenant_id = $1 AND payroll_run_id = $2 RETURNING id),
         mode AS (
             INSERT INTO payment_methods (tenant_id, id, code, name, kind)
             VALUES ($1, gen_random_uuid(), 'VIR', 'Virement', 'transfer') RETURNING id)
         INSERT INTO payslip_payments (tenant_id, id, payslip_id, status, payment_method_id,
                                       payment_method_name, reference, payment_date, recorded_by,
                                       failure_reason, failed_by, failed_at)
         SELECT $1, gen_random_uuid(), fiche.id, 'failed', mode.id, 'Virement', 'VIR-1',
                current_date, $3, 'Compte clôturé', $3, now()
           FROM fiche, mode",
        &[cycle, banc.directeur.user_id],
    )
    .await;

    let paies = lire(&banc, "payroll", &comptable).await;
    let mois = ligne(tableau(&paies, "runs"), "run", "Octobre 2026");
    assert_eq!(mois["status"], "Versement incomplet");
    assert_eq!(
        tableau(&paies, "runs")["totals"],
        json!([]),
        "rien n'est versé"
    );
    assert!(
        paies["notices"].to_string().contains("restent à verser"),
        "{paies}"
    );
    let accueil = lire(&banc, "dashboard", &comptable).await;
    let rappel = action(&accueil, "payslips_to_pay").expect("salaire à verser");
    assert_eq!(rappel["title"], "1 salaire à verser de nouveau");
    assert_eq!(rappel["href"], "/personnel/paie?status=partially_paid");
    // Qui a préparé ce cycle ne peut pas le verser : l'accueil ne le lui demande pas.
    let accueil = lire(&banc, "dashboard", &banc.directeur).await;
    assert!(action(&accueil, "payslips_to_pay").is_none());

    // L'annulation du cycle est demandée : ce salaire n'est plus à verser.
    sql(
        &banc,
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, status, created_by, reverses_run_id,
                                   correction_reason)
         SELECT tenant_id, gen_random_uuid(), 'Annulation', period_start, period_end,
                base_currency, 'calculated', created_by, id, 'Primes erronées'
           FROM payroll_runs WHERE tenant_id = $1 AND id = $2",
        &[cycle],
    )
    .await;
    let accueil = lire(&banc, "dashboard", &comptable).await;
    assert!(action(&accueil, "payslips_to_pay").is_none());
}

/// US-14-07 : le cycle inverse compte, et un mois annulé vaut zéro.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_masse_salariale_d_un_mois_annule_vaut_zero() {
    let (banc, ecole) = banc().await;
    let cycle = paie(&banc, &ecole).await;
    let inverse = Uuid::now_v7();
    let approbateur = banc.compte_sans_role().await.user_id;
    for requete in [
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, status, created_by, reverses_run_id,
                                   correction_reason, created_at)
         SELECT tenant_id, $3, period_label || ', annulation', period_start, period_end,
                base_currency, 'calculated', created_by, id, 'Primes erronées',
                created_at + interval '1 minute'
           FROM payroll_runs WHERE tenant_id = $1 AND id = $2 AND $4::uuid IS NOT NULL",
        "INSERT INTO payroll_items (tenant_id, id, payroll_run_id, employee_id, contract_id,
                                    currency, base_salary_minor, gross_minor, deductions_minor,
                                    net_minor, base_net_minor)
         SELECT tenant_id, gen_random_uuid(), $3, employee_id, contract_id, currency,
                -base_salary_minor, -gross_minor, -deductions_minor, -net_minor, -base_net_minor
           FROM payroll_items WHERE tenant_id = $1 AND payroll_run_id = $2
            AND $4::uuid IS NOT NULL",
    ] {
        sql(&banc, requete, &[cycle, inverse, approbateur]).await;
    }
    let comptable = banc.compte("COMPTABLE").await;
    let paies = lire(&banc, "payroll", &comptable).await;
    assert_eq!(
        tableau(&paies, "runs")["totals"][0]["values"]["net"],
        montant(27_000, "USD"),
        "une demande ne change rien"
    );
    for requete in [
        "UPDATE payroll_runs SET status = 'applied', approved_by = $4, approved_at = now()
          WHERE tenant_id = $1 AND id = $3 AND $2::uuid IS NOT NULL",
        "UPDATE payroll_runs SET status = 'cancelled', cancel_reason = 'Primes erronées',
                cancelled_by = $4, cancelled_at = now()
          WHERE tenant_id = $1 AND id = $2 AND $3::uuid IS NOT NULL",
    ] {
        sql(&banc, requete, &[cycle, inverse, approbateur]).await;
    }

    let paies = lire(&banc, "payroll", &comptable).await;
    let cycles = tableau(&paies, "runs");
    let (origine, annulation) = (
        ligne(cycles, "run", "Octobre 2026"),
        ligne(cycles, "run", "Octobre 2026, annulation"),
    );
    assert_eq!(
        (&origine["status"], &origine["net"]),
        (&json!("Annulé"), &montant(27_000, "USD"))
    );
    assert_eq!(
        (&annulation["status"], &annulation["net"]),
        (&json!("Annulation"), &montant(-27_000, "USD"))
    );
    for colonne in ["gross", "net", "equivalent"] {
        assert_eq!(
            cycles["totals"][0]["values"][colonne],
            montant(0, "USD"),
            "{colonne}"
        );
    }
    assert_eq!(
        ligne(tableau(&paies, "by_function"), "function", "Enseignant")["net"],
        montant(0, "USD")
    );
    let choix = paies["options"]["runs"].to_string();
    assert!(choix.contains(&inverse.to_string()), "{choix}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_paie_exige_l_acces_aux_salaires_et_le_personnel_n_en_montre_aucun() {
    let (banc, ecole) = banc().await;
    let cycle = paie(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;
    let directeur = banc.compte("DIRECTEUR").await;

    // Le directeur approuve la paie sans voir les salaires (`salary.read`).
    assert_eq!(
        refus(&banc, "payroll", &directeur).await,
        (StatusCode::FORBIDDEN, "FORBIDDEN".to_string())
    );
    assert_eq!(
        refus(&banc, "payroll/export?format=csv", &directeur)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let paies = lire(&banc, "payroll", &comptable).await;
    let mois = ligne(tableau(&paies, "runs"), "run", "Octobre 2026");
    assert_eq!(mois["status"], "Versé");
    assert_eq!(mois["net"], montant(27_000, "USD"));
    assert_eq!(
        tableau(&paies, "runs")["totals"][0]["values"]["net"],
        montant(27_000, "USD")
    );
    let detail = lire(&banc, &format!("payroll?run_id={cycle}"), &comptable).await;
    assert_eq!(
        ligne(tableau(&detail, "by_employee"), "name", "Kalala Grâce")["gross"],
        montant(30_000, "USD")
    );
    assert_eq!(
        refus(
            &banc,
            &format!("payroll?run_id={}", Uuid::now_v7()),
            &comptable
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );

    let personnel = lire(&banc, "staff", &directeur).await;
    assert_eq!(
        ligne(tableau(&personnel, "by_function"), "function", "Enseignant")["total"],
        2
    );
    assert_eq!(
        ligne(
            tableau(&personnel, "contracts"),
            "type",
            "Sans contrat en vigueur"
        )["count"],
        1
    );
    assert_eq!(
        tableau(&personnel, "expiring")["rows"]
            .as_array()
            .expect("lignes")
            .len(),
        1
    );
    let charge = ligne(
        tableau(&personnel, "teaching_load"),
        "teacher",
        "Kalala Grâce",
    );
    assert_eq!(
        (&charge["courses"], &charge["weekly_hours"]),
        (&json!(2), &json!("8.00"))
    );
    let texte = personnel.to_string();
    assert!(
        !texte.contains("amount_minor") && !texte.contains("30000"),
        "{texte}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_rapport_exige_ses_permissions() {
    let (banc, ecole) = banc().await;
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN".to_string());
    for compte in [&ecole.enseignant, &ecole.parent, &ecole.eleve] {
        assert_eq!(refus(&banc, "enrollments", compte).await, interdit);
        assert_eq!(refus(&banc, "enrollments/export", compte).await, interdit);
        assert_eq!(refus(&banc, "exports", compte).await, interdit);
    }
    let comptable = banc.compte("COMPTABLE").await;
    assert_eq!(refus(&banc, "attendance", &comptable).await, interdit);
    assert_eq!(refus(&banc, "results", &comptable).await, interdit);
    let prefet = banc.compte("PREFET_ETUDES").await;
    assert_eq!(refus(&banc, "finance", &prefet).await, interdit);
    assert_eq!(
        refus(&banc, "finance/export?format=pdf", &prefet).await,
        interdit
    );
    // Lire un rapport ne donne pas le droit de l'exporter.
    let droits = ["report.read", "enrollment.read"];
    let lecteur = compte_limite(&banc, ecole.classe_a, &droits).await;
    assert_eq!(refus(&banc, "enrollments/export", &lecteur).await, interdit);
    lire(&banc, "enrollments", &lecteur).await;
    // Le bibliothécaire ne lit pas le personnel (PRD § 9.2) : ni son rapport.
    let bibliothecaire = banc.compte("BIBLIOTHECAIRE").await;
    assert_eq!(refus(&banc, "staff", &bibliothecaire).await, interdit);

    assert_eq!(
        refus(&banc, "salaires", &banc.directeur).await.0,
        StatusCode::NOT_FOUND
    );
    let (statut, _, _) = banc
        .appeler_brut("GET", &format!("{BASE}/dashboard"), None, None, &[])
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    assert_eq!(banc.audits("report.exported").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_revele_rien() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let (_, voisin) = banc.autre_etablissement().await;
    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND".to_string());
    for chemin in ["dashboard", "enrollments", "finance", "finance/export"] {
        assert_eq!(
            refus(&banc, &format!("{chemin}?year_id={}", ecole.annee), &voisin).await,
            absent,
            "{chemin}"
        );
        assert_eq!(
            refus(&banc, chemin, &voisin).await,
            (StatusCode::CONFLICT, "NO_ACTIVE_YEAR".to_string()),
            "{chemin}"
        );
    }
    let etrangere = Uuid::now_v7();
    for chemin in ["enrollments", "attendance", "results", "finance"] {
        assert_eq!(
            refus(
                &banc,
                &format!("{chemin}?class_id={etrangere}"),
                &banc.directeur
            )
            .await,
            absent,
            "{chemin}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_n_en_voit_pas_d_autre() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let jour = NaiveDate::from_ymd_opt(2026, 10, 5).expect("date");
    appels(&banc, &ecole, jour).await;
    for (eleve, classe) in [
        (&ecole.eleves_a[0], ecole.classe_a),
        (&ecole.eleves_b[0], ecole.classe_b),
    ] {
        bulletin(
            &banc,
            &ecole,
            (eleve.inscription, classe),
            "published",
            "60",
            1,
        )
        .await;
    }
    let limite = compte_limite(
        &banc,
        ecole.classe_a,
        &[
            "report.read",
            "report.export",
            "enrollment.read",
            "student.read",
            "attendance.read",
            "grade.read",
            "invoice.read",
            "payment.read",
            "expense.read",
            "employee.read",
            "teacher.read",
        ],
    )
    .await;
    let interdite = "1re Électronique B";
    for chemin in ["enrollments", "attendance", "results", "finance", "staff"] {
        let rapport = lire(&banc, chemin, &limite).await;
        assert!(
            !rapport.to_string().contains(interdite),
            "{chemin} : {rapport}"
        );
        if chemin != "staff" {
            assert_eq!(
                refus(
                    &banc,
                    &format!("{chemin}?class_id={}", ecole.classe_b),
                    &limite
                )
                .await
                .0,
                StatusCode::NOT_FOUND,
                "{chemin}"
            );
        }
    }
    let finances = lire(&banc, "finance", &limite).await;
    assert!(
        !finances.to_string().contains("CDF"),
        "les francs sont ceux de la classe B"
    );
    let personnel = lire(&banc, "staff", &limite).await;
    assert_eq!(codes(&personnel["tables"]), ["teaching_load"]);
    let accueil = lire(&banc, "dashboard", &limite).await;
    assert_eq!(accueil["cash"], Value::Null);
    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/enrollments/export?format=csv&table=students"),
            Some(&limite),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let csv = String::from_utf8(octets).expect("UTF-8");
    assert_eq!(csv.lines().count(), 5, "l'en-tête et quatre élèves : {csv}");
    assert!(!csv.contains("Lukusa"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_accueil_d_un_role_limite_ne_compte_ni_les_paies_ni_les_depenses() {
    let (banc, ecole) = banc().await;
    let comptable = banc.compte("COMPTABLE").await;
    argent(&banc, &ecole).await;
    let rubrique = Uuid::now_v7();
    sql(
        &banc,
        "INSERT INTO expense_categories (tenant_id, id, code, name) VALUES ($1, $2, 'F', 'Fournitures')",
        &[rubrique],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO expenses (tenant_id, id, academic_year_id, number, category_id,
                               description, amount_minor, currency, base_amount_minor,
                               expense_date, status, created_by)
         VALUES ($1, gen_random_uuid(), $2, 'D-1', $3, 'Craies', 500, 'USD', 500, current_date,
                 'submitted', $4)",
        &[ecole.annee, rubrique, comptable.user_id],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO payroll_runs (tenant_id, id, period_label, period_start, period_end,
                                   base_currency, status, created_by)
         VALUES ($1, gen_random_uuid(), 'Novembre', DATE '2026-11-01', DATE '2026-11-30', 'USD',
                 'calculated', $2)",
        &[comptable.user_id],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO refunds (tenant_id, id, payment_id, number, amount_minor, currency,
                              base_amount_minor, reason, requested_by)
         SELECT p.tenant_id, gen_random_uuid(), p.id, 'R-' || p.number, 100, p.currency, 100,
                'Trop-perçu', $2
         FROM payments p WHERE p.tenant_id = $1",
        &[comptable.user_id],
    )
    .await;
    let decisions = [
        "payroll.approve",
        "payroll.pay",
        "expense.manage",
        "payment.refund",
        "exchange_rate.manage",
    ];
    let codes_vus = |accueil: &Value| {
        [
            "payroll_to_approve",
            "expenses_to_approve",
            "refunds_to_approve",
        ]
        .map(|code| action(accueil, code).map_or(json!(0), |action| action["count"].clone()))
    };
    let vus = codes_vus(&lire(&banc, "dashboard", &banc.directeur).await);
    let remboursements = vus[2].as_i64().expect("remboursements");
    assert_eq!(vus[..2], [json!(1), json!(1)]);
    assert!(remboursements > 0);
    // Paies et dépenses n'appartiennent à aucune classe ; un remboursement suit
    // l'élève du paiement.
    let limite = compte_limite(&banc, ecole.classe_a, &decisions).await;
    let en_a: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM refunds r
         JOIN payments p ON p.tenant_id = r.tenant_id AND p.id = r.payment_id
         JOIN enrollments e ON e.tenant_id = p.tenant_id AND e.student_id = p.student_id
         WHERE r.tenant_id = $1 AND e.class_id = $2 AND e.status = 'active'",
    )
    .bind(banc.tenant)
    .bind(ecole.classe_a)
    .fetch_one(&banc.admin)
    .await
    .expect("remboursements de la classe");
    let vus = codes_vus(&lire(&banc, "dashboard", &limite).await);
    assert_eq!(vus, [json!(0), json!(0), json!(en_a)]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_autorise_ne_voit_que_les_resultats_de_ses_cours() {
    let (banc, ecole) = banc().await;
    let inscription = ecole.eleves_a[0].inscription;
    bulletin(
        &banc,
        &ecole,
        (inscription, ecole.classe_a),
        "published",
        "71",
        1,
    )
    .await;
    sql(
        &banc,
        "INSERT INTO subject_results (tenant_id, id, enrollment_id, class_subject_id, period_id,
                                      total, max_total, percentage, coefficient, weighted_points,
                                      weighted_max)
         SELECT $1, gen_random_uuid(), $2, c, $3, 15, 20, 75, 1, 15, 20
         FROM unnest(ARRAY[$4::uuid, $5]) c",
        &[
            inscription,
            ecole.periodes[0],
            ecole.cours_a[0],
            ecole.cours_a[2],
        ],
    )
    .await;
    // Rapports ouverts par un rôle personnalisé, notes par le rôle enseignant.
    let role = compte_limite(&banc, ecole.classe_a, &["report.read"]).await;
    sql(
        &banc,
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, custom_role_id, assigned_by)
         SELECT gen_random_uuid(), $1, $2, 'custom', custom_role_id, assigned_by
         FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $3",
        &[ecole.enseignant.membership_id, role.membership_id],
    )
    .await;
    let rapport = lire(&banc, "results", &ecole.enseignant).await;
    assert_eq!(
        codes(&rapport["tables"]),
        ["by_subject"],
        "aucune moyenne générale"
    );
    let matieres = tableau(&rapport, "by_subject")["rows"]
        .as_array()
        .expect("lignes")
        .clone();
    assert_eq!(matieres.len(), 1);
    assert_eq!(matieres[0]["values"]["subject"], "Mathématiques");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_export_csv_s_ouvre_dans_excel_sans_executer_de_formule() {
    let (banc, ecole) = banc().await;
    sql(
        &banc,
        "UPDATE persons SET last_name = '=CMD(\"calc\");x' WHERE tenant_id = $1 AND id = $2",
        &[ecole.eleves_a[0].personne],
    )
    .await;
    let chemin = format!(
        "{BASE}/enrollments/export?format=csv&table=students&class_id={}",
        ecole.classe_a
    );
    let (statut, entetes, octets) = banc
        .appeler_brut("GET", &chemin, Some(&banc.directeur), None, &[])
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(entetes["content-type"], "text/csv; charset=utf-8");
    assert_eq!(
        entetes["content-disposition"],
        "attachment; filename=\"rapport-effectifs-liste-des-eleves-2026-2027.csv\""
    );
    assert_eq!(&octets[..3], b"\xEF\xBB\xBF", "BOM attendu par Excel");
    let csv = String::from_utf8(octets).expect("UTF-8");
    assert!(csv.contains("Classe;Matricule;Élève;Sexe;Date de naissance;Inscription\r\n"));
    assert!(csv.contains("\"'=CMD(\"\"calc\"\");x Aline\""), "{csv}");
    assert!(csv.contains(";07/09/2026\r\n"));

    assert_eq!(banc.audits("report.exported").await, 1);
    let (audit, format, lignes, filtres): (Value, String, i32, Value) = sqlx::query_as(
        "SELECT a.after_data, j.format, j.row_count, j.filters
         FROM export_jobs j JOIN audit_events a ON a.resource_id = j.id AND a.tenant_id = j.tenant_id
         WHERE j.tenant_id = $1",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("trace de l'export");
    assert_eq!((format.as_str(), lignes), ("csv", 4));
    assert_eq!(filtres["class_id"], json!(ecole.classe_a));
    assert_eq!(audit["report"], "enrollments");
    assert_eq!(audit["tables"], json!(["students"]));

    let miens = lire(&banc, "exports", &banc.directeur).await;
    assert_eq!(miens["items"].as_array().expect("exports").len(), 1);
    let autres = lire(&banc, "exports", &banc.compte("DIRECTEUR").await).await;
    assert_eq!(autres["items"], json!([]), "chacun voit ses exports");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_export_pdf_est_produit_et_audite_pour_chaque_rapport() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    paie(&banc, &ecole).await;
    let jour = NaiveDate::from_ymd_opt(2026, 10, 5).expect("date");
    appels(&banc, &ecole, jour).await;
    bulletin(
        &banc,
        &ecole,
        (ecole.eleves_a[0].inscription, ecole.classe_a),
        "published",
        "60",
        1,
    )
    .await;
    for (rang, rapport) in [
        "enrollments",
        "attendance",
        "results",
        "finance",
        "staff",
        "payroll",
    ]
    .into_iter()
    .enumerate()
    {
        let (statut, entetes, octets) = banc
            .appeler_brut(
                "GET",
                &format!("{BASE}/{rapport}/export?format=pdf"),
                Some(&banc.directeur),
                None,
                &[],
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{rapport}");
        assert_eq!(entetes["content-type"], "application/pdf");
        assert!(octets.starts_with(b"%PDF-"), "{rapport}");
        assert_eq!(banc.audits("report.exported").await, rang as i64 + 1);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_rapport_imprime_porte_le_logo_de_l_ecole() {
    let (banc, _) = banc().await;
    let images = || async {
        let (statut, _, octets) = banc
            .appeler_brut(
                "GET",
                &format!("{BASE}/enrollments/export?format=pdf"),
                Some(&banc.directeur),
                None,
                &[],
            )
            .await;
        assert_eq!(statut, StatusCode::OK);
        let motif = b"/Subtype /Image";
        octets
            .windows(motif.len())
            .filter(|fenetre| fenetre == motif)
            .count()
    };
    assert_eq!(images().await, 0);
    sql(
        &banc,
        "WITH logo AS (
             INSERT INTO school_images (id, tenant_id, kind, mime_type, content, sha256, width,
                                        height, uploaded_by)
             VALUES (gen_random_uuid(), $1, 'logo', 'image/png', decode('iVBORw0KGgoAAAANSUhEUgAAACgAAAAoCAIAAAADnC86AAAAMUlEQVR42u3NMQ0AAAgDsDnAIBrwf2KChKdJ/6Z6XkQsFovFYrFYLBaLxWKxWCy+ixd9Y0yM4+5LRQAAAABJRU5ErkJggg==', 'base64'),
                     '-', 40, 40, $2)
             RETURNING id)
         INSERT INTO schools (id, tenant_id, name, logo_image_id)
         SELECT gen_random_uuid(), $1, 'Institut Lumière', id FROM logo",
        &[banc.directeur.user_id],
    )
    .await;
    assert_eq!(images().await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_export_trop_long_est_refuse_en_annoncant_son_plafond() {
    let (banc, ecole) = banc().await;
    let argent = argent(&banc, &ecole).await;
    sql(
        &banc,
        "INSERT INTO payments (tenant_id, id, academic_year_id, number, student_id, payer_name,
                               amount_minor, currency, payment_method_id, base_currency,
                               base_amount_minor, cashier_user_id)
         SELECT $1, gen_random_uuid(), $2, 'LOT-' || n, $3, 'Lot', 100, 'USD', $4, 'USD', 100, $5
         FROM generate_series(1, 2000) n",
        &[
            ecole.annee,
            ecole.eleves_a[0].id,
            argent.especes,
            banc.directeur.user_id,
        ],
    )
    .await;
    let (statut, corps) = banc
        .appeler(
            "GET",
            &format!("{BASE}/finance/export?format=pdf&table=payments"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "EXPORT_TOO_LARGE");
    assert_eq!(corps["data"]["max_rows"], 2_000);
    assert_eq!(
        banc.audits("report.exported").await,
        0,
        "rien n'a été exporté"
    );
    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/finance/export?format=csv&table=payments"),
            Some(&banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let csv = String::from_utf8(octets).expect("UTF-8");
    assert_eq!(csv.lines().count(), 2_003);
    assert!(!csv.contains("PAI-3"), "paiement annulé exclu du journal");

    let rapport = lire(&banc, "finance", &banc.directeur).await;
    assert_eq!(
        rapport["export"]["max_rows"],
        json!({ "csv": 20_000, "xlsx": 20_000, "pdf": 2_000 })
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_saisies_invalides_sont_toutes_signalees() {
    let (banc, _) = banc().await;
    let (statut, corps) = banc
        .appeler(
            "GET",
            &format!("{BASE}/finance?class_id=x&from=hier&currency=EUR"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "VALIDATION_ERROR");
    assert_eq!(corps["details"].as_array().expect("détails").len(), 3);
    assert_eq!(
        refus(&banc, "finance/export?format=ods", &banc.directeur).await,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR".to_string()
        )
    );
    assert_eq!(
        refus(&banc, "finance/export?table=inconnu", &banc.directeur).await,
        (StatusCode::UNPROCESSABLE_ENTITY, "REPORT_EMPTY".to_string())
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_cloturee_se_consulte_sans_tache_du_jour() {
    let (banc, ecole) = banc().await;
    let (annee, classe, inscription) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sql(
        &banc,
        "INSERT INTO academic_years (tenant_id, id, name, start_date, end_date, status)
         VALUES ($1, $2, '2025-2026', DATE '2025-09-01', DATE '2026-07-03', 'closed')",
        &[annee],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO classes (tenant_id, id, academic_year_id, grade_id, section_id, parallel_code,
                              display_name, status)
         VALUES ($1, $2, $3, $4, $5, 'A', 'Ancienne 1re A', 'archived')",
        &[classe, annee, ecole.grade, ecole.section],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO enrollments (tenant_id, id, academic_year_id, student_id, class_id, number,
                                  status, created_by)
         VALUES ($1, $2, $3, $4, $5, 'ANCIENNE', 'completed', $6)",
        &[
            inscription,
            annee,
            ecole.eleves_a[0].id,
            classe,
            banc.directeur.user_id,
        ],
    )
    .await;
    let accueil = lire(
        &banc,
        &format!("dashboard?year_id={annee}"),
        &banc.directeur,
    )
    .await;
    assert_eq!(accueil["year"]["status"], "closed");
    for absente in [
        "attendance_missing",
        "classes_without_homeroom",
        "courses_without_teacher",
    ] {
        assert!(action(&accueil, absente).is_none(), "{absente}");
    }
    // Une classe archivée garde ses élèves dans les chiffres de son année.
    let eleves = chiffre(&accueil, "students");
    assert_eq!(eleves["value"], 1);
    assert_eq!(
        eleves["href"],
        format!("/rapports?rapport=enrollments&annee={annee}"),
        "le lien garde l'année consultée"
    );
    let rapport = lire(
        &banc,
        &format!("enrollments?year_id={annee}"),
        &banc.directeur,
    )
    .await;
    assert_eq!(
        ligne(tableau(&rapport, "by_class"), "class", "Ancienne 1re A")["total"],
        1
    );
    let enseignant = lire(
        &banc,
        &format!("dashboard?year_id={annee}"),
        &ecole.enseignant,
    )
    .await;
    assert_eq!(enseignant["day"], Value::Null);
}
