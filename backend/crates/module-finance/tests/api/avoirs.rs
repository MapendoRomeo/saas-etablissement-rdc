//! US-13-02 et US-13-07 : une facture émise se corrige par un avoir, et le
//! solde reste facturé − avoirs − payé.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::{Contexte, FACTURES, SOLDES, contexte, id, somme, taille, uuid};

const AVOIRS: &str = "/api/v1/finance/credit-notes";

impl Contexte {
    pub async fn relire(&self, facture: &Value) -> Value {
        let (statut, relue) = self
            .lire(&format!("{FACTURES}/{}", id(facture)), &self.comptable)
            .await;
        assert_eq!(statut, StatusCode::OK, "{relue}");
        relue
    }

    /// Avoir demandé sur la facture telle que `vue` la montre.
    async fn crediter_avec(
        &self,
        compte: &Compte,
        vue: &Value,
        montant: i64,
        cle: &str,
    ) -> (StatusCode, Value) {
        let corps = json!({
            "amount_minor": montant, "reason": "Transport abandonné", "version": vue["version"],
        });
        self.banc
            .appeler_avec(
                "POST",
                &format!("{FACTURES}/{}/credit-notes", id(vue)),
                compte,
                Some(corps),
                &[
                    ("Idempotency-Key", cle),
                    ("X-Step-Up-Token", &self.banc.confirmation(compte)),
                ],
            )
            .await
    }

    async fn crediter(&self, vue: &Value, montant: i64) -> (StatusCode, Value) {
        self.crediter_avec(&self.comptable, vue, montant, &Uuid::now_v7().to_string())
            .await
    }

    /// Avoir accepté sur l'état actuel de la facture.
    pub async fn avoir(&self, facture: &Value, montant: i64) -> Value {
        let vue = self.relire(facture).await;
        let (statut, corrigee) = self.crediter(&vue, montant).await;
        assert_eq!(statut, StatusCode::CREATED, "{corrigee}");
        corrigee
    }

    /// Encaissement dans une autre devise que la facture, comme au guichet : la
    /// référence de l'établissement est le dollar, le taux est figé.
    async fn encaisser_en_francs(&self, facture: &Value, regle: i64, paye: i64) -> Uuid {
        let (tenant, admin) = (self.banc.tenant, &self.banc.admin);
        let (mode, taux, paiement) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO payment_methods (id, tenant_id, code, name, kind)
             VALUES ($1, $2, $3, 'Espèces', 'cash')",
        )
        .bind(mode)
        .bind(tenant)
        .bind(mode.to_string())
        .execute(admin)
        .await
        .expect("mode");
        sqlx::query(
            "INSERT INTO exchange_rates
                 (id, tenant_id, from_currency, to_currency, rate, effective_at, source, status,
                  entered_by, validated_by, validated_at)
             VALUES ($1, $2, 'USD', 'CDF', 2847.55, now(), 'Banque centrale', 'locked', $3, $3,
                     now())",
        )
        .bind(taux)
        .bind(tenant)
        .bind(self.comptable.user_id)
        .execute(admin)
        .await
        .expect("taux");
        sqlx::query(
            "INSERT INTO payments
                 (id, tenant_id, academic_year_id, number, student_id, payer_name, amount_minor,
                  currency, payment_method_id, base_currency, base_amount_minor, exchange_rate_id,
                  cashier_user_id)
             VALUES ($1, $2, $3, $1::text, $4, 'Irène Kabila', $5, 'CDF', $6, 'USD', $7, $8, $9)",
        )
        .bind(paiement)
        .bind(tenant)
        .bind(self.ecole.annee)
        .bind(uuid(&facture["student"]["id"]))
        .bind(paye)
        .bind(mode)
        .bind(regle)
        .bind(taux)
        .bind(self.comptable.user_id)
        .execute(admin)
        .await
        .expect("paiement");
        sqlx::query(
            "INSERT INTO payment_allocations
                 (id, tenant_id, payment_id, invoice_id, amount_payment_minor,
                  amount_invoice_minor, amount_base_minor, exchange_rate_id)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, $5, $6)",
        )
        .bind(tenant)
        .bind(paiement)
        .bind(id(facture))
        .bind(paye)
        .bind(regle)
        .bind(taux)
        .execute(admin)
        .await
        .expect("affectation");
        sqlx::query("SELECT finance_recalculer_facture($1, $2)")
            .bind(tenant)
            .bind(id(facture))
            .execute(admin)
            .await
            .expect("recalcul");
        paiement
    }

    /// Crédits de l'élève nés d'un avoir : `(devise, montant)`, du plus gros au
    /// plus petit.
    async fn credits(&self) -> Vec<(String, i64)> {
        sqlx::query_as(
            "SELECT currency, remaining_minor FROM student_credits
             WHERE tenant_id = $1 AND source_credit_note_id IS NOT NULL
               AND status = 'available' AND remaining_minor = amount_minor
             ORDER BY remaining_minor DESC",
        )
        .bind(self.banc.tenant)
        .fetch_all(&self.banc.admin)
        .await
        .expect("crédits")
    }

    async fn compter(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(self.banc.tenant)
            .fetch_one(&self.banc.admin)
            .await
            .expect("comptage")
    }

    /// Aucun franc perdu ni compté deux fois : chaque paiement se retrouve dans
    /// ses affectations et ses crédits, chaque facture dans ses paiements, ses
    /// avoirs et ses échéances.
    pub async fn verifier_les_comptes(&self) {
        let paiements = self
            .compter(
                "SELECT count(*) FROM payments p
                  WHERE p.tenant_id = $1 AND p.status = 'validated' AND p.amount_minor <>
                     coalesce((SELECT sum(a.amount_payment_minor) FROM payment_allocations a
                                WHERE a.tenant_id = p.tenant_id AND a.payment_id = p.id
                                  AND a.reversed_at IS NULL), 0)
                   + coalesce((SELECT sum(x.remaining_minor) FROM student_credits x
                                WHERE x.tenant_id = p.tenant_id AND x.source_payment_id = p.id), 0)",
            )
            .await;
        assert_eq!(paiements, 0, "paiement déséquilibré");
        let factures = self
            .compter(
                "SELECT count(*) FROM invoices i
                  WHERE i.tenant_id = $1 AND i.number IS NOT NULL AND (
                      i.balance_minor <> i.total_minor - i.credited_minor - i.paid_minor
                   OR i.credited_minor <> coalesce((SELECT sum(n.amount_minor) FROM credit_notes n
                          WHERE n.tenant_id = i.tenant_id AND n.invoice_id = i.id), 0)
                   OR i.paid_minor <> coalesce((SELECT sum(a.amount_invoice_minor)
                          FROM payment_allocations a WHERE a.tenant_id = i.tenant_id
                           AND a.invoice_id = i.id AND a.reversed_at IS NULL), 0)
                   OR i.paid_minor + i.credited_minor <> (SELECT sum(x.paid_minor)
                          FROM invoice_installments x
                         WHERE x.tenant_id = i.tenant_id AND x.invoice_id = i.id))",
            )
            .await;
        assert_eq!(factures, 0, "facture déséquilibrée");
        let (_, synthese) = self
            .lire(&format!("{SOLDES}/overview"), &self.comptable)
            .await;
        for total in synthese["currency_totals"].as_array().expect("totaux") {
            let montant = |champ: &str| total[champ].as_i64().expect("montant");
            assert_eq!(
                montant("invoiced_minor") - montant("credited_minor") - montant("paid_minor"),
                montant("balance_minor"),
                "{total}"
            );
        }
    }
}

pub fn refuse((statut, corps): (StatusCode, Value), attendu: StatusCode, code: &str) -> Value {
    assert_eq!(
        (statut, corps["code"].as_str()),
        (attendu, Some(code)),
        "{corps}"
    );
    corps
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avoir_partiel_baisse_le_solde_et_couvre_les_echeances_dans_l_ordre() {
    let c = contexte().await;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(10, 6_000), (60, 4_000)]))
        .await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    assert_eq!(
        (&facture["credited_minor"], &facture["credit_notes"]),
        (&json!(0), &json!([]))
    );
    let corrigee = c.avoir(&facture, 7_000).await;
    assert_eq!(
        (
            &corrigee["status"],
            &corrigee["credited_minor"],
            &corrigee["paid_minor"],
            &corrigee["balance_minor"],
        ),
        (&json!("issued"), &json!(7_000), &json!(0), &json!(3_000))
    );
    assert_eq!(corrigee["total_minor"], 10_000, "la facture ne change pas");
    assert!(corrigee["version"].as_i64() > facture["version"].as_i64());
    assert_eq!(corrigee["installments"][0]["paid_minor"], 6_000);
    assert_eq!(corrigee["installments"][1]["paid_minor"], 1_000);
    assert_eq!(
        corrigee["next_due_date"],
        corrigee["installments"][1]["due_date"]
    );
    let avoir = &corrigee["credit_notes"][0];
    assert!(
        avoir["number"].as_str().expect("numéro").starts_with("AV-"),
        "{avoir}"
    );
    assert_eq!(
        (
            &avoir["amount_minor"],
            &avoir["released_minor"],
            &avoir["reason"],
            &avoir["issued_by"]["user_id"],
        ),
        (
            &json!(7_000),
            &json!(0),
            &json!("Transport abandonné"),
            &json!(c.comptable.user_id),
        )
    );
    assert!(avoir["issued_at"].is_string());
    c.verifier_les_comptes().await;

    let (avant, apres): (Value, Value) = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'credit_note.issued' AND resource_id = $2",
    )
    .bind(c.banc.tenant)
    .bind(id(avoir))
    .fetch_one(&c.banc.admin)
    .await
    .expect("audit");
    assert_eq!(
        (&avant["balance_minor"], &apres["balance_minor"]),
        (&json!(10_000), &json!(3_000))
    );
    assert_eq!(apres["invoice_id"], json!(id(&facture)));

    // Même en écrivant directement en base, un avoir émis ne se reprend pas.
    let force = sqlx::query("UPDATE credit_notes SET amount_minor = 1 WHERE tenant_id = $1")
        .bind(c.banc.tenant)
        .execute(&c.banc.admin)
        .await;
    assert!(force.is_err());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avoir_total_solde_la_facture_et_empeche_son_annulation() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let soldee = c.avoir(&facture, 10_000).await;
    assert_eq!(
        (
            &soldee["status"],
            &soldee["balance_minor"],
            &soldee["paid_minor"]
        ),
        (&json!("paid"), &json!(0), &json!(0))
    );
    let refus = refuse(
        c.crediter(&soldee, 1).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "CREDIT_NOTE_EXCEEDS_INVOICE",
    );
    assert_eq!(refus["data"]["creditable_minor"], 0);

    let autre = c.facture_emise(c.ecole.eleves_a[1].id).await;
    c.avoir(&autre, 1_000).await;
    refuse(
        c.poster(
            &format!("{FACTURES}/{}/void", id(&autre)),
            &c.comptable,
            json!({ "reason": "Mauvais grade" }),
        )
        .await,
        StatusCode::CONFLICT,
        "INVOICE_HAS_CREDIT_NOTES",
    );
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_soldee_par_avoir_se_refait_sur_demande() {
    let c = contexte().await;
    let eleve = c.ecole.eleves_a[0].id;
    c.remise_approuvee(json!({
        "student_id": eleve, "discount_type": "fixed", "amount_minor": 2_000, "currency": "USD",
    }))
    .await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(eleve).await;
    assert_eq!(facture["total_minor"], 8_000);
    let refaire = format!("{FACTURES}/{}/rebill", id(&facture));
    c.avoir(&facture, 7_999).await;
    refuse(
        c.facturer(&refaire, json!({})).await,
        StatusCode::CONFLICT,
        "INVOICE_NOT_CREDITED",
    );
    c.avoir(&facture, 1).await;

    // La facturation ordinaire ne réclame pas d'elle-même ce que l'école a effacé.
    refuse(
        c.facturer(FACTURES, json!({ "student_id": eleve })).await,
        StatusCode::CONFLICT,
        "ALREADY_INVOICED",
    );
    let (statut, nouvelle) = c.facturer(&refaire, json!({})).await;
    assert_eq!(statut, StatusCode::CREATED, "{nouvelle}");
    // La remise, rendue par l'avoir, s'applique de nouveau.
    assert_eq!(
        (&nouvelle["status"], &nouvelle["total_minor"]),
        (&json!("draft"), &json!(8_000))
    );
    assert_ne!(nouvelle["id"], facture["id"]);
    // Une seule fois : ces frais sont de nouveau facturés.
    refuse(
        c.facturer(&refaire, json!({})).await,
        StatusCode::CONFLICT,
        "ALREADY_INVOICED",
    );
    // Hors de sa classe, un comptable limité ne la trouve pas.
    let limite = c.comptable_limite().await;
    let (statut, corps) = c
        .banc
        .appeler_avec(
            "POST",
            &refaire,
            &limite,
            None,
            &[("Idempotency-Key", &Uuid::now_v7().to_string())],
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_refaite_puis_soldee_par_avoir_se_refait_encore() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let refaire = async |facture: &Value| {
        let chemin = format!("{FACTURES}/{}/rebill", id(facture));
        c.facturer(&chemin, json!({})).await
    };
    let premiere = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.avoir(&premiere, 10_000).await;
    let (statut, deuxieme) = refaire(&premiere).await;
    assert_eq!(statut, StatusCode::CREATED, "{deuxieme}");
    let emettre = format!("{FACTURES}/{}/issue", id(&deuxieme));
    let (statut, emise) = c.poster(&emettre, &c.comptable, json!({})).await;
    assert_eq!(statut, StatusCode::OK, "{emise}");
    c.avoir(&deuxieme, 10_000).await;
    let (statut, troisieme) = refaire(&deuxieme).await;
    assert_eq!(statut, StatusCode::CREATED, "{troisieme}");
    // Une seule facture réclame ces frais, d'où qu'on reparte.
    for facture in [&premiere, &deuxieme] {
        refuse(
            refaire(facture).await,
            StatusCode::CONFLICT,
            "ALREADY_INVOICED",
        );
    }
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avoir_superieur_au_solde_rend_les_derniers_paiements_en_credit() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let eleve = c.ecole.eleves_a[0].id;
    let facture = c.facture_emise(eleve).await;
    c.encaisser(&facture, 5_000).await;
    c.encaisser(&facture, 3_000).await;
    // Solde de 2 000 : 4 000 étaient déjà payés, 3 000 par le dernier paiement.
    let corrigee = c.avoir(&facture, 6_000).await;
    assert_eq!(
        (
            &corrigee["status"],
            &corrigee["paid_minor"],
            &corrigee["credited_minor"],
            &corrigee["balance_minor"],
        ),
        (&json!("paid"), &json!(4_000), &json!(6_000), &json!(0))
    );
    assert_eq!(corrigee["credit_notes"][0]["released_minor"], 4_000);
    assert_eq!(
        c.credits().await,
        [("USD".to_string(), 3_000), ("USD".to_string(), 1_000)]
    );
    // Aucun paiement n'est annulé : la facture ne montre que ce qui la règle encore.
    let paiements = corrigee["payments"].as_array().expect("paiements");
    assert_eq!(paiements.len(), 1, "{corrigee}");
    assert_eq!(
        (
            &paiements[0]["amount_invoice_minor"],
            &paiements[0]["reversed_at"]
        ),
        (&json!(4_000), &Value::Null)
    );
    let (_, releve) = c
        .lire(&format!("{SOLDES}/students/{eleve}"), &c.comptable)
        .await;
    assert_eq!(
        releve["credits"],
        json!([{ "currency": "USD", "remaining_minor": 4_000 }])
    );
    assert_eq!(
        releve["currency_totals"],
        json!([{
            "currency": "USD", "invoiced_minor": 10_000, "credited_minor": 6_000,
            "paid_minor": 4_000, "balance_minor": 0, "overdue_minor": 0,
        }])
    );
    c.verifier_les_comptes().await;

    // Le paiement vraiment annulé, lui, garde sa ligne et sa date.
    sqlx::query(
        "WITH annule AS (
             UPDATE payments SET status = 'reversed', reversed_at = now(), reversed_by = $2,
                    reversal_reason = 'Billets refusés'
              WHERE tenant_id = $1 AND id = $3)
         UPDATE payment_allocations SET reversed_at = now()
          WHERE tenant_id = $1 AND payment_id = $3 AND reversed_at IS NULL",
    )
    .bind(c.banc.tenant)
    .bind(c.comptable.user_id)
    .bind(uuid(&paiements[0]["payment_id"]))
    .execute(&c.banc.admin)
    .await
    .expect("annulation");
    let relue = c.relire(&facture).await;
    assert_eq!(taille(&relue["payments"]), 1, "{relue}");
    assert_eq!(relue["payments"][0]["amount_invoice_minor"], 4_000);
    assert!(relue["payments"][0]["reversed_at"].is_string());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_en_dollars_payee_en_francs_rend_des_francs_au_taux_d_origine() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 3_512).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    // 100 000 francs valent 35,12 dollars au taux du jour du paiement.
    c.encaisser_en_francs(&facture, 3_512, 100_000).await;
    let corrigee = c.avoir(&facture, 1_512).await;
    assert_eq!(
        (&corrigee["paid_minor"], &corrigee["balance_minor"]),
        (&json!(2_000), &json!(0))
    );
    let (paye, regle, reference, taux): (i64, i64, i64, bool) = sqlx::query_as(
        "SELECT amount_payment_minor, amount_invoice_minor, amount_base_minor,
                exchange_rate_id IS NOT NULL
         FROM payment_allocations WHERE tenant_id = $1 AND reversed_at IS NULL",
    )
    .bind(c.banc.tenant)
    .fetch_one(&c.banc.admin)
    .await
    .expect("part conservée");
    // 100 000 × 2 000 ÷ 3 512 = 56 947,6.
    assert_eq!((paye, regle, reference, taux), (56_948, 2_000, 2_000, true));
    assert_eq!(c.credits().await, [("CDF".to_string(), 43_052)]);
    c.verifier_les_comptes().await;
    let (statut, _, octets) = c
        .banc
        .appeler_brut(
            "GET",
            &format!("{AVOIRS}/{}/pdf", id(&corrigee["credit_notes"][0])),
            Some(&c.comptable),
            None,
            &[],
        )
        .await;
    assert!(statut == StatusCode::OK && octets.starts_with(b"%PDF-"));
    if let Ok(dossier) = std::env::var("FACTURE_PDF_DOSSIER") {
        std::fs::write(format!("{dossier}/avoir-francs.pdf"), &octets).expect("copie");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_avoirs_successifs_restent_sous_le_total_de_la_facture() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let premiere = c.avoir(&facture, 3_000).await;
    refuse(
        c.crediter(&facture, 2_000).await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );
    let (statut, seconde) = c.crediter(&premiere, 2_000).await;
    assert_eq!(statut, StatusCode::CREATED, "{seconde}");
    assert_eq!(seconde["credited_minor"], 5_000);
    assert_eq!(somme(&seconde["credit_notes"], "amount_minor"), 5_000);
    let numeros: Vec<&str> = seconde["credit_notes"]
        .as_array()
        .expect("avoirs")
        .iter()
        .map(|avoir| avoir["number"].as_str().expect("numéro"))
        .collect();
    assert!(
        numeros[0].ends_with("-00001") && numeros[1].ends_with("-00002"),
        "{numeros:?}"
    );
    let refus = refuse(
        c.crediter(&seconde, 5_001).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "CREDIT_NOTE_EXCEEDS_INVOICE",
    );
    assert_eq!(
        refus["data"],
        json!({ "creditable_minor": 5_000, "currency": "USD" })
    );
    assert_eq!(c.avoir(&facture, 5_000).await["status"], "paid");
    assert_eq!(c.banc.audits("credit_note.issued").await, 3);
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remboursement_en_attente_reserve_l_argent_du_paiement() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.encaisser(&facture, 8_000).await;
    sqlx::query(
        "INSERT INTO refunds (id, tenant_id, payment_id, number, amount_minor, currency,
                              base_amount_minor, reason, requested_by)
         SELECT gen_random_uuid(), tenant_id, id, 'RMB-TEST', 1000, currency, 1000,
                'Départ de l''élève', cashier_user_id
         FROM payments WHERE tenant_id = $1",
    )
    .bind(c.banc.tenant)
    .execute(&c.banc.admin)
    .await
    .expect("demande");
    let vue = c.relire(&facture).await;
    refuse(
        c.crediter(&vue, 2_001).await,
        StatusCode::CONFLICT,
        "PAYMENT_HAS_PENDING_REFUND",
    );
    assert!(c.credits().await.is_empty());
    assert_eq!(
        c.relire(&facture).await["version"],
        vue["version"],
        "rien n'a bougé"
    );
    // Un avoir qui ne touche pas au paiement reste possible.
    let corrigee = c.avoir(&facture, 2_000).await;
    assert_eq!(corrigee["balance_minor"], 0);
    // Le refus libère l'argent.
    sqlx::query(
        "UPDATE refunds SET status = 'rejected', decided_by = $2, decided_at = now()
         WHERE tenant_id = $1",
    )
    .bind(c.banc.tenant)
    .bind(c.banc.directeur.user_id)
    .execute(&c.banc.admin)
    .await
    .expect("refus");
    c.avoir(&facture, 500).await;
    assert_eq!(c.credits().await, [("USD".to_string(), 500)]);
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_avoirs_simultanes_n_en_font_qu_un() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    c.encaisser(&facture, 6_000).await;
    c.encaisser(&facture, 4_000).await;
    let vue = c.relire(&facture).await;
    let (un, deux) = tokio::join!(c.crediter(&vue, 7_000), c.crediter(&vue, 7_000));
    let mut statuts = [un.0, deux.0];
    statuts.sort_unstable();
    assert_eq!(
        statuts,
        [StatusCode::CREATED, StatusCode::CONFLICT],
        "{} / {}",
        un.1,
        deux.1
    );
    let refus = if un.0 == StatusCode::CONFLICT {
        un.1
    } else {
        deux.1
    };
    assert_eq!(refus["code"], "VERSION_CONFLICT");
    let relue = c.relire(&facture).await;
    assert_eq!(
        (&relue["credited_minor"], &relue["paid_minor"]),
        (&json!(7_000), &json!(3_000))
    );
    assert_eq!(c.credits().await.iter().map(|(_, m)| m).sum::<i64>(), 7_000);
    c.verifier_les_comptes().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_meme_cle_ne_fait_qu_un_avoir() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let cle = "avoir-facture-0001";
    let (statut, premier) = c.crediter_avec(&c.comptable, &facture, 4_000, cle).await;
    assert_eq!(statut, StatusCode::CREATED, "{premier}");
    let (statut, rejoue) = c.crediter_avec(&c.comptable, &facture, 4_000, cle).await;
    assert_eq!((statut, &rejoue), (StatusCode::CREATED, &premier));
    refuse(
        c.crediter_avec(&c.comptable, &facture, 5_000, cle).await,
        StatusCode::CONFLICT,
        "IDEMPOTENCY_KEY_REUSED",
    );
    assert_eq!(taille(&c.relire(&facture).await["credit_notes"]), 1);
    assert_eq!(c.banc.audits("credit_note.issued").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avoir_exige_une_confirmation_un_droit_et_une_facture_emise() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let chemin = format!("{FACTURES}/{}/credit-notes", id(&facture));
    let corps = |montant: i64, motif: &str| json!({ "amount_minor": montant, "reason": motif, "version": facture["version"] });
    // Une session ouverte ne suffit pas ; la clé reste utilisable ensuite.
    let cle = "avoir-sans-preuve-1";
    refuse(
        c.banc
            .appeler_avec(
                "POST",
                &chemin,
                &c.comptable,
                Some(corps(1_000, "Transport abandonné")),
                &[("Idempotency-Key", cle)],
            )
            .await,
        StatusCode::UNAUTHORIZED,
        "STEP_UP_REQUIRED",
    );
    refuse(
        c.poster(&chemin, &c.comptable, corps(1_000, "Transport abandonné"))
            .await,
        StatusCode::BAD_REQUEST,
        "IDEMPOTENCY_KEY_REQUIRED",
    );
    let refus = refuse(
        c.banc
            .appeler_avec(
                "POST",
                &chemin,
                &c.comptable,
                Some(corps(0, " non ")),
                &[("Idempotency-Key", "avoir-invalide-1")],
            )
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    assert_eq!(taille(&refus["details"]), 2, "{refus}");

    let limite = c.comptable_limite().await;
    let (_, etranger) = c.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&c.ecole.parent, StatusCode::FORBIDDEN),
        (&c.ecole.enseignant, StatusCode::FORBIDDEN),
        // Une facture hors de sa classe ou de son école n'existe pas.
        (&limite, StatusCode::NOT_FOUND),
        (&etranger, StatusCode::NOT_FOUND),
    ] {
        let (statut, refus) = c
            .crediter_avec(compte, &facture, 1_000, &Uuid::now_v7().to_string())
            .await;
        assert_eq!(statut, attendu, "{refus}");
    }

    let (statut, brouillon) = c
        .facturer(FACTURES, json!({ "student_id": c.ecole.eleves_a[1].id }))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{brouillon}");
    let annulee = c.facture_emise(c.ecole.eleves_a[2].id).await;
    let (_, annulee) = c
        .poster(
            &format!("{FACTURES}/{}/void", id(&annulee)),
            &c.comptable,
            json!({ "reason": "Mauvais grade" }),
        )
        .await;
    for vue in [&brouillon, &annulee] {
        refuse(
            c.crediter(vue, 1_000).await,
            StatusCode::CONFLICT,
            "INVOICE_NOT_ISSUED",
        );
    }
    assert_eq!(
        c.compter("SELECT count(*) FROM credit_notes WHERE tenant_id = $1")
            .await,
        0
    );
    let (statut, _) = c.crediter_avec(&c.comptable, &facture, 1_000, cle).await;
    assert_eq!(statut, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_lit_et_imprime_les_avoirs_de_ses_seuls_enfants() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let sien = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let autre = c.facture_emise(c.ecole.eleves_a[1].id).await;
    c.encaisser(&sien, 9_000).await;
    let imprimer = |facture: Uuid| {
        let chemin = format!("{FACTURES}/{facture}/pdf");
        let (banc, parent) = (&c.banc, &c.ecole.parent);
        async move {
            let (statut, _, octets) = banc
                .appeler_brut("GET", &chemin, Some(parent), None, &[])
                .await;
            assert!(statut == StatusCode::OK && octets.starts_with(b"%PDF-"));
            octets
        }
    };
    let sans_avoir = imprimer(id(&sien)).await;
    let sien = c.avoir(&sien, 4_000).await;
    let autre = c.avoir(&autre, 1_000).await;
    let (statut, vue) = c
        .lire(&format!("{FACTURES}/{}", id(&sien)), &c.ecole.parent)
        .await;
    assert_eq!(statut, StatusCode::OK, "{vue}");
    let avoir = &vue["credit_notes"][0];
    assert_eq!(
        (&vue["credited_minor"], &avoir["reason"]),
        (&json!(4_000), &json!("Transport abandonné"))
    );
    assert!(
        avoir.get("issued_by").is_none(),
        "une famille ne voit pas l'auteur : {avoir}"
    );

    let (_, etranger) = c.banc.autre_etablissement().await;
    let (sien_id, autre_id) = (id(&sien["credit_notes"][0]), id(&autre["credit_notes"][0]));
    for (avoir, compte, attendu) in [
        (sien_id, &c.comptable, StatusCode::OK),
        (sien_id, &c.ecole.parent, StatusCode::OK),
        (autre_id, &c.ecole.parent, StatusCode::NOT_FOUND),
        (sien_id, &etranger, StatusCode::NOT_FOUND),
        (sien_id, &c.ecole.eleve, StatusCode::FORBIDDEN),
    ] {
        let (statut, entetes, octets) = c
            .banc
            .appeler_brut(
                "GET",
                &format!("{AVOIRS}/{avoir}/pdf"),
                Some(compte),
                None,
                &[],
            )
            .await;
        assert_eq!(statut, attendu);
        if attendu == StatusCode::OK {
            assert_eq!(entetes["content-type"], "application/pdf");
            assert!(octets.starts_with(b"%PDF-") && octets.len() > 1_500);
            if let Ok(dossier) = std::env::var("FACTURE_PDF_DOSSIER") {
                std::fs::write(format!("{dossier}/avoir.pdf"), &octets).expect("copie");
            }
        }
    }
    assert_eq!(c.banc.audits("credit_note.downloaded").await, 2);

    // La facture imprimée montre ses avoirs : elle est plus longue qu'avant.
    let octets = imprimer(id(&sien)).await;
    assert!(octets.len() > sans_avoir.len());
    if let Ok(dossier) = std::env::var("FACTURE_PDF_DOSSIER") {
        std::fs::write(format!("{dossier}/facture-avec-avoir.pdf"), &octets).expect("copie");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avoir_leve_le_retard_et_les_totaux_restent_justes() {
    let c = contexte().await;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 4_000), (90, 6_000)]))
        .await;
    let eleve = c.ecole.eleves_a[0].id;
    let facture = c.facture_ancienne(eleve).await;
    let en_retard = c.relire(&facture).await;
    assert_eq!(
        (&en_retard["overdue"], &en_retard["overdue_minor"]),
        (&json!(true), &json!(4_000))
    );
    c.avoir(&facture, 1_500).await;
    assert_eq!(c.relire(&facture).await["overdue_minor"], 2_500);
    let a_jour = c.avoir(&facture, 2_500).await;
    assert_eq!(
        (&a_jour["overdue"], &a_jour["overdue_minor"]),
        (&json!(false), &json!(0))
    );
    assert_eq!(
        a_jour["next_due_date"],
        a_jour["installments"][1]["due_date"]
    );

    let (_, retards) = c
        .lire(&format!("{SOLDES}?overdue=true"), &c.comptable)
        .await;
    assert_eq!(retards["total"], 0);
    let (_, soldes) = c.lire(SOLDES, &c.comptable).await;
    assert_eq!(
        soldes["items"][0]["currency_totals"],
        json!([{
            "currency": "USD", "invoiced_minor": 10_000, "credited_minor": 4_000,
            "paid_minor": 0, "balance_minor": 6_000, "overdue_minor": 0,
        }])
    );
    let (_, synthese) = c.lire(&format!("{SOLDES}/overview"), &c.comptable).await;
    assert_eq!(
        (
            &synthese["overdue_students"],
            &synthese["currency_totals"][0]["credited_minor"]
        ),
        (&json!(0), &json!(4_000))
    );
    let (_, liste) = c
        .lire(&format!("{FACTURES}?student_id={eleve}"), &c.comptable)
        .await;
    assert_eq!(liste["items"][0]["credited_minor"], 4_000);
    assert_eq!(liste["totals"][0]["credited_minor"], 4_000);
    c.verifier_les_comptes().await;
}
