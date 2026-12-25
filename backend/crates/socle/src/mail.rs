//! Port d'envoi des e-mails transactionnels (US-02-03, UX-AUTH-06).
//!
//! Aucun fournisseur e-mail n'est encore branché (QA-04 : choix du fournisseur
//! transactionnel ouvert ; module notifications US-16-02). L'API parle à un
//! port `TransportEmail` :
//! - `TransportFichier` (développement local) : écrit chaque message dans un
//!   fichier `.eml` du répertoire `MAIL_OUTBOX_DIR` (ignoré par Git) — le
//!   lien de vérification est lisible sans fournisseur externe ;
//! - `TransportJournal` (défaut) : n'envoie rien et journalise seulement des
//!   métadonnées (destinataire masqué, sujet), jamais le corps ni le jeton ;
//! - `TransportCapture` (tests) : conserve les messages en mémoire.
//!
//! Ce port est synchrone ; aucun envoi n'a lieu dans une transaction ouverte
//! (architecture § 4.3). Les messages demandés sans être connecté (mot de passe
//! oublié, vérification d'adresse) partent après la réponse, par [`ENVOIS`]. Ils
//! ne passent pas par la file en base : leur lien porte un jeton que rien ne
//! garde en clair.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;

/// Délai de réponse à une demande de message ou à une connexion refusée : le même
/// que l'adresse ait un compte ou non.
pub const DELAI_REPONSE: Duration = Duration::from_millis(400);

/// Envois simultanés ; au-delà, une demande est refusée plutôt que gardée en
/// mémoire.
const ENVOIS_MAX: u32 = 32;

/// Envois en cours hors d'une requête. Commun au processus : l'arrêt de l'API les
/// attend.
pub static ENVOIS: Envois = Envois::nouveau();

pub struct Envois(Semaphore);

impl Envois {
    const fn nouveau() -> Self {
        Self(Semaphore::const_new(ENVOIS_MAX as usize))
    }

    /// Mène `envoi` sans retenir l'appelant. Rend `false`, sans rien lancer, si
    /// trop d'envois sont déjà en cours.
    #[must_use]
    pub fn confier(&'static self, envoi: impl Future<Output = ()> + Send + 'static) -> bool {
        let Ok(place) = self.0.try_acquire() else {
            return false;
        };
        tokio::spawn(async move {
            envoi.await;
            drop(place);
        });
        true
    }

    /// Attend la fin des envois en cours ; `false` si `limite` passe avant.
    pub async fn terminer(&self, limite: Duration) -> bool {
        tokio::time::timeout(limite, self.0.acquire_many(ENVOIS_MAX))
            .await
            .is_ok()
    }
}

/// Message e-mail transactionnel en texte brut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageEmail {
    pub destinataire: String,
    pub sujet: String,
    pub corps_texte: String,
}

/// Erreur d'envoi d'un message (transport indisponible ou échec d'écriture).
#[derive(Debug)]
pub struct ErreurTransportEmail(pub String);

impl fmt::Display for ErreurTransportEmail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ErreurTransportEmail {}

/// Port d'envoi des e-mails transactionnels.
pub trait TransportEmail: Send + Sync {
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail>;
}

/// Remet un message au transport sans occuper un fil du serveur.
pub async fn expedier(
    transport: &Arc<dyn TransportEmail>,
    message: MessageEmail,
) -> Result<(), ErreurTransportEmail> {
    let transport = Arc::clone(transport);
    tokio::task::spawn_blocking(move || transport.envoyer(&message))
        .await
        .unwrap_or_else(|_| Err(ErreurTransportEmail("envoi interrompu".to_string())))
}

/// Masque une adresse e-mail pour les journaux (`a***@ecole.rdc`).
fn masquer(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domaine)) => {
            let initiale = local.chars().next().map(String::from).unwrap_or_default();
            format!("{initiale}***@{domaine}")
        }
        None => "***".to_string(),
    }
}

/// Transport par défaut tant qu'aucun fournisseur n'est configuré : n'envoie
/// aucun message, journalise uniquement le destinataire masqué et le sujet.
#[derive(Debug, Default)]
pub struct TransportJournal;

impl TransportEmail for TransportJournal {
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail> {
        tracing::warn!(
            destinataire = %masquer(&message.destinataire),
            sujet = %message.sujet,
            "iam_email_non_envoye_transport_non_configure"
        );
        Err(ErreurTransportEmail(
            "aucun transport e-mail configuré (MAIL_OUTBOX_DIR absent)".to_string(),
        ))
    }
}

/// Transport de développement : écrit chaque message en texte lisible dans un
/// fichier `.eml` du répertoire configuré. Réservé au poste de développement
/// (répertoire ignoré par Git — le fichier contient le lien de vérification).
#[derive(Debug, Clone)]
pub struct TransportFichier {
    repertoire: PathBuf,
}

impl TransportFichier {
    pub fn nouveau(repertoire: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&repertoire)?;
        Ok(Self { repertoire })
    }
}

impl TransportEmail for TransportFichier {
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail> {
        let nom = format!("{}.eml", uuid::Uuid::new_v4().simple());
        let contenu = format!(
            "À: {}\r\nSujet: {}\r\n\r\n{}\r\n",
            message.destinataire, message.sujet, message.corps_texte
        );
        std::fs::write(self.repertoire.join(nom), contenu)
            .map_err(|err| ErreurTransportEmail(err.to_string()))
    }
}

/// Construit le transport à partir de l'environnement : `TransportFichier`
/// si `MAIL_OUTBOX_DIR` est défini et non vide, sinon `TransportJournal`.
pub fn transport_depuis_env() -> Arc<dyn TransportEmail> {
    if let Ok(repertoire) = std::env::var("MAIL_OUTBOX_DIR") {
        let repertoire = repertoire.trim();
        if !repertoire.is_empty() {
            match TransportFichier::nouveau(PathBuf::from(repertoire)) {
                Ok(transport) => {
                    tracing::info!(repertoire, "transport e-mail local actif (MAIL_OUTBOX_DIR)");
                    return Arc::new(transport);
                }
                Err(err) => {
                    tracing::error!(
                        repertoire,
                        error = %err,
                        "répertoire MAIL_OUTBOX_DIR inutilisable — transport e-mail journal seul"
                    );
                }
            }
        }
    }
    Arc::new(TransportJournal)
}

/// Transport de test : conserve les messages envoyés en mémoire.
#[cfg(any(test, feature = "banc-essai"))]
#[derive(Debug, Default)]
pub struct TransportCapture {
    messages: std::sync::Mutex<Vec<MessageEmail>>,
}

#[cfg(any(test, feature = "banc-essai"))]
impl TransportCapture {
    pub fn messages(&self) -> Vec<MessageEmail> {
        self.messages
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Les messages reçus, dès qu'il y en a `nombre`.
    pub async fn attendre(&self, nombre: usize) -> Vec<MessageEmail> {
        crate::test_support::attendre(async || {
            Some(self.messages()).filter(|recus| recus.len() >= nombre)
        })
        .await
    }
}

#[cfg(any(test, feature = "banc-essai"))]
impl TransportEmail for TransportCapture {
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail> {
        self.messages
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(message.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn l_arret_attend_les_envois_en_cours_dans_une_limite() {
        static ESSAI: Envois = Envois::nouveau();
        let (finir, fin) = tokio::sync::oneshot::channel::<()>();
        assert!(ESSAI.confier(async {
            let _ = fin.await;
        }));
        assert!(!ESSAI.terminer(Duration::from_millis(20)).await);
        finir.send(()).expect("envoi en cours");
        assert!(ESSAI.terminer(Duration::from_secs(5)).await);
    }

    #[tokio::test]
    async fn les_envois_en_cours_sont_bornes_et_un_echec_rend_sa_place() {
        static ESSAI: Envois = Envois::nouveau();
        let (finir, fin) = tokio::sync::watch::channel(false);
        let envoi = || {
            let mut fin = fin.clone();
            async move {
                let fini = fin.wait_for(|fini| *fini).await.is_ok();
                assert!(!fini, "interruption voulue par ce test");
            }
        };
        for _ in 0..ENVOIS_MAX {
            assert!(ESSAI.confier(envoi()));
        }
        assert!(!ESSAI.confier(envoi()));
        finir.send_replace(true);
        assert!(ESSAI.terminer(Duration::from_secs(5)).await);
        assert!(ESSAI.confier(async {}));
    }

    #[test]
    fn le_transport_fichier_ecrit_un_message_lisible() {
        let repertoire =
            std::env::temp_dir().join(format!("saas-mail-{}", uuid::Uuid::new_v4().simple()));
        let transport = TransportFichier::nouveau(repertoire.clone()).expect("répertoire de test");
        transport
            .envoyer(&MessageEmail {
                destinataire: "eleve@example.rdc".to_string(),
                sujet: "Vérifiez votre adresse e-mail".to_string(),
                corps_texte: "Lien de test".to_string(),
            })
            .expect("écriture du message");

        let fichiers: Vec<PathBuf> = std::fs::read_dir(&repertoire)
            .expect("lecture du répertoire")
            .filter_map(|entree| entree.ok().map(|e| e.path()))
            .collect();
        assert_eq!(fichiers.len(), 1);
        let contenu = std::fs::read_to_string(&fichiers[0]).expect("lecture du message");
        assert!(contenu.contains("À: eleve@example.rdc"));
        assert!(contenu.contains("Sujet: Vérifiez votre adresse e-mail"));
        assert!(contenu.contains("Lien de test"));

        let _ = std::fs::remove_dir_all(&repertoire);
    }

    #[test]
    fn le_transport_journal_signale_l_absence_de_transport_configure() {
        let erreur = TransportJournal
            .envoyer(&MessageEmail {
                destinataire: "eleve@example.rdc".to_string(),
                sujet: "Sujet".to_string(),
                corps_texte: "secret-jamais-journalise".to_string(),
            })
            .expect_err("le transport journal n'envoie rien");
        assert!(erreur.0.contains("MAIL_OUTBOX_DIR"));
    }

    #[test]
    fn le_masquage_conserve_le_domaine_sans_le_local() {
        assert_eq!(masquer("admin@ecole.rdc"), "a***@ecole.rdc");
        assert_eq!(masquer("sans-arobase"), "***");
    }
}
