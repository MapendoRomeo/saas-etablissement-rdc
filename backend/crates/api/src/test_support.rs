//! Aides partagées aux tests d'intégration PostgreSQL du binaire `api`.
//!
//! `iam_tests` et `isolation_tests` s'exécutent en parallèle dans le même
//! processus et ciblent la même base éphémère de CI : lancer les migrations et
//! `ALTER ROLE app_rw` simultanément sur deux connexions provoque
//! `XX000 "tuple concurrently updated"` dans le catalogue PostgreSQL. Ce verrou
//! sérialise le provisionnement avant que chaque test ne crée ses données.

use tokio::sync::Mutex;

static VERROU_PROVISIONNEMENT: Mutex<()> = Mutex::const_new(());

/// Acquiert le verrou de provisionnement (migrations + mot de passe de test
/// du rôle applicatif `app_rw`). Le verrou est libéré au `drop` du garde.
pub async fn verrouiller_provisionnement() -> tokio::sync::MutexGuard<'static, ()> {
    VERROU_PROVISIONNEMENT.lock().await
}
