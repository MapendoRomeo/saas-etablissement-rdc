use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use module_notification::envoi::{Courrier, EVENEMENT_NOTIFICATION, Envois, abandonner, traiter};
use module_notification::evenements::{self, Evenement, Issue};
use serde_json::json;
use socle::banc::{Banc, Compte};
use socle::mail::{ErreurTransportEmail, MessageEmail, TransportEmail};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::{banc, deposer};

/// `outbox_reclamer` sert tous les établissements : les tests qui réclament
/// passent un par un pour ne pas se prendre leurs événements.
static FILE: Mutex<()> = Mutex::const_new(());

/// Échoue `pannes` fois avant de fonctionner.
struct Capricieux {
    pannes: AtomicUsize,
    recus: std::sync::Mutex<Vec<MessageEmail>>,
}

impl Capricieux {
    fn nouveau(pannes: usize) -> Arc<Self> {
        Arc::new(Self {
            pannes: AtomicUsize::new(pannes),
            recus: std::sync::Mutex::default(),
        })
    }

    fn recus(&self) -> Vec<MessageEmail> {
        self.recus.lock().expect("verrou").clone()
    }
}

impl TransportEmail for Capricieux {
    fn envoyer(&self, message: &MessageEmail) -> Result<(), ErreurTransportEmail> {
        let restantes = self.pannes.load(Ordering::SeqCst);
        let en_panne = restantes > 0;
        self.pannes
            .store(restantes.saturating_sub(1), Ordering::SeqCst);
        if en_panne {
            return Err(ErreurTransportEmail("serveur indisponible".to_string()));
        }
        self.recus.lock().expect("verrou").push(message.clone());
        Ok(())
    }
}

fn envois(banc: &Banc, courrier: Option<Arc<Capricieux>>) -> Envois {
    Envois {
        db: banc.etat.tenant_db.clone(),
        courrier: courrier.map(|transport| Courrier::Autre(transport)),
        url_web: Some("https://ecole.example".to_string()),
    }
}

/// Parent dont l'adresse est vérifiée, condition de tout envoi.
async fn parent_joignable(banc: &Banc) -> Compte {
    let parent = banc.compte("PARENT").await;
    sqlx::query("UPDATE users SET email_verified_at = now() WHERE id = $1")
        .bind(parent.user_id)
        .execute(&banc.admin)
        .await
        .expect("adresse vérifiée");
    parent
}

/// Événements publiés pour l'établissement, sans les réclamer.
async fn evenements_du_banc(banc: &Banc) -> Vec<Evenement> {
    sqlx::query_as(
        "SELECT id, tenant_id, event_type, payload, attempts + 1 AS attempts
         FROM outbox_events WHERE tenant_id = $1 ORDER BY occurred_at",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("événements")
}

async fn envoi_enregistre(banc: &Banc) -> (String, i32, Option<String>) {
    sqlx::query_as(
        "SELECT status, attempts, last_error FROM notification_deliveries WHERE tenant_id = $1",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("envoi enregistré")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_depot_publie_un_evenement_dans_la_meme_transaction() {
    let banc = banc().await;
    let parents = [banc.compte("PARENT").await, banc.compte("PARENT").await];
    let comptes: Vec<Uuid> = parents.iter().map(|p| p.user_id).collect();
    deposer(&banc, &comptes, "reportcard.published", "Bulletin").await;
    let evenements = evenements_du_banc(&banc).await;
    assert_eq!(evenements.len(), 2, "un événement par notification");
    assert!(
        evenements
            .iter()
            .all(|e| e.event_type == EVENEMENT_NOTIFICATION
                && e.identifiant("notification_id").is_some())
    );

    // Une transaction annulée ne laisse ni notification, ni événement.
    let mut tx = banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    socle::notifier::notifier(
        &mut tx,
        banc.tenant,
        &comptes,
        &socle::notifier::Notification {
            type_code: "payment.recorded",
            titre: "Annulé",
            corps: "Annulé",
            lien: None,
            donnees: json!({}),
        },
    )
    .await
    .expect("dépôt");
    tx.rollback().await.expect("annulation");
    assert_eq!(evenements_du_banc(&banc).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_evenement_rejoue_n_envoie_qu_un_message() {
    let banc = banc().await;
    let parent = parent_joignable(&banc).await;
    deposer(
        &banc,
        &[parent.user_id],
        "reportcard.published",
        "Bulletin publié",
    )
    .await;
    let transport = Capricieux::nouveau(0);
    let envois = envois(&banc, Some(transport.clone()));
    let evenement = evenements_du_banc(&banc).await.remove(0);
    for _ in 0..3 {
        assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    }
    let recus = transport.recus();
    assert_eq!(recus.len(), 1);
    assert_eq!(recus[0].destinataire, parent.email);
    assert_eq!(recus[0].sujet, "Bulletin publié — École du banc");
    assert!(
        recus[0]
            .corps_texte
            .contains("https://ecole.example/famille")
    );
    assert_eq!(envoi_enregistre(&banc).await, ("sent".to_string(), 1, None));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_panne_est_reprise_puis_abandonnee_apres_huit_tentatives() {
    let _file = FILE.lock().await;
    let banc = banc().await;
    let parent = parent_joignable(&banc).await;
    deposer(
        &banc,
        &[parent.user_id],
        "payment.recorded",
        "Paiement enregistré",
    )
    .await;
    let transport = Capricieux::nouveau(usize::MAX);
    let envois = envois(&banc, Some(transport.clone()));
    let pool = banc.etat.pool();

    for tentative in 1..=evenements::TENTATIVES_MAX {
        let evenement = loop {
            // Le délai de reprise est réel : on l'écourte pour ce seul test.
            sqlx::query("UPDATE outbox_events SET available_at = now() - interval '1 day' WHERE tenant_id = $1")
                .bind(banc.tenant)
                .execute(&banc.admin)
                .await
                .expect("délai écourté");
            let lot = evenements::reclamer(pool, 200).await.expect("réclamation");
            if let Some(trouve) = lot.into_iter().find(|e| e.tenant_id == banc.tenant) {
                break trouve;
            }
        };
        assert_eq!(evenement.attempts, tentative);
        let erreur = traiter(&envois, &evenement).await.expect_err("panne");
        evenements::terminer(pool, evenement.id, Some(&erreur))
            .await
            .expect("clôture");
        let (statut, attente): (String, bool) =
            sqlx::query_as("SELECT status, available_at > now() FROM outbox_events WHERE id = $1")
                .bind(evenement.id)
                .fetch_one(&banc.admin)
                .await
                .expect("événement");
        let attendu = if tentative == evenements::TENTATIVES_MAX {
            "dead"
        } else {
            "pending"
        };
        assert_eq!(statut, attendu, "tentative {tentative}");
        assert!(attente, "la reprise est différée");
    }
    let (statut, essais, motif) = envoi_enregistre(&banc).await;
    assert_eq!((statut.as_str(), essais), ("failed", 8));
    assert_eq!(motif.as_deref(), Some("serveur indisponible"));
    assert!(transport.recus().is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_reprise_reussit_sans_doublon() {
    let banc = banc().await;
    let parent = parent_joignable(&banc).await;
    deposer(&banc, &[parent.user_id], "invoice.issued", "Facture").await;
    let transport = Capricieux::nouveau(1);
    let envois = envois(&banc, Some(transport.clone()));
    let evenement = evenements_du_banc(&banc).await.remove(0);
    assert!(traiter(&envois, &evenement).await.is_err());
    assert_eq!(envoi_enregistre(&banc).await.0, "pending");
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    assert_eq!(transport.recus().len(), 1);
    assert_eq!(envoi_enregistre(&banc).await, ("sent".to_string(), 2, None));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_abandon_clot_l_envoi_en_attente_sans_toucher_un_envoi_abouti() {
    let banc = banc().await;
    let parent = parent_joignable(&banc).await;
    deposer(&banc, &[parent.user_id], "invoice.issued", "Facture").await;
    let evenement = evenements_du_banc(&banc).await.remove(0);
    let en_panne = envois(&banc, Some(Capricieux::nouveau(1)));
    assert!(traiter(&en_panne, &evenement).await.is_err());
    abandonner(&en_panne, &evenement, "délai de traitement dépassé")
        .await
        .expect("abandon");
    let (statut, _, motif) = envoi_enregistre(&banc).await;
    assert_eq!(
        (statut.as_str(), motif.as_deref()),
        ("failed", Some("délai de traitement dépassé"))
    );

    let autre = crate::banc().await;
    let parent = parent_joignable(&autre).await;
    deposer(&autre, &[parent.user_id], "invoice.issued", "Facture").await;
    let evenement = evenements_du_banc(&autre).await.remove(0);
    let envois = envois(&autre, Some(Capricieux::nouveau(0)));
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    abandonner(&envois, &evenement, "trop tard")
        .await
        .expect("abandon");
    assert_eq!(envoi_enregistre(&autre).await.0, "sent");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_envoi_ecarte_est_justifie_dans_le_journal() {
    // Préférence contraire, adresse non vérifiée, transport absent, déjà lue.
    for (cas, motif) in [
        ("preference", "e-mail non souhaité pour ce type"),
        ("adresse", "aucune adresse vérifiée pour un compte actif"),
        ("transport", "transport e-mail non configuré"),
        ("lue", "notification déjà lue dans l'application"),
    ] {
        let banc = banc().await;
        let parent = if cas == "adresse" {
            banc.compte("PARENT").await
        } else {
            parent_joignable(&banc).await
        };
        if cas == "preference" {
            banc.appeler(
                "PUT",
                "/api/v1/notifications/preferences",
                &parent,
                Some(json!({ "items": [
                    { "notification_type": "reportcard.published", "email": false }
                ]})),
            )
            .await;
        }
        deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
        if cas == "lue" {
            banc.appeler("POST", "/api/v1/notifications/read-all", &parent, None)
                .await;
        }
        let transport = Capricieux::nouveau(0);
        let envois = envois(&banc, (cas != "transport").then(|| transport.clone()));
        let evenement = evenements_du_banc(&banc).await.remove(0);
        assert_eq!(
            traiter(&envois, &evenement).await,
            Ok(Issue::Termine),
            "{cas}"
        );
        assert!(transport.recus().is_empty(), "{cas}");
        let (statut, _, raison) = envoi_enregistre(&banc).await;
        assert_eq!(
            (statut.as_str(), raison.as_deref()),
            ("skipped", Some(motif)),
            "{cas}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_evenement_forge_pour_un_autre_etablissement_ne_lit_rien() {
    let banc = banc().await;
    let parent = parent_joignable(&banc).await;
    let (autre, _) = banc.autre_etablissement().await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let transport = Capricieux::nouveau(0);
    let envois = envois(&banc, Some(transport.clone()));
    let mut evenement = evenements_du_banc(&banc).await.remove(0);
    evenement.tenant_id = autre;
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    assert!(transport.recus().is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_report_ne_consomme_pas_de_tentative_et_la_purge_garde_les_abandons() {
    let _file = FILE.lock().await;
    let banc = banc().await;
    let pool = banc.etat.pool();
    let publier = |statut: &'static str, traite: Option<&'static str>| {
        let (admin, tenant) = (banc.admin.clone(), banc.tenant);
        async move {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO outbox_events
                     (id, tenant_id, event_type, payload, status, attempts, processed_at,
                      available_at)
                 VALUES ($1, $2, 'essai.report', '{}', $3, 3, $4::timestamptz,
                         now() - interval '1 day')",
            )
            .bind(id)
            .bind(tenant)
            .bind(statut)
            .bind(traite)
            .execute(&admin)
            .await
            .expect("événement");
            id
        }
    };
    let en_cours = publier("processing", None).await;
    evenements::reporter(pool, en_cours, 600, "analyseur non configuré")
        .await
        .expect("report");
    let (statut, essais, motif, plus_tard): (String, i32, String, bool) = sqlx::query_as(
        "SELECT status, attempts, last_error, available_at > now() + interval '9 minutes'
         FROM outbox_events WHERE id = $1",
    )
    .bind(en_cours)
    .fetch_one(&banc.admin)
    .await
    .expect("événement");
    assert_eq!((statut.as_str(), essais), ("pending", 2));
    assert_eq!(motif, "analyseur non configuré");
    assert!(plus_tard);

    let ancien = publier("done", Some("2020-01-01T00:00:00Z")).await;
    let abandonne = publier("dead", None).await;
    assert!(evenements::purger(pool, 30).await.expect("purge") >= 1);
    let restants: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM outbox_events WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_all(&banc.admin)
            .await
            .expect("restants");
    assert!(!restants.contains(&ancien));
    assert!(restants.contains(&abandonne) && restants.contains(&en_cours));
}
