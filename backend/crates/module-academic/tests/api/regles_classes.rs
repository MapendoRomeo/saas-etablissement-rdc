//! Nom des classes (FR-ACD-007) et règle de capacité (FR-ACD-008) réglés par l'école.

use serde_json::{Value, json};

use crate::{appel, detail, direction, elements, executer, preparer, refus};

const REGLES: &str = "/class-settings";

fn regles(morceaux: &[&str], renommer: &str, version: i64) -> Value {
    json!({
        "name_parts": morceaux, "name_separator": "space", "capacity_policy": "warn",
        "rename": renommer, "version": version,
    })
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_ecole_choisit_comment_ses_classes_se_nomment() {
    let (banc, ecole) = preparer().await;
    let usuelles = direction(&banc, "GET", REGLES, None, 200).await;
    assert_eq!(
        usuelles,
        json!({
            "name_parts": ["grade", "section", "parallel"], "name_separator": "space",
            "capacity_policy": "warn", "version": 0,
        })
    );
    // L'aperçu porte sur ses propres classes et n'enregistre rien.
    let chemin = format!("{REGLES}/preview?parts=grade_code,parallel,section_code&separator=dash");
    let apercu = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(elements(&apercu).len(), 2);
    assert_eq!(elements(&apercu)[0]["current"], "1re Électronique A");
    assert_eq!(elements(&apercu)[0]["proposed"], "S1-A-ELEC");
    assert_eq!(elements(&apercu)[0]["custom_name"], false);

    let mut saisie = regles(&["grade", "parallel", "section"], "none", 0);
    let reglees = direction(&banc, "PUT", REGLES, Some(saisie.clone()), 200).await;
    assert_eq!(
        (&reglees["version"], &reglees["renamed"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(banc.audits("academic.class_settings_saved").await, 1);
    // Une seconde personne partait des anciennes règles.
    refus(
        &banc,
        "PUT",
        REGLES,
        saisie.clone(),
        (409, "VERSION_CONFLICT"),
    )
    .await;

    // Le modèle vaut pour les classes à venir ; les autres ne bougent pas.
    let creee = direction(
        &banc,
        "POST",
        "/classes",
        Some(json!({
            "grade_id": ecole.grade, "section_id": ecole.section, "parallel_code": "C",
        })),
        201,
    )
    .await;
    assert_eq!(creee["display_name"], "1re C Électronique");
    assert_eq!(creee["custom_name"], false);
    let ancienne = format!("/classes/{}", ecole.classe_a);
    assert_eq!(
        direction(&banc, "GET", &ancienne, None, 200).await["display_name"],
        "1re Électronique A"
    );
    // Changer ses places ne la renomme pas au passage.
    let agrandie = direction(
        &banc,
        "PUT",
        &ancienne,
        Some(json!({
            "section_id": ecole.section, "parallel_code": "A", "capacity": 45, "version": 1,
        })),
        200,
    )
    .await;
    assert_eq!(agrandie["display_name"], "1re Électronique A");

    // Sur demande, les classes existantes suivent.
    saisie["rename"] = json!("automatic");
    saisie["version"] = json!(1);
    let reglees = direction(&banc, "PUT", REGLES, Some(saisie), 200).await;
    assert_eq!(reglees["renamed"], 2);
    let renommee = direction(&banc, "GET", &ancienne, None, 200).await;
    assert_eq!(
        (&renommee["display_name"], &renommee["version"]),
        (&json!("1re A Électronique"), &json!(3))
    );
    assert_eq!(banc.audits("academic.class_updated").await, 3);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_nom_choisi_a_la_main_ne_s_ecrase_pas_sans_le_dire() {
    let (banc, ecole) = preparer().await;
    let chemin = format!("/classes/{}", ecole.classe_a);
    let nommee = direction(
        &banc,
        "PUT",
        &chemin,
        Some(json!({
            "section_id": ecole.section, "parallel_code": "A", "display_name": "Les pionniers",
            "version": 1,
        })),
        200,
    )
    .await;
    assert_eq!(nommee["custom_name"], true);
    // L'aperçu le signale avant d'enregistrer.
    let apercu = direction(
        &banc,
        "GET",
        &format!("{REGLES}/preview?parts=grade_code,section_code,parallel&separator=space"),
        None,
        200,
    )
    .await;
    assert_eq!(elements(&apercu)[0]["current"], "Les pionniers");
    assert_eq!(elements(&apercu)[0]["custom_name"], true);

    let modele = ["grade_code", "section_code", "parallel"];
    let reglees = direction(
        &banc,
        "PUT",
        REGLES,
        Some(regles(&modele, "automatic", 0)),
        200,
    )
    .await;
    assert_eq!(reglees["renamed"], 1);
    let lire = async |chemin: &str| {
        direction(&banc, "GET", chemin, None, 200).await["display_name"].clone()
    };
    assert_eq!(lire(&chemin).await, "Les pionniers");
    let voisine = format!("/classes/{}", ecole.classe_b);
    assert_eq!(lire(&voisine).await, "S1 ELEC B");

    // Demandé en toutes lettres, il suit aussi, et redevient automatique.
    let reglees = direction(&banc, "PUT", REGLES, Some(regles(&modele, "all", 1)), 200).await;
    assert_eq!(reglees["renamed"], 1);
    let classe = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(
        (&classe["display_name"], &classe["custom_name"]),
        (&json!("S1 ELEC A"), &json!(false))
    );
}

/// L'école nommait déjà ses classes à sa façon : le modèle qui reprend cette façon les
/// adopte, et leur nom suit ensuite leur parallèle.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_nom_a_la_main_que_le_modele_donne_aussi_redevient_automatique() {
    let (banc, ecole) = preparer().await;
    let chemin = format!("/classes/{}", ecole.classe_a);
    let nommee = direction(
        &banc,
        "PUT",
        &chemin,
        Some(json!({
            "section_id": ecole.section, "parallel_code": "A", "display_name": "S1 ELEC A",
            "version": 1,
        })),
        200,
    )
    .await;
    assert_eq!(nommee["custom_name"], true);
    let modele = regles(&["grade_code", "section_code", "parallel"], "automatic", 0);
    let reglees = direction(&banc, "PUT", REGLES, Some(modele), 200).await;
    // Seule sa voisine a changé de nom.
    assert_eq!(reglees["renamed"], 1);
    let classe = direction(&banc, "GET", &chemin, None, 200).await;
    assert_eq!(
        (
            &classe["display_name"],
            &classe["custom_name"],
            &classe["version"]
        ),
        (&json!("S1 ELEC A"), &json!(false), &json!(2))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_modele_ne_donne_pas_le_meme_nom_a_deux_classes() {
    let (banc, ecole) = preparer().await;
    let commerciale = direction(
        &banc,
        "POST",
        "/sections",
        Some(json!({ "code": "COM", "name": "Commerciale", "grade_ids": [ecole.grade] })),
        201,
    )
    .await;
    let classe = json!({
        "grade_id": ecole.grade, "section_id": commerciale["id"], "parallel_code": "A",
    });
    direction(&banc, "POST", "/classes", Some(classe), 201).await;
    let sans_section = regles(&["grade_short", "parallel"], "automatic", 0);
    let corps = refus(
        &banc,
        "PUT",
        REGLES,
        sans_section,
        (409, "CLASS_NAME_TAKEN"),
    )
    .await;
    assert!(detail(&corps, "name_parts"), "{corps}");
    assert_eq!(corps["data"]["classes"].as_array().map(Vec::len), Some(2));
    // Refusé en entier : ni règle ni nom n'a changé.
    let regles_lues = direction(&banc, "GET", REGLES, None, 200).await;
    assert_eq!(regles_lues["version"], 0);

    let corps = refus(
        &banc,
        "PUT",
        REGLES,
        json!({
            "name_parts": ["section", "parallel"], "name_separator": "space",
            "capacity_policy": "peut-être", "rename": "tout", "version": 0,
        }),
        (422, "VALIDATION_ERROR"),
    )
    .await;
    for champ in ["name_parts", "capacity_policy", "rename"] {
        assert!(detail(&corps, champ), "{champ} : {corps}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_cloturee_garde_ses_noms_et_une_ecole_vide_a_ses_exemples() {
    let (banc, ecole) = preparer().await;
    executer(
        &banc,
        "UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1",
        &[],
    )
    .await;
    let chemin = format!("{REGLES}/preview?parts=grade_code,parallel&separator=space");
    let apercu = direction(&banc, "GET", &chemin, None, 200).await;
    assert!(elements(&apercu).is_empty());
    assert_eq!(apercu["examples"], json!(["S1 A"]));
    let reglees = direction(
        &banc,
        "PUT",
        REGLES,
        Some(regles(&["grade_code", "parallel"], "all", 0)),
        200,
    )
    .await;
    assert_eq!(reglees["renamed"], 0);
    let classe = format!("/classes/{}", ecole.classe_a);
    assert_eq!(
        direction(&banc, "GET", &classe, None, 200).await["display_name"],
        "1re Électronique A"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_regles_des_classes_sont_celles_de_toute_l_ecole() {
    let (banc, ecole) = preparer().await;
    let limite = banc.compte_limite("PREFET_ETUDES", ecole.classe_a).await;
    let saisie = regles(&["grade", "parallel"], "none", 0);
    let apercu = format!("{REGLES}/preview?parts=grade,parallel&separator=space");
    for compte in [&ecole.enseignant, &limite] {
        for (methode, chemin, corps) in [
            ("PUT", REGLES, Some(saisie.clone())),
            ("GET", apercu.as_str(), None),
        ] {
            let (statut, _) = appel(&banc, compte, methode, chemin, corps).await;
            assert_eq!(statut, 403, "{methode} {chemin}");
        }
    }
    // Un enseignant lit la règle : son formulaire de classe s'en sert.
    let (statut, _) = appel(&banc, &ecole.enseignant, "GET", REGLES, None).await;
    assert_eq!(statut, 200);
    direction(&banc, "PUT", REGLES, Some(saisie), 200).await;
    let (_, voisin) = banc.autre_etablissement().await;
    let (_, corps) = appel(&banc, &voisin, "GET", REGLES, None).await;
    assert_eq!(
        corps["version"], 0,
        "les règles d'une autre école : {corps}"
    );
}
