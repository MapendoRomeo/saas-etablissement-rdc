//! US-25-01 : les crédits disponibles se lisent page par page, jusqu'au plus
//! récent.

use axum::http::StatusCode;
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

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_avances_des_familles_se_totalisent_par_devise_et_se_cherchent() {
    let scene = Scene::ouverte().await;
    scene.taux("2800").await;
    scene.encaisser(scene.especes(3_000, "USD", &[])).await;
    scene.encaisser(scene.especes(2_000, "USD", &[])).await;
    let mut autre = scene.especes(1_500, "USD", &[]);
    autre["student_id"] = json!(scene.ecole.eleves_b[0].id);
    scene.encaisser(autre).await;
    let lire = async |filtres: &str| {
        let (statut, page) = scene
            .lire(&format!("{PAIEMENTS}/credits?{filtres}"), &scene.comptable)
            .await;
        assert_eq!(statut, StatusCode::OK, "{page}");
        page
    };
    let toutes = lire("sort=-remaining").await;
    assert_eq!(
        toutes["totals"],
        json!([{ "currency": "USD", "count": 3, "student_count": 2, "remaining_minor": 6_500 }])
    );
    assert_eq!(
        (
            &toutes["items"][0]["remaining_minor"],
            &toutes["items"][0]["class"]["display_name"]
        ),
        (&json!(3_000), &json!("1re Électronique A"))
    );
    assert_eq!(lire("q=kabila").await["total"], 2);
    assert_eq!(lire("currency=CDF").await["total"], 0);
}
