//! US-05-05 : numérotation, règlements idempotents, taux figé, avoirs.

use axum::http::StatusCode;
use chrono::Days;
use kernel::{Devise, Taux};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::banc::{Compte, textes_du_pdf};

use crate::commun::{Plateforme, aujourdhui, cle, texte, uuid};

const FACTURES: &str = "/api/v1/platform/invoices";
const TAUX: &str = "/api/v1/platform/invoices/exchange-rates";

fn reglement(montant: i64, devise: &str) -> Value {
    json!({
        "amount_minor": montant, "currency": devise, "method": "transfer",
        "reference": "VIR-42", "paid_on": aujourdhui(),
    })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_reglement_n_est_enregistre_qu_une_fois() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    p.abonner(&client, &offre, false).await;
    let facture = p.factures(&client).await.remove(0);

    // Deux envois simultanés de la même clé, comme un double clic.
    let cle_unique = cle();
    let (premier, second) = tokio::join!(
        p.encaisser(&facture, &cle_unique, reglement(4_000, "USD")),
        p.encaisser(&facture, &cle_unique, reglement(4_000, "USD")),
    );
    assert_eq!(premier.0, StatusCode::CREATED, "{}", premier.1);
    assert_eq!(second.0, StatusCode::CREATED, "{}", second.1);
    assert_eq!(premier.1["payment"], second.1["payment"]);
    assert!(texte(&premier.1["payment"]["receipt_number"]).starts_with("RS-"));
    assert_eq!(p.audits(&client, "saas_invoice.paid").await, 1);

    let (statut, corps) = p
        .encaisser(&facture, &cle_unique, reglement(5_000, "USD"))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "IDEMPOTENCY_KEY_REUSED")
    );
    let (statut, corps) = p.encaisser(&facture, &cle(), reglement(6_001, "USD")).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNPROCESSABLE_ENTITY, "PAYMENT_EXCEEDS_BALANCE")
    );
    let (_, lue) = p
        .banc
        .appeler(
            "GET",
            &format!("{FACTURES}/{}", texte(&facture["id"])),
            &p.comptable,
            None,
        )
        .await;
    assert_eq!(lue["status"], "partially_paid");
    assert_eq!(lue["paid_minor"], 4_000);
    assert_eq!(lue["balance_minor"], 6_000);
    assert!(lue["paid_at"].is_null());

    let (statut, soldee) = p.encaisser(&facture, &cle(), reglement(6_000, "USD")).await;
    assert_eq!(statut, StatusCode::CREATED, "{soldee}");
    assert_eq!(soldee["invoice"]["status"], "paid");
    assert!(soldee["invoice"]["paid_at"].is_string());
    assert_eq!(
        soldee["invoice"]["payments"]
            .as_array()
            .expect("règlements")
            .len(),
        2
    );
    let (statut, corps) = p.encaisser(&facture, &cle(), reglement(1, "USD")).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "INVOICE_CLOSED")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_invalide_ou_sans_permission_ne_touche_pas_la_facture() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    p.abonner(&client, &offre, false).await;
    let facture = p.factures(&client).await.remove(0);
    let chemin = format!("{FACTURES}/{}/payments", texte(&facture["id"]));

    let (statut, corps) = p
        .banc
        .appeler("POST", &chemin, &p.comptable, Some(reglement(100, "USD")))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::BAD_REQUEST, "IDEMPOTENCY_KEY_REQUIRED")
    );
    let (statut, corps) = p
        .encaisser(
            &facture,
            &cle(),
            json!({
                "amount_minor": 0, "currency": "EUR", "method": "troc", "paid_on": aujourdhui(),
            }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        corps["details"].as_array().expect("détails").len(),
        4,
        "{corps}"
    );
    let mut demain = reglement(100, "USD");
    demain["paid_on"] = json!(aujourdhui() + Days::new(2));
    let (statut, corps) = p.encaisser(&facture, &cle(), demain).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNPROCESSABLE_ENTITY, "PAYMENT_DATE_INVALID")
    );

    // La facturation est séparée de l'administration (PRD § 9.2) : le super
    // administrateur la lit sans l'écrire ; l'école ne voit que la sienne.
    for compte in [&p.admin, &client.direction] {
        for (methode, chemin, corps) in [
            ("GET", FACTURES.to_string(), None),
            ("GET", format!("{FACTURES}/{}", texte(&facture["id"])), None),
            ("GET", TAUX.to_string(), None),
            (
                "POST",
                TAUX.to_string(),
                Some(json!({ "rate": "2850", "source": "Test" })),
            ),
        ] {
            let (statut, _) = p.banc.appeler(methode, &chemin, compte, corps).await;
            let attendu = if methode == "GET" && compte.user_id == p.admin.user_id {
                StatusCode::OK
            } else {
                StatusCode::FORBIDDEN
            };
            assert_eq!(statut, attendu, "{methode} {chemin}");
        }
        let (statut, _) = p
            .banc
            .appeler_avec(
                "POST",
                &chemin,
                compte,
                Some(reglement(100, "USD")),
                &[("idempotency-key", &cle())],
            )
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    let (statut, _) = p
        .banc
        .appeler(
            "GET",
            &format!("{FACTURES}/{}", uuid::Uuid::now_v7()),
            &p.comptable,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    assert_eq!(p.factures(&client).await[0]["balance_minor"], 10_000);
}

/// Seul test qui saisit des taux : le taux en vigueur vaut pour toute la base.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_reglement_en_francs_fige_le_taux_de_la_plateforme() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    p.abonner(&client, &offre, false).await;
    let facture = p.factures(&client).await.remove(0);
    let saisir = async |taux: &str| {
        let (statut, corps) = p
            .banc
            .appeler(
                "POST",
                TAUX,
                &p.comptable,
                Some(json!({ "rate": taux, "source": "Banque centrale" })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps
    };
    let ancien = saisir("2847.55").await;
    assert_eq!(ancien["rate"], "2847.55000000");
    // Le rappel de la dernière minute : le taux a changé avant l'envoi.
    let courant = saisir("2850").await;
    let (_, liste) = p.banc.appeler("GET", TAUX, &p.comptable, None).await;
    assert_eq!(liste["current"]["id"], courant["id"]);
    assert_eq!(p.banc.audits("saas_rate.entered").await, 2);

    let mut perime = reglement(100_000, "CDF");
    perime["exchange_rate_id"] = ancien["id"].clone();
    let (statut, corps) = p.encaisser(&facture, &cle(), perime).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "RATE_OUTDATED")
    );

    let taux = Taux {
        de: Devise::Usd,
        vers: Devise::Cdf,
        valeur: Decimal::from(2850),
    };
    let lire = async || {
        let chemin = format!("{FACTURES}/{}", texte(&facture["id"]));
        p.banc.appeler("GET", &chemin, &p.comptable, None).await.1
    };
    // L'écran affiche ce solde converti sans rien calculer.
    let lue = lire().await;
    assert_eq!(lue["settlement"]["currency"], "CDF");
    assert_eq!(lue["settlement"]["balance_minor"], 285_000);
    assert_eq!(lue["settlement"]["exchange_rate"]["id"], courant["id"]);
    let mut saisie = reglement(100_000, "CDF");
    saisie["exchange_rate_id"] = courant["id"].clone();
    let (statut, corps) = p.encaisser(&facture, &cle(), saisie).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    // 100 000 / 2 850 = 35,0877… → 35,09 USD, comme `kernel::Taux`.
    assert_eq!(corps["payment"]["invoice_amount_minor"], 3_509);
    assert_eq!(taux.convertir(100_000, Devise::Cdf), Some(3_509));
    assert_eq!(corps["payment"]["exchange_rate"], "2850.00000000");

    // Le solde exprimé en francs solde exactement la facture.
    let reste = corps["invoice"]["balance_minor"].as_i64().expect("solde");
    let mut solde = reglement(
        taux.convertir(reste, Devise::Usd).expect("conversion"),
        "CDF",
    );
    solde["exchange_rate_id"] = courant["id"].clone();
    let (statut, corps) = p.encaisser(&facture, &cle(), solde).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["invoice"]["status"], "paid");
    assert_eq!(corps["invoice"]["balance_minor"], 0);

    saisir("3000").await;
    let relue = lire().await;
    assert_eq!(relue["payments"][0]["exchange_rate"], "2850.00000000");
    assert!(relue["settlement"].is_null(), "plus rien à régler");
    let modification = sqlx::query("UPDATE saas_exchange_rates SET rate = 1 WHERE id = $1")
        .bind(uuid(&courant["id"]))
        .execute(&p.banc.admin)
        .await;
    assert!(modification.is_err(), "un taux ne se modifie jamais");

    let (statut, corps) = p
        .banc
        .appeler(
            "POST",
            TAUX,
            &p.comptable,
            Some(json!({ "rate": "-1", "source": "" })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["details"].as_array().expect("détails").len(), 2);

    // La liste s'arrête aux cinquante derniers, et le dit.
    sqlx::query(
        "INSERT INTO saas_exchange_rates (id, rate, effective_at, source, entered_by)
         SELECT gen_random_uuid(), 1500 + n, TIMESTAMPTZ '2001-01-01' + make_interval(days => n),
                'Archive', $1
         FROM generate_series(1, 51) n",
    )
    .bind(p.comptable.user_id)
    .execute(&p.banc.admin)
    .await
    .expect("anciens taux");
    let (_, liste) = p.banc.appeler("GET", TAUX, &p.comptable, None).await;
    assert_eq!(liste["limit"], 50);
    let rendus = liste["items"].as_array().expect("taux");
    assert_eq!(rendus.len(), 50);
    assert_eq!(rendus[0]["rate"], "3000.00000000", "les plus récents");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_se_corrige_par_un_avoir_jamais_autrement() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    let facture = p.factures(&client).await.remove(0);
    let avoir = async |facture: &Value, cle: &str, montant: i64| {
        p.banc
            .appeler_avec(
                "POST",
                &format!("{FACTURES}/{}/credit-notes", texte(&facture["id"])),
                &p.comptable,
                Some(json!({ "amount_minor": montant, "reason": "Erreur de tarif" })),
                &[("idempotency-key", cle)],
            )
            .await
    };
    let emettre = async || {
        p.banc
            .appeler(
                "POST",
                FACTURES,
                &p.comptable,
                Some(json!({ "subscription_id": abonnement["id"] })),
            )
            .await
    };
    let (statut, corps) = emettre().await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "INVOICE_ALREADY_ISSUED")
    );

    let cle_avoir = cle();
    let (statut, partiel) = avoir(&facture, &cle_avoir, 2_500).await;
    assert_eq!(statut, StatusCode::CREATED, "{partiel}");
    assert!(texte(&partiel["credit_note"]["number"]).starts_with("AS-"));
    assert_eq!(partiel["invoice"]["balance_minor"], 7_500);
    assert_eq!(partiel["invoice"]["status"], "issued");
    let (statut, rejoue) = avoir(&facture, &cle_avoir, 2_500).await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(rejoue["credit_note"], partiel["credit_note"]);
    let (statut, corps) = avoir(&facture, &cle(), 7_501).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::UNPROCESSABLE_ENTITY, "CREDIT_EXCEEDS_INVOICE")
    );
    let (statut, annulee) = avoir(&facture, &cle(), 7_500).await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(annulee["invoice"]["status"], "void");
    assert_eq!(p.audits(&client, "saas_invoice.credited").await, 2);

    // Un geste commercial n'est pas refacturé tout seul ; le comptable peut
    // réémettre la période.
    p.traiter_echeances().await;
    assert_eq!(p.factures(&client).await.len(), 1);
    let (statut, nouvelle) = emettre().await;
    assert_eq!(statut, StatusCode::CREATED, "{nouvelle}");
    assert_ne!(nouvelle["number"], facture["number"]);
    assert_eq!(p.factures(&client).await.len(), 2);

    // Un avoir sur une facture réglée laisse un trop-perçu visible.
    let (statut, _) = p
        .encaisser(&nouvelle, &cle(), reglement(10_000, "USD"))
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    let (statut, corps) = avoir(&nouvelle, &cle(), 1_000).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["invoice"]["status"], "paid");
    assert_eq!(corps["invoice"]["balance_minor"], -1_000);

    // Même le propriétaire de la base ne réécrit ni n'efface une pièce.
    for sql in [
        "UPDATE saas_invoices SET amount_minor = 1 WHERE id = $1",
        "UPDATE saas_invoices SET paid_minor = 0 WHERE id = $1",
        "DELETE FROM saas_invoices WHERE id = $1",
        "DELETE FROM saas_payments WHERE invoice_id = $1",
        "UPDATE saas_credit_notes SET amount_minor = 1 WHERE invoice_id = $1",
    ] {
        let resultat = sqlx::query(sql)
            .bind(uuid(&nouvelle["id"]))
            .execute(&p.banc.admin)
            .await;
        assert!(resultat.is_err(), "{sql}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_numeros_se_suivent_sans_trou() {
    let p = Plateforme::nouvelle().await;
    // Année fictive propre à ce test : les autres émettent en parallèle.
    let annee = 3_000 + i32::try_from(uuid::Uuid::new_v4().as_u128() % 1_000_000).expect("année");
    let suivant = "SELECT saas_prochain_numero('invoice', $1)";
    let mut abandonnee = p.banc.admin.begin().await.expect("transaction");
    let numero: String = sqlx::query_scalar(suivant)
        .bind(annee)
        .fetch_one(&mut *abandonnee)
        .await
        .expect("numéro");
    assert_eq!(numero, format!("FS-{annee}-00001"));
    abandonnee.rollback().await.expect("annulation");
    // Un échec ne consomme pas de numéro.
    for attendu in ["00001", "00002"] {
        let numero: String = sqlx::query_scalar(suivant)
            .bind(annee)
            .fetch_one(&p.banc.admin)
            .await
            .expect("numéro");
        assert_eq!(numero, format!("FS-{annee}-{attendu}"));
    }

    // Émissions simultanées de plusieurs clients.
    let offre = p.offre(json!({})).await;
    let (a, b, c) = (p.client().await, p.client().await, p.client().await);
    tokio::join!(
        p.abonner(&a, &offre, false),
        p.abonner(&b, &offre, false),
        p.abonner(&c, &offre, false),
    );
    for (table, colonne) in [
        ("SELECT number FROM saas_invoices", "factures"),
        ("SELECT receipt_number FROM saas_payments", "reçus"),
        ("SELECT number FROM saas_credit_notes", "avoirs"),
    ] {
        let numeros: Vec<String> = sqlx::query_scalar(table)
            .fetch_all(&p.banc.admin)
            .await
            .expect("numéros");
        let mut rangs: Vec<i64> = numeros
            .iter()
            .filter_map(|numero| numero.split('-').nth(2)?.parse().ok())
            .collect();
        rangs.sort_unstable();
        let attendus: Vec<i64> = (1..=i64::try_from(rangs.len()).expect("taille")).collect();
        assert_eq!(rangs, attendus, "{colonne} : trou ou doublon");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_filtre_et_l_ecole_ne_voit_que_ses_factures() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let autre = p.client().await;
    let offre = p.offre(json!({})).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    p.abonner(&autre, &offre, false).await;
    p.vieillir(
        "UPDATE saas_invoices SET issue_date = issue_date - 20, due_date = due_date - 20
          WHERE subscription_id = $1",
        uuid(&abonnement["id"]),
    )
    .await;
    let facture = p.factures(&client).await.remove(0);
    let lister = async |filtre: &str| {
        let (statut, corps) = p
            .banc
            .appeler("GET", &format!("{FACTURES}?{filtre}"), &p.comptable, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    };
    let par_numero = lister(&format!("q={}", texte(&facture["number"]).to_lowercase())).await;
    assert_eq!(par_numero["total"], 1);
    assert_eq!(par_numero["items"][0]["overdue"], true);
    assert_eq!(par_numero["page_size"], 25);
    let retard = lister(&format!("overdue=true&tenant_id={}", client.id)).await;
    assert_eq!(retard["total"], 1);
    assert_eq!(
        lister(&format!("overdue=true&tenant_id={}", autre.id)).await["total"],
        0
    );
    assert_eq!(
        lister(&format!("status=paid&tenant_id={}", client.id)).await["total"],
        0
    );
    let usd = retard["currency_totals"]
        .as_array()
        .expect("totaux")
        .iter()
        .find(|total| total["currency"] == "USD")
        .expect("USD")
        .clone();
    assert!(usd["overdue_minor"].as_i64().expect("retard") >= 10_000);

    // Côté école : la sienne, avec ses règlements ; jamais celle d'une autre.
    let (statut, siennes) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/subscriptions/invoices",
            &client.direction,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(siennes["total"], 1);
    assert_eq!(siennes["items"][0]["id"], facture["id"]);
    assert_eq!(siennes["items"][0]["payments"], json!([]));
    let (_, vides) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/subscriptions/invoices",
            &p.banc.directeur,
            None,
        )
        .await;
    assert_eq!(vides["total"], 0);
}

/// Factures et reçus imprimés (FR-SBS-003, UX-TNT-10) : l'école les siens, la plateforme
/// tous, et personne d'autre.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn factures_et_recus_se_telechargent_des_deux_cotes() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let voisine = p.client().await;
    let offre = p.offre(json!({ "name": "Offre Essentielle" })).await;
    p.abonner(&client, &offre, false).await;
    let facture = p.factures(&client).await.remove(0);
    let (statut, regle) = p.encaisser(&facture, &cle(), reglement(4_000, "USD")).await;
    assert_eq!(statut, StatusCode::CREATED, "{regle}");
    let (id, recu) = (
        texte(&facture["id"]).to_string(),
        texte(&regle["payment"]["id"]).to_string(),
    );
    let lire = async |chemin: &str, compte: &Compte| {
        p.banc
            .appeler_brut("GET", chemin, Some(compte), None, &[])
            .await
    };
    for (cote, compte) in [
        ("platform", &p.comptable),
        ("platform", &p.admin),
        ("subscriptions", &client.direction),
    ] {
        let (statut, entetes, pdf) =
            lire(&format!("/api/v1/{cote}/invoices/{id}/pdf"), compte).await;
        assert_eq!(statut, StatusCode::OK, "{cote}");
        assert_eq!(entetes["content-type"], "application/pdf");
        assert_eq!(
            entetes["content-disposition"],
            format!(
                "inline; filename=\"facture-{}.pdf\"",
                texte(&facture["number"])
            )
        );
        let textes = textes_du_pdf(&pdf).join("\n");
        for attendu in [
            "FACTURE",
            texte(&facture["number"]),
            "École du banc",
            "Abonnement Offre Essentielle",
            "100,00\u{a0}USD",
            texte(&regle["payment"]["receipt_number"]),
            "Reste à régler : 60,00\u{a0}USD.",
            "au taux de la plateforme le jour du",
        ] {
            assert!(textes.contains(attendu), "{attendu} : {textes}");
        }
        let (statut, _, pdf) = lire(&format!("/api/v1/{cote}/receipts/{recu}/pdf"), compte).await;
        assert_eq!(statut, StatusCode::OK, "{cote}");
        let textes = textes_du_pdf(&pdf).join("\n");
        for attendu in [
            "REÇU",
            texte(&regle["payment"]["receipt_number"]),
            "40,00\u{a0}USD",
            "Virement, VIR-42",
        ] {
            assert!(textes.contains(attendu), "{attendu} : {textes}");
        }
    }
    // Chaque remise est au journal de l'école concernée, qui distingue les siennes.
    assert_eq!(p.audits(&client, "saas_invoice.downloaded").await, 4);
    assert_eq!(
        p.audits(&client, "subscription_invoice.downloaded").await,
        2
    );
    // Un reçu téléchargé se retrouve avec sa facture.
    let ressources: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT resource_id) FROM audit_events
          WHERE tenant_id = $1 AND action LIKE '%\\_invoice.downloaded'",
    )
    .bind(client.id)
    .fetch_one(&p.banc.admin)
    .await
    .expect("audit");
    assert_eq!(ressources, 1);

    // Ni l'école voisine, ni une facture prise pour un reçu.
    for (chemin, compte, attendu) in [
        (
            format!("/api/v1/subscriptions/invoices/{id}/pdf"),
            &voisine.direction,
            StatusCode::NOT_FOUND,
        ),
        (
            format!("/api/v1/subscriptions/receipts/{recu}/pdf"),
            &voisine.direction,
            StatusCode::NOT_FOUND,
        ),
        (
            format!("/api/v1/subscriptions/receipts/{id}/pdf"),
            &client.direction,
            StatusCode::NOT_FOUND,
        ),
        (
            format!("/api/v1/platform/invoices/{id}/pdf"),
            &client.direction,
            StatusCode::FORBIDDEN,
        ),
        (
            format!("/api/v1/platform/receipts/{}/pdf", uuid::Uuid::now_v7()),
            &p.comptable,
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (statut, _, _) = lire(&chemin, compte).await;
        assert_eq!(statut, attendu, "{chemin}");
    }

    // Le site passe par un lien signé, comme pour les autres documents.
    for (chemin, compte) in [
        (
            format!("/api/v1/subscriptions/receipts/{recu}/pdf"),
            &client.direction,
        ),
        (format!("/api/v1/platform/invoices/{id}/pdf"), &p.comptable),
    ] {
        let (statut, lien) = p
            .banc
            .appeler(
                "POST",
                "/api/v1/downloads",
                compte,
                Some(json!({ "path": chemin })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{lien}");
        let (statut, _, pdf) = p
            .banc
            .appeler_brut("GET", texte(&lien["url"]), None, None, &[])
            .await;
        assert_eq!(statut, StatusCode::OK);
        assert!(pdf.starts_with(b"%PDF"));
    }

    // Annulée par un avoir, la facture le dit en travers de la page.
    let autre = p.factures(&voisine).await;
    assert!(autre.is_empty());
    p.abonner(&voisine, &offre, false).await;
    let annulee = p.factures(&voisine).await.remove(0);
    let (statut, _) = p
        .banc
        .appeler_avec(
            "POST",
            &format!("{FACTURES}/{}/credit-notes", texte(&annulee["id"])),
            &p.comptable,
            Some(json!({ "amount_minor": 10_000, "reason": "Erreur d'offre" })),
            &[("idempotency-key", &cle())],
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    let chemin = format!(
        "/api/v1/subscriptions/invoices/{}/pdf",
        texte(&annulee["id"])
    );
    let (_, _, pdf) = lire(&chemin, &voisine.direction).await;
    let textes = textes_du_pdf(&pdf).join("\n");
    assert!(
        textes.contains("ANNULÉE") && textes.contains("Erreur d'offre"),
        "{textes}"
    );
}
