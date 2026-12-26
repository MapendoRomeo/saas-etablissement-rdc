//! US-13-11 : l'école rappelle une facture en retard, une fois par semaine au plus.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::{Contexte, FACTURES, contexte, id, taille};

const RELANCES: &str = "/api/v1/finance/invoices/reminders";

impl Contexte {
    async fn relancer(&self, compte: &Compte, corps: Value) -> (StatusCode, Value) {
        self.poster(RELANCES, compte, corps).await
    }

    async fn rappels(&self) -> Vec<(String, Option<String>, Value)> {
        self.banc
            .notifications(&self.ecole.parent, "invoice.reminder")
            .await
    }

    /// Recule les relances d'autant de jours : la table refuse toute modification
    /// par l'application, l'essai passe par le propriétaire.
    async fn vieillir_les_relances(&self, jours: i32) {
        sqlx::query(
            "UPDATE invoice_reminders SET sent_at = sent_at - make_interval(days => $2)
             WHERE tenant_id = $1",
        )
        .bind(self.banc.tenant)
        .bind(jours)
        .execute(&self.banc.admin)
        .await
        .expect("relances vieillies");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_facture_en_retard_se_relance_une_fois_par_semaine_et_la_trace_reste() {
    let c = contexte().await;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    let facture = c.facture_ancienne(c.ecole.eleves_a[0].id).await;
    let demande = json!({ "invoice_ids": [id(&facture)] });
    for refuse in [&c.ecole.parent, &c.ecole.enseignant] {
        assert_eq!(
            c.relancer(refuse, demande.clone()).await.0,
            StatusCode::FORBIDDEN
        );
    }

    let (statut, bilan) = c.relancer(&c.comptable, demande.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{bilan}");
    assert_eq!(
        (&bilan["reminded_invoices"], &bilan["accounts"]),
        (&json!(1), &json!(1))
    );
    let recus = c.rappels().await;
    assert_eq!(recus.len(), 1);
    let (texte, lien, donnees) = &recus[0];
    assert!(
        texte.contains(&format!("ANC-{}", id(&facture)))
            && !["USD", "60", "6 000"].iter().any(|m| texte.contains(m)),
        "{texte}"
    );
    assert!(lien.as_deref().is_some_and(|l| l.starts_with("/famille/")));
    assert_eq!(donnees["invoice_id"], json!(id(&facture)));

    let (statut, refus) = c.relancer(&c.comptable, demande.clone()).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("REMINDER_TOO_SOON"))
    );
    let attendu = c.dans(7).format("%d/%m/%Y").to_string();
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|m| m.contains(&attendu)),
        "{refus}"
    );
    c.vieillir_les_relances(7).await;
    let (statut, _) = c.relancer(&c.comptable, demande).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(c.rappels().await.len(), 2);

    // L'école lit qui a relancé, et quand ; la famille ne lit pas ce suivi.
    let vue = c.relire(&facture).await;
    assert_eq!(taille(&vue["reminders"]), 2, "{vue}");
    assert_eq!(
        (
            &vue["reminders"][0]["recipients"],
            &vue["reminders"][0]["sent_by"]["user_id"]
        ),
        (&json!(1), &json!(c.comptable.user_id))
    );
    let (_, famille) = c
        .lire(&format!("{FACTURES}/{}", id(&facture)), &c.ecole.parent)
        .await;
    assert!(famille["reminders"].is_null(), "{famille}");
    let (_, impayes) = c.lire(crate::SOLDES, &c.comptable).await;
    assert!(impayes["items"][0]["last_reminder_at"].is_string());
    assert_eq!(c.banc.audits("invoice.reminded").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_selection_relance_les_retards_et_dit_ce_qui_n_est_pas_parti() {
    let c = contexte().await;
    let (aline, esther) = (c.ecole.eleves_a[0].id, c.ecole.eleves_b[0].id);
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    c.facture_ancienne(aline).await;
    c.facture_ancienne(esther).await;
    c.frais_simple("CARTE", "CDF", 20_000).await;
    c.facture_ancienne(aline).await;

    // Aline a deux factures en retard : sa famille ne reçoit qu'un message. Aucun
    // parent d'Esther n'a de compte.
    let (statut, bilan) = c
        .relancer(&c.comptable, json!({ "student_ids": [aline, esther] }))
        .await;
    assert_eq!(statut, StatusCode::OK, "{bilan}");
    assert_eq!(
        (&bilan["reminded_invoices"], &bilan["reminded_students"]),
        (&json!(2), &json!(1))
    );
    assert_eq!(taille(&bilan["skipped"]), 1);
    assert_eq!(
        (
            &bilan["skipped"][0]["reason"],
            &bilan["skipped"][0]["student"]["id"]
        ),
        (&json!("no_account"), &json!(esther))
    );
    let recus = c.rappels().await;
    assert_eq!(recus.len(), 1);
    assert!(recus[0].0.contains("2 factures"), "{}", recus[0].0);

    let (statut, bilan) = c
        .relancer(&c.comptable, json!({ "student_ids": [aline] }))
        .await;
    assert_eq!(
        (statut, &bilan["reminded_invoices"]),
        (StatusCode::OK, &json!(0))
    );
    assert_eq!(bilan["skipped"][0]["reason"], "too_soon");

    let (statut, _) = c.relancer(&c.comptable, json!({})).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    // L'écran n'affiche que le message : il dit combien d'élèves choisir.
    let trop: Vec<Uuid> = (0..201).map(|_| Uuid::now_v7()).collect();
    let (statut, refus) = c
        .relancer(&c.comptable, json!({ "student_ids": trop }))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        refus["message"].as_str().is_some_and(|m| m.contains("200")),
        "{refus}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_dont_l_acces_est_suspendu_ne_compte_pas_comme_prevenu() {
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    c.creer_frais(c.saisie_frais("MIN", "USD", &[(5, 6_000), (90, 4_000)]))
        .await;
    let facture = c.facture_ancienne(aline).await;
    sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
        .bind(c.ecole.parent.membership_id)
        .execute(&c.banc.admin)
        .await
        .expect("accès suspendu");
    let (statut, refus) = c
        .relancer(&c.comptable, json!({ "invoice_ids": [id(&facture)] }))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("NO_FAMILY_ACCOUNT")),
        "{refus}"
    );
    let (_, bilan) = c
        .relancer(&c.comptable, json!({ "student_ids": [aline] }))
        .await;
    assert_eq!(
        (&bilan["reminded_invoices"], &bilan["skipped"][0]["reason"]),
        (&json!(0), &json!("no_account")),
        "{bilan}"
    );
    // Aucune trace d'un rappel qui n'est pas parti.
    assert_eq!(taille(&c.relire(&facture).await["reminders"]), 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seule_une_facture_en_retard_de_son_perimetre_se_relance() {
    let c = contexte().await;
    c.frais_simple("MIN", "USD", 10_000).await;
    let a_jour = c.facture_emise(c.ecole.eleves_a[0].id).await;
    let demande = json!({ "invoice_ids": [id(&a_jour)] });
    let (statut, refus) = c.relancer(&c.comptable, demande.clone()).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("INVOICE_NOT_OVERDUE"))
    );
    // Le rôle de cette comptable s'arrête à la classe B.
    let limite = c.comptable_limite().await;
    assert_eq!(
        c.relancer(&limite, demande.clone()).await.0,
        StatusCode::NOT_FOUND
    );
    let (_, etranger) = c.banc.autre_etablissement().await;
    assert_eq!(
        c.relancer(&etranger, demande).await.0,
        StatusCode::NOT_FOUND
    );
}
