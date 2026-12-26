//! Inscription des téléphones : un jeton, un compte, une école, une session.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use crate::{banc, inscrire, jeton_android, jeton_iphone};

/// `(établissement, compte, actif, raison du retrait)` de chaque ligne d'un jeton,
/// toutes écoles confondues.
async fn lignes_du_jeton(banc: &Banc, jeton: &str) -> Vec<(Uuid, Uuid, bool, Option<String>)> {
    sqlx::query_as(
        "SELECT tenant_id, user_id, disabled_at IS NULL, disabled_reason FROM device_tokens
         WHERE token_hash = encode(sha256(convert_to($1, 'UTF8')), 'hex') ORDER BY id",
    )
    .bind(jeton)
    .fetch_all(&banc.admin)
    .await
    .expect("inscriptions")
}

/// Jetons encore gardés par la base pour ce compte.
async fn jetons_gardes(banc: &Banc, compte: &Compte) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT token FROM device_tokens WHERE user_id = $1 AND token IS NOT NULL ORDER BY id",
    )
    .bind(compte.user_id)
    .fetch_all(&banc.admin)
    .await
    .expect("jetons")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_telephone_s_inscrit_avec_son_compte_son_ecole_et_sa_session() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let jeton = jeton_iphone();
    let (statut, corps) = inscrire(
        &banc,
        &parent,
        json!({
            "platform": "ios", "token": jeton, "device_name": "iPhone", "environment": "sandbox",
        }),
    )
    .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let mut champs: Vec<&String> = corps.as_object().expect("objet").keys().collect();
    champs.sort();
    assert_eq!(champs, ["device_name", "id", "platform", "registered_at"]);
    assert_eq!(
        (&corps["platform"], &corps["device_name"]),
        (&json!("ios"), &json!("iPhone"))
    );
    assert!(
        !corps.to_string().contains(&jeton),
        "le jeton ne revient pas"
    );

    let (ecole, compte, session, environnement): (Uuid, Uuid, Uuid, String) = sqlx::query_as(
        "SELECT d.tenant_id, d.user_id, s.user_id, d.environment
         FROM device_tokens d JOIN sessions s ON s.id = d.session_id WHERE d.id = $1::uuid",
    )
    .bind(corps["id"].as_str())
    .fetch_one(&banc.admin)
    .await
    .expect("inscription liée à une session");
    assert_eq!(
        (ecole, compte, session, environnement.as_str()),
        (banc.tenant, parent.user_id, parent.user_id, "sandbox")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_jeton_reinscrit_est_mis_a_jour_jamais_double() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let jeton = jeton_android();
    let saisie =
        |nom: Option<&str>| json!({ "platform": "android", "token": jeton, "device_name": nom });
    let (_, premiere) = inscrire(&banc, &parent, saisie(Some("Tecno"))).await;
    let (statut, seconde) = inscrire(&banc, &parent, saisie(None)).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(seconde["id"], premiere["id"]);
    assert_eq!(
        seconde["device_name"], "Tecno",
        "un nom absent ne l'efface pas"
    );
    let (_, renomme) = inscrire(&banc, &parent, saisie(Some("Itel"))).await;
    assert_eq!(renomme["device_name"], "Itel");
    assert_eq!(lignes_du_jeton(&banc, &jeton).await.len(), 1);
    assert_eq!(
        banc.audits("notification.device_registered").await,
        1,
        "une réinscription sans changement ne remplit pas le journal"
    );

    // Un nouveau jeton dans la même session est celui du même téléphone.
    let nouveau = jeton_android();
    let (_, renouvele) = inscrire(
        &banc,
        &parent,
        json!({ "platform": "android", "token": nouveau }),
    )
    .await;
    assert_ne!(renouvele["id"], premiere["id"]);
    assert_eq!(jetons_gardes(&banc, &parent).await, [nouveau]);
    assert_eq!(
        lignes_du_jeton(&banc, &jeton).await[0].3.as_deref(),
        Some("replaced")
    );
}

/// La base refusait cette correction (`sandbox` n'existe que pour iPhone), et le
/// téléphone restait inscrit chez le mauvais fournisseur.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_jeton_inscrit_sous_la_mauvaise_plateforme_se_corrige() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let jeton = jeton_iphone();
    let (_, premiere) = inscrire(
        &banc,
        &parent,
        json!({ "platform": "android", "token": jeton }),
    )
    .await;
    let (statut, corrigee) = inscrire(
        &banc,
        &parent,
        json!({ "platform": "ios", "token": jeton, "environment": "sandbox" }),
    )
    .await;
    assert_eq!(statut, StatusCode::OK, "{corrigee}");
    assert_eq!(
        (&corrigee["id"], &corrigee["platform"]),
        (&premiere["id"], &json!("ios"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_jeton_qui_change_de_compte_ou_d_ecole_quitte_l_ancien() {
    let banc = banc().await;
    let (parent, comptable) = (banc.compte("PARENT").await, banc.compte("COMPTABLE").await);
    let (autre_ecole, etranger) = banc.autre_etablissement().await;
    let jeton = jeton_android();
    let saisie = json!({ "platform": "android", "token": jeton });
    for compte in [&parent, &comptable, &etranger] {
        let (statut, _) = inscrire(&banc, compte, saisie.clone()).await;
        assert_eq!(statut, StatusCode::OK);
    }
    let lignes = lignes_du_jeton(&banc, &jeton).await;
    let moved = Some("moved".to_string());
    assert_eq!(
        lignes,
        [
            (banc.tenant, parent.user_id, false, moved.clone()),
            (banc.tenant, comptable.user_id, false, moved),
            (autre_ecole, etranger.user_id, true, None),
        ]
    );
    assert!(jetons_gardes(&banc, &parent).await.is_empty());

    // De retour chez le premier, la même ligne reprend du service.
    let (_, retour) = inscrire(&banc, &parent, saisie).await;
    let lignes = lignes_du_jeton(&banc, &jeton).await;
    assert_eq!(lignes.len(), 3);
    assert!(lignes[0].2 && !lignes[2].2, "{lignes:?}");
    assert!(retour["id"].is_string());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_session_fermee_emporte_son_telephone_et_efface_le_jeton() {
    let banc = banc().await;
    let (parent, voisin) = (banc.compte("PARENT").await, banc.compte("PARENT").await);
    let (jeton, celui_du_voisin) = (jeton_android(), jeton_android());
    for (compte, jeton) in [(&parent, &jeton), (&voisin, &celui_du_voisin)] {
        inscrire(
            &banc,
            compte,
            json!({ "platform": "android", "token": jeton }),
        )
        .await;
    }
    let (statut, _, _) = banc
        .appeler_brut("POST", "/api/v1/auth/logout", Some(&parent), None, &[])
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let lignes = lignes_du_jeton(&banc, &jeton).await;
    assert_eq!(
        lignes,
        [(
            banc.tenant,
            parent.user_id,
            false,
            Some("session_closed".to_string())
        )]
    );
    assert!(jetons_gardes(&banc, &parent).await.is_empty());
    assert_eq!(jetons_gardes(&banc, &voisin).await, [celui_du_voisin]);

    // Une session fermée n'inscrit plus rien, même si la demande est partie avant.
    let (statut, _) = inscrire(
        &banc,
        &parent,
        json!({ "platform": "android", "token": jeton }),
    )
    .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chacun_retire_ses_telephones_et_pas_ceux_des_autres() {
    let banc = banc().await;
    let (parent, autre_parent) = (banc.compte("PARENT").await, banc.compte("PARENT").await);
    let (_, etranger) = banc.autre_etablissement().await;
    let (_, corps) = inscrire(
        &banc,
        &parent,
        json!({ "platform": "ios", "token": jeton_iphone() }),
    )
    .await;
    let chemin = format!(
        "/api/v1/notifications/devices/{}",
        corps["id"].as_str().expect("identifiant")
    );
    for intrus in [&autre_parent, &banc.directeur, &etranger] {
        let (statut, corps) = banc.appeler("DELETE", &chemin, intrus, None).await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::NOT_FOUND, &json!("NOT_FOUND"))
        );
    }
    assert_eq!(jetons_gardes(&banc, &parent).await.len(), 1);
    for _ in 0..2 {
        let (statut, corps) = banc.appeler("DELETE", &chemin, &parent, None).await;
        assert_eq!((statut, corps), (StatusCode::NO_CONTENT, Value::Null));
    }
    assert!(jetons_gardes(&banc, &parent).await.is_empty());
    assert_eq!(banc.audits("notification.device_removed").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_inscription_invalide_ou_sans_session_est_refusee() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    for saisie in [
        json!({ "platform": "windows", "token": jeton_android() }),
        json!({ "platform": "android" }),
        json!({ "platform": "android", "token": "court" }),
        json!({ "platform": "android", "token": jeton_android(), "environment": "sandbox" }),
        json!({ "platform": "ios", "token": jeton_iphone(), "device_name": "x".repeat(101) }),
        json!({ "platform": "ios", "token": format!("{}/../..", jeton_iphone()) }),
    ] {
        let (statut, corps) = inscrire(&banc, &parent, saisie.clone()).await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{saisie}");
        assert_eq!(corps["code"], "VALIDATION_ERROR", "{saisie}");
    }
    assert!(jetons_gardes(&banc, &parent).await.is_empty());
    for (methode, chemin) in [
        ("POST", "/api/v1/notifications/devices".to_string()),
        (
            "DELETE",
            format!("/api/v1/notifications/devices/{}", Uuid::now_v7()),
        ),
    ] {
        let (statut, _, _) = banc.appeler_brut(methode, &chemin, None, None, &[]).await;
        assert_eq!(statut, StatusCode::UNAUTHORIZED, "{methode} {chemin}");
    }
}
