//! L'appel par cours (FR-ATT-001) : cours du jour, feuille d'un cours, et une
//! journée qui ne se compte qu'une fois.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use chrono::{Datelike, Duration, NaiveDate, Utc};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use socle::synchro::Mutation;
use socle::{Acteur, AppState, Resultat};
use uuid::Uuid;

use crate::{FEUILLES, JUSTIFICATIFS, appel, banc, chemin, justifier, refuse};

/// Un lundi de l'année du banc, déjà passé.
const LUNDI: &str = "2026-10-05";

async fn creneau(banc: &Banc, jour: i16, debut: &str, fin: &str, libelle: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
         VALUES ($1, $2, $3, $4::time, $5::time, $6)",
    )
    .bind(id)
    .bind(banc.tenant)
    .bind(jour)
    .bind(debut)
    .bind(fin)
    .bind(libelle)
    .execute(&banc.admin)
    .await
    .expect("créneau");
    id
}

/// Publie un emploi du temps : `(cours, enseignant, créneau)`.
async fn publier(
    banc: &Banc,
    ecole: &Ecole,
    classe: Uuid,
    periode: Option<Uuid>,
    seances: &[(Uuid, Uuid, Uuid)],
) {
    let emploi = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, academic_period_id,
                                 revision, status, created_by)
         SELECT $1, $2, $3, $4, $5, count(*) + 1, 'published', $6
         FROM timetables WHERE tenant_id = $2 AND class_id = $4",
    )
    .bind(emploi)
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(classe)
    .bind(periode)
    .bind(banc.directeur.user_id)
    .execute(&banc.admin)
    .await
    .expect("emploi du temps");
    for (cours, enseignant, creneau) in seances {
        sqlx::query(
            "INSERT INTO timetable_entries
                 (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
             VALUES (gen_random_uuid(), $1, $2, $3, $4, $5)",
        )
        .bind(banc.tenant)
        .bind(emploi)
        .bind(cours)
        .bind(enseignant)
        .bind(creneau)
        .execute(&banc.admin)
        .await
        .expect("séance");
    }
}

async fn deplacer(banc: &Banc, cours: Uuid, creneau: Uuid) {
    sqlx::query(
        "UPDATE timetable_entries SET time_slot_id = $3
         WHERE tenant_id = $1 AND class_subject_id = $2",
    )
    .bind(banc.tenant)
    .bind(cours)
    .bind(creneau)
    .execute(&banc.admin)
    .await
    .expect("déplacement");
}

async fn cours_du(banc: &Banc, compte: &Compte, jour: &str) -> Value {
    let chemin = format!("/api/v1/attendance/lessons?date={jour}");
    let (statut, corps) = banc.appeler("GET", &chemin, compte, None).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

/// « 07:30 A Mathématiques », suivi d'une étoile si le cours est à l'acteur.
fn lignes(corps: &Value) -> Vec<String> {
    let texte = |valeur: &Value| valeur.as_str().unwrap_or("?").to_string();
    corps["items"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|cours| {
            let classe = texte(&cours["class"]["display_name"]);
            format!(
                "{} {} {}{}",
                texte(&cours["slot"]["start_time"]),
                classe.chars().last().expect("classe"),
                texte(&cours["subject"]["name"]),
                if cours["mine"] == true { "*" } else { "" }
            )
        })
        .collect()
}

async fn ouvrir_cours(banc: &Banc, compte: &Compte, classe: Uuid, creneau: Uuid) -> Value {
    let corps = json!({
        "class_id": classe, "date": LUNDI, "session_type": "course", "slot_id": creneau,
    });
    let (statut, feuille) = banc.appeler("POST", FEUILLES, compte, Some(corps)).await;
    assert!(statut.is_success(), "{feuille}");
    feuille
}

/// Appel de la classe A saisi et validé par son enseignant, pour cette séance.
async fn appeler(banc: &Banc, ecole: &Ecole, seance: Value, exceptions: &[(usize, &str)]) {
    let mut cle = seance;
    cle["class_id"] = json!(ecole.classe_a);
    let compte = &ecole.enseignant;
    let (_, feuille) = banc.appeler("POST", FEUILLES, compte, Some(cle)).await;
    let saisie = Some(appel(&ecole.eleves_a, exceptions));
    let (statut, corps) = banc
        .appeler("PUT", &chemin(&feuille, "/records"), compte, saisie)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let (statut, corps) = banc
        .appeler("POST", &chemin(&feuille, "/submit"), compte, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chacun_voit_les_cours_de_ses_classes_dans_l_ordre_des_heures() {
    let (banc, ecole) = banc().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    let deuxieme = creneau(&banc, 1, "08:20", "09:10", "2e heure").await;
    let (a, b) = (ecole.enseignant_id, ecole.enseignant_b_id);
    publier(
        &banc,
        &ecole,
        ecole.classe_a,
        None,
        &[
            (ecole.cours_a[2], b, deuxieme),
            (ecole.cours_a[0], a, premiere),
        ],
    )
    .await;
    publier(
        &banc,
        &ecole,
        ecole.classe_b,
        None,
        &[(ecole.cours_b[1], b, premiere)],
    )
    .await;

    let corps = cours_du(&banc, &ecole.enseignant, LUNDI).await;
    assert_eq!(corps["date"], LUNDI);
    assert_eq!(corps["classes_without_timetable"], json!([]));
    assert_eq!(
        lignes(&corps),
        ["07:30 A Mathématiques*", "08:20 A Informatique"],
        "ses classes seulement, ses cours signalés"
    );
    assert_eq!(
        corps["items"][0],
        json!({
            "class": { "id": ecole.classe_a, "display_name": "1re Électronique A" },
            "slot": {
                "id": premiere, "label": "1re heure", "start_time": "07:30", "end_time": "08:20",
            },
            "subject": { "id": ecole.matieres[0], "name": "Mathématiques" },
            "teacher": { "id": a, "display_name": "Kalala Grâce" }, "replaces": null,
            "room": null, "mine": true, "student_count": 4, "can_record": true, "session": null,
        })
    );
    assert_eq!(
        lignes(&cours_du(&banc, &ecole.enseignant_b, LUNDI).await),
        [
            "07:30 A Mathématiques",
            "07:30 B Français*",
            "08:20 A Informatique*"
        ],
        "titulaire de B, il enseigne aussi en A"
    );

    let surveillant = banc.compte("SURVEILLANT").await;
    let corps = cours_du(&banc, &surveillant, LUNDI).await;
    assert_eq!(corps["items"].as_array().map(Vec::len), Some(3));
    assert!(
        corps["items"]
            .as_array()
            .expect("cours")
            .iter()
            .all(|cours| cours["mine"] == false && cours["can_record"] == true)
    );
    let prefet = banc.compte("PREFET_ETUDES").await;
    let corps = cours_du(&banc, &prefet, LUNDI).await;
    assert_eq!(corps["items"][0]["can_record"], false, "il consulte");
    for compte in [&ecole.parent, &ecole.eleve] {
        let corps = cours_du(&banc, compte, LUNDI).await;
        assert_eq!(corps["items"], json!([]));
        assert_eq!(corps["classes_without_timetable"], json!([]));
    }
    // L'école voisine n'a pas même d'année active : rien ne fuit.
    let (_, etranger) = banc.autre_etablissement().await;
    let chemin = format!("/api/v1/attendance/lessons?date={LUNDI}");
    let (statut, corps) = banc.appeler("GET", &chemin, &etranger, None).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("NO_ACTIVE_YEAR"))
    );
}

/// FR-TCH-008, BR-TCH-03, FR-ATT-006 : l'enseignant du cours, le titulaire de la
/// classe ou un rôle qui la couvre ; pas le collègue d'une autre matière.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_enseignant_d_une_autre_matiere_lit_l_appel_d_un_cours_sans_le_faire() {
    let (banc, ecole) = banc().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    let deuxieme = creneau(&banc, 1, "08:20", "09:10", "2e heure").await;
    let libre = creneau(&banc, 1, "09:30", "10:20", "3e heure").await;
    let (a, b) = (ecole.enseignant_id, ecole.enseignant_b_id);
    let informatique = (ecole.cours_a[2], b, deuxieme);
    publier(
        &banc,
        &ecole,
        ecole.classe_a,
        None,
        &[(ecole.cours_a[0], a, premiere), informatique],
    )
    .await;
    let saisissables = async |compte: &Compte| -> Vec<bool> {
        cours_du(&banc, compte, LUNDI).await["items"]
            .as_array()
            .expect("cours")
            .iter()
            .map(|cours| cours["can_record"] == true)
            .collect()
    };
    assert_eq!(saisissables(&ecole.enseignant).await, [true, false]);
    assert_eq!(saisissables(&ecole.enseignant_b).await, [false, true]);

    // Ni ouvrir le cours d'un collègue, ni inventer un cours à une heure libre.
    let seance = |creneau: Uuid| {
        Some(json!({
            "class_id": ecole.classe_a, "date": LUNDI, "session_type": "course",
            "slot_id": creneau,
        }))
    };
    for creneau in [deuxieme, libre] {
        let reponse = banc
            .appeler("POST", FEUILLES, &ecole.enseignant, seance(creneau))
            .await;
        let corps = refuse(reponse, StatusCode::FORBIDDEN, "FORBIDDEN");
        assert_eq!(
            corps["message"],
            "Ce cours ne vous est pas affecté : vous pouvez lire son appel, pas le faire."
        );
    }
    assert_eq!(banc.audits("attendance.session_opened").await, 0);

    // Son collègue l'ouvre : il le lit, et rien de plus.
    let feuille = ouvrir_cours(&banc, &ecole.enseignant_b, ecole.classe_a, deuxieme).await;
    assert_eq!(feuille["editable"], true);
    let lire = async |compte: &Compte| {
        let (statut, lue) = banc
            .appeler("GET", &chemin(&feuille, ""), compte, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{lue}");
        (lue["editable"] == true, lue["lockable"] == true)
    };
    let refuser = async |methode: &str, suite: &str, corps: Option<Value>| {
        let reponse = banc
            .appeler(methode, &chemin(&feuille, suite), &ecole.enseignant, corps)
            .await;
        refuse(reponse, StatusCode::FORBIDDEN, "FORBIDDEN");
    };
    let tous = || Some(appel(&ecole.eleves_a, &[]));
    assert_eq!(lire(&ecole.enseignant).await, (false, false));
    let reponse = banc
        .appeler("POST", FEUILLES, &ecole.enseignant, seance(deuxieme))
        .await;
    refuse(reponse, StatusCode::FORBIDDEN, "FORBIDDEN");
    refuser("PUT", "/records", tous()).await;
    let (statut, corps) = banc
        .appeler(
            "PUT",
            &chemin(&feuille, "/records"),
            &ecole.enseignant_b,
            tous(),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    refuser("POST", "/submit", None).await;
    let (statut, corps) = banc
        .appeler(
            "POST",
            &chemin(&feuille, "/submit"),
            &ecole.enseignant_b,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    // Validé, il ne le corrige ni ne le verrouille davantage.
    let mut correction = tous().expect("saisie");
    correction["reason"] = json!("Arrivé en retard");
    refuser("PUT", "/records", Some(correction)).await;
    refuser("POST", "/lock", None).await;
    assert_eq!(lire(&ecole.enseignant).await, (false, false));
    assert_eq!(lire(&ecole.enseignant_b).await, (true, true));

    // L'appel de la journée, lui, reste à tout enseignant de la classe.
    let journee = Some(json!({ "class_id": ecole.classe_a, "date": LUNDI }));
    let (statut, corps) = banc
        .appeler("POST", FEUILLES, &ecole.enseignant_b, journee)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_titulaire_et_les_roles_de_la_classe_font_l_appel_de_tous_ses_cours() {
    let (banc, ecole) = banc().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    // En classe B, le cours est à un autre : Henri n'y est que titulaire.
    for (classe, cours) in [
        (ecole.classe_a, ecole.cours_a[0]),
        (ecole.classe_b, ecole.cours_b[0]),
    ] {
        let seance = (cours, ecole.enseignant_id, premiere);
        publier(&banc, &ecole, classe, None, &[seance]).await;
    }
    let titulaire = &ecole.enseignant_b;
    let corps = cours_du(&banc, titulaire, LUNDI).await;
    assert_eq!(
        lignes(&corps),
        ["07:30 A Mathématiques", "07:30 B Mathématiques"]
    );
    assert_eq!(
        (
            &corps["items"][0]["can_record"],
            &corps["items"][1]["can_record"]
        ),
        (&json!(false), &json!(true)),
        "titulaire de B, simple enseignant en A"
    );
    let feuille = ouvrir_cours(&banc, titulaire, ecole.classe_b, premiere).await;
    assert_eq!(feuille["editable"], true);

    let surveillant = banc.compte("SURVEILLANT").await;
    let d_une_classe = banc.compte_limite("SURVEILLANT", ecole.classe_a).await;
    let directeur = banc.compte("DIRECTEUR").await;
    for compte in [&surveillant, &d_une_classe, &directeur] {
        let corps = cours_du(&banc, compte, LUNDI).await;
        let items = corps["items"].as_array().expect("cours");
        assert!(
            items.iter().all(|cours| cours["can_record"] == true),
            "{corps}"
        );
        let feuille = ouvrir_cours(&banc, compte, ecole.classe_a, premiere).await;
        assert_eq!(feuille["editable"], true, "{feuille}");
    }
    // La portée d'un rôle s'arrête à sa classe.
    let ailleurs = json!({
        "class_id": ecole.classe_b, "date": LUNDI, "session_type": "course", "slot_id": premiere,
    });
    let reponse = banc
        .appeler("POST", FEUILLES, &d_une_classe, Some(ailleurs))
        .await;
    refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_remplacant_d_un_cours_publie_y_fait_l_appel() {
    let (banc, ecole) = banc().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    let cours = ecole.cours_a[0];
    publier(
        &banc,
        &ecole,
        ecole.classe_a,
        None,
        &[(cours, ecole.enseignant_id, premiere)],
    )
    .await;
    // Changement d'affectation après la publication, sans republier.
    sqlx::query(
        "UPDATE teaching_assignments SET teacher_id = $3
         WHERE tenant_id = $1 AND class_subject_id = $2",
    )
    .bind(banc.tenant)
    .bind(cours)
    .bind(ecole.enseignant_b_id)
    .execute(&banc.admin)
    .await
    .expect("affectation");
    let corps = cours_du(&banc, &ecole.enseignant_b, LUNDI).await;
    assert_eq!(lignes(&corps), ["07:30 A Mathématiques*"]);
    assert_eq!(corps["items"][0]["teacher"]["display_name"], "Ngoy Henri");
    assert_eq!(corps["items"][0]["can_record"], true);
    let corps = cours_du(&banc, &ecole.enseignant, LUNDI).await;
    assert_eq!(lignes(&corps), ["07:30 A Mathématiques"]);
    assert_eq!(corps["items"][0]["can_record"], false, "il l'a cédé");
    let feuille = ouvrir_cours(&banc, &ecole.enseignant_b, ecole.classe_a, premiere).await;
    assert_eq!(feuille["editable"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_cours_suivent_le_jour_et_la_periode() {
    let (banc, ecole) = banc().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    let enseignant = ecole.enseignant_id;
    for (periode, cours) in [
        (None, ecole.cours_a[0]),
        (Some(ecole.periodes[1]), ecole.cours_a[1]),
    ] {
        publier(
            &banc,
            &ecole,
            ecole.classe_a,
            periode,
            &[(cours, enseignant, premiere)],
        )
        .await;
    }
    let vus = async |jour: &str| lignes(&cours_du(&banc, &ecole.enseignant, jour).await);
    assert_eq!(vus(LUNDI).await, ["07:30 A Mathématiques*"]);
    assert_eq!(
        vus("2026-11-09").await,
        ["07:30 A Français*"],
        "la deuxième période a sa propre grille"
    );
    let vide: [&str; 0] = [];
    assert_eq!(vus("2026-10-06").await, vide, "aucun cours le mardi");
    assert_eq!(vus("2026-10-04").await, vide, "ni le dimanche");
    assert_eq!(vus("2026-08-31").await, vide, "ni avant la rentrée");

    // La classe B n'a pas d'emploi du temps publié : c'est dit, sauf hors de l'année.
    let corps = cours_du(&banc, &banc.directeur, LUNDI).await;
    assert_eq!(
        corps["classes_without_timetable"],
        json!([{ "id": ecole.classe_b, "display_name": "1re Électronique B" }])
    );
    let corps = cours_du(&banc, &banc.directeur, "2026-08-31").await;
    assert_eq!(corps["classes_without_timetable"], json!([]));

    // Le lundi suivant se prépare, il ne s'appelle pas encore.
    let aujourd_hui: NaiveDate = Utc::now().date_naive();
    let attente = 7 - i64::from(aujourd_hui.weekday().num_days_from_monday());
    let lundi = (aujourd_hui + Duration::days(attente)).to_string();
    let corps = cours_du(&banc, &ecole.enseignant, &lundi).await;
    assert_eq!(corps["items"][0]["can_record"], false, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_feuille_dont_le_cours_a_change_de_place_reste_visible() {
    let (banc, ecole) = banc().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    let deuxieme = creneau(&banc, 1, "08:20", "09:10", "2e heure").await;
    let (maths, francais) = (ecole.cours_a[0], ecole.cours_a[1]);
    publier(
        &banc,
        &ecole,
        ecole.classe_a,
        None,
        &[
            (maths, ecole.enseignant_id, premiere),
            (francais, ecole.enseignant_id, deuxieme),
        ],
    )
    .await;
    let feuille = ouvrir_cours(&banc, &ecole.enseignant, ecole.classe_a, premiere).await;
    assert_eq!(
        (
            &feuille["subject_name"],
            &feuille["start_time"],
            &feuille["end_time"]
        ),
        (&json!("Mathématiques"), &json!("07:30"), &json!("08:20"))
    );
    let vus = async || cours_du(&banc, &ecole.enseignant, LUNDI).await;
    let corps = vus().await;
    assert_eq!(corps["items"][0]["session"]["id"], feuille["id"]);
    assert_eq!(corps["items"][0]["session"]["status"], "open");
    assert_eq!(corps["items"][1]["session"], Value::Null);

    // L'école décale ses heures : c'est le même cours, avec la même feuille.
    sqlx::query("UPDATE time_slots SET active = false WHERE tenant_id = $1 AND id = $2")
        .bind(banc.tenant)
        .bind(premiere)
        .execute(&banc.admin)
        .await
        .expect("créneau retiré");
    let decalee = creneau(&banc, 1, "07:20", "08:10", "1re heure").await;
    deplacer(&banc, maths, decalee).await;
    let corps = vus().await;
    assert_eq!(
        lignes(&corps),
        ["07:20 A Mathématiques*", "08:20 A Français*"]
    );
    assert_eq!(corps["items"][0]["session"]["id"], feuille["id"]);
    assert_eq!(corps["items"][0]["session"]["start_time"], "07:30");
    // Un téléphone qui connaît la nouvelle heure n'en ouvre pas une seconde.
    let rouverte = ouvrir_cours(&banc, &ecole.enseignant, ecole.classe_a, decalee).await;
    assert_eq!(rouverte["id"], feuille["id"]);
    // Celui qui ne connaît que l'ancienne le lit en clair, pour un autre lundi.
    let ancienne = json!({
        "class_id": ecole.classe_a, "date": "2026-10-12", "session_type": "course",
        "slot_id": premiere,
    });
    let reponse = banc
        .appeler("POST", FEUILLES, &ecole.enseignant, Some(ancienne))
        .await;
    let refus = refuse(reponse, StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_eq!(
        refus["message"],
        "L'horaire de l'école a changé : relisez les cours du jour."
    );

    // Le cours part l'après-midi : sa feuille garde sa ligne, il attend la sienne.
    let sixieme = creneau(&banc, 1, "12:30", "13:20", "6e heure").await;
    deplacer(&banc, maths, sixieme).await;
    let corps = vus().await;
    assert_eq!(
        lignes(&corps),
        [
            "07:30 A Mathématiques*",
            "08:20 A Français*",
            "12:30 A Mathématiques*"
        ]
    );
    assert_eq!(corps["items"][0]["session"]["id"], feuille["id"]);
    assert_eq!(corps["items"][0]["teacher"], Value::Null);
    assert_eq!(corps["items"][2]["session"], Value::Null);
    let surveillant = banc.compte("SURVEILLANT").await;
    let vu = cours_du(&banc, &surveillant, LUNDI).await;
    assert_eq!(vu["items"][0]["session"]["id"], feuille["id"]);

    // Un autre cours prend l'heure déjà appelée : elle n'a toujours qu'une feuille.
    deplacer(&banc, francais, premiere).await;
    assert_eq!(
        lignes(&vus().await),
        ["07:30 A Mathématiques*", "12:30 A Mathématiques*"]
    );

    // Ouverte par la surveillance, une telle feuille reste à son enseignant : elle ne
    // réduit pas la journée du surveillant à cette seule ligne.
    let deplacee = ouvrir_cours(&banc, &surveillant, ecole.classe_a, sixieme).await;
    let septieme = creneau(&banc, 1, "13:20", "14:10", "7e heure").await;
    deplacer(&banc, maths, septieme).await;
    let a_lui = |corps: &Value| {
        let mut cours = corps["items"].as_array().expect("cours").iter();
        let trouvee = cours.find(|cours| cours["session"]["id"] == deplacee["id"]);
        trouvee.expect("feuille")["mine"] == true
    };
    assert!(a_lui(&vus().await), "son enseignant");
    assert!(!a_lui(&cours_du(&banc, &surveillant, LUNDI).await));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_ouvertures_simultanees_d_un_cours_donnent_la_meme_feuille() {
    let (banc, ecole) = banc().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    publier(
        &banc,
        &ecole,
        ecole.classe_a,
        None,
        &[(ecole.cours_a[0], ecole.enseignant_id, premiere)],
    )
    .await;
    let surveillant = banc.compte("SURVEILLANT").await;
    let (a, b) = tokio::join!(
        ouvrir_cours(&banc, &ecole.enseignant, ecole.classe_a, premiere),
        ouvrir_cours(&banc, &surveillant, ecole.classe_a, premiere),
    );
    assert_eq!(a["id"], b["id"]);
    assert_eq!(banc.audits("attendance.session_opened").await, 1);
    let corps = cours_du(&banc, &surveillant, LUNDI).await;
    assert_eq!(corps["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(corps["items"][0]["session"]["id"], a["id"]);
}

/// Mathématiques puis Français, les lundis, mardis et mercredis, par le même
/// enseignant.
async fn deux_cours_par_jour(banc: &Banc, ecole: &Ecole) -> [[Uuid; 2]; 3] {
    let mut creneaux = [[Uuid::nil(); 2]; 3];
    for (jour, heures) in (1..).zip(&mut creneaux) {
        heures[0] = creneau(banc, jour, "07:30", "08:20", "1re heure").await;
        heures[1] = creneau(banc, jour, "08:20", "09:10", "2e heure").await;
    }
    let seances: Vec<_> = creneaux
        .iter()
        .flat_map(|heures| ecole.cours_a.into_iter().zip(*heures))
        .map(|(cours, creneau)| (cours, ecole.enseignant_id, creneau))
        .collect();
    publier(banc, ecole, ecole.classe_a, None, &seances).await;
    creneaux
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_journee_appelee_aussi_par_cours_ne_se_compte_qu_une_fois() {
    let (banc, ecole) = banc().await;
    let aline = &ecole.eleves_a[0];
    let absences = async || {
        banc.notifications(&ecole.parent, "attendance.absence")
            .await
            .len()
    };
    let historique = async |suite: &str| {
        let chemin = format!("/api/v1/attendance/students/{}/history{suite}", aline.id);
        let (statut, corps) = banc.appeler("GET", &chemin, &ecole.enseignant, None).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    };
    let [lundi, mardi, mercredi] = deux_cours_par_jour(&banc, &ecole).await;
    // Lundi : Aline est absente à chaque cours, puis à l'appel de la journée.
    for creneau in lundi {
        let seance = json!({ "date": LUNDI, "session_type": "course", "slot_id": creneau });
        appeler(&banc, &ecole, seance, &[(0, "absent")]).await;
    }
    assert_eq!(absences().await, 1, "un seul message pour ses deux cours");
    let corps = historique("").await;
    assert_eq!(
        (
            &corps["summary"]["absent"],
            &corps["summary"]["absent_lessons"]
        ),
        (&json!(2), &json!(2)),
        "sans appel du jour, les cours comptent, et le disent"
    );
    appeler(&banc, &ecole, json!({ "date": LUNDI }), &[(0, "absent")]).await;
    assert_eq!(absences().await, 1, "ni pour la journée");
    let corps = historique("").await;
    assert_eq!(
        (&corps["summary"]["absent"], &corps["summary"]["total"]),
        (&json!(1), &json!(1)),
        "{corps}"
    );
    let detail: Vec<(&Value, &Value)> = corps["records"]
        .as_array()
        .expect("appels")
        .iter()
        .map(|appel| (&appel["start_time"], &appel["counted"]))
        .collect();
    assert_eq!(
        detail,
        [
            (&json!("08:20"), &json!(false)),
            (&json!("07:30"), &json!(false)),
            (&Value::Null, &json!(true))
        ],
        "chaque cours manqué reste lisible"
    );

    // Mardi : une demi-journée et un cours. Mercredi : deux cours seulement.
    let demi = json!({
        "date": "2026-10-06", "session_type": "half_day", "half_day": "morning",
    });
    appeler(&banc, &ecole, demi, &[(0, "late")]).await;
    let seance = json!({ "date": "2026-10-06", "session_type": "course", "slot_id": mardi[0] });
    appeler(&banc, &ecole, seance, &[(0, "late")]).await;
    for (creneau, statut) in mercredi.into_iter().zip(["absent", "present"]) {
        let seance = json!({
            "date": "2026-10-07", "session_type": "course", "slot_id": creneau,
        });
        appeler(&banc, &ecole, seance, &[(0, statut)]).await;
    }
    let corps = historique("?status=absent").await;
    assert_eq!(
        corps["summary"],
        json!({
            "present": 1, "absent": 2, "justified": 0, "late": 1, "total": 4, "rate": "50.00",
            "absent_lessons": 1, "justified_lessons": 0,
        }),
        "une journée et un cours"
    );
    let (_, classe) = banc
        .appeler(
            "GET",
            &format!("/api/v1/attendance/classes/{}/summary", ecole.classe_a),
            &ecole.enseignant,
            None,
        )
        .await;
    assert_eq!(
        (&classe["session_count"], &classe["summary"]["total"]),
        (&json!(4), &json!(16)),
        "la journée, la demi-journée et deux cours : {classe}"
    );
    for bilan in [&classe["summary"], &classe["items"][1]["summary"]] {
        assert_eq!(
            (&bilan["absent"], &bilan["absent_lessons"]),
            (&json!(2), &json!(1))
        );
    }
}

/// Un justificatif couvre des jours : ce qu'il promet, puis ce qu'il a changé, se
/// comptent en jours, même quand la journée et ses cours ont chacun leur feuille.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_justificatif_compte_un_jour_et_non_chacun_de_ses_cours() {
    let (banc, ecole) = banc().await;
    let [lundi, mardi, _] = deux_cours_par_jour(&banc, &ecole).await;
    for creneau in lundi {
        let seance = json!({ "date": LUNDI, "session_type": "course", "slot_id": creneau });
        appeler(&banc, &ecole, seance, &[(0, "absent")]).await;
    }
    appeler(&banc, &ecole, json!({ "date": LUNDI }), &[(0, "absent")]).await;
    let seance = json!({ "date": "2026-10-06", "session_type": "course", "slot_id": mardi[0] });
    appeler(&banc, &ecole, seance, &[(0, "absent")]).await;

    let aline = &ecole.eleves_a[0];
    let depot = json!({
        "enrollment_id": aline.inscription, "start_date": "2026-10-12", "end_date": "2026-10-12",
        "reason": "Rendez-vous médical",
    });
    let (_, vide) = banc
        .appeler("POST", JUSTIFICATIFS, &banc.directeur, Some(depot))
        .await;
    assert_eq!(vide["unjustified_count"], 0, "{vide}");
    let traite = justifier(&banc, aline, LUNDI, "2026-10-06").await;
    assert_eq!(
        traite["justified_records"], 2,
        "deux jours, quatre feuilles"
    );
    let chemin = format!("/api/v1/attendance/students/{}/history", aline.id);
    let (_, corps) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
    assert!(
        corps["records"]
            .as_array()
            .expect("appels")
            .iter()
            .all(|appel| appel["status"] == "absent_justified"),
        "{corps}"
    );
    assert_eq!(
        (
            &corps["summary"]["justified"],
            &corps["summary"]["justified_lessons"]
        ),
        (&json!(2), &json!(1))
    );
}

/// Reçoit une saisie comme `POST /sync/push` la transmet au module.
async fn saisie_hors_ligne(
    acteur: Acteur,
    State(etat): State<AppState>,
    Json(mutation): Json<Mutation>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let resultat = module_attendance::appliquer_mutation(&mut op, &mutation).await?;
    op.valider().await?;
    Ok(Json(resultat).into_response())
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_saisie_hors_ligne_rejoint_la_feuille_de_son_cours() {
    const RECEPTION: &str = "/api/v1/essai/saisies";
    let routes: Router<AppState> =
        module_attendance::routes().route(RECEPTION, post(saisie_hors_ligne));
    let banc = Banc::nouveau(routes).await;
    let ecole = banc.ecole().await;
    let premiere = creneau(&banc, 1, "07:30", "08:20", "1re heure").await;
    let deuxieme = creneau(&banc, 1, "08:20", "09:10", "2e heure").await;
    publier(
        &banc,
        &ecole,
        ecole.classe_a,
        None,
        &[
            (ecole.cours_a[0], ecole.enseignant_id, premiere),
            (ecole.cours_a[1], ecole.enseignant_id, deuxieme),
        ],
    )
    .await;
    let envoyer = async |date: &str, creneau: Uuid, statut: &str| {
        let mutation = json!({
            "client_mutation_id": Uuid::now_v7(), "type": "attendance.record",
            "base_version": null, "recorded_at": Utc::now(),
            "payload": {
                "class_id": ecole.classe_a, "date": date, "session_type": "course",
                "slot_id": creneau, "enrollment_id": ecole.eleves_a[0].inscription,
                "status": statut,
            },
        });
        banc.appeler("POST", RECEPTION, &ecole.enseignant, Some(mutation))
            .await
    };
    // Absente à la première heure, présente à la deuxième : deux saisies, sans conflit.
    for (creneau, statut) in [(premiere, "absent"), (deuxieme, "present")] {
        let (code, corps) = envoyer(LUNDI, creneau, statut).await;
        assert_eq!(
            (code, &corps["status"]),
            (StatusCode::OK, &json!("applied")),
            "{corps}"
        );
    }
    let corps = cours_du(&banc, &ecole.enseignant, LUNDI).await;
    let resumes: Vec<(&Value, &Value)> = corps["items"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|cours| (&cours["session"]["absent"], &cours["session"]["present"]))
        .collect();
    assert_eq!(
        resumes,
        [(&json!(1), &json!(0)), (&json!(0), &json!(1))],
        "chaque cours a sa feuille : {corps}"
    );
    // Le créneau du lundi n'a pas lieu un mardi.
    let (code, corps) = envoyer("2026-10-06", premiere, "absent").await;
    assert_eq!(
        (code, &corps["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("VALIDATION_ERROR"))
    );
}

/// Créneau de 7 h 30 du jour de la semaine de cette date.
async fn creneau_du(banc: &Banc, jour: NaiveDate) -> Uuid {
    let rang = i16::try_from(jour.weekday().number_from_monday()).expect("jour ISO");
    creneau(banc, rang, "07:30", "08:20", "1re heure").await
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remplacant_fait_l_appel_a_ses_dates_et_seulement_a_ses_dates() {
    let (banc, ecole) = banc().await;
    let maths = ecole.cours_a[0];
    let (joel, joel_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    // Avant-hier, hier et aujourd'hui, la même matière à la même heure.
    let mut creneaux = Vec::new();
    for decalage in [-2, -1, 0] {
        creneaux.push(creneau_du(&banc, banc.jour(decalage).await).await);
    }
    let seances: Vec<_> = creneaux
        .iter()
        .map(|creneau| (maths, ecole.enseignant_id, *creneau))
        .collect();
    publier(&banc, &ecole, ecole.classe_a, None, &seances).await;
    // Joël remplace Grâce depuis hier, jusqu'à aujourd'hui.
    let remplacement = banc
        .remplacer(
            (ecole.classe_a, Some(maths)),
            ecole.enseignant_id,
            joel_id,
            (-1, 0),
        )
        .await;
    let demande = async |rang: usize| {
        let decalage = i64::try_from(rang).expect("rang") - 2;
        Some(json!({
            "class_id": ecole.classe_a, "date": banc.jour(decalage).await,
            "session_type": "course", "slot_id": creneaux[rang],
        }))
    };
    let aujourd_hui = banc.jour(0).await.to_string();

    let journee = cours_du(&banc, &joel, &aujourd_hui).await;
    let cours = &journee["items"][0];
    assert_eq!(
        (&cours["mine"], &cours["can_record"]),
        (&json!(true), &json!(true)),
        "{cours}"
    );
    assert_eq!(
        cours["teacher"]["display_name"],
        "Mwamba Joël (remplacement)"
    );
    assert_eq!(cours["replaces"]["display_name"], "Kalala Grâce");
    let journee = cours_du(&banc, &ecole.enseignant, &aujourd_hui).await;
    assert_eq!(
        (
            &journee["items"][0]["mine"],
            &journee["items"][0]["can_record"]
        ),
        (&json!(false), &json!(false)),
        "la personne remplacée lit l'appel, sans le faire : {journee}"
    );

    // Il fait l'appel d'hier et d'aujourd'hui, pas celui d'avant-hier.
    let (statut, feuille) = banc
        .appeler("POST", FEUILLES, &joel, demande(2).await)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{feuille}");
    assert_eq!(feuille["editable"], true);
    let (statut, corps) = banc
        .appeler("POST", FEUILLES, &joel, demande(1).await)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let refus = refuse(
        banc.appeler("POST", FEUILLES, &joel, demande(0).await)
            .await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|message| message.contains("revient à une autre personne ce jour-là")),
        "{refus}"
    );
    // Tant qu'on la remplace, Grâce lit tout et n'écrit rien, même pour les jours d'avant ;
    // et on ne lui dit pas que son cours n'est plus à elle.
    let refus = refuse(
        banc.appeler("POST", FEUILLES, &ecole.enseignant, demande(0).await)
            .await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
    assert!(
        refus["message"]
            .as_str()
            .is_some_and(|message| message.contains("Quelqu'un vous remplace en ce moment")),
        "{refus}"
    );
    let saisie = || Some(appel(&ecole.eleves_a, &[]));
    refuse(
        banc.appeler(
            "PUT",
            &chemin(&feuille, "/records"),
            &ecole.enseignant,
            saisie(),
        )
        .await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
    let (statut, lue) = banc
        .appeler("GET", &chemin(&feuille, ""), &ecole.enseignant, None)
        .await;
    assert_eq!((statut, &lue["editable"]), (StatusCode::OK, &json!(false)));
    let (statut, corps) = banc
        .appeler("PUT", &chemin(&feuille, "/records"), &joel, saisie())
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");

    // Le remplacement fini, il ne voit plus rien, pas même les appels qu'il a faits.
    sqlx::query(
        "UPDATE assignment_replacements SET end_date = $3 WHERE tenant_id = $1 AND id = $2",
    )
    .bind(banc.tenant)
    .bind(remplacement)
    .bind(banc.jour(-1).await)
    .execute(&banc.admin)
    .await
    .expect("fin du remplacement");
    refuse(
        banc.appeler("GET", &chemin(&feuille, ""), &joel, None)
            .await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    refuse(
        banc.appeler("POST", FEUILLES, &joel, demande(1).await)
            .await,
        StatusCode::NOT_FOUND,
        "NOT_FOUND",
    );
    assert_eq!(
        cours_du(&banc, &joel, &aujourd_hui).await["items"],
        json!([])
    );
    // Tout revient à Grâce, sauf les jours où Joël tenait la classe.
    let (statut, corps) = banc
        .appeler("POST", FEUILLES, &ecole.enseignant, demande(0).await)
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    let (_, lue) = banc
        .appeler("GET", &chemin(&feuille, ""), &ecole.enseignant, None)
        .await;
    assert_eq!(lue["editable"], true, "l'appel d'aujourd'hui : {lue}");
    refuse(
        banc.appeler("POST", FEUILLES, &ecole.enseignant, demande(1).await)
            .await,
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
}
