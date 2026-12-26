//! FR-TCH-003 : heures par semaine, date de début et date de fin d'une affectation, y
//! compris à venir. L'accès de l'enseignant suit ces dates.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::Banc;
use uuid::Uuid;

use crate::outils::{banc, cours_accessibles, employe_de, id, lire, refuser, reussir, version};

const COURS: &str = "/assignments/courses";
const PERIMEE: (StatusCode, &str) = (StatusCode::CONFLICT, "VERSION_CONFLICT");

/// Décale les dates enregistrées, comme si des jours avaient passé.
async fn laisser_passer(banc: &Banc, table: &str, jours: i32) {
    let requete = match table {
        "cours" => {
            "UPDATE teaching_assignments
             SET start_date = greatest(start_date - $2, DATE '2026-09-07'), end_date = end_date - $2
             WHERE tenant_id = $1"
        }
        _ => {
            "UPDATE homeroom_assignments
             SET start_date = greatest(start_date - $2, DATE '2026-09-07'), end_date = end_date - $2
             WHERE tenant_id = $1"
        }
    };
    sqlx::query(requete)
        .bind(banc.tenant)
        .bind(jours)
        .execute(&banc.admin)
        .await
        .expect("jours passés");
}

async fn statuts(banc: &Banc, chemin: &str) -> Vec<(Value, Value)> {
    lire(banc, &banc.directeur, chemin).await["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|ligne| {
            (
                ligne["teacher"]["display_name"].clone(),
                ligne["status"].clone(),
            )
        })
        .collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_prevu_prend_le_relais_a_sa_date_sans_que_personne_n_agisse() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let maths = ecole.cours_a[0];
    let (joel, joel_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    let demain = banc.jour(1).await;
    let prevue = reussir(
        &banc,
        &banc.directeur,
        "POST",
        COURS,
        json!({
            "class_subject_id": maths, "teacher_id": joel_id, "start_date": demain,
            "weekly_hours": "3.5",
        }),
    )
    .await;
    assert_eq!(
        (
            &prevue["status"],
            &prevue["replaced_id"],
            &prevue["weekly_hours"]
        ),
        (&json!("planned"), &Value::Null, &json!("3.5"))
    );
    assert!(cours_accessibles(&banc, &joel).await.is_empty());
    assert!(
        cours_accessibles(&banc, &ecole.enseignant)
            .await
            .contains(&maths)
    );
    // Personne n'apprend qu'elle quitte un cours qu'elle donne encore.
    let avis = |textes: Vec<(String, Option<String>, Value)>| -> Vec<String> {
        textes.into_iter().map(|(texte, ..)| texte).collect()
    };
    assert!(
        banc.notifications(&ecole.enseignant, "assignment.changed")
            .await
            .is_empty()
    );
    let recus = avis(banc.notifications(&joel, "assignment.changed").await);
    assert!(
        recus[0].contains(&format!("à partir du {}", demain.format("%d/%m/%Y"))),
        "{recus:?}"
    );

    // La vue montre qui tient le cours, et qui le tiendra.
    let vue = format!("/assignments/overview?class_id={}", ecole.classe_a);
    let cours = async || {
        lire(&banc, &banc.directeur, &vue).await["items"][0]["courses"]
            .as_array()
            .and_then(|cours| {
                cours
                    .iter()
                    .find(|c| c["class_subject_id"] == json!(maths))
                    .cloned()
            })
            .expect("cours")
    };
    let avant = cours().await;
    assert_eq!(
        avant["assignment"]["teacher"]["display_name"],
        "Kalala Grâce"
    );
    assert_eq!(avant["next"]["teacher"]["display_name"], "Mwamba Joël");
    assert_eq!(avant["next"]["start_date"], json!(demain));

    // Un seul changement prévu à la fois.
    let refus = refuser(
        &banc,
        &banc.directeur,
        "POST",
        COURS,
        json!({
            "class_subject_id": maths, "teacher_id": ecole.enseignant_b_id,
            "start_date": banc.jour(5).await,
        }),
        (StatusCode::CONFLICT, "ASSIGNMENT_PLANNED"),
    )
    .await;
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|message| message.contains("Mwamba Joël est déjà prévu")),
        "{refus}"
    );

    laisser_passer(&banc, "cours", 1).await;
    assert_eq!(cours_accessibles(&banc, &joel).await, [maths]);
    assert!(
        !cours_accessibles(&banc, &ecole.enseignant)
            .await
            .contains(&maths)
    );
    let apres = cours().await;
    assert_eq!(
        (
            &apres["assignment"]["teacher"]["display_name"],
            &apres["assignment"]["status"]
        ),
        (&json!("Mwamba Joël"), &json!("active"))
    );
    assert_eq!(apres["next"], Value::Null);

    // Le passage du worker met les listes d'accord ; rejoué, il ne change rien.
    let chemin = format!("{COURS}?class_subject_id={maths}&status=all");
    for _ in 0..2 {
        module_staff::accorder_affectations(&banc.etat.tenant_db)
            .await
            .expect("accord des statuts");
        assert_eq!(
            statuts(&banc, &chemin).await,
            [
                (json!("Mwamba Joël"), json!("active")),
                (json!("Kalala Grâce"), json!("ended"))
            ]
        );
    }
    let ancienne = lire(&banc, &banc.directeur, &chemin).await["items"][1].clone();
    assert_eq!(ancienne["end_date"], json!(banc.jour(-1).await));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_changement_prevu_s_annule_et_l_enseignant_en_place_reste() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (joel, joel_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    let prevu = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/assignments/homeroom",
        json!({
            "class_id": ecole.classe_b, "teacher_id": joel_id, "start_date": banc.jour(7).await,
        }),
    )
    .await;
    assert_eq!(prevu["status"], "planned");
    let annule = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/assignments/homeroom/{}/end", id(&prevu)),
        json!({}),
    )
    .await;
    assert_eq!(annule["status"], "cancelled");
    let recus = banc.notifications(&joel, "assignment.changed").await;
    assert!(
        recus
            .last()
            .is_some_and(|(texte, ..)| texte.contains("Changement annulé")),
        "{recus:?}"
    );
    laisser_passer(&banc, "classes", 7).await;
    let vue = lire(
        &banc,
        &banc.directeur,
        &format!("/assignments/overview?class_id={}", ecole.classe_b),
    )
    .await;
    assert_eq!(
        vue["items"][0]["homeroom"]["teacher"]["display_name"],
        "Ngoy Henri"
    );
    assert_eq!(vue["items"][0]["homeroom_next"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_fin_prevue_ferme_l_acces_le_lendemain_et_se_corrige() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let maths = ecole.cours_a[0];
    let (joel, joel_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    let (demain, trop_tard) = (banc.jour(1).await, "2027-12-31");
    let confie = |fin: Value| {
        json!({
            "class_subject_id": ecole.cours_b[0], "teacher_id": joel_id, "end_date": fin,
        })
    };
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        COURS,
        confie(json!(trop_tard)),
        (StatusCode::UNPROCESSABLE_ENTITY, "END_DATE_OUT_OF_RANGE"),
    )
    .await;
    let date = reussir(&banc, &banc.directeur, "POST", COURS, confie(json!(demain))).await;
    assert_eq!(
        (&date["status"], &date["end_date"]),
        (&json!("active"), &json!(demain))
    );
    assert_eq!(cours_accessibles(&banc, &joel).await, [ecole.cours_b[0]]);

    // Heures et fin se corrigent sans refaire l'affectation ; deux écrans ne s'écrasent pas.
    let chemin = format!("{COURS}/{}", id(&date));
    let correction =
        |version: &Value| json!({ "weekly_hours": "6", "end_date": null, "version": version });
    let corrige = reussir(
        &banc,
        &banc.directeur,
        "PUT",
        &chemin,
        correction(&date["version"]),
    )
    .await;
    assert_eq!(
        (&corrige["weekly_hours"], &corrige["end_date"]),
        (&json!("6.0"), &Value::Null)
    );
    refuser(
        &banc,
        &banc.directeur,
        "PUT",
        &chemin,
        correction(&date["version"]),
        PERIMEE,
    )
    .await;

    // Une fin fixée à l'avance laisse l'accès jusqu'à ce jour compris.
    let grace = lire(
        &banc,
        &banc.directeur,
        &format!("{COURS}?class_subject_id={maths}"),
    )
    .await["items"][0]
        .clone();
    let fini = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("{COURS}/{}/end", id(&grace)),
        json!({ "end_date": demain }),
    )
    .await;
    assert_eq!(fini["status"], "active");
    laisser_passer(&banc, "cours", 1).await;
    assert!(
        cours_accessibles(&banc, &ecole.enseignant)
            .await
            .contains(&maths)
    );
    laisser_passer(&banc, "cours", 1).await;
    assert!(
        !cours_accessibles(&banc, &ecole.enseignant)
            .await
            .contains(&maths)
    );
    let vue = lire(
        &banc,
        &banc.directeur,
        &format!("/assignments/overview?class_id={}", ecole.classe_a),
    )
    .await;
    assert_eq!(
        vue["summary"]["unassigned_courses"], 1,
        "{}",
        vue["summary"]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_depart_annule_ce_qui_etait_prevu() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (_, joel_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    let employe: Uuid =
        sqlx::query_scalar("SELECT employee_id FROM teachers WHERE tenant_id = $1 AND id = $2")
            .bind(banc.tenant)
            .bind(joel_id)
            .fetch_one(&banc.admin)
            .await
            .expect("employé");
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        COURS,
        json!({
            "class_subject_id": ecole.cours_a[0], "teacher_id": joel_id,
            "start_date": banc.jour(20).await,
        }),
    )
    .await;
    let fiche = lire(&banc, &banc.directeur, &format!("/employees/{employe}")).await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/status"),
        json!({ "status": "terminated", "reason": "Départ", "version": fiche["version"] }),
    )
    .await;
    assert_eq!(
        statuts(&banc, &format!("{COURS}?teacher_id={joel_id}&status=all")).await,
        [(json!("Mwamba Joël"), json!("cancelled"))]
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_affectation_qui_vient_de_commencer_se_corrige_sans_attendre_le_worker() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let maths = ecole.cours_a[0];
    let (_, joel) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        COURS,
        json!({ "class_subject_id": maths, "teacher_id": joel, "start_date": banc.jour(1).await }),
    )
    .await;
    laisser_passer(&banc, "cours", 1).await;
    // Minuit est passé, pas encore le worker : l'écran montre la version enregistrée.
    let vue = lire(
        &banc,
        &banc.directeur,
        &format!("/assignments/overview?class_id={}", ecole.classe_a),
    )
    .await;
    let affectation = vue["items"][0]["courses"]
        .as_array()
        .and_then(|cours| cours.iter().find(|c| c["class_subject_id"] == json!(maths)))
        .map(|cours| cours["assignment"].clone())
        .expect("cours");
    assert_eq!(affectation["teacher"]["display_name"], "Mwamba Joël");
    let corrigee = reussir(
        &banc,
        &banc.directeur,
        "PUT",
        &format!("{COURS}/{}", id(&affectation)),
        json!({ "weekly_hours": "3", "version": affectation["version"] }),
    )
    .await;
    assert_eq!(
        (&corrigee["status"], &corrigee["weekly_hours"]),
        (&json!("active"), &json!("3.0"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_suspendu_ne_prend_pas_le_cours_qui_lui_etait_prevu() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let maths = ecole.cours_a[0];
    let (joel, joel_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        COURS,
        json!({
            "class_subject_id": maths, "teacher_id": joel_id, "start_date": banc.jour(7).await,
        }),
    )
    .await;
    // Son profil ne se désactive pas non plus dans son dos.
    let profil = lire(&banc, &banc.directeur, &format!("/teachers/{joel_id}")).await;
    refuser(
        &banc,
        &banc.directeur,
        "PUT",
        &format!("/teachers/{joel_id}"),
        json!({ "teacher_type": "secondary", "status": "inactive", "version": profil["version"] }),
        (StatusCode::CONFLICT, "TEACHER_HAS_ASSIGNMENTS"),
    )
    .await;
    let employe = employe_de(&banc, &joel).await;
    let suspendu = reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/status"),
        json!({
            "status": "suspended", "reason": "Enquête", "version": version(&banc, employe).await,
        }),
    )
    .await;
    assert_eq!(
        (
            &suspendu["effects"]["courses"][0]["subject"]["name"],
            &suspendu["effects"]["courses"][0]["effect"]
        ),
        (&json!("Mathématiques"), &json!("ended")),
        "le changement prévu est annoncé comme retiré : {suspendu}"
    );
    laisser_passer(&banc, "cours", 7).await;
    assert!(
        cours_accessibles(&banc, &ecole.enseignant)
            .await
            .contains(&maths),
        "Grâce garde un cours que personne d'autre ne peut tenir"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_fini_pendant_la_suspension_n_est_pas_annonce_comme_repris() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let employe = employe_de(&banc, &ecole.enseignant).await;
    let maths = lire(
        &banc,
        &banc.directeur,
        &format!("{COURS}?class_subject_id={}", ecole.cours_a[0]),
    )
    .await["items"][0]
        .clone();
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("{COURS}/{}/end", id(&maths)),
        json!({ "end_date": banc.jour(1).await }),
    )
    .await;
    let statut = async |vers: &str| {
        reussir(
            &banc,
            &banc.directeur,
            "POST",
            &format!("/employees/{employe}/status"),
            json!({ "status": vers, "reason": "Enquête", "version": version(&banc, employe).await }),
        )
        .await
    };
    statut("suspended").await;
    laisser_passer(&banc, "cours", 2).await;
    let repris = statut("active").await;
    let effets: Vec<(Value, Value)> = repris["effects"]["courses"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|cours| (cours["subject"]["name"].clone(), cours["effect"].clone()))
        .collect();
    assert_eq!(
        effets,
        [
            (json!("Français"), json!("restored")),
            (json!("Mathématiques"), json!("ended")),
        ]
    );
}
