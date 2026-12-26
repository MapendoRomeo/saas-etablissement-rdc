//! US-05-04 : souscription, échéances, retard, suspension, résiliation, et
//! accord avec le statut de l'établissement.

use axum::http::StatusCode;
use chrono::{Days, Months, NaiveDate};
use serde_json::json;

use crate::commun::{Plateforme, aujourdhui, chemin, cle, texte, uuid};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn souscrire_ouvre_la_periode_et_emet_la_premiere_facture() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;

    // Le code d'un établissement du banc porte son identifiant.
    let sans_abonnement = format!(
        "/api/v1/platform/subscriptions/unsubscribed?q={}",
        client.id.simple()
    );
    let avant = p.banc.parcourir(&sans_abonnement, &p.admin, 1).await;
    assert_eq!(avant[0]["id"], json!(client.id));

    let abonnement = p.abonner(&client, &offre, false).await;
    let jour = aujourdhui();
    let fin = jour + Months::new(1) - Days::new(1);
    assert_eq!(abonnement["status"], "active");
    assert_eq!(abonnement["tenant"]["id"], json!(client.id));
    assert_eq!(abonnement["current_period_start"], json!(jour));
    assert_eq!(abonnement["current_period_end"], json!(fin));
    assert_eq!(abonnement["student_count"], 0);
    assert_eq!(abonnement["events"][0]["type"], "created");

    let factures = p.factures(&client).await;
    assert_eq!(factures.len(), 1);
    let facture = &factures[0];
    let numero = texte(&facture["number"]);
    assert!(
        numero.starts_with(&jour.format("FS-%Y-").to_string()),
        "{numero}"
    );
    assert_eq!(facture["amount_minor"], 10_000);
    assert_eq!(facture["balance_minor"], 10_000);
    assert_eq!(facture["status"], "issued");
    assert_eq!(facture["overdue"], false);
    assert_eq!(facture["due_date"], json!(jour + Days::new(10)));

    p.banc.parcourir(&sans_abonnement, &p.admin, 0).await;

    // Le journal est celui de l'établissement abonné, pas celui de la plateforme.
    assert_eq!(p.audits(&client, "subscription.created").await, 1);
    assert_eq!(p.audits(&client, "saas_invoice.issued").await, 1);
    assert_eq!(p.banc.audits("subscription.created").await, 0);
    assert_eq!(p.notifications(&client, "subscription.changed").await, 1);

    let (statut, corps) = p
        .souscrire(json!({ "tenant_id": client.id, "plan_id": offre["id"], "auto_renew": true }))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "SUBSCRIPTION_EXISTS")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_souscription_incoherente_ou_sans_permission_est_refusee() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({ "trial_days": 0 })).await;
    let retiree = p.offre(json!({ "active": false })).await;
    let demain = aujourdhui() + Days::new(2);
    let inconnu = uuid::Uuid::now_v7();
    for (saisie, statut, code) in [
        (
            json!({ "plan_id": offre["id"], "trial": true }),
            422,
            "PLAN_WITHOUT_TRIAL",
        ),
        (json!({ "plan_id": retiree["id"] }), 409, "PLAN_INACTIVE"),
        (json!({ "plan_id": inconnu }), 404, "NOT_FOUND"),
        (
            json!({ "plan_id": offre["id"], "tenant_id": inconnu }),
            404,
            "NOT_FOUND",
        ),
        (
            json!({ "plan_id": offre["id"], "start_date": demain }),
            422,
            "START_DATE_INVALID",
        ),
        (
            json!({ "plan_id": offre["id"], "auto_renew": null }),
            422,
            "VALIDATION_ERROR",
        ),
    ] {
        let mut corps = json!({ "tenant_id": client.id, "auto_renew": true });
        for (cle, valeur) in saisie.as_object().expect("objet") {
            corps[cle] = valeur.clone();
        }
        let (obtenu, reponse) = p.souscrire(corps).await;
        assert_eq!(
            (obtenu.as_u16(), texte(&reponse["code"])),
            (statut, code),
            "{reponse}"
        );
    }
    let corps = json!({ "tenant_id": client.id, "plan_id": offre["id"], "auto_renew": true });
    for compte in [&p.comptable, &client.direction, &p.banc.directeur] {
        let (statut, _) = p
            .banc
            .appeler(
                "POST",
                "/api/v1/platform/subscriptions",
                compte,
                Some(corps.clone()),
            )
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    let (statut, _) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/platform/subscriptions",
            &client.direction,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/platform/subscriptions?status=inconnu",
            &p.admin,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_periodes_se_calculent_depuis_l_ancre_sans_derive() {
    let p = Plateforme::nouvelle().await;
    let jour = |texte: &str| texte.parse::<NaiveDate>().expect("date");
    for (ancre, rythme, rang, attendu) in [
        ("2026-01-31", "monthly", 1, "2026-02-28"),
        ("2026-01-31", "monthly", 2, "2026-03-31"),
        ("2027-11-30", "quarterly", 1, "2028-02-29"),
        ("2027-11-30", "quarterly", 2, "2028-05-30"),
        ("2028-02-29", "yearly", 1, "2029-02-28"),
        ("2028-02-29", "yearly", 4, "2032-02-29"),
    ] {
        let obtenu: NaiveDate = sqlx::query_scalar("SELECT saas_borne_periode($1, $2, $3)")
            .bind(jour(ancre))
            .bind(rythme)
            .bind(rang)
            .fetch_one(&p.banc.admin)
            .await
            .expect("borne");
        assert_eq!(obtenu, jour(attendu), "{ancre} {rythme} {rang}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_renouvellement_facture_chaque_periode_ecoulee_une_seule_fois() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({ "payment_terms_days": 60 })).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    // Contrat commencé deux mois plus tôt, dont seule la première période est
    // facturée : le worker n'est pas passé depuis.
    p.vieillir(
        "UPDATE saas_subscriptions
            SET anchor_date = (anchor_date - interval '2 months')::date,
                current_period_start = (anchor_date - interval '2 months')::date,
                current_period_end = saas_borne_periode((anchor_date - interval '2 months')::date,
                                                        'monthly', 1) - 1,
                processed_on = processed_on - 60
          WHERE id = $1",
        uuid(&abonnement["id"]),
    )
    .await;
    p.vieillir(
        "UPDATE saas_invoices SET period_start = (period_start - interval '2 months')::date
          WHERE subscription_id = $1",
        uuid(&abonnement["id"]),
    )
    .await;

    // Chemin du worker : sans acteur, une fois par jour.
    module_platform::traiter_echeances(&p.banc.etat.tenant_db)
        .await
        .expect("traitement");
    let lu = p.lire(&abonnement).await;
    assert_eq!(lu["status"], "active");
    let debut: NaiveDate = texte(&lu["current_period_start"]).parse().expect("date");
    let fin: NaiveDate = texte(&lu["current_period_end"]).parse().expect("date");
    assert!(
        debut <= aujourdhui() && aujourdhui() <= fin,
        "{debut} {fin}"
    );
    let factures = p.factures(&client).await;
    assert_eq!(factures.len(), 3, "{factures:?}");
    assert_eq!(p.audits(&client, "saas_invoice.issued").await, 3);

    // Rejeu, par le worker puis à la demande : rien de plus.
    module_platform::traiter_echeances(&p.banc.etat.tenant_db)
        .await
        .expect("traitement");
    p.traiter_echeances().await;
    assert_eq!(p.factures(&client).await.len(), 3);
    assert_eq!(p.lire(&abonnement).await["version"], lu["version"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_impaye_passe_par_la_grace_puis_suspend_et_le_reglement_retablit() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    let id = uuid(&abonnement["id"]);

    p.vieillir(
        "UPDATE saas_invoices SET issue_date = issue_date - 20, due_date = due_date - 20
          WHERE subscription_id = $1",
        id,
    )
    .await;
    p.traiter_echeances().await;
    let en_retard = p.lire(&abonnement).await;
    assert_eq!(en_retard["status"], "past_due");
    assert_eq!(en_retard["overdue_invoices"], 1);
    // La grâce court à partir du constat, même si le retard est plus ancien.
    assert_eq!(en_retard["grace_until"], json!(aujourdhui() + Days::new(5)));
    // Pendant la grâce, l'école travaille et elle est prévenue.
    assert_eq!(p.statut_etablissement(&client).await, "active");
    let (statut, corps) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/subscriptions/current",
            &client.direction,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps["subscription"]["status"], "past_due");
    assert_eq!(p.notifications(&client, "subscription.changed").await, 2);

    p.vieillir(
        "UPDATE saas_subscriptions SET grace_until = grace_until - 10 WHERE id = $1",
        id,
    )
    .await;
    p.traiter_echeances().await;
    let suspendu = p.lire(&abonnement).await;
    assert_eq!(suspendu["status"], "suspended");
    assert_eq!(suspendu["suspension_cause"], "unpaid");
    assert_eq!(p.statut_etablissement(&client).await, "suspended");
    let (statut, _) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/subscriptions/current",
            &client.direction,
            None,
        )
        .await;
    assert_eq!(
        statut,
        StatusCode::UNAUTHORIZED,
        "les sessions sont fermées"
    );
    assert_eq!(p.audits(&client, "subscription.suspended").await, 1);
    assert_eq!(p.audits(&client, "tenant.suspended").await, 1);

    let facture = p.factures(&client).await.remove(0);
    let (statut, regle) = p
        .encaisser(
            &facture,
            &cle(),
            json!({
                "amount_minor": 10_000, "currency": "USD", "method": "transfer",
                "reference": "VIR-1", "paid_on": aujourdhui(),
            }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{regle}");
    assert_eq!(regle["invoice"]["status"], "paid");
    assert_eq!(p.lire(&abonnement).await["status"], "active");
    assert_eq!(p.statut_etablissement(&client).await, "active");
    assert_eq!(p.audits(&client, "subscription.reactivated").await, 1);
    assert_eq!(p.audits(&client, "tenant.reactivated").await, 1);
    assert_eq!(p.audits(&client, "saas_invoice.paid").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_decision_de_la_plateforme_ne_se_leve_pas_par_un_reglement() {
    let p = Plateforme::nouvelle().await;
    let offre = p.offre(json!({})).await;
    let reglement = |reference: &str| {
        json!({
            "amount_minor": 10_000, "currency": "USD", "method": "transfer",
            "reference": reference, "paid_on": aujourdhui(),
        })
    };

    // Suspension décidée sur l'abonnement : le règlement ne la lève pas.
    let client = p.client().await;
    let abonnement = p.abonner(&client, &offre, false).await;
    let (statut, corps) = p.decider(&abonnement, "suspend", false).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["suspension_cause"], "decision");
    assert_eq!(p.statut_etablissement(&client).await, "suspended");
    let facture = p.factures(&client).await.remove(0);
    let (statut, _) = p.encaisser(&facture, &cle(), reglement("VIR-A")).await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(p.lire(&abonnement).await["status"], "suspended");
    let (statut, corps) = p.decider(&abonnement, "suspend", false).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "SUBSCRIPTION_STATE_INVALID")
    );
    let (statut, corps) = p.decider(&abonnement, "reactivate", false).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "active");
    assert_eq!(p.statut_etablissement(&client).await, "active");

    // Établissement suspendu par ailleurs (US-05-02) : l'abonnement se
    // régularise, l'établissement reste suspendu.
    let autre = p.client().await;
    let abonnement = p.abonner(&autre, &offre, false).await;
    p.vieillir(
        "UPDATE saas_invoices SET issue_date = issue_date - 20, due_date = due_date - 20
          WHERE subscription_id = $1",
        uuid(&abonnement["id"]),
    )
    .await;
    p.traiter_echeances().await;
    let (statut, _) = p
        .banc
        .appeler(
            "POST",
            &format!("/api/v1/platform/tenants/{}/suspend", autre.id),
            &p.admin,
            Some(json!({ "reason": "Enquête en cours" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let facture = p.factures(&autre).await.remove(0);
    let (statut, _) = p.encaisser(&facture, &cle(), reglement("VIR-B")).await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(p.lire(&abonnement).await["status"], "active");
    assert_eq!(p.statut_etablissement(&autre).await, "suspended");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn reactiver_l_etablissement_releve_l_abonnement_suspendu() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    let id = uuid(&abonnement["id"]);
    p.vieillir(
        "UPDATE saas_invoices SET issue_date = issue_date - 20, due_date = due_date - 20
          WHERE subscription_id = $1",
        id,
    )
    .await;
    p.traiter_echeances().await;
    p.vieillir(
        "UPDATE saas_subscriptions SET grace_until = grace_until - 10 WHERE id = $1",
        id,
    )
    .await;
    p.traiter_echeances().await;
    assert_eq!(p.lire(&abonnement).await["status"], "suspended");

    // Depuis l'écran des établissements (US-05-02), sans règlement.
    let (statut, _) = p
        .banc
        .appeler(
            "POST",
            &format!("/api/v1/platform/tenants/{}/reactivate", client.id),
            &p.admin,
            Some(json!({ "reason": "Accord de paiement" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    // Les échéances d'un autre test peuvent passer aussitôt après : le retour se lit
    // dans l'historique.
    let lu = p.lire(&abonnement).await;
    let retour = lu["events"]
        .as_array()
        .expect("historique")
        .iter()
        .find(|evenement| evenement["type"] == "reactivated")
        .expect("retour");
    assert_eq!(retour["to_status"], "active");
    assert_eq!(retour["reason"], "Établissement réactivé");
    assert_eq!(retour["actor"], json!(p.admin.email));
    // La facture reste due : nouveau délai de grâce, pas de coupure immédiate.
    p.traiter_echeances().await;
    let lu = p.lire(&abonnement).await;
    assert_eq!(lu["status"], "past_due");
    assert_eq!(lu["grace_until"], json!(aujourdhui() + Days::new(5)));
    assert_eq!(p.statut_etablissement(&client).await, "active");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_essai_se_convertit_ou_expire_et_un_nouvel_abonnement_retablit_l_acces() {
    let p = Plateforme::nouvelle().await;
    let offre = p.offre(json!({})).await;

    let client = p.client().await;
    let essai = p.abonner(&client, &offre, true).await;
    assert_eq!(essai["status"], "trial");
    assert_eq!(essai["trial_end"], json!(aujourdhui() + Days::new(29)));
    assert!(
        p.factures(&client).await.is_empty(),
        "un essai n'est pas facturé"
    );
    let (statut, actif) = p.decider(&essai, "activate", false).await;
    assert_eq!(statut, StatusCode::OK, "{actif}");
    assert_eq!(actif["status"], "active");
    assert_eq!(p.factures(&client).await.len(), 1);

    let autre = p.client().await;
    let essai = p.abonner(&autre, &offre, true).await;
    let id = uuid(&essai["id"]);
    // Rappel à l'approche de la fin, une seule fois.
    p.vieillir(
        "UPDATE saas_subscriptions SET trial_end = trial_end - 25,
                current_period_start = current_period_start - 25,
                current_period_end = current_period_end - 25 WHERE id = $1",
        id,
    )
    .await;
    p.traiter_echeances().await;
    p.traiter_echeances().await;
    assert_eq!(p.notifications(&autre, "subscription.changed").await, 1);
    let (_, alertes) = p
        .banc
        .appeler(
            "GET",
            "/api/v1/platform/subscriptions?alert=due_soon&page_size=100",
            &p.comptable,
            None,
        )
        .await;
    assert!(
        alertes["items"]
            .as_array()
            .expect("liste")
            .iter()
            .any(|item| item["id"] == essai["id"]
                && item["due_soon"] == true
                && item["days_left"] == 4),
        "{alertes}"
    );
    assert!(alertes["summary"]["due_soon"].as_i64().expect("compteur") >= 1);

    p.vieillir(
        "UPDATE saas_subscriptions SET trial_end = trial_end - 25,
                current_period_start = current_period_start - 25,
                current_period_end = current_period_end - 25 WHERE id = $1",
        id,
    )
    .await;
    p.traiter_echeances().await;
    assert_eq!(p.lire(&essai).await["status"], "expired");
    assert_eq!(p.statut_etablissement(&autre).await, "suspended");
    let (statut, corps) = p.decider(&essai, "reactivate", false).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "SUBSCRIPTION_STATE_INVALID")
    );

    let nouveau = p.abonner(&autre, &offre, false).await;
    assert_eq!(nouveau["status"], "active");
    assert_eq!(p.statut_etablissement(&autre).await, "active");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_resiliation_attend_la_fin_de_periode_ou_prend_effet_aussitot() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({ "price_minor": 0 })).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    assert!(
        p.factures(&client).await.is_empty(),
        "une offre gratuite ne se facture pas"
    );
    let id = uuid(&abonnement["id"]);

    let (statut, corps) = p.decider(&abonnement, "cancel", false).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "active");
    assert!(corps["cancellation_requested_at"].is_string());
    let (statut, corps) = p.decider(&abonnement, "cancel", false).await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "CANCELLATION_ALREADY_REQUESTED")
    );
    let (statut, corps) = p.decider(&abonnement, "resume", false).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert!(corps["cancellation_requested_at"].is_null());

    p.decider(&abonnement, "cancel", false).await;
    p.vieillir(
        "UPDATE saas_subscriptions SET current_period_start = current_period_start - 40,
                current_period_end = current_period_end - 40, anchor_date = anchor_date - 40
          WHERE id = $1",
        id,
    )
    .await;
    p.traiter_echeances().await;
    let fini = p.lire(&abonnement).await;
    assert_eq!(fini["status"], "cancelled");
    assert!(fini["ended_at"].is_string());
    assert_eq!(p.statut_etablissement(&client).await, "suspended");

    // Sans renouvellement, la fin de période vaut expiration.
    let sans_suite = p.client().await;
    let (_, abonnement) = p
        .souscrire(json!({
            "tenant_id": sans_suite.id, "plan_id": offre["id"], "auto_renew": false,
        }))
        .await;
    p.vieillir(
        "UPDATE saas_subscriptions SET current_period_start = current_period_start - 40,
                current_period_end = current_period_end - 40, anchor_date = anchor_date - 40
          WHERE id = $1",
        uuid(&abonnement["id"]),
    )
    .await;
    p.traiter_echeances().await;
    assert_eq!(p.lire(&abonnement).await["status"], "expired");

    let presse = p.client().await;
    let abonnement = p.abonner(&presse, &offre, false).await;
    let (statut, corps) = p.decider(&abonnement, "cancel", true).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "cancelled");
    assert_eq!(p.statut_etablissement(&presse).await, "suspended");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn changer_d_offre_garde_les_factures_et_l_historique() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let mensuelle = p.offre(json!({ "name": "Mensuelle" })).await;
    let annuelle = p
        .offre(json!({
            "name": "Annuelle", "billing_interval": "yearly", "price_minor": 2_500_000,
            "modules": ["finance", "payroll"],
        }))
        .await;
    // Une offre en francs ne se crée plus ; celles d'avant continuent de facturer.
    sqlx::query("UPDATE saas_plans SET currency = 'CDF' WHERE id = $1")
        .bind(uuid(&annuelle["id"]))
        .execute(&p.banc.admin)
        .await
        .expect("offre d'avant la règle");
    let abonnement = p.abonner(&client, &mensuelle, false).await;
    let saisie = json!({
        "plan_id": annuelle["id"], "reason": "Passage à l'année", "version": abonnement["version"],
    });
    let (statut, change) = p
        .banc
        .appeler(
            "PUT",
            &chemin(&abonnement, "/plan"),
            &p.admin,
            Some(saisie.clone()),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{change}");
    assert_eq!(change["plan"]["name"], "Annuelle");
    assert_eq!(
        change["current_period_end"],
        abonnement["current_period_end"]
    );
    assert_eq!(
        change["modules"],
        json!(["school", "people", "staff", "finance", "payroll"])
    );
    assert_eq!(change["events"][0]["type"], "plan_changed");
    assert_eq!(change["events"][0]["details"]["from_plan"], "Mensuelle");
    let factures = p.factures(&client).await;
    assert_eq!(factures.len(), 1);
    assert_eq!(
        factures[0]["amount_minor"], 10_000,
        "la facture émise ne change pas"
    );

    let (statut, corps) = p
        .banc
        .appeler("PUT", &chemin(&abonnement, "/plan"), &p.admin, Some(saisie))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "VERSION_CONFLICT")
    );

    // La période suivante part au nouveau rythme et au nouveau prix.
    p.vieillir(
        "UPDATE saas_subscriptions SET current_period_start = current_period_start - 40,
                current_period_end = current_period_end - 40, anchor_date = anchor_date - 40
          WHERE id = $1",
        uuid(&abonnement["id"]),
    )
    .await;
    p.traiter_echeances().await;
    let lu = p.lire(&abonnement).await;
    let debut: NaiveDate = texte(&lu["current_period_start"]).parse().expect("date");
    assert_eq!(
        lu["current_period_end"],
        json!(debut + Months::new(12) - Days::new(1))
    );
    let nouvelle = p
        .factures(&client)
        .await
        .into_iter()
        .find(|facture| facture["currency"] == "CDF")
        .expect("facture annuelle");
    assert_eq!(nouvelle["amount_minor"], 2_500_000);
    assert_eq!(nouvelle["period_start"], lu["current_period_start"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn archiver_un_etablissement_clot_son_abonnement() {
    let p = Plateforme::nouvelle().await;
    let client = p.client().await;
    let offre = p.offre(json!({})).await;
    let abonnement = p.abonner(&client, &offre, false).await;
    let (statut, _) = p
        .banc
        .appeler(
            "POST",
            &format!("/api/v1/platform/tenants/{}/archive", client.id),
            &p.admin,
            Some(json!({ "reason": "Fermeture définitive" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let lu = p.lire(&abonnement).await;
    assert_eq!(lu["status"], "cancelled");
    assert_eq!(lu["events"][0]["reason"], "Établissement archivé");
    assert_eq!(lu["events"][0]["automatic"], false);
    let (statut, corps) = p
        .souscrire(json!({ "tenant_id": client.id, "plan_id": offre["id"], "auto_renew": true }))
        .await;
    assert_eq!(
        (statut, texte(&corps["code"])),
        (StatusCode::CONFLICT, "TENANT_ARCHIVED")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_echeance_ne_coupe_pas_l_etablissement_des_administrateurs() {
    let p = Plateforme::nouvelle().await;
    let offre = p.offre(json!({})).await;
    let (statut, essai) = p
        .souscrire(json!({
            "tenant_id": p.banc.tenant, "plan_id": offre["id"], "trial": true, "auto_renew": true,
        }))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{essai}");
    p.vieillir(
        "UPDATE saas_subscriptions SET trial_end = trial_end - 40,
                current_period_start = current_period_start - 40,
                current_period_end = current_period_end - 40 WHERE id = $1",
        uuid(&essai["id"]),
    )
    .await;
    p.traiter_echeances().await;
    // L'administrateur garde sa session : lui seul peut encore agir.
    let lu = p.lire(&essai).await;
    assert_eq!(lu["status"], "expired");
    assert_eq!(lu["events"][0]["details"]["tenant_suspended"], false);
    assert_eq!(lu["tenant"]["status"], "active");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_etablissements_sans_abonnement_se_lisent_page_par_page() {
    let p = Plateforme::nouvelle().await;
    // Le même nom pour tous : l'identifiant seul les départage. Un mot propre au
    // test les sépare des établissements créés par les autres.
    let mot = p.banc.tenant.simple().to_string();
    sqlx::query(
        "INSERT INTO tenants (id, code, name, status)
         SELECT gen_random_uuid(), 'no' || n || 'z-' || $1, 'Lycée des Sœurs', 'active'
           FROM generate_series(1, 101) n",
    )
    .bind(&mot)
    .execute(&p.banc.admin)
    .await
    .expect("établissements");
    let chemin = format!("/api/v1/platform/subscriptions/unsubscribed?q=z-{mot}");
    p.banc.parcourir(&chemin, &p.admin, 101).await;
    let trouves = p
        .banc
        .parcourir(&format!("{chemin}%20SOEURS%20no9z"), &p.admin, 1)
        .await;
    assert_eq!(trouves[0]["code"], json!(format!("no9z-{mot}")));
}
