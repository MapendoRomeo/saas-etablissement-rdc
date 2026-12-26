use serde_json::json;

use crate::{appel, detail, direction, elements, executer, matiere, noms, preparer, refus};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_structure_se_lit_en_arbre_avec_les_sections_de_chaque_grade() {
    let (banc, ecole) = preparer().await;
    let structure = direction(&banc, "GET", "/structure", None, 200).await;
    let niveaux = structure["levels"].as_array().expect("niveaux");
    assert_eq!(
        noms(niveaux, "/code"),
        ["maternelle", "primaire", "secondaire"]
    );
    let grade = &structure["levels"][2]["cycles"][0]["grades"][0];
    assert_eq!(grade["id"], json!(ecole.grade));
    assert_eq!(grade["requires_section"], true);
    assert_eq!(grade["section_ids"], json!([ecole.section]));
    assert_eq!(grade["class_count"], 2);
    assert_eq!(structure["sections"][0]["name"], "Électronique");
    assert_eq!(structure["sections"][0]["version"], 1);
    // Un enseignant lit la structure, il ne la modifie pas.
    let (statut, _) = appel(&banc, &ecole.enseignant, "GET", "/structure", None).await;
    assert_eq!(statut, 200);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn initialiser_propose_la_structure_usuelle_sans_ecraser_l_existant() {
    let (banc, _) = preparer().await;
    let tous = json!({ "levels": ["maternelle", "primaire", "secondaire"] });
    let corps = direction(
        &banc,
        "POST",
        "/structure/initialize",
        Some(tous.clone()),
        200,
    )
    .await;
    assert_eq!(corps["created"], json!({ "cycles": 6, "grades": 15 }));
    let primaire = &corps["levels"][1]["cycles"];
    assert_eq!(primaire.as_array().map(Vec::len), Some(3));
    assert_eq!(primaire[1]["name"], "Degré moyen");
    assert_eq!(primaire[1]["grades"][0]["name"], "3e primaire");
    let humanites = corps["levels"][2]["cycles"]
        .as_array()
        .and_then(|cycles| cycles.iter().find(|cycle| cycle["code"] == "HUM"))
        .expect("humanités")
        .clone();
    assert!(
        humanites["grades"]
            .as_array()
            .is_some_and(|g| g.len() == 4 && g.iter().all(|g| g["requires_section"] == true))
    );
    // Le cycle déjà présent dans l'école est conservé, sans section ajoutée.
    assert!(noms(corps["levels"][2]["cycles"].as_array().unwrap(), "/code").contains(&"LONG"));
    assert_eq!(corps["sections"].as_array().map(Vec::len), Some(1));

    // L'école renomme un grade : une nouvelle initialisation n'y touche pas.
    let grade = &primaire[1]["grades"][0];
    let chemin = format!("/grades/{}", grade["id"].as_str().unwrap());
    let renomme = json!({ "code": "3P", "name": "Troisième année", "version": 1 });
    direction(&banc, "PUT", &chemin, Some(renomme), 200).await;
    let corps = direction(&banc, "POST", "/structure/initialize", Some(tous), 200).await;
    assert_eq!(corps["created"], json!({ "cycles": 0, "grades": 0 }));
    assert_eq!(
        corps["levels"][1]["cycles"][1]["grades"][0]["name"],
        "Troisième année"
    );
    assert_eq!(banc.audits("academic.structure_initialized").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn initialiser_refuse_un_niveau_inconnu_ou_non_active() {
    let (banc, _) = preparer().await;
    executer(
        &banc,
        "DELETE FROM tenant_education_levels WHERE tenant_id = $1 AND level_code = 'maternelle'",
        &[],
    )
    .await;
    for levels in [json!([]), json!(["maternelle"]), json!(["universitaire"])] {
        let corps = refus(
            &banc,
            "POST",
            "/structure/initialize",
            json!({ "levels": levels }),
            (422, "VALIDATION_ERROR"),
        )
        .await;
        assert!(detail(&corps, "levels"), "{corps}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cycle_et_ses_grades_se_creent_et_se_modifient() {
    let (banc, ecole) = preparer().await;
    let corps = refus(
        &banc,
        "POST",
        "/cycles",
        json!({ "code": " ", "name": "", "sequence": 0 }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    for champ in ["code", "name", "sequence", "education_level_id"] {
        assert!(detail(&corps, champ), "{champ} : {corps}");
    }
    let cycle = direction(
        &banc,
        "POST",
        "/cycles",
        Some(json!({ "education_level_id": ecole.niveau, "code": "court", "name": "Cycle court" })),
        201,
    )
    .await;
    assert_eq!(
        (cycle["code"].as_str(), cycle["sequence"].as_i64()),
        (Some("COURT"), Some(2))
    );
    let doublon =
        json!({ "education_level_id": ecole.niveau, "code": "COURT", "name": "Autre cycle" });
    let corps = refus(
        &banc,
        "POST",
        "/cycles",
        doublon,
        (409, "CODE_ALREADY_USED"),
    )
    .await;
    assert!(detail(&corps, "code"));

    let chemin = format!("/cycles/{}", cycle["id"].as_str().unwrap());
    let saisie =
        json!({ "code": "COURT", "name": "Cycle professionnel", "active": false, "version": 1 });
    let cycle_modifie = direction(&banc, "PUT", &chemin, Some(saisie.clone()), 200).await;
    assert_eq!(cycle_modifie["name"], "Cycle professionnel");
    assert_eq!(cycle_modifie["active"], false);
    assert_eq!(cycle_modifie["version"], 2);
    refus(&banc, "PUT", &chemin, saisie, (409, "VERSION_CONFLICT")).await;

    let grade = direction(
        &banc,
        "POST",
        "/grades",
        Some(json!({
            "cycle_id": cycle["id"], "code": "P1", "name": "1re professionnelle",
            "requires_section": true, "section_ids": [ecole.section],
        })),
        201,
    )
    .await;
    assert_eq!(grade["section_ids"], json!([ecole.section]));
    assert_eq!(banc.audits("academic.cycle_saved").await, 2);
    assert_eq!(banc.audits("academic.grade_saved").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_grade_garde_son_niveau_et_ses_sections_utilisees() {
    let (banc, ecole) = preparer().await;
    let structure = direction(
        &banc,
        "POST",
        "/structure/initialize",
        Some(json!({ "levels": ["primaire", "secondaire"] })),
        200,
    )
    .await;
    let primaire = &structure["levels"][1]["cycles"][0];
    // Pas de section hors du secondaire (BR-ACD-04).
    let corps = refus(
        &banc,
        "POST",
        "/grades",
        json!({
            "cycle_id": primaire["id"], "code": "0P", "name": "Préparatoire",
            "requires_section": true, "section_ids": [ecole.section],
        }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert!(detail(&corps, "requires_section") && detail(&corps, "section_ids"));

    let chemin = format!("/grades/{}", ecole.grade);
    let base = json!({ "code": "S1", "name": "1re année secondaire", "version": 1 });
    // Déplacer le grade vers un autre niveau est refusé, dans le niveau admis.
    let mut saisie = base.clone();
    saisie["cycle_id"] = primaire["id"].clone();
    let corps = refus(&banc, "PUT", &chemin, saisie, (422, "VALIDATION_ERROR")).await;
    assert!(detail(&corps, "cycle_id"));
    // La section a deux classes en cours : elle reste proposée.
    let mut saisie = base.clone();
    saisie["section_ids"] = json!([]);
    refus(&banc, "PUT", &chemin, saisie, (409, "SECTION_IN_USE")).await;
    let humanites = structure["levels"][2]["cycles"]
        .as_array()
        .and_then(|cycles| cycles.iter().find(|cycle| cycle["code"] == "HUM"))
        .expect("humanités");
    let mut saisie = base;
    saisie["cycle_id"] = humanites["id"].clone();
    let grade = direction(&banc, "PUT", &chemin, Some(saisie), 200).await;
    assert_eq!(grade["cycle_id"], humanites["id"]);
    assert_eq!(grade["section_ids"], json!([ecole.section]), "inchangées");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn exiger_une_section_est_refuse_si_des_classes_n_en_ont_pas() {
    let (banc, ecole) = preparer().await;
    let grade = direction(
        &banc,
        "POST",
        "/grades",
        Some(json!({ "cycle_id": ecole.cycle, "code": "S2", "name": "2e année secondaire" })),
        201,
    )
    .await;
    direction(
        &banc,
        "POST",
        "/classes",
        Some(json!({ "grade_id": grade["id"], "parallel_code": "A" })),
        201,
    )
    .await;
    let corps = refus(
        &banc,
        "PUT",
        &format!("/grades/{}", grade["id"].as_str().unwrap()),
        json!({ "code": "S2", "name": "2e année secondaire", "requires_section": true, "version": 1 }),
        (409, "GRADE_IN_USE"),
    )
    .await;
    assert!(detail(&corps, "requires_section"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_section_se_rattache_a_des_grades_et_porte_un_nom_unique() {
    let (banc, ecole) = preparer().await;
    let section = direction(
        &banc,
        "POST",
        "/sections",
        Some(json!({ "code": "bio", "name": "Biologie-Chimie", "grade_ids": [ecole.grade] })),
        201,
    )
    .await;
    assert_eq!(section["grade_ids"], json!([ecole.grade]));
    assert_eq!(section["sequence"], 2);
    // Même nom, sans tenir compte des accents ni de la casse.
    let corps = refus(
        &banc,
        "POST",
        "/sections",
        json!({ "code": "EL2", "name": "ELECTRONIQUE" }),
        (409, "NAME_ALREADY_USED"),
    )
    .await;
    assert!(detail(&corps, "name"));
    refus(
        &banc,
        "POST",
        "/sections",
        json!({ "code": "BIO", "name": "Autre" }),
        (409, "CODE_ALREADY_USED"),
    )
    .await;

    let chemin = format!("/sections/{}", section["id"].as_str().unwrap());
    let modifiee = direction(
        &banc,
        "PUT",
        &chemin,
        Some(json!({ "code": "BC", "name": "Biologie-Chimie", "grade_ids": [], "version": 1 })),
        200,
    )
    .await;
    assert_eq!(modifiee["grade_ids"], json!([]));
    refus(
        &banc,
        "PUT",
        &chemin,
        json!({ "code": "BC", "name": "Biologie-Chimie", "version": 1 }),
        (409, "VERSION_CONFLICT"),
    )
    .await;
    // Une section utilisée par des classes en cours ne quitte pas son grade.
    refus(
        &banc,
        "PUT",
        &format!("/sections/{}", ecole.section),
        json!({ "code": "ELEC", "name": "Électronique", "grade_ids": [], "version": 1 }),
        (409, "SECTION_IN_USE"),
    )
    .await;
    assert_eq!(banc.audits("academic.section_saved").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_section_exige_le_secondaire() {
    let (banc, _) = preparer().await;
    let (tenant, voisin) = banc.autre_etablissement().await;
    let saisie = json!({ "code": "ELEC", "name": "Électronique" });
    let (statut, section) = appel(&banc, &voisin, "POST", "/sections", Some(saisie.clone())).await;
    assert_eq!(statut, 201, "même code dans un autre établissement");
    assert_eq!(section["grade_ids"], json!([]));

    let (tenant_sans, sans_secondaire) = banc.autre_etablissement().await;
    assert_ne!(tenant, tenant_sans);
    sqlx::query(
        "DELETE FROM tenant_education_levels WHERE tenant_id = $1 AND level_code = 'secondaire'",
    )
    .bind(tenant_sans)
    .execute(&banc.admin)
    .await
    .expect("niveau retiré");
    let (statut, corps) = appel(&banc, &sans_secondaire, "POST", "/sections", Some(saisie)).await;
    assert_eq!(
        (statut, &corps["code"]),
        (422, &json!("SECONDARY_NOT_ACTIVE"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_matiere_a_un_code_unique_et_se_desactive() {
    let (banc, ecole) = preparer().await;
    let corps = refus(
        &banc,
        "POST",
        "/subjects",
        json!({ "code": "", "name": "", "default_coefficient": "0", "weekly_hours": "4,25" }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    for champ in ["code", "name", "default_coefficient", "weekly_hours"] {
        assert!(detail(&corps, champ), "{champ} : {corps}");
    }
    let id = matiere(&banc, "edu", "Éducation civique", "1,5").await;
    refus(
        &banc,
        "POST",
        "/subjects",
        json!({ "code": "math", "name": "Autre" }),
        (409, "CODE_ALREADY_USED"),
    )
    .await;
    // Tri et recherche sans accents.
    let liste = direction(&banc, "GET", "/subjects", None, 200).await;
    assert_eq!(
        noms(elements(&liste), "/name"),
        [
            "Éducation civique",
            "Français",
            "Informatique",
            "Mathématiques"
        ]
    );
    assert_eq!(elements(&liste)[0]["default_coefficient"], "1.50");
    let liste = direction(&banc, "GET", "/subjects?q=francais", None, 200).await;
    assert_eq!(elements(&liste)[0]["id"], json!(ecole.matieres[1]));
    assert_eq!(elements(&liste)[0]["offering_count"], 1);

    let chemin = format!("/subjects/{id}");
    let saisie = json!({
        "code": "EDU", "name": "Éducation civique et morale", "default_coefficient": 2,
        "weekly_hours": "1.5", "active": false, "version": 1,
    });
    let corps = direction(&banc, "PUT", &chemin, Some(saisie.clone()), 200).await;
    assert_eq!(corps["weekly_hours"], "1.5");
    refus(&banc, "PUT", &chemin, saisie, (409, "VERSION_CONFLICT")).await;
    let actives = direction(&banc, "GET", "/subjects?q=civique", None, 200).await;
    assert!(elements(&actives).is_empty());
    let toutes = direction(
        &banc,
        "GET",
        "/subjects?q=civique&include_inactive=true",
        None,
        200,
    )
    .await;
    assert_eq!(elements(&toutes)[0]["active"], false);
    assert_eq!(banc.audits("academic.subject_saved").await, 2);
}

/// BR-ACD-09 : ce qu'une année clôturée utilise se renomme, mais on le sait avant, et le
/// journal garde l'ancien nom.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn renommer_ce_qu_une_annee_cloturee_utilise_se_sait_avant_et_se_retrouve_au_journal() {
    let (banc, ecole) = preparer().await;
    let structure = direction(&banc, "GET", "/structure", None, 200).await;
    let cycle = &structure["levels"][2]["cycles"][0];
    for element in [cycle, &cycle["grades"][0], &structure["sections"][0]] {
        assert_eq!(element["closed_years"], json!([]), "année en cours");
    }
    let annee: String = sqlx::query_scalar(
        "UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1 RETURNING name",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("année clôturée");
    // Une matière jamais enseignée ne concerne aucune année passée.
    let neuve = matiere(&banc, "ARTS", "Arts", "1").await;

    let structure = direction(&banc, "GET", "/structure", None, 200).await;
    let cycle = &structure["levels"][2]["cycles"][0];
    for element in [cycle, &cycle["grades"][0], &structure["sections"][0]] {
        assert_eq!(element["closed_years"], json!([annee]), "{element}");
    }
    let matieres = direction(&banc, "GET", "/subjects", None, 200).await;
    for lue in elements(&matieres) {
        let attendues = if lue["id"] == json!(neuve) {
            json!([])
        } else {
            json!([annee])
        };
        assert_eq!(lue["closed_years"], attendues, "{lue}");
    }

    for (chemin, corps, action) in [
        (
            format!("/cycles/{}", ecole.cycle),
            json!({ "code": "HUM", "name": "Humanités", "version": 1 }),
            "academic.cycle_saved",
        ),
        (
            format!("/grades/{}", ecole.grade),
            json!({ "code": "1H", "name": "1re humanités", "version": 1 }),
            "academic.grade_saved",
        ),
        (
            format!("/sections/{}", ecole.section),
            json!({ "code": "ELN", "name": "Électronique appliquée", "version": 1 }),
            "academic.section_saved",
        ),
        (
            format!("/subjects/{}", ecole.matieres[0]),
            json!({ "code": "MAT", "name": "Mathématique", "version": 1 }),
            "academic.subject_saved",
        ),
    ] {
        direction(&banc, "PUT", &chemin, Some(corps.clone()), 200).await;
        let (avant, apres): (String, String) = sqlx::query_as(
            "SELECT before_data ->> 'name', after_data ->> 'name' FROM audit_events
             WHERE tenant_id = $1 AND action = $2 AND before_data IS NOT NULL",
        )
        .bind(banc.tenant)
        .bind(action)
        .fetch_one(&banc.admin)
        .await
        .expect("trace");
        assert_ne!(avant, apres, "{action}");
        assert_eq!(json!(apres), corps["name"]);
    }
}
