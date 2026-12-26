//! FR-FIN-021 et FR-FIN-015 : mentions imprimées et seuil des deux accords.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Compte, textes_du_pdf};

use crate::{Contexte, FACTURES, contexte, id};

const REGLAGES: &str = "/api/v1/finance/settings";

impl Contexte {
    async fn regler(&self, partie: &str, compte: &Compte, corps: Value) -> (StatusCode, Value) {
        self.banc
            .appeler("PUT", &format!("{REGLAGES}/{partie}"), compte, Some(corps))
            .await
    }

    async fn texte_de_la_facture(&self, facture: &Value) -> String {
        let (statut, _, pdf) = self
            .banc
            .appeler_brut(
                "GET",
                &format!("{FACTURES}/{}/pdf", id(facture)),
                Some(&self.comptable),
                None,
                &[],
            )
            .await;
        assert_eq!(statut, StatusCode::OK);
        if let Ok(dossier) = std::env::var("DOSSIER_RECUS") {
            std::fs::write(format!("{dossier}/facture-{}.pdf", id(facture)), &pdf)
                .expect("écriture");
        }
        textes_du_pdf(&pdf).join(" ")
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_mentions_se_figent_dans_les_factures_emises_ensuite() {
    let c = contexte().await;
    sqlx::query(
        "INSERT INTO schools (id, tenant_id, name, motto)
         VALUES (gen_random_uuid(), $1, 'Complexe Lumière', 'Savoir et servir')
         ON CONFLICT (tenant_id) DO UPDATE SET motto = excluded.motto",
    )
    .bind(c.banc.tenant)
    .execute(&c.banc.admin)
    .await
    .expect("école");
    c.frais_simple("MIN", "USD", 10_000).await;
    // Émise avant que les factures portent leurs mentions : rien ne s'y ajoute.
    let ancienne = c.facture_ancienne(c.ecole.eleves_a[0].id).await;

    let (statut, vides) = c.lire(REGLAGES, &c.comptable).await;
    assert_eq!(
        (statut, &vides["version"]),
        (StatusCode::OK, &json!(0)),
        "{vides}"
    );
    let saisie = |texte: &str, version: i64| {
        json!({
            "payment_terms": texte, "bank_details": "Banque du Lac 00123\nau nom de l'école",
            "footer": "Merci de votre confiance", "version": version,
        })
    };
    for interdit in [&c.ecole.parent, &c.ecole.enseignant] {
        assert_eq!(
            c.regler("mentions", interdit, saisie("x", 0)).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(c.lire(REGLAGES, interdit).await.0, StatusCode::FORBIDDEN);
    }
    let (statut, regles) = c
        .regler("mentions", &c.comptable, saisie("Payable à la caisse", 0))
        .await;
    assert_eq!(
        (statut, &regles["version"]),
        (StatusCode::OK, &json!(1)),
        "{regles}"
    );

    let emise = c.facture_emise(c.ecole.eleves_a[1].id).await;
    let texte = c.texte_de_la_facture(&emise).await;
    for attendu in [
        "Savoir et servir",
        "Conditions de paiement",
        "Payable à la caisse",
        "Banque du Lac 00123",
        "Merci de votre confiance",
    ] {
        assert!(texte.contains(attendu), "« {attendu} » absent : {texte}");
    }
    let avant = c.texte_de_la_facture(&ancienne).await;
    assert!(
        !avant.contains("Payable à la caisse") && !avant.contains("Savoir et servir"),
        "{avant}"
    );

    // Un collègue a changé les textes entre-temps : rien ne s'écrase en silence.
    let (statut, refus) = c
        .regler("mentions", &c.comptable, saisie("Autre texte", 0))
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("VERSION_CONFLICT"))
    );
    let (statut, _) = c
        .regler("mentions", &c.comptable, saisie("Autre texte", 1))
        .await;
    assert_eq!(statut, StatusCode::OK);
    let texte = c.texte_de_la_facture(&emise).await;
    assert!(
        texte.contains("Payable à la caisse") && !texte.contains("Autre texte"),
        "une facture remise ne change plus : {texte}"
    );
    let (statut, _) = c
        .regler("mentions", &c.comptable, saisie(&"a".repeat(501), 2))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(c.banc.audits("finance_settings.saved").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_seuil_des_deux_accords_se_regle_par_la_direction_avec_trois_personnes() {
    let c = contexte().await;
    let direction = &c.banc.directeur;
    let seuil = |version: i64| json!({ "threshold_minor": 50_000, "version": version });
    // La comptable saisit les dépenses : elle ne se dispense pas du second accord.
    assert_eq!(
        c.regler("expense-approval", &c.comptable, seuil(0)).await.0,
        StatusCode::FORBIDDEN
    );
    let (statut, refus) = c.regler("expense-approval", direction, seuil(0)).await;
    assert_eq!(
        (statut, &refus["code"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!("EXPENSE_APPROVERS_MISSING")
        ),
        "{refus}"
    );
    c.banc.compte("COMPTABLE").await;
    let (statut, regles) = c.regler("expense-approval", direction, seuil(0)).await;
    assert_eq!(statut, StatusCode::OK, "{regles}");
    assert_eq!(
        (&regles["expense_threshold_minor"], &regles["base_currency"]),
        (&json!(50_000), &json!("USD"))
    );
    let (statut, _) = c
        .regler(
            "expense-approval",
            direction,
            json!({ "threshold_minor": 0, "version": 1 }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    let (statut, regles) = c
        .regler(
            "expense-approval",
            direction,
            json!({ "threshold_minor": null, "version": 1 }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{regles}");
    assert!(regles["expense_threshold_minor"].is_null());
}
