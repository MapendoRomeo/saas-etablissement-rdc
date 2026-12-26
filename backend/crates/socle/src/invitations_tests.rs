//! Invitations de l'école (US-03-05, UX-IAM-02) : portée, plusieurs rôles, nom,
//! annulation, renvoi et adresse corrigée.

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};
use crate::perimetre::charger;

const INVITATIONS: &str = "/api/v1/invitations";
const MOT_DE_PASSE: &str = "Une phrase assez longue 42";

fn adresse(prefixe: &str) -> String {
    format!("{prefixe}-{}@example.rdc", Uuid::now_v7().simple())
}

async fn inviter(banc: &Banc, corps: Value) -> Value {
    let confirmation = banc.confirmation(&banc.directeur);
    let (statut, corps) = banc
        .appeler_avec(
            "POST",
            INVITATIONS,
            &banc.directeur,
            Some(corps),
            &[("X-Step-Up-Token", &confirmation)],
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    corps
}

/// Accepte par le lien, sans session ; rend le statut et la réponse.
async fn accepter(banc: &Banc, invitation: &Value) -> (StatusCode, Value) {
    let corps = json!({ "token": invitation["invitation_token"], "password": MOT_DE_PASSE });
    let (statut, _, octets) = banc
        .appeler_brut("POST", "/api/v1/invitations/accept", None, Some(corps), &[])
        .await;
    (statut, serde_json::from_slice(&octets).expect("JSON"))
}

async fn liste(banc: &Banc, requete: &str) -> Vec<Value> {
    let chemin = format!("{INVITATIONS}{requete}");
    let (statut, corps) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["items"].as_array().expect("items").clone()
}

fn chemin(invitation: &Value, suite: &str) -> String {
    let id = invitation["invitation"]["id"].as_str().expect("id");
    format!("{INVITATIONS}/{id}{suite}")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_invitation_porte_ses_roles_leur_portee_et_le_nom_de_la_personne() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let email = adresse("surveillant");
    let deux_classes = json!([
        { "type": "class", "id": ecole.classe_a },
        { "type": "class", "id": ecole.classe_b },
    ]);
    let invitation = inviter(
        &banc,
        json!({
            "email": email,
            "person_name": "  Mbuyi   Kalala Ruth ",
            "roles": [
                { "role_code": "SURVEILLANT", "scopes": deux_classes },
                { "role_code": "BIBLIOTHECAIRE" },
            ],
        }),
    )
    .await;
    let message = banc.emails.messages().pop().expect("message");
    assert!(
        message
            .corps_texte
            .starts_with("Bonjour Mbuyi Kalala Ruth,")
    );

    let attendue = &liste(&banc, "?q=kalala").await[0];
    assert_eq!(attendue["person_name"], "Mbuyi Kalala Ruth");
    assert_eq!(attendue["role_name"], "Surveillant");
    assert_eq!(attendue["expired"], false);
    assert_eq!(
        attendue["roles"][0]["scopes"].as_array().map(Vec::len),
        Some(2)
    );
    assert_eq!(attendue["roles"][1]["role_name"], "Bibliothécaire");

    let (statut, acceptee) = accepter(&banc, &invitation).await;
    assert_eq!(statut, StatusCode::OK, "{acceptee}");
    let user_id = acceptee["user_id"].as_str().expect("compte").to_string();
    let (_, roles) = banc
        .appeler(
            "GET",
            &format!("/api/v1/users/{user_id}/roles"),
            &banc.directeur,
            None,
        )
        .await;
    let recus: Vec<(&str, usize)> = roles["roles"]
        .as_array()
        .expect("rôles")
        .iter()
        .map(|role| {
            (
                role["role_code"].as_str().expect("code"),
                role["scopes"].as_array().map_or(0, Vec::len),
            )
        })
        .collect();
    assert_eq!(recus, [("SURVEILLANT", 2), ("BIBLIOTHECAIRE", 0)]);

    // Le surveillant ne tient que ses deux classes, justificatifs compris.
    let mut tx = banc
        .etat
        .tenant_db
        .begin(kernel::TenantId::from_uuid(banc.tenant), None)
        .await
        .expect("transaction");
    let compte: Uuid = user_id.parse().expect("identifiant");
    let perimetre = charger(&mut tx, banc.tenant, compte, "attendance.justify")
        .await
        .expect("périmètre");
    assert!(!perimetre.complet);
    let mut classes = perimetre.classes;
    classes.sort();
    let mut attendues = vec![ecole.classe_a, ecole.classe_b];
    attendues.sort();
    assert_eq!(classes, attendues);
    drop(tx);

    // Sans fiche de personne, le membre se nomme et se cherche par le nom donné.
    let (_, membres) = banc
        .appeler("GET", "/api/v1/users?q=mbuyi", &banc.directeur, None)
        .await;
    assert_eq!(membres["total"], 1, "{membres}");
    assert_eq!(membres["items"][0]["display_name"], "Mbuyi Kalala Ruth");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_invitation_partie_a_une_mauvaise_adresse_s_annule() {
    let banc = Banc::nouveau(Router::new()).await;
    let invitation = inviter(
        &banc,
        json!({ "email": adresse("inconnu"), "role_code": "COMPTABLE" }),
    )
    .await;
    let annuler = chemin(&invitation, "");

    // Il faut le droit d'inviter, et être de l'école.
    let bibliothecaire = banc.compte("BIBLIOTHECAIRE").await;
    let (statut, _) = banc
        .appeler("DELETE", &annuler, &bibliothecaire, None)
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    let (_, voisin) = banc.autre_etablissement().await;
    let (statut, refus) = banc.appeler("DELETE", &annuler, &voisin, None).await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{refus}");
    assert_eq!(liste(&banc, "").await.len(), 1);

    let (statut, _) = banc
        .appeler("DELETE", &annuler, &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    assert_eq!(liste(&banc, "").await.len(), 0);
    assert_eq!(banc.audits("iam.invitation_revoked").await, 1);

    // Le lien déjà parti n'ouvre plus rien, et l'annulation ne se répète pas.
    let (statut, refus) = accepter(&banc, &invitation).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    assert_eq!(refus["code"], "INVITATION_INVALID");
    let (statut, refus) = banc
        .appeler("DELETE", &annuler, &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    assert_eq!(refus["code"], "INVITATION_NOT_FOUND");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_invitation_se_renvoie_a_l_adresse_corrigee_et_garde_sa_fiche() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let portee = json!([{ "type": "class", "id": ecole.classe_a }]);
    let premiere = inviter(
        &banc,
        json!({ "email": adresse("faute"), "role_code": "SURVEILLANT", "scopes": portee,
                "person_name": "Ilunga Paul" }),
    )
    .await;
    let personne = banc.personne("Ilunga", "Paul", None).await;
    sqlx::query("UPDATE persons SET invitation_id = $2 WHERE id = $1")
        .bind(personne)
        .bind(
            premiere["invitation"]["id"]
                .as_str()
                .and_then(|id| Uuid::parse_str(id).ok()),
        )
        .execute(&banc.admin)
        .await
        .expect("fiche");

    let bonne = adresse("ilunga");
    let renvoi = |corps: Value| {
        let chemin = chemin(&premiere, "/resend");
        let banc = &banc;
        async move {
            banc.appeler("POST", &chemin, &banc.directeur, Some(corps))
                .await
        }
    };
    let (statut, refus) = renvoi(json!({ "email": "pas une adresse" })).await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
    let (statut, seconde) = renvoi(json!({ "email": bonne })).await;
    assert_eq!(statut, StatusCode::CREATED, "{seconde}");
    assert_eq!(seconde["invitation"]["email"], bonne);
    assert_eq!(seconde["invitation"]["roles"][0]["scopes"], portee);
    assert_eq!(seconde["invitation_email_sent"], true);
    let message = banc.emails.messages().pop().expect("message");
    assert_eq!(message.destinataire, bonne);

    // Une seule invitation attend, et l'ancien lien est mort.
    assert_eq!(liste(&banc, "").await.len(), 1);
    assert_eq!(accepter(&banc, &premiere).await.0, StatusCode::NOT_FOUND);
    let (statut, acceptee) = accepter(&banc, &seconde).await;
    assert_eq!(statut, StatusCode::OK, "{acceptee}");
    let rattache: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM persons WHERE id = $1")
        .bind(personne)
        .fetch_one(&banc.admin)
        .await
        .expect("personne");
    assert_eq!(
        rattache.map(|id| id.to_string()).as_deref(),
        acceptee["user_id"].as_str()
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_invitation_expiree_reste_visible_et_se_renvoie() {
    let banc = Banc::nouveau(Router::new()).await;
    let email = adresse("attend");
    let invitation = inviter(&banc, json!({ "email": email, "role_code": "ENSEIGNANT" })).await;
    sqlx::query(
        "UPDATE tenant_invitations
         SET created_at = now() - interval '9 days', expires_at = now() - interval '2 days'
         WHERE tenant_id = $1",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("expiration");
    assert_eq!(accepter(&banc, &invitation).await.0, StatusCode::NOT_FOUND);
    let visibles = liste(&banc, "").await;
    assert_eq!(visibles.len(), 1);
    assert_eq!(visibles[0]["expired"], true);

    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin(&invitation, "/resend"),
            &banc.directeur,
            Some(json!({ "expires_in_hours": 24 })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let visibles = liste(&banc, "").await;
    assert_eq!(visibles.len(), 1, "l'expirée laisse la place à la nouvelle");
    assert_eq!(visibles[0]["expired"], false);
    assert_eq!(accepter(&banc, &corps).await.0, StatusCode::OK);
    assert!(liste(&banc, "").await.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn renvoyer_ne_donne_pas_plus_que_ses_propres_droits() {
    let banc = Banc::nouveau(Router::new()).await;
    let invitation = inviter(
        &banc,
        json!({ "email": adresse("comptable"), "role_code": "COMPTABLE" }),
    )
    .await;
    let essayer = async |compte: &Compte, confirmation: Option<&str>| {
        let entetes: Vec<(&str, &str)> = confirmation
            .map(|jeton| ("X-Step-Up-Token", jeton))
            .into_iter()
            .collect();
        let (statut, corps) = banc
            .appeler_avec(
                "POST",
                &chemin(&invitation, "/resend"),
                compte,
                Some(json!({})),
                &entetes,
            )
            .await;
        (statut, corps["code"].as_str().map(str::to_string))
    };
    // Un directeur invite, mais il ne peut pas donner la caisse.
    let directeur = banc.compte("DIRECTEUR").await;
    let jeton = banc.confirmation(&directeur);
    assert_eq!(
        essayer(&directeur, Some(&jeton)).await,
        (
            StatusCode::FORBIDDEN,
            Some("PRIVILEGE_ESCALATION".to_string())
        )
    );
    assert_eq!(banc.audits("iam.privilege_escalation_refused").await, 1);
    // Un rôle d'argent demande de confirmer son identité, au renvoi aussi.
    assert_eq!(
        essayer(&banc.directeur, None).await,
        (
            StatusCode::UNAUTHORIZED,
            Some("STEP_UP_REQUIRED".to_string())
        )
    );
    assert_eq!(liste(&banc, "").await.len(), 1, "rien n'a bougé");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_promesse_illisible_n_ouvre_pas_toute_l_ecole() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let invitation = inviter(
        &banc,
        json!({ "email": adresse("illisible"), "role_code": "SURVEILLANT",
                "scopes": [{ "type": "class", "id": ecole.classe_a }] }),
    )
    .await;
    sqlx::query("UPDATE tenant_invitations SET role_grants = $2 WHERE tenant_id = $1")
        .bind(banc.tenant)
        .bind(json!([{ "role_code": "SURVEILLANT", "scopes": [{ "type": "salle" }] }]))
        .execute(&banc.admin)
        .await
        .expect("promesse");
    let (statut, refus) = banc
        .appeler(
            "POST",
            &chemin(&invitation, "/resend"),
            &banc.directeur,
            Some(json!({})),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
    let (statut, acceptee) = accepter(&banc, &invitation).await;
    assert_eq!(statut, StatusCode::OK, "{acceptee}");
    assert_eq!(acceptee["role_assigned"], false);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_invitation_mal_remplie_est_refusee_sans_rien_ecrire() {
    let banc = Banc::nouveau(Router::new()).await;
    let role = json!({ "role_code": "ENSEIGNANT" });
    for (corps, attendu) in [
        (
            json!({ "roles": [] }),
            "roles : Indiquez entre 1 et 5 rôles.",
        ),
        (
            json!({ "roles": [role, role] }),
            "roles : Le même rôle figure deux fois.",
        ),
        (
            json!({ "role_code": "ENSEIGNANT", "person_name": "x".repeat(201) }),
            "person_name : Le nom doit tenir en 200 caractères.",
        ),
        (
            json!({ "role_code": "SURVEILLANT" }),
            "scopes : Dites où vaut ce rôle : les classes suivies, un niveau, un campus, ou \
             toute l'école.",
        ),
    ] {
        let mut corps = corps;
        corps["email"] = json!(adresse("refus"));
        let (statut, refus) = banc
            .appeler("POST", INVITATIONS, &banc.directeur, Some(corps))
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{refus}");
        assert_eq!(refus["details"][0], attendu);
    }
    assert!(liste(&banc, "").await.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_promis_en_second_par_une_invitation_compte_comme_utilise() {
    let banc = Banc::nouveau(Router::new()).await;
    let (statut, cree) = banc
        .appeler(
            "POST",
            "/api/v1/roles/custom",
            &banc.directeur,
            Some(json!({
                "code": "ACCUEIL", "name": "Accueil", "description": "Accueil des familles.",
                "permissions": ["student.read"], "scopes": [],
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{cree}");
    let roles = json!([{ "role_code": "BIBLIOTHECAIRE" }, { "role_code": "ACCUEIL" }]);
    let invitation = inviter(&banc, json!({ "email": adresse("double"), "roles": roles })).await;
    let id = cree["role"]["id"].as_str().expect("rôle");
    let utilise = async || {
        let chemin = format!("/api/v1/roles/custom/{id}");
        let (_, corps) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
        corps["role"]["used_count"].clone()
    };
    assert_eq!(utilise().await, 1);
    banc.appeler("DELETE", &chemin(&invitation, ""), &banc.directeur, None)
        .await;
    assert_eq!(utilise().await, 0);
}
