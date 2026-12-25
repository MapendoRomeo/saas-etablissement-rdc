//! US-25-01 : les crédits disponibles se lisent page par page, jusqu'au plus
//! récent.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::commun::{PAIEMENTS, Scene};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_credits_se_lisent_page_par_page_jusqu_au_plus_recent() {
    let scene = Scene::ouverte().await;
    let banc = &scene.banc;
    let (kabila, autre) = (scene.ecole.eleves_a[0].id, scene.ecole.eleves_b[0].id);
    let facture = scene.facture(0, "USD", 4_000).await;
    let premier = scene
        .encaisser(scene.especes(10_000, "USD", &[(facture, 4_000)]))
        .await;
    // Cent paiements du même genre, arrivés ensemble une minute plus tard ; le
    // dernier est celui d'un élève de l'autre classe.
    sqlx::query(
        "WITH doubles AS (
             INSERT INTO payments
             SELECT (jsonb_populate_record(p, jsonb_build_object(
                        'id', gen_random_uuid(), 'number', 'DOUBLE-' || n,
                        'student_id', CASE WHEN n = 100 THEN $2 ELSE p.student_id END))).*
               FROM payments p, generate_series(1, 100) n WHERE p.tenant_id = $1
             RETURNING id, tenant_id, student_id, currency)
         INSERT INTO student_credits (id, tenant_id, student_id, source_payment_id, currency,
                                      amount_minor, remaining_minor, created_at)
         SELECT gen_random_uuid(), tenant_id, student_id, id, currency, 500, 500,
                now() + interval '1 minute'
           FROM doubles",
    )
    .bind(banc.tenant)
    .bind(autre)
    .execute(&banc.admin)
    .await
    .expect("paiements");

    let chemin = format!("{PAIEMENTS}/credits");
    let credits = banc.parcourir(&chemin, &scene.comptable, 101).await;
    assert_eq!(credits[0]["payment"]["id"], premier["id"], "le plus ancien");
    let numeros: Vec<&str> = credits[1..]
        .iter()
        .filter_map(|credit| credit["payment"]["number"].as_str())
        .collect();
    assert!(numeros.iter().all(|numero| numero.starts_with("DOUBLE-")));

    let eleve = |credit: &Value| credit["student"]["id"].clone();
    for (id, attendus) in [(kabila, 100), (autre, 1), (Uuid::nil(), 0)] {
        let siens = banc
            .parcourir(
                &format!("{chemin}?student_id={id}"),
                &scene.comptable,
                attendus,
            )
            .await;
        assert!(siens.iter().all(|credit| eleve(credit) == json!(id)));
    }
    // Un comptable limité à la classe A ne compte pas l'élève de l'autre classe.
    let limite = scene.comptable_limite().await;
    let visibles = banc.parcourir(&chemin, &limite, 100).await;
    assert!(visibles.iter().all(|credit| eleve(credit) == json!(kabila)));
}
