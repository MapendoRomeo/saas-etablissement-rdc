//! Traitement de `notification.created` par le worker : décide des canaux, puis
//! envoie l'e-mail (US-16-02) et prévient les téléphones (US-16-03, [`telephones`]).
//!
//! Chaque e-mail a une ligne unique dans `notification_deliveries` : un
//! événement repris ne renvoie pas un message déjà parti. L'échange SMTP a lieu
//! hors transaction ; si le worker s'arrête entre l'acceptation du serveur et
//! l'écriture du résultat, la reprise renvoie le même identifiant de message.

use std::sync::Arc;

use kernel::TenantId;
use socle::mail::{MessageEmail, TransportEmail};
use sqlx::PgConnection;
use tenant_db::TenantDb;
use uuid::Uuid;

use crate::catalogue;
use crate::evenements::{Evenement, Issue};
use crate::push::{self, PasserellePush, Passerelles, Plateforme, telephones};
use crate::smtp::{ConfigSmtp, ErreurConfigurationSmtp, ErreurEnvoi, TransportSmtp};

pub const EVENEMENT_NOTIFICATION: &str = "notification.created";
const CANAL_EMAIL: &str = "email";

/// Expéditeur d'e-mails du worker.
#[derive(Clone)]
pub enum Courrier {
    Smtp(Arc<TransportSmtp>),
    /// Fichiers de développement ou transport de test.
    Autre(Arc<dyn TransportEmail>),
}

impl Courrier {
    /// `None` si aucun transport n'est configuré : les notifications restent
    /// dans la boîte et l'envoi est noté « non configuré ».
    pub fn depuis_env() -> Result<Option<Self>, ErreurConfigurationSmtp> {
        if let Some(config) = ConfigSmtp::depuis_env()? {
            tracing::info!(?config, "e-mails envoyés par SMTP");
            return Ok(Some(Self::Smtp(Arc::new(TransportSmtp::nouveau(&config)?))));
        }
        Ok(
            crate::smtp::email_configure()
                .then(|| Self::Autre(socle::mail::transport_depuis_env())),
        )
    }

    fn expedier(&self, message: &MessageEmail, reference: Uuid) -> Result<(), ErreurEnvoi> {
        match self {
            Self::Smtp(transport) => transport.expedier(message, Some(reference)),
            Self::Autre(transport) => transport.envoyer(message).map_err(|erreur| ErreurEnvoi {
                motif: erreur.0,
                definitif: false,
            }),
        }
    }
}

/// Dépendances du traitement.
#[derive(Clone)]
pub struct Envois {
    pub db: TenantDb,
    pub courrier: Option<Courrier>,
    /// Fournisseurs en service pour les téléphones ; aucun, le canal n'existe pas.
    pub telephones: Passerelles,
    /// Adresse publique du web, sans barre finale : base des liens.
    pub url_web: Option<String>,
}

impl Envois {
    /// L'erreur nomme le réglage à corriger, jamais sa valeur.
    pub fn depuis_env(db: TenantDb) -> Result<Self, String> {
        Ok(Self {
            db,
            courrier: Courrier::depuis_env().map_err(|erreur| erreur.to_string())?,
            telephones: push::passerelles_depuis_env().map_err(|erreur| erreur.to_string())?,
            url_web: std::env::var("WEB_PUBLIC_URL")
                .ok()
                .map(|url| url.trim().trim_end_matches('/').to_string())
                .filter(|url| url.starts_with("https://") || url.starts_with("http://")),
        })
    }

    pub(crate) fn passerelle(&self, plateforme: Plateforme) -> Option<&Arc<dyn PasserellePush>> {
        self.telephones
            .iter()
            .find(|passerelle| passerelle.plateforme() == plateforme)
    }
}

#[derive(sqlx::FromRow)]
struct AEnvoyer {
    notification_type: String,
    title: String,
    body: String,
    link: Option<String>,
    lue: bool,
    email_choisi: Option<bool>,
    adresse: Option<String>,
    etablissement: String,
    etablissement_actif: bool,
}

/// Motif pour lequel aucun e-mail ne part, ou l'adresse d'envoi.
fn decider(ligne: &AEnvoyer, courrier: bool) -> Result<&str, &'static str> {
    let Some(type_connu) = catalogue::trouver(&ligne.notification_type) else {
        return Err("type sans envoi par e-mail");
    };
    let voulu =
        type_connu.email_impose() || ligne.email_choisi.unwrap_or(type_connu.email_par_defaut);
    if !voulu {
        return Err("e-mail non souhaité pour ce type");
    }
    // Un message imposé part même lu : qui tient la session d'un autre le lirait avant lui.
    if ligne.lue && !type_connu.email_impose() {
        return Err("notification déjà lue dans l'application");
    }
    if !ligne.etablissement_actif && !type_connu.ecole_fermee {
        return Err("établissement non actif");
    }
    let Some(adresse) = ligne.adresse.as_deref() else {
        return Err("aucune adresse vérifiée pour un compte actif");
    };
    if !courrier {
        return Err("transport e-mail non configuré");
    }
    Ok(adresse)
}

fn composer(ligne: &AEnvoyer, adresse: &str, url_web: Option<&str>) -> MessageEmail {
    let mut corps = format!("{}\n\n{}\n", ligne.title, ligne.body);
    if let Some(url) = url_web {
        if let Some(lien) = &ligne.link {
            corps.push_str(&format!("\nOuvrir dans l'application : {url}{lien}\n"));
        }
        corps.push_str(&format!(
            "\n--\n{}\nChoisir les messages reçus : {url}/notifications\n",
            ligne.etablissement
        ));
    } else {
        corps.push_str(&format!("\n--\n{}\n", ligne.etablissement));
    }
    MessageEmail {
        destinataire: adresse.to_string(),
        sujet: format!("{} — {}", ligne.title, ligne.etablissement),
        corps_texte: corps,
    }
}

async fn clore(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    notification_id: Uuid,
    statut: &str,
    motif: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE notification_deliveries
            SET status = $4, last_error = $5, updated_at = now(),
                sent_at = CASE WHEN $4 = 'sent' THEN now() END
          WHERE tenant_id = $1 AND notification_id = $2 AND channel = $3 AND status = 'pending'",
    )
    .bind(tenant_id)
    .bind(notification_id)
    .bind(CANAL_EMAIL)
    .bind(statut)
    .bind(motif)
    .execute(&mut *conn)
    .await
    .map(|_| ())
}

/// Traite un événement `notification.created`. Une erreur renvoyée est
/// reprise par la file, sauf à la dernière tentative où l'envoi est abandonné.
pub async fn traiter(envois: &Envois, evenement: &Evenement) -> Result<Issue, String> {
    let Some(id) = evenement.identifiant("notification_id") else {
        return Err("notification_id absent de l'événement".to_string());
    };
    // La panne d'un canal ne retient pas l'autre, et chacun sait ce qui est déjà
    // parti : la reprise n'envoie que ce qui manque.
    let (courriel, telephones) = tokio::join!(
        envoyer_courriel(envois, evenement, id),
        telephones::traiter(envois, evenement.tenant_id, id)
    );
    telephones?;
    courriel
}

async fn envoyer_courriel(
    envois: &Envois,
    evenement: &Evenement,
    id: Uuid,
) -> Result<Issue, String> {
    let interne = |erreur: sqlx::Error| format!("base de données : {erreur}");
    let tenant_id = evenement.tenant_id;
    let tenant = TenantId::from_uuid(tenant_id);

    let mut tx = envois.db.begin(tenant, None).await.map_err(interne)?;
    let a_traiter = sqlx::query(
        "INSERT INTO notification_deliveries
             (id, tenant_id, notification_id, channel, attempts)
         SELECT $1, n.tenant_id, n.id, $4, 1 FROM notifications n
          WHERE n.tenant_id = $2 AND n.id = $3
         ON CONFLICT (tenant_id, notification_id, channel)
         DO UPDATE SET attempts = notification_deliveries.attempts + 1, updated_at = now()
          WHERE notification_deliveries.status = 'pending'",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(id)
    .bind(CANAL_EMAIL)
    .execute(&mut *tx)
    .await
    .map_err(interne)?
    .rows_affected();
    if a_traiter == 0 {
        // Déjà envoyée, écartée ou abandonnée, ou notification supprimée.
        return Ok(Issue::Termine);
    }
    let ligne: AEnvoyer = sqlx::query_as(
        "SELECT n.notification_type, n.title, n.body, n.link, n.read_at IS NOT NULL AS lue,
                p.email AS email_choisi, notification_adresse(n.id) AS adresse,
                t.name AS etablissement, t.status = 'active' AS etablissement_actif
         FROM notifications n
         CROSS JOIN tenant_courant() t
         LEFT JOIN notification_preferences p
           ON p.tenant_id = n.tenant_id AND p.user_id = n.recipient_user_id
          AND p.notification_type = n.notification_type
         WHERE n.tenant_id = $1 AND n.id = $2",
    )
    .bind(tenant_id)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(interne)?;
    let message = match decider(&ligne, envois.courrier.is_some()) {
        Ok(adresse) => composer(&ligne, adresse, envois.url_web.as_deref()),
        Err(motif) => {
            clore(&mut tx, tenant_id, id, "skipped", Some(motif))
                .await
                .map_err(interne)?;
            tx.commit().await.map_err(interne)?;
            return Ok(Issue::Termine);
        }
    };
    tx.commit().await.map_err(interne)?;
    let Some(courrier) = envois.courrier.clone() else {
        return Ok(Issue::Termine);
    };

    let envoi = tokio::task::spawn_blocking(move || courrier.expedier(&message, id))
        .await
        .map_err(|_| "envoi interrompu".to_string())?;

    let mut tx = envois.db.begin(tenant, None).await.map_err(interne)?;
    let issue = match envoi {
        Ok(()) => {
            clore(&mut tx, tenant_id, id, "sent", None)
                .await
                .map_err(interne)?;
            Ok(Issue::Termine)
        }
        Err(erreur) if erreur.definitif => {
            clore(&mut tx, tenant_id, id, "failed", Some(&erreur.motif))
                .await
                .map_err(interne)?;
            tracing::warn!(notification_id = %id, motif = %erreur.motif, "email_refuse");
            Ok(Issue::Termine)
        }
        Err(erreur) => {
            let statut = if evenement.derniere_tentative() {
                "failed"
            } else {
                "pending"
            };
            clore(&mut tx, tenant_id, id, statut, Some(&erreur.motif))
                .await
                .map_err(interne)?;
            Err(erreur.motif)
        }
    };
    tx.commit().await.map_err(interne)?;
    issue
}

/// À appeler quand la file abandonne un événement que [`traiter`] n'a pas pu
/// conclure (délai dépassé, arrêt du worker) : l'envoi ne reste pas « en
/// attente » alors que plus rien ne le reprendra.
pub async fn abandonner(envois: &Envois, evenement: &Evenement, motif: &str) -> Result<(), String> {
    let interne = |erreur: sqlx::Error| format!("base de données : {erreur}");
    let Some(id) = evenement.identifiant("notification_id") else {
        return Ok(());
    };
    let tenant = TenantId::from_uuid(evenement.tenant_id);
    let mut tx = envois.db.begin(tenant, None).await.map_err(interne)?;
    clore(&mut tx, evenement.tenant_id, id, "failed", Some(motif))
        .await
        .map_err(interne)?;
    telephones::abandonner(&mut tx, evenement.tenant_id, id, motif)
        .await
        .map_err(interne)?;
    tx.commit().await.map_err(interne)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(type_code: &str) -> AEnvoyer {
        AEnvoyer {
            notification_type: type_code.to_string(),
            title: "Bulletin publié".to_string(),
            body: "Le bulletin de la période 1 est disponible.".to_string(),
            link: Some("/famille/bulletins".to_string()),
            lue: false,
            email_choisi: None,
            adresse: Some("parent@example.rdc".to_string()),
            etablissement: "École du test".to_string(),
            etablissement_actif: true,
        }
    }

    #[test]
    fn le_canal_suit_la_preference_puis_le_reglage_par_defaut() {
        let mut bulletin = ligne("reportcard.published");
        assert_eq!(decider(&bulletin, true), Ok("parent@example.rdc"));
        bulletin.email_choisi = Some(false);
        assert!(decider(&bulletin, true).is_err());
        let mut retard = ligne("attendance.late");
        assert!(decider(&retard, true).is_err());
        retard.email_choisi = Some(true);
        assert!(decider(&retard, true).is_ok());
    }

    #[test]
    fn la_securite_du_compte_part_malgre_une_preference_contraire_et_meme_deja_lue() {
        let mut securite = ligne("account.security");
        securite.email_choisi = Some(false);
        assert!(decider(&securite, true).is_ok());
        securite.lue = true;
        assert!(decider(&securite, true).is_ok());
    }

    #[test]
    fn rien_ne_part_sans_transport_sans_adresse_ou_apres_lecture() {
        assert_eq!(
            decider(&ligne("reportcard.published"), false),
            Err("transport e-mail non configuré")
        );
        for modifier in [
            (|l: &mut AEnvoyer| l.adresse = None) as fn(&mut AEnvoyer),
            |l| l.lue = true,
            |l| l.etablissement_actif = false,
            |l| l.notification_type = "type.inconnu".to_string(),
        ] {
            let mut cas = ligne("reportcard.published");
            modifier(&mut cas);
            assert!(decider(&cas, true).is_err());
        }
    }

    /// École suspendue, personne n'ouvre sa boîte : l'e-mail est le seul moyen de le dire.
    #[test]
    fn la_fermeture_d_une_ecole_part_par_e_mail_meme_ecole_fermee() {
        for type_code in ["subscription.access_changed", "platform.message"] {
            let mut fermee = ligne(type_code);
            fermee.etablissement_actif = false;
            assert!(decider(&fermee, true).is_ok(), "{type_code}");
        }
        let mut couper = ligne("subscription.access_changed");
        couper.email_choisi = Some(false);
        assert!(decider(&couper, true).is_ok(), "ne se coupe pas");
    }

    #[test]
    fn le_message_porte_le_lien_et_le_nom_de_l_etablissement() {
        let message = composer(
            &ligne("reportcard.published"),
            "parent@example.rdc",
            Some("https://ecole.example"),
        );
        assert_eq!(message.sujet, "Bulletin publié — École du test");
        assert!(
            message
                .corps_texte
                .contains("https://ecole.example/famille/bulletins")
        );
        assert!(
            message
                .corps_texte
                .contains("https://ecole.example/notifications")
        );
        let sans_url = composer(&ligne("reportcard.published"), "p@example.rdc", None);
        assert!(!sans_url.corps_texte.contains("http"));
    }
}
