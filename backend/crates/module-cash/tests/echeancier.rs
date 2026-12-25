//! US-13-06 : au guichet, une facture échelonnée suit les dates accordées à la
//! famille, du paiement à son annulation. Exige PostgreSQL (`DATABASE_URL`).

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use commun::{GUICHET, PAIEMENTS, Scene, id};

#[path = "api/commun.rs"]
#[allow(dead_code)]
mod commun;

/// Échéancier du solde actuel, écrit comme le fait le module Factures.
async fn echelonner(scene: &Scene, facture: Uuid, echeances: &[(i32, i64)]) {
    let (jours, montants): (Vec<i32>, Vec<i64>) = echeances.iter().copied().unzip();
    sqlx::query(
        "WITH accorde AS (
             INSERT INTO payment_plans
                 (id, tenant_id, invoice_id, amount_minor, credited_minor, reason, granted_by)
             SELECT gen_random_uuid(), tenant_id, id, balance_minor, credited_minor,
                    'Perte d''emploi du père', $3
               FROM invoices WHERE tenant_id = $1 AND id = $2 RETURNING id)
         INSERT INTO payment_plan_installments
             (id, tenant_id, plan_id, sequence, due_date, amount_minor, before_minor)
         SELECT gen_random_uuid(), $1, accorde.id, v.rang::int, current_date + v.jours, v.montant,
                (sum(v.montant) OVER (ORDER BY v.rang) - v.montant)::bigint
         FROM accorde, unnest($4::int[], $5::bigint[]) WITH ORDINALITY AS v(jours, montant, rang)",
    )
    .bind(scene.banc.tenant)
    .bind(facture)
    .bind(scene.comptable.user_id)
    .bind(jours)
    .bind(montants)
    .execute(&scene.banc.admin)
    .await
    .expect("échéancier");
}

/// Factures dues que le guichet propose, dans son ordre d'affectation.
async fn factures_dues(scene: &Scene) -> Vec<Value> {
    let chemin = format!("{GUICHET}?student_id={}", scene.ecole.eleves_a[0].id);
    let (statut, guichet) = scene.lire(&chemin, &scene.comptable).await;
    assert_eq!(statut, StatusCode::OK, "{guichet}");
    guichet["situation"]["invoices"]
        .as_array()
        .expect("factures")
        .clone()
}

async fn jour(scene: &Scene, ecart: i32) -> Value {
    json!(
        sqlx::query_scalar::<_, chrono::NaiveDate>("SELECT current_date + $1")
            .bind(ecart)
            .fetch_one(&scene.banc.admin)
            .await
            .expect("date")
    )
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn au_guichet_une_facture_echelonnee_suit_les_dates_accordees() {
    let scene = Scene::ouverte().await;
    let facture = scene.facture(0, "USD", 10_001).await;
    let autre = scene.facture(0, "USD", 6_000).await;
    let avant = factures_dues(&scene).await;
    assert_eq!(id(&avant[0]), facture, "{avant:?}");
    assert_eq!(avant[0]["overdue_minor"], 5_000);

    echelonner(&scene, facture, &[(20, 3_335), (50, 3_333), (81, 3_333)]).await;
    let dues = factures_dues(&scene).await;
    // Seule l'autre facture reste en retard : le guichet la propose d'abord.
    assert_eq!((id(&dues[0]), id(&dues[1])), (autre, facture));
    assert_eq!(dues[0]["overdue_minor"], 3_000);
    let etat = |dues: &[Value]| {
        let vue = dues
            .iter()
            .find(|due| id(due) == facture)
            .expect("facture due");
        (
            vue["overdue_minor"].clone(),
            vue["next_due_date"].clone(),
            vue["due_date"].clone(),
        )
    };
    let (premiere, deuxieme, derniere) = (
        jour(&scene, 20).await,
        jour(&scene, 50).await,
        jour(&scene, 81).await,
    );
    assert_eq!(etat(&dues), (json!(0), premiere.clone(), derniere.clone()));

    // Un vrai encaissement règle la première échéance et entame la deuxième.
    let paiement = scene
        .encaisser(scene.especes(4_000, "USD", &[(facture, 4_000)]))
        .await;
    assert_eq!(
        etat(&factures_dues(&scene).await),
        (json!(0), deuxieme, derniere.clone())
    );
    let (statut, corps) = scene
        .poster(
            &format!("{PAIEMENTS}/{}/reverse", id(&paiement)),
            &scene.comptable,
            json!({ "reason": "Billets refusés par la banque" }),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        etat(&factures_dues(&scene).await),
        (json!(0), premiere, derniere)
    );
    scene.verifier_equilibre().await;
}
