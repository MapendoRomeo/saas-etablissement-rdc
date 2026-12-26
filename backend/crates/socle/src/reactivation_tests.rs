//! Comptes rouverts, sessions fermées une à une, et liste des membres (US-03-05,
//! FR-IAM-001, FR-IAM-011, UX-IAM-01, UX-IAM-03).

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};

async fn agir(
    banc: &Banc,
    auteur: &Compte,
    methode: &str,
    chemin: &str,
    corps: Option<Value>,
    confirmee: bool,
) -> (StatusCode, Value) {
    let confirmation = banc.confirmation(auteur);
    let entetes = [("X-Step-Up-Token", confirmation.as_str())];
    let entetes = if confirmee { &entetes[..] } else { &[] };
    banc.appeler_avec(methode, chemin, auteur, corps, entetes)
        .await
}

fn refus(reponse: &(StatusCode, Value)) -> (u16, &str) {
    let code = reponse.1["code"].as_str().unwrap_or_default();
    (reponse.0.as_u16(), code)
}

async fn attributions(banc: &Banc, compte: &Compte) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT id::text, role_code FROM membership_role_assignments
         WHERE membership_id = $1 ORDER BY assigned_at, id",
    )
    .bind(compte.membership_id)
    .fetch_all(&banc.admin)
    .await
    .expect("attributions")
}

async fn donner(banc: &Banc, compte: &Compte, role: &str) {
    let chemin = format!("/api/v1/users/{}/roles", compte.user_id);
    let corps = json!({ "role_code": role });
    let (statut, corps) = agir(banc, &banc.directeur, "POST", &chemin, Some(corps), true).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_compte_archive_se_rouvre_avec_les_seuls_roles_choisis() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("ENSEIGNANT").await;
    donner(&banc, &compte, "COMPTABLE").await;
    let roles = attributions(&banc, &compte).await;
    let base = format!("/api/v1/users/{}", compte.user_id);
    let rouvrir = async |auteur: &Compte, garder: &[&str], confirmee: bool| {
        let corps = Some(json!({ "assignment_ids": garder }));
        agir(
            &banc,
            auteur,
            "POST",
            &format!("{base}/reactivate"),
            corps,
            confirmee,
        )
        .await
    };
    let actif = rouvrir(&banc.directeur, &[], true).await;
    assert_eq!(refus(&actif), (409, "USER_STATE_INVALID"));

    let archive = format!("{base}/archive");
    let (statut, _) = agir(&banc, &banc.directeur, "POST", &archive, None, false).await;
    assert_eq!(statut, StatusCode::OK);
    let (statut, _) = banc.appeler("GET", "/api/v1/me", &compte, None).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);

    // Rendre la caisse demande de la détenir, puis de confirmer son identité.
    let comptable = roles[1].0.as_str();
    let directeur = banc.compte("DIRECTEUR").await;
    let trop = rouvrir(&directeur, &[comptable], true).await;
    assert_eq!(refus(&trop), (403, "PRIVILEGE_ESCALATION"));
    assert_eq!(banc.audits("iam.privilege_escalation_refused").await, 1);
    let sans = rouvrir(&banc.directeur, &[comptable], false).await;
    assert_eq!(refus(&sans), (401, "STEP_UP_REQUIRED"));
    let inconnu = Uuid::now_v7().to_string();
    let perime = rouvrir(&banc.directeur, &[&inconnu], true).await;
    assert_eq!(refus(&perime), (409, "VERSION_CONFLICT"));
    let (_, fiche) = banc.appeler("GET", &base, &banc.directeur, None).await;
    assert_eq!(
        fiche["user"]["status"], "archived",
        "aucun refus n'a rien écrit"
    );
    assert_eq!(attributions(&banc, &compte).await, roles);

    // Le rôle ordinaire suffit : un directeur le rend, sans confirmation.
    let (statut, corps) = rouvrir(&directeur, &[&roles[0].0], false).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["user"]["status"], "active");
    assert_eq!(corps["roles_removed"], json!(["Comptable"]));
    assert_eq!(attributions(&banc, &compte).await, roles[..1]);
    assert_eq!(banc.audits("iam.user_reactivated").await, 1);
    let avis = banc.notifications(&compte, "account.roles_changed").await;
    assert!(avis.last().is_some_and(|avis| avis.0.contains("rouvert")));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_propriete_de_l_ecole_ne_se_rend_que_si_on_la_choisit() {
    let banc = Banc::nouveau(Router::new()).await;
    let ancien = banc.compte_sans_role().await;
    let fermer = async || {
        sqlx::query(
            "UPDATE tenant_memberships SET is_owner = true, status = 'suspended' WHERE id = $1",
        )
        .bind(ancien.membership_id)
        .execute(&banc.admin)
        .await
        .expect("ancien propriétaire");
    };
    let chemin = format!("/api/v1/users/{}/reactivate", ancien.user_id);
    let rouvrir = async |auteur: &Compte, corps: Value, confirmee: bool| {
        agir(&banc, auteur, "POST", &chemin, Some(corps), confirmee).await
    };
    fermer().await;
    let (statut, corps) = rouvrir(&banc.directeur, json!({ "assignment_ids": [] }), false).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["user"]["is_owner"], false);

    fermer().await;
    let tout = json!({ "assignment_ids": [], "owner": true });
    let directeur = banc.compte("DIRECTEUR").await;
    let trop = rouvrir(&directeur, tout.clone(), true).await;
    assert_eq!(refus(&trop), (403, "PRIVILEGE_ESCALATION"));
    let sans = rouvrir(&banc.directeur, tout.clone(), false).await;
    assert_eq!(refus(&sans), (401, "STEP_UP_REQUIRED"));
    let (statut, corps) = rouvrir(&banc.directeur, tout, true).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["user"]["is_owner"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_employe_suspendu_se_reprend_dans_le_personnel() {
    let banc = Banc::nouveau(Router::new()).await;
    let (compte, _) = banc.enseignant("Kabeya", "Sarah", "ENS-R").await;
    for (table, cle) in [
        (
            "employees",
            "person_id = (SELECT id FROM persons WHERE user_id = $1)",
        ),
        ("tenant_memberships", "user_id = $1"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET status = 'suspended' WHERE {cle}"
        )))
        .bind(compte.user_id)
        .execute(&banc.admin)
        .await
        .expect("suspension");
    }
    let base = format!("/api/v1/users/{}", compte.user_id);
    let (_, fiche) = banc.appeler("GET", &base, &banc.directeur, None).await;
    assert_eq!(fiche["user"]["employee"]["status"], "suspended", "{fiche}");
    let corps = Some(json!({ "assignment_ids": [] }));
    let chemin = format!("{base}/reactivate");
    let suspendu = agir(&banc, &banc.directeur, "POST", &chemin, corps, true).await;
    assert_eq!(refus(&suspendu), (409, "EMPLOYEE_SUSPENDED"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_seule_session_d_un_membre_se_ferme() {
    let banc = Banc::nouveau(Router::new()).await;
    let compte = banc.compte("COMPTABLE").await;
    let seconde = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO sessions (id, user_id, tenant_id, membership_id, refresh_token_hash,
                               refresh_expires_at, expires_at)
         SELECT $1, user_id, tenant_id, membership_id, encode(sha256($1::text::bytea), 'hex'),
                refresh_expires_at, expires_at
         FROM sessions WHERE user_id = $2",
    )
    .bind(seconde)
    .bind(compte.user_id)
    .execute(&banc.admin)
    .await
    .expect("seconde session");
    let sessions = format!("/api/v1/users/{}/sessions", compte.user_id);
    let fermer = async |auteur: &Compte, session: Uuid| {
        banc.appeler("DELETE", &format!("{sessions}/{session}"), auteur, None)
            .await
    };
    // Le droit de révoquer, dans la bonne école.
    assert_eq!(fermer(&compte, seconde).await.0, StatusCode::FORBIDDEN);
    let (_, voisin) = banc.autre_etablissement().await;
    assert_eq!(fermer(&voisin, seconde).await.0, StatusCode::NOT_FOUND);

    assert_eq!(
        fermer(&banc.directeur, seconde).await.0,
        StatusCode::NO_CONTENT
    );
    let (_, corps) = banc.appeler("GET", &sessions, &banc.directeur, None).await;
    let restantes = corps["sessions"].as_array().expect("sessions");
    assert_eq!(restantes.len(), 1);
    assert_ne!(restantes[0]["id"], json!(seconde));
    let (statut, _) = banc.appeler("GET", "/api/v1/me", &compte, None).await;
    assert_eq!(statut, StatusCode::OK, "l'autre session continue");
    assert_eq!(banc.audits("iam.user_sessions_revoked").await, 1);
    let deja = fermer(&banc.directeur, seconde).await;
    assert_eq!(refus(&deja), (404, "SESSION_NOT_FOUND"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_des_membres_dit_leurs_roles_et_se_filtre_par_role() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let comptable = banc.compte("COMPTABLE").await;
    let surveillant = banc.compte_limite("SURVEILLANT", ecole.classe_a).await;
    let sans_role = banc.compte_sans_role().await;
    // « Toute l'école », choisie en toutes lettres : ce rôle n'a pas de limite.
    let partout = banc.compte_sans_role().await;
    let (statut, corps) = agir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/api/v1/users/{}/roles", partout.user_id),
        Some(json!({ "role_code": "SURVEILLANT", "scopes": [{ "type": "school", "id": null }] })),
        true,
    )
    .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let lister = async |requete: &str| {
        let chemin = format!("/api/v1/users{requete}");
        let (statut, corps) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    };
    let membre = |corps: &Value, compte: &Compte| {
        let items = corps["items"].as_array().expect("items");
        let id = json!(compte.user_id);
        items.iter().find(|item| item["id"] == id).cloned()
    };
    let tous = lister("").await;
    let roles = membre(&tous, &comptable).expect("comptable")["roles"].clone();
    assert_eq!(roles[0]["name"], "Comptable");
    assert_eq!(roles[0]["restricted"], false);
    let roles = membre(&tous, &surveillant).expect("surveillant")["roles"].clone();
    assert_eq!(roles[0]["restricted"], true);
    let roles = membre(&tous, &partout).expect("partout")["roles"].clone();
    assert_eq!(roles[0]["restricted"], false, "il vaut dans toute l'école");
    assert_eq!(
        membre(&tous, &sans_role).expect("sans rôle")["roles"],
        json!([])
    );

    let comptables = lister("?role=COMPTABLE").await;
    assert_eq!(comptables["total"], 1);
    assert!(membre(&comptables, &comptable).is_some());
    let sans = lister("?role=none").await;
    assert!(membre(&sans, &sans_role).is_some() && membre(&sans, &banc.directeur).is_none());
    let proprietaires = lister("?role=owner").await;
    assert_eq!(proprietaires["total"], 1);
    assert_eq!(lister("?role=INCONNU").await["total"], 0);
    let (statut, _) = banc
        .appeler("GET", "/api/v1/users?role=n'importe", &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
}
