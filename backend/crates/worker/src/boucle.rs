//! Traitement des événements de `outbox_events` et tâches périodiques
//! (architecture § 5.5).
//!
//! Un événement réclamé est réservé cinq minutes ; son traitement est borné à
//! quatre pour qu'aucun autre worker ne le reprenne en même temps. Chaque
//! gestionnaire est idempotent : une reprise ne répète pas un effet abouti.

use std::sync::Arc;
use std::time::{Duration, Instant};

use module_document::Services;
use module_document::analyse::{self, Demande, EVENEMENT_DEMANDE, EVENEMENT_RECU};
use module_document::conservation::{self, Bilan};
use module_notification::envoi::{self, EVENEMENT_NOTIFICATION, Envois};
use module_notification::evenements::{self, Evenement, Issue, TENTATIVES_MAX};
use module_notification::push::{self, Mesure};
use module_reporting::arriere_plan::{self, EVENEMENT_EXPORT, Fichiers};
use module_reporting::ecole::{self, EVENEMENT_COPIE};
use socle::AppState;
use tenant_db::TenantDb;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, sleep, timeout};

/// Événements traités en même temps. Un document occupe jusqu'à 40 Mo.
const SIMULTANES: usize = 8;
/// Un gros export, ou une archive de la copie d'une école, occupe plus de cent
/// mégaoctets : jamais deux à la fois.
static UN_EXPORT: Semaphore = Semaphore::const_new(1);
const DELAI_TRAITEMENT: Duration = Duration::from_secs(240);
/// La copie d'une école lit tous ses tableaux d'un seul instant : elle ne se coupe pas. Son
/// événement redevient libre après cinq minutes, mais la copie donne signe de vie : qui le
/// reprend alors attend.
const DELAI_COPIE: Duration = Duration::from_secs(30 * 60);
const DELAI_ARRET: Duration = Duration::from_secs(30);
const PERIODE_ENTRETIEN: Duration = Duration::from_secs(3600);
/// L'alerte `WorkerArrete` part après trois minutes sans battement.
const PERIODE_BATTEMENT: Duration = Duration::from_secs(15);
const CONSERVATION_JOURS: i32 = 30;

/// Dépendances partagées par les gestionnaires.
pub struct Taches {
    pub db: TenantDb,
    pub envois: Envois,
    pub documents: Services,
    /// Rejoue un rapport avec les droits de la personne qui l'a demandé.
    pub etat: AppState,
}

/// Traite les événements jusqu'à la demande d'arrêt, puis laisse finir ceux qui
/// sont en cours. `attente` sépare deux lectures d'une file vide.
pub async fn traiter_evenements(
    taches: Arc<Taches>,
    attente: Duration,
    mut arret: watch::Receiver<bool>,
) {
    let mut en_cours = JoinSet::new();
    let mut battu: Option<Instant> = None;
    while !*arret.borrow() {
        while en_cours.try_join_next().is_some() {}
        let libres = SIMULTANES - en_cours.len().min(SIMULTANES);
        let mut reclames = Vec::new();
        let mut file_lue = true;
        if libres > 0 {
            // Au plus huit : la conversion ne peut pas déborder.
            match evenements::reclamer(taches.db.pool(), libres as i32).await {
                Ok(lot) => reclames = lot,
                Err(erreur) => {
                    file_lue = false;
                    tracing::error!(%erreur, "outbox_reclamation_impossible");
                }
            }
        }
        let lot_plein = libres > 0 && reclames.len() == libres;
        for evenement in reclames {
            en_cours.spawn(traiter_un(taches.clone(), evenement));
        }
        // Un processus vivant qui ne lit plus la file ne bat pas.
        if file_lue && battu.is_none_or(|instant| instant.elapsed() >= PERIODE_BATTEMENT) {
            if let Err(erreur) = battre(&taches.db).await {
                tracing::error!(%erreur, "battement_impossible");
            }
            battu = Some(Instant::now());
        }
        // File vide : on patiente. Lot plein : une place va se libérer, mais pas
        // forcément avant le prochain battement.
        let pause = if lot_plein {
            PERIODE_BATTEMENT
        } else {
            attente
        };
        tokio::select! {
            _ = arret.changed() => {}
            Some(_) = en_cours.join_next() => {}
            () = sleep(pause) => {}
        }
    }
    if timeout(DELAI_ARRET, async {
        while en_cours.join_next().await.is_some() {}
    })
    .await
    .is_err()
    {
        tracing::warn!(
            interrompus = en_cours.len(),
            "arrêt : les événements interrompus seront repris dans cinq minutes"
        );
    }
}

/// Le worker n'a pas de port : c'est l'API qui expose son dernier passage.
async fn battre(db: &TenantDb) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT worker_battre()")
        .execute(db.pool())
        .await
        .map(|_| ())
}

async fn traiter_un(taches: Arc<Taches>, evenement: Evenement) {
    let debut = Instant::now();
    let issue = if evenement.attempts > TENTATIVES_MAX {
        // Réclamé une fois de trop sans jamais être clos : le worker s'arrête
        // en le traitant.
        Err("traitement interrompu à chaque tentative".to_string())
    } else {
        let (contexte, copie) = (taches.clone(), evenement.clone());
        let mut tache = tokio::spawn(async move { aiguiller(&contexte, &copie).await });
        let delai = if evenement.event_type == EVENEMENT_COPIE {
            DELAI_COPIE
        } else {
            DELAI_TRAITEMENT
        };
        match timeout(delai, &mut tache).await {
            Ok(Ok(issue)) => issue,
            Ok(Err(_)) => Err("arrêt inattendu du traitement".to_string()),
            Err(_) => {
                tache.abort();
                Err("délai de traitement dépassé".to_string())
            }
        }
    };
    let abandon = issue.is_err() && evenement.derniere_tentative();
    if let Err(motif) = &issue
        && abandon
        && let Err(erreur) = abandonner(&taches, &evenement, motif).await
    {
        tracing::error!(event_id = %evenement.id, %erreur, "evenement_abandon_non_signale");
    }
    journaliser(&evenement, &issue, abandon, debut.elapsed());

    let pool = taches.db.pool();
    let cloture = match &issue {
        Ok(Issue::Termine) => evenements::terminer(pool, evenement.id, None).await,
        Ok(Issue::Reporte {
            delai_secondes,
            motif,
        }) => evenements::reporter(pool, evenement.id, *delai_secondes, motif).await,
        Err(motif) => evenements::terminer(pool, evenement.id, Some(motif)).await,
    };
    if let Err(erreur) = cloture {
        tracing::error!(event_id = %evenement.id, %erreur, "evenement_non_clos");
    }
}

/// Un type inconnu échoue : il est repris, le temps qu'un worker plus récent
/// soit déployé, puis abandonné de façon visible.
async fn aiguiller(taches: &Taches, evenement: &Evenement) -> Result<Issue, String> {
    match evenement.event_type.as_str() {
        EVENEMENT_NOTIFICATION => envoi::traiter(&taches.envois, evenement).await,
        EVENEMENT_DEMANDE | EVENEMENT_RECU => {
            analyse::traiter(&taches.db, &taches.documents, &demande(evenement))
                .await
                .map(issue)
        }
        EVENEMENT_EXPORT | EVENEMENT_COPIE => {
            let Ok(_place) = UN_EXPORT.try_acquire() else {
                return Ok(Issue::Reporte {
                    delai_secondes: 15,
                    motif: "un autre export est en préparation".to_string(),
                });
            };
            let (etat, fichiers) = (&taches.etat, &taches.documents.stockage);
            let demande = demande(evenement);
            if evenement.event_type == EVENEMENT_COPIE {
                ecole::traiter(etat, fichiers, &demande).await
            } else {
                arriere_plan::traiter(etat, fichiers, &demande).await
            }
            .map(issue)
        }
        autre => Err(format!("aucun traitement pour « {autre} »")),
    }
}

fn issue(issue: analyse::Issue) -> Issue {
    match issue {
        analyse::Issue::Termine => Issue::Termine,
        analyse::Issue::Reporte {
            delai_secondes,
            motif,
        } => Issue::Reporte {
            delai_secondes,
            motif,
        },
    }
}

fn demande(evenement: &Evenement) -> Demande<'_> {
    Demande {
        event_id: evenement.id,
        event_type: &evenement.event_type,
        tenant_id: evenement.tenant_id,
        payload: &evenement.payload,
    }
}

async fn abandonner(taches: &Taches, evenement: &Evenement, motif: &str) -> Result<(), String> {
    match evenement.event_type.as_str() {
        EVENEMENT_NOTIFICATION => envoi::abandonner(&taches.envois, evenement, motif).await,
        EVENEMENT_EXPORT => {
            let fichiers = &taches.documents.stockage;
            arriere_plan::abandonner(&taches.db, fichiers, &demande(evenement)).await
        }
        EVENEMENT_COPIE => ecole::abandonner(&taches.db, &demande(evenement)).await,
        _ => analyse::abandonner(&taches.db, &demande(evenement), motif).await,
    }
}

/// Le contenu de l'événement n'est jamais journalisé.
fn journaliser(
    evenement: &Evenement,
    issue: &Result<Issue, String>,
    abandon: bool,
    duree: Duration,
) {
    let (event_id, tenant_id) = (evenement.id, evenement.tenant_id);
    let (event_type, attempts) = (evenement.event_type.as_str(), evenement.attempts);
    let duration_ms = duree.as_millis();
    match issue {
        Ok(Issue::Termine) => tracing::info!(
            %event_id, %tenant_id, event_type, attempts, duration_ms, "evenement_traite"
        ),
        Ok(Issue::Reporte { motif, .. }) => tracing::info!(
            %event_id, %tenant_id, event_type, motif, "evenement_reporte"
        ),
        Err(motif) if abandon => tracing::error!(
            %event_id, %tenant_id, event_type, attempts, motif, "evenement_abandonne"
        ),
        Err(motif) => tracing::warn!(
            %event_id, %tenant_id, event_type, attempts, motif, "evenement_a_reprendre"
        ),
    }
}

/// Des nombres sur vingt-quatre heures, par plateforme : aucun compte, aucune école.
fn journaliser_telephones(mesure: &Mesure) {
    if mesure.sent + mesure.refused + mesure.disabled > 0 {
        tracing::info!(
            plateforme = mesure.platform,
            envoyes = mesure.sent,
            refuses = mesure.refused,
            desactives = mesure.disabled,
            ouverts = mesure.opened,
            "telephones_sur_un_jour"
        );
    }
}

/// Chaque heure : purge des événements traités, échéances d'abonnement, factures
/// en retard, dates des affectations, contrats à terme, téléphones de sessions échues, mesures des
/// téléphones, demandes d'inscription d'école et exports arrivés à échéance,
/// fichiers des documents supprimés et envois jamais confirmés. Rejouable, donc sans
/// risque avec plusieurs workers.
pub async fn entretenir(db: TenantDb, fichiers: Fichiers, mut arret: watch::Receiver<bool>) {
    // Un délai illisible n'efface rien : le processus refuse d'ailleurs de démarrer.
    let conservation_jours = conservation::delai_depuis_env().ok();
    let mut horloge = interval(PERIODE_ENTRETIEN);
    horloge.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = arret.changed() => return,
            _ = horloge.tick() => {}
        }
        match evenements::purger(db.pool(), CONSERVATION_JOURS).await {
            Ok(0) => {}
            Ok(supprimes) => tracing::info!(supprimes, "outbox_purge"),
            Err(erreur) => tracing::error!(%erreur, "outbox_purge_impossible"),
        }
        match module_platform::traiter_echeances(&db).await {
            Ok(bilan) => tracing::info!(?bilan, "abonnements_echeances"),
            Err(erreur) => tracing::error!(%erreur, "abonnements_echeances_impossibles"),
        }
        match module_finance::signaler_retards(&db).await {
            Ok(0) => {}
            Ok(echeances) => tracing::info!(echeances, "factures_en_retard_signalees"),
            Err(erreur) => tracing::error!(%erreur, "factures_en_retard_impossibles"),
        }
        if let Err(erreur) = module_staff::accorder_affectations(&db).await {
            tracing::error!(%erreur, "affectations_impossibles");
        }
        match module_staff::signaler_contrats(&db).await {
            Ok(0) => {}
            Ok(contrats) => tracing::info!(contrats, "contrats_a_terme_signales"),
            Err(erreur) => tracing::error!(%erreur, "contrats_a_terme_impossibles"),
        }
        match push::retirer_echus(db.pool()).await {
            Ok(0) => {}
            Ok(telephones) => tracing::info!(telephones, "telephones_echus_retires"),
            Err(erreur) => tracing::error!(%erreur, "telephones_echus_impossibles"),
        }
        match push::mesures(db.pool()).await {
            Ok(mesures) => mesures.iter().for_each(journaliser_telephones),
            Err(erreur) => tracing::error!(%erreur, "telephones_mesures_impossibles"),
        }
        match socle::demandes::effacer_echues(db.pool()).await {
            Ok(0) => {}
            Ok(demandes) => tracing::info!(demandes, "demandes_ecole_effacees"),
            Err(erreur) => tracing::error!(%erreur, "demandes_ecole_impossibles"),
        }
        match arriere_plan::effacer_echus(&db, &fichiers).await {
            Ok(0) => {}
            Ok(fichiers) => tracing::info!(fichiers, "exports_echus_effaces"),
            Err(erreur) => tracing::error!(%erreur, "exports_echus_impossibles"),
        }
        match ecole::effacer_echues(&db, &fichiers).await {
            Ok(0) => {}
            Ok(fichiers) => tracing::info!(fichiers, "copies_echues_effacees"),
            Err(erreur) => tracing::error!(%erreur, "copies_echues_impossibles"),
        }
        if let (Some(stockage), Some(jours)) = (&fichiers, conservation_jours) {
            match conservation::faire_le_menage(&db, stockage, jours).await {
                Ok(bilan) if bilan == Bilan::default() => {}
                Ok(Bilan {
                    supprimes,
                    abandonnes,
                }) => tracing::info!(supprimes, abandonnes, "documents_effaces"),
                Err(erreur) => tracing::error!(%erreur, "documents_menage_impossible"),
            }
        }
    }
}
