//! UX-RCP-03 : vérifier un bulletin imprimé, sans compte.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::textes_du_pdf;

use crate::jeu::{Jeu, chemin, notes};

struct Reponse {
    statut: StatusCode,
    entetes: axum::http::HeaderMap,
    corps: Value,
}

async fn verifier(jeu: &Jeu, code: &str, ip: &str) -> Reponse {
    let (statut, entetes, octets) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-card-verifications/{code}"),
            None,
            None,
            &[("X-Forwarded-For", ip)],
        )
        .await;
    Reponse {
        statut,
        entetes,
        corps: serde_json::from_slice(&octets).expect("réponse JSON"),
    }
}

async fn code_de(jeu: &Jeu, id: &Value) -> Value {
    let detail = jeu.reussir("GET", &chemin(id), None).await;
    detail["snapshot"]["verification_code"].clone()
}

async fn imprime(jeu: &Jeu, id: &Value) -> String {
    let (statut, _, pdf) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards{}/pdf", chemin(id)),
            Some(&jeu.banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    textes_du_pdf(&pdf).join(" ")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_imprime_se_verifie_sans_compte_et_ne_dit_que_l_essentiel() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    assert_eq!(
        code_de(&jeu, &ids[1]).await,
        Value::Null,
        "un brouillon ne se vérifie pas"
    );
    assert!(!imprime(&jeu, &ids[1]).await.contains("Vérifier"));
    jeu.publier(&ids).await;
    assert!(
        imprime(&jeu, &ids[1])
            .await
            .contains("Vérifier ce bulletin")
    );

    let code = code_de(&jeu, &ids[1]).await;
    let code = code.as_str().expect("code").to_string();
    let ip = "203.0.113.61";
    let detail = jeu.reussir("GET", &chemin(&ids[1]), None).await;
    let lue = verifier(&jeu, &code, ip).await;
    assert_eq!(lue.statut, StatusCode::OK, "{}", lue.corps);
    assert_eq!(
        lue.corps,
        json!({
            "status": "authentic", "school": "École du banc", "year": "2026-2027",
            "period": "Semestre 1", "class": "1re Électronique A", "number": detail["number"],
            "issued_on": detail["snapshot"]["issued_on"], "percentage": "75.0",
            "student_initials": "K. A.",
        }),
        "ni nom, ni matricule, ni notes, ni rang, ni identifiant"
    );
    assert_eq!(lue.entetes["x-robots-tag"], "noindex, nofollow");
    assert_eq!(lue.entetes["cache-control"], "no-store");
    // Le code du PDF s'écrit sans tirets.
    let court = verifier(&jeu, &code.replace('-', ""), ip).await;
    assert_eq!(court.corps, lue.corps);

    // Un code inconnu, mal écrit, ou l'identifiant du bulletin : même réponse.
    let inconnu = uuid::Uuid::new_v4().to_string();
    for essai in [&inconnu, "abc", ids[1].as_str().expect("identifiant")] {
        let lue = verifier(&jeu, essai, ip).await;
        assert_eq!(lue.statut, StatusCode::NOT_FOUND, "{essai}");
        assert_eq!(lue.corps["code"], "REPORT_CARD_UNKNOWN");
        assert_eq!(lue.entetes["x-robots-tag"], "noindex, nofollow");
    }

    // Corrigé par un avenant, l'ancien papier le dit ; le nouveau a son propre code.
    jeu.resultat(
        &jeu.ecole.eleves_a[0],
        jeu.ecole.cours_a[0],
        0,
        notes("8", "7", "18"),
    )
    .await;
    let nouveau = jeu
        .reussir(
            "POST",
            &format!("{}/amend", chemin(&ids[1])),
            Some(json!({ "reason": "Examen recompté" })),
        )
        .await;
    assert_eq!(verifier(&jeu, &code, ip).await.corps["status"], "authentic");
    jeu.publier(&[nouveau["id"].clone()]).await;
    let ancien = verifier(&jeu, &code, ip).await;
    assert_eq!(
        (&ancien.corps["status"], &ancien.corps["percentage"]),
        (&json!("amended"), &json!("75.0"))
    );
    let suivant = code_de(&jeu, &nouveau["id"]).await;
    let suivant = suivant.as_str().expect("code");
    assert_ne!(suivant, code);
    assert_eq!(
        verifier(&jeu, suivant, ip).await.corps["status"],
        "authentic"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_altere_n_est_jamais_dit_authentique() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    let code = code_de(&jeu, &ids[0]).await;
    jeu.alterer(&ids[0]).await;
    let lue = verifier(&jeu, code.as_str().expect("code"), "203.0.113.62").await;
    assert_eq!(lue.statut, StatusCode::NOT_FOUND, "{}", lue.corps);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_ecole_peut_se_passer_du_code_et_les_essais_sont_limites() {
    let jeu = Jeu::complet().await;
    let modele = jeu.reussir("GET", "/template", None).await;
    assert_eq!(
        modele["settings"]["verification_code"], true,
        "activé par défaut"
    );
    let mut reglages = modele["settings"].clone();
    reglages["verification_code"] = json!(false);
    jeu.reussir(
        "PUT",
        "/template",
        Some(json!({
            "annual_aggregation": modele["annual_aggregation"], "settings": reglages,
            "version": modele["version"],
        })),
    )
    .await;
    let ids = jeu.tout_publier().await;
    assert_eq!(code_de(&jeu, &ids[0]).await, Value::Null);
    assert!(!imprime(&jeu, &ids[0]).await.contains("Vérifier"));

    let ip = "203.0.113.63";
    for _ in 0..120 {
        assert_eq!(
            verifier(&jeu, "abc", ip).await.statut,
            StatusCode::NOT_FOUND
        );
    }
    let refus = verifier(&jeu, "abc", ip).await;
    assert_eq!(refus.statut, StatusCode::TOO_MANY_REQUESTS);
    assert!(refus.entetes.contains_key("retry-after"));
    assert_eq!(
        verifier(&jeu, "abc", "203.0.113.64").await.statut,
        StatusCode::NOT_FOUND,
        "un autre visiteur n'en souffre pas"
    );
}
