use axum::http::StatusCode;
use module_document::analyse::Issue;
use module_document::{Services, routes_avec};
use serde_json::json;
use socle::banc::Banc;

use crate::faux_services::Clamd;
use crate::{Atelier, CHEMIN, PDF, avec, identifiant, saisie};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_document_suit_son_parcours_du_depot_au_telechargement() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let eleve = ecole.eleves_a[0].id;
    let saisie = avec(
        saisie("student", Some(eleve), "certificate"),
        json!({ "original_filename": "../../Naissance Élodie.pdf", "access_level": "family" }),
    );
    let (statut, corps) = atelier.demander(&banc.directeur, saisie).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let document = &corps["document"];
    assert_eq!(document["status"], "pending");
    assert_eq!(document["original_filename"], "Naissance Élodie.pdf");
    assert_eq!(document["owner"]["label"], "Kabila Aline");
    assert_eq!(corps["upload"]["method"], "PUT");
    assert_eq!(
        corps["upload"]["headers"]["Content-Type"],
        "application/pdf"
    );
    assert!(corps["upload"]["expires_in"].as_i64().expect("durée") <= 900);
    let url = corps["upload"]["url"].as_str().expect("URL").to_string();
    let id = identifiant(document);
    // La clé ne reprend rien du nom fourni par le client.
    assert!(url.contains(&format!("/tenants/{}/depot/{id}?", banc.tenant)));

    let finaliser = format!("{CHEMIN}/{id}/complete");
    let (statut, corps) = banc
        .appeler("POST", &finaliser, &banc.directeur, None)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &"UPLOAD_MISSING".into())
    );
    assert_eq!(atelier.envoyer(&url, PDF).await, 200);
    let (statut, corps) = banc
        .appeler("POST", &finaliser, &banc.directeur, None)
        .await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &"uploaded".into())
    );
    assert_eq!(corps["scan"]["state"], "pending");
    assert_eq!(corps["can_download"], false);
    // Finaliser deux fois ne publie qu'une analyse.
    banc.appeler("POST", &finaliser, &banc.directeur, None)
        .await;
    assert_eq!(atelier.evenements("document.uploaded").await, 1);

    let (statut, corps) = atelier.telecharger(&banc.directeur, id).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &"DOCUMENT_SCAN_PENDING".into())
    );

    assert_eq!(atelier.analyser(id).await, Ok(Issue::Termine));
    let (_, corps) = atelier.lire(&banc.directeur, id).await;
    assert_eq!(
        (&corps["status"], &corps["scan"]["state"]),
        (&"available".into(), &"clean".into())
    );
    let (statut, corps) = atelier.telecharger(&banc.directeur, id).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps["expires_in"], 300);
    let reponse = reqwest::get(corps["url"].as_str().expect("URL"))
        .await
        .expect("lecture");
    let disposition = reponse.headers()["content-disposition"]
        .to_str()
        .expect("texte")
        .to_string();
    assert!(disposition.starts_with("attachment;") && disposition.contains("%C3%89lodie.pdf"));
    assert_eq!(reponse.headers()["content-type"], "application/pdf");
    assert_eq!(reponse.bytes().await.expect("contenu").as_ref(), PDF);

    // Un nouveau dépôt avec l'URL encore valide n'atteint pas les lecteurs.
    assert_eq!(
        atelier
            .envoyer(&url, b"contenu remplace apres analyse")
            .await,
        200
    );
    let relu = reqwest::get(corps["url"].as_str().expect("URL"))
        .await
        .expect("lecture");
    assert_eq!(relu.bytes().await.expect("contenu").as_ref(), PDF);

    for (action, attendu) in [
        ("document.upload_requested", 1),
        ("document.uploaded", 1),
        ("document.scanned", 1),
        ("document.downloaded", 1),
    ] {
        assert_eq!(banc.audits(action).await, attendu, "{action}");
    }

    let chemin = format!("{CHEMIN}/{id}");
    let (statut, _) = banc.appeler("DELETE", &chemin, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    assert_eq!(banc.audits("document.deleted").await, 1);
    assert_eq!(
        atelier.lire(&banc.directeur, id).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        atelier.telecharger(&banc.directeur, id).await.0,
        StatusCode::NOT_FOUND
    );
    let conserve: String = sqlx::query_scalar("SELECT status FROM documents WHERE id = $1")
        .bind(id)
        .fetch_one(&banc.admin)
        .await
        .expect("suppression logique");
    assert_eq!(conserve, "deleted");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_url_de_lecture_ne_permet_pas_d_ecrire() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let id = atelier
        .deposer_et_analyser(
            &atelier.banc.directeur,
            saisie("school", None, "regulation"),
        )
        .await;
    let (_, corps) = atelier.telecharger(&atelier.banc.directeur, id).await;
    let url = corps["url"].as_str().expect("URL");
    assert_eq!(atelier.envoyer(url, b"remplacement").await, 403);
    let autre_cle = url.replace("/documents/", "/depot/");
    assert_eq!(
        reqwest::get(autre_cle)
            .await
            .expect("réponse")
            .status()
            .as_u16(),
        403
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_depots_simultanes_respectent_le_nombre_d_envois_en_cours() {
    let atelier = Atelier::nouveau(None).await;
    let banc = &atelier.banc;
    // Vingt-neuf envois en cours : il en reste un.
    sqlx::query(
        "INSERT INTO documents
             (id, tenant_id, owner_type, category, title, original_filename, mime_type, size_bytes,
              storage_path, uploaded_by, search_text)
         SELECT gen_random_uuid(), $1, 'school', 'other', 'Envoi', 'envoi.pdf', 'application/pdf',
                10, 'depot/' || n, $2, 'envoi' FROM generate_series(1, 29) n",
    )
    .bind(banc.tenant)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("envois en cours");
    let demander = async || {
        atelier
            .demander(&banc.directeur, saisie("school", None, "regulation"))
            .await
            .0
    };
    let (a, b, c) = tokio::join!(demander(), demander(), demander());
    let mut statuts = [a, b, c].map(|statut| statut.as_u16());
    statuts.sort_unstable();
    assert_eq!(statuts, [201, 409, 409]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_saisies_invalides_sont_refusees_avec_leur_champ() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let eleve = Some(ecole.eleves_a[0].id);
    let base = || saisie("student", eleve, "certificate");
    for (champs, attendu) in [
        (json!({ "mime_type": "application/zip" }), "mime_type"),
        (
            json!({ "original_filename": "virus.exe" }),
            "original_filename",
        ),
        (json!({ "size_bytes": 20 * 1024 * 1024 + 1 }), "size_bytes"),
        (json!({ "size_bytes": 0 }), "size_bytes"),
        (json!({ "owner_type": "planete" }), "owner_type"),
        (json!({ "owner_id": null }), "owner_id"),
        (json!({ "category": "receipt" }), "category"),
        (json!({ "category": "inconnue" }), "category"),
        (json!({ "access_level": "public" }), "access_level"),
        (
            json!({ "category": "medical", "access_level": "family" }),
            "access_level",
        ),
        (
            json!({ "category": "identity", "access_level": "staff" }),
            "access_level",
        ),
        (json!({ "title": "x".repeat(161) }), "title"),
    ] {
        let (statut, corps) = atelier
            .demander(&banc.directeur, avec(base(), champs))
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{attendu}");
        let detail = corps["details"][0].as_str().expect("détail");
        assert!(detail.starts_with(attendu), "{detail}");
    }
    let (statut, corps) = atelier
        .demander(
            &banc.directeur,
            avec(
                saisie("school", None, "regulation"),
                json!({ "access_level": "family" }),
            ),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
    assert!(atelier.s3.cles().is_empty());
    assert_eq!(banc.audits("document.upload_requested").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_contenu_reel_prime_sur_le_type_et_la_taille_annonces() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let executable = b"MZ\x90\x00 programme deguise en PDF";
    for (contenu, taille, code) in [
        (&executable[..], executable.len(), "FILE_TYPE_MISMATCH"),
        (PDF, PDF.len() + 1, "FILE_SIZE_MISMATCH"),
        (&b""[..], 10, "FILE_SIZE_MISMATCH"),
    ] {
        let (_, corps) = atelier
            .demander(
                &banc.directeur,
                avec(
                    saisie("school", None, "regulation"),
                    json!({ "size_bytes": taille }),
                ),
            )
            .await;
        let url = corps["upload"]["url"].as_str().expect("URL");
        let id = identifiant(&corps["document"]);
        atelier.envoyer(url, contenu).await;
        let (statut, corps) = banc
            .appeler(
                "POST",
                &format!("{CHEMIN}/{id}/complete"),
                &banc.directeur,
                None,
            )
            .await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &code.into())
        );
        let (_, refuse) = atelier.lire(&banc.directeur, id).await;
        assert_eq!(
            (&refuse["status"], &refuse["scan"]["state"]),
            (&"quarantined".into(), &"rejected".into())
        );
        let depot = atelier
            .s3
            .objet(&format!("tenants/{}/depot/{id}", banc.tenant))
            .expect("dépôt");
        assert!(depot.contenu.is_empty(), "le contenu refusé est effacé");
        let (statut, corps) = atelier.telecharger(&banc.directeur, id).await;
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::CONFLICT, &"DOCUMENT_QUARANTINED".into())
        );
    }
    assert_eq!(atelier.evenements("document.uploaded").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_stockage_l_api_repond_503_et_les_listes_restent_lisibles() {
    let banc = Banc::nouveau(routes_avec(Services::default())).await;
    let (statut, corps) = banc
        .appeler(
            "POST",
            CHEMIN,
            &banc.directeur,
            Some(saisie("school", None, "regulation")),
        )
        .await;
    assert_eq!(statut, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(corps["code"], "STORAGE_UNAVAILABLE");
    let (statut, corps) = banc.appeler("GET", CHEMIN, &banc.directeur, None).await;
    assert_eq!((statut, &corps["total"]), (StatusCode::OK, &0.into()));
    let (statut, corps) = banc
        .appeler("GET", &format!("{CHEMIN}/settings"), &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(
        (&corps["storage_available"], &corps["scanner_available"]),
        (&false.into(), &false.into())
    );
    assert_eq!(corps["max_size_bytes"], 20 * 1024 * 1024);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_stockage_injoignable_a_la_finalisation_se_reessaie() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let (_, corps) = atelier
        .demander(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    let id = identifiant(&corps["document"]);
    // Même établissement, mais un stockage dont le port est fermé.
    let config = tenant_db::storage::StorageConfig::nouveau(
        "http://127.0.0.1:1",
        "us-east-1",
        "documents-test",
        "acces-de-test",
        "secret-de-test-non-reel",
    )
    .expect("configuration");
    let en_panne = Services {
        stockage: Some(std::sync::Arc::new(
            module_document::stockage::Stockage::nouveau(config).expect("client"),
        )),
        analyseur: None,
    };
    let app = socle::composer(banc.etat.clone(), routes_avec(en_panne));
    let panne = Banc {
        app,
        ..Atelier::nouveau(None).await.banc
    };
    let (statut, corps) = panne
        .appeler(
            "POST",
            &format!("{CHEMIN}/{id}/complete"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(corps["code"], "STORAGE_UNAVAILABLE");
    let (_, document) = atelier.lire(&banc.directeur, id).await;
    assert_eq!(
        document["status"], "pending",
        "la finalisation peut être reprise"
    );
}
