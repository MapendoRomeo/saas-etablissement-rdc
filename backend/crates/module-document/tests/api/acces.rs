use axum::http::StatusCode;
use serde_json::json;
use socle::banc::Compte;
use uuid::Uuid;

use crate::faux_services::Clamd;
use crate::{Atelier, CHEMIN, PDF, avec, identifiant, saisie};

async fn visibles(atelier: &Atelier, compte: &Compte, requete: &str) -> Vec<Uuid> {
    let (statut, corps) = atelier
        .banc
        .appeler(
            "GET",
            &format!("{CHEMIN}?page_size=100{requete}"),
            compte,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let mut ids: Vec<Uuid> = corps["items"]
        .as_array()
        .expect("liste")
        .iter()
        .map(identifiant)
        .collect();
    assert_eq!(corps["total"], json!(ids.len()));
    ids.sort();
    ids
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_ne_voit_que_les_documents_partages_de_ses_enfants() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let (enfant, lien_non_verifie, autre) = (
        ecole.eleves_a[0].id,
        ecole.eleves_a[1].id,
        ecole.eleves_b[0].id,
    );
    let famille = json!({ "access_level": "family" });
    let pour = |eleve| {
        avec(
            saisie("student", Some(eleve), "certificate"),
            famille.clone(),
        )
    };
    let partage = atelier
        .deposer_et_analyser(&banc.directeur, pour(enfant))
        .await;
    let interne = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("student", Some(enfant), "certificate"),
        )
        .await;
    let medical = atelier
        .deposer_et_analyser(&banc.directeur, saisie("student", Some(enfant), "medical"))
        .await;
    let non_verifie = atelier
        .deposer_et_analyser(&banc.directeur, pour(lien_non_verifie))
        .await;
    let d_un_autre = atelier
        .deposer_et_analyser(&banc.directeur, pour(autre))
        .await;
    let ecole_entiere = atelier
        .deposer_et_analyser(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    let en_attente = atelier.deposer(&banc.directeur, pour(enfant), PDF).await;

    for lecteur in [&ecole.parent, &ecole.eleve] {
        assert_eq!(visibles(&atelier, lecteur, "").await, [partage]);
        let (statut, corps) = atelier.telecharger(lecteur, partage).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        for masque in [
            interne,
            medical,
            non_verifie,
            d_un_autre,
            ecole_entiere,
            en_attente,
        ] {
            assert_eq!(atelier.lire(lecteur, masque).await.0, StatusCode::NOT_FOUND);
            assert_eq!(
                atelier.telecharger(lecteur, masque).await.0,
                StatusCode::NOT_FOUND
            );
        }
        let (statut, _) = atelier.demander(lecteur, pour(enfant)).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
        let chemin = format!("{CHEMIN}/{partage}");
        let (statut, _) = banc.appeler("DELETE", &chemin, lecteur, None).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    // Le nom de l'auteur du dépôt n'est pas communiqué aux familles.
    let (_, document) = atelier.lire(&ecole.parent, partage).await;
    assert!(document["uploaded_by"].is_null());
    // Chaque partage prévient la famille, sans titre de document.
    let recues: Vec<String> = sqlx::query_scalar(
        "SELECT body FROM notifications WHERE tenant_id = $1 AND recipient_user_id = $2",
    )
    .bind(banc.tenant)
    .bind(ecole.parent.user_id)
    .fetch_all(&banc.admin)
    .await
    .expect("notifications");
    assert_eq!(
        recues,
        ["L'établissement partage un nouveau document avec vous."]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_est_limite_a_ses_classes_et_au_niveau_equipe() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let (eleve_a, eleve_b) = (ecole.eleves_a[1].id, ecole.eleves_b[0].id);
    let dossier_a = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("student", Some(eleve_a), "school_record"),
        )
        .await;
    let dossier_b = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("student", Some(eleve_b), "school_record"),
        )
        .await;
    let medical = atelier
        .deposer_et_analyser(&banc.directeur, saisie("student", Some(eleve_a), "medical"))
        .await;
    let identite = atelier
        .deposer_et_analyser(
            &banc.directeur,
            avec(
                saisie("student", Some(eleve_a), "identity"),
                json!({ "access_level": "restricted" }),
            ),
        )
        .await;
    let reglement = atelier
        .deposer_et_analyser(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    let mut attendus = vec![dossier_a, reglement];
    attendus.sort();
    // Mme Kalala n'enseigne qu'en classe A.
    assert_eq!(visibles(&atelier, &ecole.enseignant, "").await, attendus);
    for masque in [dossier_b, medical, identite] {
        assert_eq!(
            atelier.telecharger(&ecole.enseignant, masque).await.0,
            StatusCode::NOT_FOUND
        );
    }

    let support = saisie("class", Some(ecole.classe_a), "course_material");
    let (statut, corps) = atelier.demander(&ecole.enseignant, support).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["document"]["owner"]["label"], "1re Électronique A");
    for (hors_de_portee, attendu) in [
        (
            saisie("class", Some(ecole.classe_b), "course_material"),
            StatusCode::NOT_FOUND,
        ),
        (
            saisie("student", Some(eleve_b), "certificate"),
            StatusCode::NOT_FOUND,
        ),
        (
            saisie("student", Some(eleve_a), "medical"),
            StatusCode::FORBIDDEN,
        ),
        (
            saisie("student", Some(Uuid::now_v7()), "certificate"),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (statut, corps) = atelier.demander(&ecole.enseignant, hors_de_portee).await;
        assert_eq!(statut, attendu, "{corps}");
    }
    // Sans `document.delete`, il ne retire que ses dépôts non publiés.
    let sien = identifiant(&corps["document"]);
    let supprimer = |id: Uuid| format!("{CHEMIN}/{id}");
    let (statut, _) = banc
        .appeler("DELETE", &supprimer(dossier_a), &ecole.enseignant, None)
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _) = banc
        .appeler("DELETE", &supprimer(sien), &ecole.enseignant, None)
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_pieces_du_personnel_et_des_finances_suivent_leur_domaine() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let employe: Uuid = sqlx::query_scalar("SELECT employee_id FROM teachers WHERE id = $1")
        .bind(ecole.enseignant_id)
        .fetch_one(&banc.admin)
        .await
        .expect("employé");
    let diplome = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("employee", Some(employe), "diploma"),
        )
        .await;
    let (_, document) = atelier.lire(&banc.directeur, diplome).await;
    assert_eq!(document["owner"]["label"], "Kalala Grâce");
    let bibliothecaire = banc.compte("BIBLIOTHECAIRE").await;
    // Ni l'intéressée par son rôle d'enseignante, ni le bibliothécaire.
    for exclu in [&ecole.enseignant, &bibliothecaire] {
        assert_eq!(atelier.lire(exclu, diplome).await.0, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_rien() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let id = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("student", Some(ecole.eleves_a[0].id), "certificate"),
        )
        .await;
    let (_, etranger) = banc.autre_etablissement().await;
    assert!(visibles(&atelier, &etranger, "").await.is_empty());
    for (methode, suffixe) in [
        ("GET", ""),
        ("GET", "/download"),
        ("POST", "/complete"),
        ("POST", "/scan"),
        ("DELETE", ""),
    ] {
        let chemin = format!("{CHEMIN}/{id}{suffixe}");
        let (statut, _) = banc.appeler(methode, &chemin, &etranger, None).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "{methode} {suffixe}");
    }
    let (statut, _) = atelier
        .demander(
            &etranger,
            saisie("student", Some(ecole.eleves_a[0].id), "certificate"),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (statut, _, _) = banc.appeler_brut("GET", CHEMIN, None, None, &[]).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    let sans_role = banc.compte_sans_role().await;
    let (statut, _) = banc.appeler("GET", CHEMIN, &sans_role, None).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_recherche_ignore_accents_et_ordre_et_couvre_l_eleve() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let titre = json!({ "title": "Relevé de Père Élie", "original_filename": "scan_100%.pdf" });
    let releve = atelier
        .deposer_et_analyser(
            &banc.directeur,
            avec(
                saisie("student", Some(ecole.eleves_a[0].id), "school_record"),
                titre,
            ),
        )
        .await;
    let reglement = atelier
        .deposer_et_analyser(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    for (requete, attendu) in [
        ("&q=elie%20releve", vec![releve]),
        ("&q=ALINE%20kabila", vec![releve]),
        ("&q=circulaire", vec![reglement]),
        ("&q=introuvable", vec![]),
        ("&q=%25", vec![]),
        ("&owner_type=school", vec![reglement]),
        ("&category=school_record", vec![releve]),
        ("&status=quarantined", vec![]),
    ] {
        assert_eq!(
            visibles(&atelier, &banc.directeur, requete).await,
            attendu,
            "{requete}"
        );
    }
    let par_eleve = format!("&owner_type=student&owner_id={}", ecole.eleves_a[0].id);
    assert_eq!(
        visibles(&atelier, &banc.directeur, &par_eleve).await,
        [releve]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_piece_en_usage_ne_se_supprime_pas() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let id = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("student", Some(ecole.eleves_a[0].id), "absence"),
        )
        .await;
    sqlx::query(
        "INSERT INTO absence_justifications
             (id, tenant_id, enrollment_id, start_date, end_date, reason, document_id, submitted_by)
         VALUES ($1, $2, $3, DATE '2026-10-05', DATE '2026-10-06', 'Maladie', $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(ecole.eleves_a[0].inscription)
    .bind(id)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("justificatif");
    let (statut, corps) = banc
        .appeler("DELETE", &format!("{CHEMIN}/{id}"), &banc.directeur, None)
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &"DOCUMENT_IN_USE".into())
    );
    assert_eq!(banc.audits("document.deleted").await, 0);
}
