//! FR-EXM-003 : « comptée » et « visible des familles » sont deux choses.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::commun::{Contexte, champs, eleve};

async fn version(contexte: &Contexte, evaluation: uuid::Uuid) -> Value {
    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!("/evaluations/{evaluation}"),
            &contexte.banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps["version"].clone()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn masquer_des_notes_aux_familles_exige_un_motif_et_ne_change_aucun_resultat() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let id = contexte
        .publiee(ecole.cours_a[0], &["16", "10"], json!({}))
        .await;
    let masquer = format!("/evaluations/{id}/hide");
    let montrer = format!("/evaluations/{id}/show");
    let avant = contexte
        .resultats(directeur, ecole.classe_a, ecole.periodes[0])
        .await;
    let v = version(&contexte, id).await;
    let motif = |version: &Value| Some(json!({ "reason": "Barème à revoir", "version": version }));

    let (_, etranger) = contexte.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&ecole.enseignant, StatusCode::FORBIDDEN),
        (&ecole.parent, StatusCode::FORBIDDEN),
        (&etranger, StatusCode::NOT_FOUND),
    ] {
        let (statut, _) = contexte.appeler("POST", &masquer, compte, motif(&v)).await;
        assert_eq!(statut, attendu);
    }
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &masquer,
            directeur,
            Some(json!({ "reason": " ok ", "version": v })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(champs(&corps), ["reason"]);
    let (statut, corps) = contexte
        .appeler("POST", &masquer, directeur, motif(&json!(1)))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("VERSION_CONFLICT"))
    );

    let (statut, corps) = contexte
        .appeler("POST", &masquer, directeur, motif(&v))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (
            &corps["status"],
            &corps["visible_to_families"],
            &corps["hidden_reason"],
            &corps["editable"],
        ),
        (
            &json!("published"),
            &json!(false),
            &json!("Barème à revoir"),
            &json!(false),
        ),
        "masquée, elle reste publiée et verrouillée"
    );
    let apres = contexte
        .resultats(directeur, ecole.classe_a, ecole.periodes[0])
        .await;
    assert_eq!(
        eleve(&apres, "Kabila Aline")["percentage"],
        eleve(&avant, "Kabila Aline")["percentage"],
        "elle compte toujours"
    );
    let (_, trace) = contexte.audit("evaluation.hidden").await;
    assert_eq!(trace["reason"], "Barème à revoir");
    let (statut, corps) = contexte
        .appeler("POST", &masquer, directeur, motif(&corps["version"]))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("EVALUATION_ALREADY_HIDDEN"))
    );

    // Le filtre « masquées » la retrouve, et elle seule.
    contexte.publiee(ecole.cours_a[1], &["12"], json!({})).await;
    let (_, liste) = contexte
        .appeler("GET", "/evaluations?status=hidden", directeur, None)
        .await;
    assert_eq!(liste["total"], 1, "{liste}");
    assert_eq!(liste["items"][0]["id"], json!(id));

    // Corriger une note masquée n'en dit rien aux familles.
    let recues = contexte.notifications(&ecole.parent).await.len();
    let (_, grille) = contexte
        .appeler("GET", &format!("/evaluations/{id}/marks"), directeur, None)
        .await;
    let ligne = grille["marks"]
        .as_array()
        .expect("notes")
        .iter()
        .find(|ligne| ligne["student"]["display_name"] == "Kabila Aline")
        .expect("ligne");
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/marks/{}/correct", ligne["mark_id"].as_str().expect("id")),
            directeur,
            Some(json!({
                "score": "17", "reason": "Erreur de report", "version": ligne["version"],
            })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["family_notified"], false);
    assert_eq!(contexte.notifications(&ecole.parent).await.len(), recues);

    let v = version(&contexte, id).await;
    let (statut, corps) = contexte
        .appeler("POST", &montrer, directeur, Some(json!({ "version": v })))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (&corps["visible_to_families"], &corps["hidden_reason"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(contexte.banc.audits("evaluation.shown").await, 1);
    let avis = contexte.notifications(&ecole.parent).await;
    assert_eq!(avis.len(), recues + 1, "les familles sont prévenues");
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &montrer,
            directeur,
            Some(json!({ "version": corps["version"] })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("EVALUATION_ALREADY_VISIBLE"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_note_peut_compter_sans_que_les_familles_la_voient() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let id = contexte.creer(directeur, ecole.cours_a[0], json!({})).await;
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/evaluations/{id}/hide"),
            directeur,
            Some(json!({ "reason": "Trop tôt pour cela", "version": 1 })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("EVALUATION_NOT_PUBLISHED"))
    );
    contexte.noter(directeur, id, &["16", "10", "8", "4"]).await;
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/evaluations/{id}/publish"),
            directeur,
            Some(json!({ "visible_to_families": false })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (&corps["status"], &corps["visible_to_families"]),
        (&json!("published"), &json!(false))
    );
    let resultats = contexte
        .resultats(directeur, ecole.classe_a, ecole.periodes[0])
        .await;
    assert_eq!(eleve(&resultats, "Kabila Aline")["percentage"], "80.0");
    assert!(contexte.notifications(&ecole.parent).await.is_empty());
    let (_, trace) = contexte.audit("evaluation.published").await;
    assert_eq!(trace["visible_to_families"], false);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_notes_d_un_bulletin_publie_ne_se_masquent_plus() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let id = contexte.publiee(ecole.cours_a[0], &["16"], json!({})).await;
    let masquer = async || {
        let corps = json!({
            "reason": "Barème à revoir", "version": version(&contexte, id).await,
        });
        contexte
            .appeler(
                "POST",
                &format!("/evaluations/{id}/hide"),
                directeur,
                Some(corps),
            )
            .await
    };
    // Tshibangu n'a pas de note dans cette évaluation : son bulletin ne s'en sert pas.
    contexte
        .bulletin_publie(ecole.eleves_a[3].inscription, Some(ecole.periodes[0]))
        .await;
    let (statut, corps) = masquer().await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/evaluations/{id}/show"),
            directeur,
            Some(json!({ "version": corps["version"] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // Le bulletin du semestre et celui de l'année portent aussi les notes de la période.
    for periode in [Some(ecole.semestres[0]), None] {
        contexte
            .bulletin_publie(ecole.eleves_a[0].inscription, periode)
            .await;
    }
    let (statut, corps) = masquer().await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("EVALUATION_IN_REPORT_CARDS")),
        "{corps}"
    );
    assert_eq!(corps["data"]["report_cards"], 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_fermee_ne_dit_ses_bulletins_publies_que_s_ils_le_sont() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let id = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let saisir = async || {
        let (statut, corps) = contexte
            .appeler(
                "PUT",
                &format!("/evaluations/{id}/marks"),
                &ecole.enseignant,
                Some(json!({ "marks": contexte.lignes(&["9"]) })),
            )
            .await;
        assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY, "{corps}");
        corps["message"].as_str().expect("message").to_string()
    };
    let passer = async |statut: &str| {
        sqlx::query("UPDATE academic_periods SET status = $1 WHERE id = $2")
            .bind(statut)
            .bind(ecole.periodes[0])
            .execute(&contexte.banc.admin)
            .await
            .expect("période");
    };
    passer("closed").await;
    assert_eq!(
        saisir().await,
        "Cette période est clôturée. La direction peut la rouvrir."
    );
    contexte
        .bulletin_publie(ecole.eleves_a[0].inscription, Some(ecole.semestres[0]))
        .await;
    assert_eq!(
        saisir().await,
        "Cette période est clôturée et ses bulletins sont publiés."
    );
    passer("locked").await;
    assert_eq!(
        saisir().await,
        "Cette période est verrouillée et ses bulletins sont publiés."
    );
}
