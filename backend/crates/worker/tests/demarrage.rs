//! Le vrai exécutable du worker refuse de démarrer avec un réglage incomplet, plutôt
//! que de perdre des messages en silence (US-16-03).

use std::process::Command;
use std::str::FromStr;

use axum::Router;
use socle::banc::Banc;
use sqlx::ConnectOptions;
use sqlx::postgres::PgConnectOptions;

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_reglage_de_telephone_incomplet_arrete_le_worker_avec_une_phrase_claire() {
    // Applique les migrations et donne à `app_rw` son mot de passe de test.
    let _banc = Banc::nouveau(Router::new()).await;
    let base = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let base = PgConnectOptions::from_str(&base)
        .expect("DATABASE_URL valide")
        .username("app_rw")
        .password("app_rw_test_password")
        .to_url_lossy();
    let sortie = Command::new(env!("CARGO_BIN_EXE_worker"))
        // Hors du dépôt : le `.env` du poste ne doit rien compléter.
        .current_dir(std::env::temp_dir())
        .env("APP_DATABASE_URL", base.as_str())
        .env("APNS_TOPIC", "rdc.ecole.essai")
        .env("APNS_TEAM_ID", "EQUIPE1234")
        .env("APNS_PRIVATE_KEY", "contenu-secret-du-test")
        .env_remove("APNS_KEY_ID")
        .env_remove("REDIS_URL")
        .env_remove("S3_ENDPOINT")
        .env_remove("CLAMAV_ADDR")
        .env_remove("SMTP_HOST")
        .output()
        .expect("worker lancé");
    let texte = format!(
        "{}{}",
        String::from_utf8_lossy(&sortie.stdout),
        String::from_utf8_lossy(&sortie.stderr)
    );
    assert!(!sortie.status.success(), "{texte}");
    assert!(texte.contains("il manque APNS_KEY_ID"), "{texte}");
    assert!(!texte.contains("contenu-secret-du-test"), "{texte}");
    assert!(!texte.contains("worker démarré"), "{texte}");
}
