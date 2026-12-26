use axum::http::StatusCode;
use module_document::Services;
use module_document::analyse::{Demande, Issue, traiter};
use serde_json::json;
use uuid::Uuid;

use crate::faux_services::{Clamd, MARQUEUR_INFECTE};
use crate::{Atelier, CHEMIN, PDF, avec, identifiant, saisie};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_antivirus_le_document_reste_en_attente_et_bloque() {
    let atelier = Atelier::nouveau(None).await;
    let banc = &atelier.banc;
    let id = atelier
        .deposer(&banc.directeur, saisie("school", None, "regulation"), PDF)
        .await;
    assert!(matches!(
        atelier.analyser(id).await,
        Ok(Issue::Reporte {
            delai_secondes: 600,
            ..
        })
    ));
    let (_, document) = atelier.lire(&banc.directeur, id).await;
    assert_eq!(document["status"], "uploaded");
    assert_eq!(document["scan"]["state"], "unavailable");
    assert_eq!(document["can_download"], false);
    let (statut, corps) = atelier.telecharger(&banc.directeur, id).await;
    assert_eq!(statut, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "DOCUMENT_SCAN_UNAVAILABLE");
    assert!(
        corps["message"]
            .as_str()
            .expect("message")
            .contains("antivirus")
    );
    assert_eq!(banc.audits("document.scanned").await, 0);

    // L'antivirus configuré plus tard traite le document en attente.
    let equipe = Atelier::nouveau(Some(Clamd::Normal)).await.services;
    let services = Services {
        stockage: atelier.services.stockage.clone(),
        analyseur: equipe.analyseur,
    };
    let payload = json!({ "document_id": id });
    let demande = Demande {
        event_id: Uuid::now_v7(),
        event_type: "document.uploaded",
        tenant_id: banc.tenant,
        payload: &payload,
    };
    assert_eq!(
        traiter(&banc.etat.tenant_db, &services, &demande).await,
        Ok(Issue::Termine)
    );
    let (_, document) = atelier.lire(&banc.directeur, id).await;
    assert_eq!(document["status"], "available");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_fichier_infecte_est_mis_en_quarantaine_efface_et_signale() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let secretaire = banc.compte("DIRECTEUR").await;
    let mut contenu = b"%PDF-1.7\n".to_vec();
    contenu.extend_from_slice(MARQUEUR_INFECTE);
    contenu.extend_from_slice(b"\n%%EOF\n");
    let id = atelier
        .deposer(
            &secretaire,
            avec(
                saisie("school", None, "regulation"),
                json!({ "size_bytes": contenu.len() }),
            ),
            &contenu,
        )
        .await;
    assert_eq!(atelier.analyser(id).await, Ok(Issue::Termine));
    let (_, document) = atelier.lire(&secretaire, id).await;
    assert_eq!(document["status"], "quarantined");
    assert_eq!(document["scan"]["state"], "infected");
    let (statut, corps) = atelier.telecharger(&secretaire, id).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &"DOCUMENT_QUARANTINED".into())
    );
    assert_eq!(banc.audits("document.scanned").await, 1);

    let cles = atelier.s3.cles();
    assert_eq!(cles, [format!("tenants/{}/depot/{id}", banc.tenant)]);
    assert!(
        atelier
            .s3
            .objet(&cles[0])
            .expect("dépôt")
            .contenu
            .is_empty()
    );
    let notifiees: Vec<String> = sqlx::query_scalar(
        "SELECT notification_type FROM notifications
          WHERE tenant_id = $1 AND recipient_user_id = $2",
    )
    .bind(banc.tenant)
    .bind(secretaire.user_id)
    .fetch_all(&banc.admin)
    .await
    .expect("notifications");
    assert_eq!(notifiees, ["document.rejected"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_echec_d_analyse_garde_le_document_bloque_et_se_relance() {
    for comportement in [Clamd::Sature, Clamd::Muet] {
        let atelier = Atelier::nouveau(Some(comportement)).await;
        let banc = &atelier.banc;
        let id = atelier
            .deposer(&banc.directeur, saisie("school", None, "regulation"), PDF)
            .await;
        let relancer = format!("{CHEMIN}/{id}/scan");
        assert!(atelier.analyser(id).await.is_err());
        let (_, document) = atelier.lire(&banc.directeur, id).await;
        assert_eq!(
            (&document["status"], &document["scan"]["state"]),
            (&"uploaded".into(), &"pending".into())
        );
        let (statut, corps) = banc.appeler("POST", &relancer, &banc.directeur, None).await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &"DOCUMENT_SCAN_NOT_FAILED".into())
        );

        atelier.abandonner(id).await;
        let (_, document) = atelier.lire(&banc.directeur, id).await;
        assert_eq!(document["scan"]["state"], "failed");
        assert_eq!(
            (&document["can_download"], &document["can_rescan"]),
            (&false.into(), &true.into())
        );
        let (statut, _) = atelier.telecharger(&banc.directeur, id).await;
        assert_eq!(statut, StatusCode::CONFLICT);

        let (statut, document) = banc.appeler("POST", &relancer, &banc.directeur, None).await;
        assert_eq!(
            (statut, &document["scan"]["state"]),
            (StatusCode::OK, &"pending".into())
        );
        assert_eq!(atelier.evenements("document.uploaded").await, 2);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_fichier_endommage_est_refuse_avant_l_antivirus() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let tronque = b"%PDF-1.7\n1 0 obj << sans fin de fichier";
    let id = atelier
        .deposer(
            &banc.directeur,
            avec(
                saisie("school", None, "regulation"),
                json!({ "size_bytes": tronque.len() }),
            ),
            tronque,
        )
        .await;
    assert_eq!(atelier.analyser(id).await, Ok(Issue::Termine));
    let (_, document) = atelier.lire(&banc.directeur, id).await;
    assert_eq!(
        (&document["status"], &document["scan"]["state"]),
        (&"quarantined".into(), &"rejected".into())
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_contenu_remplace_avant_l_analyse_est_repere() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let (_, corps) = atelier
        .demander(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    let url = corps["upload"]["url"].as_str().expect("URL").to_string();
    let id = identifiant(&corps["document"]);
    atelier.envoyer(&url, PDF).await;
    banc.appeler(
        "POST",
        &format!("{CHEMIN}/{id}/complete"),
        &banc.directeur,
        None,
    )
    .await;
    atelier.envoyer(&url, b"MZ autre contenu").await;
    assert_eq!(atelier.analyser(id).await, Ok(Issue::Termine));
    let (_, document) = atelier.lire(&banc.directeur, id).await;
    assert_eq!(document["status"], "quarantined");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_depot_jamais_finalise_est_oublie_apres_un_jour() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let (_, corps) = atelier
        .demander(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    let url = corps["upload"]["url"].as_str().expect("URL");
    assert_eq!(atelier.envoyer(url, PDF).await, 200);
    let id = identifiant(&corps["document"]);
    let payload = json!({ "document_id": id });
    let demande = Demande {
        event_id: Uuid::now_v7(),
        event_type: "document.upload_requested",
        tenant_id: banc.tenant,
        payload: &payload,
    };
    let db = &banc.etat.tenant_db;
    let Ok(Issue::Reporte { delai_secondes, .. }) = traiter(db, &atelier.services, &demande).await
    else {
        panic!("un dépôt récent est conservé");
    };
    assert!(
        (86_000..=86_400).contains(&delai_secondes),
        "{delai_secondes}"
    );
    sqlx::query("UPDATE documents SET created_at = now() - interval '25 hours' WHERE id = $1")
        .bind(id)
        .execute(&banc.admin)
        .await
        .expect("vieillissement");
    assert_eq!(
        traiter(db, &atelier.services, &demande).await,
        Ok(Issue::Termine)
    );
    assert_eq!(
        atelier.lire(&banc.directeur, id).await.0,
        StatusCode::NOT_FOUND
    );
    // Son fichier, jamais analysé, ne reste pas dans le stockage.
    let [cle] = &atelier.s3.cles()[..] else {
        panic!("un seul objet attendu");
    };
    assert!(cle.ends_with(&format!("/depot/{id}")), "{cle}");
    assert!(atelier.s3.objet(cle).expect("objet").contenu.is_empty());
    // Un document finalisé n'est pas concerné.
    let recu = atelier
        .deposer(&banc.directeur, saisie("school", None, "regulation"), PDF)
        .await;
    let payload = json!({ "document_id": recu });
    let demande = Demande {
        payload: &payload,
        ..demande
    };
    assert_eq!(
        traiter(db, &atelier.services, &demande).await,
        Ok(Issue::Termine)
    );
    assert_eq!(atelier.lire(&banc.directeur, recu).await.0, StatusCode::OK);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_evenement_forge_pour_un_autre_etablissement_ne_touche_rien() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let id = atelier
        .deposer(&banc.directeur, saisie("school", None, "regulation"), PDF)
        .await;
    let (autre, _) = banc.autre_etablissement().await;
    let payload = json!({ "document_id": id });
    let demande = Demande {
        event_id: Uuid::now_v7(),
        event_type: "document.uploaded",
        tenant_id: autre,
        payload: &payload,
    };
    assert_eq!(
        traiter(&banc.etat.tenant_db, &atelier.services, &demande).await,
        Ok(Issue::Termine)
    );
    let (_, document) = atelier.lire(&banc.directeur, id).await;
    assert_eq!(document["status"], "uploaded");
}
