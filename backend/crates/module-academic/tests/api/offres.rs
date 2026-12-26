use serde_json::{Value, json};
use uuid::Uuid;

use crate::{detail, direction, elements, executer, matiere, noms, preparer, refus};

/// Versions actives d'une liste d'offres, telles qu'un client les renvoie.
fn versions(offres: &Value) -> Value {
    let mut versions = json!({});
    for offre in elements(offres) {
        versions[offre["id"].as_str().expect("identifiant")] = offre["version"].clone();
    }
    versions
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_offre_se_remplace_et_garde_les_cours_des_classes() {
    let (banc, ecole) = preparer().await;
    let physique = matiere(&banc, "PHY", "Physique", "3").await;
    let chemin = format!(
        "/offerings?grade_id={}&section_id={}",
        ecole.grade, ecole.section
    );
    let lue = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(elements(&lue).len(), 3);
    // Mathématiques change de poids, Français reste, Informatique (utilisée)
    // part, Physique arrive avec le coefficient proposé par la matière.
    let saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "versions": versions(&lue),
        "items": [
            { "subject_id": ecole.matieres[0], "coefficient": "5", "weekly_hours": "6" },
            { "subject_id": ecole.matieres[1], "coefficient": "1", "weekly_hours": "4" },
            { "subject_id": physique },
        ],
    });
    let corps = direction(&banc, "PUT", "/offerings", Some(saisie.clone()), 200).await;
    assert_eq!(
        noms(elements(&corps), "/subject/name"),
        ["Français", "Mathématiques", "Physique"]
    );
    assert_eq!(elements(&corps)[2]["coefficient"], "3.00");
    assert_eq!(
        (
            &corps["removed"],
            &corps["deactivated"],
            &corps["courses_added"]
        ),
        (&json!(0), &json!(1), &json!(0))
    );
    // Français n'a pas changé : sa version non plus.
    assert_eq!(elements(&corps)[0]["version"], 1);
    assert_eq!(elements(&corps)[1]["version"], 2);
    // Un remplacement fondé sur l'ancienne lecture est refusé.
    refus(
        &banc,
        "PUT",
        "/offerings",
        saisie,
        (409, "VERSION_CONFLICT"),
    )
    .await;

    // Les classes suivent le nouveau coefficient et gardent leurs cours.
    let cours = direction(
        &banc,
        "GET",
        &format!("/classes/{}/subjects", ecole.classe_a),
        None,
        200,
    )
    .await;
    assert_eq!(
        noms(elements(&cours), "/subject/name"),
        ["Français", "Mathématiques", "Informatique"]
    );
    assert_eq!(elements(&cours)[1]["coefficient"], "5.00");

    // Retirer Physique, que personne n'utilise, supprime l'offre.
    let saisie = json!({
        "grade_id": ecole.grade, "section_id": ecole.section, "versions": versions(&corps),
        "items": [
            { "subject_id": ecole.matieres[0], "coefficient": "5", "weekly_hours": "6" },
            { "subject_id": ecole.matieres[1], "coefficient": "1", "weekly_hours": "4" },
        ],
    });
    let corps = direction(&banc, "PUT", "/offerings", Some(saisie), 200).await;
    assert_eq!(
        (&corps["removed"], &corps["deactivated"]),
        (&json!(1), &json!(0))
    );
    let toutes = direction(
        &banc,
        "GET",
        &format!("{chemin}&include_inactive=true"),
        None,
        200,
    )
    .await;
    assert_eq!(elements(&toutes).len(), 3, "Informatique reste, inactive");
    assert_eq!(banc.audits("academic.offering_saved").await, 2);
    assert_eq!(banc.audits("academic.offering_removed").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_offre_de_la_section_prime_sur_le_tronc_commun() {
    let (banc, ecole) = preparer().await;
    let commerciale = direction(
        &banc,
        "POST",
        "/sections",
        Some(json!({ "code": "COM", "name": "Commerciale", "grade_ids": [ecole.grade] })),
        201,
    )
    .await;
    let religion = matiere(&banc, "REL", "Religion", "1").await;
    // Tronc commun du grade : Mathématiques (2), Français (4) et Religion (1).
    direction(
        &banc,
        "PUT",
        "/offerings",
        Some(json!({
            "grade_id": ecole.grade,
            "items": [
                { "subject_id": ecole.matieres[0], "coefficient": "2" },
                { "subject_id": ecole.matieres[1], "coefficient": "4" },
                { "subject_id": religion },
            ],
        })),
        200,
    )
    .await;
    let creer = json!({
        "grade_id": ecole.grade, "section_id": commerciale["id"], "parallel_code": "A",
    });
    let classe = direction(&banc, "POST", "/classes", Some(creer), 201).await;
    let chemin = format!("/classes/{}/subjects", classe["id"].as_str().unwrap());
    let cours = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(elements(&cours).len(), 3);
    assert_eq!(elements(&cours)[1]["coefficient"], "2.00");

    // La section précise son propre poids et ajoute une matière ; les classes
    // existantes suivent si l'école le demande.
    let saisie = json!({
        "grade_id": ecole.grade, "section_id": commerciale["id"], "apply_to_classes": true,
        "items": [
            { "subject_id": ecole.matieres[0], "coefficient": "3" },
            { "subject_id": ecole.matieres[2], "coefficient": "1" },
        ],
    });
    let corps = direction(&banc, "PUT", "/offerings", Some(saisie), 200).await;
    assert_eq!(corps["courses_added"], 1);
    let cours = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(
        noms(elements(&cours), "/subject/name"),
        ["Français", "Informatique", "Mathématiques", "Religion"]
    );
    assert_eq!(elements(&cours)[0]["coefficient"], "4.00", "tronc commun");
    assert_eq!(
        elements(&cours)[2]["coefficient"],
        "3.00",
        "offre de la section"
    );
    // Les classes d'une autre section ne reçoivent rien, pas même Religion.
    let electronique = direction(
        &banc,
        "GET",
        &format!("/classes/{}/subjects", ecole.classe_a),
        None,
        200,
    )
    .await;
    assert_eq!(elements(&electronique).len(), 3);
    assert_eq!(elements(&electronique)[1]["coefficient"], "2.00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_doublons_et_les_valeurs_invalides_sont_rejetes() {
    let (banc, ecole) = preparer().await;
    let corps = refus(
        &banc,
        "PUT",
        "/offerings",
        json!({
            "grade_id": ecole.grade, "section_id": ecole.section,
            "items": [
                { "subject_id": ecole.matieres[0], "coefficient": "2" },
                { "subject_id": ecole.matieres[0], "coefficient": "-1", "weekly_hours": 80 },
                { "coefficient": "2" },
            ],
        }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    for champ in [
        "items.1.subject_id",
        "items.1.coefficient",
        "items.1.weekly_hours",
        "items.2.subject_id",
    ] {
        assert!(detail(&corps, champ), "{champ} : {corps}");
    }
    let grade_inconnu = json!({ "grade_id": Uuid::now_v7(), "items": [] });
    refus(
        &banc,
        "PUT",
        "/offerings",
        grade_inconnu,
        (422, "VALIDATION_ERROR"),
    )
    .await;
    let section_etrangere =
        json!({ "grade_id": ecole.grade, "section_id": Uuid::now_v7(), "items": [] });
    refus(
        &banc,
        "PUT",
        "/offerings",
        section_etrangere,
        (422, "SECTION_NOT_OFFERED"),
    )
    .await;
    // Une matière désactivée n'entre pas dans une nouvelle offre.
    executer(
        &banc,
        "UPDATE subjects SET active = false WHERE tenant_id = $1 AND id = $2",
        &[ecole.matieres[0]],
    )
    .await;
    let inactive = json!({
        "grade_id": ecole.grade, "items": [{ "subject_id": ecole.matieres[0] }],
    });
    let corps = refus(
        &banc,
        "PUT",
        "/offerings",
        inactive,
        (422, "VALIDATION_ERROR"),
    )
    .await;
    assert!(detail(&corps, "items.0.subject_id"));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_offres_d_une_annee_se_reprennent_dans_la_suivante() {
    let (banc, ecole) = preparer().await;
    let suivante = Uuid::now_v7();
    executer(
        &banc,
        "INSERT INTO academic_years (id, tenant_id, name, start_date, end_date, status)
         VALUES ($2, $1, '2027-2028', DATE '2027-09-06', DATE '2028-07-02', 'planned')",
        &[suivante],
    )
    .await;
    let saisie = json!({ "from_year_id": ecole.annee, "academic_year_id": suivante });
    let corps = direction(&banc, "POST", "/offerings/copy", Some(saisie.clone()), 200).await;
    assert_eq!(corps["copied"], 3);
    // Une seconde reprise n'écrase ni ne double rien.
    let corps = direction(&banc, "POST", "/offerings/copy", Some(saisie), 200).await;
    assert_eq!(corps["copied"], 0);
    let chemin = format!("/offerings?year_id={suivante}");
    let offres = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(elements(&offres).len(), 3);
    assert_eq!(elements(&offres)[2]["coefficient"], "2.00");
    refus(
        &banc,
        "POST",
        "/offerings/copy",
        json!({ "from_year_id": suivante, "academic_year_id": suivante }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_listes_suivent_l_ordre_alphabetique_francais() {
    let (banc, ecole) = preparer().await;
    let zoologie = matiere(&banc, "ZOO", "Zoologie", "1").await;
    let ecologie = matiere(&banc, "ECO", "Écologie", "1").await;
    let corps = direction(
        &banc,
        "PUT",
        "/offerings",
        Some(json!({
            "grade_id": ecole.grade, "apply_to_classes": true,
            "items": [{ "subject_id": zoologie }, { "subject_id": ecologie }],
        })),
        200,
    )
    .await;
    assert_eq!(
        noms(elements(&corps), "/subject/name"),
        ["Écologie", "Zoologie"]
    );
    assert_eq!(corps["courses_added"], 4, "deux cours pour deux classes");
    let chemin = format!("/classes/{}/subjects", ecole.classe_a);
    let cours = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(
        noms(elements(&cours), "/subject/name"),
        [
            "Écologie",
            "Français",
            "Mathématiques",
            "Zoologie",
            "Informatique"
        ]
    );
}
