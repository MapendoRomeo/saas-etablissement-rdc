use axum::http::StatusCode;
use chrono::{Days, NaiveDate, Utc};
use serde_json::{Value, json};
use socle::banc::{Banc, Ecole};
use uuid::Uuid;

use crate::{banc, creer, dernier_audit, id, nouvel_eleve, refuse};

const INSCRIPTIONS: &str = "/api/v1/enrollments";

async fn capacite(banc: &Banc, classe: Uuid, places: i32) {
    sqlx::query("UPDATE classes SET capacity = $2 WHERE id = $1")
        .bind(classe)
        .bind(places)
        .execute(&banc.admin)
        .await
        .expect("capacité");
}

/// Élève créé sans classe.
async fn sans_classe(banc: &Banc, prenom: &str) -> Uuid {
    id(&creer(banc, nouvel_eleve("Ilunga", prenom)).await["id"])
}

/// Année suivante, planifiée, avec une classe ouverte.
async fn annee_suivante(banc: &Banc, ecole: &Ecole) -> (Uuid, Uuid) {
    let (annee, classe) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
         VALUES ($1, $2, '2027-2028', DATE '2027-09-06', DATE '2028-07-01', 'planned')",
    )
    .bind(annee)
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("année suivante");
    sqlx::query(
        "INSERT INTO classes (id, tenant_id, academic_year_id, grade_id, section_id, parallel_code, display_name)
         VALUES ($1, $2, $3, $4, $5, 'A', '2e Électronique A')",
    )
    .bind(classe)
    .bind(banc.tenant)
    .bind(annee)
    .bind(ecole.grade)
    .bind(ecole.section)
    .execute(&banc.admin)
    .await
    .expect("classe suivante");
    (annee, classe)
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_inscriptions_se_trient_par_leurs_colonnes() {
    let (banc, ecole) = banc().await;
    // Une préinscription, à une autre date : chaque colonne a de quoi se trier.
    let mut saisie = nouvel_eleve("Zola", "Merveille");
    saisie["class_id"] = json!(ecole.classe_a);
    saisie["enrollment_date"] = json!("2026-10-05");
    saisie["draft"] = json!(true);
    creer(&banc, saisie).await;
    let lister = async |requete: &str, champ: &[&str]| -> Vec<String> {
        let chemin = format!("{INSCRIPTIONS}{requete}");
        let (statut, liste) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
        assert_eq!(statut, StatusCode::OK, "{liste}");
        assert_eq!(
            liste["total"],
            ecole.eleves_a.len() + ecole.eleves_b.len() + 1
        );
        let valeur = |ligne: &Value| {
            let trouvee = champ.iter().fold(ligne, |valeur, cle| &valeur[*cle]);
            trouvee.as_str().expect("valeur").to_string()
        };
        liste["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(valeur)
            .collect()
    };
    for (tri, champ) in [
        ("student", &["student", "display_name"][..]),
        ("class", &["class", "display_name"]),
        ("matricule", &["student", "matricule"]),
        ("number", &["number"]),
        ("enrollment_date", &["enrollment_date"]),
        ("status", &["status"]),
    ] {
        let montante = lister(&format!("?sort={tri}"), champ).await;
        // L'ordre des lettres et des chiffres mêlés dépend du serveur PostgreSQL.
        if !matches!(tri, "matricule" | "number") {
            assert!(montante.is_sorted(), "{tri} : {montante:?}");
        }
        assert_ne!(montante.first(), montante.last(), "{tri}");
        let mut descendante = lister(&format!("?sort=-{tri}"), champ).await;
        descendante.reverse();
        assert_eq!(montante, descendante, "{tri}");
    }
    // Sans demande, l'ordre reste celui des noms.
    let nom = ["student", "display_name"];
    assert_eq!(lister("", &nom).await, lister("?sort=student", &nom).await);
    refuse(
        &banc,
        "GET",
        &format!("{INSCRIPTIONS}?sort=exit_reason"),
        &banc.directeur,
        None,
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_seule_inscription_en_cours_par_annee() {
    let (banc, ecole) = banc().await;
    let eleve = sans_classe(&banc, "Élodie").await;
    let mut saisie = json!({ "student_id": eleve, "class_id": ecole.classe_a });
    let (statut, corps) = banc
        .appeler("POST", INSCRIPTIONS, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert!(
        corps["number"]
            .as_str()
            .is_some_and(|n| n.starts_with("INS-20"))
    );
    assert_eq!(corps["status"], "active");
    assert_eq!(corps["student"]["display_name"], "Ilunga Élodie");
    assert_eq!(corps["academic_year"]["name"], "2026-2027");
    saisie["class_id"] = json!(ecole.classe_b);
    refuse(
        &banc,
        "POST",
        INSCRIPTIONS,
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "ALREADY_ENROLLED"),
    )
    .await;
    refuse(
        &banc,
        "POST",
        INSCRIPTIONS,
        &banc.directeur,
        Some(json!({})),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(banc.audits("enrollment.created").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_derniere_place_ne_se_vend_pas_deux_fois() {
    let (banc, ecole) = banc().await;
    capacite(&banc, ecole.classe_a, 5).await;
    let (un, deux) = (
        sans_classe(&banc, "Un").await,
        sans_classe(&banc, "Deux").await,
    );
    let inscrire = |eleve: Uuid, confirme: bool| {
        banc.appeler(
            "POST", INSCRIPTIONS, &banc.directeur,
            Some(json!({ "student_id": eleve, "class_id": ecole.classe_a, "confirm_capacity": confirme })),
        )
    };
    let (a, b) = tokio::join!(inscrire(un, false), inscrire(deux, false));
    let (admis, refus) = if a.0 == StatusCode::CREATED {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(admis.0, StatusCode::CREATED, "{}", admis.1);
    assert_eq!(refus.0, StatusCode::CONFLICT, "{}", refus.1);
    assert_eq!(refus.1["code"], "CLASS_FULL");
    assert_eq!(refus.1["data"]["available"], 0);
    let recale = if admis.1["student"]["id"] == json!(un) {
        deux
    } else {
        un
    };
    assert_eq!(inscrire(recale, true).await.0, StatusCode::CREATED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_de_classe_garde_l_ancienne_affectation() {
    let (banc, ecole) = banc().await;
    let benoit = &ecole.eleves_a[1];
    let chemin = format!("{INSCRIPTIONS}/{}/change-class", benoit.inscription);
    let mut saisie = json!({
        "class_id": ecole.classe_b, "effective_date": "2026-10-05",
        "reason": "Demande de la famille", "version": 1,
    });
    let (statut, corps) = banc
        .appeler("POST", &chemin, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["class"]["id"], json!(ecole.classe_b));
    assert_eq!(corps["version"], 2);
    let (_, fiche) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{}", benoit.id),
            &banc.directeur,
            None,
        )
        .await;
    let historique = &fiche["current_enrollment"]["class_history"];
    assert_eq!(historique[0]["class"]["display_name"], "1re Électronique B");
    assert_eq!(historique[0]["start_date"], "2026-10-05");
    assert_eq!(historique[0]["reason"], "Demande de la famille");
    assert_eq!(historique[1]["class"]["display_name"], "1re Électronique A");
    assert_eq!(historique[1]["end_date"], "2026-10-04");
    let (avant, apres) = dernier_audit(&banc, "enrollment.class_changed").await;
    assert_eq!(avant.expect("avant")["class"], "1re Électronique A");
    assert_eq!(apres.expect("après")["reason"], "Demande de la famille");

    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;
    saisie["version"] = json!(2);
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, "SAME_CLASS"),
    )
    .await;
    // Avant l'affectation actuelle, sans motif ou dans le futur : refusé.
    let demain = Utc::now().date_naive() + Days::new(3);
    for (champ, valeur) in [
        ("effective_date", json!("2026-10-01")),
        ("effective_date", json!(demain)),
        ("reason", json!(" ")),
    ] {
        let mut fautive = saisie.clone();
        fautive["class_id"] = json!(ecole.classe_a);
        fautive[champ] = valeur;
        let reponse = refuse(
            &banc,
            "POST",
            &chemin,
            &banc.directeur,
            Some(fautive),
            (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
        )
        .await;
        assert!(crate::details(&reponse)[0].starts_with(champ), "{reponse}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_ne_precede_pas_une_evaluation_notee() {
    let (banc, ecole) = banc().await;
    let benoit = &ecole.eleves_a[1];
    let (categorie, evaluation) = (Uuid::now_v7(), Uuid::now_v7());
    for (sql, refs) in [
        (
            "INSERT INTO evaluation_categories (id, tenant_id, academic_year_id, code, name, kind)
             VALUES ($1, $2, $3, 'INT', 'Interrogation', 'continuous')",
            vec![categorie, ecole.annee],
        ),
        (
            "INSERT INTO evaluations (id, tenant_id, academic_year_id, class_subject_id, period_id,
                                      category_id, created_by, title, evaluation_date, max_score)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'Interrogation 1', DATE '2026-10-20', 20)",
            vec![
                evaluation,
                ecole.annee,
                ecole.cours_a[0],
                ecole.periodes[0],
                categorie,
                banc.directeur.user_id,
            ],
        ),
        (
            "INSERT INTO marks (id, tenant_id, evaluation_id, enrollment_id, entered_by, score)
             VALUES ($1, $2, $3, $4, $5, 12)",
            vec![
                Uuid::now_v7(),
                evaluation,
                benoit.inscription,
                banc.directeur.user_id,
            ],
        ),
    ] {
        let mut requete = sqlx::query(sql).bind(refs[0]).bind(banc.tenant);
        for reference in &refs[1..] {
            requete = requete.bind(*reference);
        }
        requete
            .execute(&banc.admin)
            .await
            .unwrap_or_else(|err| panic!("{err} — {sql}"));
    }
    let chemin = format!("{INSCRIPTIONS}/{}/change-class", benoit.inscription);
    let mut saisie = json!({
        "class_id": ecole.classe_b, "effective_date": "2026-10-05", "reason": "Réorientation",
    });
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, "MARKS_AFTER_DATE"),
    )
    .await;
    saisie["effective_date"] = json!("2026-10-20");
    let (statut, corps) = banc
        .appeler("POST", &chemin, &banc.directeur, Some(saisie))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let conservees: i64 = sqlx::query_scalar("SELECT count(*) FROM marks WHERE enrollment_id = $1")
        .bind(benoit.inscription)
        .fetch_one(&banc.admin)
        .await
        .expect("notes");
    assert_eq!(conservees, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn transfert_et_retrait_sont_motives_dates_et_reversibles_par_reinscription() {
    let (banc, ecole) = banc().await;
    for (rang, sortie, statut_attendu, action) in [
        (0, "transfer", "transferred", "enrollment.transferred"),
        (1, "withdraw", "withdrawn", "enrollment.withdrawn"),
    ] {
        let eleve = &ecole.eleves_a[rang];
        let chemin = format!("{INSCRIPTIONS}/{}/{sortie}", eleve.inscription);
        let invalide = (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR");
        for corps in [
            json!({ "exit_date": "2026-11-10" }),
            json!({ "exit_date": "2026-09-01", "reason": "Trop tôt" }),
        ] {
            refuse(
                &banc,
                "POST",
                &chemin,
                &banc.directeur,
                Some(corps),
                invalide,
            )
            .await;
        }
        let saisie = json!({ "exit_date": "2026-11-10", "reason": "Déménagement à Matadi" });
        let (statut, corps) = banc
            .appeler("POST", &chemin, &banc.directeur, Some(saisie.clone()))
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        assert_eq!(corps["status"], statut_attendu);
        assert_eq!(corps["exit_date"], "2026-11-10");
        assert_eq!(corps["exit_reason"], "Déménagement à Matadi");
        assert_eq!(banc.audits(action).await, 1);
        refuse(
            &banc,
            "POST",
            &chemin,
            &banc.directeur,
            Some(saisie),
            (StatusCode::CONFLICT, "ENROLLMENT_NOT_ACTIVE"),
        )
        .await;
        let fiche = format!("/api/v1/students/{}", eleve.id);
        let (_, dossier) = banc.appeler("GET", &fiche, &banc.directeur, None).await;
        assert_eq!(dossier["status"], "inactive");
        assert_eq!(dossier["current_enrollment"], Value::Null);
        assert_eq!(
            dossier["enrollments"][0]["class_history"][0]["end_date"],
            "2026-11-10"
        );

        let (statut, _) = banc
            .appeler(
                "POST",
                INSCRIPTIONS,
                &banc.directeur,
                Some(json!({ "student_id": eleve.id, "class_id": ecole.classe_b })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED);
        let (_, dossier) = banc.appeler("GET", &fiche, &banc.directeur, None).await;
        assert_eq!(dossier["status"], "active");
        assert_eq!(dossier["enrollments"].as_array().map(Vec::len), Some(2));
    }
    // Les motifs de départ ne sont pas montrés à la famille.
    let (_, vue) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{}", ecole.eleves_a[0].id),
            &ecole.parent,
            None,
        )
        .await;
    assert_eq!(vue["enrollments"].as_array().map(Vec::len), Some(2));
    assert!(!vue.to_string().contains("Matadi"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_inscription_terminee_laisse_l_eleve_actif() {
    let (banc, ecole) = banc().await;
    let eleve = &ecole.eleves_b[0];
    let (statut, corps) = banc
        .appeler(
            "POST",
            &format!("{INSCRIPTIONS}/{}/complete", eleve.inscription),
            &banc.directeur,
            Some(json!({})),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "completed");
    let (_, dossier) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{}", eleve.id),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(dossier["status"], "active");
    assert_eq!(banc.audits("enrollment.completed").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_fin_d_annee_termine_toutes_les_inscriptions() {
    let (banc, ecole) = banc().await;
    let chemin = format!("{INSCRIPTIONS}/batch/complete");
    let annee = json!({ "year_id": ecole.annee });
    refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(annee.clone()),
        (StatusCode::CONFLICT, "YEAR_NOT_FINISHED"),
    )
    .await;
    sqlx::query(
        "UPDATE academic_years SET status = 'closed', end_date = DATE '2026-12-01' WHERE id = $1",
    )
    .bind(ecole.annee)
    .execute(&banc.admin)
    .await
    .expect("clôture");
    let classe_b = json!({ "year_id": ecole.annee, "class_id": ecole.classe_b });
    for (corps, attendu) in [(classe_b, 2), (annee.clone(), 4), (annee.clone(), 0)] {
        let (statut, reponse) = banc
            .appeler("POST", &chemin, &banc.directeur, Some(corps))
            .await;
        assert_eq!(
            (statut, &reponse["count"]),
            (StatusCode::OK, &json!(attendu))
        );
    }
    // Une opération sans effet n'est pas auditée.
    assert_eq!(banc.audits("enrollment.completed").await, 2);
    let (_, dossier) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{}", ecole.eleves_a[0].id),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(dossier["status"], "active");
    assert_eq!(dossier["enrollments"][0]["status"], "completed");
    assert_eq!(dossier["enrollments"][0]["exit_date"], "2026-12-01");
    assert_eq!(
        dossier["enrollments"][0]["class_history"][0]["end_date"],
        "2026-12-01"
    );

    let comptable = banc.compte("COMPTABLE").await;
    refuse(
        &banc,
        "POST",
        &chemin,
        &comptable,
        Some(annee.clone()),
        (StatusCode::FORBIDDEN, "FORBIDDEN"),
    )
    .await;
    let (_, voisin) = banc.autre_etablissement().await;
    refuse(
        &banc,
        "POST",
        &chemin,
        &voisin,
        Some(annee),
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_archivee_ou_une_annee_close_refuse_l_inscription() {
    let (banc, ecole) = banc().await;
    let eleve = sans_classe(&banc, "Élodie").await;
    let saisie = |classe: Uuid| Some(json!({ "student_id": eleve, "class_id": classe }));
    sqlx::query("UPDATE classes SET status = 'archived' WHERE id = $1")
        .bind(ecole.classe_a)
        .execute(&banc.admin)
        .await
        .expect("archivage");
    refuse(
        &banc,
        "POST",
        INSCRIPTIONS,
        &banc.directeur,
        saisie(ecole.classe_a),
        (StatusCode::CONFLICT, "CLASS_NOT_OPEN"),
    )
    .await;
    sqlx::query("UPDATE academic_years SET status = 'closed' WHERE id = $1")
        .bind(ecole.annee)
        .execute(&banc.admin)
        .await
        .expect("clôture");
    refuse(
        &banc,
        "POST",
        INSCRIPTIONS,
        &banc.directeur,
        saisie(ecole.classe_b),
        (StatusCode::CONFLICT, "YEAR_CLOSED"),
    )
    .await;
    refuse(
        &banc,
        "GET",
        INSCRIPTIONS,
        &banc.directeur,
        None,
        (StatusCode::CONFLICT, "NO_ACTIVE_YEAR"),
    )
    .await;
    // Sans année active, l'annuaire des élèves reste consultable.
    let (statut, liste) = banc
        .appeler("GET", "/api/v1/students", &banc.directeur, None)
        .await;
    assert_eq!((statut, &liste["total"]), (StatusCode::OK, &json!(7)));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_reinscription_en_lot_est_tout_ou_rien() {
    let (banc, ecole) = banc().await;
    let (annee, classe) = annee_suivante(&banc, &ecole).await;
    let reste = format!(
        "{INSCRIPTIONS}?class_id={}&not_enrolled_in={annee}",
        ecole.classe_a
    );
    let (_, liste) = banc.appeler("GET", &reste, &banc.directeur, None).await;
    assert_eq!(liste["total"], 4);
    let eleves: Vec<Uuid> = ecole.eleves_a.iter().map(|eleve| eleve.id).collect();
    let lot = |eleves: &[Uuid]| Some(json!({ "student_ids": eleves, "class_id": classe }));
    let chemin = format!("{INSCRIPTIONS}/batch");
    let (statut, corps) = banc
        .appeler("POST", &chemin, &banc.directeur, lot(&eleves[..3]))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    assert_eq!(corps["count"], 3);
    assert_eq!(banc.audits("enrollment.created").await, 3);
    let (_, liste) = banc.appeler("GET", &reste, &banc.directeur, None).await;
    assert_eq!(liste["total"], 1);

    let reponse = refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        lot(&eleves),
        (StatusCode::CONFLICT, "ALREADY_ENROLLED"),
    )
    .await;
    assert_eq!(
        reponse["data"]["rejected"].as_array().map(Vec::len),
        Some(3)
    );
    assert_eq!(banc.audits("enrollment.created").await, 3);

    // L'année en cours reste l'inscription affichée sur la fiche.
    let (_, dossier) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{}", eleves[0]),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(
        dossier["current_enrollment"]["academic_year"]["name"],
        "2026-2027"
    );
    assert_eq!(dossier["enrollments"].as_array().map(Vec::len), Some(2));
}

/// L'école a choisi de ne jamais dépasser : confirmer n'y change rien, pour personne.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ecole_peut_refuser_de_depasser_la_capacite() {
    let (banc, ecole) = banc().await;
    capacite(&banc, ecole.classe_a, 4).await;
    capacite(&banc, ecole.classe_b, 3).await;
    sqlx::query(
        "INSERT INTO class_settings (id, tenant_id, name_parts, name_separator, capacity_policy)
         VALUES (gen_random_uuid(), $1, ARRAY['grade', 'parallel'], 'space', 'block')",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("règle de l'école");
    let pleine = (StatusCode::CONFLICT, "CLASS_CAPACITY_REACHED");
    let nouveau = sans_classe(&banc, "Nouveau").await;
    let reponse = refuse(
        &banc,
        "POST",
        INSCRIPTIONS,
        &banc.directeur,
        Some(json!({
            "student_id": nouveau, "class_id": ecole.classe_a, "confirm_capacity": true,
        })),
        pleine,
    )
    .await;
    assert_eq!(reponse["data"]["available"], 0);
    // En lot : une place libre pour deux élèves, aucun n'entre.
    let inscriptions: Vec<Uuid> = ecole.eleves_a[..2].iter().map(|e| e.inscription).collect();
    refuse(
        &banc,
        "POST",
        &format!("{INSCRIPTIONS}/batch/change-class"),
        &banc.directeur,
        Some(json!({
            "enrollment_ids": inscriptions, "class_id": ecole.classe_b,
            "effective_date": "2026-10-05", "reason": "Équilibrage", "confirm_capacity": true,
        })),
        pleine,
    )
    .await;
    assert_eq!(banc.audits("enrollment.class_changed").await, 0);
    // La dernière place se prend normalement.
    let (statut, corps) = banc
        .appeler(
            "POST",
            INSCRIPTIONS,
            &banc.directeur,
            Some(json!({ "student_id": nouveau, "class_id": ecole.classe_b })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_en_lot_respecte_la_capacite() {
    let (banc, ecole) = banc().await;
    capacite(&banc, ecole.classe_b, 3).await;
    let inscriptions: Vec<Uuid> = ecole.eleves_a[..2].iter().map(|e| e.inscription).collect();
    let mut saisie = json!({
        "enrollment_ids": inscriptions, "class_id": ecole.classe_b,
        "effective_date": "2026-10-05", "reason": "Équilibrage des classes",
    });
    let chemin = format!("{INSCRIPTIONS}/batch/change-class");
    let reponse = refuse(
        &banc,
        "POST",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "CLASS_FULL"),
    )
    .await;
    assert_eq!(reponse["data"]["requested"], 2);
    assert_eq!(banc.audits("enrollment.class_changed").await, 0);
    saisie["confirm_capacity"] = json!(true);
    let (statut, corps) = banc
        .appeler("POST", &chemin, &banc.directeur, Some(saisie))
        .await;
    assert_eq!(
        (statut, &corps["count"]),
        (StatusCode::OK, &json!(2)),
        "{corps}"
    );
    assert_eq!(banc.audits("enrollment.class_changed").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_frais_applicables_suivent_la_grille() {
    let (banc, ecole) = banc().await;
    let (minerval, autre, sortie) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let gouter = Uuid::now_v7();
    for (frais, code, nom) in [
        (minerval, "MIN", "Minerval"),
        (autre, "LAB", "Laboratoire"),
        (sortie, "SOR", "Sortie de la classe B"),
        (gouter, "GOU", "Goûter de la maternelle"),
    ] {
        sqlx::query(
            "INSERT INTO fees (id, tenant_id, academic_year_id, code, name, fee_type, amount_minor, currency)
             VALUES ($1, $2, $3, $4, $5, 'tuition', 15000, 'USD')",
        )
        .bind(frais)
        .bind(banc.tenant)
        .bind(ecole.annee)
        .bind(code)
        .bind(nom)
        .execute(&banc.admin)
        .await
        .expect("frais");
    }
    // « Laboratoire » ne vise qu'un autre grade.
    let grade = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO grades (id, tenant_id, cycle_id, code, name) VALUES ($1, $2, $3, 'S2', '2e année')",
    )
    .bind(grade)
    .bind(banc.tenant)
    .bind(ecole.cycle)
    .execute(&banc.admin)
    .await
    .expect("grade");
    sqlx::query(
        "INSERT INTO fee_applicabilities (id, tenant_id, fee_id, grade_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(autre)
    .bind(grade)
    .execute(&banc.admin)
    .await
    .expect("applicabilité");
    sqlx::query(
        "INSERT INTO fee_applicabilities (id, tenant_id, fee_id, class_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(banc.tenant)
    .bind(sortie)
    .bind(ecole.classe_b)
    .execute(&banc.admin)
    .await
    .expect("frais de la classe B");
    // Un frais de tout un niveau ne s'annonce qu'aux élèves de ce niveau.
    sqlx::query(
        "INSERT INTO fee_applicabilities (id, tenant_id, fee_id, level_code)
         VALUES (gen_random_uuid(), $1, $2, 'maternelle')",
    )
    .bind(banc.tenant)
    .bind(gouter)
    .execute(&banc.admin)
    .await
    .expect("frais de la maternelle");
    let de_la_classe_b = format!("{INSCRIPTIONS}/{}/fees", ecole.eleves_b[0].inscription);
    let (_, corps) = banc
        .appeler("GET", &de_la_classe_b, &banc.directeur, None)
        .await;
    assert_eq!(corps["items"].as_array().map(Vec::len), Some(2), "{corps}");
    let chemin = format!("{INSCRIPTIONS}/{}/fees", ecole.eleves_a[0].inscription);
    let (statut, corps) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(corps["items"][0]["name"], "Minerval");
    assert_eq!(
        corps["items"][0]["amount"],
        json!({ "amount_minor": 15000, "currency": "USD" })
    );
    let autre_eleve = format!("{INSCRIPTIONS}/{}/fees", ecole.eleves_a[1].inscription);
    refuse(
        &banc,
        "GET",
        &autre_eleve,
        &ecole.parent,
        None,
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_inscriptions_suivent_les_droits_et_le_perimetre() {
    let (banc, ecole) = banc().await;
    let (_, vue) = banc.appeler("GET", INSCRIPTIONS, &ecole.parent, None).await;
    assert_eq!(vue["total"], 1);
    assert_eq!(
        vue["items"][0]["student"]["id"],
        json!(ecole.eleves_a[0].id)
    );
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN");
    refuse(
        &banc,
        "GET",
        INSCRIPTIONS,
        &ecole.enseignant,
        None,
        interdit,
    )
    .await;

    let comptable = banc.compte("COMPTABLE").await;
    let (_, vue) = banc.appeler("GET", INSCRIPTIONS, &comptable, None).await;
    assert_eq!(vue["total"], 6);
    let inscription = format!("{INSCRIPTIONS}/{}", ecole.eleves_a[0].inscription);
    for (chemin, corps) in [
        (
            INSCRIPTIONS.to_string(),
            json!({ "student_id": ecole.eleves_a[0].id, "class_id": ecole.classe_b }),
        ),
        (format!("{INSCRIPTIONS}/batch"), json!({})),
        (format!("{INSCRIPTIONS}/batch/change-class"), json!({})),
        (format!("{inscription}/change-class"), json!({})),
        (format!("{inscription}/transfer"), json!({})),
        (format!("{inscription}/withdraw"), json!({})),
        (format!("{inscription}/complete"), json!({})),
    ] {
        for compte in [&comptable, &ecole.parent] {
            refuse(
                &banc,
                "POST",
                &chemin,
                compte,
                Some(corps.clone()),
                interdit,
            )
            .await;
        }
    }
    let (_, filtrees) = banc
        .appeler(
            "GET",
            &format!(
                "{INSCRIPTIONS}?class_id={}&status=active&q=mutombo",
                ecole.classe_b
            ),
            &comptable,
            None,
        )
        .await;
    assert_eq!(filtrees["total"], 1);
    assert!(
        NaiveDate::parse_from_str(
            filtrees["items"][0]["enrollment_date"]
                .as_str()
                .expect("date"),
            "%Y-%m-%d"
        )
        .is_ok()
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_famille_apprend_l_inscription_le_changement_de_classe_et_le_depart() {
    let (banc, ecole) = banc().await;
    let (aline, benoit) = (&ecole.eleves_a[0], &ecole.eleves_a[1]);
    let (_, classe) = annee_suivante(&banc, &ecole).await;
    let ecrire = async |chemin: String, corps: Value| {
        let (statut, reponse) = banc
            .appeler("POST", &chemin, &banc.directeur, Some(corps))
            .await;
        assert!(statut.is_success(), "{chemin} : {statut} {reponse}");
    };
    // Réinscription des deux enfants : seul le lien avec Aline est vérifié.
    ecrire(
        format!("{INSCRIPTIONS}/batch"),
        json!({ "student_ids": [aline.id, benoit.id], "class_id": classe }),
    )
    .await;
    for compte in [&ecole.parent, &ecole.eleve] {
        let recues = banc.notifications(compte, "enrollment.created").await;
        assert_eq!(recues.len(), 1, "{recues:?}");
        let (texte, lien, donnees) = &recues[0];
        assert!(
            texte.contains("Kabila Aline")
                && texte.contains("2e Électronique A")
                && texte.contains("2027-2028"),
            "{texte}"
        );
        assert_eq!(
            lien.as_deref(),
            Some(format!("/famille/{}", aline.id).as_str())
        );
        assert_eq!(donnees, &json!({ "student_id": aline.id }));
    }

    ecrire(
        format!("{INSCRIPTIONS}/{}/change-class", aline.inscription),
        json!({
            "class_id": ecole.classe_b, "effective_date": "2026-10-05",
            "reason": "Conflit avec un camarade",
        }),
    )
    .await;
    ecrire(
        format!("{INSCRIPTIONS}/{}/withdraw", aline.inscription),
        json!({ "exit_date": "2026-11-20", "reason": "Frais impayés" }),
    )
    .await;
    for compte in [&ecole.parent, &ecole.eleve] {
        let recues = banc.notifications(compte, "enrollment.class_changed").await;
        assert_eq!(recues.len(), 2, "{recues:?}");
        assert!(
            recues[0].0.contains("1re Électronique B") && recues[0].0.contains("05/10/2026"),
            "{}",
            recues[0].0
        );
        assert!(recues[1].0.contains("20/11/2026"), "{}", recues[1].0);
        for (texte, ..) in &recues {
            assert!(
                !texte.contains("camarade") && !texte.contains("impayés"),
                "aucun motif dans le message : {texte}"
            );
        }
    }

    // Une fin d'inscription normale n'est pas un départ, et l'enseignant de la
    // classe n'est pas de la famille.
    ecrire(
        format!("{INSCRIPTIONS}/{}/complete", benoit.inscription),
        json!({ "exit_date": "2026-12-01" }),
    )
    .await;
    assert_eq!(
        banc.notifications(&ecole.parent, "enrollment.class_changed")
            .await
            .len(),
        2
    );
    assert!(
        banc.notifications(&ecole.enseignant, "enrollment.class_changed")
            .await
            .is_empty()
    );
}
