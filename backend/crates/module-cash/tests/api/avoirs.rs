//! Un avoir (module Factures) rend une part d'un encaissement en crédit : le
//! paiement porte alors plusieurs crédits, que la caisse lit et dépense ensemble.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::commun::{GUICHET, PAIEMENTS, REMBOURSEMENTS, Scene, id, refuse};

impl Scene {
    /// Avoir de `montant` sur une facture soldée par un seul paiement, écrit
    /// comme le ferait le module Factures.
    async fn avoir(&self, facture: Uuid, montant: i64) {
        let avoir = Uuid::now_v7();
        let admin = &self.banc.admin;
        sqlx::query(
            "INSERT INTO credit_notes (id, tenant_id, invoice_id, number, currency, amount_minor,
                                       released_minor, reason, issued_by)
             SELECT $1, tenant_id, id, 'AV-' || $1::text, currency, $4, $4, 'Transport abandonné',
                    created_by
               FROM invoices WHERE tenant_id = $2 AND id = $3",
        )
        .bind(avoir)
        .bind(self.banc.tenant)
        .bind(facture)
        .bind(montant)
        .execute(admin)
        .await
        .expect("avoir");
        sqlx::query(
            "WITH liberee AS (
                 UPDATE payment_allocations SET reversed_at = now()
                  WHERE tenant_id = $1 AND invoice_id = $2 AND reversed_at IS NULL RETURNING *),
             gardee AS (
                 INSERT INTO payment_allocations (id, tenant_id, payment_id, invoice_id,
                     amount_payment_minor, amount_invoice_minor, amount_base_minor)
                 SELECT gen_random_uuid(), tenant_id, payment_id, invoice_id,
                        amount_payment_minor - $3, amount_invoice_minor - $3, amount_base_minor - $3
                   FROM liberee WHERE amount_payment_minor > $3)
             INSERT INTO student_credits (id, tenant_id, student_id, source_payment_id,
                 source_credit_note_id, currency, amount_minor, remaining_minor)
             SELECT gen_random_uuid(), p.tenant_id, p.student_id, p.id, $4, p.currency, $3, $3
               FROM liberee l JOIN payments p ON p.tenant_id = l.tenant_id AND p.id = l.payment_id",
        )
        .bind(self.banc.tenant)
        .bind(facture)
        .bind(montant)
        .bind(avoir)
        .execute(admin)
        .await
        .expect("libération");
        sqlx::query("SELECT finance_recalculer_facture($1, $2)")
            .bind(self.banc.tenant)
            .bind(facture)
            .execute(admin)
            .await
            .expect("recalcul");
    }

    async fn paiement(&self, paiement: &Value) -> Value {
        let (statut, fiche) = self
            .lire(&format!("{PAIEMENTS}/{}", id(paiement)), &self.comptable)
            .await;
        assert_eq!(statut, StatusCode::OK, "{fiche}");
        fiche
    }
}

/// 120 USD reçus pour une facture de 100 : 20 de trop-perçu, puis un avoir de 40.
async fn paiement_a_deux_credits(scene: &Scene) -> (Uuid, Value) {
    let facture = scene.facture(0, "USD", 10_000).await;
    let paiement = scene
        .encaisser(scene.especes(12_000, "USD", &[(facture, 10_000)]))
        .await;
    scene.avoir(facture, 4_000).await;
    assert_eq!(
        scene.etat_facture(facture).await,
        (6_000, 0, "paid".into()),
        "6 000 payés et 4 000 d'avoir soldent la facture"
    );
    (facture, paiement)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_credits_d_un_paiement_se_lisent_et_se_depensent_ensemble() {
    let scene = Scene::ouverte().await;
    let (corrigee, paiement) = paiement_a_deux_credits(&scene).await;
    let fiche = scene.paiement(&paiement).await;
    assert_eq!(
        (
            &fiche["credit"]["amount_minor"],
            &fiche["credit"]["remaining_minor"],
            &fiche["credit"]["status"],
        ),
        (&json!(6_000), &json!(6_000), &json!("available"))
    );
    let autre = scene.facture(0, "USD", 5_000).await;
    let (_, guichet) = scene
        .lire(
            &format!("{GUICHET}?student_id={}", scene.ecole.eleves_a[0].id),
            &scene.comptable,
        )
        .await;
    let situation = &guichet["situation"];
    let credits = situation["credits"].as_array().expect("crédits");
    assert_eq!(credits.len(), 1, "une ligne par paiement : {situation}");
    assert_eq!(
        (&credits[0]["payment"]["id"], &credits[0]["remaining_minor"]),
        (&paiement["id"], &json!(6_000))
    );
    let dues = situation["invoices"].as_array().expect("factures dues");
    assert_eq!(dues.len(), 1, "la facture soldée par avoir n'est plus due");
    assert_eq!(dues[0]["credited_minor"], 0);
    let (_, liste) = scene
        .lire(&format!("{PAIEMENTS}/credits"), &scene.comptable)
        .await;
    assert_eq!(liste["items"].as_array().expect("liste").len(), 1);
    assert_eq!(liste["items"][0]["remaining_minor"], 6_000);

    // Le trop-perçu, plus ancien, part d'abord ; l'avoir complète.
    let (statut, affecte) = scene
        .poster_cle(
            &format!("{PAIEMENTS}/{}/allocations", id(&paiement)),
            &scene.comptable,
            json!({ "allocations": [{ "invoice_id": autre, "amount_invoice_minor": 5_000 }] }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{affecte}");
    assert_eq!(affecte["credit"]["remaining_minor"], 1_000);
    let restes: Vec<(bool, i64, String)> = sqlx::query_as(
        "SELECT source_credit_note_id IS NOT NULL, remaining_minor, status FROM student_credits
         WHERE tenant_id = $1 ORDER BY 1",
    )
    .bind(scene.banc.tenant)
    .fetch_all(&scene.banc.admin)
    .await
    .expect("crédits");
    assert_eq!(
        restes,
        [
            (false, 0, "used".to_string()),
            (true, 1_000, "available".to_string())
        ]
    );
    assert_eq!(scene.etat_facture(autre).await, (5_000, 0, "paid".into()));
    scene.verifier_equilibre().await;

    // Annuler le paiement reprend les deux crédits et rouvre les deux factures ;
    // l'avoir, lui, reste acquis à la famille.
    let (statut, annule) = scene
        .poster(
            &format!("{PAIEMENTS}/{}/reverse", id(&paiement)),
            &scene.comptable,
            json!({ "reason": "Billets refusés par la banque" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{annule}");
    assert_eq!(
        (
            &annule["credit"]["status"],
            &annule["credit"]["remaining_minor"]
        ),
        (&json!("cancelled"), &json!(0))
    );
    assert_eq!(
        scene.etat_facture(corrigee).await,
        (0, 6_000, "issued".into())
    );
    assert_eq!(scene.etat_facture(autre).await, (0, 5_000, "issued".into()));
    assert_eq!(
        scene
            .compter(
                "SELECT coalesce(sum(remaining_minor), 0)::bigint FROM student_credits
                  WHERE tenant_id = $1"
            )
            .await,
        0
    );
    scene.verifier_equilibre().await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remboursement_reprend_tous_les_credits_avant_les_factures() {
    let scene = Scene::ouverte().await;
    let (facture, paiement) = paiement_a_deux_credits(&scene).await;
    let (statut, demande) = scene
        .poster_cle(
            REMBOURSEMENTS,
            &scene.comptable,
            json!({ "payment_id": id(&paiement), "amount_minor": 7_000, "reason": "Départ de l'élève" }),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{demande}");
    let autre = scene.facture(0, "USD", 5_000).await;
    refuse(
        scene
            .poster_cle(
                &format!("{PAIEMENTS}/{}/allocations", id(&paiement)),
                &scene.comptable,
                json!({ "allocations": [{ "invoice_id": autre, "amount_invoice_minor": 5_000 }] }),
            )
            .await,
        StatusCode::CONFLICT,
        "CREDIT_UNDER_REFUND",
    );
    let chemin = format!("{REMBOURSEMENTS}/{}", id(&demande));
    let (statut, _) = scene
        .poster(&format!("{chemin}/approve"), &scene.collegue, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK);
    let (statut, verse) = scene
        .poster_cle(
            &format!("{chemin}/pay"),
            &scene.comptable,
            json!({ "payment_method_id": scene.especes, "cash_register_id": scene.caisse_usd }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{verse}");
    // 2 000 de trop-perçu, 4 000 d'avoir, puis 1 000 repris sur la facture.
    let fiche = scene.paiement(&paiement).await;
    assert_eq!(
        (
            &fiche["credit"]["status"],
            &fiche["credit"]["remaining_minor"],
            &fiche["refundable_minor"],
        ),
        (&json!("refunded"), &json!(0), &json!(5_000))
    );
    assert_eq!(
        scene.etat_facture(facture).await,
        (5_000, 1_000, "partially_paid".into())
    );
    scene.verifier_equilibre().await;
}
