//! Encaissements au guichet, crédits et annulation (US-13-04, US-13-08).

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use crate::commun::{GUICHET, PAIEMENTS, RECUS, SESSIONS, Scene, id, refuse};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_paiement_solde_la_facture_et_emet_son_recu_en_une_fois() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let paiement = scene
        .encaisser(scene.especes(6_000, "USD", &[(facture, 6_000)]))
        .await;
    assert!(
        paiement["number"]
            .as_str()
            .expect("numéro")
            .starts_with("PAI-")
    );
    assert!(
        paiement["receipt"]["number"]
            .as_str()
            .expect("reçu")
            .starts_with("REC-")
    );
    assert_eq!(paiement["status"], "validated");
    assert_eq!(paiement["credit"], json!(null));
    assert_eq!(paiement["allocations"][0]["amount_invoice_minor"], 6_000);
    assert_eq!(paiement["student"]["display_name"], "Kabila Aline");
    assert_eq!(paiement["class"]["display_name"], "1re Électronique A");
    assert_eq!(
        scene.etat_facture(facture).await,
        (6_000, 4_000, "partially_paid".into())
    );
    // Les échéances se soldent dans l'ordre : 5 000 puis 1 000.
    let echeances: Vec<i64> = sqlx::query_scalar(
        "SELECT paid_minor FROM invoice_installments WHERE invoice_id = $1 ORDER BY sequence",
    )
    .bind(facture)
    .fetch_all(&scene.banc.admin)
    .await
    .expect("échéances");
    assert_eq!(echeances, [5_000, 1_000]);

    scene
        .encaisser(scene.especes(4_000, "USD", &[(facture, 4_000)]))
        .await;
    assert_eq!(
        scene.etat_facture(facture).await,
        (10_000, 0, "paid".into())
    );
    scene.verifier_equilibre().await;
    assert_eq!(scene.banc.audits("payment.recorded").await, 2);
    // Le parent vérifié et l'élève sont prévenus, sans montant dans le message.
    let messages: Vec<String> = sqlx::query_scalar(
        "SELECT body FROM notifications WHERE tenant_id = $1 AND recipient_user_id = $2",
    )
    .bind(scene.banc.tenant)
    .bind(scene.ecole.parent.user_id)
    .fetch_all(&scene.banc.admin)
    .await
    .expect("notifications");
    assert_eq!(messages.len(), 2);
    assert!(
        messages
            .iter()
            .all(|m| m.contains("Kabila Aline") && !m.contains("60"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_paiement_cdf_regle_une_facture_usd_au_taux_valide_et_verrouille_ce_taux() {
    let scene = Scene::ouverte().await;
    let taux = scene.taux("2847.55").await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let mut corps = scene.especes(100_000, "CDF", &[(facture, 3_512)]);
    refuse(
        scene
            .poster_cle(PAIEMENTS, &scene.comptable, corps.clone())
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "EXCHANGE_RATE_REQUIRED",
    );
    corps["exchange_rate_id"] = json!(taux);
    let paiement = scene.encaisser(corps).await;
    assert_eq!(paiement["amount_minor"], 100_000);
    assert_eq!(paiement["currency"], "CDF");
    assert_eq!(
        (&paiement["base_amount_minor"], &paiement["base_currency"]),
        (&json!(3_512), &json!("USD"))
    );
    let affectation = &paiement["allocations"][0];
    assert_eq!(affectation["amount_payment_minor"], 100_000);
    assert_eq!(affectation["amount_invoice_minor"], 3_512);
    assert_eq!(affectation["amount_base_minor"], 3_512);
    assert_eq!(paiement["exchange_rate"]["rate"], "2847.55000000");
    assert_eq!(
        paiement["credit"],
        json!(null),
        "l'arrondi ne laisse aucun crédit"
    );
    let statut: String = sqlx::query_scalar("SELECT status FROM exchange_rates WHERE id = $1")
        .bind(taux)
        .fetch_one(&scene.banc.admin)
        .await
        .expect("taux");
    assert_eq!(statut, "locked");

    // Un nouveau taux ne change pas l'historique et rend l'ancien inutilisable.
    scene.taux("2900").await;
    let mut ancien = scene.especes(100_000, "CDF", &[(facture, 3_000)]);
    ancien["exchange_rate_id"] = json!(taux);
    let refus = refuse(
        scene.poster_cle(PAIEMENTS, &scene.comptable, ancien).await,
        StatusCode::CONFLICT,
        "EXCHANGE_RATE_OUTDATED",
    );
    assert_eq!(refus["data"]["exchange_rate"]["rate"], "2900.00000000");
    let (_, relu) = scene
        .lire(&format!("{PAIEMENTS}/{}", id(&paiement)), &scene.comptable)
        .await;
    assert_eq!(relu["exchange_rate"]["id"], json!(taux));
    assert_eq!(relu["base_amount_minor"], 3_512);
    scene.verifier_equilibre().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_paiement_cdf_sans_taux_valide_est_refuse_meme_sur_une_facture_cdf() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "CDF", 50_000).await;
    let corps = scene.especes(50_000, "CDF", &[(facture, 50_000)]);
    refuse(
        scene
            .poster_cle(PAIEMENTS, &scene.comptable, corps.clone())
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "EXCHANGE_RATE_REQUIRED",
    );
    assert_eq!(scene.etat_facture(facture).await.0, 0);
    scene.taux("2500").await;
    let paiement = scene.encaisser(corps).await;
    assert_eq!(paiement["base_amount_minor"], 2_000);
    assert_eq!(paiement["allocations"][0]["amount_base_minor"], 2_000);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_excedent_devient_un_credit_puis_regle_une_autre_facture() {
    let scene = Scene::ouverte().await;
    let premiere = scene.facture(0, "USD", 4_000).await;
    let mut corps = scene.especes(10_000, "USD", &[(premiere, 4_000)]);
    corps["expected_credit_minor"] = json!(0);
    let refus = refuse(
        scene
            .poster_cle(PAIEMENTS, &scene.comptable, corps.clone())
            .await,
        StatusCode::CONFLICT,
        "PAYMENT_PREVIEW_OUTDATED",
    );
    assert_eq!(refus["data"]["credit_minor"], 6_000);
    corps["expected_credit_minor"] = json!(6_000);
    let paiement = scene.encaisser(corps).await;
    assert_eq!(paiement["credit"]["remaining_minor"], 6_000);

    let chemin = format!(
        "{PAIEMENTS}/credits?student_id={}",
        scene.ecole.eleves_a[0].id
    );
    let (_, credits) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(credits["items"][0]["remaining_minor"], 6_000);

    let seconde = scene.facture(0, "USD", 5_000).await;
    let affecter = format!("{PAIEMENTS}/{}/allocations", id(&paiement));
    let saisie =
        json!({ "allocations": [{ "invoice_id": seconde, "amount_invoice_minor": 5_000 }] });
    let (statut, apres) = scene
        .poster_cle(&affecter, &scene.comptable, saisie.clone())
        .await;
    assert_eq!(statut, StatusCode::OK, "{apres}");
    assert_eq!(apres["credit"]["remaining_minor"], 1_000);
    assert_eq!(apres["allocations"].as_array().map(Vec::len), Some(2));
    assert_eq!(scene.etat_facture(seconde).await.2, "paid");
    // Le crédit restant ne suffit pas à une seconde affectation identique.
    let troisieme = scene.facture(0, "USD", 5_000).await;
    refuse(
        scene
            .poster_cle(
                &affecter,
                &scene.comptable,
                json!({ "allocations": [{ "invoice_id": troisieme, "amount_invoice_minor": 1_001 }] }),
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "ALLOCATIONS_EXCEED_PAYMENT",
    );
    scene.verifier_equilibre().await;
    assert_eq!(scene.banc.audits("credit.allocated").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_saisies_invalides_n_ecrivent_rien() {
    let scene = Scene::ouverte().await;
    let taux = scene.taux("2500").await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let autre_eleve = scene.facture(1, "USD", 10_000).await;
    let base = scene.especes(5_000, "USD", &[(facture, 5_000)]);
    let avec = |champ: &str, valeur: serde_json::Value| {
        let mut corps = base.clone();
        corps[champ] = valeur;
        corps
    };
    let part = |facture: Uuid, montant: i64| json!([{ "invoice_id": facture, "amount_invoice_minor": montant }]);
    let invalide = StatusCode::UNPROCESSABLE_ENTITY;
    let mut hors_solde = scene.especes(20_000, "USD", &[(facture, 10_001)]);
    hors_solde["exchange_rate_id"] = json!(taux);
    let mut mobile = avec("payment_method_id", json!(scene.mobile));
    mobile["cash_register_id"] = json!(null);
    for (corps, statut, code) in [
        (avec("amount_minor", json!(0)), invalide, "VALIDATION_ERROR"),
        (
            avec("amount_minor", json!(-5_000)),
            invalide,
            "VALIDATION_ERROR",
        ),
        (
            avec("amount_minor", json!(50.5)),
            invalide,
            "VALIDATION_ERROR",
        ),
        (avec("currency", json!("EUR")), invalide, "VALIDATION_ERROR"),
        (avec("payer_name", json!(" ")), invalide, "VALIDATION_ERROR"),
        (
            avec("cash_register_id", json!(null)),
            invalide,
            "VALIDATION_ERROR",
        ),
        (
            avec("allocations", part(facture, 0)),
            invalide,
            "VALIDATION_ERROR",
        ),
        (
            avec(
                "allocations",
                json!([
                    { "invoice_id": facture, "amount_invoice_minor": 1 },
                    { "invoice_id": facture, "amount_invoice_minor": 2 },
                ]),
            ),
            invalide,
            "VALIDATION_ERROR",
        ),
        (
            avec("allocations", part(facture, 5_001)),
            invalide,
            "ALLOCATIONS_EXCEED_PAYMENT",
        ),
        (
            hors_solde,
            StatusCode::CONFLICT,
            "ALLOCATION_EXCEEDS_BALANCE",
        ),
        (
            avec("allocations", part(autre_eleve, 100)),
            invalide,
            "INVOICE_STUDENT_MISMATCH",
        ),
        (
            avec("allocations", part(Uuid::now_v7(), 100)),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        ),
        (
            avec("student_id", json!(Uuid::now_v7())),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        ),
        (
            avec("payment_method_id", json!(Uuid::now_v7())),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        ),
        (
            avec("cash_register_id", json!(scene.caisse_cdf)),
            invalide,
            "CASH_CURRENCY_MISMATCH",
        ),
        (mobile, invalide, "VALIDATION_ERROR"),
    ] {
        refuse(
            scene.poster_cle(PAIEMENTS, &scene.comptable, corps).await,
            statut,
            code,
        );
    }
    let (statut, corps) = scene.poster(PAIEMENTS, &scene.comptable, base).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::BAD_REQUEST, &json!("IDEMPOTENCY_KEY_REQUIRED"))
    );
    for table in [
        "SELECT count(*) FROM payments WHERE tenant_id = $1",
        "SELECT count(*) FROM receipts WHERE tenant_id = $1",
        "SELECT count(*) FROM payment_allocations WHERE tenant_id = $1",
        "SELECT count(*) FROM student_credits WHERE tenant_id = $1",
        "SELECT count(*) FROM idempotency_keys WHERE tenant_id = $1",
        // Un refus ne laisse pas de trou dans la numérotation.
        "SELECT coalesce(sum(last_number), 0)::bigint FROM document_sequences
          WHERE tenant_id = $1 AND document_type IN ('payment', 'receipt')",
    ] {
        assert_eq!(scene.compter(table).await, 0, "{table}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_brouillon_ne_s_encaisse_pas_et_une_reference_ne_sert_qu_une_fois_par_eleve() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 10_000).await;
    let brouillon = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO invoices (id, tenant_id, academic_year_id, student_id, enrollment_id,
                               currency, subtotal_minor, total_minor, created_by)
         SELECT $1, tenant_id, academic_year_id, student_id, enrollment_id, currency,
                subtotal_minor, total_minor, created_by FROM invoices WHERE id = $2",
    )
    .bind(brouillon)
    .bind(facture)
    .execute(&scene.banc.admin)
    .await
    .expect("brouillon");
    refuse(
        scene
            .poster_cle(
                PAIEMENTS,
                &scene.comptable,
                scene.especes(1_000, "USD", &[(brouillon, 1_000)]),
            )
            .await,
        StatusCode::CONFLICT,
        "INVOICE_NOT_PAYABLE",
    );
    let mut mobile = scene.especes(1_000, "USD", &[(facture, 1_000)]);
    mobile["payment_method_id"] = json!(scene.mobile);
    mobile["cash_register_id"] = json!(null);
    mobile["reference"] = json!("MP261224.1830.A00421");
    let paiement = scene.encaisser(mobile.clone()).await;
    assert_eq!(paiement["cash_session"], json!(null));
    mobile["reference"] = json!("mp261224.1830.a00421");
    refuse(
        scene.poster_cle(PAIEMENTS, &scene.comptable, mobile).await,
        StatusCode::CONFLICT,
        "REFERENCE_ALREADY_USED",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annulation_motivee_libere_les_factures_et_le_credit() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 4_000).await;
    let paiement = scene
        .encaisser(scene.especes(5_000, "USD", &[(facture, 4_000)]))
        .await;
    let annuler = format!("{PAIEMENTS}/{}/reverse", id(&paiement));
    refuse(
        scene
            .poster(&annuler, &scene.comptable, json!({ "reason": "non" }))
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    let (statut, annule) = scene
        .poster(
            &annuler,
            &scene.comptable,
            json!({ "reason": "Montant saisi deux fois" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{annule}");
    assert_eq!(annule["status"], "reversed");
    assert_eq!(annule["reversal_reason"], "Montant saisi deux fois");
    assert_eq!(annule["credit"]["status"], "cancelled");
    assert_eq!(
        annule["allocations"].as_array().map(Vec::len),
        Some(1),
        "l'historique reste lisible"
    );
    assert_eq!(
        scene.etat_facture(facture).await,
        (0, 4_000, "issued".into())
    );
    refuse(
        scene
            .poster(
                &annuler,
                &scene.comptable,
                json!({ "reason": "Encore une fois" }),
            )
            .await,
        StatusCode::CONFLICT,
        "PAYMENT_ALREADY_REVERSED",
    );
    // Les espèces rendues ne comptent plus dans la caisse.
    let (_, courantes) = scene
        .lire(
            &format!("{SESSIONS}/current?cash_register_id={}", scene.caisse_usd),
            &scene.comptable,
        )
        .await;
    assert_eq!(courantes["items"][0]["expected_balance_minor"], 0);
    assert_eq!(courantes["items"][0]["reversed_count"], 1);
    assert_eq!(scene.banc.audits("payment.reversed").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn apres_la_cloture_un_paiement_en_especes_ne_s_annule_plus() {
    let scene = Scene::nouvelle().await;
    let session = scene.ouvrir(scene.caisse_usd, 0).await;
    let facture = scene.facture(0, "USD", 4_000).await;
    let paiement = scene
        .encaisser(scene.especes(4_000, "USD", &[(facture, 4_000)]))
        .await;
    assert_eq!(paiement["reversible"], true);
    let (statut, _) = scene
        .poster(
            &format!("{SESSIONS}/{session}/close"),
            &scene.comptable,
            json!({ "closing_balance_minor": 4_000 }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let chemin = format!("{PAIEMENTS}/{}", id(&paiement));
    let (_, relu) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(relu["reversible"], false);
    refuse(
        scene
            .poster(
                &format!("{chemin}/reverse"),
                &scene.comptable,
                json!({ "reason": "Erreur de saisie" }),
            )
            .await,
        StatusCode::CONFLICT,
        "CASH_SESSION_CLOSED",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_base_refuse_de_reecrire_une_ecriture_financiere() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 4_000).await;
    scene
        .encaisser(scene.especes(5_000, "USD", &[(facture, 4_000)]))
        .await;
    for sql in [
        "UPDATE payments SET amount_minor = 1 WHERE tenant_id = $1",
        "DELETE FROM payments WHERE tenant_id = $1",
        "UPDATE payment_allocations SET amount_invoice_minor = 1 WHERE tenant_id = $1",
        "DELETE FROM payment_allocations WHERE tenant_id = $1",
        "UPDATE student_credits SET amount_minor = 999999 WHERE tenant_id = $1",
        "DELETE FROM student_credits WHERE tenant_id = $1",
        "UPDATE cash_sessions SET opening_balance_minor = 1 WHERE tenant_id = $1",
        "DELETE FROM cash_sessions WHERE tenant_id = $1",
    ] {
        let erreur = sqlx::query(sql)
            .bind(scene.banc.tenant)
            .execute(&scene.banc.admin)
            .await
            .expect_err(sql);
        let texte = erreur.to_string();
        assert!(
            texte.contains("immuable") || texte.contains("violates"),
            "{sql} : {texte}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_guichet_propose_les_factures_dues_dans_l_ordre_des_echeances() {
    let scene = Scene::ouverte().await;
    let taux = scene.taux("2500").await;
    let recente = scene.facture(0, "USD", 10_000).await;
    let ancienne = scene.facture(0, "CDF", 80_000).await;
    sqlx::query(
        "UPDATE invoice_installments SET paid_minor = amount_minor WHERE invoice_id = $1 AND sequence = 1",
    )
    .bind(recente)
    .execute(&scene.banc.admin)
    .await
    .expect("première tranche payée");
    let chemin = format!("{GUICHET}?student_id={}", scene.ecole.eleves_a[0].id);
    let (statut, guichet) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::OK, "{guichet}");
    assert_eq!(guichet["base_currency"], "USD");
    assert_eq!(guichet["exchange_rate"]["id"], json!(taux));
    assert_eq!(guichet["methods"][0]["kind"], "cash");
    assert_eq!(guichet["registers"][0]["session"]["mine"], true);
    let situation = &guichet["situation"];
    assert_eq!(situation["payers"], json!(["Kabila Irène"]));
    let factures = situation["invoices"].as_array().expect("factures");
    assert_eq!(factures.len(), 2);
    assert_eq!(id(&factures[0]), ancienne, "échéance dépassée d'abord");
    assert_eq!(factures[0]["overdue_minor"], 40_000);
    assert_eq!(factures[1]["overdue_minor"], 0);
    assert_eq!(factures[0]["label"], "Minerval");
    let (_, sans_eleve) = scene.lire(GUICHET, &scene.comptable).await;
    assert_eq!(sans_eleve["situation"], json!(null));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_journal_filtre_recherche_et_totalise_par_devise() {
    let scene = Scene::ouverte().await;
    scene.taux("2500").await;
    let usd = scene.facture(0, "USD", 10_000).await;
    let cdf = scene.facture(0, "CDF", 90_000).await;
    let premier = scene
        .encaisser(scene.especes(2_000, "USD", &[(usd, 2_000)]))
        .await;
    scene
        .encaisser(scene.especes(3_000, "USD", &[(usd, 3_000)]))
        .await;
    scene
        .encaisser(scene.especes(90_000, "CDF", &[(cdf, 90_000)]))
        .await;
    let (statut, _) = scene
        .poster(
            &format!("{PAIEMENTS}/{}/reverse", id(&premier)),
            &scene.comptable,
            json!({ "reason": "Erreur de montant" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);

    let (_, tout) = scene
        .lire(&format!("{PAIEMENTS}?page_size=2"), &scene.comptable)
        .await;
    assert_eq!(
        (&tout["total"], tout["items"].as_array().map(Vec::len)),
        (&json!(3), Some(2))
    );
    let totaux = tout["totals"].as_array().expect("totaux");
    assert_eq!(totaux.len(), 3, "CDF validé, USD annulé, USD validé");
    let valide_usd = totaux
        .iter()
        .find(|t| t["currency"] == "USD" && t["status"] == "validated")
        .expect("total USD");
    assert_eq!(valide_usd["amount_minor"], 3_000);

    for (requete, attendu) in [
        ("currency=CDF", 1),
        ("status=reversed", 1),
        ("q=kabila", 3),
        ("q=KAB%C3%8CLA%20aline", 3),
        ("q=tshibangu", 0),
        ("q=100%25", 0),
        ("from=2000-01-01&to=2000-12-31", 0),
    ] {
        let (_, page) = scene
            .lire(&format!("{PAIEMENTS}?{requete}"), &scene.comptable)
            .await;
        assert_eq!(page["total"], attendu, "{requete}");
    }
    let numero = premier["receipt"]["number"].as_str().expect("numéro");
    let (_, page) = scene
        .lire(&format!("{PAIEMENTS}?q={numero}"), &scene.comptable)
        .await;
    assert_eq!(page["total"], 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_famille_lit_le_nom_du_caissier_jamais_son_compte() {
    let scene = Scene::ouverte().await;
    let parent = &scene.ecole.parent;
    let encaisser = || scene.encaisser(scene.especes(1_000, "USD", &[]));
    let anonyme = encaisser().await;
    // Compte sans fiche de personne : son seul libellé est une adresse e-mail.
    let vu_par_le_parent = async |paiement: &serde_json::Value| {
        let (_, fiche) = scene
            .lire(&format!("{PAIEMENTS}/{}", id(paiement)), parent)
            .await;
        let (_, liste) = scene.lire(PAIEMENTS, parent).await;
        let ligne = liste["items"]
            .as_array()
            .expect("paiements")
            .iter()
            .find(|ligne| ligne["id"] == paiement["id"])
            .expect("paiement de l'enfant")
            .clone();
        let recu = paiement["receipt"]["id"].as_str().expect("reçu");
        let (_, recu) = scene.lire(&format!("{RECUS}/{recu}"), parent).await;
        for corps in [&fiche, &liste, &recu] {
            let texte = corps.to_string();
            assert!(!texte.contains(&scene.comptable.email), "adresse : {texte}");
            assert!(
                !texte.contains(&scene.comptable.user_id.to_string()),
                "compte : {texte}"
            );
        }
        assert_eq!(fiche["cashier"], ligne["cashier"]);
        (
            fiche["cashier"].clone(),
            recu["snapshot"]["cashier"].clone(),
        )
    };
    assert_eq!(vu_par_le_parent(&anonyme).await, (json!(null), json!(null)));

    scene
        .banc
        .personne("Nsimba", "Béatrice", Some(scene.comptable.user_id))
        .await;
    let signe = encaisser().await;
    assert_eq!(
        vu_par_le_parent(&signe).await,
        (
            json!({ "label": "Béatrice Nsimba" }),
            json!("Béatrice Nsimba")
        )
    );
    // L'école, elle, sait quel compte a encaissé.
    let (_, fiche) = scene
        .lire(&format!("{PAIEMENTS}/{}", id(&signe)), &scene.collegue)
        .await;
    assert_eq!(fiche["cashier"]["user_id"], json!(scene.comptable.user_id));
}
