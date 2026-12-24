use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use crate::{banc, creer, dernier_audit, id, noms, nouvel_eleve, refuse};

const MOT_DE_PASSE: &str = "Fleuve-Congo-2026-tuteur";

/// Élève et mère au lien vérifié, prête à être invitée.
async fn mere_verifiee(banc: &Banc, prenom: &str) -> (Uuid, Uuid) {
    let eleve = creer(banc, nouvel_eleve("Ilunga", prenom)).await;
    let lien = eleve["guardians"][0]["link_id"].as_str().expect("lien");
    let (statut, _) = banc
        .appeler(
            "POST",
            &format!("/api/v1/guardians/links/{lien}/verify"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    (id(&eleve["id"]), id(&eleve["guardians"][0]["guardian_id"]))
}

/// Jeton du dernier lien d'activation remis à cette adresse.
fn jeton_recu(banc: &Banc, adresse: &str) -> String {
    banc.emails
        .messages()
        .iter()
        .rev()
        .find(|message| message.destinataire == adresse)
        .and_then(|message| message.corps_texte.split("token=").nth(1))
        .and_then(|suite| suite.split_whitespace().next())
        .expect("lien d'activation")
        .to_string()
}

/// Accepte l'invitation comme le ferait la famille, puis ouvre une session.
async fn accepter(banc: &Banc, adresse: &str) -> Compte {
    let jeton = jeton_recu(banc, adresse);
    let (statut, _, octets) = banc
        .appeler_brut(
            "POST",
            "/api/v1/invitations/accept",
            None,
            Some(json!({ "token": jeton, "password": MOT_DE_PASSE })),
            &[],
        )
        .await;
    let corps: Value = serde_json::from_slice(&octets).expect("JSON");
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let (user_id, membership_id) = (id(&corps["user_id"]), id(&corps["membership_id"]));
    let session = socle::session::creer_session(
        &banc.etat,
        user_id,
        banc.tenant,
        membership_id,
        None,
        Some("test"),
    )
    .await
    .unwrap_or_else(|_| panic!("session refusée"));
    Compte {
        user_id,
        membership_id,
        email: adresse.to_string(),
        jeton: format!("Bearer {}", session.access_token),
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_invitation_acceptee_ouvre_le_dossier_de_l_enfant_et_lui_seul() {
    let (banc, ecole) = banc().await;
    let (eleve, tuteur) = mere_verifiee(&banc, "Élodie").await;
    let chemin = format!("/api/v1/guardians/{tuteur}/account");
    let adresse = format!("mere-{}@exemple.cd", tuteur.simple());
    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin,
            &banc.directeur,
            Some(json!({ "email": adresse })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["status"], "invited");
    assert_eq!(corps["email_sent"], true);
    assert_eq!(corps["guardian"]["account"]["status"], "invited");
    // Le jeton d'activation ne quitte jamais l'e-mail.
    assert!(!corps.to_string().contains(&jeton_recu(&banc, &adresse)));

    let parent = accepter(&banc, &adresse).await;
    let rattache: Option<Uuid> = sqlx::query_scalar(
        "SELECT p.user_id FROM guardians g JOIN persons p ON p.id = g.person_id WHERE g.id = $1",
    )
    .bind(tuteur)
    .fetch_one(&banc.admin)
    .await
    .expect("personne");
    assert_eq!(rattache, Some(parent.user_id));
    assert_eq!(banc.audits("person.account_linked").await, 1);
    let (_, apres) = dernier_audit(&banc, "person.account_linked").await;
    assert_eq!(apres.expect("après")["user_id"], json!(parent.user_id));

    let (_, liste) = banc.appeler("GET", "/api/v1/students", &parent, None).await;
    assert_eq!(noms(&liste), ["Ilunga Élodie"]);
    let (statut, _) = banc
        .appeler("GET", &format!("/api/v1/students/{eleve}"), &parent, None)
        .await;
    assert_eq!(statut, StatusCode::OK);
    refuse(
        &banc,
        "GET",
        &format!("/api/v1/students/{}", ecole.eleves_a[0].id),
        &parent,
        None,
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(json!({ "email": "autre@exemple.cd" })),
        (StatusCode::CONFLICT, "ACCOUNT_ALREADY_LINKED"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_nouvelle_invitation_remplace_la_precedente() {
    let (banc, _) = banc().await;
    let (_, tuteur) = mere_verifiee(&banc, "Élodie").await;
    let chemin = format!("/api/v1/guardians/{tuteur}/account");
    let premiere = format!("faute-{}@exemple.cd", tuteur.simple());
    let seconde = format!("mere-{}@exemple.cd", tuteur.simple());
    for adresse in [&premiere, &seconde] {
        let (statut, corps) = banc
            .appeler(
                "POST",
                &chemin,
                &banc.directeur,
                Some(json!({ "email": adresse })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
    }
    // L'adresse erronée peut activer un compte, mais n'ouvre aucun dossier.
    let inconnu = accepter(&banc, &premiere).await;
    let (_, liste) = banc
        .appeler("GET", "/api/v1/students", &inconnu, None)
        .await;
    assert_eq!(liste["total"], 0);
    let parent = accepter(&banc, &seconde).await;
    let (_, liste) = banc.appeler("GET", "/api/v1/students", &parent, None).await;
    assert_eq!(noms(&liste), ["Ilunga Élodie"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_non_verifie_n_ouvre_pas_d_acces() {
    let (banc, _) = banc().await;
    let eleve = creer(&banc, nouvel_eleve("Ilunga", "Élodie")).await;
    let tuteur = eleve["guardians"][0]["guardian_id"]
        .as_str()
        .expect("tuteur");
    let chemin = format!("/api/v1/guardians/{tuteur}/account");
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(json!({ "email": "mere@exemple.cd" })),
        (StatusCode::CONFLICT, "LINK_NOT_VERIFIED"),
    )
    .await;
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(json!({ "email": "mere@" })),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert!(banc.emails.messages().is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_parent_garde_un_seul_compte_et_une_seule_fiche() {
    let (banc, ecole) = banc().await;
    let (eleve, tuteur) = mere_verifiee(&banc, "Élodie").await;
    let chemin = format!("/api/v1/guardians/{tuteur}/account");
    let mut saisie = json!({ "email": ecole.enseignant.email });
    let reponse = refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "ACCOUNT_IS_MEMBER"),
    )
    .await;
    assert_eq!(reponse["data"]["display_name"], "Kalala Grâce");
    saisie["confirm_existing"] = json!(true);
    let (statut, corps) = banc
        .appeler("POST", &chemin, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "linked");
    assert_eq!(corps["guardian"]["person"]["display_name"], "Kalala Grâce");
    assert_eq!(corps["guardian"]["phone"], "+243812345678");
    assert_eq!(
        corps["guardian"]["children"][0]["student"]["id"],
        json!(eleve)
    );
    let orphelines: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM persons WHERE tenant_id = $1 AND first_name = 'Mère de Élodie'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("décompte");
    assert_eq!(orphelines, 0);
    assert_eq!(banc.audits("person.account_linked").await, 1);

    // Un e-mail = un compte : un second tuteur doit utiliser le sien.
    let mut autre = nouvel_eleve("Ngoy", "Sarah");
    autre["birth_date"] = json!("2011-01-01");
    let autre = creer(&banc, autre).await;
    let lien = autre["guardians"][0]["link_id"].as_str().expect("lien");
    banc.appeler(
        "POST",
        &format!("/api/v1/guardians/links/{lien}/verify"),
        &banc.directeur,
        None,
    )
    .await;
    let second = autre["guardians"][0]["guardian_id"]
        .as_str()
        .expect("tuteur");
    refuse(
        &banc,
        "POST",
        &format!("/api/v1/guardians/{second}/account"),
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "ACCOUNT_LINKED_TO_OTHER_PERSON"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_membre_sans_fiche_est_rattache_apres_confirmation() {
    let (banc, _) = banc().await;
    let (eleve, tuteur) = mere_verifiee(&banc, "Élodie").await;
    let membre = banc.compte("PARENT").await;
    let chemin = format!("/api/v1/guardians/{tuteur}/account");
    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin,
            &banc.directeur,
            Some(json!({ "email": membre.email, "confirm_existing": true })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["guardian"]["account"]["email"], membre.email);
    let (statut, _) = banc
        .appeler("GET", &format!("/api/v1/students/{eleve}"), &membre, None)
        .await;
    assert_eq!(statut, StatusCode::OK);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_invite_ne_voit_que_lui_meme() {
    let (banc, ecole) = banc().await;
    let eleve = creer(&banc, nouvel_eleve("Ilunga", "Élodie")).await;
    let eleve_id = id(&eleve["id"]);
    let chemin = format!("/api/v1/students/{eleve_id}/account");
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(json!({ "email": ecole.parent.email })),
        (StatusCode::CONFLICT, "ACCOUNT_LINKED_TO_OTHER_PERSON"),
    )
    .await;
    let adresse = format!("eleve-{}@exemple.cd", eleve_id.simple());
    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin,
            &banc.directeur,
            Some(json!({ "email": adresse })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["student"]["account"]["status"], "invited");
    let compte = accepter(&banc, &adresse).await;
    let (_, liste) = banc.appeler("GET", "/api/v1/students", &compte, None).await;
    assert_eq!(noms(&liste), ["Ilunga Élodie"]);
    // L'état du compte ne se lit qu'avec le droit de modifier l'élève.
    let fiche = format!("/api/v1/students/{eleve_id}");
    let (_, vue) = banc.appeler("GET", &fiche, &compte, None).await;
    assert_eq!(vue["account"], Value::Null);
    let (_, vue) = banc.appeler("GET", &fiche, &banc.directeur, None).await;
    assert_eq!(vue["account"]["status"], "active");
    assert_eq!(vue["account"]["email"], adresse);
}
