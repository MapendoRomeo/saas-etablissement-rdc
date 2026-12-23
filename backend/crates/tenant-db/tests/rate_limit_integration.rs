//! Test d'intégration du limiteur de débit Redis réel (US-04-05,
//! architecture § 9.5).
//!
//! Exécuté par la CI avec le service Redis 7 éphémère ; localement, après
//! `docker compose up -d` :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored`.

use anyhow::Context;
use tenant_db::rate_limit::{DecisionDebit, LimiteurRedis};
use uuid::Uuid;

#[tokio::test]
#[ignore = "requiert Redis (REDIS_URL) — exécuté en CI ou avec --include-ignored"]
async fn le_compteur_redis_est_expirant_et_isole_par_cle() -> anyhow::Result<()> {
    let redis_url =
        std::env::var("REDIS_URL").context("REDIS_URL doit être défini pour le test Redis")?;
    let limiteur = LimiteurRedis::depuis_url(&redis_url).context("limiteur Redis")?;

    let suffixe = Uuid::now_v7().simple().to_string();
    let cle_a = format!("rl:test:{suffixe}:a");
    let cle_b = format!("rl:test:{suffixe}:b");

    assert_eq!(
        limiteur
            .verifier(&cle_a, 2, 60)
            .await
            .context("1re requête")?,
        DecisionDebit::Autorise { restant: 1 }
    );
    assert_eq!(
        limiteur
            .verifier(&cle_a, 2, 60)
            .await
            .context("2e requête")?,
        DecisionDebit::Autorise { restant: 0 }
    );
    match limiteur
        .verifier(&cle_a, 2, 60)
        .await
        .context("3e requête")?
    {
        DecisionDebit::Refuse {
            retry_after_secondes,
        } => {
            assert!(
                (1..=60).contains(&retry_after_secondes),
                "Retry-After hors fenêtre : {retry_after_secondes}"
            );
        }
        autre => panic!("refus attendu, obtenu : {autre:?}"),
    }

    // Une clé distincte n'hérite pas du compteur de la première (isolation par
    // dimension et par classe de route).
    assert_eq!(
        limiteur.verifier(&cle_b, 1, 60).await.context("clé B")?,
        DecisionDebit::Autorise { restant: 0 }
    );

    Ok(())
}
