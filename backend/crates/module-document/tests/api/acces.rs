use axum::http::StatusCode;
use serde_json::json;
use socle::banc::Compte;
use uuid::Uuid;

use crate::faux_services::Clamd;
use crate::{Atelier, CHEMIN, PDF, avec, identifiant, saisie};

pub async fn visibles(atelier: &Atelier, compte: &Compte, requete: &str) -> Vec<Uuid> {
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
async fn un_document_de_l_ecole_se_depose_et_se_supprime_avec_un_role_d_ecole_entiere() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let de_l_ecole = || saisie("school", None, "regulation");
    let reglement = atelier
        .deposer_et_analyser(&banc.directeur, de_l_ecole())
        .await;
    let supprimer = format!("{CHEMIN}/{reglement}");
    // Tous le lisent ; un rôle limité à des classes ne le change pour personne.
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    for compte in [&ecole.enseignant, &limite] {
        let (statut, corps) = atelier.demander(compte, de_l_ecole()).await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{corps}");
        let (statut, document) = atelier.lire(compte, reglement).await;
        assert_eq!(
            (statut, &document["can_delete"]),
            (StatusCode::OK, &json!(false))
        );
        let (statut, _) = banc.appeler("DELETE", &supprimer, compte, None).await;
        assert_eq!(statut, StatusCode::FORBIDDEN);
    }
    let direction = banc.compte("DIRECTEUR").await;
    let (statut, corps) = atelier.demander(&direction, de_l_ecole()).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let (_, document) = atelier.lire(&direction, reglement).await;
    assert_eq!(document["can_delete"], true);
    let (statut, _) = banc.appeler("DELETE", &supprimer, &direction, None).await;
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

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_piece_d_un_versement_de_paie_ne_se_supprime_pas() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let piece = atelier
        .deposer_et_analyser(&banc.directeur, saisie("school", None, "regulation"))
        .await;
    let (mode, cycle, auteur) = (Uuid::now_v7(), Uuid::now_v7(), banc.directeur.user_id);
    let requetes = [
        sqlx::query(
            "INSERT INTO payment_methods (id, tenant_id, code, name, kind)
             VALUES ($1, $2, 'VIR', 'Virement', 'transfer')",
        )
        .bind(mode)
        .bind(banc.tenant),
        sqlx::query(
            "INSERT INTO payroll_runs (id, tenant_id, period_label, period_start, period_end,
                                       base_currency, created_by)
             VALUES ($1, $2, 'Octobre 2026', DATE '2026-10-01', DATE '2026-10-31', 'USD', $3)",
        )
        .bind(cycle)
        .bind(banc.tenant)
        .bind(auteur),
        sqlx::query(
            "INSERT INTO payroll_payments (id, tenant_id, payroll_run_id, payment_method_id,
                                           reference, base_amount_minor, paid_by, document_id)
             VALUES ($1, $2, $3, $4, 'VIR-1', 27000, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(banc.tenant)
        .bind(cycle)
        .bind(mode)
        .bind(auteur)
        .bind(piece),
    ];
    for requete in requetes {
        requete.execute(&banc.admin).await.expect("versement");
    }
    let (statut, corps) = banc
        .appeler(
            "DELETE",
            &format!("{CHEMIN}/{piece}"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &"DOCUMENT_IN_USE".into())
    );
}

/// Un fichier supprimé s'efface après trente jours : la pièce d'une avance ou d'une prime
/// ne doit pas y passer. Chaque table qui cite un document est donc gardée, celles à venir
/// comprises.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn aucune_table_ne_cite_un_document_sans_empecher_sa_suppression() {
    let atelier = Atelier::nouveau(None).await;
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT conrelid::regclass::text FROM pg_constraint
          WHERE contype = 'f' AND confrelid = 'documents'::regclass ORDER BY 1",
    )
    .fetch_all(&atelier.banc.admin)
    .await
    .expect("clés étrangères");
    assert!(tables.iter().any(|table| table == "employee_advances"));
    let garde = include_str!("../../src/gestion.rs");
    for table in tables {
        assert!(
            garde.contains(&format!("SELECT 1 FROM {table}")),
            "« {table} » cite un document : l'ajouter à la garde de `supprimer`"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_role_ne_vaut_que_pour_ses_classes() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let (en_a, en_b) = (ecole.eleves_a[0].id, ecole.eleves_b[0].id);
    let pour = |eleve, categorie| saisie("student", Some(eleve), categorie);
    let deposer = async |saisie| atelier.deposer_et_analyser(&banc.directeur, saisie).await;
    let certificat_a = deposer(pour(en_a, "certificate")).await;
    let medical_a = deposer(pour(en_a, "medical")).await;
    let certificat_b = deposer(pour(en_b, "certificate")).await;
    let medical_b = deposer(pour(en_b, "medical")).await;
    // Enseigne en classe A, dirige la classe B : les pièces médicales de la
    // classe A lui restent fermées.
    let compte = &ecole.enseignant;
    let role = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         VALUES ($1, $2, $3, 'system', 'DIRECTEUR', $4)",
    )
    .bind(role)
    .bind(banc.tenant)
    .bind(compte.membership_id)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("second rôle");
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         VALUES (gen_random_uuid(), $1, $2, 'class', $3)",
    )
    .bind(banc.tenant)
    .bind(role)
    .bind(ecole.classe_b)
    .execute(&banc.admin)
    .await
    .expect("portée");
    let mut attendus = vec![certificat_a, certificat_b, medical_b];
    attendus.sort();
    assert_eq!(visibles(&atelier, compte, "").await, attendus);
    assert_eq!(
        atelier.lire(compte, medical_a).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        atelier.telecharger(compte, medical_a).await.0,
        StatusCode::NOT_FOUND
    );
    // Il ne dépose pas non plus de pièce médicale pour un élève de la classe A.
    let (statut, corps) = atelier.demander(compte, pour(en_a, "medical")).await;
    assert_ne!(statut, StatusCode::CREATED, "{corps}");
    let (statut, corps) = atelier.demander(compte, pour(en_b, "medical")).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}
