//! Conduite et application de toute une classe, saisies par son titulaire.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Compte;

use crate::jeu::{Jeu, chemin};

const GRILLE: &str = "/appraisals";

/// L'enseignant de mathématiques devient titulaire de la classe A.
async fn nommer_titulaire(jeu: &Jeu) {
    sqlx::query(
        "INSERT INTO homeroom_assignments
             (id, tenant_id, academic_year_id, class_id, teacher_id, created_by, start_date)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, DATE '2026-09-07')",
    )
    .bind(jeu.banc.tenant)
    .bind(jeu.ecole.annee)
    .bind(jeu.ecole.classe_a)
    .bind(jeu.ecole.enseignant_id)
    .bind(jeu.banc.directeur.user_id)
    .execute(&jeu.banc.admin)
    .await
    .expect("titulaire");
}

async fn lire(jeu: &Jeu, compte: &Compte) -> (StatusCode, Value) {
    let route = format!("{GRILLE}{}", jeu.cible());
    jeu.appeler("GET", &route, compte, None).await
}

fn saisie(jeu: &Jeu, lignes: Value) -> Option<Value> {
    let mut corps = jeu.semestre();
    corps["entries"] = lignes;
    Some(corps)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_titulaire_saisit_conduite_et_application_en_une_seule_grille() {
    let jeu = Jeu::complet().await;
    let titulaire = &jeu.ecole.enseignant;
    assert_eq!(
        lire(&jeu, titulaire).await.0,
        StatusCode::NOT_FOUND,
        "enseigner dans la classe ne suffit pas"
    );
    nommer_titulaire(&jeu).await;
    // Avant la génération, la grille dit qui n'a pas encore de bulletin.
    let (statut, vide) = lire(&jeu, titulaire).await;
    assert_eq!(statut, StatusCode::OK, "{vide}");
    assert_eq!(
        (
            &vide["total"],
            &vide["not_generated"],
            &vide["items"][0]["id"]
        ),
        (&json!(4), &json!(4), &Value::Null)
    );

    jeu.generer().await;
    let (_, grille) = lire(&jeu, titulaire).await;
    assert_eq!(grille["not_generated"], 0);
    let eleves: Vec<&Value> = grille["items"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| &ligne["student"]["display_name"])
        .collect();
    assert_eq!(
        eleves,
        [
            "Ilunga Chantal",
            "Kabila Aline",
            "Mbuyi Benoît",
            "Tshibangu David"
        ]
    );
    for secret in ["percentage", "rank", "decision", "snapshot"] {
        assert!(
            grille["items"][0].get(secret).is_none(),
            "{secret} n'est pas encore publié"
        );
    }

    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": [ids[0]] })))
        .await;
    let (_, grille) = lire(&jeu, titulaire).await;
    let ligne = |rang: usize, conduite: &str, application: &str| {
        let lue = &grille["items"][rang];
        json!({
            "id": lue["id"], "conduct": conduite, "application": application,
            "version": lue["version"],
        })
    };
    let (statut, corps) = jeu
        .appeler(
            "PUT",
            GRILLE,
            titulaire,
            saisie(
                &jeu,
                json!([ligne(0, "Bonne", "Assez bonne"), ligne(1, "Très bonne", "")]),
            ),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["updated"], 2);
    assert_eq!(corps["items"][0]["conduct"], "Bonne");
    assert_eq!(corps["items"][1]["application"], Value::Null);
    let detail = jeu.reussir("GET", &chemin(&ids[0]), None).await;
    assert_eq!(
        (
            &detail["snapshot"]["conduct"],
            &detail["status"],
            &detail["checksum_valid"]
        ),
        (&json!("Bonne"), &json!("generated"), &json!(true)),
        "relu puis modifié, il se relit à nouveau"
    );
    assert_eq!(jeu.banc.audits("reportcard.appraised").await, 2);

    // Une ligne dépassée : rien ne s'enregistre, et l'on sait laquelle.
    let (statut, refus) = jeu
        .appeler(
            "PUT",
            GRILLE,
            titulaire,
            saisie(
                &jeu,
                json!([ligne(1, "Mauvaise", ""), ligne(2, "Bonne", "")]),
            ),
        )
        .await;
    assert_eq!(
        (statut, refus["code"].as_str()),
        (StatusCode::CONFLICT, Some("VERSION_CONFLICT"))
    );
    assert_eq!(
        refus["data"]["report_cards"][0]["display_name"],
        "Kabila Aline"
    );
    let (_, relue) = lire(&jeu, titulaire).await;
    assert_eq!(relue["items"][2]["conduct"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_grille_de_conduite_reste_dans_sa_classe_et_avant_la_publication() {
    let jeu = Jeu::complet().await;
    nommer_titulaire(&jeu).await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let titulaire = &jeu.ecole.enseignant;
    let lignes = json!([{ "id": ids[0], "conduct": "B", "version": 1 }]);
    let (_, etranger) = jeu.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&jeu.ecole.enseignant_b, StatusCode::NOT_FOUND),
        (&etranger, StatusCode::NOT_FOUND),
        (&jeu.ecole.parent, StatusCode::FORBIDDEN),
        (&jeu.ecole.eleve, StatusCode::FORBIDDEN),
    ] {
        assert_eq!(lire(&jeu, compte).await.0, attendu);
        let (statut, _) = jeu
            .appeler("PUT", GRILLE, compte, saisie(&jeu, lignes.clone()))
            .await;
        assert_eq!(statut, attendu);
    }
    // Le bulletin d'une autre période ne passe pas par celle-ci.
    let mut ailleurs = saisie(&jeu, lignes.clone()).expect("saisie");
    ailleurs["period_id"] = json!(jeu.ecole.semestres[1]);
    let (statut, _) = jeu.appeler("PUT", GRILLE, titulaire, Some(ailleurs)).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    // La même ligne deux fois : laquelle garder ?
    let double = json!([lignes[0], lignes[0]]);
    let (statut, _) = jeu
        .appeler("PUT", GRILLE, titulaire, saisie(&jeu, double))
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);

    jeu.publier(&ids).await;
    let (_, grille) = lire(&jeu, titulaire).await;
    assert_eq!(grille["items"][0]["editable"], false);
    let (statut, corps) = jeu
        .appeler("PUT", GRILLE, titulaire, saisie(&jeu, lignes))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("REPORTCARD_ALREADY_PUBLISHED"))
    );
}

/// FR-TCH-005 : à ses dates, le remplaçant du titulaire remplit la grille à sa place.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn pendant_un_remplacement_la_grille_revient_au_remplacant() {
    let jeu = Jeu::complet().await;
    nommer_titulaire(&jeu).await;
    jeu.generer().await;
    let titulaire = &jeu.ecole.enseignant;
    let (joel, joel_id) = jeu.banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    assert_eq!(lire(&jeu, &joel).await.0, StatusCode::NOT_FOUND);
    let remplacement = jeu
        .banc
        .remplacer(
            (jeu.ecole.classe_a, None),
            jeu.ecole.enseignant_id,
            joel_id,
            (0, 3),
        )
        .await;
    let (statut, grille) = lire(&jeu, &joel).await;
    assert_eq!(statut, StatusCode::OK, "{grille}");
    // L'écran des bulletins ne propose la grille qu'à qui peut la remplir.
    for (compte, attendu) in [
        (&joel, true),
        (titulaire, false),
        (&jeu.banc.directeur, true),
    ] {
        let (_, liste) = jeu.appeler("GET", &jeu.cible(), compte, None).await;
        assert_eq!(liste["can_appraise"], attendu, "{liste}");
    }
    let ligne = json!([{
        "id": grille["items"][0]["id"], "version": grille["items"][0]["version"],
        "conduct": "Bonne", "application": "Assez bonne",
    }]);
    let (statut, refus) = jeu
        .appeler("PUT", GRILLE, titulaire, saisie(&jeu, ligne.clone()))
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{refus}");
    let (statut, corps) = jeu.appeler("PUT", GRILLE, &joel, saisie(&jeu, ligne)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // Publiés, la personne remplacée lit toujours les bulletins de sa classe.
    jeu.publier(&jeu.ids().await).await;
    let (statut, liste) = jeu.appeler("GET", &jeu.cible(), titulaire, None).await;
    assert_eq!(statut, StatusCode::OK, "{liste}");
    assert_eq!(liste["items"].as_array().map(Vec::len), Some(4));

    // Arrêté, le remplacement rend la grille au titulaire et la ferme au remplaçant.
    sqlx::query(
        "UPDATE assignment_replacements SET status = 'cancelled'
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(jeu.banc.tenant)
    .bind(remplacement)
    .execute(&jeu.banc.admin)
    .await
    .expect("arrêt");
    assert_eq!(lire(&jeu, titulaire).await.0, StatusCode::OK);
    assert_eq!(lire(&jeu, &joel).await.0, StatusCode::NOT_FOUND);
}
