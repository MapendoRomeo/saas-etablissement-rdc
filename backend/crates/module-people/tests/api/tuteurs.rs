use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{banc, creer, dernier_audit, id, nouvel_eleve, refuse};

async fn lien_non_verifie(banc: &socle::banc::Banc, eleve: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM guardian_students WHERE student_id = $1 AND verified_at IS NULL",
    )
    .bind(eleve)
    .fetch_one(&banc.admin)
    .await
    .expect("lien non vérifié")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_tuteur_existant_se_recherche_et_se_reutilise() {
    let (banc, ecole) = banc().await;
    let eleve = creer(&banc, nouvel_eleve("Ilunga", "Élodie")).await;
    let tuteur = &eleve["guardians"][0];
    for recherche in ["ilunga%20mere", "0812345678", "81%20234", "%2B243812345678"] {
        let (statut, liste) = banc
            .appeler(
                "GET",
                &format!("/api/v1/guardians?q={recherche}"),
                &banc.directeur,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::OK);
        assert_eq!(liste["total"], 1, "{recherche} : {liste}");
        assert_eq!(liste["items"][0]["id"], tuteur["guardian_id"]);
        assert_eq!(
            liste["items"][0]["children"][0]["student"]["display_name"],
            "Ilunga Élodie"
        );
    }
    // Un numéro repris d'un ancien fichier, avec espaces, se retrouve aussi.
    sqlx::query("UPDATE persons SET phone = '+243 990 155 201' WHERE user_id = $1")
        .bind(ecole.parent.user_id)
        .execute(&banc.admin)
        .await
        .expect("téléphone");
    let (_, liste) = banc
        .appeler(
            "GET",
            "/api/v1/guardians?q=0990155201",
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(liste["items"][0]["id"], json!(ecole.tuteur_id));
    let chemin = format!("/api/v1/students/{}/guardians", ecole.eleves_b[0].id);
    let saisie = json!({
        "guardian_id": tuteur["guardian_id"], "relationship_type": "uncle_aunt",
    });
    let (statut, lien) = banc
        .appeler("POST", &chemin, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{lien}");
    // Premier tuteur de cet élève : principal d'office, et à vérifier.
    assert_eq!(
        (&lien["is_primary"], &lien["verified"]),
        (&json!(true), &json!(false))
    );
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "GUARDIAN_ALREADY_LINKED"),
    )
    .await;
    let (_, fiche) = banc
        .appeler(
            "GET",
            &format!(
                "/api/v1/guardians/{}",
                tuteur["guardian_id"].as_str().expect("id")
            ),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(fiche["children"].as_array().map(Vec::len), Some(2));
    assert_eq!(banc.audits("guardian.created").await, 1);
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(json!({ "guardian_id": Uuid::now_v7(), "relationship_type": "other" })),
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_familles_se_trient_par_leurs_colonnes() {
    let (banc, ecole) = banc().await;
    // Une seconde famille : un enfant de plus, un autre téléphone, aucun compte.
    let mut saisie = nouvel_eleve("Zola", "Un");
    saisie["guardians"][0]["phone"] = json!("0999 999 999");
    let premier = crate::creer(&banc, saisie).await;
    let tuteur = premier["guardians"][0]["guardian_id"].clone();
    for prenom in ["Deux", "Trois"] {
        let mut saisie = nouvel_eleve("Zola", prenom);
        saisie["guardians"] = json!([{ "guardian_id": tuteur, "relationship_type": "mother" }]);
        crate::creer(&banc, saisie).await;
    }
    let premiers = async |tri: &str| {
        let (statut, liste) = banc
            .appeler(
                "GET",
                &format!("/api/v1/guardians?sort={tri}"),
                &banc.directeur,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{liste}");
        assert_eq!(liste["total"], 2, "{tri}");
        id(&liste["items"][0]["id"])
    };
    let (connu, nouveau) = (ecole.tuteur_id, id(&tuteur));
    for (tri, attendu) in [
        ("name", connu),
        ("-name", nouveau),
        ("children", connu),
        ("-children", nouveau),
        ("-account", connu),
        ("account", nouveau),
        ("-phone", nouveau),
    ] {
        assert_eq!(premiers(tri).await, attendu, "{tri}");
    }
    refuse(
        &banc,
        "GET",
        "/api/v1/guardians?sort=email",
        &banc.directeur,
        None,
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_tuteur_homonyme_est_signale_avant_creation() {
    let (banc, ecole) = banc().await;
    let chemin = format!("/api/v1/students/{}/guardians", ecole.eleves_b[0].id);
    let mut saisie = json!({
        "last_name": "KABILA", "first_name": "irene", "relationship_type": "guardian",
        "phone": "0990000001",
    });
    // La fiche du banc n'est pas normalisée ; on lui donne sa vraie clé.
    sqlx::query("UPDATE persons SET search_name = 'kabila irene' WHERE user_id = $1")
        .bind(ecole.parent.user_id)
        .execute(&banc.admin)
        .await
        .expect("clé de recherche");
    let reponse = refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "POSSIBLE_DUPLICATE"),
    )
    .await;
    let trouve = &reponse["data"]["guardian_duplicates"][0];
    assert_eq!(trouve["index"], 0);
    assert_eq!(trouve["matches"][0]["id"], json!(ecole.tuteur_id));
    saisie["confirm_duplicate"] = json!(true);
    let (statut, _) = banc
        .appeler("POST", &chemin, &banc.directeur, Some(saisie))
        .await;
    assert_eq!(statut, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_verification_ouvre_l_acces_et_la_fin_du_lien_le_coupe() {
    let (banc, ecole) = banc().await;
    let benoit = ecole.eleves_a[1].id;
    let fiche = format!("/api/v1/students/{benoit}");
    let lien = lien_non_verifie(&banc, benoit).await;
    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND");
    refuse(&banc, "GET", &fiche, &ecole.parent, None, absent).await;

    let verifier = format!("/api/v1/guardians/links/{lien}/verify");
    let (statut, corps) = banc.appeler("POST", &verifier, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["verified"], true);
    assert_eq!(corps["account"]["status"], "active");
    assert_eq!(corps["account_email"], ecole.parent.email);
    assert_eq!(
        banc.appeler("GET", &fiche, &ecole.parent, None).await.0,
        StatusCode::OK
    );
    // Une seconde vérification ne change rien et n'écrit pas d'audit.
    banc.appeler("POST", &verifier, &banc.directeur, None).await;
    assert_eq!(banc.audits("guardian.verified").await, 1);

    let (statut, restants) = banc
        .appeler(
            "DELETE",
            &format!("/api/v1/guardians/links/{lien}"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(restants["items"], json!([]));
    refuse(&banc, "GET", &fiche, &ecole.parent, None, absent).await;
    assert_eq!(banc.audits("guardian.unlinked").await, 1);
    refuse(
        &banc,
        "POST",
        &verifier,
        &banc.directeur,
        None,
        (StatusCode::CONFLICT, "LINK_ENDED"),
    )
    .await;

    // Rouvrir le lien remet la vérification à zéro.
    let (statut, rouvert) = banc
        .appeler(
            "POST",
            &format!("{fiche}/guardians"),
            &banc.directeur,
            Some(json!({ "guardian_id": ecole.tuteur_id, "relationship_type": "mother" })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{rouvert}");
    assert_eq!(rouvert["link_id"], json!(lien));
    assert_eq!(rouvert["verified"], false);
    refuse(&banc, "GET", &fiche, &ecole.parent, None, absent).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_garde_toujours_un_seul_tuteur_principal() {
    let (banc, _) = banc().await;
    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["guardians"] = json!([
        { "last_name": "Ilunga", "first_name": "Marc", "relationship_type": "father", "phone": "0810000001" },
        { "last_name": "Ilunga", "first_name": "Rose", "relationship_type": "mother" },
    ]);
    let eleve = creer(&banc, saisie.clone()).await;
    let fiche = format!("/api/v1/students/{}", eleve["id"].as_str().expect("id"));
    let lien = |rang: usize| {
        format!(
            "/api/v1/guardians/links/{}",
            eleve["guardians"][rang]["link_id"].as_str().expect("lien")
        )
    };
    refuse(
        &banc,
        "PUT",
        &lien(0),
        &banc.directeur,
        Some(json!({ "is_primary": false })),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    let (statut, corps) = banc
        .appeler(
            "PUT",
            &lien(1),
            &banc.directeur,
            Some(json!({ "is_primary": true, "is_legal": true, "relationship_type": "guardian" })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["relationship_type"], "guardian");
    let principaux = async || {
        let (_, corps) = banc.appeler("GET", &fiche, &banc.directeur, None).await;
        corps["guardians"]
            .as_array()
            .expect("tuteurs")
            .iter()
            .filter(|tuteur| tuteur["is_primary"] == true)
            .map(|tuteur| tuteur["person"]["first_name"].clone())
            .collect::<Vec<Value>>()
    };
    assert_eq!(principaux().await, [json!("Rose")]);
    // Le principal retiré est remplacé par le plus ancien tuteur restant.
    banc.appeler("DELETE", &lien(1), &banc.directeur, None)
        .await;
    assert_eq!(principaux().await, [json!("Marc")]);

    saisie["first_name"] = json!("Autre");
    saisie["confirm_duplicate"] = json!(true);
    saisie["guardians"][0]["is_primary"] = json!(true);
    saisie["guardians"][1]["is_primary"] = json!(true);
    refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(saisie),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_coordonnees_sont_controlees_normalisees_et_auditees() {
    let (banc, ecole) = banc().await;
    let chemin = format!("/api/v1/guardians/{}", ecole.tuteur_id);
    let mut saisie = json!({
        "last_name": "Kabila", "first_name": "Irène", "phone": "12", "email": "pas une adresse",
        "occupation": "Infirmière", "version": 1,
    });
    let reponse = refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(crate::details(&reponse).len(), 2);
    saisie["phone"] = json!("00243 99 123 45 67");
    saisie["email"] = json!("Irene@Exemple.cd");
    let (statut, corps) = banc
        .appeler("PUT", &chemin, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["phone"], "+243991234567");
    assert_eq!(corps["email"], "irene@exemple.cd");
    assert_eq!(corps["version"], 2);
    let (_, apres) = dernier_audit(&banc, "guardian.updated").await;
    let apres = apres.expect("après");
    assert_eq!(apres["occupation"], "Infirmière");
    assert_eq!(apres["phone"], "••••67");
    assert_eq!(apres["email"], "i***@exemple.cd");
    refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_familles_ne_sont_visibles_que_du_personnel_habilite() {
    let (banc, ecole) = banc().await;
    let comptable = banc.compte("COMPTABLE").await;
    let (statut, liste) = banc
        .appeler("GET", "/api/v1/guardians", &comptable, None)
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(liste["total"], 1);
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN");
    for compte in [&ecole.enseignant, &ecole.parent, &ecole.eleve] {
        refuse(&banc, "GET", "/api/v1/guardians", compte, None, interdit).await;
    }
    let fiche = format!("/api/v1/guardians/{}", ecole.tuteur_id);
    let lien = lien_non_verifie(&banc, ecole.eleves_a[1].id).await;
    for (methode, chemin) in [
        ("PUT", fiche.clone()),
        ("POST", format!("{fiche}/account")),
        ("PUT", format!("/api/v1/guardians/links/{lien}")),
        ("DELETE", format!("/api/v1/guardians/links/{lien}")),
        ("POST", format!("/api/v1/guardians/links/{lien}/verify")),
    ] {
        refuse(
            &banc,
            methode,
            &chemin,
            &comptable,
            Some(json!({})),
            interdit,
        )
        .await;
    }
    // Filtres de l'écran Familles.
    for (filtre, attendu) in [
        ("account=active", 1),
        ("account=none", 0),
        ("unverified=true", 1),
        ("unverified=false", 0),
    ] {
        let (_, liste) = banc
            .appeler(
                "GET",
                &format!("/api/v1/guardians?{filtre}"),
                &comptable,
                None,
            )
            .await;
        assert_eq!(liste["total"], attendu, "{filtre}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_ne_rattache_que_les_tuteurs_de_ses_classes() {
    let (banc, ecole) = banc().await;
    // Le tuteur du jeu n'a d'enfants qu'en classe A.
    let adjoint = banc.compte_limite("DIRECTEUR", ecole.classe_b).await;
    let directeur = banc.compte("DIRECTEUR").await;
    let chemin = |eleve: Uuid| format!("/api/v1/students/{eleve}/guardians");
    let lien = json!({ "guardian_id": ecole.tuteur_id, "relationship_type": "mother" });
    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND");
    let premier = chemin(ecole.eleves_b[0].id);
    refuse(
        &banc,
        "POST",
        &premier,
        &adjoint,
        Some(lien.clone()),
        absent,
    )
    .await;
    let mut inscrit = nouvel_eleve("Ilunga", "Élodie");
    inscrit["class_id"] = json!(ecole.classe_b);
    inscrit["guardians"] = json!([lien]);
    refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &adjoint,
        Some(inscrit.clone()),
        absent,
    )
    .await;
    assert_eq!(banc.audits("guardian.linked").await, 0);

    // Rattaché par un rôle d'école entière, il devient un tuteur de la classe B.
    let (statut, corps) = banc
        .appeler("POST", &premier, &directeur, Some(lien.clone()))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin(ecole.eleves_b[1].id),
            &adjoint,
            Some(lien.clone()),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let (statut, corps) = banc
        .appeler("POST", "/api/v1/students", &adjoint, Some(inscrit))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}
