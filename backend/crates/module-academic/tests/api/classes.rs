use serde_json::{Value, json};
use uuid::Uuid;

use crate::{appel, detail, direction, elements, executer, matiere, noms, preparer, refus};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_se_cree_avec_ses_cours_obligatoires_et_son_nom_usuel() {
    let (banc, ecole) = preparer().await;
    let classe = direction(
        &banc,
        "POST",
        "/classes",
        Some(json!({
            "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": " Bis ",
            "capacity": 45,
        })),
        201,
    )
    .await;
    assert_eq!(classe["display_name"], "1re Électronique Bis");
    assert_eq!(classe["academic_year_id"], json!(ecole.annee));
    assert_eq!(classe["grade"]["name"], "1re année secondaire");
    assert_eq!(classe["section"]["name"], "Électronique");
    assert_eq!(classe["capacity"], 45);
    assert_eq!(classe["student_count"], 0);
    assert_eq!(classe["homeroom_teacher"], Value::Null);
    assert_eq!(classe["version"], 1);

    let cours = direction(
        &banc,
        "GET",
        &format!("/classes/{}/subjects", classe["id"].as_str().unwrap()),
        None,
        200,
    )
    .await;
    assert_eq!(
        noms(elements(&cours), "/subject/name"),
        ["Français", "Informatique", "Mathématiques"]
    );
    assert!(
        elements(&cours)
            .iter()
            .all(|c| c["is_optional"] == false && c["coefficient_override"].is_null())
    );
    assert_eq!(elements(&cours)[2]["coefficient"], "2.00");
    assert_eq!(banc.audits("academic.class_created").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_donne_effectif_et_titulaire_et_se_filtre() {
    let (banc, ecole) = preparer().await;
    let liste = direction(&banc, "GET", "/classes", None, 200).await;
    let classes = elements(&liste);
    assert_eq!(
        noms(classes, "/display_name"),
        ["1re Électronique A", "1re Électronique B"]
    );
    assert_eq!(classes[0]["student_count"], 4);
    assert_eq!(classes[0]["homeroom_teacher"], Value::Null);
    assert_eq!(classes[0]["course_count"], 3);
    assert_eq!(
        classes[1]["homeroom_teacher"],
        json!({ "id": ecole.enseignant_b_id, "display_name": "Ngoy Henri" })
    );
    // Recherche sans accents, filtres vides ignorés.
    let chemin = format!(
        "/classes?year_id={}&grade_id=&q=electronique%20b",
        ecole.annee
    );
    let liste = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(elements(&liste).len(), 1);
    let autre_grade = direction(
        &banc,
        "GET",
        &format!("/classes?grade_id={}", Uuid::now_v7()),
        None,
        200,
    )
    .await;
    assert!(elements(&autre_grade).is_empty());

    let eleves = direction(
        &banc,
        "GET",
        &format!("/classes/{}/students", ecole.classe_a),
        None,
        200,
    )
    .await;
    assert_eq!(
        noms(elements(&eleves), "/student/display_name"),
        [
            "Ilunga Chantal",
            "Kabila Aline",
            "Mbuyi Benoît",
            "Tshibangu David"
        ]
    );
    assert_eq!(elements(&eleves)[0]["enrollment_date"], "2026-09-07");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_annee_active_l_annee_doit_etre_precisee() {
    let (banc, ecole) = preparer().await;
    executer(
        &banc,
        "UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1",
        &[],
    )
    .await;
    let (statut, corps) = appel(&banc, &banc.directeur, "GET", "/classes", None).await;
    assert_eq!((statut, &corps["code"]), (409, &json!("NO_ACTIVE_YEAR")));
    let chemin = format!("/classes?year_id={}", ecole.annee);
    let liste = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(
        elements(&liste).len(),
        2,
        "une année close reste consultable"
    );
    let saisie = json!({
        "academic_year_id": ecole.annee, "grade_id": ecole.grade,
        "section_id": ecole.section, "parallel_code": "C",
    });
    refus(&banc, "POST", "/classes", saisie, (409, "YEAR_CLOSED")).await;
    let modification = json!({
        "section_id": ecole.section, "parallel_code": "A", "version": 1,
    });
    let chemin = format!("/classes/{}", ecole.classe_a);
    refus(&banc, "PUT", &chemin, modification, (409, "YEAR_CLOSED")).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_est_unique_par_annee_grade_section_et_parallele() {
    let (banc, ecole) = preparer().await;
    let mut saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "a",
    });
    let corps = refus(
        &banc,
        "POST",
        "/classes",
        saisie.clone(),
        (409, "CLASS_ALREADY_EXISTS"),
    )
    .await;
    assert!(detail(&corps, "parallel_code"));
    assert_eq!(corps["data"]["class"]["id"], json!(ecole.classe_a));
    // Le nom est unique dans l'année et le campus.
    saisie["parallel_code"] = json!("C");
    saisie["display_name"] = json!("1RE électronique  A");
    let corps = refus(&banc, "POST", "/classes", saisie, (409, "CLASS_NAME_TAKEN")).await;
    assert!(detail(&corps, "display_name"));

    // Deux créations simultanées : une seule aboutit.
    let saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "D",
    });
    let (premiere, seconde) = tokio::join!(
        appel(
            &banc,
            &banc.directeur,
            "POST",
            "/classes",
            Some(saisie.clone())
        ),
        appel(
            &banc,
            &banc.directeur,
            "POST",
            "/classes",
            Some(saisie.clone())
        ),
    );
    let mut statuts = [premiere.0, seconde.0];
    statuts.sort_unstable();
    assert_eq!(statuts, [201, 409]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_section_est_exigee_proposee_et_active() {
    let (banc, ecole) = preparer().await;
    let sans_section = json!({ "grade_id": ecole.grade, "parallel_code": "C" });
    let corps = refus(
        &banc,
        "POST",
        "/classes",
        sans_section,
        (422, "SECTION_REQUIRED"),
    )
    .await;
    assert!(detail(&corps, "section_id"));
    let autre = direction(
        &banc,
        "POST",
        "/sections",
        Some(json!({ "code": "COM", "name": "Commerciale" })),
        201,
    )
    .await;
    let mut saisie = json!({
        "grade_id": ecole.grade, "section_id": autre["id"], "parallel_code": "C",
    });
    refus(
        &banc,
        "POST",
        "/classes",
        saisie.clone(),
        (422, "SECTION_NOT_OFFERED"),
    )
    .await;
    let chemin = format!("/sections/{}", ecole.section);
    let desactivee =
        json!({ "code": "ELEC", "name": "Électronique", "active": false, "version": 1 });
    direction(&banc, "PUT", &chemin, Some(desactivee), 200).await;
    saisie["section_id"] = json!(ecole.section);
    refus(&banc, "POST", "/classes", saisie, (422, "SECTION_INACTIVE")).await;
    // Une classe existante de cette section reste modifiable.
    let modification = json!({
        "section_id": ecole.section, "parallel_code": "A", "capacity": 50, "version": 1,
    });
    let chemin = format!("/classes/{}", ecole.classe_a);
    let classe = direction(&banc, "PUT", &chemin, Some(modification), 200).await;
    assert_eq!(classe["capacity"], 50);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_saisie_d_une_classe_est_controlee_en_une_fois() {
    let (banc, ecole) = preparer().await;
    let corps = refus(
        &banc,
        "POST",
        "/classes",
        json!({ "parallel_code": " ", "capacity": 0, "campus_id": Uuid::now_v7() }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    for champ in ["grade_id", "parallel_code", "capacity", "campus_id"] {
        assert!(detail(&corps, champ), "{champ} : {corps}");
    }
    let grade = direction(
        &banc,
        "PUT",
        &format!("/grades/{}", ecole.grade),
        Some(json!({
            "code": "S1", "name": "1re année secondaire", "active": false, "version": 1,
        })),
        200,
    )
    .await;
    assert_eq!(grade["active"], false);
    let saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
    });
    refus(&banc, "POST", "/classes", saisie, (422, "GRADE_INACTIVE")).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_nouvelle_classe_rejoint_le_campus_principal() {
    let (banc, ecole) = preparer().await;
    let campus = Uuid::now_v7();
    executer(
        &banc,
        "INSERT INTO campuses (id, tenant_id, code, name, is_main)
         VALUES ($2, $1, 'PRINC', 'Site principal', true)",
        &[campus],
    )
    .await;
    let classe = direction(
        &banc,
        "POST",
        "/classes",
        Some(json!({
            "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
        })),
        201,
    )
    .await;
    assert_eq!(
        classe["campus"],
        json!({ "id": campus, "name": "Site principal" })
    );
    // Le campus ferme : la classe le garde, une nouvelle classe ne peut plus
    // le choisir.
    executer(
        &banc,
        "UPDATE campuses SET active = false WHERE tenant_id = $1",
        &[],
    )
    .await;
    let mut saisie = json!({
        "section_id": ecole.section, "parallel_code": "C", "campus_id": campus, "capacity": 30,
        "version": 1,
    });
    let chemin = format!("/classes/{}", classe["id"].as_str().unwrap());
    let classe = direction(&banc, "PUT", &chemin, Some(saisie.clone()), 200).await;
    assert_eq!(classe["campus"]["id"], json!(campus));
    saisie["grade_id"] = json!(ecole.grade);
    saisie["parallel_code"] = json!("D");
    let corps = refus(&banc, "POST", "/classes", saisie, (422, "VALIDATION_ERROR")).await;
    assert!(detail(&corps, "campus_id"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn modifier_une_classe_exige_la_derniere_version() {
    let (banc, ecole) = preparer().await;
    let chemin = format!("/classes/{}", ecole.classe_a);
    let saisie = json!({
        "section_id": ecole.section, "parallel_code": "A", "display_name": "1re Élec A",
        "capacity": 42, "status": "locked", "version": 1,
    });
    let classe = direction(&banc, "PUT", &chemin, Some(saisie.clone()), 200).await;
    assert_eq!(classe["display_name"], "1re Élec A");
    assert_eq!(classe["status"], "locked");
    assert_eq!(classe["version"], 2);
    refus(&banc, "PUT", &chemin, saisie, (409, "VERSION_CONFLICT")).await;
    let lue = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(lue["display_name"], "1re Élec A");
    assert_eq!(banc.audits("academic.class_updated").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_grade_et_la_section_ne_changent_que_sur_une_classe_vierge() {
    let (banc, ecole) = preparer().await;
    let commerciale = direction(
        &banc,
        "POST",
        "/sections",
        Some(json!({ "code": "COM", "name": "Commerciale", "grade_ids": [ecole.grade] })),
        201,
    )
    .await;
    let compta = matiere(&banc, "COMPTA", "Comptabilité", "3").await;
    direction(
        &banc,
        "PUT",
        "/offerings",
        Some(json!({
            "grade_id": ecole.grade, "section_id": commerciale["id"],
            "items": [{ "subject_id": compta }],
        })),
        200,
    )
    .await;
    let mut saisie = json!({
        "section_id": commerciale["id"], "parallel_code": "A", "version": 1,
    });
    let chemin = format!("/classes/{}", ecole.classe_a);
    refus(&banc, "PUT", &chemin, saisie.clone(), (409, "CLASS_IN_USE")).await;

    let vierge = direction(
        &banc,
        "POST",
        "/classes",
        Some(json!({
            "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
        })),
        201,
    )
    .await;
    saisie["parallel_code"] = json!("C");
    let chemin = format!("/classes/{}", vierge["id"].as_str().unwrap());
    let classe = direction(&banc, "PUT", &chemin, Some(saisie), 200).await;
    assert_eq!(classe["display_name"], "1re Commerciale C");
    let cours = direction(&banc, "GET", &format!("{chemin}/subjects"), None, 200).await;
    assert_eq!(noms(elements(&cours), "/subject/name"), ["Comptabilité"]);
    assert_eq!(elements(&cours)[0]["coefficient"], "3.00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_vide_s_archive_et_se_rouvre() {
    let (banc, ecole) = preparer().await;
    let corps = refus(
        &banc,
        "POST",
        &format!("/classes/{}/archive", ecole.classe_a),
        json!({}),
        (409, "CLASS_HAS_STUDENTS"),
    )
    .await;
    assert!(corps["message"].as_str().unwrap().starts_with("4 élève(s)"));

    let saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
    });
    let classe = direction(&banc, "POST", "/classes", Some(saisie.clone()), 201).await;
    let chemin = format!("/classes/{}", classe["id"].as_str().unwrap());
    refus(
        &banc,
        "POST",
        &format!("{chemin}/archive"),
        json!({ "version": 9 }),
        (409, "VERSION_CONFLICT"),
    )
    .await;
    let archivee = direction(&banc, "POST", &format!("{chemin}/archive"), None, 200).await;
    assert_eq!(archivee["status"], "archived");
    // Absente des listes courantes, consultable à la demande.
    let liste = direction(&banc, "GET", "/classes", None, 200).await;
    assert_eq!(elements(&liste).len(), 2);
    let liste = direction(&banc, "GET", "/classes?status=archived", None, 200).await;
    assert_eq!(elements(&liste).len(), 1);
    let corps = refus(
        &banc,
        "POST",
        "/classes",
        saisie,
        (409, "CLASS_ALREADY_EXISTS"),
    )
    .await;
    assert_eq!(corps["data"]["class"]["status"], "archived");
    let rouverte = json!({
        "section_id": ecole.section, "parallel_code": "C", "status": "active", "version": 2,
    });
    let classe = direction(&banc, "PUT", &chemin, Some(rouverte), 200).await;
    assert_eq!(classe["status"], "active");
    assert_eq!(banc.audits("academic.class_archived").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_garde_toujours_un_campus() {
    let (banc, ecole) = preparer().await;
    let (principal, annexe) = (Uuid::now_v7(), Uuid::now_v7());
    executer(
        &banc,
        "INSERT INTO campuses (id, tenant_id, code, name, is_main)
         VALUES ($2, $1, 'PRINC', 'Principal', true), ($3, $1, 'ANNEXE', 'Annexe', false)",
        &[principal, annexe],
    )
    .await;
    let chemin = format!("/classes/{}", ecole.classe_a);
    let modifier = async |campus: Value, version: i64| {
        let saisie = json!({
            "section_id": ecole.section, "parallel_code": "A", "campus_id": campus,
            "version": version,
        });
        direction(&banc, "PUT", &chemin, Some(saisie), 200).await["campus"]["id"].clone()
    };
    // Sans campus jusque-là, elle rejoint le principal ; ne rien dire garde le sien.
    assert_eq!(modifier(Value::Null, 1).await, json!(principal));
    assert_eq!(modifier(json!(annexe), 2).await, json!(annexe));
    assert_eq!(modifier(Value::Null, 3).await, json!(annexe));
    let lue = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(lue["several_campuses"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_se_trie_par_ses_colonnes() {
    let (banc, _) = preparer().await;
    for (tri, attendu) in [
        ("display_name", ["1re Électronique A", "1re Électronique B"]),
        (
            "-display_name",
            ["1re Électronique B", "1re Électronique A"],
        ),
        (
            "student_count",
            ["1re Électronique B", "1re Électronique A"],
        ),
        // Sans titulaire d'abord : c'est ce qui reste à faire.
        (
            "homeroom_teacher",
            ["1re Électronique A", "1re Électronique B"],
        ),
        (
            "-homeroom_teacher",
            ["1re Électronique B", "1re Électronique A"],
        ),
    ] {
        let liste = direction(&banc, "GET", &format!("/classes?sort={tri}"), None, 200).await;
        assert_eq!(noms(elements(&liste), "/display_name"), attendu, "{tri}");
    }
    let (statut, corps) = appel(
        &banc,
        &banc.directeur,
        "GET",
        "/classes?sort=campus_id",
        None,
    )
    .await;
    assert_eq!((statut, detail(&corps, "sort")), (422, true), "{corps}");
    let matieres = direction(
        &banc,
        "GET",
        "/subjects?sort=-default_coefficient",
        None,
        200,
    )
    .await;
    assert_eq!(
        noms(elements(&matieres), "/name"),
        ["Mathématiques", "Informatique", "Français"]
    );
}
