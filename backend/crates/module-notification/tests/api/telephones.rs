//! D'une notification déposée au message reçu par le téléphone, avec les vraies
//! passerelles et de faux serveurs de Firebase et d'Apple.

use std::io::Write;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use kernel::TenantId;
use module_notification::envoi::{Envois, abandonner, traiter};
use module_notification::evenements::{self, Evenement, Issue};
use module_notification::push::{self, Passerelles};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use socle::notifier::Notification;
use uuid::Uuid;

use crate::faux_fournisseurs::{FauxServeur, apple, firebase, refus_firebase};
use crate::{banc, deposer, evenements_du_banc, inscrire, jeton_android, jeton_iphone};

/// Les deux fournisseurs, derrière un seul faux serveur.
struct Fournisseurs {
    serveur: FauxServeur,
    passerelles: Passerelles,
}

impl Fournisseurs {
    async fn demarrer() -> Self {
        let serveur = FauxServeur::demarrer().await;
        let passerelles: Passerelles = vec![
            Arc::new(firebase(&serveur)),
            Arc::new(apple(&serveur, &serveur).0),
        ];
        Self {
            serveur,
            passerelles,
        }
    }

    fn envois(&self, banc: &Banc) -> Envois {
        Envois {
            db: banc.etat.tenant_db.clone(),
            courrier: None,
            telephones: self.passerelles.clone(),
            url_web: None,
        }
    }

    /// Messages reçus par le téléphone qui a ce jeton.
    fn recus(&self, jeton: &str) -> usize {
        let envois = self.serveur.envois();
        let vise = |recue: &&crate::faux_fournisseurs::Recue| {
            recue.chemin.ends_with(jeton) || recue.corps.contains(jeton)
        };
        envois.iter().filter(vise).count()
    }
}

async fn android(banc: &Banc, compte: &Compte) -> String {
    let jeton = jeton_android();
    let saisie = json!({ "platform": "android", "token": jeton });
    assert_eq!(inscrire(banc, compte, saisie).await.0, StatusCode::OK);
    jeton
}

async fn iphone(banc: &Banc, compte: &Compte) -> String {
    let jeton = jeton_iphone();
    let saisie = json!({ "platform": "ios", "token": jeton });
    assert_eq!(inscrire(banc, compte, saisie).await.0, StatusCode::OK);
    jeton
}

/// Le même compte, connecté depuis un autre téléphone.
async fn autre_session(banc: &Banc, compte: &Compte) -> Compte {
    let jetons = socle::session::creer_session(
        &banc.etat,
        compte.user_id,
        banc.tenant,
        compte.membership_id,
        None,
        Some("second téléphone"),
    )
    .await
    .unwrap_or_else(|_| panic!("session refusée"));
    Compte {
        jeton: format!("Bearer {}", jetons.access_token),
        ..compte.clone()
    }
}

/// Dernier événement publié pour l'établissement.
async fn dernier(banc: &Banc) -> Evenement {
    evenements_du_banc(banc).await.pop().expect("événement")
}

/// `(état, essais, erreur)` de chaque envoi à ce jeton, ou à un jeton effacé depuis.
async fn envois_du_compte(banc: &Banc, compte: &Compte) -> Vec<(String, i32, Option<String>)> {
    sqlx::query_as(
        "SELECT l.status, l.attempts, l.last_error
         FROM push_deliveries l
         JOIN device_tokens d ON d.tenant_id = l.tenant_id AND d.id = l.device_id
         WHERE d.user_id = $1 ORDER BY d.platform, l.created_at",
    )
    .bind(compte.user_id)
    .fetch_all(&banc.admin)
    .await
    .expect("envois")
}

async fn preference(banc: &Banc, compte: &Compte, type_code: &str, push: bool) {
    let (statut, corps) = banc
        .appeler(
            "PUT",
            "/api/v1/notifications/preferences",
            compte,
            Some(json!({ "items": [{ "notification_type": type_code, "push": push }] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let items = corps["items"].as_array().expect("liste");
    let regle = items.iter().find(|i| i["notification_type"] == type_code);
    assert_eq!(regle.expect("type")["push"], push);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_telephone_recoit_une_fois_un_message_sans_rien_de_personnel() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let un_android = android(&banc, &parent).await;
    let un_iphone = iphone(&banc, &autre_session(&banc, &parent).await).await;

    let mut tx = banc
        .etat
        .tenant_db
        .begin(TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    socle::notifier::notifier(
        &mut tx,
        banc.tenant,
        &[parent.user_id],
        &Notification {
            type_code: "attendance.absence",
            titre: "Aline Kabila absente",
            corps: "Aline Kabila, 45 000 FC, 12/20.",
            lien: Some("/famille/e-1?onglet=presences"),
            donnees: json!({ "student": "Aline Kabila" }),
        },
    )
    .await
    .expect("dépôt");
    tx.commit().await.expect("validation");

    let evenement = dernier(&banc).await;
    for _ in 0..3 {
        assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    }
    assert_eq!(fournisseurs.recus(&un_android), 1);
    assert_eq!(fournisseurs.recus(&un_iphone), 1);
    let sent = ("sent".to_string(), 1, None);
    assert_eq!(envois_du_compte(&banc, &parent).await, [sent.clone(), sent]);
    let identifiant = evenement.payload["notification_id"].clone();
    for recue in fournisseurs.serveur.envois() {
        for intime in ["Aline", "Kabila", "45 000", "12/20", "École du banc"] {
            assert!(!recue.corps.contains(intime), "{intime} : {}", recue.corps);
        }
        let corps = recue.json();
        let (titre, donnees) = match corps.get("aps") {
            Some(aps) => (aps["alert"].clone(), corps.clone()),
            None => (
                corps["message"]["notification"].clone(),
                corps["message"]["data"].clone(),
            ),
        };
        assert_eq!(titre, json!({ "title": "Absence signalée" }));
        assert_eq!(donnees["notification_id"], identifiant);
        assert_eq!(donnees["link"], "/famille/e-1?onglet=presences");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_preference_coupee_ne_fait_sonner_aucun_telephone() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let jeton = android(&banc, &parent).await;
    preference(&banc, &parent, "reportcard.published", false).await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    assert_eq!(
        traiter(&envois, &dernier(&banc).await).await,
        Ok(Issue::Termine)
    );
    assert_eq!(fournisseurs.recus(&jeton), 0);
    // Les autres types sonnent toujours, et le type coupé dès qu'il est rétabli.
    deposer(&banc, &[parent.user_id], "payment.recorded", "Paiement").await;
    assert_eq!(
        traiter(&envois, &dernier(&banc).await).await,
        Ok(Issue::Termine)
    );
    assert_eq!(fournisseurs.recus(&jeton), 1);
    preference(&banc, &parent, "reportcard.published", true).await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    assert_eq!(
        traiter(&envois, &dernier(&banc).await).await,
        Ok(Issue::Termine)
    );
    assert_eq!(fournisseurs.recus(&jeton), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_jeton_refuse_est_desactive_sans_toucher_les_autres_telephones() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let desinstalle = android(&banc, &parent).await;
    let en_service = android(&banc, &autre_session(&banc, &parent).await).await;
    let remplace = iphone(&banc, &autre_session(&banc, &parent).await).await;
    fournisseurs.serveur.prevoir(
        &desinstalle,
        404,
        refus_firebase(404, "UNREGISTERED", None),
        usize::MAX,
    );
    fournisseurs
        .serveur
        .prevoir(&remplace, 410, r#"{"reason":"Unregistered"}"#, usize::MAX);
    for _ in 0..2 {
        deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
        assert_eq!(
            traiter(&envois, &dernier(&banc).await).await,
            Ok(Issue::Termine),
            "un jeton refusé ne se reprend pas"
        );
    }
    assert_eq!(fournisseurs.recus(&desinstalle), 1);
    assert_eq!(fournisseurs.recus(&remplace), 1);
    assert_eq!(fournisseurs.recus(&en_service), 2);
    let etats: Vec<(bool, Option<String>, bool)> = sqlx::query_as(
        "SELECT disabled_at IS NULL, disabled_reason, token IS NOT NULL
         FROM device_tokens WHERE user_id = $1 ORDER BY id",
    )
    .bind(parent.user_id)
    .fetch_all(&banc.admin)
    .await
    .expect("téléphones");
    let rejected = (false, Some("rejected".to_string()), false);
    assert_eq!(etats, [rejected.clone(), (true, None, true), rejected]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_panne_se_reprend_plus_tard_sans_doubler_ce_qui_est_parti() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let un_android = android(&banc, &parent).await;
    let un_iphone = iphone(&banc, &autre_session(&banc, &parent).await).await;
    fournisseurs.serveur.prevoir(
        &un_android,
        503,
        refus_firebase(503, "UNAVAILABLE", None),
        1,
    );
    fournisseurs.serveur.prevoir(
        &un_android,
        429,
        refus_firebase(429, "QUOTA_EXCEEDED", None),
        1,
    );
    deposer(&banc, &[parent.user_id], "invoice.issued", "Facture").await;
    let evenement = dernier(&banc).await;
    let pool = banc.etat.pool();
    for motif in [
        "refus de Firebase (503, UNAVAILABLE)",
        "refus de Firebase (429, QUOTA_EXCEEDED)",
    ] {
        let erreur = traiter(&envois, &evenement).await.expect_err("panne");
        assert_eq!(erreur, motif);
        // La file remet l'événement à plus tard.
        evenements::terminer(pool, evenement.id, Some(&erreur))
            .await
            .expect("clôture");
        let (statut, plus_tard): (String, bool) =
            sqlx::query_as("SELECT status, available_at > now() FROM outbox_events WHERE id = $1")
                .bind(evenement.id)
                .fetch_one(&banc.admin)
                .await
                .expect("événement");
        assert_eq!((statut.as_str(), plus_tard), ("pending", true));
    }
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    assert_eq!(fournisseurs.recus(&un_android), 3, "deux pannes, un succès");
    assert_eq!(
        fournisseurs.recus(&un_iphone),
        1,
        "déjà prévenu : rien de plus"
    );
    assert_eq!(
        envois_du_compte(&banc, &parent).await,
        [("sent".to_string(), 3, None), ("sent".to_string(), 1, None)]
    );
}

/// Firebase peut changer le jeton d'un téléphone entre deux essais : c'est toujours le
/// même téléphone, il ne reçoit pas le message une seconde fois.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_jeton_renouvele_entre_deux_essais_ne_double_pas_le_message() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let ancien = android(&banc, &parent).await;
    let en_panne = iphone(&banc, &autre_session(&banc, &parent).await).await;
    fournisseurs.serveur.prevoir(&en_panne, 503, "", 1);
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let evenement = dernier(&banc).await;
    traiter(&envois, &evenement).await.expect_err("panne");
    let nouveau = android(&banc, &parent).await;
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    let recus = [&ancien, &nouveau, &en_panne].map(|jeton| fournisseurs.recus(jeton));
    assert_eq!(recus, [1, 0, 2]);
    // Le message suivant lui parvient bien, avec son nouveau jeton.
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    assert_eq!(
        traiter(&envois, &dernier(&banc).await).await,
        Ok(Issue::Termine)
    );
    assert_eq!(fournisseurs.recus(&nouveau), 1);
}

/// « Trop de messages » vise un téléphone, pas le fournisseur : les autres sont
/// prévenus tout de suite, même si celui-là ne se libère jamais.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_telephone_sature_ne_retient_pas_les_autres() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let mut jetons = Vec::new();
    for _ in 0..2 {
        jetons.push(android(&banc, &autre_session(&banc, &parent).await).await);
        jetons.push(iphone(&banc, &autre_session(&banc, &parent).await).await);
    }
    // Les derniers inscrits passent les premiers.
    fournisseurs.serveur.prevoir(
        &jetons[2],
        429,
        refus_firebase(429, "QUOTA_EXCEEDED", None),
        usize::MAX,
    );
    fournisseurs.serveur.prevoir(
        &jetons[3],
        429,
        r#"{"reason":"TooManyRequests"}"#,
        usize::MAX,
    );
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let evenement = dernier(&banc).await;
    for essai in 1..=2 {
        traiter(&envois, &evenement).await.expect_err("à reprendre");
        let recus: Vec<usize> = jetons.iter().map(|j| fournisseurs.recus(j)).collect();
        assert_eq!(recus, [1, 1, essai, essai]);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_panne_sans_fin_est_abandonnee_sans_retirer_le_telephone() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let jeton = android(&banc, &parent).await;
    fournisseurs.serveur.prevoir(&jeton, 500, "", 1);
    deposer(&banc, &[parent.user_id], "invoice.issued", "Facture").await;
    let evenement = dernier(&banc).await;
    let motif = traiter(&envois, &evenement).await.expect_err("panne");
    abandonner(&envois, &evenement, &motif)
        .await
        .expect("abandon");
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    assert_eq!(fournisseurs.recus(&jeton), 1);
    assert_eq!(
        envois_du_compte(&banc, &parent).await,
        [(
            "failed".to_string(),
            1,
            Some("refus de Firebase (500, sans motif)".to_string())
        )]
    );
    deposer(&banc, &[parent.user_id], "invoice.issued", "Facture").await;
    assert_eq!(
        traiter(&envois, &dernier(&banc).await).await,
        Ok(Issue::Termine)
    );
    assert_eq!(fournisseurs.recus(&jeton), 2, "le téléphone sert toujours");
}

/// Le message part au compte et à l'école de la session du téléphone, jamais ailleurs.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_ecoles_ne_se_croisent_jamais_sur_un_telephone() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let jeton = android(&banc, &parent).await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let ici = dernier(&banc).await;

    let (autre_ecole, etranger) = banc.autre_etablissement().await;
    let mut forge = ici.clone();
    forge.tenant_id = autre_ecole;
    assert_eq!(traiter(&envois, &forge).await, Ok(Issue::Termine));
    assert_eq!(fournisseurs.recus(&jeton), 0, "événement forgé");

    // Le téléphone passe à un compte de l'autre école avant l'envoi.
    let saisie = json!({ "platform": "android", "token": jeton });
    inscrire(&banc, &etranger, saisie).await;
    assert_eq!(traiter(&envois, &ici).await, Ok(Issue::Termine));
    assert_eq!(
        fournisseurs.recus(&jeton),
        0,
        "il a quitté la première école"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_session_fermee_ou_echue_et_un_membre_retire_ne_recoivent_plus_rien() {
    for cas in ["fermée", "échue", "membre", "compte", "lue"] {
        let banc = banc().await;
        let parent = banc.compte("PARENT").await;
        let fournisseurs = Fournisseurs::demarrer().await;
        let envois = fournisseurs.envois(&banc);
        let jeton = android(&banc, &parent).await;
        deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
        let sql = match cas {
            "échue" => {
                "UPDATE sessions SET created_at = now() - interval '31 days',
                        refresh_expires_at = now() - interval '1 day',
                        expires_at = now() - interval '1 day' WHERE user_id = $1"
            }
            "membre" => "UPDATE tenant_memberships SET status = 'suspended' WHERE user_id = $1",
            "compte" => "UPDATE users SET status = 'disabled' WHERE id = $1",
            _ => "SELECT $1::uuid",
        };
        sqlx::query(sql)
            .bind(parent.user_id)
            .execute(&banc.admin)
            .await
            .unwrap_or_else(|erreur| panic!("{cas} : {erreur}"));
        match cas {
            "fermée" => {
                banc.appeler_brut("POST", "/api/v1/auth/logout", Some(&parent), None, &[])
                    .await;
            }
            "lue" => {
                banc.appeler("POST", "/api/v1/notifications/read-all", &parent, None)
                    .await;
            }
            _ => {}
        }
        assert_eq!(
            traiter(&envois, &dernier(&banc).await).await,
            Ok(Issue::Termine),
            "{cas}"
        );
        assert_eq!(fournisseurs.recus(&jeton), 0, "{cas}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_fournisseur_rien_ne_part_et_rien_n_est_note() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    android(&banc, &parent).await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let envois = Envois {
        db: banc.etat.tenant_db.clone(),
        courrier: None,
        telephones: Vec::new(),
        url_web: None,
    };
    assert_eq!(
        traiter(&envois, &dernier(&banc).await).await,
        Ok(Issue::Termine)
    );
    assert!(envois_du_compte(&banc, &parent).await.is_empty());
}

async fn lire(banc: &Banc, compte: &Compte, id: &str) -> (StatusCode, Value) {
    banc.appeler("GET", &format!("/api/v1/notifications/{id}"), compte, None)
        .await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_notification_ne_s_ouvre_que_pour_son_destinataire_dans_son_ecole() {
    let banc = banc().await;
    let (parent, voisin) = (banc.compte("PARENT").await, banc.compte("PARENT").await);
    let (autre_ecole, etranger) = banc.autre_etablissement().await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let evenement = dernier(&banc).await;
    let id = evenement.payload["notification_id"].as_str().expect("id");

    let (statut, corps) = lire(&banc, &parent, id).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(
        (&corps["id"], &corps["title"], &corps["link"]),
        (&json!(id), &json!("Bulletin"), &json!("/famille"))
    );
    assert!(
        corps["read_at"].is_null(),
        "lire n'est pas marquer comme lu"
    );
    for intrus in [&voisin, &banc.directeur, &etranger] {
        let (statut, corps) = lire(&banc, intrus, id).await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::NOT_FOUND, &json!("NOT_FOUND"))
        );
    }

    // La même personne, connectée dans son autre école : on lui dit laquelle ouvrir.
    let membre = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', false, now())",
    )
    .bind(membre)
    .bind(autre_ecole)
    .bind(parent.user_id)
    .execute(&banc.admin)
    .await
    .expect("seconde appartenance");
    let jetons = socle::session::creer_session(
        &banc.etat,
        parent.user_id,
        autre_ecole,
        membre,
        None,
        Some("test"),
    )
    .await
    .unwrap_or_else(|_| panic!("session refusée"));
    let ailleurs = Compte {
        membership_id: membre,
        jeton: format!("Bearer {}", jetons.access_token),
        ..parent.clone()
    };
    let (statut, corps) = lire(&banc, &ailleurs, id).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("NOTIFICATION_OTHER_SCHOOL"))
    );
    assert_eq!(
        corps["data"],
        json!({ "tenant_id": banc.tenant, "tenant_name": "École du banc" })
    );
    // Membre retiré de la première école : la notification n'existe plus pour lui.
    sqlx::query("UPDATE tenant_memberships SET status = 'suspended' WHERE id = $1")
        .bind(parent.membership_id)
        .execute(&banc.admin)
        .await
        .expect("suspension");
    assert_eq!(lire(&banc, &ailleurs, id).await.0, StatusCode::NOT_FOUND);
}

async fn mesure(banc: &Banc, plateforme: &str) -> push::Mesure {
    let mesures = push::mesures(banc.etat.pool()).await.expect("mesures");
    assert_eq!(
        mesures.len(),
        2,
        "une ligne par plateforme, et rien d'autre"
    );
    let mesure = mesures.into_iter().find(|m| m.platform == plateforme);
    mesure.expect("plateforme")
}

/// Les mesures couvrent toutes les écoles : les autres tests en ajoutent aussi, d'où
/// des minimums.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn envois_refus_retraits_et_ouvertures_se_comptent_par_plateforme() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let avant = mesure(&banc, "ios").await;
    iphone(&banc, &parent).await;
    let refuse = iphone(&banc, &autre_session(&banc, &parent).await).await;
    fournisseurs
        .serveur
        .prevoir(&refuse, 400, r#"{"reason":"BadDeviceToken"}"#, 1);
    let ouvertures = async || -> i64 {
        sqlx::query_scalar("SELECT count(opened_at) FROM push_deliveries WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_one(&banc.admin)
            .await
            .expect("ouvertures")
    };
    let marquer = async |id: &str, suite: &str| {
        let chemin = format!("/api/v1/notifications/{id}/read{suite}");
        let (statut, _) = banc.appeler("POST", &chemin, &parent, None).await;
        assert_eq!(statut, StatusCode::OK, "{chemin}");
    };

    // Rien n'est encore parti : une ouverture annoncée ne compte pas.
    deposer(&banc, &[parent.user_id], "timetable.published", "Horaire").await;
    let jamais_parti = dernier(&banc).await;
    let id = jamais_parti.payload["notification_id"]
        .as_str()
        .expect("id");
    marquer(id, "?source=push").await;
    assert_eq!(ouvertures().await, 0);

    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let parti = dernier(&banc).await;
    assert_eq!(traiter(&envois, &parti).await, Ok(Issue::Termine));
    let id = parti.payload["notification_id"].as_str().expect("id");
    marquer(id, "").await;
    assert_eq!(ouvertures().await, 0, "lue depuis l'application");
    for _ in 0..2 {
        marquer(id, "?source=push").await;
    }
    assert_eq!(ouvertures().await, 1, "comptée une seule fois");

    let apres = mesure(&banc, "ios").await;
    assert!(apres.sent > avant.sent, "{avant:?} {apres:?}");
    assert!(apres.refused > avant.refused, "{avant:?} {apres:?}");
    assert!(apres.disabled > avant.disabled, "{avant:?} {apres:?}");
    assert!(apres.opened > avant.opened, "{avant:?} {apres:?}");
    // Des nombres seulement : ni école, ni compte, ni jeton.
    let colonnes: Vec<String> = sqlx::query_scalar(
        "SELECT unnest(proargnames) FROM pg_proc WHERE proname = 'push_mesures'",
    )
    .fetch_all(&banc.admin)
    .await
    .expect("colonnes");
    assert_eq!(
        colonnes,
        ["platform", "sent", "refused", "disabled", "opened"]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ouverture_se_compte_sur_le_telephone_qui_l_a_faite() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let avec_iphone = autre_session(&banc, &parent).await;
    let fournisseurs = Fournisseurs::demarrer().await;
    iphone(&banc, &avec_iphone).await;
    // Inscrit en dernier, donc prévenu en premier.
    android(&banc, &parent).await;
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let evenement = dernier(&banc).await;
    assert_eq!(
        traiter(&fournisseurs.envois(&banc), &evenement).await,
        Ok(Issue::Termine)
    );
    let id = evenement.payload["notification_id"].as_str().expect("id");
    let chemin = format!("/api/v1/notifications/{id}/read?source=push");
    let ouvert_sur = async || -> Vec<String> {
        sqlx::query_scalar(
            "SELECT d.platform FROM push_deliveries l
             JOIN device_tokens d ON d.tenant_id = l.tenant_id AND d.id = l.device_id
             WHERE l.tenant_id = $1 AND l.opened_at IS NOT NULL ORDER BY d.platform",
        )
        .bind(banc.tenant)
        .fetch_all(&banc.admin)
        .await
        .expect("ouvertures")
    };
    for _ in 0..2 {
        banc.appeler("POST", &chemin, &avec_iphone, None).await;
        assert_eq!(ouvert_sur().await, ["ios"]);
    }
    banc.appeler("POST", &chemin, &parent, None).await;
    assert_eq!(ouvert_sur().await, ["android", "ios"]);
}

#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<u8>>>);

impl Write for Journal {
    fn write(&mut self, texte: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("verrou").extend_from_slice(texte);
        Ok(texte.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Journaux au niveau le plus bavard, audit, erreurs gardées en base : le jeton d'un
/// téléphone n'est nulle part ailleurs que dans sa ligne, et n'y reste pas.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn aucun_jeton_n_apparait_dans_les_journaux_l_audit_ou_les_erreurs() {
    let journal = Journal::default();
    let ecrire = journal.clone();
    let abonne = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || ecrire.clone())
        .finish();
    // Avec un seul abonné, `tracing` n'interroge que celui du fil courant : un événement
    // émis d'abord par un autre test serait ignoré ici aussi. Un second abonné l'oblige à
    // les consulter tous.
    let _second = tracing::Dispatch::new(tracing_subscriber::registry());
    // Un seul fil par test : tout ce qui suit écrit dans ce journal.
    let _garde = tracing::subscriber::set_default(abonne);

    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let fournisseurs = Fournisseurs::demarrer().await;
    let envois = fournisseurs.envois(&banc);
    let un_android = android(&banc, &parent).await;
    let un_iphone = iphone(&banc, &autre_session(&banc, &parent).await).await;
    let bavard = |jeton: &str| {
        json!({ "reason": jeton, "error": { "message": jeton, "status": jeton,
                "details": [{ "errorCode": jeton }] } })
        .to_string()
    };
    for jeton in [&un_android, &un_iphone] {
        fournisseurs.serveur.prevoir(jeton, 503, bavard(jeton), 1);
    }
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    let evenement = dernier(&banc).await;
    let motif = traiter(&envois, &evenement).await.expect_err("panne");
    assert_eq!(traiter(&envois, &evenement).await, Ok(Issue::Termine));
    fournisseurs
        .serveur
        .prevoir(&un_iphone, 410, bavard(&un_iphone), 1);
    deposer(&banc, &[parent.user_id], "reportcard.published", "Bulletin").await;
    assert_eq!(
        traiter(&envois, &dernier(&banc).await).await,
        Ok(Issue::Termine)
    );
    let refusee = json!({ "platform": "ios", "token": un_android });
    let (_, refus) = inscrire(&banc, &parent, refusee).await;

    let texte = String::from_utf8_lossy(&journal.0.lock().expect("verrou")).to_string();
    for attendu in [
        "telephone_prevenu",
        "telephone_desactive",
        "telephone_non_prevenu",
    ] {
        assert!(texte.contains(attendu), "journal incomplet : {attendu}");
    }
    let traces: String = sqlx::query_scalar(
        "SELECT concat(
            (SELECT string_agg(a::text, ' ') FROM audit_events a WHERE a.tenant_id = $1),
            (SELECT string_agg(l::text, ' ') FROM push_deliveries l WHERE l.tenant_id = $1),
            (SELECT string_agg(o::text, ' ') FROM outbox_events o WHERE o.tenant_id = $1))",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("traces");
    assert!(traces.contains("notification.device_registered"));
    for (nom, texte) in [
        ("journal", &texte),
        ("base", &traces),
        ("erreur", &motif),
        ("réponse", &refus.to_string()),
    ] {
        for secret in [un_android.as_str(), &un_iphone, "acces-essai-1"] {
            assert!(!texte.contains(secret), "un secret paraît : {nom}");
        }
    }
}
