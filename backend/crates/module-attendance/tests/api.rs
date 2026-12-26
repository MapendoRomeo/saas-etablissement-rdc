//! Présences : parcours, règles, périmètre, isolation, audit et concurrence.
//! `DATABASE_URL=… cargo test -p module-attendance -- --include-ignored`

use axum::http::StatusCode;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole, EleveTest};
use uuid::Uuid;

#[path = "api/arbitrage.rs"]
mod arbitrage;
#[path = "api/avis.rs"]
mod avis;
#[path = "api/cours.rs"]
mod cours;
// Le faux stockage des tests de `module-document`, dont l'antivirus ne sert pas ici.
#[allow(dead_code)]
#[path = "../../module-document/tests/api/faux_services.rs"]
mod faux_services;
#[path = "api/justificatifs_famille.rs"]
mod justificatifs_famille;

const FEUILLES: &str = "/api/v1/attendance/sessions";
const JUSTIFICATIFS: &str = "/api/v1/attendance/justifications";

async fn banc() -> (Banc, Ecole) {
    let banc = Banc::nouveau(module_attendance::routes()).await;
    let ecole = banc.ecole().await;
    (banc, ecole)
}

async fn ouvrir(banc: &Banc, compte: &Compte, classe: Uuid, date: &str) -> Value {
    let (statut, feuille) = banc
        .appeler(
            "POST",
            FEUILLES,
            compte,
            Some(json!({ "class_id": classe, "date": date })),
        )
        .await;
    assert!(statut.is_success(), "{feuille}");
    feuille
}

fn chemin(feuille: &Value, suite: &str) -> String {
    format!(
        "{FEUILLES}/{}{suite}",
        feuille["id"].as_str().expect("identifiant de feuille")
    )
}

fn ligne(eleve: &EleveTest, statut: &str) -> Value {
    json!({ "enrollment_id": eleve.inscription, "status": statut })
}

/// Tous présents, sauf les statuts imposés par rang.
fn appel(eleves: &[EleveTest], exceptions: &[(usize, &str)]) -> Value {
    let lignes: Vec<Value> = eleves
        .iter()
        .enumerate()
        .map(|(rang, eleve)| {
            let statut = exceptions
                .iter()
                .find(|(cible, _)| *cible == rang)
                .map_or("present", |(_, s)| *s);
            ligne(eleve, statut)
        })
        .collect();
    json!({ "records": lignes })
}

/// Appel de la classe A saisi et validé par son enseignant.
async fn appel_valide(
    banc: &Banc,
    ecole: &Ecole,
    date: &str,
    exceptions: &[(usize, &str)],
) -> Value {
    let feuille = ouvrir(banc, &ecole.enseignant, ecole.classe_a, date).await;
    let (statut, corps) = banc
        .appeler(
            "PUT",
            &chemin(&feuille, "/records"),
            &ecole.enseignant,
            Some(appel(&ecole.eleves_a, exceptions)),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin(&feuille, "/submit"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

fn enregistrement<'a>(feuille: &'a Value, eleve: &EleveTest) -> &'a Value {
    feuille["records"]
        .as_array()
        .expect("lignes")
        .iter()
        .find(|ligne| ligne["enrollment_id"] == json!(eleve.inscription))
        .unwrap_or_else(|| panic!("{} absent de la feuille", eleve.nom))
}

fn noms(feuille: &Value) -> Vec<&str> {
    feuille["records"]
        .as_array()
        .expect("lignes")
        .iter()
        .map(|ligne| ligne["student"]["display_name"].as_str().expect("nom"))
        .collect()
}

async fn notifications(banc: &Banc, compte: &Compte) -> Vec<(String, String, Value)> {
    sqlx::query_as(
        "SELECT notification_type, body, data FROM notifications
         WHERE tenant_id = $1 AND recipient_user_id = $2 ORDER BY created_at",
    )
    .bind(banc.tenant)
    .bind(compte.user_id)
    .fetch_all(&banc.admin)
    .await
    .expect("notifications")
}

fn refuse(reponse: (StatusCode, Value), statut: StatusCode, code: &str) -> Value {
    let (recu, corps) = reponse;
    assert_eq!(
        (recu, corps["code"].as_str()),
        (statut, Some(code)),
        "{corps}"
    );
    corps
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_fait_l_appel_puis_le_valide() {
    let (banc, ecole) = banc().await;
    let feuille = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-05").await;
    assert_eq!(feuille["status"], "open");
    assert_eq!(feuille["session_type"], "daily");
    assert_eq!(feuille["class"]["display_name"], "1re Électronique A");
    assert_eq!(feuille["taken_by"]["label"], "Grâce Kalala");
    assert_eq!(feuille["editable"], true);
    assert_eq!(
        noms(&feuille),
        [
            "Ilunga Chantal",
            "Kabila Aline",
            "Mbuyi Benoît",
            "Tshibangu David"
        ],
        "ordre alphabétique"
    );
    assert!(
        feuille["records"]
            .as_array()
            .expect("lignes")
            .iter()
            .all(|l| l["status"].is_null()),
        "aucun statut n'est présumé"
    );

    let mut saisie = appel(&ecole.eleves_a, &[(1, "absent"), (2, "late")]);
    saisie["records"][2]["minutes_late"] = json!(12);
    saisie["records"][2]["note"] = json!("  Pluie  ");
    let (statut, corps) = banc
        .appeler(
            "PUT",
            &chemin(&feuille, "/records"),
            &ecole.enseignant,
            Some(saisie),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let retard = enregistrement(&corps, &ecole.eleves_a[2]);
    assert_eq!(
        (
            &retard["status"],
            &retard["minutes_late"],
            &retard["note"],
            &retard["version"]
        ),
        (&json!("late"), &json!(12), &json!("Pluie"), &json!(1))
    );
    assert_eq!(corps["summary"]["present"], 2);
    assert_eq!(corps["summary"]["missing"], 0);

    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin(&feuille, "/submit"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &json!("submitted")),
        "{corps}"
    );
    assert!(corps["submitted_at"].is_string());

    // Un renvoi après une réponse perdue ne change rien et ne prévient pas deux fois.
    let (statut, renvoi) = banc
        .appeler(
            "POST",
            &chemin(&feuille, "/submit"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(
        (statut, &renvoi["version"]),
        (StatusCode::OK, &corps["version"])
    );

    let (_, relue) = banc
        .appeler("GET", &chemin(&feuille, ""), &ecole.enseignant, None)
        .await;
    assert_eq!(relue["records"], corps["records"]);

    let (_, journee) = banc
        .appeler(
            "GET",
            "/api/v1/attendance/today?date=2026-10-05",
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(journee["date"], "2026-10-05");
    let classes = journee["classes"].as_array().expect("classes");
    assert_eq!(classes.len(), 1, "seulement sa classe : {journee}");
    assert_eq!(classes[0]["student_count"], 4);
    let seance = &classes[0]["session"];
    assert_eq!(
        (
            &seance["present"],
            &seance["absent"],
            &seance["late"],
            &seance["status"]
        ),
        (&json!(2), &json!(1), &json!(1), &json!("submitted"))
    );

    let (_, liste) = banc
        .appeler(
            "GET",
            &format!(
                "{FEUILLES}?class_id={}&from=2026-10-01&to=2026-10-31",
                ecole.classe_a
            ),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(
        (&liste["total"], &liste["items"][0]["id"]),
        (&json!(1), &feuille["id"])
    );

    assert_eq!(banc.audits("attendance.session_opened").await, 1);
    assert_eq!(banc.audits("attendance.recorded").await, 1);
    assert_eq!(banc.audits("attendance.submitted").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_ouvertures_simultanees_donnent_la_meme_feuille() {
    let (banc, ecole) = banc().await;
    let corps = || Some(json!({ "class_id": ecole.classe_a, "date": "2026-10-06" }));
    let (a, b, c) = tokio::join!(
        banc.appeler("POST", FEUILLES, &ecole.enseignant, corps()),
        banc.appeler("POST", FEUILLES, &ecole.enseignant_b, corps()),
        banc.appeler("POST", FEUILLES, &banc.directeur, corps()),
    );
    let reponses = [a, b, c];
    assert!(
        reponses
            .iter()
            .all(|(_, feuille)| feuille["id"] == reponses[0].1["id"])
    );
    let creations = reponses
        .iter()
        .filter(|(statut, _)| *statut == StatusCode::CREATED)
        .count();
    assert_eq!(creations, 1, "une seule création : {reponses:?}");
    assert_eq!(banc.audits("attendance.session_opened").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_type_de_seance_a_sa_feuille() {
    let (banc, ecole) = banc().await;
    let creneau = Uuid::now_v7();
    // 2026-10-05 est un lundi (jour 1).
    sqlx::query(
        "INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
         VALUES ($1, $2, 1, '07:30', '08:20', '1re heure')",
    )
    .bind(creneau)
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("créneau");
    let seance = |precisions: Value| {
        let mut corps = json!({ "class_id": ecole.classe_a, "date": "2026-10-05" });
        for (cle, valeur) in precisions.as_object().expect("objet") {
            corps[cle] = valeur.clone();
        }
        corps
    };
    let mut identifiants = std::collections::BTreeSet::new();
    for precisions in [
        json!({}),
        json!({ "session_type": "half_day", "half_day": "morning" }),
        json!({ "session_type": "half_day", "half_day": "afternoon" }),
        json!({ "session_type": "course", "slot_id": creneau }),
    ] {
        let (statut, feuille) = banc
            .appeler("POST", FEUILLES, &banc.directeur, Some(seance(precisions)))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{feuille}");
        identifiants.insert(feuille["id"].to_string());
    }
    assert_eq!(identifiants.len(), 4);
    let (_, journee) = banc
        .appeler(
            "GET",
            "/api/v1/attendance/today?date=2026-10-05",
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(journee["classes"][0]["session"]["session_type"], "daily");
    assert_eq!(
        journee["classes"][0]["sessions"].as_array().map(Vec::len),
        Some(4)
    );

    for (precisions, champ) in [
        (json!({ "session_type": "half_day" }), "half_day"),
        (json!({ "session_type": "course" }), "slot_id"),
        (json!({ "half_day": "morning" }), "half_day"),
    ] {
        let reponse = banc
            .appeler(
                "POST",
                FEUILLES,
                &ecole.enseignant,
                Some(seance(precisions)),
            )
            .await;
        let corps = refuse(
            reponse,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        );
        assert!(
            corps["details"][0]
                .as_str()
                .is_some_and(|d| d.starts_with(champ)),
            "{corps}"
        );
    }
    // Le créneau du lundi n'a pas lieu un mardi.
    let mut mardi = seance(json!({ "session_type": "course", "slot_id": creneau }));
    mardi["date"] = json!("2026-10-06");
    let reponse = banc
        .appeler("POST", FEUILLES, &ecole.enseignant, Some(mardi))
        .await;
    refuse(
        reponse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_appel_d_un_cours_suit_l_emploi_du_temps_en_vigueur_ce_jour_la() {
    let (banc, ecole) = banc().await;
    let creneau = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
         VALUES ($1, $2, 1, '07:30', '08:20', '1re heure')",
    )
    .bind(creneau)
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("créneau");
    // Mathématiques toute l'année, Français pendant la deuxième période.
    for (revision, periode, cours) in [
        (1, None, ecole.cours_a[0]),
        (2, Some(ecole.periodes[1]), ecole.cours_a[1]),
    ] {
        sqlx::query(
            "WITH emploi AS (
                 INSERT INTO timetables (id, tenant_id, academic_year_id, class_id,
                                         academic_period_id, revision, status, created_by)
                 VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, 'published', $6)
                 RETURNING id)
             INSERT INTO timetable_entries
                 (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
             SELECT gen_random_uuid(), $1, id, $7, $8, $9 FROM emploi",
        )
        .bind(banc.tenant)
        .bind(ecole.annee)
        .bind(ecole.classe_a)
        .bind(periode)
        .bind(revision)
        .bind(banc.directeur.user_id)
        .bind(cours)
        .bind(ecole.enseignant_id)
        .bind(creneau)
        .execute(&banc.admin)
        .await
        .expect("emploi du temps");
    }
    // Deux lundis : le 5 octobre en première période, le 9 novembre en deuxième.
    for (date, attendu) in [
        ("2026-10-05", ecole.cours_a[0]),
        ("2026-11-09", ecole.cours_a[1]),
    ] {
        let (statut, feuille) = banc
            .appeler(
                "POST",
                FEUILLES,
                &banc.directeur,
                Some(json!({
                    "class_id": ecole.classe_a, "date": date, "session_type": "course",
                    "slot_id": creneau,
                })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{feuille}");
        let cours: Uuid = sqlx::query_scalar(
            "SELECT class_subject_id FROM attendance_sessions
             WHERE tenant_id = $1 AND session_date = $2::date",
        )
        .bind(banc.tenant)
        .bind(date)
        .fetch_one(&banc.admin)
        .await
        .expect("cours de la feuille");
        assert_eq!(cours, attendu, "{date}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_date_future_ou_hors_annee_est_refusee() {
    let (banc, ecole) = banc().await;
    let demain = (Utc::now() + Duration::days(2)).date_naive().to_string();
    for (date, code) in [
        (demain.as_str(), "ATTENDANCE_DATE_FUTURE"),
        ("2026-08-01", "ATTENDANCE_DATE_OUT_OF_YEAR"),
    ] {
        let reponse = banc
            .appeler(
                "POST",
                FEUILLES,
                &ecole.enseignant,
                Some(json!({ "class_id": ecole.classe_a, "date": date })),
            )
            .await;
        refuse(reponse, StatusCode::UNPROCESSABLE_ENTITY, code);
    }
    let reponse = banc
        .appeler(
            "POST",
            FEUILLES,
            &ecole.enseignant,
            Some(json!({ "class_id": ecole.classe_a, "date": "demain" })),
        )
        .await;
    refuse(
        reponse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    assert_eq!(banc.audits("attendance.session_opened").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_validation_exige_un_statut_pour_chaque_eleve() {
    let (banc, ecole) = banc().await;
    let feuille = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-05").await;
    let partiel = json!({ "records": [ligne(&ecole.eleves_a[0], "present")] });
    banc.appeler(
        "PUT",
        &chemin(&feuille, "/records"),
        &ecole.enseignant,
        Some(partiel),
    )
    .await;
    let reponse = banc
        .appeler(
            "POST",
            &chemin(&feuille, "/submit"),
            &ecole.enseignant,
            None,
        )
        .await;
    let corps = refuse(
        reponse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "ATTENDANCE_INCOMPLETE",
    );
    assert_eq!(corps["data"]["missing"].as_array().map(Vec::len), Some(3));
    assert_eq!(corps["message"], "3 élèves n'ont pas encore de statut.");
    assert_eq!(banc.audits("attendance.submitted").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_invalide_n_ecrit_rien() {
    let (banc, ecole) = banc().await;
    let feuille = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-05").await;
    let chemin = chemin(&feuille, "/records");
    let (a, b) = (&ecole.eleves_a[0], &ecole.eleves_a[1]);
    let mut minutes = ligne(b, "present");
    minutes["minutes_late"] = json!(5);
    for (lignes, code) in [
        (json!([]), "VALIDATION_ERROR"),
        (
            json!([ligne(a, "present"), ligne(a, "absent")]),
            "VALIDATION_ERROR",
        ),
        (json!([ligne(a, "present"), minutes]), "VALIDATION_ERROR"),
        (json!([ligne(a, "malade")]), "VALIDATION_ERROR"),
        // Un élève de l'autre classe ne figure pas sur cette feuille.
        (
            json!([ligne(a, "present"), ligne(&ecole.eleves_b[0], "present")]),
            "ENROLLMENT_NOT_IN_CLASS",
        ),
    ] {
        let reponse = banc
            .appeler(
                "PUT",
                &chemin,
                &ecole.enseignant,
                Some(json!({ "records": lignes })),
            )
            .await;
        refuse(reponse, StatusCode::UNPROCESSABLE_ENTITY, code);
    }
    let ecrites: i64 =
        sqlx::query_scalar("SELECT count(*) FROM attendance_records WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_one(&banc.admin)
            .await
            .expect("comptage");
    assert_eq!(ecrites, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seuls_les_eleves_de_la_classe_a_cette_date_sont_appeles() {
    let (banc, ecole) = banc().await;
    // Aline passe en classe B le 12 octobre ; Benoît quitte l'école le 9.
    let (aline, benoit) = (&ecole.eleves_a[0], &ecole.eleves_a[1]);
    for requete in [
        sqlx::query(
            "UPDATE enrollment_class_history SET end_date = DATE '2026-10-12'
             WHERE tenant_id = $1 AND enrollment_id = $2 AND $3::uuid IS NOT NULL AND $4::uuid IS NOT NULL",
        ),
        sqlx::query(
            "INSERT INTO enrollment_class_history
                 (id, tenant_id, enrollment_id, class_id, changed_by, start_date)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, DATE '2026-10-12')",
        ),
        sqlx::query(
            "UPDATE enrollments SET class_id = $3
             WHERE tenant_id = $1 AND id = $2 AND $4::uuid IS NOT NULL",
        ),
    ] {
        requete
            .bind(banc.tenant)
            .bind(aline.inscription)
            .bind(ecole.classe_b)
            .bind(banc.directeur.user_id)
            .execute(&banc.admin)
            .await
            .expect("changement de classe");
    }
    sqlx::query(
        "UPDATE enrollments SET status = 'withdrawn', exit_date = DATE '2026-10-09', exit_reason = 'Départ'
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(banc.tenant)
    .bind(benoit.inscription)
    .execute(&banc.admin)
    .await
    .expect("départ");
    let directeur = &banc.directeur;
    let avant = ouvrir(&banc, directeur, ecole.classe_a, "2026-10-09").await;
    assert_eq!(noms(&avant).len(), 4, "le 9, tous sont encore là");
    let apres = ouvrir(&banc, directeur, ecole.classe_a, "2026-10-12").await;
    assert_eq!(noms(&apres), ["Ilunga Chantal", "Tshibangu David"]);
    let accueil = ouvrir(&banc, directeur, ecole.classe_b, "2026-10-12").await;
    assert_eq!(
        noms(&accueil),
        ["Kabila Aline", "Lukusa Esther", "Mutombo Fabrice"]
    );
    let reponse = banc
        .appeler(
            "PUT",
            &chemin(&apres, "/records"),
            directeur,
            Some(json!({ "records": [ligne(aline, "present")] })),
        )
        .await;
    refuse(
        reponse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "ENROLLMENT_NOT_IN_CLASS",
    );
    let (_, journee) = banc
        .appeler(
            "GET",
            "/api/v1/attendance/today?date=2026-10-12",
            directeur,
            None,
        )
        .await;
    let effectifs: Vec<&Value> = journee["classes"]
        .as_array()
        .expect("classes")
        .iter()
        .map(|c| &c["student_count"])
        .collect();
    assert_eq!(effectifs, [&json!(2), &json!(3)]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_saisies_concurrentes_ne_s_ecrasent_pas_en_silence() {
    let (banc, ecole) = banc().await;
    let feuille = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-05").await;
    let chemin = chemin(&feuille, "/records");
    let eleve = &ecole.eleves_a[0];
    let saisir = |compte, statut, version: Option<i64>| {
        let mut saisie = ligne(eleve, statut);
        saisie["version"] = json!(version);
        banc.appeler("PUT", &chemin, compte, Some(json!({ "records": [saisie] })))
    };
    let (statut, _) = saisir(&ecole.enseignant, "absent", None).await;
    assert_eq!(statut, StatusCode::OK);
    // Le collègue avait la feuille vierge sous les yeux.
    let reponse = saisir(&ecole.enseignant_b, "present", None).await;
    let corps = refuse(reponse, StatusCode::CONFLICT, "VERSION_CONFLICT");
    let serveur = &corps["data"]["conflicts"][0];
    assert_eq!(
        (&serveur["status"], &serveur["version"]),
        (&json!("absent"), &json!(1))
    );
    assert_eq!(serveur["updated_by"]["label"], "Grâce Kalala");
    // Dire la même chose n'est pas un conflit, et ne crée pas de version.
    let (statut, corps) = saisir(&ecole.enseignant_b, "absent", None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(enregistrement(&corps, eleve)["version"], 1);
    let (statut, corps) = saisir(&ecole.enseignant_b, "present", Some(1)).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(enregistrement(&corps, eleve)["version"], 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_correction_apres_validation_est_motivee_versionnee_et_tracee() {
    let (banc, ecole) = banc().await;
    let feuille = appel_valide(&banc, &ecole, "2026-10-05", &[(3, "absent")]).await;
    let eleve = &ecole.eleves_a[3];
    let corriger = |compte, version, motif: Option<&str>| {
        let mut saisie = ligne(eleve, "late");
        saisie["version"] = json!(version);
        saisie["minutes_late"] = json!(20);
        let corps = json!({ "records": [saisie], "reason": motif });
        let chemin = chemin(&feuille, "/records");
        let banc = &banc;
        async move { banc.appeler("PUT", &chemin, compte, Some(corps)).await }
    };
    let corps = refuse(
        corriger(&ecole.enseignant, 1, None).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    assert!(
        corps["details"][0]
            .as_str()
            .is_some_and(|d| d.starts_with("reason")),
        "{corps}"
    );
    refuse(
        corriger(&ecole.enseignant, 7, Some("Arrivé après l'appel")).await,
        StatusCode::CONFLICT,
        "VERSION_CONFLICT",
    );
    let (statut, corps) = corriger(&ecole.enseignant, 1, Some("Arrivé après l'appel")).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(enregistrement(&corps, eleve)["version"], 2);

    assert_eq!(banc.audits("attendance.corrected").await, 1);
    let (avant, apres, auteur): (Value, Value, Uuid) = sqlx::query_as(
        "SELECT before_data, after_data, actor_user_id FROM audit_events
         WHERE tenant_id = $1 AND action = 'attendance.corrected'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("une correction tracée");
    assert_eq!(avant["status"], "absent");
    assert_eq!(
        (&apres["status"], &apres["reason"]),
        (&json!("late"), &json!("Arrivé après l'appel"))
    );
    assert_eq!(auteur, ecole.enseignant.user_id);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_feuille_verrouillee_ne_change_plus() {
    let (banc, ecole) = banc().await;
    let ouverte = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-06").await;
    let reponse = banc
        .appeler("POST", &chemin(&ouverte, "/lock"), &ecole.enseignant, None)
        .await;
    refuse(
        reponse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "ATTENDANCE_NOT_SUBMITTED",
    );

    let feuille = appel_valide(&banc, &ecole, "2026-10-05", &[(0, "absent")]).await;
    let (statut, corps) = banc
        .appeler("POST", &chemin(&feuille, "/lock"), &banc.directeur, None)
        .await;
    assert_eq!(
        (statut, &corps["status"]),
        (StatusCode::OK, &json!("locked")),
        "{corps}"
    );
    assert_eq!(corps["editable"], false);
    let mut saisie = ligne(&ecole.eleves_a[0], "present");
    saisie["version"] = json!(1);
    let reponse = banc
        .appeler(
            "PUT",
            &chemin(&feuille, "/records"),
            &banc.directeur,
            Some(json!({ "records": [saisie], "reason": "Erreur de saisie" })),
        )
        .await;
    refuse(reponse, StatusCode::CONFLICT, "ATTENDANCE_SESSION_LOCKED");
    assert_eq!(banc.audits("attendance.locked").await, 1);

    // Même un justificatif accepté n'y touche pas, et la réponse le dit.
    let traite = justifier(&banc, &ecole.eleves_a[0], "2026-10-05", "2026-10-05").await;
    assert_eq!(
        (&traite["justified_records"], &traite["locked_records"]),
        (&json!(0), &json!(1))
    );
    let (_, relue) = banc
        .appeler("GET", &chemin(&feuille, ""), &banc.directeur, None)
        .await;
    assert_eq!(
        enregistrement(&relue, &ecole.eleves_a[0])["status"],
        "absent"
    );
}

/// Dépose puis accepte un justificatif au nom de la direction.
async fn justifier(banc: &Banc, eleve: &EleveTest, debut: &str, fin: &str) -> Value {
    let depot = json!({
        "enrollment_id": eleve.inscription, "start_date": debut, "end_date": fin,
        "reason": "Certificat remis par la famille",
    });
    let (statut, demande) = banc
        .appeler("POST", JUSTIFICATIFS, &banc.directeur, Some(depot))
        .await;
    assert_eq!(
        (statut, &demande["status"]),
        (StatusCode::CREATED, &json!("pending")),
        "{demande}"
    );
    let chemin = format!(
        "{JUSTIFICATIFS}/{}/review",
        demande["id"].as_str().expect("id")
    );
    let (statut, traite) = banc
        .appeler(
            "POST",
            &chemin,
            &banc.directeur,
            Some(json!({ "status": "accepted" })),
        )
        .await;
    assert_eq!(
        (statut, &traite["status"]),
        (StatusCode::OK, &json!("accepted")),
        "{traite}"
    );
    traite
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_justificatif_accepte_justifie_les_absences_couvertes() {
    let (banc, ecole) = banc().await;
    let eleve = &ecole.eleves_a[2];
    let lundi = appel_valide(&banc, &ecole, "2026-10-05", &[(2, "absent")]).await;
    let mardi = appel_valide(&banc, &ecole, "2026-10-06", &[(2, "late")]).await;
    let jeudi = appel_valide(&banc, &ecole, "2026-10-08", &[(2, "absent")]).await;
    let traite = justifier(&banc, eleve, "2026-10-05", "2026-10-07").await;
    assert_eq!(traite["justified_records"], 1);
    for (feuille, attendu, version) in [
        (&lundi, "absent_justified", 2),
        (&mardi, "late", 1),
        (&jeudi, "absent", 1),
    ] {
        let (_, relue) = banc
            .appeler("GET", &chemin(feuille, ""), &banc.directeur, None)
            .await;
        let ligne = enregistrement(&relue, eleve);
        assert_eq!(
            (&ligne["status"], &ligne["version"]),
            (&json!(attendu), &json!(version))
        );
    }
    assert_eq!(banc.audits("attendance.justification_submitted").await, 1);
    assert_eq!(banc.audits("attendance.justification_reviewed").await, 1);
    let trace: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'attendance.justification_reviewed'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("décision tracée");
    assert_eq!(trace["justified_records"][0]["session_id"], lundi["id"]);

    // Une absence annoncée avant l'appel est justifiée dès sa validation.
    justifier(&banc, eleve, "2026-10-12", "2026-10-12").await;
    let annoncee = appel_valide(&banc, &ecole, "2026-10-12", &[(2, "absent")]).await;
    assert_eq!(
        enregistrement(&annoncee, eleve)["status"],
        "absent_justified"
    );
}

/// Ajoute au compte un second rôle, limité à une classe.
async fn second_role(banc: &Banc, compte: &Compte, role: &str, classe: Uuid) {
    let attribution = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         VALUES ($1, $2, $3, 'system', $4, $5)",
    )
    .bind(attribution)
    .bind(banc.tenant)
    .bind(compte.membership_id)
    .bind(role)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("second rôle");
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         VALUES (gen_random_uuid(), $1, $2, 'class', $3)",
    )
    .bind(banc.tenant)
    .bind(attribution)
    .bind(classe)
    .execute(&banc.admin)
    .await
    .expect("portée");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_famille_ne_voit_pas_quel_agent_a_traite_le_justificatif() {
    let (banc, ecole) = banc().await;
    justifier(&banc, &ecole.eleves_a[0], "2026-10-05", "2026-10-06").await;
    justifier(&banc, &ecole.eleves_b[0], "2026-10-05", "2026-10-06").await;
    let lire = async |compte: &Compte| {
        let (statut, liste) = banc.appeler("GET", JUSTIFICATIFS, compte, None).await;
        assert_eq!(statut, StatusCode::OK, "{liste}");
        liste
    };
    let auteurs = |liste: &Value, eleve: &EleveTest| {
        let ligne = liste["items"]
            .as_array()
            .expect("justificatifs")
            .iter()
            .find(|ligne| ligne["enrollment_id"] == json!(eleve.inscription))
            .unwrap_or_else(|| panic!("justificatif attendu : {liste}"));
        assert_eq!(ligne["status"], "accepted");
        (
            ligne["submitted_by"]["user_id"].clone(),
            ligne["reviewed_by"]["user_id"].clone(),
        )
    };
    let agent = json!(banc.directeur.user_id);
    let vu = lire(&banc.directeur).await;
    assert_eq!(
        auteurs(&vu, &ecole.eleves_a[0]),
        (agent.clone(), agent.clone())
    );

    // Une demande déposée par le parent lui-même reste signée de lui.
    sqlx::query(
        "INSERT INTO absence_justifications
             (id, tenant_id, enrollment_id, start_date, end_date, reason, submitted_by)
         VALUES (gen_random_uuid(), $1, $2, DATE '2026-10-12', DATE '2026-10-12', 'Fièvre', $3)",
    )
    .bind(banc.tenant)
    .bind(ecole.eleves_a[0].inscription)
    .bind(ecole.parent.user_id)
    .execute(&banc.admin)
    .await
    .expect("demande du parent");
    let vu = lire(&ecole.parent).await;
    let la_sienne = &vu["items"][0];
    assert_eq!(la_sienne["status"], "pending");
    assert_eq!(
        la_sienne["submitted_by"]["user_id"],
        json!(ecole.parent.user_id)
    );
    sqlx::query("DELETE FROM absence_justifications WHERE tenant_id = $1 AND status = 'pending'")
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("retrait de la demande");

    // Le parent suit la décision et son motif, pas l'identité de l'agent.
    let vu = lire(&ecole.parent).await;
    assert_eq!(vu["total"], 1);
    assert_eq!(auteurs(&vu, &ecole.eleves_a[0]), (Value::Null, Value::Null));
    let texte = vu.to_string();
    assert!(!texte.contains(&banc.directeur.email), "{texte}");
    assert!(
        !texte.contains(&banc.directeur.user_id.to_string()),
        "{texte}"
    );

    // Aussi responsable de la discipline en classe B : il y voit qui a décidé,
    // mais reste un parent pour son enfant de la classe A.
    second_role(
        &banc,
        &ecole.parent,
        "DIRECTEUR_DISCIPLINES",
        ecole.classe_b,
    )
    .await;
    let vu = lire(&ecole.parent).await;
    assert_eq!(vu["total"], 2);
    assert_eq!(auteurs(&vu, &ecole.eleves_a[0]), (Value::Null, Value::Null));
    assert_eq!(auteurs(&vu, &ecole.eleves_b[0]), (agent.clone(), agent));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_justificatif_se_traite_une_fois_et_ne_se_chevauche_pas() {
    let (banc, ecole) = banc().await;
    let eleve = &ecole.eleves_a[0];
    let depot = |debut: &str, fin: &str, motif: &str| {
        Some(json!({
            "student_id": eleve.id, "start_date": debut, "end_date": fin, "reason": motif,
        }))
    };
    for (corps, champ) in [
        (depot("2026-10-07", "2026-10-05", "Deuil"), "end_date"),
        (depot("2026-10-05", "2026-10-07", " "), "reason"),
        (depot("2026-08-01", "2026-10-07", "Voyage"), "start_date"),
    ] {
        let reponse = banc
            .appeler("POST", JUSTIFICATIFS, &banc.directeur, corps)
            .await;
        let corps = refuse(
            reponse,
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_ERROR",
        );
        assert!(
            corps["details"][0]
                .as_str()
                .is_some_and(|d| d.starts_with(champ)),
            "{corps}"
        );
    }
    let (_, demande) = banc
        .appeler(
            "POST",
            JUSTIFICATIFS,
            &banc.directeur,
            depot("2026-10-05", "2026-10-07", "Deuil"),
        )
        .await;
    assert_eq!(demande["student"]["display_name"], "Kabila Aline");
    let reponse = banc
        .appeler(
            "POST",
            JUSTIFICATIFS,
            &banc.directeur,
            depot("2026-10-07", "2026-10-09", "Suite"),
        )
        .await;
    refuse(reponse, StatusCode::CONFLICT, "JUSTIFICATION_OVERLAP");

    let chemin = format!(
        "{JUSTIFICATIFS}/{}/review",
        demande["id"].as_str().expect("id")
    );
    let refus = |note: Option<&str>| Some(json!({ "status": "rejected", "note": note }));
    let reponse = banc
        .appeler("POST", &chemin, &banc.directeur, refus(None))
        .await;
    refuse(
        reponse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "VALIDATION_ERROR",
    );
    let (statut, traite) = banc
        .appeler(
            "POST",
            &chemin,
            &banc.directeur,
            refus(Some("Document illisible")),
        )
        .await;
    assert_eq!(
        (statut, &traite["status"]),
        (StatusCode::OK, &json!("rejected")),
        "{traite}"
    );
    let reponse = banc
        .appeler(
            "POST",
            &chemin,
            &banc.directeur,
            Some(json!({ "status": "accepted" })),
        )
        .await;
    refuse(
        reponse,
        StatusCode::CONFLICT,
        "JUSTIFICATION_ALREADY_REVIEWED",
    );
    // Une demande refusée n'empêche pas d'en déposer une meilleure.
    let (statut, _) = banc
        .appeler(
            "POST",
            JUSTIFICATIFS,
            &banc.directeur,
            depot("2026-10-05", "2026-10-07", "Deuil"),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);
    let (_, liste) = banc
        .appeler(
            "GET",
            &format!("{JUSTIFICATIFS}?status=pending"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(liste["total"], 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_parents_sont_prevenus_une_seule_fois_et_sans_detail() {
    let (banc, ecole) = banc().await;
    // Aline (lien vérifié) et Benoît (lien non vérifié) sont absents.
    let feuille = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-05").await;
    let mut saisie = appel(&ecole.eleves_a, &[(0, "absent"), (1, "absent")]);
    saisie["records"][0]["note"] = json!("Hospitalisée");
    banc.appeler(
        "PUT",
        &chemin(&feuille, "/records"),
        &ecole.enseignant,
        Some(saisie),
    )
    .await;
    assert!(
        notifications(&banc, &ecole.parent).await.is_empty(),
        "rien avant la validation"
    );
    banc.appeler(
        "POST",
        &chemin(&feuille, "/submit"),
        &ecole.enseignant,
        None,
    )
    .await;

    let recues = notifications(&banc, &ecole.parent).await;
    assert_eq!(recues.len(), 1, "seulement son enfant vérifié : {recues:?}");
    let (type_code, texte, donnees) = &recues[0];
    assert_eq!(type_code, "attendance.absence");
    assert!(
        texte.contains("Kabila Aline") && texte.contains("5 octobre 2026"),
        "{texte}"
    );
    assert!(!texte.contains("Hospitalisée") && !donnees.to_string().contains("Hospitalisée"));
    assert_eq!(donnees["student_id"], json!(ecole.eleves_a[0].id));
    assert!(
        notifications(&banc, &ecole.eleve).await.is_empty(),
        "l'élève n'est pas destinataire"
    );

    // Corrections successives, puis une seconde feuille le même jour.
    for (version, statut) in [(1, "present"), (2, "absent")] {
        let mut ligne = ligne(&ecole.eleves_a[0], statut);
        ligne["version"] = json!(version);
        let corps = json!({ "records": [ligne], "reason": "Vérification" });
        let (statut, corps) = banc
            .appeler(
                "PUT",
                &chemin(&feuille, "/records"),
                &ecole.enseignant,
                Some(corps),
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
    }
    let demi = json!({
        "class_id": ecole.classe_a, "date": "2026-10-05",
        "session_type": "half_day", "half_day": "afternoon",
    });
    let (_, seconde) = banc
        .appeler("POST", FEUILLES, &ecole.enseignant, Some(demi))
        .await;
    let absents = Some(appel(&ecole.eleves_a, &[(0, "absent")]));
    banc.appeler(
        "PUT",
        &chemin(&seconde, "/records"),
        &ecole.enseignant,
        absents,
    )
    .await;
    let (statut, _) = banc
        .appeler(
            "POST",
            &chemin(&seconde, "/submit"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(
        notifications(&banc, &ecole.parent).await.len(),
        1,
        "une fois par jour et par élève"
    );

    // Une absence déjà justifiée ne déclenche rien ; une nouvelle date, si.
    let absences = async || {
        banc.notifications(&ecole.parent, "attendance.absence")
            .await
            .len()
    };
    justifier(&banc, &ecole.eleves_a[0], "2026-10-06", "2026-10-06").await;
    appel_valide(&banc, &ecole, "2026-10-06", &[(0, "absent")]).await;
    assert_eq!(absences().await, 1);
    appel_valide(&banc, &ecole, "2026-10-07", &[(0, "absent")]).await;
    assert_eq!(absences().await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_assiduite_se_calcule_sur_les_appels_faits() {
    let (banc, ecole) = banc().await;
    let eleve = &ecole.eleves_a[0];
    appel_valide(&banc, &ecole, "2026-10-05", &[(0, "absent")]).await;
    appel_valide(&banc, &ecole, "2026-10-06", &[(0, "late")]).await;
    appel_valide(&banc, &ecole, "2026-10-07", &[]).await;
    justifier(&banc, eleve, "2026-10-05", "2026-10-05").await;
    // Un appel encore ouvert ne compte pas.
    let ouverte = ouvrir(&banc, &ecole.enseignant, ecole.classe_a, "2026-10-08").await;
    let saisie = Some(json!({ "records": [ligne(eleve, "absent")] }));
    banc.appeler(
        "PUT",
        &chemin(&ouverte, "/records"),
        &ecole.enseignant,
        saisie,
    )
    .await;

    let chemin = format!("/api/v1/attendance/students/{}/history", eleve.id);
    let (statut, historique) = banc.appeler("GET", &chemin, &ecole.enseignant, None).await;
    assert_eq!(statut, StatusCode::OK, "{historique}");
    let bilan = &historique["summary"];
    assert_eq!(
        (
            &bilan["present"],
            &bilan["absent"],
            &bilan["justified"],
            &bilan["late"],
            &bilan["rate"]
        ),
        (&json!(1), &json!(0), &json!(1), &json!(1), &json!("66.67"))
    );
    let dates: Vec<&str> = historique["records"]
        .as_array()
        .expect("appels")
        .iter()
        .map(|appel| appel["date"].as_str().expect("date"))
        .collect();
    assert_eq!(dates, ["2026-10-07", "2026-10-06", "2026-10-05"]);
    let (_, filtre) = banc
        .appeler(
            "GET",
            &format!("{chemin}?from=2026-10-06&to=2026-10-31&status=late"),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(filtre["records"].as_array().map(Vec::len), Some(1));
    assert_eq!(filtre["summary"]["rate"], "100.00");

    let (statut, classe) = banc
        .appeler(
            "GET",
            &format!(
                "/api/v1/attendance/classes/{}/summary?from=2026-10-01&to=2026-10-31",
                ecole.classe_a
            ),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{classe}");
    assert_eq!(
        (&classe["session_count"], &classe["summary"]["total"]),
        (&json!(3), &json!(12))
    );
    assert_eq!(classe["summary"]["rate"], "91.67");
    assert_eq!(
        classe["items"][1]["student"]["display_name"],
        "Kabila Aline"
    );
    assert_eq!(classe["items"][1]["summary"]["rate"], "66.67");
    // Sans appel, le taux est inconnu : ni 0 ni 100.
    let (_, vide) = banc
        .appeler(
            "GET",
            &format!("/api/v1/attendance/classes/{}/summary", ecole.classe_b),
            &ecole.enseignant_b,
            None,
        )
        .await;
    assert_eq!(vide["summary"]["rate"], Value::Null);
    assert_eq!(vide["items"].as_array().map(Vec::len), Some(2));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chacun_reste_dans_son_perimetre() {
    let (banc, ecole) = banc().await;
    let feuille_a = appel_valide(&banc, &ecole, "2026-10-05", &[(0, "absent")]).await;
    sqlx::query("UPDATE attendance_records SET note = 'Remarque interne' WHERE tenant_id = $1")
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("remarque");
    let feuille_b = ouvrir(&banc, &ecole.enseignant_b, ecole.classe_b, "2026-10-05").await;

    // L'enseignant de la classe A n'existe pas pour la classe B.
    let ouverture = Some(json!({ "class_id": ecole.classe_b, "date": "2026-10-05" }));
    let reponse = banc
        .appeler("POST", FEUILLES, &ecole.enseignant, ouverture)
        .await;
    refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
    let saisie = Some(json!({ "records": [ligne(&ecole.eleves_b[0], "present")] }));
    for (methode, suite, corps) in [
        ("GET", "", None),
        ("PUT", "/records", saisie),
        ("POST", "/submit", None),
        ("POST", "/lock", None),
    ] {
        let reponse = banc
            .appeler(
                methode,
                &chemin(&feuille_b, suite),
                &ecole.enseignant,
                corps,
            )
            .await;
        refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
    }
    for chemin in [
        format!("{FEUILLES}?class_id={}", ecole.classe_b),
        format!("/api/v1/attendance/classes/{}/summary", ecole.classe_b),
        format!(
            "/api/v1/attendance/students/{}/history",
            ecole.eleves_b[0].id
        ),
    ] {
        let reponse = banc.appeler("GET", &chemin, &ecole.enseignant, None).await;
        refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
    }

    // Parent et élève : leur seul historique, jamais une feuille de classe.
    let historique =
        |eleve: &EleveTest| format!("/api/v1/attendance/students/{}/history", eleve.id);
    let (_, corps) = banc
        .appeler(
            "GET",
            &historique(&ecole.eleves_a[0]),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(corps["records"][0]["note"], "Remarque interne");
    for compte in [&ecole.parent, &ecole.eleve] {
        let (statut, corps) = banc
            .appeler("GET", &historique(&ecole.eleves_a[0]), compte, None)
            .await;
        assert_eq!(
            (statut, &corps["summary"]["absent"]),
            (StatusCode::OK, &json!(1)),
            "{corps}"
        );
        assert_eq!(
            corps["records"][0]["note"],
            Value::Null,
            "remarque réservée à l'équipe"
        );
        for autre in [&ecole.eleves_a[1], &ecole.eleves_b[0]] {
            let reponse = banc.appeler("GET", &historique(autre), compte, None).await;
            refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
        }
        let (_, journee) = banc
            .appeler("GET", "/api/v1/attendance/today", compte, None)
            .await;
        assert_eq!(journee["classes"], json!([]));
        let (_, liste) = banc.appeler("GET", FEUILLES, compte, None).await;
        assert_eq!(liste["total"], 0);
        let reponse = banc
            .appeler("GET", &chemin(&feuille_a, ""), compte, None)
            .await;
        refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
    }

    // Le motif d'un justificatif n'est lu que par la direction et la famille.
    justifier(&banc, &ecole.eleves_a[0], "2026-10-05", "2026-10-05").await;
    justifier(&banc, &ecole.eleves_a[1], "2026-10-05", "2026-10-05").await;
    for (compte, attendu) in [
        (&banc.directeur, 2),
        (&ecole.parent, 1),
        (&ecole.eleve, 1),
        (&ecole.enseignant, 0),
    ] {
        let (statut, liste) = banc.appeler("GET", JUSTIFICATIFS, compte, None).await;
        assert_eq!(
            (statut, &liste["total"]),
            (StatusCode::OK, &json!(attendu)),
            "{liste}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_permission_l_acces_est_refuse() {
    let (banc, ecole) = banc().await;
    let feuille = appel_valide(&banc, &ecole, "2026-10-05", &[]).await;
    let (comptable, prefet) = (
        banc.compte("COMPTABLE").await,
        banc.compte("PREFET_ETUDES").await,
    );
    for chemin in [
        "/api/v1/attendance/today".to_string(),
        "/api/v1/attendance/lessons".to_string(),
        FEUILLES.to_string(),
        JUSTIFICATIFS.to_string(),
        chemin(&feuille, ""),
        format!(
            "/api/v1/attendance/students/{}/history",
            ecole.eleves_a[0].id
        ),
        format!("/api/v1/attendance/classes/{}/summary", ecole.classe_a),
    ] {
        let reponse = banc.appeler("GET", &chemin, &comptable, None).await;
        refuse(reponse, StatusCode::FORBIDDEN, "FORBIDDEN");
        let (statut, corps) = banc.appeler("GET", &chemin, &prefet, None).await;
        assert_eq!(statut, StatusCode::OK, "le préfet consulte : {corps}");
    }
    let ouverture = json!({ "class_id": ecole.classe_a, "date": "2026-10-06" });
    let saisie = appel(&ecole.eleves_a, &[]);
    let depot = json!({
        "enrollment_id": ecole.eleves_a[0].inscription, "start_date": "2026-10-05",
        "end_date": "2026-10-05", "reason": "Deuil",
    });
    let traitement = format!("{JUSTIFICATIFS}/{}/review", Uuid::now_v7());
    for (methode, chemin, corps) in [
        ("POST", FEUILLES.to_string(), Some(ouverture)),
        ("PUT", chemin(&feuille, "/records"), Some(saisie)),
        ("POST", chemin(&feuille, "/submit"), None),
        ("POST", chemin(&feuille, "/lock"), None),
        ("POST", JUSTIFICATIFS.to_string(), Some(depot)),
        ("POST", traitement, Some(json!({ "status": "accepted" }))),
    ] {
        let reponse = banc.appeler(methode, &chemin, &prefet, corps).await;
        refuse(reponse, StatusCode::FORBIDDEN, "FORBIDDEN");
    }
    // Un enseignant fait l'appel mais ne décide pas d'une justification.
    let corps = Some(json!({ "status": "accepted" }));
    let chemin = format!("{JUSTIFICATIFS}/{}/review", Uuid::now_v7());
    let reponse = banc
        .appeler("POST", &chemin, &ecole.enseignant, corps)
        .await;
    refuse(reponse, StatusCode::FORBIDDEN, "FORBIDDEN");
    let (statut, _, _) = banc.appeler_brut("GET", FEUILLES, None, None, &[]).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_rien() {
    let (banc, ecole) = banc().await;
    let feuille = appel_valide(&banc, &ecole, "2026-10-05", &[(0, "absent")]).await;
    let demande = justifier(&banc, &ecole.eleves_a[0], "2026-10-05", "2026-10-05").await;
    let (tenant, etranger) = banc.autre_etablissement().await;
    sqlx::query(
        "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
         VALUES (gen_random_uuid(), $1, '2026-2027', DATE '2026-09-07', DATE '2027-07-02', 'active')",
    )
    .bind(tenant)
    .execute(&banc.admin)
    .await
    .expect("année de l'autre établissement");
    let revue = format!(
        "{JUSTIFICATIFS}/{}/review",
        demande["id"].as_str().expect("id")
    );
    let depot = json!({
        "enrollment_id": ecole.eleves_a[1].inscription, "start_date": "2026-10-05",
        "end_date": "2026-10-05", "reason": "Deuil",
    });
    let correction =
        json!({ "records": [ligne(&ecole.eleves_a[0], "present")], "reason": "Essai" });
    for (methode, chemin, corps) in [
        ("GET", chemin(&feuille, ""), None),
        ("PUT", chemin(&feuille, "/records"), Some(correction)),
        ("POST", chemin(&feuille, "/submit"), None),
        ("POST", chemin(&feuille, "/lock"), None),
        (
            "POST",
            FEUILLES.to_string(),
            Some(json!({ "class_id": ecole.classe_a, "date": "2026-10-06" })),
        ),
        (
            "GET",
            format!(
                "/api/v1/attendance/students/{}/history",
                ecole.eleves_a[0].id
            ),
            None,
        ),
        (
            "GET",
            format!("/api/v1/attendance/classes/{}/summary", ecole.classe_a),
            None,
        ),
        ("POST", JUSTIFICATIFS.to_string(), Some(depot)),
        ("POST", revue, Some(json!({ "status": "accepted" }))),
    ] {
        let reponse = banc.appeler(methode, &chemin, &etranger, corps).await;
        refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
    }
    for chemin in [FEUILLES, JUSTIFICATIFS] {
        let (_, liste) = banc.appeler("GET", chemin, &etranger, None).await;
        assert_eq!(liste["total"], 0);
    }
    for (chemin, liste) in [("today", "classes"), ("lessons", "items")] {
        let (_, corps) = banc
            .appeler(
                "GET",
                &format!("/api/v1/attendance/{chemin}"),
                &etranger,
                None,
            )
            .await;
        assert_eq!(corps[liste], json!([]), "{chemin}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_close_n_est_corrigee_que_par_la_direction() {
    let (banc, ecole) = banc().await;
    let feuille = appel_valide(&banc, &ecole, "2026-10-05", &[(0, "absent")]).await;
    sqlx::query("UPDATE academic_periods SET status = 'closed' WHERE tenant_id = $1 AND id = $2")
        .bind(banc.tenant)
        .bind(ecole.periodes[0])
        .execute(&banc.admin)
        .await
        .expect("clôture de la période");
    let corriger = |compte| {
        let mut ligne = ligne(&ecole.eleves_a[0], "present");
        ligne["version"] = json!(1);
        let corps = json!({ "records": [ligne], "reason": "Erreur d'appel" });
        let chemin = chemin(&feuille, "/records");
        let banc = &banc;
        async move { banc.appeler("PUT", &chemin, compte, Some(corps)).await }
    };
    let (_, vue) = banc
        .appeler("GET", &chemin(&feuille, ""), &ecole.enseignant, None)
        .await;
    assert_eq!(vue["editable"], false);
    refuse(
        corriger(&ecole.enseignant).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "ATTENDANCE_PERIOD_CLOSED",
    );
    // Diriger la classe B ne rouvre pas la classe A, où l'on enseigne.
    second_role(&banc, &ecole.enseignant, "PREFET_ETUDES", ecole.classe_b).await;
    refuse(
        corriger(&ecole.enseignant).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "ATTENDANCE_PERIOD_CLOSED",
    );
    let direction = banc.compte("DIRECTEUR").await;
    let (statut, corps) = corriger(&direction).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    // Une année clôturée ne change plus pour personne.
    sqlx::query("UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1")
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("clôture de l'année");
    let reponse = banc
        .appeler(
            "POST",
            FEUILLES,
            &direction,
            Some(json!({ "class_id": ecole.classe_a, "date": "2026-10-06" })),
        )
        .await;
    refuse(
        reponse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "ACADEMIC_YEAR_NOT_ACTIVE",
    );
    let reponse = banc
        .appeler("GET", "/api/v1/attendance/today", &direction, None)
        .await;
    refuse(reponse, StatusCode::CONFLICT, "NO_ACTIVE_YEAR");
}

/// Pièce contrôlée d'un élève, ou de l'école entière.
async fn piece(banc: &Banc, eleve: Option<Uuid>, acces: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO documents
             (id, tenant_id, owner_type, owner_id, category, title, original_filename, mime_type,
              size_bytes, storage_path, checksum_sha256, access_level, status, scan_result,
              scanned_at, uploaded_by)
         VALUES ($1, $2, CASE WHEN $3::uuid IS NULL THEN 'school' ELSE 'student' END, $3, 'other',
                 'Pièce', 'piece.pdf', 'application/pdf', 10, $1::text, repeat('0', 64), $4,
                 'available', 'clean', now(), $5)",
    )
    .bind(id)
    .bind(banc.tenant)
    .bind(eleve)
    .bind(acces)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("pièce");
    id
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_justificatif_ne_cite_qu_une_piece_lisible_par_son_auteur() {
    let (banc, ecole) = banc().await;
    let discipline = banc
        .compte_limite("DIRECTEUR_DISCIPLINES", ecole.classe_a)
        .await;
    let deposer = async |piece: Uuid| {
        let depot = json!({
            "enrollment_id": ecole.eleves_a[0].inscription, "start_date": "2026-10-05",
            "end_date": "2026-10-05", "reason": "Certificat remis", "document_id": piece,
        });
        banc.appeler("POST", JUSTIFICATIFS, &discipline, Some(depot))
            .await
    };
    // Une pièce d'un élève d'une autre classe reste hors de sa portée.
    let (statut, refus) = deposer(piece(&banc, Some(ecole.eleves_b[0].id), "staff").await).await;
    assert_eq!(
        (statut, &refus["details"]),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!(["document_id : ce document est introuvable."])
        ),
        "{refus}"
    );
    let (statut, corps) = deposer(piece(&banc, Some(ecole.eleves_a[0].id), "staff").await).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}

/// UX-ATT-04, PRD § 9.2 : le surveillant traite les justificatifs des classes qu'on lui a
/// confiées, et ceux-là seulement.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_surveillant_traite_les_justificatifs_de_ses_classes_seulement() {
    let (banc, ecole) = banc().await;
    let deposer = async |inscription: Uuid| {
        let depot = json!({
            "enrollment_id": inscription, "start_date": "2026-10-05",
            "end_date": "2026-10-05", "reason": "Certificat remis",
        });
        let (statut, corps) = banc
            .appeler("POST", JUSTIFICATIFS, &banc.directeur, Some(depot))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps
    };
    let sien = deposer(ecole.eleves_a[0].inscription).await;
    let autre = deposer(ecole.eleves_b[0].inscription).await;
    let surveillant = banc.compte_limite("SURVEILLANT", ecole.classe_a).await;
    let (statut, liste) = banc.appeler("GET", JUSTIFICATIFS, &surveillant, None).await;
    assert_eq!(statut, StatusCode::OK, "{liste}");
    assert_eq!(liste["total"], 1, "{liste}");
    assert_eq!(liste["items"][0]["id"], sien["id"]);
    let accepter = async |justificatif: &Value| {
        let chemin = format!(
            "{JUSTIFICATIFS}/{}/review",
            justificatif["id"].as_str().expect("id")
        );
        let corps = json!({ "status": "accepted" });
        banc.appeler("POST", &chemin, &surveillant, Some(corps))
            .await
    };
    let (statut, corps) = accepter(&autre).await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "{corps}");
    let (statut, corps) = accepter(&sien).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "accepted");
}
