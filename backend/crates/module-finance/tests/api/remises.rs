//! US-13-06 : la famille lit ce que l'école a décidé sur les remises demandées
//! pour son enfant.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::{Contexte, FACTURES, REMISES, contexte, id, taille};

impl Contexte {
    async fn demander_une_remise(&self, eleve: Uuid, motif: &str) -> Value {
        let (statut, remise) = self
            .poster(
                REMISES,
                &self.comptable,
                json!({
                    "student_id": eleve, "discount_type": "percentage", "percentage": "12.5",
                    "reason": motif,
                }),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{remise}");
        remise
    }

    async fn decider_une_remise(&self, remise: &Value, sens: &str, note: &str) -> Value {
        let (statut, decidee) = self
            .poster(
                &format!("{REMISES}/{}/{sens}", id(remise)),
                &self.banc.directeur,
                json!({ "note": note }),
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{decidee}");
        decidee
    }

    /// Ce que la seule remise de cet élève a déjà déduit et ce qu'il en reste.
    async fn deductions(&self, compte: &Compte, eleve: Uuid) -> (Value, Value) {
        let (statut, liste) = self
            .lire(&format!("{REMISES}?student_id={eleve}"), compte)
            .await;
        assert_eq!((statut, &liste["total"]), (StatusCode::OK, &json!(1)));
        let remise = &liste["items"][0];
        (remise["applied"].clone(), remise["remaining_minor"].clone())
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_famille_lit_les_remises_decidees_avec_leur_date_et_le_mot_de_l_ecole() {
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    let accordee = c
        .demander_une_remise(aline, "Troisième enfant inscrit")
        .await;
    let refusee = c.demander_une_remise(aline, "Bourse communale").await;
    c.demander_une_remise(aline, "Encore à décider").await;
    let camarade = c.demander_une_remise(benoit, "Orphelin de père").await;
    let dossier = format!("{REMISES}?student_id={aline}");
    let (statut, avant) = c.lire(&dossier, &c.ecole.parent).await;
    assert_eq!((statut, &avant["total"]), (StatusCode::OK, &json!(0)));

    c.decider_une_remise(&accordee, "approve", "  ").await;
    let pour_l_ecole = c
        .decider_une_remise(&refusee, "reject", "La bourse couvre déjà ces frais.")
        .await;
    assert_eq!(
        pour_l_ecole["decided_by"]["user_id"],
        json!(c.banc.directeur.user_id)
    );
    c.decider_une_remise(&camarade, "approve", "Bon courage.")
        .await;

    let (_, lues) = c.lire(&dossier, &c.ecole.parent).await;
    assert_eq!(lues["total"], 2, "ni la demande en cours, ni le camarade");
    let trouver = |remise: &Value| {
        lues["items"]
            .as_array()
            .expect("remises")
            .iter()
            .find(|lue| lue["id"] == remise["id"])
            .expect("remise décidée")
    };
    for (remise, statut, note) in [
        (&accordee, "approved", Value::Null),
        (
            &refusee,
            "rejected",
            json!("La bourse couvre déjà ces frais."),
        ),
    ] {
        let lue = trouver(remise);
        assert_eq!(
            (&lue["status"], &lue["decision_note"], &lue["reason"]),
            (&json!(statut), &note, &remise["reason"])
        );
        assert!(lue["decided_at"].is_string(), "{lue}");
        assert_eq!(lue["percentage"], "12.50");
        assert_eq!(lue["year"]["id"], json!(c.ecole.annee));
        assert!(lue["year"]["name"].is_string());
        for auteur in ["requested_by", "decided_by"] {
            assert_eq!(lue[auteur], Value::Null, "{auteur}");
        }
    }

    // Un camarade, ou un parent sans lien avec l'élève : rien.
    let (_, camarade) = c
        .lire(&format!("{REMISES}?student_id={benoit}"), &c.ecole.parent)
        .await;
    assert_eq!(
        (&camarade["total"], taille(&camarade["items"])),
        (&json!(0), 0)
    );
    let autre_parent = c.banc.compte("PARENT").await;
    let (statut, rien) = c.lire(&dossier, &autre_parent).await;
    assert_eq!((statut, &rien["total"]), (StatusCode::OK, &json!(0)));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_famille_ne_lit_une_deduction_qu_une_fois_la_facture_emise() {
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    c.frais_simple("MIN", "USD", 10_001).await;
    c.remise_approuvee(json!({
        "student_id": aline, "discount_type": "fixed", "amount_minor": 3_334, "currency": "USD",
    }))
    .await;
    let (statut, brouillon) = c.facturer(FACTURES, json!({ "student_id": aline })).await;
    assert_eq!(statut, StatusCode::CREATED, "{brouillon}");
    let deduite = json!([{ "currency": "USD", "amount_minor": 3_334, "invoice_count": 1 }]);
    // L'école sait la remise prise ; la famille ne voit pas encore de facture.
    assert_eq!(
        c.deductions(&c.comptable, aline).await,
        (deduite.clone(), json!(0))
    );
    assert_eq!(
        c.deductions(&c.ecole.parent, aline).await,
        (json!([]), json!(3_334))
    );
    let (statut, emise) = c
        .poster(
            &format!("{FACTURES}/{}/issue", id(&brouillon)),
            &c.comptable,
            json!({}),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{emise}");
    assert_eq!(
        c.deductions(&c.ecole.parent, aline).await,
        (deduite, json!(0))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_dossier_d_un_eleve_garde_les_remises_des_annees_passees() {
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    let ancienne = c
        .demander_une_remise(aline, "Troisième enfant inscrit")
        .await;
    c.decider_une_remise(&ancienne, "approve", "").await;
    sqlx::query(
        "WITH passee AS (
             INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
             VALUES (gen_random_uuid(), $1, '2001-2002', '2001-09-03', '2002-07-02', 'closed')
             RETURNING id)
         UPDATE discounts SET academic_year_id = passee.id FROM passee
          WHERE tenant_id = $1 AND discounts.id = $2",
    )
    .bind(c.banc.tenant)
    .bind(id(&ancienne))
    .execute(&c.banc.admin)
    .await
    .expect("année passée");
    let (_, dossier) = c
        .lire(&format!("{REMISES}?student_id={aline}"), &c.ecole.parent)
        .await;
    assert_eq!(dossier["items"][0]["year"]["name"], "2001-2002");
    let (_, annee) = c.lire(REMISES, &c.ecole.parent).await;
    assert_eq!(
        annee["total"], 0,
        "sans élève, la liste suit l'année active"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_mot_d_une_decision_reste_court_et_ne_change_plus() {
    let c = contexte().await;
    let remise = c
        .demander_une_remise(c.ecole.eleves_a[0].id, "Troisième enfant inscrit")
        .await;
    let chemin = format!("{REMISES}/{}/reject", id(&remise));
    let (statut, refus) = c
        .poster(
            &chemin,
            &c.banc.directeur,
            json!({ "note": "x".repeat(501) }),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
    assert_eq!(refus["details"], json!(["note : 500 caractères au plus."]));
    c.decider_une_remise(&remise, "reject", "Déposez une attestation en janvier.")
        .await;
    let (statut, _) = c
        .poster(&chemin, &c.banc.directeur, json!({ "note": "Autre mot" }))
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    let apres: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'discount.rejected'",
    )
    .bind(c.banc.tenant)
    .fetch_one(&c.banc.admin)
    .await
    .expect("audit");
    assert_eq!(
        apres["decision_note"],
        "Déposez une attestation en janvier."
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_famille_est_prevenue_d_une_decision_sans_montant_ni_mot_de_l_ecole() {
    let c = contexte().await;
    let (aline, benoit) = (c.ecole.eleves_a[0].id, c.ecole.eleves_a[1].id);
    let avis = async || {
        c.banc
            .notifications(&c.ecole.parent, "invoice.discount")
            .await
    };
    let accordee = c
        .demander_une_remise(aline, "Troisième enfant inscrit")
        .await;
    let refusee = c.demander_une_remise(aline, "Bourse communale").await;
    let camarade = c.demander_une_remise(benoit, "Orphelin de père").await;
    assert!(avis().await.is_empty(), "rien avant la décision");

    c.decider_une_remise(&accordee, "approve", "Bon courage à toute la famille.")
        .await;
    c.decider_une_remise(&refusee, "reject", "La bourse couvre déjà ces frais.")
        .await;
    // Le lien de ce parent avec le camarade n'est pas vérifié.
    c.decider_une_remise(&camarade, "approve", "").await;
    let recus = avis().await;
    assert_eq!(recus.len(), 2, "{recus:?}");
    for ((texte, lien, donnees), (titre, remise)) in recus
        .iter()
        .zip([("Remise accordée", &accordee), ("Remise refusée", &refusee)])
    {
        assert!(texte.starts_with(titre), "{texte}");
        for indiscret in ["12", "%", "enfant inscrit", "ourse", "courage", "Kabila"] {
            assert!(!texte.contains(indiscret), "{indiscret} : {texte}");
        }
        assert_eq!(
            lien.as_deref(),
            Some(&*format!("/famille/{aline}?onglet=paiements"))
        );
        assert_eq!(
            donnees,
            &json!({ "discount_id": remise["id"], "student_id": aline })
        );
    }
    // Celle qui l'avait demandée garde son propre avis.
    let demandeuse = c.banc.notifications(&c.comptable, "discount.decided").await;
    assert_eq!(demandeuse.len(), 3);
    let elle = c.banc.notifications(&c.comptable, "invoice.discount").await;
    assert!(elle.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_remise_dit_si_c_est_une_reduction_une_exoneration_ou_une_bourse() {
    let c = contexte().await;
    let aline = c.ecole.eleves_a[0].id;
    let demande = |nature: Option<&str>, taux: &str| {
        let mut corps = json!({
            "student_id": aline, "discount_type": "percentage", "percentage": taux,
        });
        if let Some(nature) = nature {
            corps["nature"] = json!(nature);
        }
        corps
    };
    assert_eq!(
        c.remise_approuvee(demande(None, "10")).await["nature"],
        "reduction"
    );
    let bourse = c.remise_approuvee(demande(Some("scholarship"), "50")).await;
    assert_eq!(bourse["nature"], "scholarship");
    let mut inconnue = demande(Some("cadeau"), "5");
    inconnue["reason"] = json!("Fratrie de trois enfants");
    let (statut, _) = c.poster(REMISES, &c.comptable, inconnue).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, bourses) = c
        .lire(&format!("{REMISES}?nature=scholarship"), &c.comptable)
        .await;
    assert_eq!(
        (&bourses["total"], &bourses["items"][0]["id"]),
        (&json!(1), &bourse["id"])
    );
    // La famille lit la nature de ce que l'école lui accorde, et sa facture aussi.
    let (_, famille) = c
        .lire(&format!("{REMISES}?student_id={aline}"), &c.ecole.parent)
        .await;
    assert_eq!(famille["total"], 2, "{famille}");
    c.frais_simple("MIN", "USD", 10_000).await;
    let facture = c.facture_emise(aline).await;
    let natures: Vec<&Value> = facture["lines"][0]["discounts"]
        .as_array()
        .expect("remises")
        .iter()
        .map(|remise| &remise["nature"])
        .collect();
    assert_eq!(natures, ["reduction", "scholarship"]);
}
