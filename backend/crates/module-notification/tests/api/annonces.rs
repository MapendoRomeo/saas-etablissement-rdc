use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use crate::banc;

const CHEMIN: &str = "/api/v1/notifications/announcements";

fn annonce(class_ids: &[Uuid], roles: &[&str]) -> Value {
    json!({
        "title": "Réunion des parents",
        "body": "La réunion a lieu samedi à 9 h dans la grande salle.",
        "class_ids": class_ids,
        "roles": roles,
    })
}

async fn non_lues(banc: &Banc, compte: &Compte) -> i64 {
    let (_, corps) = banc
        .appeler("GET", "/api/v1/notifications/count", compte, None)
        .await;
    corps["unread"].as_i64().expect("compteur")
}

/// Limite le rôle d'un compte à une classe.
async fn limiter(banc: &Banc, compte: &Compte, classe: Uuid) {
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), tenant_id, id, 'class', $3 FROM membership_role_assignments
         WHERE tenant_id = $1 AND membership_id = $2",
    )
    .bind(banc.tenant)
    .bind(compte.membership_id)
    .bind(classe)
    .execute(&banc.admin)
    .await
    .expect("portée");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annonce_de_classe_atteint_tuteurs_verifies_et_eleves() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let etranger_a_la_classe = banc.compte("PARENT").await;
    let (statut, corps) = banc
        .appeler(
            "POST",
            CHEMIN,
            &banc.directeur,
            Some(annonce(&[ecole.classe_a], &[])),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    // Le parent vérifié et le compte élève ; ni les enseignants, ni les autres.
    assert_eq!(corps["recipient_count"], 2);
    assert_eq!(corps["classes"][0]["display_name"], "1re Électronique A");
    assert_eq!(corps["author"]["user_id"], json!(banc.directeur.user_id));
    assert_eq!(non_lues(&banc, &ecole.parent).await, 1);
    assert_eq!(non_lues(&banc, &ecole.eleve).await, 1);
    assert_eq!(non_lues(&banc, &ecole.enseignant).await, 0);
    assert_eq!(non_lues(&banc, &etranger_a_la_classe).await, 0);
    assert_eq!(banc.audits("notification.sent").await, 1);

    let (_, boite) = banc
        .appeler("GET", "/api/v1/notifications", &ecole.parent, None)
        .await;
    assert_eq!(
        boite["items"][0]["notification_type"],
        "announcement.published"
    );
    assert_eq!(boite["items"][0]["data"]["announcement_id"], corps["id"]);

    let (statut, corps) = banc
        .appeler(
            "POST",
            CHEMIN,
            &banc.directeur,
            Some(annonce(&[ecole.classe_a], &["ENSEIGNANT"])),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(
        corps["recipient_count"], 2,
        "les deux enseignants de la classe A"
    );
    assert_eq!(non_lues(&banc, &ecole.parent).await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annonce_par_role_atteint_tous_ses_membres_actifs() {
    let banc = banc().await;
    let (comptable, parent) = (banc.compte("COMPTABLE").await, banc.compte("PARENT").await);
    let (_, etranger) = banc.autre_etablissement().await;
    let (statut, corps) = banc
        .appeler(
            "POST",
            &format!("{CHEMIN}/preview"),
            &banc.directeur,
            Some(json!({ "roles": ["COMPTABLE"] })),
        )
        .await;
    assert_eq!(
        (statut, &corps["recipient_count"]),
        (StatusCode::OK, &1.into())
    );
    assert_eq!(
        non_lues(&banc, &comptable).await,
        0,
        "un aperçu n'envoie rien"
    );

    let (statut, corps) = banc
        .appeler(
            "POST",
            CHEMIN,
            &banc.directeur,
            Some(annonce(&[], &["COMPTABLE"])),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(corps["roles"][0]["name"], "Comptable");
    assert_eq!(non_lues(&banc, &comptable).await, 1);
    assert_eq!(non_lues(&banc, &parent).await, 0);
    assert_eq!(non_lues(&banc, &etranger).await, 0);

    let (_, historique) = banc.appeler("GET", CHEMIN, &banc.directeur, None).await;
    assert_eq!(historique["total"], 1);
    assert_eq!(historique["items"][0]["title"], "Réunion des parents");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_n_ecrit_qu_a_celle_ci() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let directeur = banc.compte("DIRECTEUR").await;
    limiter(&banc, &directeur, ecole.classe_a).await;

    let (statut, corps) = banc
        .appeler(
            "POST",
            CHEMIN,
            &directeur,
            Some(annonce(&[ecole.classe_b], &[])),
        )
        .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::NOT_FOUND, &"NOT_FOUND".into())
    );
    let (statut, corps) = banc
        .appeler("POST", CHEMIN, &directeur, Some(annonce(&[], &["PARENT"])))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "ANNOUNCEMENT_SCOPE");
    let (statut, _) = banc
        .appeler(
            "POST",
            CHEMIN,
            &directeur,
            Some(annonce(&[ecole.classe_a], &["PARENT"])),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(non_lues(&banc, &ecole.parent).await, 1);

    let (_, cibles) = banc
        .appeler("GET", &format!("{CHEMIN}/targets"), &directeur, None)
        .await;
    assert_eq!(cibles["whole_school"], false);
    assert_eq!(cibles["classes"].as_array().expect("classes").len(), 1);
    assert_eq!(cibles["classes"][0]["id"], json!(ecole.classe_a));
    // Son historique ne montre que ses propres annonces.
    banc.appeler(
        "POST",
        CHEMIN,
        &banc.directeur,
        Some(annonce(&[ecole.classe_a], &[])),
    )
    .await;
    let (_, historique) = banc.appeler("GET", CHEMIN, &directeur, None).await;
    assert_eq!(historique["total"], 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_annonces_exigent_la_permission_et_l_etablissement_courant() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    for refuse in [&ecole.parent, &ecole.eleve, &ecole.enseignant] {
        for (methode, chemin, corps) in [
            (
                "POST",
                CHEMIN.to_string(),
                Some(annonce(&[ecole.classe_a], &[])),
            ),
            ("GET", CHEMIN.to_string(), None),
            ("GET", format!("{CHEMIN}/targets"), None),
            (
                "POST",
                format!("{CHEMIN}/preview"),
                Some(json!({ "roles": ["PARENT"] })),
            ),
        ] {
            let (statut, _) = banc.appeler(methode, &chemin, refuse, corps).await;
            assert_eq!(statut, StatusCode::FORBIDDEN, "{methode} {chemin}");
        }
    }
    let (_, etranger) = banc.autre_etablissement().await;
    let (statut, _) = banc
        .appeler(
            "POST",
            CHEMIN,
            &etranger,
            Some(annonce(&[ecole.classe_a], &[])),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    assert_eq!(non_lues(&banc, &ecole.parent).await, 0);
    assert_eq!(banc.audits("notification.sent").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annonce_invalide_ou_sans_destinataire_n_est_pas_envoyee() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let invalides = [
        (
            json!({ "title": "", "body": "x", "roles": ["PARENT"] }),
            "title",
        ),
        (
            json!({ "title": "x", "body": "a".repeat(1001), "roles": ["PARENT"] }),
            "body",
        ),
        (json!({ "title": "x", "body": "x" }), "class_ids"),
        (
            json!({ "title": "x", "body": "x", "roles": ["SUPER_ADMIN"] }),
            "roles",
        ),
        (
            json!({ "title": "x", "body": "x", "class_ids": [ecole.classe_a], "roles": ["COMPTABLE"] }),
            "roles",
        ),
        (
            json!({ "title": "x", "body": "x", "roles": ["PARENT"], "link": "https://ailleurs.example" }),
            "link",
        ),
        (
            json!({ "title": "x", "body": "x", "roles": ["PARENT"], "link": "//ailleurs.example" }),
            "link",
        ),
    ];
    for (saisie, champ) in invalides {
        let (statut, corps) = banc
            .appeler("POST", CHEMIN, &banc.directeur, Some(saisie))
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{champ}");
        assert!(
            corps["details"][0]
                .as_str()
                .expect("détail")
                .starts_with(champ),
            "{champ} : {corps}"
        );
    }
    let (statut, corps) = banc
        .appeler(
            "POST",
            CHEMIN,
            &banc.directeur,
            Some(annonce(&[], &["BIBLIOTHECAIRE"])),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(corps["code"], "NO_RECIPIENT");
    let (_, historique) = banc.appeler("GET", CHEMIN, &banc.directeur, None).await;
    assert_eq!(historique["total"], 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_meme_cle_d_idempotence_n_envoie_qu_une_annonce() {
    let banc = banc().await;
    let comptable = banc.compte("COMPTABLE").await;
    let entetes = [("Idempotency-Key", "annonce-0001")];
    let saisie = annonce(&[], &["COMPTABLE"]);
    let (statut, premiere) = banc
        .appeler_avec(
            "POST",
            CHEMIN,
            &banc.directeur,
            Some(saisie.clone()),
            &entetes,
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    let (statut, rejouee) = banc
        .appeler_avec("POST", CHEMIN, &banc.directeur, Some(saisie), &entetes)
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    assert_eq!(premiere, rejouee);
    assert_eq!(non_lues(&banc, &comptable).await, 1);
    let (statut, corps) = banc
        .appeler_avec(
            "POST",
            CHEMIN,
            &banc.directeur,
            Some(annonce(&[], &["DIRECTEUR"])),
            &entetes,
        )
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    assert_eq!(corps["code"], "IDEMPOTENCY_KEY_REUSED");
}
