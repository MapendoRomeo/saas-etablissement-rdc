//! Documents d'une classe (FR-DOC-001) : internes à l'équipe, ou partagés avec les
//! familles des élèves qui y sont inscrits, et avec elles seules.

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use crate::acces::visibles;
use crate::faux_services::Clamd;
use crate::{Atelier, CHEMIN, avec, saisie};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_document_partage_avec_une_classe_se_lit_par_ses_familles_seulement() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let enfant = &ecole.eleves_a[0];
    let partager = |classe, categorie| {
        avec(
            saisie("class", Some(classe), categorie),
            json!({ "access_level": "family" }),
        )
    };
    // L'enseignante partage un support avec les familles de sa classe.
    let fournitures = atelier
        .deposer_et_analyser(
            &ecole.enseignant,
            partager(ecole.classe_a, "course_material"),
        )
        .await;
    let interne = atelier
        .deposer_et_analyser(
            &banc.directeur,
            saisie("class", Some(ecole.classe_a), "regulation"),
        )
        .await;
    let autre_classe = atelier
        .deposer_et_analyser(&banc.directeur, partager(ecole.classe_b, "regulation"))
        .await;
    for lecteur in [&ecole.parent, &ecole.eleve] {
        assert_eq!(visibles(&atelier, lecteur, "").await, [fournitures]);
        // Le dossier de l'enfant le montre aussi : c'est là que la famille cherche.
        let de_l_enfant = format!("&owner_type=student&owner_id={}", enfant.id);
        assert_eq!(
            visibles(&atelier, lecteur, &de_l_enfant).await,
            [fournitures]
        );
        assert_eq!(
            atelier.telecharger(lecteur, fournitures).await.0,
            StatusCode::OK
        );
        for ferme in [interne, autre_classe] {
            assert_eq!(atelier.lire(lecteur, ferme).await.0, StatusCode::NOT_FOUND);
            assert_eq!(
                atelier.telecharger(lecteur, ferme).await.0,
                StatusCode::NOT_FOUND
            );
        }
    }
    let (_, document) = atelier.lire(&ecole.parent, fournitures).await;
    assert_eq!(document["owner"]["label"], "1re Électronique A");
    assert!(document["uploaded_by"].is_null());
    assert_eq!(
        banc.notifications(&ecole.parent, "document.available")
            .await
            .len(),
        1,
        "la famille est prévenue une fois, pour sa classe seulement"
    );

    // Le dossier de l'élève, vu par l'école, ne montre que ses propres pièces.
    let du_dossier = format!("&owner_type=student&owner_id={}", enfant.id);
    assert!(
        visibles(&atelier, &banc.directeur, &du_dossier)
            .await
            .is_empty()
    );
    let de_la_classe = format!("&owner_type=class&owner_id={}", ecole.classe_a);
    let mut attendus = vec![fournitures, interne];
    attendus.sort();
    assert_eq!(
        visibles(&atelier, &banc.directeur, &de_la_classe).await,
        attendus
    );

    // Parti de la classe, l'enfant n'en reçoit plus rien.
    sqlx::query(
        "UPDATE enrollments SET status = 'withdrawn', exit_date = current_date,
                exit_reason = 'Départ' WHERE id = $1",
    )
    .bind(enfant.inscription)
    .execute(&banc.admin)
    .await
    .expect("départ");
    assert!(visibles(&atelier, &ecole.parent, "").await.is_empty());
    assert_eq!(
        atelier.telecharger(&ecole.parent, fournitures).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_famille_ne_depose_ni_ne_supprime_un_document_de_classe() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let partage = avec(
        saisie("class", Some(ecole.classe_a), "regulation"),
        json!({ "access_level": "family" }),
    );
    let id: Uuid = atelier
        .deposer_et_analyser(&banc.directeur, partage.clone())
        .await;
    let (statut, _) = atelier.demander(&ecole.parent, partage).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (statut, _) = banc
        .appeler("DELETE", &format!("{CHEMIN}/{id}"), &ecole.parent, None)
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    // Une autre école ne voit pas la classe, encore moins ses documents.
    let (_, etranger) = banc.autre_etablissement().await;
    assert_eq!(atelier.lire(&etranger, id).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_se_trie_par_ses_colonnes_et_garde_son_ordre_par_defaut() {
    let atelier = Atelier::nouveau(Some(Clamd::Normal)).await;
    let banc = &atelier.banc;
    let ecole = banc.ecole().await;
    let titre = |base, titre: &str| avec(base, json!({ "title": titre }));
    let reglement = atelier
        .deposer_et_analyser(
            &banc.directeur,
            titre(saisie("school", None, "regulation"), "Règlement"),
        )
        .await;
    let horaire = atelier
        .deposer_et_analyser(
            &banc.directeur,
            titre(saisie("class", Some(ecole.classe_a), "other"), "Écolage"),
        )
        .await;
    let attestation = atelier
        .deposer_et_analyser(
            &banc.directeur,
            titre(
                saisie("student", Some(ecole.eleves_a[0].id), "certificate"),
                "Zone",
            ),
        )
        .await;
    let ordre = async |tri: &str| -> Vec<Uuid> {
        let (statut, corps) = banc
            .appeler("GET", &format!("{CHEMIN}{tri}"), &banc.directeur, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["items"]
            .as_array()
            .expect("liste")
            .iter()
            .map(crate::identifiant)
            .collect()
    };
    // Du plus récent au plus ancien, comme avant ; un tri inconnu n'y change rien.
    let recents = [attestation, horaire, reglement];
    assert_eq!(ordre("").await, recents);
    assert_eq!(ordre("?sort=inconnu").await, recents);
    assert_eq!(ordre("?sort=-created_at").await, recents);
    assert_eq!(
        ordre("?sort=created_at").await,
        [reglement, horaire, attestation]
    );
    // « Écolage » se range à E, sans tenir compte de l'accent.
    assert_eq!(
        ordre("?sort=title").await,
        [horaire, reglement, attestation]
    );
    assert_eq!(
        ordre("?sort=-title").await,
        [attestation, reglement, horaire]
    );
    // « Attestation… », « Autre document », « Règlement… » : l'ordre des libellés.
    assert_eq!(
        ordre("?sort=category").await,
        [attestation, horaire, reglement]
    );
    // « 1re Électronique A », puis « Kabila Aline » ; l'école, sans nom, à la fin.
    assert_eq!(
        ordre("?sort=owner").await,
        [horaire, attestation, reglement]
    );
}
