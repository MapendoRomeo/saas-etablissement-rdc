//! US-13-06 : la famille lit ce que l'école a décidé sur les remises demandées
//! pour son enfant.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{Contexte, REMISES, contexte, id, taille};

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
