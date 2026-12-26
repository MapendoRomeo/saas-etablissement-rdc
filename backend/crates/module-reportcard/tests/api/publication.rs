//! US-12-05 et US-12-07 : publication immuable, notifications, avenants.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::jeu::{Jeu, chemin, notes};

async fn notifications(jeu: &Jeu, type_code: &str) -> Vec<(Uuid, String)> {
    sqlx::query_as(
        "SELECT recipient_user_id, body FROM notifications
         WHERE tenant_id = $1 AND notification_type = $2 ORDER BY recipient_user_id",
    )
    .bind(jeu.banc.tenant)
    .bind(type_code)
    .fetch_all(&jeu.banc.admin)
    .await
    .expect("notifications")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn publier_fige_le_bulletin_et_previent_la_famille() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let lot = json!({ "ids": ids });
    jeu.refuser(
        "POST",
        "/publish",
        Some(lot.clone()),
        (409, "REPORTCARD_NOT_REVIEWED"),
    )
    .await;
    assert_eq!(
        jeu.reussir("POST", "/review", Some(lot.clone())).await["reviewed"],
        4
    );
    let resume = jeu.reussir("POST", "/publish", Some(lot.clone())).await;
    // Kabila : son compte et celui de sa mère. Le lien non vérifié ne reçoit rien.
    assert_eq!(
        (&resume["published"], &resume["notified_accounts"]),
        (&json!(4), &json!(2))
    );
    let mut attendus = [jeu.ecole.parent.user_id, jeu.ecole.eleve.user_id];
    attendus.sort_unstable();
    let recues = notifications(&jeu, "reportcard.published").await;
    assert_eq!(
        recues.iter().map(|(compte, _)| *compte).collect::<Vec<_>>(),
        attendus
    );
    assert_eq!(
        recues[0].1,
        "Le bulletin « Semestre 1 » de Kabila Aline est disponible."
    );

    let detail = jeu.reussir("GET", &chemin(&ids[1]), None).await;
    assert_eq!(
        (&detail["status"], &detail["checksum_valid"]),
        (&json!("published"), &json!(true))
    );
    assert!(detail["snapshot"]["publication"]["published_at"].is_string());

    // Plus rien ne le modifie : ni l'API, ni une nouvelle génération, ni la base.
    jeu.refuser(
        "POST",
        "/publish",
        Some(lot.clone()),
        (409, "REPORTCARD_ALREADY_PUBLISHED"),
    )
    .await;
    jeu.refuser(
        "POST",
        "/review",
        Some(lot),
        (409, "REPORTCARD_ALREADY_PUBLISHED"),
    )
    .await;
    let conduite = json!({ "conduct": "B", "version": detail["version"] });
    let appreciation = format!("{}/appraisal", chemin(&ids[1]));
    jeu.refuser(
        "PUT",
        &appreciation,
        Some(conduite),
        (409, "REPORTCARD_ALREADY_PUBLISHED"),
    )
    .await;
    let encore = jeu.generer().await;
    assert_eq!(
        (&encore["already_published"], &encore["updated"]),
        (&json!(4), &json!(0))
    );
    for ordre in [
        "UPDATE report_cards SET general_percentage = 99 WHERE id = $1::uuid",
        "DELETE FROM report_cards WHERE id = $1::uuid",
    ] {
        let refus = sqlx::query(ordre)
            .bind(ids[1].as_str())
            .execute(&jeu.banc.admin)
            .await;
        assert!(refus.is_err(), "{ordre}");
    }
    assert_eq!(jeu.banc.audits("reportcard.reviewed").await, 4);
    assert_eq!(jeu.banc.audits("reportcard.published").await, 4);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_bulletin_depasse_ou_sans_regle_de_decision_ne_se_publie_pas() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let lot = json!({ "ids": ids });
    jeu.reussir("POST", "/review", Some(lot.clone())).await;

    // Le résultat d'un élève change après la génération.
    jeu.resultat(
        &jeu.ecole.eleves_a[2],
        jeu.ecole.cours_a[0],
        0,
        notes("9", "9", "18"),
    )
    .await;
    let refus = jeu
        .refuser(
            "POST",
            "/publish",
            Some(lot.clone()),
            (409, "REPORTCARD_OUTDATED"),
        )
        .await;
    assert!(
        refus["data"]["count"]
            .as_u64()
            .is_some_and(|nombre| nombre >= 1)
    );
    // Tout ou rien : aucun des quatre n'a été publié.
    assert!(
        jeu.bulletins()
            .await
            .iter()
            .all(|b| b["status"] == "reviewed")
    );
    assert_eq!(jeu.banc.audits("reportcard.published").await, 0);
    assert!(notifications(&jeu, "reportcard.published").await.is_empty());

    jeu.generer().await;
    jeu.reussir("POST", "/review", Some(lot.clone())).await;
    sqlx::query("UPDATE decision_rules SET active = false WHERE tenant_id = $1")
        .bind(jeu.banc.tenant)
        .execute(&jeu.banc.admin)
        .await
        .expect("règle");
    jeu.refuser(
        "POST",
        "/publish",
        Some(lot),
        (422, "DECISION_RULE_MISSING"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_note_plus_recente_que_le_calcul_bloque_la_publication() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": ids })))
        .await;
    let evaluation = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO evaluations
             (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id, title,
              evaluation_date, max_score, status, published_at, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, 'Interrogation', DATE '2026-10-01', 10, 'published',
                 now() + interval '1 minute', $7)",
    )
    .bind(evaluation)
    .bind(jeu.banc.tenant)
    .bind(jeu.ecole.annee)
    .bind(jeu.ecole.cours_a[0])
    .bind(jeu.ecole.periodes[0])
    .bind(jeu.travaux)
    .bind(jeu.banc.directeur.user_id)
    .execute(&jeu.banc.admin)
    .await
    .expect("évaluation");
    let controles = jeu
        .reussir("GET", &format!("/checks{}", jeu.cible()), None)
        .await;
    assert_eq!(controles["blocking"][0]["code"], "RESULTS_OUTDATED");
    jeu.refuser(
        "POST",
        "/publish",
        Some(json!({ "ids": ids })),
        (409, "RESULTS_OUTDATED"),
    )
    .await;
}

/// Codes des contrôles qui bloquent la publication de la classe A.
async fn bloquants(jeu: &Jeu) -> Vec<Value> {
    let controles = jeu
        .reussir("GET", &format!("/checks{}", jeu.cible()), None)
        .await;
    controles["blocking"]
        .as_array()
        .expect("contrôles")
        .iter()
        .map(|controle| controle["code"].clone())
        .collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_coefficient_change_apres_le_calcul_bloque_la_publication() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    let lot = json!({ "ids": ids });
    jeu.reussir("POST", "/review", Some(lot.clone())).await;
    let coefficient = async |valeur: i32| {
        sqlx::query(
            "UPDATE class_subjects SET coefficient_override = $3 WHERE tenant_id = $1 AND id = $2",
        )
        .bind(jeu.banc.tenant)
        .bind(jeu.ecole.cours_a[1])
        .bind(valeur)
        .execute(&jeu.banc.admin)
        .await
        .expect("coefficient");
    };
    assert!(bloquants(&jeu).await.is_empty());
    // Le français passe de 1 à 4 : les résultats enregistrés gardent l'ancien.
    coefficient(4).await;
    assert_eq!(bloquants(&jeu).await, ["RESULTS_OUTDATED"]);
    jeu.refuser(
        "POST",
        "/publish",
        Some(lot.clone()),
        (409, "RESULTS_OUTDATED"),
    )
    .await;

    // Une période verrouillée garde ses résultats : rien n'est à recalculer.
    jeu.statut_periode(0, "locked").await;
    assert!(bloquants(&jeu).await.is_empty());
    jeu.statut_periode(0, "closed").await;

    coefficient(1).await;
    assert!(bloquants(&jeu).await.is_empty());
    let publies = jeu.reussir("POST", "/publish", Some(lot)).await;
    assert_eq!(publies["published"], 4);
}

/// Évaluation publiée du cours de mathématiques de la classe B, et la note
/// qu'y a obtenue un élève. Publiée et notée la veille du calcul.
async fn note_en_classe_b(jeu: &Jeu, inscription: Uuid) -> Uuid {
    let evaluation = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO evaluations
             (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id, title,
              evaluation_date, max_score, status, published_at, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, 'Interrogation', DATE '2026-10-01', 10, 'published',
                 now() - interval '1 day', $7)",
    )
    .bind(evaluation)
    .bind(jeu.banc.tenant)
    .bind(jeu.ecole.annee)
    .bind(jeu.ecole.cours_b[0])
    .bind(jeu.ecole.periodes[0])
    .bind(jeu.travaux)
    .bind(jeu.banc.directeur.user_id)
    .execute(&jeu.banc.admin)
    .await
    .expect("évaluation");
    sqlx::query_scalar(
        "INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, score, status, entered_by,
                            published_at, updated_at)
         VALUES (gen_random_uuid(), $1, $2, $3, 9, 'published', $4, now() - interval '1 day',
                 now() - interval '1 day')
         RETURNING id",
    )
    .bind(jeu.banc.tenant)
    .bind(evaluation)
    .bind(inscription)
    .bind(jeu.banc.directeur.user_id)
    .fetch_one(&jeu.banc.admin)
    .await
    .expect("note")
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_notes_d_un_eleve_arrive_d_une_autre_classe_doivent_etre_comptees() {
    let jeu = Jeu::complet().await;
    let arrive = &jeu.ecole.eleves_b[0];
    let note = note_en_classe_b(&jeu, arrive.inscription).await;
    assert!(
        bloquants(&jeu).await.is_empty(),
        "il est encore en classe B"
    );
    sqlx::query("UPDATE enrollments SET class_id = $3 WHERE tenant_id = $1 AND id = $2")
        .bind(jeu.banc.tenant)
        .bind(arrive.inscription)
        .bind(jeu.ecole.classe_a)
        .execute(&jeu.banc.admin)
        .await
        .expect("changement de classe");
    assert_eq!(
        bloquants(&jeu).await,
        ["RESULTS_OUTDATED"],
        "sa note de mathématiques n'est dans aucun résultat de la classe A"
    );
    jeu.resultat(arrive, jeu.ecole.cours_a[0], 0, [Some("9"), None, None])
        .await;
    assert!(bloquants(&jeu).await.is_empty(), "recalculés");
    // Corrigée ensuite dans son ancienne classe.
    sqlx::query(
        "UPDATE marks SET score = 5, status = 'corrected', updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(jeu.banc.tenant)
    .bind(note)
    .execute(&jeu.banc.admin)
    .await
    .expect("correction");
    assert_eq!(bloquants(&jeu).await, ["RESULTS_OUTDATED"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avenant_remplace_le_bulletin_a_sa_publication_et_garde_l_ancien() {
    let jeu = Jeu::complet().await;
    let ids = jeu.tout_publier().await;
    let ancien = &ids[1];
    let parent = &jeu.ecole.parent;
    let amender = format!("{}/amend", chemin(ancien));
    jeu.refuser(
        "POST",
        &amender,
        Some(json!({ "reason": " . " })),
        (422, "VALIDATION_ERROR"),
    )
    .await;

    // L'examen de Kabila est recompté, la classe entière est recalculée.
    jeu.resultat(
        &jeu.ecole.eleves_a[0],
        jeu.ecole.cours_a[0],
        0,
        notes("8", "7", "18"),
    )
    .await;
    let controles = jeu
        .reussir("GET", &format!("/checks{}", jeu.cible()), None)
        .await;
    assert_eq!(controles["warnings"][0]["code"], "PUBLISHED_OUTDATED");
    assert_eq!(controles["warnings"][0]["count"], 1);

    let motif = "Examen de mathématiques recompté";
    let (statut, nouveau) = jeu
        .appeler(
            "POST",
            &amender,
            &jeu.banc.directeur,
            Some(json!({ "reason": motif })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{nouveau}");
    assert_eq!(
        (&nouveau["revision"], &nouveau["status"]),
        (&json!(2), &json!("generated"))
    );
    assert_eq!(nouveau["snapshot"]["amendment"]["reason"], motif);
    let numero = nouveau["snapshot"]["amendment"]["supersedes_number"]
        .as_str()
        .expect("numéro");
    assert_eq!(nouveau["number"], format!("{numero}-R2"));
    jeu.refuser(
        "POST",
        &amender,
        Some(json!({ "reason": motif })),
        (409, "AMENDMENT_IN_PROGRESS"),
    )
    .await;

    // Tant qu'il se prépare, la famille garde l'ancien et ignore le nouveau.
    let liste = format!("?student_id={}", jeu.ecole.eleves_a[0].id);
    let (_, vue) = jeu.appeler("GET", &liste, parent, None).await;
    assert_eq!(vue["items"][0]["id"], *ancien);
    let suivant = chemin(&nouveau["id"]);
    assert_eq!(
        jeu.appeler("GET", &suivant, parent, None).await.0,
        StatusCode::NOT_FOUND
    );
    // Le directeur voit la dernière version et sait laquelle est publiée.
    let bulletins = jeu.bulletins().await;
    assert_eq!(
        (&bulletins[1]["id"], &bulletins[1]["published_id"]),
        (&nouveau["id"], ancien)
    );
    // Regénérer la classe garde le motif de l'avenant en préparation.
    assert_eq!(jeu.generer().await["already_published"], 3);
    let relu = jeu.reussir("GET", &suivant, None).await;
    assert_eq!(relu["snapshot"]["amendment"]["reason"], motif);

    let resume = jeu.publier(&[nouveau["id"].clone()]).await;
    assert_eq!(
        (&resume["published"], &resume["amended"]),
        (&json!(1), &json!(1))
    );
    let (_, vue) = jeu.appeler("GET", &liste, parent, None).await;
    assert_eq!(vue["items"][0]["id"], nouveau["id"]);
    assert_eq!(
        jeu.appeler("GET", &chemin(ancien), parent, None).await.0,
        StatusCode::NOT_FOUND
    );
    // L'ancienne version reste consultable par la direction.
    let archive = jeu.reussir("GET", &chemin(ancien), None).await;
    assert_eq!(
        (&archive["status"], &archive["checksum_valid"]),
        (&json!("amended"), &json!(true))
    );
    assert_eq!(archive["percentage"], "75");
    let versions: Vec<&Value> = archive["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| &v["status"])
        .collect();
    assert_eq!(versions, [&json!("published"), &json!("amended")]);
    let recues = notifications(&jeu, "reportcard.amended").await;
    assert_eq!(recues.len(), 2);
    assert!(recues[0].1.contains("version corrigée"));
    assert_eq!(jeu.banc.audits("reportcard.amended").await, 1);
    // Une version remplacée ne se corrige plus : on corrige la dernière.
    jeu.refuser(
        "POST",
        &amender,
        Some(json!({ "reason": motif })),
        (409, "REPORTCARD_NOT_PUBLISHED"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_lot_vide_inconnu_ou_en_double_est_traite_proprement() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let ids = jeu.ids().await;
    jeu.refuser(
        "POST",
        "/publish",
        Some(json!({ "ids": [] })),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    let melange = json!({ "ids": [ids[0], Uuid::now_v7()] });
    jeu.refuser("POST", "/review", Some(melange), (404, "NOT_FOUND"))
        .await;
    let double = json!({ "ids": [ids[0], ids[0]] });
    assert_eq!(
        jeu.reussir("POST", "/review", Some(double)).await["reviewed"],
        1
    );
}
