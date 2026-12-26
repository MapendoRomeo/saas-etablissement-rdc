//! Processus worker : racine de composition des traitements asynchrones.
//!
//! Il traite la file `outbox_events` (e-mails et téléphones des notifications,
//! contrôle et analyse des documents, gros exports, copie d'une école) et les tâches
//! horaires, avec le
//! rôle applicatif `app_rw` uniquement. Chaque service externe est facultatif ; une
//! configuration présente mais invalide empêche le démarrage.
//!
//! | Variable | Effet |
//! |---|---|
//! | `SMTP_*` ou `MAIL_OUTBOX_DIR` | envoi des e-mails, sinon écartés |
//! | `WEB_PUBLIC_URL` | liens des e-mails |
//! | `FCM_*`, `APNS_*` | messages aux téléphones Android et iPhone, sinon aucun |
//! | `S3_*` et `CLAMAV_ADDR` | analyse des documents, sinon reportée |
//! | `S3_*` | préparation et effacement des gros exports et des copies d'école, sinon reportés |
//! | `DOCUMENTS_CONSERVATION_JOURS` | attente avant d'effacer le fichier d'un document supprimé (30 par défaut, jamais moins) |
//! | `WORKER_POLL_SECONDS` | attente quand la file est vide (2 par défaut) |

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use module_document::Services;
use module_document::antivirus::Analyseur;
use module_document::conservation;
use module_notification::envoi::Envois;
use tenant_db::TenantDb;
use tokio::task::JoinHandle;
use tracing_subscriber::EnvFilter;
use worker::boucle::{Taches, entretenir, traiter_evenements};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    worker::load_env();

    tracing_subscriber::fmt()
        .json()
        .flatten_event(true)
        .with_current_span(false)
        .with_span_list(false)
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Connexion avec le rôle applicatif `app_rw` uniquement : le worker ne
    // reçoit jamais le rôle propriétaire (US-04-01).
    let db = TenantDb::new(worker::connect_app().await?);

    // File de jobs Redis cloisonnée par tenant (US-04-04), vérifiée au
    // démarrage ; les événements métier passent par `outbox_events`.
    if let Some(url) = variable("REDIS_URL") {
        tenant_db::jobs::TenantQueue::depuis_url(&url)
            .context("configuration Redis invalide (REDIS_URL)")?;
    }
    if variable("S3_ENDPOINT").is_some() {
        tenant_db::storage::StorageConfig::depuis_env()
            .context("configuration du stockage objet S3 incomplète ou invalide (S3_*)")?;
    }
    if let Some(adresse) = variable("CLAMAV_ADDR") {
        Analyseur::nouveau(&adresse).context("configuration de l'antivirus invalide")?;
    }
    conservation::delai_depuis_env().map_err(anyhow::Error::msg)?;
    let documents = Services::depuis_env();
    let envois = Envois::depuis_env(db.clone()).map_err(anyhow::Error::msg)?;
    if envois.courrier.is_none() {
        tracing::warn!("SMTP_HOST absent : aucun e-mail ne sera envoyé");
    }

    let (arreter, arret) = tokio::sync::watch::channel(false);
    let fichiers = documents.stockage.clone();
    let taches = Arc::new(Taches {
        db: db.clone(),
        envois,
        documents,
        etat: worker::etat_applicatif(db.clone())?,
    });
    let mut evenements = tokio::spawn(traiter_evenements(taches, attente()?, arret.clone()));
    let mut entretien = tokio::spawn(entretenir(db, fichiers, arret));
    tracing::info!("worker démarré");

    surveiller(&mut evenements, &mut entretien, signal_d_arret()).await?;
    tracing::info!("arrêt du worker demandé");
    arreter.send_replace(true);
    evenements
        .await
        .context("boucle des événements interrompue")?;
    entretien.await.context("tâches périodiques interrompues")?;
    tracing::info!("worker arrêté");
    Ok(())
}

/// Rend la main quand l'arrêt est demandé. Une boucle ne finit jamais d'elle-même :
/// si l'une tombe, c'est une erreur. Le processus s'arrête et l'orchestrateur le
/// relance, plutôt que de rester debout avec la moitié de son travail.
async fn surveiller(
    evenements: &mut JoinHandle<()>,
    entretien: &mut JoinHandle<()>,
    arret: impl Future<Output = ()>,
) -> anyhow::Result<()> {
    let (boucle, fin) = tokio::select! {
        () = arret => return Ok(()),
        fin = evenements => ("la boucle des événements", fin),
        fin = entretien => ("la boucle des tâches horaires", fin),
    };
    fin.with_context(|| format!("{boucle} est tombée"))?;
    anyhow::bail!("{boucle} s'est terminée sans que l'arrêt soit demandé")
}

fn variable(nom: &str) -> Option<String> {
    std::env::var(nom)
        .ok()
        .map(|valeur| valeur.trim().to_string())
        .filter(|valeur| !valeur.is_empty())
}

fn attente() -> anyhow::Result<Duration> {
    let secondes = match variable("WORKER_POLL_SECONDS") {
        None => 2,
        Some(valeur) => valeur
            .parse::<u64>()
            .ok()
            .filter(|secondes| (1..=60).contains(secondes))
            .context("WORKER_POLL_SECONDS doit être un entier entre 1 et 60")?,
    };
    Ok(Duration::from_secs(secondes))
}

/// Interruption au clavier, ou `SIGTERM` d'un orchestrateur.
async fn signal_d_arret() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminaison) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminaison.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn une_boucle_qui_tombe_arrete_le_processus() {
        let mut vivante = tokio::spawn(std::future::pending::<()>());
        let mut tombee = tokio::spawn(async { panic!("panne simulée") });
        let erreur = surveiller(&mut vivante, &mut tombee, std::future::pending())
            .await
            .expect_err("une boucle tombée est une erreur");
        assert!(erreur.to_string().contains("tâches horaires"), "{erreur:#}");

        let mut finie = tokio::spawn(async {});
        let erreur = surveiller(&mut finie, &mut vivante, std::future::pending())
            .await
            .expect_err("une boucle finie aussi");
        assert!(erreur.to_string().contains("événements"), "{erreur:#}");

        let mut autre = tokio::spawn(std::future::pending::<()>());
        surveiller(&mut vivante, &mut autre, async {})
            .await
            .expect("un arrêt demandé n'est pas une erreur");
    }
}
