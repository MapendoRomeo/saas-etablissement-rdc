//! Permissions, isolation entre établissements et périmètre de lecture.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::{appel, direction, elements, executer, noms, preparer};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn sans_la_permission_l_acces_est_refuse() {
    let (banc, ecole) = preparer().await;
    let sans_role = banc.compte_sans_role().await;
    let lectures = [
        "/structure".to_string(),
        "/classes".into(),
        format!("/classes/{}", ecole.classe_a),
        format!("/classes/{}/students", ecole.classe_a),
        format!("/classes/{}/subjects", ecole.classe_a),
        "/subjects".into(),
        "/offerings".into(),
        "/class-settings".into(),
    ];
    for chemin in &lectures {
        for compte in [&sans_role, &ecole.parent] {
            let (statut, corps) = appel(&banc, compte, "GET", chemin, None).await;
            assert_eq!(
                (statut, &corps["code"]),
                (403, &json!("FORBIDDEN")),
                "{chemin}"
            );
        }
    }
    let ecritures = [
        ("POST", "/structure/initialize".to_string()),
        ("POST", "/cycles".into()),
        ("PUT", format!("/cycles/{}", ecole.cycle)),
        ("POST", "/grades".into()),
        ("PUT", format!("/grades/{}", ecole.grade)),
        ("POST", "/sections".into()),
        ("PUT", format!("/sections/{}", ecole.section)),
        ("POST", "/classes".into()),
        ("PUT", format!("/classes/{}", ecole.classe_a)),
        ("POST", format!("/classes/{}/archive", ecole.classe_a)),
        ("POST", format!("/classes/{}/subjects", ecole.classe_a)),
        (
            "POST",
            format!("/classes/{}/subjects/apply-offering", ecole.classe_a),
        ),
        ("PUT", format!("/class-subjects/{}", ecole.cours_a[0])),
        (
            "POST",
            format!("/class-subjects/{}/deactivate", ecole.cours_a[0]),
        ),
        ("POST", "/subjects".into()),
        ("PUT", format!("/subjects/{}", ecole.matieres[0])),
        ("PUT", "/offerings".into()),
        ("POST", "/offerings/copy".into()),
    ];
    let comptable = banc.compte("COMPTABLE").await;
    for (methode, chemin) in &ecritures {
        for compte in [&ecole.enseignant, &comptable] {
            let (statut, _) = appel(&banc, compte, methode, chemin, Some(json!({}))).await;
            assert_eq!(statut, 403, "{methode} {chemin}");
        }
    }
    // Le préfet des études tient la structure et les classes.
    let prefet = banc.compte("PREFET_ETUDES").await;
    let saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
    });
    let (statut, _) = appel(&banc, &prefet, "POST", "/classes", Some(saisie)).await;
    assert_eq!(statut, 201);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_ni_ne_cite_rien() {
    let (banc, ecole) = preparer().await;
    let (_, voisin) = banc.autre_etablissement().await;
    let version = json!({ "version": 1, "code": "X", "name": "X", "parallel_code": "X" });
    let chemins = [
        ("GET", format!("/classes/{}", ecole.classe_a)),
        ("GET", format!("/classes/{}/students", ecole.classe_a)),
        ("GET", format!("/classes/{}/subjects", ecole.classe_a)),
        ("GET", format!("/classes?year_id={}", ecole.annee)),
        ("GET", format!("/offerings?year_id={}", ecole.annee)),
        ("PUT", format!("/classes/{}", ecole.classe_a)),
        ("POST", format!("/classes/{}/archive", ecole.classe_a)),
        ("POST", format!("/classes/{}/subjects", ecole.classe_a)),
        ("PUT", format!("/class-subjects/{}", ecole.cours_a[0])),
        (
            "POST",
            format!("/class-subjects/{}/deactivate", ecole.cours_a[0]),
        ),
        ("PUT", format!("/cycles/{}", ecole.cycle)),
        ("PUT", format!("/grades/{}", ecole.grade)),
        ("PUT", format!("/sections/{}", ecole.section)),
        ("PUT", format!("/subjects/{}", ecole.matieres[0])),
        ("GET", "/classes/pas-un-identifiant".into()),
    ];
    for (methode, chemin) in &chemins {
        let corps = (*methode != "GET").then(|| version.clone());
        let (statut, corps) = appel(&banc, &voisin, methode, chemin, corps).await;
        assert_eq!(
            (statut, &corps["code"]),
            (404, &json!("NOT_FOUND")),
            "{methode} {chemin}"
        );
    }
    let (_, structure) = appel(&banc, &voisin, "GET", "/structure", None).await;
    assert_eq!(structure["sections"], json!([]));
    let (_, matieres) = appel(&banc, &voisin, "GET", "/subjects", None).await;
    assert!(elements(&matieres).is_empty());

    // Citer l'identifiant d'un autre établissement équivaut à un inconnu.
    let citations = [
        (
            "/cycles",
            json!({ "education_level_id": ecole.niveau, "code": "X", "name": "X" }),
        ),
        (
            "/grades",
            json!({ "cycle_id": ecole.cycle, "code": "X", "name": "X" }),
        ),
        (
            "/sections",
            json!({ "grade_ids": [ecole.grade], "code": "X", "name": "X" }),
        ),
        (
            "/classes",
            json!({ "academic_year_id": ecole.annee, "parallel_code": "X" }),
        ),
    ];
    for (chemin, saisie) in citations {
        let (statut, corps) = appel(&banc, &voisin, "POST", chemin, Some(saisie)).await;
        assert_eq!(
            (statut, &corps["code"]),
            (422, &json!("VALIDATION_ERROR")),
            "{chemin} : {corps}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_ne_voit_que_ses_classes() {
    let (banc, ecole) = preparer().await;
    // Enseigne en A ; sa collègue est titulaire de B et enseigne en A.
    let (_, liste) = appel(&banc, &ecole.enseignant, "GET", "/classes", None).await;
    assert_eq!(
        noms(elements(&liste), "/display_name"),
        ["1re Électronique A"]
    );
    let (_, liste) = appel(&banc, &ecole.enseignant_b, "GET", "/classes", None).await;
    assert_eq!(elements(&liste).len(), 2);
    let base = format!("/classes/{}", ecole.classe_b);
    for chemin in [
        base.clone(),
        format!("{base}/students"),
        format!("{base}/subjects"),
    ] {
        let (statut, _) = appel(&banc, &ecole.enseignant, "GET", &chemin, None).await;
        assert_eq!(statut, 404, "{chemin}");
    }
    let chemin = format!("/classes/{}/students", ecole.classe_a);
    let (statut, eleves) = appel(&banc, &ecole.enseignant, "GET", &chemin, None).await;
    assert_eq!((statut, elements(&eleves).len()), (200, 4));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_ne_voit_que_sa_classe_et_lui_meme() {
    let (banc, ecole) = preparer().await;
    let (_, liste) = appel(&banc, &ecole.eleve, "GET", "/classes", None).await;
    assert_eq!(
        noms(elements(&liste), "/display_name"),
        ["1re Électronique A"]
    );
    let chemin = format!("/classes/{}/students", ecole.classe_a);
    let (statut, eleves) = appel(&banc, &ecole.eleve, "GET", &chemin, None).await;
    assert_eq!(statut, 200);
    assert_eq!(
        noms(elements(&eleves), "/student/display_name"),
        ["Kabila Aline"]
    );
    let chemin = format!("/classes/{}/students", ecole.classe_b);
    let (statut, _) = appel(&banc, &ecole.eleve, "GET", &chemin, None).await;
    assert_eq!(statut, 404);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_section_n_ecrit_que_dans_sa_portee() {
    let (banc, ecole) = preparer().await;
    let commerciale = direction(
        &banc,
        "POST",
        "/sections",
        Some(json!({ "code": "COM", "name": "Commerciale", "grade_ids": [ecole.grade] })),
        201,
    )
    .await;
    let section: Uuid = serde_json::from_value(commerciale["id"].clone()).expect("uuid");
    let prefet = banc.compte("PREFET_ETUDES").await;
    executer(
        &banc,
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), $1, a.id, 'section', $3
         FROM membership_role_assignments a
         WHERE a.tenant_id = $1 AND a.membership_id = $2",
        &[prefet.membership_id, section],
    )
    .await;
    let (_, liste) = appel(&banc, &prefet, "GET", "/classes", None).await;
    assert!(elements(&liste).is_empty(), "aucune classe commerciale");
    let mut saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
    });
    let (statut, _) = appel(&banc, &prefet, "POST", "/classes", Some(saisie.clone())).await;
    assert_eq!(statut, 403, "hors de sa section");
    saisie["section_id"] = json!(section);
    let (statut, classe) = appel(&banc, &prefet, "POST", "/classes", Some(saisie)).await;
    assert_eq!(statut, 201, "{classe}");
    let chemin = format!("/classes/{}", ecole.classe_a);
    let (statut, _) = appel(&banc, &prefet, "PUT", &chemin, {
        Some(json!({ "section_id": ecole.section, "parallel_code": "A", "version": 1 }))
    })
    .await;
    assert_eq!(statut, 404);
    // Le refus n'a rien laissé en base.
    let (_, liste) = appel(&banc, &prefet, "GET", "/classes?status=all", None).await;
    assert_eq!(
        noms(elements(&liste), "/display_name"),
        ["1re Commerciale C"]
    );
    assert_eq!(classe["homeroom_teacher"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_ne_change_ni_les_offres_des_autres_ni_la_structure() {
    let (banc, ecole) = preparer().await;
    let prefet = banc.compte("PREFET_ETUDES").await;
    let limiter = async |type_portee: &'static str, cible: Uuid| {
        executer(
            &banc,
            "DELETE FROM membership_role_scopes WHERE tenant_id = $1",
            &[],
        )
        .await;
        sqlx::query(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), $1, id, $3, $4 FROM membership_role_assignments
             WHERE tenant_id = $1 AND membership_id = $2",
        )
        .bind(banc.tenant)
        .bind(prefet.membership_id)
        .bind(type_portee)
        .bind(cible)
        .execute(&banc.admin)
        .await
        .expect("portée");
    };
    let lire = || async {
        let chemin = format!(
            "/offerings?grade_id={}&section_id={}",
            ecole.grade, ecole.section
        );
        direction(&banc, "GET", &chemin, None, 200).await
    };
    let saisie = |lue: &Value, coefficient: &str| {
        let versions: serde_json::Map<String, Value> = elements(lue)
            .iter()
            .map(|o| {
                (
                    o["id"].as_str().expect("id").to_owned(),
                    o["version"].clone(),
                )
            })
            .collect();
        json!({
            "grade_id": ecole.grade, "section_id": ecole.section, "versions": versions,
            "items": ecole.matieres.iter()
                .map(|matiere| json!({ "subject_id": matiere, "coefficient": coefficient }))
                .collect::<Vec<_>>(),
        })
    };

    // Une classe ne suffit pas : l'offre fixe le coefficient de tout le grade.
    limiter("class", ecole.classe_a).await;
    let (statut, corps) = appel(
        &banc,
        &prefet,
        "PUT",
        "/offerings",
        Some(saisie(&lire().await, "9")),
    )
    .await;
    assert_eq!(statut, 403, "{corps}");
    for (chemin, corps) in [
        (
            "/subjects",
            json!({ "code": "LAT", "name": "Latin", "default_coefficient": "1" }),
        ),
        (
            "/sections",
            json!({ "code": "LIT", "name": "Littéraire", "grade_ids": [] }),
        ),
        (
            "/offerings/copy",
            json!({ "from_year_id": ecole.annee, "academic_year_id": ecole.annee }),
        ),
    ] {
        let (statut, corps) = appel(&banc, &prefet, "POST", chemin, Some(corps)).await;
        assert_eq!(statut, 403, "{chemin} : {corps}");
    }
    // Sa section, son grade ou son niveau : il fixe les coefficients.
    for (rang, (type_portee, cible)) in [
        ("section", ecole.section),
        ("grade", ecole.grade),
        ("education_level", ecole.niveau),
    ]
    .into_iter()
    .enumerate()
    {
        limiter(type_portee, cible).await;
        let demande = saisie(&lire().await, &(rang + 2).to_string());
        let (statut, corps) = appel(&banc, &prefet, "PUT", "/offerings", Some(demande)).await;
        assert_eq!(statut, 200, "{type_portee} : {corps}");
    }
}
