//! Deux devises (FR-FIN-013, BR-FIN-10) et ce que les familles doivent ou ont
//! payé d'avance (FR-FIN-022), à l'écran et ligne à ligne.

use super::*;

/// Un second taux, plus haut, et deux opérations faites avec lui ou avec le
/// premier : 29 000 CDF encaissés à 2 900 (10 USD), 14 000 CDF dépensés à 2 800.
async fn second_taux(banc: &Banc, ecole: &Ecole) {
    let (taux, approbateur) = (Uuid::now_v7(), banc.compte_sans_role().await.user_id);
    let auteur = banc.directeur.user_id;
    for requete in [
        "INSERT INTO exchange_rates (tenant_id, id, from_currency, to_currency, rate, effective_at,
                                     source, status, entered_by, validated_by, validated_at)
         SELECT $1, $2, 'USD', 'CDF', 2900, now() - interval '1 hour', 'BCC', 'locked', $4, $4,
                now() WHERE $3::uuid IS NOT NULL AND $5::uuid IS NOT NULL AND $6::uuid IS NOT NULL",
        "INSERT INTO payments (tenant_id, id, academic_year_id, number, student_id, payer_name,
                               amount_minor, currency, payment_method_id, base_currency,
                               base_amount_minor, exchange_rate_id, cashier_user_id)
         SELECT $1, gen_random_uuid(), $3, 'PAI-4', $5, 'Oncle', 29000, 'CDF', m.id, 'USD', 1000,
                $2, $4 FROM payment_methods m
          WHERE m.tenant_id = $1 AND m.code = 'MPESA' AND $6::uuid IS NOT NULL",
        "WITH categorie AS (
             INSERT INTO expense_categories (tenant_id, id, code, name)
             SELECT $1, gen_random_uuid(), 'CRAIE', 'Fournitures' WHERE $2::uuid IS NOT NULL
             RETURNING id)
         INSERT INTO expenses (tenant_id, id, academic_year_id, number, category_id, vendor,
                               description, amount_minor, currency, exchange_rate_id,
                               base_amount_minor, expense_date, status, created_by, decided_by,
                               decided_at, paid_by, paid_at)
         SELECT $1, gen_random_uuid(), $3, 'DEP-1', c.id, 'Librairie', 'Craies', 14000, 'CDF', x.id,
                500, current_date, 'paid', $4, $6, now(), $6, now()
           FROM categorie c, exchange_rates x
          WHERE x.tenant_id = $1 AND x.rate = 2800 AND $5::uuid IS NOT NULL",
    ] {
        sql(
            banc,
            requete,
            &[taux, ecole.annee, auteur, ecole.eleves_b[0].id, approbateur],
        )
        .await;
    }
}

/// Deux remises accordées sur la facture de 100 USD. Les lignes d'une facture
/// émise sont immuables : le jeu d'essai les écrit sans les déclencheurs.
async fn remises(banc: &Banc) {
    let mut connexion = banc.admin.acquire().await.expect("connexion");
    sqlx::query("SET session_replication_role = replica")
        .execute(&mut *connexion)
        .await
        .expect("déclencheurs suspendus");
    for (nature, montant) in [("scholarship", 1_500_i64), ("exemption", 500)] {
        sqlx::query(
            "WITH facture AS (
                 SELECT * FROM invoices WHERE tenant_id = $1 AND currency = 'USD'
                    AND status = 'partially_paid'),
             remise AS (
                 INSERT INTO discounts (tenant_id, id, student_id, academic_year_id, discount_type,
                                        amount_minor, currency, reason, status, requested_by, nature)
                 SELECT tenant_id, gen_random_uuid(), student_id, academic_year_id, 'fixed', $3,
                        'USD', 'Mérite', 'approved', created_by, $2 FROM facture RETURNING id),
             ligne AS (
                 INSERT INTO invoice_lines (tenant_id, id, invoice_id, description,
                                            unit_amount_minor, discount_minor, total_minor)
                 SELECT tenant_id, gen_random_uuid(), id, 'Minerval', $3, $3, 0 FROM facture
                 RETURNING id, invoice_id)
             INSERT INTO invoice_line_discounts (tenant_id, id, invoice_id, invoice_line_id,
                                                 discount_id, amount_minor)
             SELECT $1, gen_random_uuid(), ligne.invoice_id, ligne.id, remise.id, $3
               FROM ligne, remise",
        )
        .bind(banc.tenant)
        .bind(nature)
        .bind(montant)
        .execute(&mut *connexion)
        .await
        .expect("remise");
    }
    sqlx::query("SET session_replication_role = origin")
        .execute(&mut *connexion)
        .await
        .expect("déclencheurs rétablis");
}

async fn csv(banc: &Banc, chemin: &str, compte: &Compte) -> Vec<Vec<String>> {
    let (statut, _, octets) = banc
        .appeler_brut(
            "GET",
            &format!("{BASE}/finance/export?format=csv&{chemin}"),
            Some(compte),
            None,
            &[],
        )
        .await;
    let texte = String::from_utf8(octets).expect("UTF-8");
    assert_eq!(statut, StatusCode::OK, "{chemin} : {texte}");
    let lignes = texte.trim_start_matches('\u{FEFF}').lines();
    lignes
        .map(|ligne| ligne.split(';').map(str::to_string).collect())
        .collect()
}

/// Valeur d'une colonne, trouvée par son titre.
fn valeur<'a>(lignes: &'a [Vec<String>], numero: &str, titre: &str) -> &'a str {
    let rang = lignes[0].iter().position(|colonne| colonne == titre);
    let rang = rang.unwrap_or_else(|| panic!("{titre} absent : {:?}", lignes[0]));
    let ligne = lignes.iter().find(|ligne| ligne[1] == numero);
    &ligne.unwrap_or_else(|| panic!("{numero} absent : {lignes:?}"))[rang]
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_rapport_dit_le_taux_moyen_et_explique_l_ecart_de_change() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    second_taux(&banc, &ecole).await;
    let comptable = banc.compte("COMPTABLE").await;
    let rapport = lire(&banc, "finance", &comptable).await;

    // 85 000 CDF pour 30 USD : 2 833,33, et non 2 850, la moyenne des deux taux.
    let mode = ligne(tableau(&rapport, "by_method"), "method", "M-Pesa");
    assert_eq!(mode["average_rate"], "2833.33");
    let especes = ligne(tableau(&rapport, "by_method"), "method", "Espèces");
    assert_eq!(especes["average_rate"], Value::Null, "rien n'est converti");

    let change = tableau(&rapport, "exchange");
    let encaisse = ligne(change, "flow", "Encaissé");
    assert_eq!(
        (
            &encaisse["amount"],
            &encaisse["average_rate"],
            &encaisse["lowest_rate"],
            &encaisse["highest_rate"],
        ),
        (
            &montant(85_000, "CDF"),
            &json!("2833.33"),
            &json!("2800"),
            &json!("2900"),
        )
    );
    // 85 000 ÷ 2 900 = 29,31 USD, contre 30 figés.
    assert_eq!(encaisse["equivalent"], montant(3_000, "USD"));
    assert_eq!(encaisse["current_value"], montant(2_931, "USD"));
    assert_eq!(encaisse["difference"], montant(-69, "USD"));
    let depense = ligne(change, "flow", "Dépensé");
    assert_eq!(depense["amount"], montant(-14_000, "CDF"));
    assert_eq!(depense["difference"], montant(17, "USD"));
    let solde = &change["totals"][0]["values"];
    assert_eq!(solde["amount"], montant(71_000, "CDF"));
    assert_eq!(solde["difference"], montant(-52, "USD"));
    let avis = rapport["notices"].to_string();
    assert!(
        avis.contains(
            "(1 USD = 2\u{a0}900 CDF), le solde en francs vaut 24,48 USD, soit 0,52 USD de moins"
        ),
        "{avis}"
    );
    // Les équivalents figés ne bougent pas : 50 USD encaissés, 5 dépensés.
    let equivalents = tableau(&rapport, "equivalents");
    let total = &equivalents["totals"][0]["values"];
    assert_eq!(total["net"], montant(4_500, "USD"));
    // 99 000 CDF convertis pour 35 USD, tous sens confondus.
    assert_eq!(total["average_rate"], "2828.57");

    // Avec un filtre de devise sans conversion, aucun taux n'est inventé.
    let dollars = lire(&banc, "finance?currency=USD", &comptable).await;
    assert!(!codes(&dollars["tables"]).contains(&"exchange"));
    assert!(!dollars["notices"].to_string().contains("Écart de change"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_ligne_du_journal_porte_son_taux_et_sa_nature() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    second_taux(&banc, &ecole).await;
    // Le paiement en francs n'a encore réglé aucune facture : c'est une avance.
    sql(
        &banc,
        "INSERT INTO student_credits (tenant_id, id, student_id, source_payment_id, currency,
                                      amount_minor, remaining_minor)
         SELECT tenant_id, gen_random_uuid(), student_id, id, currency, amount_minor, amount_minor
           FROM payments WHERE tenant_id = $1 AND number = 'PAI-2'",
        &[],
    )
    .await;
    let comptable = banc.compte("COMPTABLE").await;
    let journal = csv(&banc, "table=payments", &comptable).await;
    assert_eq!(
        journal[0],
        [
            "Date",
            "Paiement",
            "Élève",
            "Classe",
            "Mode",
            "Référence",
            "Nature",
            "Devise",
            "Encaissé",
            "Taux (CDF pour 1 USD)",
            "Équivalent (USD)",
            "Avance disponible (CDF)",
        ]
    );
    let taux = "Taux (CDF pour 1 USD)";
    assert_eq!(valeur(&journal, "PAI-1", taux), "");
    assert_eq!(valeur(&journal, "PAI-2", taux), "2800");
    assert_eq!(valeur(&journal, "PAI-4", taux), "2900");
    assert_eq!(valeur(&journal, "PAI-2", "Équivalent (USD)"), "20,00");
    // 20 USD sur une facture de 100 : il reste à payer.
    assert_eq!(valeur(&journal, "PAI-1", "Nature"), "Partiel");
    assert_eq!(valeur(&journal, "PAI-2", "Nature"), "Avance");
    assert_eq!(
        valeur(&journal, "PAI-2", "Avance disponible (CDF)"),
        "56000"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn paiements_partiels_arrieres_et_avances_se_lisent_a_part() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    let (passee, facture) = (Uuid::now_v7(), Uuid::now_v7());
    let eleve = &ecole.eleves_b[1];
    // Une facture de 40 USD de l'an dernier, dont personne n'a rien payé.
    sql(
        &banc,
        "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
         VALUES ($2, $1, '2025-2026', DATE '2025-09-01', DATE '2026-07-02', 'closed')",
        &[passee],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO invoices (tenant_id, id, academic_year_id, student_id, enrollment_id, currency,
                               created_by, issue_date, due_date, number, status, subtotal_minor,
                               total_minor)
         VALUES ($1, $2, $3, $4, $5, 'USD', $6, DATE '2025-10-01', DATE '2025-11-01', 'FAC-VIEILLE',
                 'issued', 4000, 4000)",
        &[
            facture,
            passee,
            eleve.id,
            eleve.inscription,
            banc.directeur.user_id,
        ],
    )
    .await;
    sql(
        &banc,
        "INSERT INTO student_credits (tenant_id, id, student_id, source_payment_id, currency,
                                      amount_minor, remaining_minor)
         SELECT tenant_id, gen_random_uuid(), student_id, id, currency, amount_minor, 40000
           FROM payments WHERE tenant_id = $1 AND number = 'PAI-2'",
        &[],
    )
    .await;
    let comptable = banc.compte("COMPTABLE").await;
    let rapport = lire(&banc, "finance", &comptable).await;
    let situation = tableau(&rapport, "standing");
    let lignes: Vec<(&str, &Value)> = situation["rows"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| {
            let valeurs = &ligne["values"];
            (valeurs["kind"].as_str().expect("situation"), valeurs)
        })
        .collect();
    let noms: Vec<&str> = lignes.iter().map(|(nom, _)| *nom).collect();
    assert_eq!(
        noms,
        [
            "Factures payées en partie",
            "Arriérés de 2026-2027",
            "Arriérés de 2026-2027",
            "Arriérés des années précédentes",
            "Avances des familles",
        ]
    );
    // 100 USD dont 20 réglés ; la première tranche de 50 est échue.
    let partielle = lignes[0].1;
    assert_eq!(
        (
            &partielle["invoices"],
            &partielle["paid"],
            &partielle["balance"]
        ),
        (&json!(1), &montant(2_000, "USD"), &montant(8_000, "USD"))
    );
    assert_eq!(lignes[1].1["balance"], montant(3_000, "USD"));
    assert_eq!(lignes[2].1["balance"], montant(280_000, "CDF"));
    assert_eq!(lignes[3].1["balance"], montant(4_000, "USD"));
    assert_eq!(lignes[3].1["students"], 1);
    let avance = lignes[4].1;
    assert_eq!(avance["advance"], montant(40_000, "CDF"));
    assert_eq!(
        avance["balance"],
        Value::Null,
        "une avance n'est pas une dette"
    );

    // Une bourse de 15 USD et une exonération de 5 USD, déjà déduites du facturé.
    assert!(!codes(&rapport["tables"]).contains(&"discounts"));
    remises(&banc).await;
    let rapport = lire(&banc, "finance", &comptable).await;
    let remises: Vec<Value> = tableau(&rapport, "discounts")["rows"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| json!([ligne["values"]["nature"], ligne["values"]["discounted"]]))
        .collect();
    assert_eq!(
        remises,
        [
            json!(["Exonérations", montant(500, "USD")]),
            json!(["Bourses", montant(1_500, "USD")]),
        ]
    );

    // Un rôle limité à la classe A ne voit ni la dette ni l'avance de la classe B.
    let limite = compte_limite(
        &banc,
        ecole.classe_a,
        &["report.read", "invoice.read", "payment.read"],
    )
    .await;
    let rapport = lire(&banc, "finance", &limite).await;
    let noms: Vec<&Value> = tableau(&rapport, "standing")["rows"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| &ligne["values"]["kind"])
        .collect();
    assert_eq!(noms, ["Factures payées en partie", "Arriérés de 2026-2027"]);
}

/// La somme d'une liste est le chiffre de la synthèse qu'elle détaille.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn factures_avoirs_remboursements_et_depenses_s_exportent_ligne_a_ligne() {
    let (banc, ecole) = banc().await;
    argent(&banc, &ecole).await;
    second_taux(&banc, &ecole).await;
    let approbateur = banc.compte_sans_role().await.user_id;
    for requete in [
        "INSERT INTO credit_notes (tenant_id, id, invoice_id, number, currency, amount_minor,
                                   reason, issued_by)
         SELECT tenant_id, gen_random_uuid(), id, 'AV-1', currency, 1000, 'Transport abandonné',
                created_by
           FROM invoices WHERE tenant_id = $1 AND currency = 'USD' AND $2::uuid IS NOT NULL",
        "INSERT INTO refunds (tenant_id, id, payment_id, number, amount_minor, currency,
                              exchange_rate_id, base_amount_minor, reason, status, requested_by,
                              decided_by, decided_at, paid_by, paid_at)
         SELECT tenant_id, gen_random_uuid(), id, 'RMB-1', 5600, 'CDF', exchange_rate_id, 200,
                'Départ de l''élève', 'paid', cashier_user_id, $2, now(), $2, now()
           FROM payments WHERE tenant_id = $1 AND number = 'PAI-2'",
    ] {
        sql(&banc, requete, &[approbateur]).await;
    }
    sqlx::query(
        "SELECT finance_recalculer_facture(tenant_id, id) FROM invoices WHERE tenant_id = $1",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("recalcul");
    let comptable = banc.compte("COMPTABLE").await;
    let rapport = lire(&banc, "finance", &comptable).await;
    assert_eq!(
        codes(&rapport["lists"]),
        [
            "payments",
            "invoices",
            "credit_notes",
            "refunds",
            "expenses"
        ]
    );
    let francs = ligne(tableau(&rapport, "summary"), "currency", "CDF").clone();

    let factures = csv(&banc, "table=invoices&currency=USD", &comptable).await;
    assert_eq!(factures.len(), 2);
    let numero = factures[1][1].clone();
    for (titre, attendu) in [
        ("État", "Payée en partie"),
        ("Facturé (USD)", "100,00"),
        ("Avoirs (USD)", "10,00"),
        ("Réglé (USD)", "20,00"),
        ("Reste dû (USD)", "70,00"),
        ("En retard (USD)", "20,00"),
    ] {
        assert_eq!(valeur(&factures, &numero, titre), attendu, "{titre}");
    }
    let avoirs = csv(&banc, "table=credit_notes", &comptable).await;
    assert_eq!(valeur(&avoirs, "AV-1", "Motif"), "Transport abandonné");
    assert_eq!(valeur(&avoirs, "AV-1", "Montant (USD)"), "10,00");
    let rendus = csv(&banc, "table=refunds", &comptable).await;
    assert_eq!(valeur(&rendus, "RMB-1", "Paiement"), "PAI-2");
    assert_eq!(valeur(&rendus, "RMB-1", "Remboursé (CDF)"), "5600");
    assert_eq!(valeur(&rendus, "RMB-1", "Taux (CDF pour 1 USD)"), "2800");
    assert_eq!(francs["refunded"], montant(5_600, "CDF"));
    let depenses = csv(&banc, "table=expenses", &comptable).await;
    assert_eq!(valeur(&depenses, "DEP-1", "Bénéficiaire"), "Librairie");
    assert_eq!(valeur(&depenses, "DEP-1", "Dépensé (CDF)"), "14000");
    assert_eq!(valeur(&depenses, "DEP-1", "Taux (CDF pour 1 USD)"), "2800");
    assert_eq!(francs["expenses"], montant(14_000, "CDF"));

    // Sans droit sur les dépenses, la liste n'est ni proposée ni produite.
    let limite = compte_limite(
        &banc,
        ecole.classe_a,
        &[
            "report.read",
            "report.export",
            "invoice.read",
            "payment.read",
        ],
    )
    .await;
    let rapport = lire(&banc, "finance", &limite).await;
    assert!(!codes(&rapport["lists"]).contains(&"expenses"));
    assert_eq!(
        refus(&banc, "finance/export?format=csv&table=expenses", &limite).await,
        (StatusCode::UNPROCESSABLE_ENTITY, "REPORT_EMPTY".to_string())
    );
    // Et une liste d'écritures ne montre que sa classe.
    let siennes = csv(&banc, "table=invoices", &limite).await;
    assert_eq!(siennes.len(), 2, "{siennes:?}");
}
