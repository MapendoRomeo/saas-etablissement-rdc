//! BR-FIN-11 : les écritures d'une année clôturée ne changent plus.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{Contexte, FACTURES, LOT, REMISES, contexte, id};

impl Contexte {
    pub async fn mettre_l_annee(&self, statut: &str) {
        sqlx::query("UPDATE academic_years SET status = $3 WHERE tenant_id = $1 AND id = $2")
            .bind(self.banc.tenant)
            .bind(self.ecole.annee)
            .bind(statut)
            .execute(&self.banc.admin)
            .await
            .expect("statut de l'année");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_cloturee_fige_ses_factures_sans_cacher_ce_qui_est_du() {
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    c.frais_simple("MIN", "USD", 10_000).await;
    let emise = c.facture_emise(aline).await;
    c.echeancier(&emise, &[(15, 4_000), (75, 6_000)]).await;
    let (_, brouillon) = c.facturer(FACTURES, json!({ "student_id": benoit })).await;
    c.mettre_l_annee("closed").await;

    let refuser = |(statut, corps): (StatusCode, Value), geste: &str| {
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &json!("YEAR_CLOSED")),
            "{geste} : {corps}"
        );
    };
    let annee = c.ecole.annee;
    let chemin = |facture: &Value, geste: &str| format!("{FACTURES}/{}/{geste}", id(facture));
    refuser(
        c.poster(&chemin(&brouillon, "issue"), &c.comptable, json!({}))
            .await,
        "émettre un brouillon",
    );
    refuser(
        c.poster(
            &format!("{LOT}/issue"),
            &c.comptable,
            json!({ "invoice_ids": [id(&brouillon)] }),
        )
        .await,
        "émettre des brouillons",
    );
    refuser(
        c.poster(
            &chemin(&emise, "void"),
            &c.comptable,
            json!({ "reason": "Émise par erreur" }),
        )
        .await,
        "annuler",
    );
    refuser(
        c.facturer(
            LOT,
            json!({ "year_id": annee, "class_id": c.ecole.classe_a }),
        )
        .await,
        "facturer",
    );
    refuser(
        c.poster(
            REMISES,
            &c.comptable,
            json!({
                "year_id": annee, "student_id": aline, "discount_type": "percentage",
                "percentage": "10", "reason": "Fratrie de trois enfants",
            }),
        )
        .await,
        "demander une remise",
    );
    let vue = c.relire(&emise).await;
    assert_eq!(vue["year"]["status"], "closed");
    let confirmation = c.banc.confirmation(&c.comptable);
    for (geste, corps) in [
        (
            "credit-notes",
            json!({ "amount_minor": 1_000, "reason": "Trop facturé", "version": vue["version"] }),
        ),
        (
            "payment-plan",
            json!({
                "reason": "Difficultés passagères", "version": vue["version"],
                "installments": [
                    { "due_date": c.dans(10), "amount_minor": 5_000 },
                    { "due_date": c.dans(40), "amount_minor": 5_000 },
                ],
            }),
        ),
    ] {
        let cle = Uuid::now_v7().to_string();
        refuser(
            c.banc
                .appeler_avec(
                    "POST",
                    &chemin(&emise, geste),
                    &c.comptable,
                    Some(corps),
                    &[
                        ("Idempotency-Key", &cle),
                        ("X-Step-Up-Token", &confirmation),
                    ],
                )
                .await,
            geste,
        );
    }

    refuser(
        c.retirer_echeancier(&c.comptable, &vue).await,
        "retirer un échéancier",
    );

    // Rien n'a bougé, et ce qui est dû se lit encore : un arriéré s'encaisse.
    let relue = c.relire(&emise).await;
    assert_eq!(
        (&relue["status"], &relue["balance_minor"], &relue["version"]),
        (&json!("issued"), &json!(10_000), &vue["version"])
    );
    let (_, impayes) = c
        .lire(&format!("{}?year_id={annee}", crate::SOLDES), &c.comptable)
        .await;
    assert_eq!(impayes["total"], 1);

    // Rouverte, avec un motif et une trace, l'année se corrige de nouveau.
    c.mettre_l_annee("active").await;
    let (statut, corps) = c
        .poster(&chemin(&brouillon, "issue"), &c.comptable, json!({}))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}
