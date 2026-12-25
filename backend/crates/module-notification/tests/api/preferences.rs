use axum::http::StatusCode;
use module_notification::push::Plateforme;
use module_notification::{Canaux, routes_avec};
use serde_json::{Value, json};
use socle::banc::Banc;

use crate::{banc, deposer};

const CHEMIN: &str = "/api/v1/notifications/preferences";

fn reglage<'a>(corps: &'a Value, code: &str) -> Option<&'a Value> {
    corps["items"]
        .as_array()
        .expect("liste")
        .iter()
        .find(|item| item["notification_type"] == code)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chacun_ne_voit_que_les_types_qui_le_concernent() {
    let banc = banc().await;
    let (parent, comptable) = (banc.compte("PARENT").await, banc.compte("COMPTABLE").await);
    let (statut, corps) = banc.appeler("GET", CHEMIN, &parent, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(reglage(&corps, "reportcard.published").is_some());
    assert!(reglage(&corps, "expense.submitted").is_none());
    assert_eq!(
        corps["channels"],
        json!({ "in_app": true, "email": true, "push": false })
    );
    assert_eq!(corps["push_platforms"], json!([]));
    let securite = reglage(&corps, "account.security").expect("sécurité");
    assert_eq!(securite["mandatory"], true);
    assert_eq!(securite["locked_channels"], json!(["in_app", "email"]));

    let (_, corps) = banc.appeler("GET", CHEMIN, &comptable, None).await;
    assert!(reglage(&corps, "expense.submitted").is_some());
    assert!(reglage(&corps, "reportcard.published").is_none());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_canal_du_telephone_n_est_annonce_que_s_il_est_en_service() {
    let banc = Banc::nouveau(routes_avec(Canaux::nouveau(false, &[Plateforme::Ios]))).await;
    let parent = banc.compte("PARENT").await;
    let (_, corps) = banc.appeler("GET", CHEMIN, &parent, None).await;
    assert_eq!(
        corps["channels"],
        json!({ "in_app": true, "email": false, "push": true })
    );
    assert_eq!(corps["push_platforms"], json!(["ios"]));
    // Réglable type par type, même quand l'application et l'e-mail sont imposés.
    let securite = reglage(&corps, "account.security").expect("sécurité");
    assert_eq!(securite["push"], true);
    let (statut, corps) = banc
        .appeler(
            "PUT",
            CHEMIN,
            &parent,
            Some(json!({ "items": [
                { "notification_type": "account.security", "push": false }
            ]})),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let securite = reglage(&corps, "account.security").expect("sécurité");
    assert_eq!(
        (&securite["push"], &securite["in_app"], &securite["email"]),
        (&json!(false), &json!(true), &json!(true))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_preference_enregistree_filtre_les_depots_et_est_auditee() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    let saisie = json!({ "items": [
        { "notification_type": "evaluation.published", "in_app": false },
        { "notification_type": "reportcard.published", "email": false },
    ]});
    let (statut, corps) = banc
        .appeler("PUT", CHEMIN, &parent, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(
        reglage(&corps, "evaluation.published").expect("type")["in_app"],
        false
    );
    let bulletin = reglage(&corps, "reportcard.published").expect("type");
    assert_eq!(
        (&bulletin["in_app"], &bulletin["email"]),
        (&true.into(), &false.into())
    );
    assert_eq!(banc.audits("notification.preferences_updated").await, 1);

    assert_eq!(
        deposer(&banc, &[parent.user_id], "evaluation.published", "Non").await,
        0
    );
    assert_eq!(
        deposer(&banc, &[parent.user_id], "reportcard.published", "Oui").await,
        1
    );

    // Le même enregistrement ne change rien : pas de seconde trace d'audit.
    banc.appeler("PUT", CHEMIN, &parent, Some(saisie)).await;
    assert_eq!(banc.audits("notification.preferences_updated").await, 1);
    // Les réglages d'un parent n'affectent pas les autres comptes.
    let (_, autre) = banc
        .appeler("GET", CHEMIN, &banc.compte("PARENT").await, None)
        .await;
    assert_eq!(
        reglage(&autre, "evaluation.published").expect("type")["in_app"],
        true
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_types_obligatoires_ne_se_desactivent_pas() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    for saisie in [
        json!({ "notification_type": "account.security", "email": false }),
        json!({ "notification_type": "account.security", "in_app": false }),
        json!({ "notification_type": "announcement.published", "in_app": false }),
    ] {
        let (statut, corps) = banc
            .appeler(
                "PUT",
                CHEMIN,
                &parent,
                Some(json!({ "items": [
                    { "notification_type": "attendance.late", "email": true }, saisie
                ]})),
            )
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(corps["code"], "NOTIFICATION_MANDATORY");
    }
    // Un refus n'enregistre rien, pas même les réglages valides.
    let (_, corps) = banc.appeler("GET", CHEMIN, &parent, None).await;
    assert_eq!(
        reglage(&corps, "attendance.late").expect("type")["email"],
        false
    );
    assert_eq!(banc.audits("notification.preferences_updated").await, 0);

    let (statut, _) = banc
        .appeler(
            "PUT",
            CHEMIN,
            &parent,
            Some(json!({ "items": [
                { "notification_type": "announcement.published", "email": false }
            ]})),
        )
        .await;
    assert_eq!(
        statut,
        StatusCode::OK,
        "l'e-mail d'une annonce reste facultatif"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_invalide_est_refusee() {
    let banc = banc().await;
    let parent = banc.compte("PARENT").await;
    for items in [
        json!([]),
        json!([{ "notification_type": "type.inconnu", "email": false }]),
        json!([
            { "notification_type": "attendance.late", "email": true },
            { "notification_type": "attendance.late", "email": false }
        ]),
    ] {
        let (statut, corps) = banc
            .appeler("PUT", CHEMIN, &parent, Some(json!({ "items": items })))
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(corps["code"], "VALIDATION_ERROR");
    }
}
