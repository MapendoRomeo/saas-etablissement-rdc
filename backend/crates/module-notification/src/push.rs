//! Interface des notifications push (US-16-03). **Aucune passerelle n'est
//! branchée** : FCM exige un projet Firebase et son compte de service, APNs une
//! clé `.p8` d'un compte Apple Developer. Tant qu'ils n'existent pas, l'API
//! annonce le canal indisponible (`channels.push = false`) et le worker
//! n'enregistre aucun envoi push : rien n'est simulé.
//!
//! Pour l'activer, dans l'ordre :
//! 1. une table `device_tokens` (établissement, compte, appareil, plateforme,
//!    jeton, `disabled_at`) et ses endpoints d'enregistrement ;
//! 2. une implémentation de [`PasserellePush`] par fournisseur ;
//! 3. son appel dans [`crate::envoi::traiter`], avec le canal `push` de
//!    `notification_deliveries` ;
//! 4. `Canaux::depuis_env`, qui rend alors le réglage visible.

use std::fmt;

use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plateforme {
    /// Firebase Cloud Messaging, HTTP v1.
    Android,
    /// Apple Push Notification service, HTTP/2.
    Ios,
}

/// Contenu volontairement réduit : le détail se lit dans l'application, après
/// authentification et contrôle des droits (architecture § 11.5).
#[derive(Debug, Clone)]
pub struct MessagePush<'a> {
    /// Identifiant de la notification : clé de regroupement côté fournisseur.
    pub notification_id: Uuid,
    pub titre: &'a str,
    pub lien: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurPush {
    /// Application désinstallée ou jeton remplacé : désactiver ce jeton seul.
    JetonInvalide,
    /// Débit ou panne du fournisseur : à reprendre.
    Temporaire(String),
    Definitive(String),
}

impl fmt::Display for ErreurPush {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::JetonInvalide => f.write_str("jeton d'appareil invalide"),
            Self::Temporaire(motif) | Self::Definitive(motif) => f.write_str(motif),
        }
    }
}

impl std::error::Error for ErreurPush {}

/// Passerelle d'un fournisseur push. L'appel est bloquant, comme
/// `socle::mail::TransportEmail` : le worker l'exécute hors de la boucle
/// asynchrone et hors de toute transaction.
pub trait PasserellePush: Send + Sync {
    fn plateforme(&self) -> Plateforme;

    /// `jeton` ne doit figurer dans aucun journal.
    fn envoyer(&self, jeton: &str, message: &MessagePush<'_>) -> Result<(), ErreurPush>;
}
