//! Liens signés : durée, falsification, session, débit. Les cinq familles de PDF
//! réelles sont vérifiées sur l'application assemblée (`api/tests/liens_signes.rs`).

use std::sync::Arc;

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use chrono::{DateTime, TimeDelta, Utc};
use iam::{
    DownloadClaims, SelectionClaims, sign_download_token, sign_selection_ticket,
    verify_download_token,
};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::banc::{Banc, Compte};
use crate::garde_fous::{ConfigGardeFous, GardeFous, LimitesDebit, LimiteurDebit, LimiteurMemoire};
use crate::session::maintenant_unix;
use crate::{Acteur, AppState};

const CREER: &str = "/api/v1/downloads";

/// Route directe d'essai : elle valide la session, comme les vraies.
async fn document(acteur: Acteur, Path(id): Path<Uuid>) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/pdf")],
        format!("{id} pour {}", acteur.user_id()),
    )
}

fn modules() -> Router<AppState> {
    Router::new().route("/api/v1/report-cards/{id}/pdf", get(document))
}

fn chemin(id: Uuid) -> String {
    format!("/api/v1/report-cards/{id}/pdf")
}

async fn demander(banc: &Banc, compte: &Compte, id: Uuid) -> Value {
    let corps = json!({ "path": chemin(id) });
    let (statut, lien) = banc.appeler("POST", CREER, compte, Some(corps)).await;
    assert_eq!(statut, StatusCode::CREATED, "{lien}");
    lien
}

/// Ouvre une adresse sans en-tête d'autorisation, comme un lecteur de PDF.
async fn ouvrir(banc: &Banc, adresse: &str) -> (StatusCode, HeaderMap, String) {
    let (statut, entetes, octets) = banc.appeler_brut("GET", adresse, None, None, &[]).await;
    let texte = String::from_utf8(octets).expect("texte");
    (statut, entetes, texte)
}

/// Le refus d'un lien, toujours le même.
async fn refuser(banc: &Banc, jeton: &str, cas: &str) {
    let (statut, _, corps) = ouvrir(banc, &format!("{CREER}/{jeton}")).await;
    let corps: Value = serde_json::from_str(&corps).expect("refus en JSON");
    assert_eq!(statut, StatusCode::UNAUTHORIZED, "{cas} : {corps}");
    assert_eq!(corps["code"], "DOWNLOAD_LINK_EXPIRED", "{cas}");
    assert_eq!(
        corps["message"],
        "Ce lien de téléchargement n'est plus valable. Rouvrez le document pour en obtenir un \
         nouveau.",
        "{cas}"
    );
    assert_eq!(corps["details"], json!([]), "{cas}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_ouvre_un_seul_document_pendant_cinq_minutes_sans_autre_preuve() {
    let banc = Banc::nouveau(modules()).await;
    let id = Uuid::now_v7();
    let lien = demander(&banc, &banc.directeur, id).await;
    let adresse = lien["url"].as_str().expect("adresse");
    let jeton = adresse
        .strip_prefix("/api/v1/downloads/")
        .expect("adresse relative à la racine de l'API");

    let claims = verify_download_token(banc.etat.auth.secret(), jeton, maintenant_unix())
        .expect("lien signé");
    assert_eq!(claims.path, chemin(id));
    assert_eq!(claims.exp - claims.iat, 300);
    let echeance: DateTime<Utc> =
        serde_json::from_value(lien["expires_at"].clone()).expect("échéance RFC 3339");
    assert_eq!(echeance.timestamp(), claims.exp);
    assert!((echeance - Utc::now() - TimeDelta::minutes(5)).abs() < TimeDelta::seconds(30));

    // Un lecteur de PDF peut le relire : il reste valable jusqu'à l'échéance.
    for _ in 0..2 {
        let (statut, entetes, texte) = ouvrir(&banc, adresse).await;
        assert_eq!(statut, StatusCode::OK, "{texte}");
        assert_eq!(texte, format!("{id} pour {}", banc.directeur.user_id));
        assert_eq!(entetes[header::CONTENT_TYPE], "application/pdf");
        assert_eq!(entetes[header::CACHE_CONTROL], "no-store");
        assert!(entetes.contains_key("x-request-id"));
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_expire_modifie_ou_d_un_autre_type_recoit_le_meme_refus() {
    let banc = Banc::nouveau(modules()).await;
    let secret = banc.etat.auth.secret();
    let lien = demander(&banc, &banc.directeur, Uuid::now_v7()).await;
    let jeton = lien["url"]
        .as_str()
        .and_then(|url| url.rsplit('/').next())
        .expect("jeton");
    let maintenant = maintenant_unix();
    let claims = verify_download_token(secret, jeton, maintenant).expect("lien signé");

    let expire = DownloadClaims {
        iat: maintenant - 300,
        exp: maintenant,
        ..claims.clone()
    };
    refuser(&banc, &sign_download_token(secret, &expire), "expiré").await;

    for rang in [0, jeton.len() / 2, jeton.len() - 1] {
        let autre = if jeton[rang..].starts_with('A') {
            "B"
        } else {
            "A"
        };
        let altere = format!("{}{autre}{}", &jeton[..rang], &jeton[rang + 1..]);
        refuser(&banc, &altere, &format!("signe {rang} modifié")).await;
    }

    let forge = sign_download_token(b"un-autre-secret-de-test-0123456789-abcdef", &claims);
    refuser(&banc, &forge, "autre secret").await;
    let acces = banc.directeur.jeton.strip_prefix("Bearer ").expect("accès");
    refuser(&banc, acces, "jeton d'accès").await;
    let confirmation = banc.confirmation(&banc.directeur);
    refuser(&banc, &confirmation, "identité confirmée").await;
    let ticket = SelectionClaims {
        sub: claims.sub,
        empreinte: "0123456789abcdef".into(),
        jti: Uuid::now_v7(),
        iat: maintenant,
        exp: maintenant + 300,
    };
    refuser(&banc, &sign_selection_ticket(secret, &ticket), "sélection").await;
    refuser(&banc, "nimporte-quoi", "sans structure").await;

    // Et un lien n'ouvre rien d'autre que son document.
    let porteur = format!("Bearer {jeton}");
    for adresse in ["/api/v1/me", &claims.path] {
        let (statut, _, octets) = banc
            .appeler_brut("GET", adresse, None, None, &[("Authorization", &porteur)])
            .await;
        let corps: Value = serde_json::from_slice(&octets).expect("refus");
        assert_eq!(
            (statut, &corps["code"]),
            (StatusCode::UNAUTHORIZED, &json!("SESSION_INVALID")),
            "{adresse}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_tombe_avec_la_session_qui_l_a_demande() {
    let banc = Banc::nouveau(modules()).await;
    let compte = banc.compte("DIRECTEUR").await;
    let lien = demander(&banc, &compte, Uuid::now_v7()).await;
    let adresse = lien["url"].as_str().expect("adresse");
    let jeton = adresse.rsplit('/').next().expect("jeton");
    let autre = demander(&banc, &banc.directeur, Uuid::now_v7()).await;
    assert_eq!(ouvrir(&banc, adresse).await.0, StatusCode::OK);

    let (statut, _, _) = banc
        .appeler_brut("POST", "/api/v1/auth/logout", Some(&compte), None, &[])
        .await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    refuser(&banc, jeton, "session fermée").await;
    // Les autres sessions gardent leurs liens.
    let autre = autre["url"].as_str().expect("adresse");
    assert_eq!(ouvrir(&banc, autre).await.0, StatusCode::OK);

    // École suspendue : plus aucun lien de cette école ne s'ouvre.
    sqlx::query("UPDATE tenants SET status = 'suspended' WHERE id = $1")
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("suspension");
    let jeton = autre.rsplit('/').next().expect("jeton");
    refuser(&banc, jeton, "école suspendue").await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lien_se_demande_avec_une_session_et_un_chemin_admis() {
    let banc = Banc::nouveau(modules()).await;
    let id = Uuid::now_v7();
    let corps = json!({ "path": chemin(id) });
    let (statut, _, octets) = banc
        .appeler_brut("POST", CREER, None, Some(corps), &[])
        .await;
    let refus: Value = serde_json::from_slice(&octets).expect("refus");
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::UNAUTHORIZED, &json!("SESSION_INVALID"))
    );

    for corps in [
        json!({ "path": format!("{}?copie=1", chemin(id)) }),
        json!({ "path": format!("/api/v1/report-cards/{id}") }),
        json!({ "path": "/api/v1/me" }),
        json!({ "path": format!("/api/v1/documents/{id}/download") }),
        json!({ "path": "" }),
        json!({}),
    ] {
        let (statut, refus) = banc
            .appeler("POST", CREER, &banc.directeur, Some(corps.clone()))
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        assert_eq!(refus["code"], "VALIDATION_ERROR", "{corps}");
        let detail = refus["details"][0].as_str().expect("détail");
        assert!(detail.starts_with("path : "), "{corps} : {detail}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_adresse_la_plus_longue_passe_par_le_relais_du_site() {
    let banc = Banc::nouveau(modules()).await;
    let corps = json!({ "path": format!("/api/v1/finance/credit-notes/{}/pdf", Uuid::now_v7()) });
    let (_, lien) = banc
        .appeler("POST", CREER, &banc.directeur, Some(corps))
        .await;
    // `LONGUEUR_MAX_CHEMIN`, dans `web/src/lib/auth/bff-relais.ts`.
    let adresse = lien["url"].as_str().expect("adresse");
    assert!(adresse.len() <= 512, "{} signes", adresse.len());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn demander_puis_ouvrir_un_lien_compte_la_personne_et_jamais_son_adresse() {
    let mut banc = Banc::nouveau(modules()).await;
    banc.etat.garde_fous = Arc::new(GardeFous::nouveau(
        ConfigGardeFous {
            limites: LimitesDebit {
                api_ip: 1,
                api_utilisateur: 5,
                ..LimitesDebit::default()
            },
            mandataires_de_confiance: 1,
            ..ConfigGardeFous::default()
        },
        LimiteurDebit::Memoire(LimiteurMemoire::new()),
    ));
    banc.app = crate::composer(banc.etat.clone(), modules());
    let visiter = async |adresse: &str, visiteur: &str| {
        let entetes = [("X-Forwarded-For", visiteur)];
        let (statut, entetes, _) = banc
            .appeler_brut("GET", adresse, None, None, &entetes)
            .await;
        (statut, entetes)
    };

    // Trois demandes et deux ouvertures sans session, d'une même adresse : la limite
    // de l'adresse serait dépassée dès la deuxième, celle de la personne ne l'est pas.
    let mut liens = Vec::new();
    for _ in 0..3 {
        let lien = demander(&banc, &banc.directeur, Uuid::now_v7()).await;
        liens.push(lien["url"].as_str().expect("adresse").to_string());
    }
    let (ici, ailleurs) = ("203.0.113.7", "203.0.113.8");
    assert_eq!(visiter(&liens[0], ici).await.0, StatusCode::OK);
    assert_eq!(visiter(&liens[1], ici).await.0, StatusCode::OK);
    let (statut, entetes) = visiter(&liens[2], ici).await;
    assert_eq!(statut, StatusCode::TOO_MANY_REQUESTS);
    assert!(entetes.contains_key(header::RETRY_AFTER));
    // Changer d'adresse n'y fait rien ; un voisin de la même adresse n'attend pas.
    assert_eq!(
        visiter(&liens[2], ailleurs).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
    let voisin = banc.compte("PARENT").await;
    let voisin = demander(&banc, &voisin, Uuid::now_v7()).await;
    let voisin = voisin["url"].as_str().expect("adresse");
    assert_eq!(visiter(voisin, ici).await.0, StatusCode::OK);
}
