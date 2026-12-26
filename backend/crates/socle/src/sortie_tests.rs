//! École suspendue ou archivée (FR-SAAS-005, BR-SBS-05) : la connexion métier est fermée à
//! tous, et son propriétaire ne reçoit que de quoi reprendre ses données.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use iam::{MFA_TOTP_PERIOD_SECONDS, generer_code_totp, hash_password};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};
use crate::sortie::Sortant;
use crate::{AppState, Resultat};

const MOT_DE_PASSE: &str = "FleuveCongo2026";

/// Route d'essai : ce que vaut un porteur dans une école.
async fn entrer(
    sortant: Sortant,
    State(etat): State<AppState>,
    Path(tenant_id): Path<Uuid>,
) -> Resultat {
    let acteur = sortant.dans(&etat, tenant_id).await?;
    Ok(Json(json!({ "school": acteur.session.tenant_name })).into_response())
}

async fn banc() -> Banc {
    let banc = Banc::nouveau(Router::new().route("/api/v1/closed-schools/{id}", get(entrer))).await;
    let hache = hash_password(MOT_DE_PASSE).expect("hachage");
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(banc.directeur.user_id)
        .bind(hache)
        .execute(&banc.admin)
        .await
        .expect("mot de passe");
    banc
}

async fn passer(banc: &Banc, tenant: Uuid, statut: &str) {
    sqlx::query("UPDATE tenants SET status = $2 WHERE id = $1")
        .bind(tenant)
        .bind(statut)
        .execute(&banc.admin)
        .await
        .expect("état de l'école");
}

async fn poster(banc: &Banc, chemin: &str, corps: Value) -> (StatusCode, Value) {
    let (statut, _, octets) = banc
        .appeler_brut("POST", chemin, None, Some(corps), &[])
        .await;
    (statut, serde_json::from_slice(&octets).expect("JSON"))
}

async fn se_connecter(banc: &Banc, compte: &Compte, mot_de_passe: &str) -> (StatusCode, Value) {
    let identifiants = json!({ "email": compte.email, "password": mot_de_passe });
    poster(banc, "/api/v1/auth/login", identifiants).await
}

/// Le même compte, avec ce ticket pour seul jeton.
fn muni(compte: &Compte, refus: &Value) -> Compte {
    let ticket = refus["data"]["school_exit"]["ticket"]
        .as_str()
        .unwrap_or_else(|| panic!("ticket de sortie absent : {refus}"));
    Compte {
        jeton: format!("Bearer {ticket}"),
        ..compte.clone()
    }
}

async fn lire(banc: &Banc, compte: &Compte, tenant: Uuid) -> StatusCode {
    banc.appeler(
        "GET",
        &format!("/api/v1/closed-schools/{tenant}"),
        compte,
        None,
    )
    .await
    .0
}

async fn sessions_ouvertes(banc: &Banc) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM sessions WHERE tenant_id = $1 AND status = 'active'")
        .bind(banc.tenant)
        .fetch_one(&banc.admin)
        .await
        .expect("sessions")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_proprietaire_d_une_ecole_fermee_ne_recoit_qu_un_ticket_pour_ses_donnees() {
    let banc = banc().await;
    let directeur = &banc.directeur;
    let avant = sessions_ouvertes(&banc).await;
    for statut in ["suspended", "archived"] {
        passer(&banc, banc.tenant, statut).await;
        let (code, refus) = se_connecter(&banc, directeur, MOT_DE_PASSE).await;
        // Le même refus qu'avant pour un téléphone déjà installé.
        assert_eq!(code, StatusCode::FORBIDDEN, "{refus}");
        assert_eq!(refus["code"], "TENANT_INACTIVE");
        let sortie = &refus["data"]["school_exit"];
        assert_eq!(
            sortie["schools"],
            json!([{
                "tenant_id": banc.tenant, "tenant_name": "École du banc", "status": statut,
            }])
        );
        assert_eq!(sortie["expires_in"], 1800);
        assert!(refus.get("access_token").is_none());

        let porteur = muni(directeur, &refus);
        assert_eq!(lire(&banc, &porteur, banc.tenant).await, StatusCode::OK);
        // Rien d'autre ne s'ouvre avec lui : ni l'application, ni une autre session.
        for (methode, chemin) in [
            ("GET", "/api/v1/me"),
            ("GET", "/api/v1/auth/session"),
            ("GET", "/api/v1/auth/sessions"),
            ("GET", "/api/v1/users"),
            ("GET", "/api/v1/audit/events"),
        ] {
            let (code, corps) = banc.appeler(methode, chemin, &porteur, None).await;
            assert_eq!(code, StatusCode::UNAUTHORIZED, "{chemin} : {corps}");
        }
        let (code, _) = banc
            .appeler(
                "POST",
                "/api/v1/auth/switch-tenant",
                &porteur,
                Some(json!({ "tenant_id": banc.tenant })),
            )
            .await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
        let ticket = porteur.jeton.trim_start_matches("Bearer ");
        let (code, _) = poster(
            &banc,
            "/api/v1/auth/select-tenant",
            json!({ "selection_ticket": ticket, "tenant_id": banc.tenant }),
        )
        .await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
        // La session ouverte avant la fermeture ne vaut plus rien non plus.
        assert_eq!(
            lire(&banc, directeur, banc.tenant).await,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(sessions_ouvertes(&banc).await, avant);
    assert_eq!(banc.audits("iam.login_succeeded").await, 2);
    let acces: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT metadata ->> 'access' FROM audit_events
         WHERE tenant_id = $1 AND action = 'iam.login_succeeded'",
    )
    .bind(banc.tenant)
    .fetch_all(&banc.admin)
    .await
    .expect("journal");
    assert!(
        acces
            .iter()
            .all(|acces| acces.as_deref() == Some("data_export"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seul_le_proprietaire_encore_actif_d_une_ecole_encore_fermee_a_ce_ticket() {
    let banc = banc().await;
    let directeur = &banc.directeur;
    let adjoint = banc.compte("DIRECTEUR").await;
    sqlx::query(
        "UPDATE users SET password_hash = (SELECT password_hash FROM users WHERE id = $2)
         WHERE id = $1",
    )
    .bind(adjoint.user_id)
    .bind(directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("mot de passe");
    let (autre, voisin) = banc.autre_etablissement().await;
    passer(&banc, banc.tenant, "suspended").await;
    passer(&banc, autre, "suspended").await;

    let (code, refus) = se_connecter(&banc, &adjoint, MOT_DE_PASSE).await;
    assert_eq!(
        (code, refus["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("TENANT_INACTIVE"))
    );
    assert_eq!(
        refus.get("data"),
        None,
        "un directeur nommé n'est pas propriétaire"
    );
    let (code, refus) = se_connecter(&banc, directeur, "MauvaisMotDePasse2026").await;
    assert_eq!((code, refus.get("data")), (StatusCode::UNAUTHORIZED, None));

    // Revenir chercher ses fichiers n'est pas un échec : rien ne se bloque.
    let mut porteur = None;
    for _ in 0..8 {
        let (code, refus) = se_connecter(&banc, directeur, MOT_DE_PASSE).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{refus}");
        porteur = Some(muni(directeur, &refus));
    }
    let porteur = porteur.expect("ticket");
    // L'école d'un autre, une école inconnue : la même réponse.
    assert_eq!(lire(&banc, &porteur, autre).await, StatusCode::NOT_FOUND);
    let inconnue = Uuid::now_v7();
    assert_eq!(lire(&banc, &porteur, inconnue).await, StatusCode::NOT_FOUND);
    assert_eq!(
        lire(&banc, &voisin, banc.tenant).await,
        StatusCode::UNAUTHORIZED
    );

    // L'école rouvre : on y entre par la porte habituelle.
    passer(&banc, banc.tenant, "active").await;
    assert_eq!(
        lire(&banc, &porteur, banc.tenant).await,
        StatusCode::NOT_FOUND
    );
    passer(&banc, banc.tenant, "suspended").await;
    assert_eq!(lire(&banc, &porteur, banc.tenant).await, StatusCode::OK);

    // Un ticket ne survit ni au retrait de la propriété, ni au changement du mot de passe.
    let proprietaire = async |oui: bool| {
        sqlx::query("UPDATE tenant_memberships SET is_owner = $2 WHERE id = $1")
            .bind(directeur.membership_id)
            .bind(oui)
            .execute(&banc.admin)
            .await
            .expect("propriété");
    };
    proprietaire(false).await;
    assert_eq!(
        lire(&banc, &porteur, banc.tenant).await,
        StatusCode::NOT_FOUND
    );
    proprietaire(true).await;
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(directeur.user_id)
        .bind(hash_password("AutreFleuve2026").expect("hachage"))
        .execute(&banc.admin)
        .await
        .expect("mot de passe");
    assert_eq!(
        lire(&banc, &porteur, banc.tenant).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_second_facteur_actif_reste_exige_d_une_ecole_fermee() {
    let banc = banc().await;
    let directeur = &banc.directeur;
    let preuve = banc.confirmation(directeur);
    let entetes = [("X-Step-Up-Token", preuve.as_str())];
    let (code, corps) = banc
        .appeler_avec(
            "POST",
            "/api/v1/auth/mfa/enroll",
            directeur,
            Some(json!({})),
            &entetes,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{corps}");
    let cle = corps["manual_key"].as_str().expect("clé").to_string();
    let totp = |decalage: i64| {
        let pas = crate::session::maintenant_unix().div_euclid(MFA_TOTP_PERIOD_SECONDS);
        generer_code_totp(&cle, pas + decalage).expect("code")
    };
    let (code, corps) = banc
        .appeler_avec(
            "POST",
            "/api/v1/auth/mfa/confirm",
            directeur,
            Some(json!({ "code": totp(0) })),
            &entetes,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{corps}");

    passer(&banc, banc.tenant, "suspended").await;
    let (code, corps) = se_connecter(&banc, directeur, MOT_DE_PASSE).await;
    assert_eq!(code, StatusCode::OK, "{corps}");
    assert_eq!(corps["mfa_required"], true);
    assert_eq!(
        corps.get("data"),
        None,
        "le mot de passe seul ne donne rien"
    );
    let (code, refus) = poster(
        &banc,
        "/api/v1/auth/mfa/verify",
        json!({ "mfa_ticket": corps["mfa_ticket"], "code": totp(1) }),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "{refus}");
    let porteur = muni(directeur, &refus);
    assert_eq!(lire(&banc, &porteur, banc.tenant).await, StatusCode::OK);

    // Le ticket porte l'empreinte des deux facteurs : perdre le second l'annule.
    sqlx::query("DELETE FROM mfa_credentials WHERE user_id = $1")
        .bind(directeur.user_id)
        .execute(&banc.admin)
        .await
        .expect("second facteur");
    assert_eq!(
        lire(&banc, &porteur, banc.tenant).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_personne_active_ailleurs_atteint_aussi_son_ecole_fermee() {
    let banc = banc().await;
    let (fermee, _) = banc.autre_etablissement().await;
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, is_owner, joined_at)
         VALUES (gen_random_uuid(), $1, $2, 'active', true, now())",
    )
    .bind(fermee)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("seconde école");
    // Ouverte, elle n'a rien à faire ici.
    assert_eq!(
        lire(&banc, &banc.directeur, fermee).await,
        StatusCode::NOT_FOUND
    );
    passer(&banc, fermee, "archived").await;
    assert_eq!(lire(&banc, &banc.directeur, fermee).await, StatusCode::OK);
    assert_eq!(
        lire(&banc, &banc.directeur, banc.tenant).await,
        StatusCode::NOT_FOUND
    );
}
