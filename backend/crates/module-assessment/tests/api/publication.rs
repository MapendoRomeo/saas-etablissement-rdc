//! US-11-04 : publication, correction motivée, historique et notifications.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::commun::{Contexte, champs, identifiant};

fn mark_id(corps: &Value, nom: &str) -> String {
    corps["marks"]
        .as_array()
        .expect("notes")
        .iter()
        .find(|ligne| ligne["student"]["display_name"] == nom)
        .and_then(|ligne| ligne["mark_id"].as_str())
        .unwrap_or_else(|| panic!("note de {nom} attendue"))
        .to_string()
}

async fn statuts(contexte: &Contexte, evaluation: uuid::Uuid) -> Vec<(String, bool)> {
    sqlx::query_as(
        "SELECT status, published_at IS NOT NULL FROM marks
         WHERE tenant_id = $1 AND evaluation_id = $2 ORDER BY status, id",
    )
    .bind(contexte.banc.tenant)
    .bind(evaluation)
    .fetch_all(&contexte.banc.admin)
    .await
    .expect("statuts")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_publication_signale_les_manquantes_puis_verrouille_et_previent_les_familles() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let id = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let publier = format!("/evaluations/{id}/publish");

    let (statut, _) = contexte
        .appeler("POST", &publier, &ecole.enseignant, None)
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN, "l'enseignant ne publie pas");
    let (statut, corps) = contexte.appeler("POST", &publier, directeur, None).await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("NO_MARKS"))
    );

    contexte
        .noter(&ecole.enseignant, id, &["16.5", "A", "12", ""])
        .await;
    let (statut, corps) = contexte.appeler("POST", &publier, directeur, None).await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("MARKS_MISSING"))
    );
    assert_eq!(
        corps["data"]["missing"][0]["student"]["display_name"],
        "Tshibangu David"
    );
    assert_eq!(corps["data"]["missing"].as_array().map(Vec::len), Some(1));
    assert_eq!(contexte.banc.audits("evaluation.published").await, 0);
    assert!(contexte.notifications(&ecole.parent).await.is_empty());

    let corps = contexte.publier(id).await;
    assert_eq!(
        (
            &corps["status"],
            &corps["editable"],
            &corps["missing_count"]
        ),
        (&json!("published"), &json!(false), &json!(1))
    );
    let lignes = statuts(&contexte, id).await;
    assert_eq!(
        lignes,
        vec![("published".to_string(), true); 4],
        "quatre lignes publiées"
    );
    let (_, apres) = contexte.audit("evaluation.published").await;
    assert_eq!(
        (&apres["entered"], &apres["absent"], &apres["missing"]),
        (&json!(3), &json!(1), &json!(1))
    );

    // Le parent vérifié et l'élève sont prévenus, sans la note.
    for compte in [&ecole.parent, &ecole.eleve] {
        let recues = contexte.notifications(compte).await;
        assert_eq!(recues.len(), 1, "une notification par compte");
        let (type_code, titre, texte, donnees) = &recues[0];
        assert_eq!(type_code, "evaluation.published");
        // Les données ne portent que des identifiants : un chiffre s'y trouve par hasard.
        let message = format!("{titre} {texte}");
        assert!(!message.contains("16"), "aucune note dans {message}");
        let mut cles: Vec<&String> = donnees.as_object().expect("données").keys().collect();
        cles.sort();
        assert_eq!(cles, ["class_id", "evaluation_id", "period_id"]);
        assert!(texte.contains("Mathématiques"));
    }

    let (statut, corps) = contexte.appeler("POST", &publier, directeur, None).await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("MARK_ALREADY_PUBLISHED"))
    );
    for (methode, route, corps) in [
        (
            "PUT",
            format!("/evaluations/{id}/marks"),
            Some(json!({ "marks": contexte.lignes(&["9"]) })),
        ),
        ("DELETE", format!("/evaluations/{id}"), None),
    ] {
        let (statut, corps) = contexte.appeler(methode, &route, directeur, corps).await;
        assert_eq!(
            (statut, corps["code"].as_str()),
            (StatusCode::CONFLICT, Some("MARK_ALREADY_PUBLISHED")),
            "{methode}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_note_publiee_se_corrige_avec_un_motif_historise() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let id = contexte
        .publiee(ecole.cours_a[0], &["11", "13", "12", ""], json!({}))
        .await;
    let (_, grille) = contexte
        .appeler("GET", &format!("/evaluations/{id}/marks"), directeur, None)
        .await;
    assert_eq!(grille["can_correct"], true);
    let note = mark_id(&grille, "Kabila Aline");
    let chemin = format!("/marks/{note}/correct");
    let version = grille["marks"][1]["version"].clone();

    let (statut, corps) = contexte
        .appeler(
            "POST",
            &chemin,
            directeur,
            Some(json!({ "score": "14", "reason": " ok ", "version": version })),
        )
        .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(champs(&corps), ["reason"], "motif trop court");
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &chemin,
            directeur,
            Some(json!({ "score": "21", "reason": "Erreur de report", "version": version })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("MARK_OUT_OF_RANGE"))
    );

    let correction = json!({ "score": "14", "reason": "Erreur de report", "version": version });
    let (statut, corps) = contexte
        .appeler("POST", &chemin, directeur, Some(correction.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        (
            &corps["status"],
            &corps["score"],
            &corps["published_report_cards"]
        ),
        (&json!("corrected"), &json!("14"), &json!(0))
    );
    // Une seconde correction sur la même version n'écrase pas la première.
    let (statut, corps) = contexte
        .appeler("POST", &chemin, directeur, Some(correction))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("VERSION_CONFLICT"))
    );
    assert_eq!(corps["data"]["score"], "14.00");

    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!("/marks/{note}/history"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps["items"].as_array().map(Vec::len), Some(1));
    let revision = &corps["items"][0];
    assert_eq!(
        (
            &revision["old_score"],
            &revision["new_score"],
            &revision["reason"]
        ),
        (&json!("11.00"), &json!("14.00"), &json!("Erreur de report"))
    );
    assert_eq!(
        revision["changed_by"]["user_id"].as_str(),
        Some(directeur.user_id.to_string().as_str())
    );
    let (avant, apres) = contexte.audit("mark.corrected").await;
    assert_eq!(
        (&avant["score"], &apres["score"]),
        (&json!("11.00"), &json!("14"))
    );
    assert_eq!(apres["reason"], "Erreur de report");
    assert_eq!(contexte.banc.audits("mark.corrected").await, 1);
    let recues = contexte.notifications(&ecole.parent).await;
    assert_eq!(recues.last().map(|n| n.0.as_str()), Some("mark.corrected"));
    let corrigees = statuts(&contexte, id).await;
    assert_eq!(
        corrigees[0],
        ("corrected".to_string(), true),
        "reste publiée"
    );

    // Une note manquante se complète aussi par une correction motivée.
    let (_, grille) = contexte
        .appeler("GET", &format!("/evaluations/{id}/marks"), directeur, None)
        .await;
    let manquante = mark_id(&grille, "Tshibangu David");
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/marks/{manquante}/correct"),
            &ecole.enseignant,
            Some(json!({ "score": "9", "reason": "Copie retrouvée", "version": 2 })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let (_, corps) = contexte
        .appeler(
            "GET",
            &format!("/marks/{manquante}/history"),
            directeur,
            None,
        )
        .await;
    assert_eq!(corps["items"][0]["old_score"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_commentaire_d_une_note_publiee_se_corrige_et_s_historise() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let id = contexte.publiee(ecole.cours_a[0], &["11"], json!({})).await;
    contexte
        .bulletin_publie(ecole.eleves_a[0].inscription, Some(ecole.periodes[0]))
        .await;
    let notes = format!("/evaluations/{id}/marks");
    let (_, grille) = contexte.appeler("GET", &notes, directeur, None).await;
    let note = mark_id(&grille, "Kabila Aline");
    let corriger = |corps: Value| {
        let chemin = format!("/marks/{note}/correct");
        let contexte = &contexte;
        async move {
            contexte
                .appeler("POST", &chemin, directeur, Some(corps))
                .await
        }
    };

    // Le commentaire seul se corrige ; aucun bulletin n'est à refaire pour autant.
    let (statut, corps) = corriger(json!({
        "score": "11", "comment": " Copie rendue en retard ", "reason": "Commentaire oublié",
        "version": 2,
    }))
    .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["comment"], "Copie rendue en retard");
    assert_eq!(corps["published_report_cards"], 0);
    let recues = contexte.notifications(&ecole.parent).await;
    let (_, titre, texte, _) = recues.last().expect("avis");
    assert!(texte.contains("commentaire"), "{texte}");
    assert!(!format!("{titre}{texte}").contains("Copie"), "{texte}");

    // Sans la clé, il reste ; vide, il s'efface.
    let (_, corps) = corriger(json!({
        "score": "12", "reason": "Erreur de report", "version": 3,
    }))
    .await;
    assert_eq!(corps["comment"], "Copie rendue en retard");
    assert_eq!(corps["published_report_cards"], 1, "la note, elle, compte");
    let (statut, corps) = corriger(json!({
        "score": "12", "comment": "x".repeat(501), "reason": "Erreur de report", "version": 4,
    }))
    .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(champs(&corps), ["comment"]);
    let (_, corps) = corriger(json!({
        "score": "12", "comment": "", "reason": "Commentaire sans objet", "version": 4,
    }))
    .await;
    assert_eq!(corps["comment"], Value::Null, "{corps}");
    let (statut, corps) = corriger(json!({
        "score": "12", "comment": null, "reason": "Rien ne change", "version": 5,
    }))
    .await;
    assert_eq!(statut, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(champs(&corps), ["score"]);

    let (_, historique) = contexte
        .appeler("GET", &format!("/marks/{note}/history"), directeur, None)
        .await;
    let commentaires: Vec<(&Value, &Value)> = historique["items"]
        .as_array()
        .expect("historique")
        .iter()
        .map(|revision| (&revision["old_comment"], &revision["new_comment"]))
        .collect();
    let texte = json!("Copie rendue en retard");
    assert_eq!(
        commentaires,
        [
            (&texte, &Value::Null),
            (&texte, &texte),
            (&Value::Null, &texte)
        ],
        "du plus récent au plus ancien"
    );
    let (avant, _) = contexte.audit("mark.corrected").await;
    assert_eq!(avant["comment"], texte);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn corriger_suit_la_periode_et_le_perimetre() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let directeur = &contexte.banc.directeur;
    let brouillon = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let corps = contexte.noter(&ecole.enseignant, brouillon, &["11"]).await;
    let non_publiee = mark_id(&corps, "Kabila Aline");
    let correction = |version: i64| {
        Some(json!({ "score": "5", "reason": "Erreur de report", "version": version }))
    };
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/marks/{non_publiee}/correct"),
            directeur,
            correction(1),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::CONFLICT, Some("MARK_NOT_PUBLISHED"))
    );

    contexte.publier(brouillon).await;
    let chemin = format!("/marks/{non_publiee}/correct");
    let historique = format!("/marks/{non_publiee}/history");
    let (_, etranger) = contexte.banc.autre_etablissement().await;
    for (compte, attendu) in [
        (&ecole.enseignant_b, StatusCode::NOT_FOUND),
        (&etranger, StatusCode::NOT_FOUND),
        (&ecole.parent, StatusCode::FORBIDDEN),
        (&ecole.eleve, StatusCode::FORBIDDEN),
    ] {
        let (statut, _) = contexte
            .appeler("POST", &chemin, compte, correction(2))
            .await;
        assert_eq!(statut, attendu);
        let (statut, _) = contexte.appeler("GET", &historique, compte, None).await;
        assert_eq!(statut, StatusCode::NOT_FOUND, "historique masqué");
    }

    // Saisie fermée : l'enseignant ne corrige plus, la direction oui.
    contexte
        .executer(
            "UPDATE academic_periods SET status = 'closed' WHERE tenant_id = $1 AND id = $2",
            &[ecole.periodes[0]],
        )
        .await;
    let (statut, corps) = contexte
        .appeler("POST", &chemin, &ecole.enseignant, correction(2))
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("GRADE_PERIOD_LOCKED")
        )
    );
    let (statut, _) = contexte
        .appeler("POST", &chemin, directeur, correction(2))
        .await;
    assert_eq!(statut, StatusCode::OK);
    // Période verrouillée (bulletins publiés) : plus personne.
    contexte
        .executer(
            "UPDATE academic_periods SET status = 'locked' WHERE tenant_id = $1 AND id = $2",
            &[ecole.periodes[0]],
        )
        .await;
    let (_, corps) = contexte
        .appeler(
            "POST",
            &chemin,
            directeur,
            Some(json!({ "score": "6", "reason": "Autre erreur", "version": 3 })),
        )
        .await;
    assert_eq!(corps["code"], "GRADE_PERIOD_LOCKED");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn diriger_une_classe_ne_rouvre_pas_la_saisie_de_celle_ou_l_on_enseigne() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let id = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let corps = contexte.noter(&ecole.enseignant, id, &["11"]).await;
    let note = mark_id(&corps, "Kabila Aline");
    contexte.publier(id).await;
    contexte
        .executer(
            "UPDATE academic_periods SET status = 'closed' WHERE tenant_id = $1 AND id = $2",
            &[ecole.periodes[0]],
        )
        .await;
    // L'enseignant de la classe A devient aussi préfet, pour la classe B seulement.
    contexte
        .executer(
            "WITH role AS (
                 INSERT INTO membership_role_assignments
                     (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
                 VALUES (gen_random_uuid(), $1, $2, 'system', 'PREFET_ETUDES', $4)
                 RETURNING id)
             INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), $1, role.id, 'class', $3 FROM role",
            &[
                ecole.enseignant.membership_id,
                ecole.classe_b,
                contexte.banc.directeur.user_id,
            ],
        )
        .await;
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/marks/{note}/correct"),
            &ecole.enseignant,
            Some(json!({ "score": "20", "reason": "Erreur de report", "version": 2 })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("GRADE_PERIOD_LOCKED")
        ),
        "{corps}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn publier_pendant_une_saisie_ne_laisse_aucune_note_en_brouillon() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let id = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    contexte.noter(&ecole.enseignant, id, &["10"]).await;
    let chemin = format!("/evaluations/{id}/marks");
    let publication = format!("/evaluations/{id}/publish");
    let (saisie, _) = tokio::join!(
        contexte.appeler(
            "PUT",
            &chemin,
            &ecole.enseignant,
            Some(json!({ "marks": [
                { "enrollment_id": ecole.eleves_a[1].inscription, "score": "12" },
            ] })),
        ),
        contexte.appeler(
            "POST",
            &publication,
            &contexte.banc.directeur,
            Some(json!({ "accept_missing": true })),
        ),
    );
    // Selon l'ordre d'arrivée, la saisie passe avant ou est refusée.
    assert!(
        saisie.0 == StatusCode::OK || saisie.1["code"] == "MARK_ALREADY_PUBLISHED",
        "{:?}",
        saisie
    );
    let lignes = statuts(&contexte, id).await;
    assert!(
        lignes.iter().all(|(statut, _)| statut == "published"),
        "{lignes:?}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_publie_est_signale_lors_d_une_correction() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let id = contexte.publiee(ecole.cours_a[0], &["11"], json!({})).await;
    contexte
        .bulletin_publie(ecole.eleves_a[0].inscription, Some(ecole.periodes[0]))
        .await;
    let (_, grille) = contexte
        .appeler(
            "GET",
            &format!("/evaluations/{id}/marks"),
            &contexte.banc.directeur,
            None,
        )
        .await;
    let note = mark_id(&grille, "Kabila Aline");
    let (statut, corps) = contexte
        .appeler(
            "POST",
            &format!("/marks/{note}/correct"),
            &contexte.banc.directeur,
            Some(json!({ "score": "12", "reason": "Erreur de report", "version": 2 })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(
        corps["published_report_cards"], 1,
        "un avenant est nécessaire"
    );
    assert_eq!(identifiant(&corps, "evaluation_id"), id);
}
