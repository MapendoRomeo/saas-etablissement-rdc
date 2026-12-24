//! US-12-06 : qui voit quoi, PDF, isolation entre établissements.

use axum::http::{StatusCode, header};
use serde_json::{Value, json};
use socle::banc::Compte;
use uuid::Uuid;

use crate::jeu::{Jeu, chemin};

async fn pdf(jeu: &Jeu, compte: &Compte, id: &Value) -> (StatusCode, Vec<u8>) {
    let chemin = format!("/api/v1/report-cards{}/pdf", chemin(id));
    let (statut, entetes, octets) = jeu
        .banc
        .appeler_brut("GET", &chemin, Some(compte), None, &[])
        .await;
    if statut == StatusCode::OK {
        assert_eq!(entetes[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(entetes[header::CACHE_CONTROL], "no-store");
        assert!(octets.starts_with(b"%PDF-1.7"));
    }
    (statut, octets)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_parent_ne_lit_que_les_bulletins_publies_de_ses_enfants() {
    let jeu = Jeu::complet().await;
    let parent = &jeu.ecole.parent;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let (kabila, mbuyi) = (&ids[1], &ids[2]);
    let liste = |eleve: usize| format!("?student_id={}", jeu.ecole.eleves_a[eleve].id);

    // Non publié : il n'existe pas pour la famille.
    let (_, vide) = jeu.appeler("GET", &liste(0), parent, None).await;
    assert_eq!(vide["items"], json!([]));
    assert_eq!(
        jeu.appeler("GET", &chemin(kabila), parent, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(pdf(&jeu, parent, kabila).await.0, StatusCode::NOT_FOUND);
    assert_eq!(jeu.banc.audits("reportcard.downloaded").await, 0);

    jeu.publier(&ids).await;
    for compte in [parent, &jeu.ecole.eleve] {
        let (statut, liste_visible) = jeu.appeler("GET", &liste(0), compte, None).await;
        assert_eq!(statut, StatusCode::OK);
        assert_eq!(liste_visible["items"].as_array().map(Vec::len), Some(1));
        let (statut, detail) = jeu.appeler("GET", &chemin(kabila), compte, None).await;
        assert_eq!(statut, StatusCode::OK);
        assert_eq!(
            detail["actions"],
            json!({ "appraise": false, "review": false, "publish": false, "amend": false })
        );
        assert_eq!(pdf(&jeu, compte, kabila).await.0, StatusCode::OK);
        // Lien non vérifié, ou simple camarade de classe.
        let (_, camarade) = jeu.appeler("GET", &liste(1), compte, None).await;
        assert_eq!(camarade["items"], json!([]));
        assert_eq!(
            jeu.appeler("GET", &chemin(mbuyi), compte, None).await.0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(pdf(&jeu, compte, mbuyi).await.0, StatusCode::NOT_FOUND);
        // Demander toute la classe ne donne que son enfant.
        let (_, classe) = jeu.appeler("GET", &jeu.cible(), compte, None).await;
        assert_eq!(classe["items"].as_array().map(Vec::len), Some(1));
    }
    // Le portail Famille en déduit « bulletin non lu » : une trace par compte.
    let ouvertures: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT actor_user_id, resource_id FROM audit_events
         WHERE tenant_id = $1 AND action = 'reportcard.downloaded' ORDER BY actor_user_id",
    )
    .bind(jeu.banc.tenant)
    .fetch_all(&jeu.banc.admin)
    .await
    .expect("audit");
    let mut attendues = vec![
        (
            parent.user_id,
            kabila.as_str().expect("id").parse().expect("uuid"),
        ),
        (
            jeu.ecole.eleve.user_id,
            kabila.as_str().expect("id").parse().expect("uuid"),
        ),
    ];
    attendues.sort_unstable();
    assert_eq!(ouvertures, attendues);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_ne_voit_que_les_bulletins_de_sa_classe_titulaire() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    // Il enseigne en classe A sans en être titulaire : un bulletin contient les
    // notes des autres cours.
    for enseignant in [&jeu.ecole.enseignant, &jeu.ecole.enseignant_b] {
        let (statut, liste) = jeu.appeler("GET", &jeu.cible(), enseignant, None).await;
        assert_eq!((statut, &liste["items"]), (StatusCode::OK, &json!([])));
        assert_eq!(
            jeu.appeler("GET", &chemin(&ids[0]), enseignant, None)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }
    sqlx::query("UPDATE homeroom_assignments SET class_id = $2 WHERE tenant_id = $1")
        .bind(jeu.banc.tenant)
        .bind(jeu.ecole.classe_a)
        .execute(&jeu.banc.admin)
        .await
        .expect("titulaire");
    let titulaire = &jeu.ecole.enseignant_b;
    let (_, liste) = jeu.appeler("GET", &jeu.cible(), titulaire, None).await;
    assert_eq!(liste["items"].as_array().map(Vec::len), Some(4));
    assert_eq!(pdf(&jeu, titulaire, &ids[0]).await.0, StatusCode::OK);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_operation_exige_sa_permission() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    let lot = json!({ "ids": ids });
    let appreciation = json!({ "conduct": "B", "version": 1 });
    let parent = &jeu.ecole.parent;
    let comptable = jeu.banc.compte("COMPTABLE").await;
    let un = chemin(&ids[1]);
    for compte in [parent, &comptable, &jeu.ecole.enseignant] {
        for (methode, chemin, corps) in [
            ("GET", format!("/checks{}", jeu.cible()), None),
            ("POST", "/generate".to_owned(), Some(jeu.semestre())),
            ("POST", "/review".to_owned(), Some(lot.clone())),
            ("POST", "/publish".to_owned(), Some(lot.clone())),
            (
                "POST",
                format!("{un}/amend"),
                Some(json!({ "reason": "Erreur de saisie" })),
            ),
            ("PUT", format!("{un}/appraisal"), Some(appreciation.clone())),
            (
                "GET",
                format!("/annual?class_id={}", jeu.ecole.classe_a),
                None,
            ),
            ("GET", "/template".to_owned(), None),
            (
                "PUT",
                "/template".to_owned(),
                Some(json!({
                    "annual_aggregation": "annual_weighted_percentage", "settings": {}, "version": 1,
                })),
            ),
        ] {
            let (statut, reponse) = jeu.appeler(methode, &chemin, compte, corps).await;
            assert_eq!(
                statut,
                StatusCode::FORBIDDEN,
                "{methode} {chemin} : {reponse}"
            );
        }
    }
    // Sans `reportcard.read`, même la lecture est refusée ; sans session aussi.
    let (statut, _) = jeu.appeler("GET", &un, &comptable, None).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _, _) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards{un}/pdf"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_ni_bulletin_ni_classe() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    let (_, etranger) = jeu.banc.autre_etablissement().await;
    let un = chemin(&ids[0]);
    for (methode, chemin, corps) in [
        ("GET", un.clone(), None),
        ("GET", format!("/checks{}", jeu.cible()), None),
        (
            "GET",
            format!("/annual?class_id={}", jeu.ecole.classe_a),
            None,
        ),
        ("POST", "/generate".to_owned(), Some(jeu.semestre())),
        ("POST", "/publish".to_owned(), Some(json!({ "ids": ids }))),
        (
            "POST",
            format!("{un}/amend"),
            Some(json!({ "reason": "Erreur de saisie" })),
        ),
        (
            "PUT",
            format!("{un}/appraisal"),
            Some(json!({ "conduct": "B", "version": 1 })),
        ),
    ] {
        let (statut, reponse) = jeu.appeler(methode, &chemin, &etranger, corps).await;
        assert_eq!(
            statut,
            StatusCode::NOT_FOUND,
            "{methode} {chemin} : {reponse}"
        );
    }
    let (_, liste) = jeu.appeler("GET", &jeu.cible(), &etranger, None).await;
    assert_eq!(liste["items"], json!([]));
    assert_eq!(pdf(&jeu, &etranger, &ids[0]).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_pdf_se_regenere_a_l_identique_et_refuse_un_contenu_altere() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let directeur = &jeu.banc.directeur;
    let (_, brouillon) = pdf(&jeu, directeur, &ids[0]).await;
    jeu.publier(&ids).await;
    let (_, publie) = pdf(&jeu, directeur, &ids[0]).await;
    assert_ne!(brouillon, publie);

    // Le nom de l'élève, les notes et le modèle changent : le bulletin publié
    // reste celui du jour de sa publication, à l'octet près.
    sqlx::query("UPDATE persons SET last_name = 'Autre' WHERE id = $1")
        .bind(jeu.ecole.eleves_a[2].personne)
        .execute(&jeu.banc.admin)
        .await
        .expect("personne");
    sqlx::query("DELETE FROM subject_results WHERE tenant_id = $1")
        .bind(jeu.banc.tenant)
        .execute(&jeu.banc.admin)
        .await
        .expect("résultats");
    let (_, encore) = pdf(&jeu, directeur, &ids[0]).await;
    assert_eq!(publie, encore);

    // Toute la classe dans un fichier, une trace par bulletin.
    let avant = jeu.banc.audits("reportcard.downloaded").await;
    let (statut, _, classe) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards/pdf{}", jeu.cible()),
            Some(directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert!(classe.len() > publie.len());
    assert_eq!(jeu.banc.audits("reportcard.downloaded").await, avant + 4);

    // Altération directe en base, protections contournées par le propriétaire.
    let mut tx = jeu.banc.admin.begin().await.expect("transaction");
    sqlx::query("ALTER TABLE report_cards DISABLE TRIGGER report_cards_immuables")
        .execute(&mut *tx)
        .await
        .expect("déclencheur");
    sqlx::query(
        "UPDATE report_cards SET snapshot = jsonb_set(snapshot, '{result,percentage}', '\"99\"')
         WHERE id = $1::uuid",
    )
    .bind(ids[0].as_str())
    .execute(&mut *tx)
    .await
    .expect("altération");
    sqlx::query("ALTER TABLE report_cards ENABLE TRIGGER report_cards_immuables")
        .execute(&mut *tx)
        .await
        .expect("déclencheur");
    tx.commit().await.expect("validation");
    let detail = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert_eq!(detail["checksum_valid"], false);
    assert_eq!(pdf(&jeu, directeur, &ids[0]).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_exige_une_classe_ou_un_eleve() {
    let jeu = Jeu::nouveau().await;
    jeu.refuser("GET", "", None, (422, "VALIDATION_ERROR"))
        .await;
    let cible = format!("{}&type=final", jeu.cible());
    jeu.refuser("GET", &cible, None, (422, "VALIDATION_ERROR"))
        .await;
}
