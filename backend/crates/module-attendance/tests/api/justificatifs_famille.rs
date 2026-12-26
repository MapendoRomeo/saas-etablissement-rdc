//! Un parent dépose le justificatif de son enfant, avec sa pièce, et suit la
//! décision de l'école (FR-ATT-005, UC-ATT-004).

use axum::http::StatusCode;
use kernel::TenantId;
use module_document::Services;
use module_document::stockage::Stockage;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use std::sync::Arc;
use uuid::Uuid;

use crate::faux_services::FauxS3;
use crate::{JUSTIFICATIFS, banc, notifications, refuse};

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n%%EOF\n";

fn demande(eleve: Uuid, jour: u32) -> Value {
    json!({
        "student_id": eleve, "start_date": format!("2026-10-{jour:02}"),
        "end_date": format!("2026-10-{jour:02}"), "reason": "Paludisme",
    })
}

async fn deposer(banc: &Banc, compte: &Compte, corps: Value) -> (StatusCode, Value) {
    banc.appeler("POST", JUSTIFICATIFS, compte, Some(corps))
        .await
}

async fn lister(banc: &Banc, compte: &Compte) -> Value {
    let (statut, liste) = banc.appeler("GET", JUSTIFICATIFS, compte, None).await;
    assert_eq!(statut, StatusCode::OK, "{liste}");
    liste
}

/// Banc dont les pièces se déposent dans un stockage local.
async fn banc_avec_stockage() -> (Banc, Ecole, Services) {
    let s3 = FauxS3::demarrer().await;
    let services = Services {
        stockage: Some(Arc::new(
            Stockage::nouveau(s3.config.clone()).expect("client"),
        )),
        analyseur: None,
    };
    let routes = module_attendance::routes_avec(services.clone())
        .merge(module_document::routes_avec(services.clone()));
    let banc = Banc::nouveau(routes).await;
    let ecole = banc.ecole().await;
    (banc, ecole, services)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_depose_un_justificatif_et_suit_la_decision() {
    let (banc, ecole) = banc().await;
    let enfant = ecole.eleves_a[0].id;
    let (statut, depose) = deposer(&banc, &ecole.parent, demande(enfant, 5)).await;
    assert_eq!(statut, StatusCode::CREATED, "{depose}");
    assert_eq!(depose["status"], "pending");
    assert_eq!(
        depose["submitted_by"]["user_id"],
        json!(ecole.parent.user_id)
    );
    // L'école l'apprend, sans que l'avis nomme l'élève ni le motif.
    let avis = notifications(&banc, &banc.directeur).await;
    let (code, texte, _) = avis.last().expect("avis à l'école");
    assert_eq!(code, "attendance.justification_submitted");
    assert!(texte.contains("famille"), "{texte}");
    assert!(!texte.contains("Paludisme") && !texte.contains(&ecole.eleves_a[0].nom));
    assert_eq!(banc.audits("attendance.justification_submitted").await, 1);

    // Les mêmes jours ne se justifient pas deux fois.
    refuse(
        deposer(&banc, &ecole.parent, demande(enfant, 5)).await,
        StatusCode::CONFLICT,
        "JUSTIFICATION_OVERLAP",
    );

    // Il ne décide pas de sa propre demande ; l'école, si, et il en lit l'issue.
    let traiter = format!("{JUSTIFICATIFS}/{}/review", depose["id"].as_str().unwrap());
    let refus = json!({ "status": "rejected", "note": "Joignez le certificat du médecin." });
    refuse(
        banc.appeler("POST", &traiter, &ecole.parent, Some(refus.clone()))
            .await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
    let (statut, corps) = banc
        .appeler("POST", &traiter, &banc.directeur, Some(refus))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let suivi = lister(&banc, &ecole.parent).await;
    assert_eq!(suivi["total"], 1);
    assert_eq!(suivi["items"][0]["status"], "rejected");
    assert_eq!(
        suivi["items"][0]["review_note"],
        "Joignez le certificat du médecin."
    );
    let avis = notifications(&banc, &ecole.parent).await;
    assert!(
        avis.iter()
            .any(|(code, ..)| code == "attendance.justification_reviewed"),
        "{avis:?}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn nul_ne_depose_pour_l_enfant_d_un_autre() {
    let (banc, ecole) = banc().await;
    // Lien jamais vérifié, puis élève d'une autre famille.
    for eleve in [ecole.eleves_a[1].id, ecole.eleves_b[0].id] {
        refuse(
            deposer(&banc, &ecole.parent, demande(eleve, 5)).await,
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        );
    }
    // L'élève n'écrit pas son propre mot ; un enseignant ne traite pas ces demandes.
    let enfant = ecole.eleves_a[0].id;
    refuse(
        deposer(&banc, &ecole.eleve, demande(enfant, 5)).await,
        StatusCode::FORBIDDEN,
        "GUARDIAN_REQUIRED",
    );
    refuse(
        deposer(&banc, &ecole.enseignant, demande(enfant, 5)).await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
    // Une autre école ne connaît pas cet élève.
    let (_, voisin) = banc.autre_etablissement().await;
    refuse(
        deposer(&banc, &voisin, demande(enfant, 5)).await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    assert_eq!(lister(&banc, &banc.directeur).await["total"], 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_membre_du_personnel_justifie_l_absence_de_son_propre_enfant() {
    let (banc, ecole) = banc().await;
    // Son rôle lit l'appel de toute l'école sans traiter un seul justificatif.
    let prefet = banc.compte("PREFET_ETUDES").await;
    refuse(
        deposer(&banc, &prefet, demande(ecole.eleves_a[0].id, 5)).await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
    sqlx::query("UPDATE persons SET user_id = $3 WHERE tenant_id = $1 AND user_id = $2")
        .bind(banc.tenant)
        .bind(ecole.parent.user_id)
        .bind(prefet.user_id)
        .execute(&banc.admin)
        .await
        .expect("le préfet est aussi un parent");
    let (statut, depose) = deposer(&banc, &prefet, demande(ecole.eleves_a[0].id, 5)).await;
    assert_eq!(statut, StatusCode::CREATED, "{depose}");
    let (statut, corps) = deposer(&banc, &banc.directeur, demande(ecole.eleves_b[0].id, 5)).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    // Il suit la demande de son enfant, et ne voit pas celle d'un autre.
    let suivi = lister(&banc, &prefet).await;
    assert_eq!(suivi["total"], 1);
    assert_eq!(suivi["items"][0]["id"], depose["id"]);
    refuse(
        deposer(&banc, &prefet, demande(ecole.eleves_b[0].id, 6)).await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_famille_ne_noie_pas_l_ecole_sous_les_demandes() {
    let (banc, ecole) = banc().await;
    let enfant = ecole.eleves_a[0].id;
    for jour in 5..10 {
        let (statut, corps) = deposer(&banc, &ecole.parent, demande(enfant, jour)).await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
    }
    refuse(
        deposer(&banc, &ecole.parent, demande(enfant, 12)).await,
        StatusCode::TOO_MANY_REQUESTS,
        "TOO_MANY_JUSTIFICATIONS",
    );
    // L'école, elle, enregistre toujours le mot qu'on lui remet.
    let (statut, corps) = deposer(&banc, &banc.directeur, demande(enfant, 12)).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_rompu_ferme_les_justificatifs_au_parent() {
    let (banc, ecole, _) = banc_avec_stockage().await;
    let enfant = ecole.eleves_a[0].id;
    let (statut, depose) = deposer(&banc, &ecole.parent, demande(enfant, 5)).await;
    assert_eq!(statut, StatusCode::CREATED, "{depose}");
    sqlx::query(
        "UPDATE guardian_students SET status = 'ended' WHERE tenant_id = $1 AND student_id = $2",
    )
    .bind(banc.tenant)
    .bind(enfant)
    .execute(&banc.admin)
    .await
    .expect("lien terminé");
    assert_eq!(lister(&banc, &ecole.parent).await["total"], 0);
    let (statut, _) = deposer(&banc, &ecole.parent, demande(enfant, 6)).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let piece = format!(
        "{JUSTIFICATIFS}/{}/document",
        depose["id"].as_str().unwrap()
    );
    refuse(
        banc.appeler("POST", &piece, &ecole.parent, Some(fichier("mot.pdf")))
            .await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
}

fn fichier(nom: &str) -> Value {
    json!({
        "original_filename": nom, "mime_type": "application/pdf", "size_bytes": PDF.len(),
    })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_piece_d_un_parent_ne_s_ouvre_que_pour_qui_traite_les_justificatifs() {
    let (banc, ecole, services) = banc_avec_stockage().await;
    let (_, depose) = deposer(&banc, &ecole.parent, demande(ecole.eleves_a[0].id, 5)).await;
    let pieces = format!(
        "{JUSTIFICATIFS}/{}/document",
        depose["id"].as_str().unwrap()
    );
    assert_eq!(
        lister(&banc, &ecole.parent).await["documents_available"],
        true
    );

    // Ce que le serveur n'admet pas ne réserve rien.
    let trompeur = json!({
        "original_filename": "mot.exe", "mime_type": "application/x-msdownload", "size_bytes": 10,
    });
    refuse(
        banc.appeler("POST", &pieces, &ecole.parent, Some(trompeur))
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    let reserver = async |compte: &Compte| {
        banc.appeler(
            "POST",
            &pieces,
            compte,
            Some(fichier("certificat médical.pdf")),
        )
        .await
    };
    refuse(
        reserver(&ecole.enseignant).await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    let (statut, reserve) = reserver(&ecole.parent).await;
    assert_eq!(statut, StatusCode::CREATED, "{reserve}");
    let document = reserve["document"]["id"]
        .as_str()
        .expect("pièce")
        .to_string();
    assert!(
        reserve["upload"]["url"]
            .as_str()
            .expect("adresse")
            .contains(&format!("/depot/{document}?"))
    );

    // Un second envoi commencé avant que le premier n'aboutisse.
    let (statut, second) = reserver(&ecole.parent).await;
    assert_eq!(statut, StatusCode::CREATED, "{second}");

    // Tant que rien n'est arrivé, la pièce n'existe pour personne.
    let fini = format!("{pieces}/{document}/complete");
    refuse(
        banc.appeler("POST", &fini, &ecole.parent, None).await,
        StatusCode::CONFLICT,
        "UPLOAD_MISSING",
    );
    assert_eq!(
        lister(&banc, &banc.directeur).await["items"][0]["document_id"],
        Value::Null
    );
    let second = second["document"]["id"].as_str().expect("pièce");
    for envoi in [document.as_str(), second] {
        services
            .stockage
            .as_ref()
            .expect("stockage")
            .ecrire(
                TenantId::from_uuid(banc.tenant),
                &format!("depot/{envoi}"),
                PDF.to_vec(),
                "application/pdf",
                "attachment",
            )
            .await
            .expect("envoi");
    }
    // Un autre ne finalise pas l'envoi du parent.
    refuse(
        banc.appeler("POST", &fini, &banc.directeur, None).await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    for _ in 0..2 {
        let (statut, corps) = banc.appeler("POST", &fini, &ecole.parent, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        assert_eq!(corps["document_name"], "certificat médical.pdf");
    }
    // La pièce reçue ne se remplace pas, même par un envoi déjà réservé.
    refuse(
        banc.appeler(
            "POST",
            &format!("{pieces}/{second}/complete"),
            &ecole.parent,
            None,
        )
        .await,
        StatusCode::CONFLICT,
        "JUSTIFICATION_HAS_DOCUMENT",
    );
    assert_eq!(banc.audits("document.uploaded").await, 1);
    refuse(
        reserver(&ecole.parent).await,
        StatusCode::CONFLICT,
        "JUSTIFICATION_HAS_DOCUMENT",
    );

    // Analysée, elle s'ouvre pour la direction, pas pour l'enseignant.
    sqlx::query(
        "UPDATE documents SET status = 'available', scan_result = 'clean', scanned_at = now(),
                checksum_sha256 = repeat('0', 64)
         WHERE tenant_id = $1 AND id = $2::uuid",
    )
    .bind(banc.tenant)
    .bind(&document)
    .execute(&banc.admin)
    .await
    .expect("analyse");
    let ouvrir = format!("/api/v1/documents/{document}/download");
    let (statut, lien) = banc.appeler("GET", &ouvrir, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{lien}");
    refuse(
        banc.appeler("GET", &ouvrir, &ecole.enseignant, None).await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );

    // Une fois la demande tranchée, le parent n'y ajoute plus rien.
    let traiter = format!("{JUSTIFICATIFS}/{}/review", depose["id"].as_str().unwrap());
    let (statut, _) = banc
        .appeler(
            "POST",
            &traiter,
            &banc.directeur,
            Some(json!({ "status": "accepted" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    refuse(
        reserver(&ecole.parent).await,
        StatusCode::CONFLICT,
        "JUSTIFICATION_ALREADY_REVIEWED",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_ecole_joint_la_piece_qu_on_lui_remet_et_un_faux_pdf_est_refuse() {
    let (banc, ecole, services) = banc_avec_stockage().await;
    let (_, depose) = deposer(&banc, &banc.directeur, demande(ecole.eleves_a[0].id, 5)).await;
    let pieces = format!(
        "{JUSTIFICATIFS}/{}/document",
        depose["id"].as_str().unwrap()
    );
    let envoyer = async |contenu: &[u8]| {
        let mut annonce = fichier("mot.pdf");
        annonce["size_bytes"] = json!(contenu.len());
        let (statut, reserve) = banc
            .appeler("POST", &pieces, &banc.directeur, Some(annonce))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{reserve}");
        let document = reserve["document"]["id"]
            .as_str()
            .expect("pièce")
            .to_string();
        services
            .stockage
            .as_ref()
            .expect("stockage")
            .ecrire(
                TenantId::from_uuid(banc.tenant),
                &format!("depot/{document}"),
                contenu.to_vec(),
                "application/pdf",
                "attachment",
            )
            .await
            .expect("envoi");
        banc.appeler(
            "POST",
            &format!("{pieces}/{document}/complete"),
            &banc.directeur,
            None,
        )
        .await
    };
    refuse(
        envoyer(b"MZ un programme").await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "FILE_TYPE_MISMATCH",
    );
    // Le refus ne bloque pas la bonne pièce.
    let (statut, corps) = envoyer(PDF).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["document_name"], "mot.pdf");

    // Sans stockage, l'écran sait qu'il ne doit rien proposer, et l'envoi se refuse.
    let sans = Banc::nouveau(module_attendance::routes_avec(Services::default())).await;
    let ecole = sans.ecole().await;
    let (_, depose) = deposer(&sans, &ecole.parent, demande(ecole.eleves_a[0].id, 5)).await;
    assert_eq!(
        lister(&sans, &ecole.parent).await["documents_available"],
        false
    );
    let pieces = format!(
        "{JUSTIFICATIFS}/{}/document",
        depose["id"].as_str().unwrap()
    );
    refuse(
        sans.appeler("POST", &pieces, &ecole.parent, Some(fichier("mot.pdf")))
            .await,
        StatusCode::SERVICE_UNAVAILABLE,
        "STORAGE_UNAVAILABLE",
    );
}
