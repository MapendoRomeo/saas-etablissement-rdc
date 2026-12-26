//! Où vaut un rôle, et à quelle école il se donne (US-03-06, FR-IAM-007, FR-IAM-008,
//! PRD § 9.2, UX-IAM-06).

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};

async fn roles_de(banc: &Banc, compte: &Compte) -> Vec<Value> {
    let chemin = format!("/api/v1/users/{}/roles", compte.user_id);
    let (statut, corps) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["roles"].as_array().expect("rôles").clone()
}

/// Demande une attribution ou une nouvelle portée, identité confirmée.
async fn demander(
    banc: &Banc,
    auteur: &Compte,
    methode: &str,
    chemin: &str,
    corps: Value,
) -> (StatusCode, Value) {
    let confirmation = banc.confirmation(auteur);
    let entetes = [("X-Step-Up-Token", confirmation.as_str())];
    banc.appeler_avec(methode, chemin, auteur, Some(corps), &entetes)
        .await
}

fn refus(reponse: &(StatusCode, Value)) -> (u16, &str) {
    let code = reponse.1["code"].as_str().unwrap_or_default();
    (reponse.0.as_u16(), code)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_surveillant_demande_une_portee_et_toute_l_ecole_se_dit() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let compte = banc.compte_sans_role().await;
    let chemin = format!("/api/v1/users/{}/roles", compte.user_id);
    let attribuer =
        async |corps: Value| demander(&banc, &banc.directeur, "POST", &chemin, corps).await;

    let sans = attribuer(json!({ "role_code": "SURVEILLANT" })).await;
    assert_eq!(refus(&sans), (422, "SCOPE_REQUIRED"));
    assert!(roles_de(&banc, &compte).await.is_empty());

    // Deux classes, dans un même rôle.
    let classes = json!([
        { "type": "class", "id": ecole.classe_a }, { "type": "class", "id": ecole.classe_b },
    ]);
    let (statut, corps) = attribuer(json!({ "role_code": "SURVEILLANT", "scopes": classes })).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["assignment"]["scope"], "restricted");
    assert_eq!(
        corps["assignment"]["scopes"].as_array().map(Vec::len),
        Some(2)
    );

    // « Toute l'école » est un choix, jamais un oubli.
    let autre = banc.compte_sans_role().await;
    let chemin = format!("/api/v1/users/{}/roles", autre.user_id);
    let toute = json!({ "role_code": "SURVEILLANT", "scopes": [{ "type": "school", "id": null }] });
    let (statut, corps) = demander(&banc, &banc.directeur, "POST", &chemin, toute).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let (_, moi) = banc.appeler("GET", "/api/v1/me", &autre, None).await;
    assert_eq!(
        moi["limited_permissions"],
        json!([]),
        "il voit toute l'école"
    );

    // Un autre rôle garde sa règle : sans portée, il vaut partout.
    let (statut, _) = attribuer(json!({ "role_code": "BIBLIOTHECAIRE" })).await;
    assert_eq!(statut, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_portee_d_un_role_attribue_change_sans_le_retirer() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    let compte = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let avant = roles_de(&banc, &compte).await.remove(0);
    let id = avant["id"].as_str().expect("attribution").to_string();
    assert_eq!(avant["version"], 1);
    let chemin = format!("/api/v1/users/{}/roles/{id}", compte.user_id);
    let changer =
        async |corps: Value| demander(&banc, &banc.directeur, "PUT", &chemin, corps).await;

    let deux = json!([
        { "type": "class", "id": ecole.classe_a }, { "type": "class", "id": ecole.classe_b },
    ]);
    let (statut, corps) = changer(json!({ "scopes": deux, "version": 1 })).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let apres = roles_de(&banc, &compte).await.remove(0);
    assert_eq!(apres, corps["assignment"]);
    assert_eq!(apres["scopes"].as_array().map(Vec::len), Some(2));
    // Le rôle est le même : attribué par la même personne, à la même date.
    for champ in ["id", "assigned_at", "assigned_by", "role_code"] {
        assert_eq!(apres[champ], avant[champ], "{champ}");
    }
    assert_eq!(banc.audits("iam.assignment_scope_updated").await, 1);
    assert_eq!(banc.audits("iam.role_removed").await, 0);
    let avis = banc.notifications(&compte, "account.roles_changed").await;
    assert_eq!(avis.len(), 1);
    assert!(avis[0].0.contains("a changé"), "{}", avis[0].0);

    // Deux personnes ne s'écrasent pas.
    let perimee = changer(json!({ "scopes": [], "version": 1 })).await;
    assert_eq!(refus(&perimee), (409, "VERSION_CONFLICT"));
    assert_eq!(roles_de(&banc, &compte).await.remove(0), apres);
    // Redire la même chose n'écrit rien.
    let (statut, corps) = changer(json!({ "scopes": deux, "version": 2 })).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["assignment"]["version"], 2);
    assert_eq!(banc.audits("iam.assignment_scope_updated").await, 1);
    // Toute l'école, puis une attribution qui n'existe pas.
    let (statut, corps) = changer(json!({ "scopes": [], "version": 2 })).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["assignment"]["scope"], "tenant");
    let inconnue = format!("/api/v1/users/{}/roles/{}", compte.user_id, Uuid::now_v7());
    let corps = json!({ "scopes": [], "version": 1 });
    let absente = demander(&banc, &banc.directeur, "PUT", &inconnue, corps).await;
    assert_eq!(refus(&absente), (404, "ASSIGNMENT_NOT_FOUND"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn elargir_une_portee_ne_depasse_pas_celle_de_qui_l_elargit() {
    let banc = Banc::nouveau(Router::new()).await;
    let ecole = banc.ecole().await;
    // Ce directeur ne tient que la classe A : il peut y donner, pas au-delà.
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let compte = banc.compte_limite("SURVEILLANT", ecole.classe_a).await;
    let id = roles_de(&banc, &compte).await[0]["id"].clone();
    let chemin = format!(
        "/api/v1/users/{}/roles/{}",
        compte.user_id,
        id.as_str().expect("id")
    );
    let deux = json!([
        { "type": "class", "id": ecole.classe_a }, { "type": "class", "id": ecole.classe_b },
    ]);
    let corps = json!({ "scopes": deux, "version": 1 });
    let trop = demander(&banc, &limite, "PUT", &chemin, corps).await;
    assert_eq!(refus(&trop), (403, "PRIVILEGE_ESCALATION"));
    assert_eq!(banc.audits("iam.privilege_escalation_refused").await, 1);
    assert_eq!(
        roles_de(&banc, &compte).await[0]["scopes"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    // Un surveillant garde une portée : la vider ne lui rend pas toute l'école.
    let vide = json!({ "scopes": [], "version": 1 });
    let sans = demander(&banc, &banc.directeur, "PUT", &chemin, vide).await;
    assert_eq!(refus(&sans), (422, "SCOPE_REQUIRED"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_promoteur_ne_se_donne_que_dans_une_ecole_privee() {
    let banc = Banc::nouveau(Router::new()).await;
    let statut = "/api/v1/tenant/ownership";
    let porteur = banc.compte("PROMOTEUR").await;
    let compte = banc.compte_sans_role().await;
    let attribuer = async |compte: &Compte| {
        let chemin = format!("/api/v1/users/{}/roles", compte.user_id);
        let corps = json!({ "role_code": "PROMOTEUR" });
        demander(&banc, &banc.directeur, "POST", &chemin, corps).await
    };
    let motif = async || {
        let (_, corps) = banc
            .appeler("GET", "/api/v1/roles", &banc.directeur, None)
            .await;
        let roles = corps["roles"].as_array().expect("rôles").clone();
        let promoteur = roles.iter().find(|role| role["code"] == "PROMOTEUR");
        promoteur.expect("promoteur")["not_applicable"].clone()
    };

    // Une école qui n'a rien dit garde tous ses rôles.
    let (_, lu) = banc.appeler("GET", statut, &banc.directeur, None).await;
    assert_eq!(lu, json!({ "ownership": null }));
    assert_eq!(motif().await, Value::Null);
    assert_eq!(attribuer(&compte).await.0, StatusCode::CREATED);

    let dire = async |compte: &Compte, valeur: &str, avant: Value| {
        let corps = json!({ "ownership": valeur, "previous": avant });
        banc.appeler("PUT", statut, compte, Some(corps)).await
    };
    let surveillant = banc.compte("SURVEILLANT").await;
    let interdit = dire(&surveillant, "private", Value::Null).await;
    assert_eq!(refus(&interdit), (403, "FORBIDDEN"));
    let inconnu = dire(&banc.directeur, "laïque", Value::Null).await;
    assert_eq!(refus(&inconnu), (422, "VALIDATION_ERROR"));
    let (code, corps) = dire(&banc.directeur, "public", Value::Null).await;
    assert_eq!(code, StatusCode::OK, "{corps}");
    assert_eq!(banc.audits("tenant.ownership_updated").await, 1);
    // Deux personnes ne s'écrasent pas.
    let perimee = dire(&banc.directeur, "private", Value::Null).await;
    assert_eq!(refus(&perimee), (409, "VERSION_CONFLICT"));

    // Publique : le rôle ne se donne plus, ni par attribution ni par invitation ; qui
    // l'avait le garde.
    assert!(motif().await.as_str().is_some_and(|m| m.contains("privée")));
    let autre = banc.compte_sans_role().await;
    assert_eq!(
        refus(&attribuer(&autre).await),
        (422, "ROLE_NOT_APPLICABLE")
    );
    let invitation = json!({
        "email": format!("p-{}@example.rdc", Uuid::now_v7().simple()), "role_code": "PROMOTEUR",
    });
    let invitee = demander(
        &banc,
        &banc.directeur,
        "POST",
        "/api/v1/invitations",
        invitation,
    )
    .await;
    assert_eq!(refus(&invitee), (422, "VALIDATION_ERROR"));
    let (_, moi) = banc.appeler("GET", "/api/v1/me", &porteur, None).await;
    assert_eq!(moi["permissions"].as_array().map(Vec::len), Some(91));

    let (code, _) = dire(&banc.directeur, "private", json!("public")).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(attribuer(&autre).await.0, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_roles_disent_ce_qu_il_faut_savoir_avant_de_les_donner() {
    let banc = Banc::nouveau(Router::new()).await;
    let roles = async || {
        let (statut, corps) = banc
            .appeler("GET", "/api/v1/roles", &banc.directeur, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps["roles"].as_array().expect("rôles").clone()
    };
    let role = |roles: &[Value], code: &str| {
        let trouve = roles.iter().find(|role| role["code"] == code);
        trouve.expect("rôle").clone()
    };
    let tous = roles().await;
    let surveillant = role(&tous, "SURVEILLANT");
    assert_eq!(surveillant["not_applicable"], Value::Null);
    assert_eq!(surveillant["scope_required"], true);
    assert_eq!(role(&tous, "COMPTABLE")["scope_required"], false);
    assert_eq!(role(&tous, "COMPTABLE")["suggested_levels"], json!([]));
    assert_eq!(
        role(&tous, "DIRECTEUR")["suggested_levels"],
        json!(["maternelle", "primaire"])
    );

    // Sans secondaire, ses quatre rôles ne se donnent pas, et la raison se lit.
    sqlx::query(
        "DELETE FROM tenant_education_levels WHERE tenant_id = $1 AND level_code = 'secondaire'",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("niveau");
    let sans = roles().await;
    for code in [
        "PREFET_ETUDES",
        "DIRECTEUR_ETUDES",
        "DIRECTEUR_DISCIPLINES",
        "SURVEILLANT",
    ] {
        assert!(role(&sans, code)["not_applicable"].is_string(), "{code}");
    }
    assert_eq!(role(&sans, "DIRECTEUR")["not_applicable"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_personnes_ne_s_ecrasent_ni_sur_un_role_ni_sur_les_niveaux() {
    let banc = Banc::nouveau(Router::new()).await;
    let saisie = |nom: &str, version: Option<i64>| {
        let mut corps = json!({
            "code": "ACCUEIL", "name": nom, "description": "Accueil des familles.",
            "permissions": ["student.read"], "scopes": [],
        });
        if let Some(version) = version {
            corps["version"] = json!(version);
        }
        corps
    };
    let (statut, cree) = banc
        .appeler(
            "POST",
            "/api/v1/roles/custom",
            &banc.directeur,
            Some(saisie("Accueil", None)),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{cree}");
    assert_eq!(cree["role"]["version"], 1);
    let chemin = format!(
        "/api/v1/roles/custom/{}",
        cree["role"]["id"].as_str().expect("rôle")
    );
    let modifier = async |nom: &str, version: Option<i64>| {
        banc.appeler("PUT", &chemin, &banc.directeur, Some(saisie(nom, version)))
            .await
    };
    let (statut, corps) = modifier("Guichet", Some(1)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["role"]["version"], 2);
    let perimee = modifier("Réception", Some(1)).await;
    assert_eq!(refus(&perimee), (409, "VERSION_CONFLICT"));
    let muette = modifier("Réception", None).await;
    assert_eq!(refus(&muette), (422, "VALIDATION_ERROR"));
    let (_, relu) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
    assert_eq!(relu["role"]["name"], "Guichet");

    let niveaux = "/api/v1/tenant/education-levels";
    let (_, lus) = banc.appeler("GET", niveaux, &banc.directeur, None).await;
    assert_eq!(lus["levels"].as_array().map(Vec::len), Some(3));
    let lue = lus["version"].clone();
    let ecrire = async |codes: Value, version: Value| {
        let corps = json!({ "levels": codes, "version": version });
        banc.appeler("PUT", niveaux, &banc.directeur, Some(corps))
            .await
    };
    let (statut, corps) = ecrire(json!(["primaire"]), lue.clone()).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_ne!(corps["version"], lue);
    let perimee = ecrire(json!(["secondaire"]), lue).await;
    assert_eq!(refus(&perimee), (409, "VERSION_CONFLICT"));
    let muette = ecrire(json!(["secondaire"]), Value::Null).await;
    assert_eq!(refus(&muette), (422, "VALIDATION_ERROR"));
    let (_, lus) = banc.appeler("GET", niveaux, &banc.directeur, None).await;
    assert_eq!(lus["levels"], json!(["primaire"]));
}
