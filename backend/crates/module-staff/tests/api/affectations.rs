//! US-08-03, US-08-04, US-08-06 : titulaires, cours et charge horaire.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Ecole};
use uuid::Uuid;

use crate::outils::{
    banc, compter, cours_accessibles, details, employe_de, id, limiter, lire, refuser, reussir,
    type_contrat,
};

const DEJA: (StatusCode, &str) = (StatusCode::CONFLICT, "ALREADY_ASSIGNED");
const PERIMEE: (StatusCode, &str) = (StatusCode::CONFLICT, "VERSION_CONFLICT");
const INTROUVABLE: (StatusCode, &str) = (StatusCode::NOT_FOUND, "NOT_FOUND");

fn trouver<'a>(liste: &'a Value, chemin: &[&str], attendu: Uuid) -> &'a Value {
    liste
        .as_array()
        .and_then(|items| {
            items.iter().find(|item| {
                let valeur = chemin.iter().fold(*item, |valeur, cle| &valeur[*cle]);
                *valeur == json!(attendu)
            })
        })
        .unwrap_or_else(|| panic!("{attendu} absent de {liste}"))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_titulaire_se_remplace_sans_perdre_l_historique() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let etudes = banc.compte("DIRECTEUR_ETUDES").await;
    let chemin = "/assignments/homeroom";
    let corps = |enseignant: Uuid, extra: Value| {
        let mut corps = json!({ "class_id": ecole.classe_b, "teacher_id": enseignant });
        for (cle, valeur) in extra.as_object().cloned().unwrap_or_default() {
            corps[cle] = valeur;
        }
        corps
    };
    refuser(
        &banc,
        &etudes,
        "POST",
        chemin,
        corps(ecole.enseignant_b_id, json!({})),
        DEJA,
    )
    .await;
    // L'écran croyait la classe sans titulaire : elle en a un.
    refuser(
        &banc,
        &etudes,
        "POST",
        chemin,
        corps(ecole.enseignant_id, json!({ "replaces_id": null })),
        PERIMEE,
    )
    .await;
    for (date, attendu) in [
        ("2099-01-01", "START_DATE_OUT_OF_RANGE"),
        ("2026-01-01", "START_DATE_OUT_OF_RANGE"),
    ] {
        refuser(
            &banc,
            &etudes,
            "POST",
            chemin,
            corps(ecole.enseignant_id, json!({ "start_date": date })),
            (StatusCode::UNPROCESSABLE_ENTITY, attendu),
        )
        .await;
    }

    let nouveau = reussir(
        &banc,
        &etudes,
        "POST",
        chemin,
        corps(ecole.enseignant_id, json!({ "start_date": "2026-11-02" })),
    )
    .await;
    assert_eq!(nouveau["teacher"]["display_name"], "Kalala Grâce");
    assert_eq!(nouveau["start_date"], "2026-11-02");
    assert_eq!(nouveau["warnings"], json!([]));
    assert_eq!(banc.audits("assignment.homeroom_set").await, 1);
    let tous = lire(
        &banc,
        &etudes,
        &format!("{chemin}?class_id={}&status=all", ecole.classe_b),
    )
    .await;
    let lignes: Vec<(Value, Value)> = tous["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|ligne| (ligne["status"].clone(), ligne["end_date"].clone()))
        .collect();
    assert_eq!(
        lignes,
        [
            (json!("active"), Value::Null),
            (json!("replaced"), json!("2026-11-01"))
        ]
    );

    let clos = reussir(
        &banc,
        &etudes,
        "POST",
        &format!("{chemin}/{}/end", id(&nouveau)),
        json!({ "end_date": "2026-12-01" }),
    )
    .await;
    assert_eq!(
        (clos["status"].clone(), clos["end_date"].clone()),
        (json!("ended"), json!("2026-12-01"))
    );
    assert_eq!(banc.audits("assignment.homeroom_ended").await, 1);
    refuser(
        &banc,
        &etudes,
        "POST",
        &format!("{chemin}/{}/end", id(&nouveau)),
        json!({}),
        (StatusCode::CONFLICT, "ASSIGNMENT_NOT_ACTIVE"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_change_d_enseignant_et_l_acces_suit_aussitot() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let chemin = "/assignments/courses";
    let maths = ecole.cours_a[0];
    assert!(
        cours_accessibles(&banc, &ecole.enseignant)
            .await
            .contains(&maths)
    );
    let corps = |enseignant: Uuid| json!({ "class_subject_id": maths, "teacher_id": enseignant });

    refuser(
        &banc,
        &banc.directeur,
        "POST",
        chemin,
        corps(ecole.enseignant_id),
        DEJA,
    )
    .await;
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        chemin,
        json!({ "class_subject_id": maths, "teacher_id": Uuid::now_v7() }),
        INTROUVABLE,
    )
    .await;
    let refus = refuser(
        &banc,
        &banc.directeur,
        "POST",
        chemin,
        json!({ "weekly_hours": 0 }),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    for champ in ["class_subject_id", "teacher_id", "weekly_hours"] {
        assert!(details(&refus).contains(champ), "{champ}");
    }

    let mut saisie = corps(ecole.enseignant_b_id);
    saisie["weekly_hours"] = json!("2.5");
    let nouveau = reussir(&banc, &banc.directeur, "POST", chemin, saisie).await;
    assert_eq!(nouveau["weekly_hours"], "2.5");
    assert_eq!(nouveau["subject"]["name"], "Mathématiques");
    assert_eq!(banc.audits("assignment.course_set").await, 1);
    let actives = compter(
        &banc.admin,
        "SELECT count(*) FROM teaching_assignments
         WHERE tenant_id = $1 AND class_subject_id = $2 AND status = 'active'",
        banc.tenant,
        maths,
    )
    .await;
    assert_eq!(actives, 1);
    // L'ancien enseignant perd l'accès au cours, le nouveau l'obtient.
    assert!(
        !cours_accessibles(&banc, &ecole.enseignant)
            .await
            .contains(&maths)
    );
    assert!(
        cours_accessibles(&banc, &ecole.enseignant_b)
            .await
            .contains(&maths)
    );

    let clos = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("{chemin}/{}/end", id(&nouveau)),
        json!({}),
    )
    .await;
    assert_eq!(clos["status"], "ended");
    assert_eq!(banc.audits("assignment.course_ended").await, 1);
    assert!(
        !cours_accessibles(&banc, &ecole.enseignant_b)
            .await
            .contains(&maths)
    );
    let vue = lire(&banc, &banc.directeur, "/assignments/overview").await;
    let classe = trouver(&vue["items"], &["class", "id"], ecole.classe_a);
    assert_eq!(classe["unassigned_count"], 1);
    assert_eq!(classe["homeroom"], Value::Null);
    let cours = trouver(&classe["courses"], &["class_subject_id"], maths);
    assert_eq!(cours["assignment"], Value::Null);
    assert_eq!(
        vue["summary"],
        json!({
            "classes": 2, "courses": 6, "unassigned_courses": 4, "classes_without_homeroom": 1,
        })
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_affectations_simultanees_n_en_laissent_qu_une() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let francais = ecole.cours_b[1];
    let corps = |enseignant: Uuid| json!({ "class_subject_id": francais, "teacher_id": enseignant, "replaces_id": null });
    // Deux écrans affichaient le cours comme vacant.
    let (premier, second) = tokio::join!(
        banc.appeler(
            "POST",
            "/api/v1/staff/assignments/courses",
            &banc.directeur,
            Some(corps(ecole.enseignant_id)),
        ),
        banc.appeler(
            "POST",
            "/api/v1/staff/assignments/courses",
            &banc.directeur,
            Some(corps(ecole.enseignant_b_id)),
        ),
    );
    let mut statuts = [premier.0, second.0];
    statuts.sort();
    assert_eq!(statuts, [StatusCode::CREATED, StatusCode::CONFLICT]);
    let lignes = compter(
        &banc.admin,
        "SELECT count(*) FROM teaching_assignments WHERE tenant_id = $1 AND class_subject_id = $2",
        banc.tenant,
        francais,
    )
    .await;
    assert_eq!(lignes, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn classe_archivee_annee_close_et_cours_retire_ne_changent_plus() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let affecter =
        json!({ "class_subject_id": ecole.cours_b[0], "teacher_id": ecole.enseignant_id });
    let titulaire = json!({ "class_id": ecole.classe_a, "teacher_id": ecole.enseignant_id });
    for (preparation, chemin, corps, attendu) in [
        (
            "UPDATE class_subjects SET active = false WHERE tenant_id = $1",
            "/assignments/courses",
            &affecter,
            "COURSE_INACTIVE",
        ),
        (
            "UPDATE classes SET status = 'archived' WHERE tenant_id = $1",
            "/assignments/homeroom",
            &titulaire,
            "CLASS_ARCHIVED",
        ),
        (
            "WITH c AS (UPDATE classes SET status = 'active' WHERE tenant_id = $1)
             UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1",
            "/assignments/homeroom",
            &titulaire,
            "YEAR_CLOSED",
        ),
    ] {
        sqlx::query(preparation)
            .bind(banc.tenant)
            .execute(&banc.admin)
            .await
            .expect("préparation");
        refuser(
            &banc,
            &banc.directeur,
            "POST",
            chemin,
            corps.clone(),
            (StatusCode::CONFLICT, attendu),
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_borne_a_une_classe_ne_gere_que_celle_ci() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let etudes = banc.compte("DIRECTEUR_ETUDES").await;
    limiter(&banc, &etudes, ecole.classe_a).await;

    let vue = lire(&banc, &etudes, "/assignments/overview").await;
    assert_eq!(vue["summary"]["classes"], 1);
    assert_eq!(vue["items"][0]["class"]["id"], json!(ecole.classe_a));
    assert_eq!(vue["items"][0]["editable"], true);
    let titulaires = lire(&banc, &etudes, "/assignments/homeroom").await;
    assert_eq!(
        titulaires["items"],
        json!([]),
        "le titulaire de la classe B est masqué"
    );
    reussir(
        &banc,
        &etudes,
        "POST",
        "/assignments/homeroom",
        json!({ "class_id": ecole.classe_a, "teacher_id": ecole.enseignant_id }),
    )
    .await;
    let titulariat: Uuid = sqlx::query_scalar(
        "SELECT id FROM homeroom_assignments WHERE tenant_id = $1 AND class_id = $2",
    )
    .bind(banc.tenant)
    .bind(ecole.classe_b)
    .fetch_one(&banc.admin)
    .await
    .expect("titulaire de la classe B");
    for (chemin, corps) in [
        (
            "/assignments/homeroom".to_string(),
            json!({ "class_id": ecole.classe_b, "teacher_id": ecole.enseignant_id }),
        ),
        (
            "/assignments/courses".into(),
            json!({ "class_subject_id": ecole.cours_b[0], "teacher_id": ecole.enseignant_id }),
        ),
        (format!("/assignments/homeroom/{titulariat}/end"), json!({})),
    ] {
        refuser(&banc, &etudes, "POST", &chemin, corps, INTROUVABLE).await;
    }
    // La charge reste juste, mais seul le détail de la classe A est montré.
    let charge = lire(
        &banc,
        &etudes,
        &format!("/teachers/{}/workload", ecole.enseignant_b_id),
    )
    .await;
    assert_eq!(charge["assigned_hours"], "4.0");
    assert_eq!(charge["courses"].as_array().map(Vec::len), Some(1));
    assert_eq!(charge["homerooms"], json!([]));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_charge_additionne_les_heures_et_signale_les_conflits() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let cdi = type_contrat(&banc, "CDI").await;
    let chemin = format!("/teachers/{}/workload", ecole.enseignant_id);
    let avant = lire(&banc, &banc.directeur, &chemin).await;
    assert_eq!(avant["assigned_hours"], "8.0");
    assert_eq!(avant["contract_hours"], Value::Null);
    assert_eq!(avant["balance"], "unknown");

    let employe = employe_de(&banc, &ecole.enseignant).await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/contracts"),
        json!({
            "contract_type_id": cdi, "start_date": "2024-09-02", "weekly_hours": "10",
            "base_salary_minor": 1, "currency": "USD", "activate": true,
        }),
    )
    .await;
    let charge = lire(&banc, &banc.directeur, &chemin).await;
    assert_eq!(charge["contract_hours"], "10.0");
    assert_eq!(charge["difference_hours"], "-2.0");
    assert_eq!(charge["balance"], "under");
    assert_eq!(charge["alerts"], json!([]));

    // Un cours de plus dépasse le contrat ; l'emploi du temps se chevauche.
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({
            "class_subject_id": ecole.cours_b[0], "teacher_id": ecole.enseignant_id,
            "weekly_hours": "3.5",
        }),
    )
    .await;
    let creneau = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
         VALUES ($1, $2, 1, '07:30', '08:20', 'Lundi 1')",
    )
    .bind(creneau)
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("créneau");
    for (classe, cours) in [
        (ecole.classe_a, ecole.cours_a[0]),
        (ecole.classe_b, ecole.cours_b[0]),
    ] {
        sqlx::query(
            "WITH edt AS (
                 INSERT INTO timetables
                     (id, tenant_id, academic_year_id, class_id, status, created_by)
                 VALUES (gen_random_uuid(), $1, $2, $3, 'published', $4) RETURNING id)
             INSERT INTO timetable_entries
                 (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
             SELECT gen_random_uuid(), $1, edt.id, $5, $6, $7 FROM edt",
        )
        .bind(banc.tenant)
        .bind(ecole.annee)
        .bind(classe)
        .bind(banc.directeur.user_id)
        .bind(cours)
        .bind(ecole.enseignant_id)
        .bind(creneau)
        .execute(&banc.admin)
        .await
        .expect("emploi du temps");
    }
    sqlx::query("UPDATE teachers SET teacher_type = 'fundamental' WHERE id = $1")
        .bind(ecole.enseignant_id)
        .execute(&banc.admin)
        .await
        .expect("profil");
    let charge = lire(&banc, &banc.directeur, &chemin).await;
    assert_eq!(charge["assigned_hours"], "11.5");
    assert_eq!(charge["balance"], "over");
    assert_eq!(charge["scheduled_slots"], 2);
    let codes: Vec<&str> = charge["alerts"]
        .as_array()
        .expect("alertes")
        .iter()
        .filter_map(|alerte| alerte["code"].as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "TIMETABLE_OVERLAP",
            "OVERLOAD",
            "LEVEL_MISMATCH",
            "LEVEL_MISMATCH",
            "LEVEL_MISMATCH"
        ]
    );
    assert_eq!(charge["alerts"][0]["start_time"], "07:30");
    let liste = lire(&banc, &banc.directeur, "/teachers?q=kalala").await;
    assert_eq!(liste["items"][0]["assigned_hours"], "11.5");
    assert_eq!(liste["items"][0]["contract_hours"], "10.0");
    assert_eq!(liste["items"][0]["course_count"], 3);

    // Remplacer un enseignant planifié signale l'emploi du temps à revoir.
    let remplace = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({ "class_subject_id": ecole.cours_b[0], "teacher_id": ecole.enseignant_b_id }),
    )
    .await;
    assert_eq!(remplace["warnings"][0]["code"], "TIMETABLE_OUTDATED");

    // L'enseignant lit sa propre charge, un autre compte n'en a pas.
    let (statut, sienne) = banc
        .appeler("GET", "/api/v1/staff/me/workload", &ecole.enseignant, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{sienne}");
    assert_eq!(sienne["teacher"]["id"], json!(ecole.enseignant_id));
    refuser(
        &banc,
        &ecole.parent,
        "GET",
        "/me/workload",
        Value::Null,
        INTROUVABLE,
    )
    .await;
}

/// Emploi du temps publié d'une classe, avec un seul cours.
async fn planifier(
    banc: &Banc,
    ecole: &Ecole,
    classe: Uuid,
    (cours, enseignant): (Uuid, Uuid),
    creneau: Uuid,
    periode: Option<Uuid>,
) {
    sqlx::query(
        "WITH edt AS (
             INSERT INTO timetables
                 (id, tenant_id, academic_year_id, class_id, status, created_by, revision,
                  academic_period_id)
             SELECT gen_random_uuid(), $1, $2, $3, 'published', $4, count(*) + 1, $8
               FROM timetables WHERE tenant_id = $1 AND class_id = $3
             RETURNING id)
         INSERT INTO timetable_entries
             (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
         SELECT gen_random_uuid(), $1, edt.id, $5, $6, $7 FROM edt",
    )
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(classe)
    .bind(banc.directeur.user_id)
    .bind(cours)
    .bind(enseignant)
    .bind(creneau)
    .bind(periode)
    .execute(&banc.admin)
    .await
    .expect("emploi du temps");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn confier_un_cours_a_un_enseignant_deja_pris_a_la_meme_heure_le_signale() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let creneaux = [Uuid::now_v7(), Uuid::now_v7()];
    for (creneau, jour) in creneaux.into_iter().zip([2_i16, 3]) {
        sqlx::query(
            "INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
             VALUES ($1, $2, $3, '08:20', '09:10', 'Deuxième heure')",
        )
        .bind(creneau)
        .bind(banc.tenant)
        .bind(jour)
        .execute(&banc.admin)
        .await
        .expect("créneau");
    }
    let (kalala, ngoy) = (ecole.enseignant_id, ecole.enseignant_b_id);
    // Kalala enseigne les mathématiques en A le mardi ; en B, deux cours de Ngoy.
    planifier(
        &banc,
        &ecole,
        ecole.classe_a,
        (ecole.cours_a[0], kalala),
        creneaux[0],
        None,
    )
    .await;
    for (cours, creneau, periode) in [
        (ecole.cours_b[0], creneaux[0], ecole.periodes[0]),
        (ecole.cours_b[1], creneaux[1], ecole.periodes[1]),
    ] {
        planifier(
            &banc,
            &ecole,
            ecole.classe_b,
            (cours, ngoy),
            creneau,
            Some(periode),
        )
        .await;
    }
    let confier = async |cours: Uuid| -> Vec<Value> {
        let corps = reussir(
            &banc,
            &banc.directeur,
            "POST",
            "/assignments/courses",
            json!({ "class_subject_id": cours, "teacher_id": kalala }),
        )
        .await;
        corps["warnings"].as_array().expect("alertes").clone()
    };
    // L'affectation est faite, et l'alerte nomme le jour, l'heure et la classe.
    let alertes = confier(ecole.cours_b[0]).await;
    let occupe = alertes
        .iter()
        .find(|alerte| alerte["code"] == "TEACHER_BUSY")
        .unwrap_or_else(|| panic!("{alertes:?}"));
    assert_eq!(
        occupe["message"],
        "Kalala Grâce a déjà cours à la même heure : mardi à 8 h 20, Mathématiques en \
         1re Électronique A."
    );
    // Le mercredi, Kalala est libre.
    let alertes = confier(ecole.cours_b[1]).await;
    assert!(
        alertes
            .iter()
            .all(|alerte| alerte["code"] != "TEACHER_BUSY"),
        "{alertes:?}"
    );
}
