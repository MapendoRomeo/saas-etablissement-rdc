//! Notifications de sécurité et de droits adressées au titulaire d'un compte
//! (US-16-02).

use axum::Router;
use axum::http::StatusCode;
use iam::{MFA_TOTP_PERIOD_SECONDS, generer_code_totp, hash_password};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};

const MOT_DE_PASSE: &str = "MotDePasseAlerte2026";
const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64) AppleWebKit/537.36 Chrome/131.0 Safari";
const CHROME_SUIVANT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64) AppleWebKit/537.36 Chrome/132.0 Safari";
const TELEPHONE: &str = "SaasEtablissement/1.0 (Android 14)";
const SECURITE: &str = "account.security";
const DROITS: &str = "account.roles_changed";

async fn banc() -> Banc {
    Banc::nouveau(Router::new()).await
}

/// Compte dont le mot de passe est connu et qui n'a jamais ouvert de session.
async fn compte_avec_mot_de_passe(banc: &Banc) -> Compte {
    let compte = banc.compte("ENSEIGNANT").await;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(compte.user_id)
        .bind(hash_password(MOT_DE_PASSE).expect("mot de passe"))
        .execute(&banc.admin)
        .await
        .expect("mot de passe");
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(compte.user_id)
        .execute(&banc.admin)
        .await
        .expect("sessions effacées");
    compte
}

async fn poster(banc: &Banc, chemin: &str, corps: Value, agent: &str) -> Value {
    let (statut, _, octets) = banc
        .appeler_brut("POST", chemin, None, Some(corps), &[("User-Agent", agent)])
        .await;
    assert_eq!(
        statut,
        StatusCode::OK,
        "{chemin} : {}",
        String::from_utf8_lossy(&octets)
    );
    serde_json::from_slice(&octets).expect("corps JSON")
}

async fn se_connecter(banc: &Banc, compte: &Compte, agent: &str) -> Value {
    let corps = json!({ "email": compte.email, "password": MOT_DE_PASSE });
    poster(banc, "/api/v1/auth/login", corps, agent).await
}

/// Ajoute le compte à un autre établissement et renvoie celui-ci.
async fn second_etablissement(banc: &Banc, compte: &Compte, statut: &str) -> Uuid {
    let (autre, _) = banc.autre_etablissement().await;
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES ($1, $2, $3, 'active', false, now())",
    )
    .bind(Uuid::now_v7())
    .bind(autre)
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("appartenance");
    sqlx::query("UPDATE tenants SET status = $2 WHERE id = $1")
        .bind(autre)
        .bind(statut)
        .execute(&banc.admin)
        .await
        .expect("statut");
    autre
}

async fn recues_dans(banc: &Banc, etablissement: Uuid, compte: &Compte) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM notifications
         WHERE tenant_id = $1 AND recipient_user_id = $2 AND notification_type = $3",
    )
    .bind(etablissement)
    .bind(compte.user_id)
    .bind(SECURITE)
    .fetch_one(&banc.admin)
    .await
    .expect("lecture des notifications")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_connexion_depuis_un_appareil_jamais_vu_est_signalee_une_fois() {
    let banc = banc().await;
    let compte = compte_avec_mot_de_passe(&banc).await;
    se_connecter(&banc, &compte, CHROME).await;
    se_connecter(&banc, &compte, CHROME_SUIVANT).await;
    assert!(
        banc.notifications(&compte, SECURITE).await.is_empty(),
        "ni la première connexion, ni une mise à jour du navigateur"
    );

    se_connecter(&banc, &compte, TELEPHONE).await;
    se_connecter(&banc, &compte, TELEPHONE).await;
    let recues = banc.notifications(&compte, SECURITE).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    let (texte, lien, donnees) = &recues[0];
    assert!(texte.contains("Application · Android"), "{texte}");
    assert_eq!(lien.as_deref(), Some("/compte/sessions"));
    assert_eq!(donnees, &json!({ "event": "new_device" }));
    assert!(
        banc.notifications(&banc.directeur, SECURITE)
            .await
            .is_empty(),
        "seul le titulaire est prévenu"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_appareil_est_signale_dans_l_etablissement_ouvert() {
    let banc = banc().await;
    let compte = compte_avec_mot_de_passe(&banc).await;
    let autre = second_etablissement(&banc, &compte, "active").await;
    for agent in [CHROME, TELEPHONE] {
        let reponse = se_connecter(&banc, &compte, agent).await;
        assert_eq!(reponse["selection_required"], true);
        let choix = json!({
            "selection_ticket": reponse["selection_ticket"], "tenant_id": autre,
        });
        poster(&banc, "/api/v1/auth/select-tenant", choix, agent).await;
    }
    assert_eq!(recues_dans(&banc, autre, &compte).await, 1);
    assert_eq!(recues_dans(&banc, banc.tenant, &compte).await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_mot_de_passe_reinitialise_est_signale_dans_chaque_etablissement_actif() {
    let banc = banc().await;
    let compte = compte_avec_mot_de_passe(&banc).await;
    let actif = second_etablissement(&banc, &compte, "active").await;
    let suspendu = second_etablissement(&banc, &compte, "suspended").await;
    let (statut, ..) = banc
        .appeler_brut(
            "POST",
            "/api/v1/auth/request-password-reset",
            None,
            Some(json!({ "email": compte.email })),
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::ACCEPTED);
    assert!(
        banc.notifications(&compte, SECURITE).await.is_empty(),
        "une simple demande ne change rien"
    );
    let courriel = banc.emails.attendre(1).await.remove(0).corps_texte;
    let jeton: String = courriel
        .split("token=")
        .nth(1)
        .expect("lien")
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    let nouveau = "NouveauMotDePasse2026";
    let corps = json!({ "token": jeton, "password": nouveau });
    poster(&banc, "/api/v1/auth/reset-password", corps, CHROME).await;

    let recues = banc.notifications(&compte, SECURITE).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    let (texte, _, donnees) = &recues[0];
    assert!(texte.starts_with("Mot de passe modifié"), "{texte}");
    assert!(!texte.contains(&jeton) && !texte.contains(&compte.email));
    assert_eq!(donnees, &json!({ "event": "password_changed" }));
    assert_eq!(recues_dans(&banc, actif, &compte).await, 1);
    assert_eq!(recues_dans(&banc, suspendu, &compte).await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_double_authentification_activee_est_signalee() {
    let banc = banc().await;
    let compte = banc.compte("ENSEIGNANT").await;
    let confirmee = banc.confirmation(&compte);
    let entete = [("X-Step-Up-Token", confirmee.as_str())];
    let (_, enrolement) = banc
        .appeler_avec(
            "POST",
            "/api/v1/auth/mfa/enroll",
            &compte,
            Some(json!({})),
            &entete,
        )
        .await;
    let cle = enrolement["manual_key"].as_str().expect("clé");
    let confirmer = async |code: &str| {
        banc.appeler_avec(
            "POST",
            "/api/v1/auth/mfa/confirm",
            &compte,
            Some(json!({ "code": code })),
            &entete,
        )
        .await
        .0
    };
    assert_eq!(confirmer("abc").await, StatusCode::UNAUTHORIZED);
    assert!(banc.notifications(&compte, SECURITE).await.is_empty());
    let pas = crate::session::maintenant_unix().div_euclid(MFA_TOTP_PERIOD_SECONDS);
    let code = generer_code_totp(cle, pas).expect("code TOTP");
    assert_eq!(confirmer(&code).await, StatusCode::OK);
    let recues = banc.notifications(&compte, SECURITE).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    assert_eq!(recues[0].2, json!({ "event": "mfa_enabled" }));
    assert!(!recues[0].0.contains(cle) && !recues[0].0.contains(&code));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_attribue_ou_retire_previent_le_membre_et_lui_seul() {
    let banc = banc().await;
    let (membre, collegue) = (
        banc.compte("ENSEIGNANT").await,
        banc.compte("COMPTABLE").await,
    );
    let roles = |compte: &Compte| format!("/api/v1/users/{}/roles", compte.user_id);
    let (statut, corps) = banc
        .appeler(
            "POST",
            &roles(&membre),
            &banc.directeur,
            Some(json!({
                "role_code": "SURVEILLANT", "scopes": [{ "type": "school", "id": null }],
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let attribution = corps["assignment"]["id"].as_str().expect("attribution");
    let nom = corps["assignment"]["role_name"].as_str().expect("nom");
    let recues = banc.notifications(&membre, DROITS).await;
    assert_eq!(recues.len(), 1, "{recues:?}");
    assert!(
        recues[0]
            .0
            .ends_with(&format!("Le rôle « {nom} » vous a été attribué.")),
        "{}",
        recues[0].0
    );

    let retrait = format!("{}/{attribution}", roles(&membre));
    let (statut, _) = banc
        .appeler("DELETE", &retrait, &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let (statut, _) = banc
        .appeler("DELETE", &retrait, &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "un retrait rejoué échoue");
    let recues = banc.notifications(&membre, DROITS).await;
    assert_eq!(recues.len(), 2, "{recues:?}");
    assert!(recues[1].0.contains("vous a été retiré"), "{}", recues[1].0);
    assert!(banc.notifications(&collegue, DROITS).await.is_empty());

    // L'auteur sait ce qu'il vient de faire.
    let confirmee = banc.confirmation(&banc.directeur);
    let (statut, corps) = banc
        .appeler_avec(
            "POST",
            &roles(&banc.directeur),
            &banc.directeur,
            Some(json!({ "role_code": "DIRECTEUR" })),
            &[("X-Step-Up-Token", &confirmee)],
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert!(banc.notifications(&banc.directeur, DROITS).await.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_personnalise_modifie_previent_ceux_qui_le_portent() {
    let banc = banc().await;
    let (porteur, autre) = (
        banc.compte("ENSEIGNANT").await,
        banc.compte("ENSEIGNANT").await,
    );
    let saisie = |nom: &str, permissions: &[&str]| {
        json!({
            "code": "ACCUEIL", "name": nom, "description": "Accueil des familles.",
            "permissions": permissions, "scopes": [],
        })
    };
    let appeler = async |methode: &str, suite: &str, corps: Option<Value>| {
        let chemin = format!("/api/v1/roles/custom{suite}");
        let jeton = Some(banc.directeur.jeton.as_str());
        let corps =
            crate::test_support::avec_version_lue(&banc.app, methode, &chemin, jeton, corps).await;
        let (statut, corps) = banc.appeler(methode, &chemin, &banc.directeur, corps).await;
        assert!(statut.is_success(), "{methode} {chemin} : {statut} {corps}");
        corps
    };
    let role = appeler("POST", "", Some(saisie("Accueil", &["student.read"]))).await;
    let id = role["role"]["id"].as_str().expect("rôle").to_string();
    let (statut, corps) = banc
        .appeler(
            "POST",
            &format!("/api/v1/users/{}/roles", porteur.user_id),
            &banc.directeur,
            Some(json!({ "custom_role_id": id })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let textes = async || {
        banc.notifications(&porteur, DROITS)
            .await
            .into_iter()
            .map(|(texte, ..)| texte)
            .collect::<Vec<_>>()
    };
    assert_eq!(textes().await.len(), 1, "attribution");

    // Un nouveau libellé ne change aucun droit.
    let chemin = format!("/{id}");
    appeler("PUT", &chemin, Some(saisie("Guichet", &["student.read"]))).await;
    assert_eq!(textes().await.len(), 1);
    let droits = ["student.read", "enrollment.read"];
    appeler("PUT", &chemin, Some(saisie("Guichet", &droits))).await;
    // Désactiver deux fois ne prévient qu'une fois.
    appeler("POST", &format!("/{id}/deactivate"), None).await;
    appeler("POST", &format!("/{id}/deactivate"), None).await;
    // Sans effet tant que le rôle est désactivé.
    appeler("PUT", &chemin, Some(saisie("Guichet", &["student.read"]))).await;
    appeler("POST", &format!("/{id}/activate"), None).await;
    appeler("DELETE", &format!("/{id}?confirmer=ACCUEIL"), None).await;
    let recus = textes().await;
    let attendus = [
        "attribué",
        "ont été modifiés",
        "est désactivé",
        "de nouveau actif",
        "est supprimé",
    ];
    assert_eq!(recus.len(), attendus.len(), "{recus:?}");
    for (texte, attendu) in recus.iter().zip(attendus) {
        assert!(texte.contains(attendu), "{texte} / {attendu}");
    }
    assert!(banc.notifications(&autre, DROITS).await.is_empty());
}
