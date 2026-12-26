//! Synchronisation hors ligne : envoi, conflits, rejeux, tirage incrémental.
//! `DATABASE_URL=… cargo test -p module-sync -- --include-ignored`

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use kernel::{TenantId, UserId};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole, EleveTest};
use uuid::Uuid;

const ENVOI: &str = "/api/v1/sync/push";
const FLUX: [&str; 7] = [
    "classes",
    "students",
    "evaluations",
    "sessions",
    "attendance",
    "marks",
    "deleted",
];

async fn banc() -> (Banc, Ecole) {
    let routes = module_sync::routes().merge(module_attendance::routes());
    let banc = Banc::nouveau(routes).await;
    let ecole = banc.ecole().await;
    (banc, ecole)
}

fn mutation(type_mutation: &str, base: Option<i64>, charge: Value) -> Value {
    json!({
        "client_mutation_id": Uuid::new_v4(), "type": type_mutation, "base_version": base,
        "recorded_at": "2026-10-05T06:45:00Z", "payload": charge,
    })
}

fn presence(classe: Uuid, eleve: &EleveTest, statut: &str, base: Option<i64>) -> Value {
    mutation(
        "attendance.record",
        base,
        json!({
            "class_id": classe, "date": "2026-10-05", "session_type": "daily",
            "enrollment_id": eleve.inscription, "status": statut,
        }),
    )
}

async fn envoyer(banc: &Banc, compte: &Compte, mutations: &[Value]) -> Vec<Value> {
    let (statut, corps) = banc
        .appeler(
            "POST",
            ENVOI,
            compte,
            Some(json!({ "mutations": mutations })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let resultats = corps["results"].as_array().expect("résultats").clone();
    assert_eq!(resultats.len(), mutations.len(), "un résultat par saisie");
    for (resultat, mutation) in resultats.iter().zip(mutations) {
        assert_eq!(
            resultat["client_mutation_id"], mutation["client_mutation_id"],
            "même ordre"
        );
    }
    resultats
}

fn issue(resultat: &Value) -> (&str, Option<i64>, Option<&str>) {
    (
        resultat["status"].as_str().expect("statut"),
        resultat["version"].as_i64(),
        resultat["code"].as_str(),
    )
}

/// `(statut, version)` enregistrés pour un élève.
async fn en_base(banc: &Banc, eleve: &EleveTest) -> Vec<(String, i64)> {
    sqlx::query_as(
        "SELECT status, version FROM attendance_records
         WHERE tenant_id = $1 AND enrollment_id = $2 ORDER BY created_at",
    )
    .bind(banc.tenant)
    .bind(eleve.inscription)
    .fetch_all(&banc.admin)
    .await
    .expect("présences")
}

async fn executer(banc: &Banc, sql: &'static str, id: Uuid) {
    let lignes = sqlx::query(sql)
        .bind(banc.tenant)
        .bind(id)
        .execute(&banc.admin)
        .await
        .unwrap_or_else(|erreur| panic!("{erreur} — {sql}"))
        .rows_affected();
    assert!(lignes > 0, "aucune ligne touchée : {sql}");
}

/// Évaluation ouverte sur 20 points dans un cours de la classe A.
async fn evaluation(banc: &Banc, ecole: &Ecole, cours: Uuid) -> Uuid {
    let (categorie, evaluation) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO evaluation_categories (id, tenant_id, academic_year_id, code, name, kind)
         VALUES ($1, $2, $3, $4, 'Travaux journaliers', 'continuous')",
    )
    .bind(categorie)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(&categorie.simple().to_string()[20..])
    .execute(&banc.admin)
    .await
    .expect("catégorie");
    sqlx::query(
        "INSERT INTO evaluations
             (id, tenant_id, academic_year_id, class_subject_id, period_id, category_id, title,
              evaluation_date, max_score, status, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, 'Interrogation 1', DATE '2026-10-02', 20, 'open', $7)",
    )
    .bind(evaluation)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(cours)
    .bind(ecole.periodes[0])
    .bind(categorie)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("évaluation");
    evaluation
}

/// Confie un cours de plus à l'enseignant de la classe A.
async fn affecter(banc: &Banc, ecole: &Ecole, cours: Uuid) -> Uuid {
    let affectation = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO teaching_assignments
             (id, tenant_id, academic_year_id, class_subject_id, teacher_id, created_by, start_date)
         VALUES ($1, $2, $3, $4, $5, $6, DATE '2026-09-07')",
    )
    .bind(affectation)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(cours)
    .bind(ecole.enseignant_id)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("affectation");
    affectation
}

/// Supprime une évaluation sans note et la trace, comme le module Évaluations.
async fn supprimer(banc: &Banc, ecole: &Ecole, evaluation: Uuid) {
    let cours: Uuid = sqlx::query_scalar("SELECT class_subject_id FROM evaluations WHERE id = $1")
        .bind(evaluation)
        .fetch_one(&banc.admin)
        .await
        .expect("cours de l'évaluation");
    executer(
        banc,
        "DELETE FROM evaluations WHERE tenant_id = $1 AND id = $2",
        evaluation,
    )
    .await;
    sqlx::query(
        "INSERT INTO audit_events
             (id, tenant_id, actor_user_id, action, resource_type, resource_id, before_data)
         VALUES (gen_random_uuid(), $1, $2, 'evaluation.deleted', 'evaluation', $3, $4)",
    )
    .bind(banc.tenant)
    .bind(ecole.enseignant.user_id)
    .bind(evaluation)
    .bind(json!({ "class_subject_id": cours }))
    .execute(&banc.admin)
    .await
    .expect("trace de suppression");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_appel_fait_hors_ligne_est_ecrit_une_seule_fois() {
    let (banc, ecole) = banc().await;
    let lot: Vec<Value> = ecole
        .eleves_a
        .iter()
        .zip(["present", "absent", "late", "present"])
        .map(|(eleve, statut)| presence(ecole.classe_a, eleve, statut, None))
        .collect();
    let premiers = envoyer(&banc, &ecole.enseignant, &lot).await;
    assert!(
        premiers
            .iter()
            .all(|r| issue(r) == ("applied", Some(1), None)),
        "{premiers:?}"
    );
    // Réponse perdue : l'appareil renvoie tout le lot, à l'identique.
    let rejeu = envoyer(&banc, &ecole.enseignant, &lot).await;
    assert!(
        rejeu
            .iter()
            .all(|r| issue(r) == ("duplicate", Some(1), None)),
        "{rejeu:?}"
    );

    let feuilles: i64 =
        sqlx::query_scalar("SELECT count(*) FROM attendance_sessions WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_one(&banc.admin)
            .await
            .expect("feuilles");
    assert_eq!(feuilles, 1);
    assert_eq!(
        en_base(&banc, &ecole.eleves_a[1]).await,
        [("absent".to_string(), 1)]
    );
    assert_eq!(
        banc.audits("attendance.recorded").await,
        4,
        "un audit par saisie écrite"
    );
    let (saisie_le, recue_le): (
        chrono::DateTime<chrono::Utc>,
        Option<chrono::DateTime<chrono::Utc>>,
    ) = sqlx::query_as(
        "SELECT recorded_at, synced_at FROM attendance_records
             WHERE tenant_id = $1 AND enrollment_id = $2",
    )
    .bind(banc.tenant)
    .bind(ecole.eleves_a[0].inscription)
    .fetch_one(&banc.admin)
    .await
    .expect("horodatages");
    assert!(
        recue_le.is_some_and(|recue| recue > saisie_le),
        "heures de l'appareil et du serveur"
    );
    assert_eq!(saisie_le.to_rfc3339(), "2026-10-05T06:45:00+00:00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_rejeu_tardif_rend_sa_version_meme_si_la_valeur_a_change() {
    let (banc, ecole) = banc().await;
    let eleve = &ecole.eleves_a[0];
    let premiere = presence(ecole.classe_a, eleve, "absent", None);
    let seconde = presence(ecole.classe_a, eleve, "present", Some(1));
    // Les deux saisies de la même cible, dans l'ordre, au sein d'un même lot.
    let resultats = envoyer(
        &banc,
        &ecole.enseignant,
        &[premiere.clone(), seconde.clone()],
    )
    .await;
    assert_eq!(issue(&resultats[0]), ("applied", Some(1), None));
    assert_eq!(issue(&resultats[1]), ("applied", Some(2), None));
    let rejeu = envoyer(
        &banc,
        &ecole.enseignant,
        &[premiere.clone(), seconde, premiere],
    )
    .await;
    let versions: Vec<_> = rejeu.iter().map(issue).collect();
    assert_eq!(
        versions,
        [
            ("duplicate", Some(1), None),
            ("duplicate", Some(2), None),
            ("duplicate", Some(1), None)
        ]
    );
    assert_eq!(en_base(&banc, eleve).await, [("present".to_string(), 2)]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_envois_simultanes_du_meme_lot_n_ecrivent_qu_une_fois() {
    let (banc, ecole) = banc().await;
    let lot: Vec<Value> = ecole
        .eleves_a
        .iter()
        .map(|e| presence(ecole.classe_a, e, "present", None))
        .collect();
    let (a, b) = tokio::join!(
        envoyer(&banc, &ecole.enseignant, &lot),
        envoyer(&banc, &ecole.enseignant, &lot),
    );
    for (premier, second) in a.iter().zip(&b) {
        let issues = BTreeSet::from([issue(premier).0, issue(second).0]);
        assert_eq!(issues, BTreeSet::from(["applied", "duplicate"]));
        assert_eq!((issue(premier).1, issue(second).1), (Some(1), Some(1)));
    }
    assert_eq!(banc.audits("attendance.recorded").await, 4);
    assert_eq!(banc.audits("attendance.session_opened").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_enseignants_qui_ouvrent_la_meme_feuille_ne_s_ecrasent_pas() {
    let (banc, ecole) = banc().await;
    // Une feuille neuve par jour : la course se joue à chaque création.
    for jour in 5..=9 {
        let lot = |statut: &str| -> Vec<Value> {
            ecole
                .eleves_a
                .iter()
                .map(|eleve| {
                    let mut saisie = presence(ecole.classe_a, eleve, statut, None);
                    saisie["payload"]["date"] = json!(format!("2026-10-0{jour}"));
                    saisie
                })
                .collect()
        };
        let (a, b) = (lot("present"), lot("absent"));
        let (premier, second) = tokio::join!(
            envoyer(&banc, &ecole.enseignant, &a),
            envoyer(&banc, &ecole.enseignant_b, &b),
        );
        for (un, autre) in premier.iter().zip(&second) {
            let issues = BTreeSet::from([issue(un).0, issue(autre).0]);
            assert_eq!(
                issues,
                BTreeSet::from(["applied", "conflict"]),
                "{un} {autre}"
            );
        }
    }
    let versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM attendance_records WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_all(&banc.admin)
            .await
            .expect("versions");
    assert_eq!(versions, vec![1; 20], "aucune valeur n'a été remplacée");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_identifiant_de_saisie_ne_sert_qu_a_une_saisie() {
    let (banc, ecole) = banc().await;
    let premiere = presence(ecole.classe_a, &ecole.eleves_a[0], "absent", None);
    envoyer(&banc, &ecole.enseignant, std::slice::from_ref(&premiere)).await;
    let mut autre = presence(ecole.classe_a, &ecole.eleves_a[1], "absent", None);
    autre["client_mutation_id"] = premiere["client_mutation_id"].clone();
    let resultat = envoyer(&banc, &ecole.enseignant, &[autre]).await;
    assert_eq!(
        issue(&resultat[0]),
        ("rejected", None, Some("MUTATION_ID_REUSED"))
    );
    assert!(en_base(&banc, &ecole.eleves_a[1]).await.is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_conflit_montre_la_valeur_du_serveur_puis_se_tranche() {
    let (banc, ecole) = banc().await;
    let eleve = &ecole.eleves_a[0];
    envoyer(
        &banc,
        &ecole.enseignant_b,
        &[presence(ecole.classe_a, eleve, "late", None)],
    )
    .await;

    // Même valeur, saisie sans connaître celle du serveur : rien à arbitrer.
    let identique = envoyer(
        &banc,
        &ecole.enseignant,
        &[presence(ecole.classe_a, eleve, "late", None)],
    )
    .await;
    assert_eq!(issue(&identique[0]), ("duplicate", Some(1), None));

    let divergente = presence(ecole.classe_a, eleve, "absent", None);
    let conflit = envoyer(&banc, &ecole.enseignant, std::slice::from_ref(&divergente)).await;
    assert_eq!(
        issue(&conflit[0]),
        ("conflict", Some(1), Some("VERSION_CONFLICT"))
    );
    let serveur = &conflit[0]["server"];
    assert_eq!(
        (&serveur["status"], &serveur["version"]),
        (&json!("late"), &json!(1))
    );
    assert_eq!(serveur["updated_by"]["label"], "Henri Ngoy");
    assert!(serveur["updated_at"].is_string());
    assert_eq!(
        en_base(&banc, eleve).await,
        [("late".to_string(), 1)],
        "rien n'est écrasé"
    );
    assert_eq!(
        banc.audits("sync.conflict_resolved").await,
        0,
        "le conflit reste à trancher"
    );

    // L'enseignant impose sa valeur : même saisie, fondée sur la version du serveur.
    let mut tranchee = divergente;
    tranchee["base_version"] = json!(1);
    let resultat = envoyer(&banc, &ecole.enseignant, &[tranchee]).await;
    assert_eq!(issue(&resultat[0]), ("applied", Some(2), None));
    let (avant, apres): (Value, Value) = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'sync.conflict_resolved'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("décision tracée");
    assert_eq!(
        (&avant["status"], &apres["decision"]),
        (&json!("late"), &json!("client"))
    );
    assert_eq!(apres["value"]["status"], "absent");

    // Une saisie ordinaire ensuite n'est plus une résolution.
    envoyer(
        &banc,
        &ecole.enseignant,
        &[presence(ecole.classe_a, eleve, "present", Some(2))],
    )
    .await;
    assert_eq!(banc.audits("sync.conflict_resolved").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_refusee_n_empeche_pas_les_autres() {
    let (banc, ecole) = banc().await;
    let [a, b, c, d] = [0, 1, 2, 3].map(|rang| &ecole.eleves_a[rang]);
    let mut future = presence(ecole.classe_a, b, "present", None);
    future["payload"]["date"] = json!("2099-01-01");
    let mut minutes = presence(ecole.classe_a, c, "present", None);
    minutes["payload"]["minutes_late"] = json!(5);
    let lot = [
        presence(ecole.classe_a, a, "present", None),
        presence(ecole.classe_b, &ecole.eleves_b[0], "present", None),
        future,
        mutation("payment.record", None, json!({ "amount": 5 })),
        json!({ "client_mutation_id": Uuid::new_v4(), "type": "attendance.record" }),
        minutes,
        presence(ecole.classe_a, &ecole.eleves_b[0], "present", None),
        mutation(
            "attendance.record",
            None,
            json!({ "class_id": ecole.classe_a }),
        ),
        presence(ecole.classe_a, d, "absent", None),
    ];
    let resultats = envoyer(&banc, &ecole.enseignant, &lot).await;
    let codes: Vec<_> = resultats.iter().map(|r| (issue(r).0, issue(r).2)).collect();
    assert_eq!(
        codes,
        [
            ("applied", None),
            ("rejected", Some("NOT_FOUND")),
            ("rejected", Some("ATTENDANCE_DATE_FUTURE")),
            ("rejected", Some("UNKNOWN_MUTATION")),
            ("rejected", Some("VALIDATION_ERROR")),
            ("rejected", Some("VALIDATION_ERROR")),
            ("rejected", Some("ENROLLMENT_NOT_IN_CLASS")),
            ("rejected", Some("VALIDATION_ERROR")),
            ("applied", None),
        ]
    );
    assert!(
        resultats[5]["message"]
            .as_str()
            .is_some_and(|m| m.contains("réservé aux retards"))
    );
    assert_eq!(en_base(&banc, a).await.len(), 1);
    assert_eq!(en_base(&banc, d).await.len(), 1);
    assert!(en_base(&banc, &ecole.eleves_b[0]).await.is_empty());

    let trop: Vec<Value> = (0..101)
        .map(|_| presence(ecole.classe_a, a, "present", None))
        .collect();
    let (statut, corps) = banc
        .appeler(
            "POST",
            ENVOI,
            &ecole.enseignant,
            Some(json!({ "mutations": trop })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("SYNC_BATCH_TOO_LARGE")
        )
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_verrou_du_serveur_prime_sur_la_saisie_hors_ligne() {
    let (banc, ecole) = banc().await;
    let lot: Vec<Value> = ecole
        .eleves_a
        .iter()
        .map(|e| presence(ecole.classe_a, e, "present", None))
        .collect();
    envoyer(&banc, &ecole.enseignant, &lot).await;
    let (_, feuille) = banc
        .appeler(
            "POST",
            "/api/v1/attendance/sessions",
            &ecole.enseignant,
            Some(json!({ "class_id": ecole.classe_a, "date": "2026-10-05" })),
        )
        .await;
    let chemin = format!(
        "/api/v1/attendance/sessions/{}",
        feuille["id"].as_str().expect("id")
    );
    let (statut, _) = banc
        .appeler("POST", &format!("{chemin}/submit"), &ecole.enseignant, None)
        .await;
    assert_eq!(statut, StatusCode::OK);

    // Validée, elle se corrige encore depuis l'appareil, et la correction est tracée.
    let eleve = &ecole.eleves_a[0];
    let correction = presence(ecole.classe_a, eleve, "absent", Some(1));
    let resultat = envoyer(&banc, &ecole.enseignant, &[correction]).await;
    assert_eq!(issue(&resultat[0]), ("applied", Some(2), None));
    assert_eq!(banc.audits("attendance.corrected").await, 1);

    banc.appeler("POST", &format!("{chemin}/lock"), &banc.directeur, None)
        .await;
    let tardives = [
        presence(ecole.classe_a, eleve, "late", Some(2)),
        presence(ecole.classe_a, &ecole.eleves_a[1], "present", None),
    ];
    let resultats = envoyer(&banc, &ecole.enseignant, &tardives).await;
    assert_eq!(
        issue(&resultats[0]),
        ("rejected", None, Some("ATTENDANCE_SESSION_LOCKED"))
    );
    assert_eq!(
        issue(&resultats[1]),
        ("duplicate", Some(1), None),
        "déjà à cette valeur"
    );
    assert_eq!(en_base(&banc, eleve).await, [("absent".to_string(), 2)]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_droits_sont_relus_a_chaque_envoi() {
    let (banc, ecole) = banc().await;
    let saisie = presence(ecole.classe_a, &ecole.eleves_a[0], "present", None);
    for compte in [&ecole.parent, &banc.compte("COMPTABLE").await] {
        let resultat = envoyer(&banc, compte, std::slice::from_ref(&saisie)).await;
        assert_eq!(issue(&resultat[0]), ("rejected", None, Some("FORBIDDEN")));
    }
    // Rôle retiré entre la saisie et l'envoi.
    executer(
        &banc,
        "DELETE FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
        ecole.enseignant.membership_id,
    )
    .await;
    let resultat = envoyer(&banc, &ecole.enseignant, &[saisie]).await;
    assert_eq!(issue(&resultat[0]), ("rejected", None, Some("FORBIDDEN")));
    assert!(en_base(&banc, &ecole.eleves_a[0]).await.is_empty());
    let (statut, _, _) = banc
        .appeler_brut("POST", ENVOI, None, Some(json!({ "mutations": [] })), &[])
        .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
}

/// FR-TCH-008 : hors ligne non plus, on ne fait pas l'appel du cours d'un collègue.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_appel_du_cours_d_un_collegue_est_refuse_sans_rien_ecrire() {
    let (banc, ecole) = banc().await;
    let creneau = Uuid::now_v7();
    sqlx::query(
        "WITH heure AS (
             INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
             VALUES ($1, $2, 1, '07:30', '08:20', '1re heure') RETURNING id
         ), emploi AS (
             INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, status, created_by)
             VALUES (gen_random_uuid(), $2, $3, $4, 'published', $5) RETURNING id
         )
         INSERT INTO timetable_entries
             (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
         SELECT gen_random_uuid(), $2, emploi.id, $6, $7, heure.id FROM emploi, heure",
    )
    .bind(creneau)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.classe_a)
    .bind(banc.directeur.user_id)
    .bind(ecole.cours_a[2])
    .bind(ecole.enseignant_b_id)
    .execute(&banc.admin)
    .await
    .expect("cours d'informatique");
    let eleve = &ecole.eleves_a[0];
    let saisie = || {
        let mut saisie = presence(ecole.classe_a, eleve, "absent", None);
        saisie["payload"]["session_type"] = json!("course");
        saisie["payload"]["slot_id"] = json!(creneau);
        saisie
    };
    let feuilles = async || -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM attendance_sessions WHERE tenant_id = $1")
            .bind(banc.tenant)
            .fetch_one(&banc.admin)
            .await
            .expect("feuilles")
    };

    let resultat = envoyer(&banc, &ecole.enseignant, &[saisie()]).await;
    assert_eq!(issue(&resultat[0]), ("rejected", None, Some("FORBIDDEN")));
    assert_eq!(
        resultat[0]["message"],
        "Ce cours ne vous est pas affecté : vous pouvez lire son appel, pas le faire."
    );
    assert_eq!(feuilles().await, 0, "pas même une feuille vide");

    // Son enseignant et la surveillance se retrouvent sur la même feuille.
    let surveillant = banc.compte("SURVEILLANT").await;
    for (compte, statut) in [
        (&ecole.enseignant_b, "applied"),
        (&surveillant, "duplicate"),
    ] {
        let resultat = envoyer(&banc, compte, &[saisie()]).await;
        assert_eq!(issue(&resultat[0]), (statut, Some(1), None));
    }
    assert_eq!(feuilles().await, 1);
    // Une fois la feuille ouverte, le refus reste le même.
    let resultat = envoyer(&banc, &ecole.enseignant, &[saisie()]).await;
    assert_eq!(issue(&resultat[0]), ("rejected", None, Some("FORBIDDEN")));
    assert_eq!(en_base(&banc, eleve).await, [("absent".to_string(), 1)]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_notes_et_les_presences_partagent_le_meme_lot() {
    let (banc, ecole) = banc().await;
    let evaluation = evaluation(&banc, &ecole, ecole.cours_a[0]).await;
    let note = |score: &str, base| {
        mutation(
            "mark.record",
            base,
            json!({
                "evaluation_id": evaluation, "enrollment_id": ecole.eleves_a[0].inscription,
                "score": score, "is_absent": false,
            }),
        )
    };
    let premiere = note("14.5", None);
    let lot = [
        premiere.clone(),
        presence(ecole.classe_a, &ecole.eleves_a[0], "present", None),
        note("25", None),
    ];
    let resultats = envoyer(&banc, &ecole.enseignant, &lot).await;
    assert_eq!(
        issue(&resultats[0]),
        ("applied", Some(1), None),
        "{}",
        resultats[0]
    );
    assert_eq!(issue(&resultats[1]), ("applied", Some(1), None));
    assert_eq!(issue(&resultats[2]).0, "rejected", "{}", resultats[2]);
    let rejeu = envoyer(&banc, &ecole.enseignant, &[premiere]).await;
    assert_eq!(issue(&rejeu[0]), ("duplicate", Some(1), None));

    // Conflit de note, tranché en gardant la valeur du serveur.
    let conflit = envoyer(&banc, &ecole.enseignant, &[note("9", None)]).await;
    assert_eq!(issue(&conflit[0]).0, "conflict", "{}", conflit[0]);
    assert_eq!(conflit[0]["server"]["version"], 1);
    envoyer(&banc, &ecole.enseignant, &[note("14.5", Some(1))]).await;
    let decision: Value = sqlx::query_scalar(
        "SELECT after_data FROM audit_events
         WHERE tenant_id = $1 AND action = 'sync.conflict_resolved'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("décision tracée");
    assert_eq!(decision["decision"], "server");
}

/// Ce qu'un appareil a reçu, tirage après tirage.
#[derive(Default)]
struct Recu {
    lignes: BTreeMap<&'static str, Vec<Value>>,
    curseur: Option<String>,
    revoque: bool,
    pages: usize,
}

impl Recu {
    fn flux(&self, nom: &str) -> &[Value] {
        self.lignes.get(nom).map_or(&[], Vec::as_slice)
    }

    fn cles(&self, nom: &str, champ: &str) -> Vec<String> {
        self.flux(nom)
            .iter()
            .map(|ligne| ligne[champ].as_str().expect("clé").to_string())
            .collect()
    }
}

async fn page(banc: &Banc, compte: &Compte, curseur: Option<&str>, taille: i64) -> Value {
    let suite = curseur
        .map(|curseur| format!("&cursor={curseur}"))
        .unwrap_or_default();
    let (statut, corps) = banc
        .appeler(
            "GET",
            &format!("/api/v1/sync/pull?page_size={taille}{suite}"),
            compte,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

/// Tire comme un appareil, page après page, jusqu'à recevoir ce qui est
/// attendu : une écriture n'est livrée qu'une fois close toute transaction plus
/// ancienne, y compris celles des tests voisins.
async fn tirer(
    banc: &Banc,
    compte: &Compte,
    curseur: Option<&str>,
    taille: i64,
    pret: impl Fn(&Recu) -> bool,
) -> Recu {
    let mut recu = Recu {
        curseur: curseur.map(str::to_string),
        ..Recu::default()
    };
    let limite = Instant::now() + Duration::from_secs(20);
    loop {
        let corps = page(banc, compte, recu.curseur.as_deref(), taille).await;
        let mut total = 0;
        for nom in FLUX {
            let lignes = corps[nom]
                .as_array()
                .unwrap_or_else(|| panic!("flux {nom} : {corps}"));
            total += lignes.len();
            recu.lignes
                .entry(nom)
                .or_default()
                .extend(lignes.iter().cloned());
        }
        assert!(
            total <= usize::try_from(taille).expect("taille"),
            "page bornée"
        );
        recu.pages += 1;
        recu.curseur = corps["cursor"].as_str().map(str::to_string);
        if corps["revoked"] == true {
            assert_eq!(total, 0, "une révocation ne livre rien");
            recu.revoque = true;
            return recu;
        }
        if corps["has_more"] == true {
            continue;
        }
        if pret(&recu) {
            return recu;
        }
        assert!(
            Instant::now() < limite,
            "données jamais livrées : {:?}",
            recu.lignes
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn uniques(cles: &[String]) -> usize {
    cles.iter().collect::<BTreeSet<_>>().len()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_premier_tirage_livre_tout_le_perimetre_et_rien_d_autre() {
    let (banc, ecole) = banc().await;
    let maths = evaluation(&banc, &ecole, ecole.cours_a[0]).await;
    let informatique = evaluation(&banc, &ecole, ecole.cours_a[2]).await;
    envoyer(
        &banc,
        &banc.directeur,
        &[presence(ecole.classe_a, &ecole.eleves_a[0], "late", None)],
    )
    .await;
    envoyer(
        &banc,
        &banc.directeur,
        &[presence(ecole.classe_b, &ecole.eleves_b[0], "absent", None)],
    )
    .await;
    for (evaluation, score) in [(maths, "12"), (informatique, "15")] {
        let note = json!({
            "evaluation_id": evaluation, "enrollment_id": ecole.eleves_a[0].inscription,
            "score": score, "is_absent": false,
        });
        let resultat = envoyer(
            &banc,
            &banc.directeur,
            &[mutation("mark.record", None, note)],
        )
        .await;
        assert_eq!(issue(&resultat[0]).0, "applied", "{}", resultat[0]);
    }

    let recu = tirer(&banc, &ecole.enseignant, None, 500, |recu| {
        recu.flux("marks").len() == 1 && recu.flux("attendance").len() == 1
    })
    .await;
    assert_eq!(recu.cles("classes", "id"), [ecole.classe_a.to_string()]);
    let cours: Vec<&str> = recu.flux("classes")[0]["courses"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|cours| cours["subject"]["name"].as_str().expect("matière"))
        .collect();
    assert_eq!(
        cours,
        ["Français", "Mathématiques"],
        "ses cours, pas l'informatique"
    );
    assert_eq!(recu.flux("students").len(), 4);
    assert!(
        recu.flux("students")
            .iter()
            .all(|eleve| eleve["active"] == true)
    );
    assert_eq!(recu.cles("evaluations", "id"), [maths.to_string()]);
    assert_eq!(recu.flux("evaluations")[0]["max_score"], "20.00");
    let presence = &recu.flux("attendance")[0];
    assert_eq!(
        (&presence["status"], &presence["date"]),
        (&json!("late"), &json!("2026-10-05"))
    );
    assert_eq!(presence["class_id"], json!(ecole.classe_a));
    assert_eq!(recu.flux("sessions")[0]["status"], "open");
    assert_eq!(recu.flux("marks")[0]["score"], "12.00");

    // Le titulaire de B voit les deux classes, mais pas les notes de maths de A.
    let recu = tirer(&banc, &ecole.enseignant_b, None, 500, |recu| {
        recu.flux("attendance").len() == 2 && recu.flux("marks").len() == 1
    })
    .await;
    assert_eq!(recu.flux("classes").len(), 2);
    assert_eq!(recu.cles("evaluations", "id"), [informatique.to_string()]);

    // Un parent n'a pas de classe ; un compte sans droit scolaire est refusé.
    let corps = page(&banc, &ecole.parent, None, 500).await;
    assert!(FLUX.iter().all(|flux| corps[*flux] == json!([])), "{corps}");
    let comptable = banc.compte("COMPTABLE").await;
    let (statut, _) = banc
        .appeler("GET", "/api/v1/sync/pull", &comptable, None)
        .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn des_lignes_au_meme_horodatage_ne_sont_ni_perdues_ni_repetees() {
    let (banc, ecole) = banc().await;
    // Trois semaines d'appels, soit soixante statuts écrits au même instant.
    sqlx::query(
        "WITH jours AS (
             INSERT INTO attendance_sessions
                 (id, tenant_id, academic_year_id, class_id, session_date, taken_by, updated_at)
             SELECT gen_random_uuid(), $1, $2, $3, DATE '2026-10-05' + n, $4,
                    TIMESTAMPTZ '2026-11-02 08:00:00.123456+00'
             FROM generate_series(0, 14) n RETURNING id)
         INSERT INTO attendance_records
             (id, tenant_id, session_id, enrollment_id, status, recorded_by, updated_at)
         SELECT gen_random_uuid(), $1, j.id, e.id, 'present', $4,
                TIMESTAMPTZ '2026-11-02 08:00:00.123456+00'
         FROM jours j CROSS JOIN enrollments e WHERE e.tenant_id = $1 AND e.class_id = $3",
    )
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.classe_a)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("appels");
    // Les élèves viennent d'être créés : ils n'arrivent qu'une fois l'horizon passé.
    let recu = tirer(&banc, &ecole.enseignant, None, 7, |recu| {
        recu.flux("attendance").len() >= 60 && recu.flux("students").len() >= 4
    })
    .await;
    assert!(recu.pages > 10, "{} pages", recu.pages);
    let cles: Vec<String> = recu
        .flux("attendance")
        .iter()
        .map(|ligne| format!("{}/{}", ligne["session_id"], ligne["enrollment_id"]))
        .collect();
    assert_eq!((cles.len(), uniques(&cles)), (60, 60));
    let seances = recu.cles("sessions", "id");
    assert_eq!((seances.len(), uniques(&seances)), (15, 15));
    assert_eq!(recu.flux("students").len(), 4);

    // Rien n'a changé : le tirage suivant est vide.
    let suivant = tirer(&banc, &ecole.enseignant, recu.curseur.as_deref(), 7, |_| {
        true
    })
    .await;
    assert!(
        suivant.lignes.values().all(Vec::is_empty),
        "{:?}",
        suivant.lignes
    );
    // Une seule correction : une seule ligne.
    let corrigee = presence(ecole.classe_a, &ecole.eleves_a[0], "late", Some(1));
    envoyer(&banc, &ecole.enseignant, &[corrigee]).await;
    let suivant = tirer(
        &banc,
        &ecole.enseignant,
        suivant.curseur.as_deref(),
        7,
        |recu| !recu.flux("attendance").is_empty(),
    )
    .await;
    assert_eq!(suivant.flux("attendance").len(), 1);
    assert_eq!(suivant.flux("attendance")[0]["status"], "late");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_transaction_lente_ne_fait_perdre_aucune_ligne() {
    let (banc, ecole) = banc().await;
    let (tenant, auteur) = (
        TenantId::from_uuid(banc.tenant),
        UserId::from_uuid(banc.directeur.user_id),
    );
    envoyer(
        &banc,
        &ecole.enseignant,
        &[presence(
            ecole.classe_a,
            &ecole.eleves_a[0],
            "present",
            None,
        )],
    )
    .await;
    let depart = tirer(&banc, &ecole.enseignant, None, 500, |r| {
        !r.flux("attendance").is_empty()
    })
    .await;

    // La correction commence, puis un autre élève est appelé et validé avant elle.
    let mut lente = banc
        .etat
        .tenant_db
        .begin(tenant, Some(auteur))
        .await
        .expect("transaction");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let rapide = presence(ecole.classe_b, &ecole.eleves_b[0], "present", None);
    envoyer(&banc, &banc.directeur, &[rapide]).await;
    let rapide = presence(ecole.classe_a, &ecole.eleves_a[1], "absent", None);
    let ecrite = envoyer(&banc, &ecole.enseignant, &[rapide]).await;
    assert_eq!(issue(&ecrite[0]).0, "applied");
    sqlx::query(
        "UPDATE attendance_records SET status = 'late', version = version + 1, updated_at = now()
         WHERE tenant_id = $1 AND enrollment_id = $2",
    )
    .bind(banc.tenant)
    .bind(ecole.eleves_a[0].inscription)
    .execute(&mut *lente)
    .await
    .expect("correction lente");
    // Tirage pendant que la correction n'est pas encore validée.
    let pendant = page(&banc, &ecole.enseignant, depart.curseur.as_deref(), 500).await;
    assert_eq!(
        pendant["attendance"],
        json!([]),
        "l'écriture plus récente attend aussi"
    );
    lente.commit().await.expect("validation");

    let apres = tirer(
        &banc,
        &ecole.enseignant,
        pendant["cursor"].as_str(),
        500,
        |recu| recu.flux("attendance").len() == 2,
    )
    .await;
    let statuts: BTreeSet<String> = apres.cles("attendance", "status").into_iter().collect();
    assert_eq!(
        statuts,
        BTreeSet::from(["absent".to_string(), "late".to_string()])
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_acces_retire_fait_purger_et_un_acces_ajoute_relivre_tout() {
    let (banc, ecole) = banc().await;
    let complet = |attendu: usize| move |recu: &Recu| recu.flux("students").len() == attendu;
    let recu = tirer(&banc, &ecole.enseignant, None, 500, complet(4)).await;

    // Un cours de plus, dans l'autre classe : ses données anciennes sont livrées.
    let affectation = affecter(&banc, &ecole, ecole.cours_b[0]).await;
    let etendu = tirer(
        &banc,
        &ecole.enseignant,
        recu.curseur.as_deref(),
        500,
        complet(6),
    )
    .await;
    assert!(!etendu.revoque, "un ajout n'efface rien");
    assert_eq!(etendu.flux("classes").len(), 2);

    executer(
        &banc,
        "UPDATE teaching_assignments SET status = 'ended', end_date = DATE '2026-10-01'
         WHERE tenant_id = $1 AND id = $2",
        affectation,
    )
    .await;
    let retire = page(&banc, &ecole.enseignant, etendu.curseur.as_deref(), 500).await;
    assert_eq!(
        (&retire["revoked"], &retire["cursor"], &retire["has_more"]),
        (&json!(true), &Value::Null, &json!(true)),
        "purge, puis reprise sans curseur"
    );
    let repris = tirer(&banc, &ecole.enseignant, None, 500, complet(4)).await;
    assert_eq!(repris.cles("classes", "id"), [ecole.classe_a.to_string()]);

    // Plus aucun rôle : purge, sans reprise possible.
    executer(
        &banc,
        "DELETE FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
        ecole.enseignant.membership_id,
    )
    .await;
    let fin = page(&banc, &ecole.enseignant, repris.curseur.as_deref(), 500).await;
    assert_eq!(
        (&fin["revoked"], &fin["has_more"]),
        (&json!(true), &json!(false))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_extension_du_perimetre_n_oublie_pas_une_suppression() {
    let (banc, ecole) = banc().await;
    let evaluation = evaluation(&banc, &ecole, ecole.cours_a[0]).await;
    let recu = tirer(&banc, &ecole.enseignant, None, 500, |recu| {
        recu.flux("evaluations").len() == 1
    })
    .await;
    supprimer(&banc, &ecole, evaluation).await;
    affecter(&banc, &ecole, ecole.cours_b[0]).await;
    let etendu = tirer(
        &banc,
        &ecole.enseignant,
        recu.curseur.as_deref(),
        500,
        |recu| recu.flux("students").len() == 6 && !recu.flux("deleted").is_empty(),
    )
    .await;
    assert_eq!(etendu.flux("deleted")[0]["id"], json!(evaluation));
    // Un appareil neuf n'a rien à oublier.
    let neuf = tirer(&banc, &ecole.enseignant, None, 500, |recu| {
        recu.flux("students").len() == 6
    })
    .await;
    assert!(neuf.flux("deleted").is_empty());
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_curseur_ne_sert_qu_a_son_compte() {
    let (banc, ecole) = banc().await;
    let recu = tirer(&banc, &ecole.enseignant, None, 500, |r| {
        r.flux("students").len() == 4
    })
    .await;
    let autre = page(&banc, &ecole.enseignant_b, recu.curseur.as_deref(), 500).await;
    assert_eq!(
        (&autre["revoked"], &autre["students"]),
        (&json!(true), &json!([]))
    );
    let (statut, corps) = banc
        .appeler(
            "GET",
            "/api/v1/sync/pull?cursor=n-importe-quoi",
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some("SYNC_CURSOR_INVALID")
        )
    );
    // Un autre établissement ne reçoit rien de celui-ci.
    let (tenant, etranger) = banc.autre_etablissement().await;
    sqlx::query(
        "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
         VALUES (gen_random_uuid(), $1, '2026-2027', DATE '2026-09-07', DATE '2027-07-02', 'active')",
    )
    .bind(tenant)
    .execute(&banc.admin)
    .await
    .expect("année");
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let corps = page(&banc, &etranger, None, 500).await;
    assert!(FLUX.iter().all(|flux| corps[*flux] == json!([])), "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_departs_et_les_suppressions_parviennent_a_l_appareil() {
    let (banc, ecole) = banc().await;
    let evaluation = evaluation(&banc, &ecole, ecole.cours_a[0]).await;
    let recu = tirer(&banc, &ecole.enseignant, None, 500, |recu| {
        recu.flux("students").len() == 4 && recu.flux("evaluations").len() == 1
    })
    .await;
    // Changement de classe : l'enseignant de A perd l'élève sans apprendre où il va.
    let eleve = &ecole.eleves_a[3];
    sqlx::query(
        "WITH fin AS (
             UPDATE enrollment_class_history SET end_date = DATE '2026-10-12'
             WHERE tenant_id = $1 AND enrollment_id = $2),
         debut AS (
             INSERT INTO enrollment_class_history
                 (id, tenant_id, enrollment_id, class_id, changed_by, start_date)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, DATE '2026-10-12'))
         UPDATE enrollments SET class_id = $3, updated_at = now() WHERE tenant_id = $1 AND id = $2",
    )
    .bind(banc.tenant)
    .bind(eleve.inscription)
    .bind(ecole.classe_b)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("changement de classe");
    supprimer(&banc, &ecole, evaluation).await;
    let suite = tirer(
        &banc,
        &ecole.enseignant,
        recu.curseur.as_deref(),
        500,
        |recu| !recu.flux("students").is_empty() && !recu.flux("deleted").is_empty(),
    )
    .await;
    let parti = &suite.flux("students")[0];
    assert_eq!(suite.flux("students").len(), 1);
    assert_eq!(
        (&parti["active"], &parti["class_id"]),
        (&json!(false), &json!(ecole.classe_a))
    );
    assert_eq!(suite.flux("deleted")[0]["id"], json!(evaluation));
    assert_eq!(suite.flux("deleted")[0]["type"], "evaluation");
    let accueil = tirer(&banc, &ecole.enseignant_b, None, 500, |r| {
        r.flux("students").len() == 6
    })
    .await;
    let arrive = accueil
        .flux("students")
        .iter()
        .find(|ligne| ligne["enrollment_id"] == json!(eleve.inscription))
        .expect("élève accueilli");
    assert_eq!(
        (&arrive["active"], &arrive["class_id"]),
        (&json!(true), &json!(ecole.classe_b))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_suppression_ne_parvient_qu_aux_appareils_du_cours() {
    let (banc, ecole) = banc().await;
    let la_sienne = evaluation(&banc, &ecole, ecole.cours_a[0]).await;
    let ailleurs = evaluation(&banc, &ecole, ecole.cours_b[0]).await;
    let ancienne = Uuid::now_v7();
    let recu = tirer(&banc, &ecole.enseignant, None, 500, |recu| {
        recu.flux("evaluations").len() == 1
    })
    .await;
    supprimer(&banc, &ecole, ailleurs).await;
    // Une trace antérieure ne dit pas son cours : elle reste livrée à tous.
    sqlx::query(
        "INSERT INTO audit_events (id, tenant_id, action, resource_type, resource_id)
         VALUES (gen_random_uuid(), $1, 'evaluation.deleted', 'evaluation', $2)",
    )
    .bind(banc.tenant)
    .bind(ancienne)
    .execute(&banc.admin)
    .await
    .expect("trace antérieure");
    supprimer(&banc, &ecole, la_sienne).await;
    let suite = tirer(
        &banc,
        &ecole.enseignant,
        recu.curseur.as_deref(),
        500,
        |recu| recu.cles("deleted", "id").contains(&la_sienne.to_string()),
    )
    .await;
    assert_eq!(
        suite.cles("deleted", "id"),
        [ancienne.to_string(), la_sienne.to_string()]
    );
}
