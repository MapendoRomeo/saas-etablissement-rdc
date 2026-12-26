use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use crate::{banc, creer, dernier_audit, details, id, noms, nouvel_eleve, refuse};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_est_cree_avec_ses_tuteurs_et_son_inscription() {
    let (banc, ecole) = banc().await;
    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["class_id"] = json!(ecole.classe_a);
    saisie["guardians"] = json!([
        { "last_name": "Ilunga", "first_name": "Marc", "relationship_type": "father",
          "phone": "0812345678", "email": "Marc.Ilunga@Exemple.CD", "is_legal": true },
        { "guardian_id": ecole.tuteur_id, "relationship_type": "uncle_aunt" },
    ]);
    let eleve = creer(&banc, saisie).await;

    let matricule = eleve["matricule"].as_str().expect("matricule");
    assert!(
        matricule.starts_with("ELV-20") && matricule.ends_with("-00001"),
        "{matricule}"
    );
    assert_eq!(eleve["display_name"], "Ilunga Élodie");
    assert_eq!(eleve["version"], 1);
    assert_eq!(
        eleve["current_enrollment"]["class"]["id"],
        json!(ecole.classe_a)
    );
    assert_eq!(
        eleve["enrollments"][0]["class_history"][0]["end_date"],
        Value::Null
    );
    let tuteurs = eleve["guardians"].as_array().expect("tuteurs");
    assert_eq!(tuteurs.len(), 2);
    assert_eq!(tuteurs[0]["person"]["display_name"], "Ilunga Marc");
    assert_eq!(tuteurs[0]["is_primary"], true);
    assert_eq!(tuteurs[0]["phone"], "+243812345678");
    assert_eq!(tuteurs[0]["email"], "marc.ilunga@exemple.cd");
    assert_eq!(tuteurs[0]["verified"], false);
    assert_eq!(tuteurs[1]["guardian_id"], json!(ecole.tuteur_id));
    assert_eq!(tuteurs[1]["is_primary"], false);

    for (action, nombre) in [
        ("student.created", 1),
        ("guardian.created", 1),
        ("guardian.linked", 2),
        ("enrollment.created", 1),
    ] {
        assert_eq!(banc.audits(action).await, nombre, "{action}");
    }
    let second = creer(&banc, nouvel_eleve("Ngoy", "Sarah")).await;
    assert!(
        second["matricule"]
            .as_str()
            .is_some_and(|m| m.ends_with("-00002"))
    );
    assert_eq!(second["current_enrollment"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_erreurs_de_saisie_sont_toutes_signalees() {
    let (banc, _) = banc().await;
    let invalide = (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR");
    let reponse = refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(json!({})),
        invalide,
    )
    .await;
    let trouves = details(&reponse);
    for champ in [
        "last_name",
        "first_name",
        "gender",
        "birth_date",
        "guardians",
    ] {
        assert!(
            trouves
                .iter()
                .any(|detail| detail.starts_with(&format!("{champ} : "))),
            "{champ} absent de {trouves:?}"
        );
    }

    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["birth_date"] = json!("2999-01-01");
    saisie["guardians"] = json!([
        { "last_name": "Ilunga", "phone": "12", "email": "sans-arobase" },
        { "last_name": "Ilunga", "first_name": "Zoé", "relationship_type": "voisine" },
    ]);
    let reponse = refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(saisie),
        invalide,
    )
    .await;
    let trouves = details(&reponse);
    for champ in [
        "birth_date",
        "guardians.0.first_name",
        "guardians.0.phone",
        "guardians.0.email",
        "guardians.0.relationship_type",
        "guardians.1.relationship_type",
    ] {
        assert!(
            trouves
                .iter()
                .any(|detail| detail.starts_with(&format!("{champ} : "))),
            "{champ} absent de {trouves:?}"
        );
    }
    assert_eq!(banc.audits("student.created").await, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_doublon_probable_est_signale_puis_confirme() {
    let (banc, _) = banc().await;
    let original = creer(&banc, nouvel_eleve("Kabeya", "Élodie")).await;
    // Accents, casse et ordre des noms ne masquent pas le doublon.
    let mut copie = nouvel_eleve("elodie", "KABEYA");
    copie["guardians"][0]["first_name"] = json!("Autre tutrice");
    let conflit = (StatusCode::CONFLICT, "POSSIBLE_DUPLICATE");
    let reponse = refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(copie.clone()),
        conflit,
    )
    .await;
    assert_eq!(reponse["data"]["duplicates"][0]["id"], original["id"]);
    assert_eq!(
        reponse["data"]["duplicates"][0]["matricule"],
        original["matricule"]
    );
    assert_eq!(banc.audits("student.created").await, 1);

    copie["confirm_duplicate"] = json!(true);
    let jumelle = creer(&banc, copie).await;
    assert_ne!(jumelle["id"], original["id"]);

    // Même nom, autre date de naissance et autre famille : ce n'est pas un doublon.
    let mut autre = nouvel_eleve("Kabeya", "Élodie");
    autre["birth_date"] = json!("2010-01-01");
    autre["guardians"][0]["first_name"] = json!("Troisième tutrice");
    autre["guardians"][0]["phone"] = json!("0998 765 432");
    creer(&banc, autre).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_envois_simultanes_ne_creent_qu_une_fiche() {
    let (banc, _) = banc().await;
    let saisie = nouvel_eleve("Tshala", "Ruth");
    let envoyer = || {
        banc.appeler(
            "POST",
            "/api/v1/students",
            &banc.directeur,
            Some(saisie.clone()),
        )
    };
    let ((a, _), (b, _)) = tokio::join!(envoyer(), envoyer());
    let mut statuts = [a, b];
    statuts.sort();
    assert_eq!(statuts, [StatusCode::CREATED, StatusCode::CONFLICT]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_refus_en_fin_de_parcours_n_ecrit_rien() {
    let (banc, ecole) = banc().await;
    sqlx::query("UPDATE classes SET capacity = 4 WHERE id = $1")
        .bind(ecole.classe_a)
        .execute(&banc.admin)
        .await
        .expect("capacité");
    let compter = || async {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT (SELECT count(*) FROM persons WHERE tenant_id = $1),
                    (SELECT count(*) FROM students WHERE tenant_id = $1),
                    (SELECT count(*) FROM guardians WHERE tenant_id = $1)",
        )
        .bind(banc.tenant)
        .fetch_one(&banc.admin)
        .await
        .expect("décompte")
    };
    let avant = compter().await;
    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["class_id"] = json!(ecole.classe_a);
    let reponse = refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "CLASS_FULL"),
    )
    .await;
    assert_eq!(reponse["data"]["student_count"], 4);
    assert_eq!(reponse["data"]["capacity"], 4);
    assert_eq!(compter().await, avant);

    saisie["confirm_capacity"] = json!(true);
    creer(&banc, saisie).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_recherche_ignore_les_accents_et_les_filtres_se_combinent() {
    let (banc, ecole) = banc().await;
    let lister = async |requete: &str| {
        let (statut, corps) = banc
            .appeler(
                "GET",
                &format!("/api/v1/students{requete}"),
                &banc.directeur,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    };
    let tous = lister("").await;
    assert_eq!(tous["total"], 6);
    assert_eq!(
        noms(&tous),
        [
            "Ilunga Chantal",
            "Kabila Aline",
            "Lukusa Esther",
            "Mbuyi Benoît",
            "Mutombo Fabrice",
            "Tshibangu David"
        ]
    );
    assert_eq!(
        tous["items"][0]["class"]["display_name"],
        "1re Électronique A"
    );
    // Les données de santé, contacts et observations n'apparaissent pas en liste.
    for champ in ["phone", "address", "notes", "blood_type", "allergies"] {
        assert!(tous["items"][0].get(champ).is_none(), "{champ}");
    }

    // Le banc écrit `search_name` en minuscules seulement : la fiche créée par
    // l'API porte la clé normalisée.
    let eleve = creer(&banc, nouvel_eleve("N'Sele", "Élodie")).await;
    assert_eq!(noms(&lister("?q=elodie").await), ["N'Sele Élodie"]);
    assert_eq!(noms(&lister("?q=%C3%89LO%20sele").await), ["N'Sele Élodie"]);
    let matricule = eleve["matricule"]
        .as_str()
        .expect("matricule")
        .to_lowercase();
    assert_eq!(lister(&format!("?q={matricule}")).await["total"], 1);
    assert_eq!(lister("?q=%25").await["total"], 0);

    assert_eq!(
        lister(&format!("?class_id={}", ecole.classe_b)).await["total"],
        2
    );
    assert_eq!(noms(&lister("?enrolled=false").await), ["N'Sele Élodie"]);
    assert_eq!(lister("?status=archived").await["total"], 0);
    // Chaque colonne se trie dans les deux sens ; l'ordre habituel reste le nom.
    let premiers = async |tri: &str| {
        let liste = lister(&format!("?sort={tri}")).await;
        noms(&liste)[0].to_string()
    };
    assert_eq!(premiers("display_name").await, "Ilunga Chantal");
    assert_eq!(premiers("-display_name").await, "Tshibangu David");
    assert_eq!(premiers("class").await, "Ilunga Chantal");
    assert_eq!(premiers("-class").await, "Lukusa Esther");
    assert_eq!(premiers("-birth_date").await, "N'Sele Élodie");
    let matricules = async |tri: &str| -> Vec<String> {
        lister(&format!("?sort={tri}")).await["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|eleve| eleve["matricule"].as_str().expect("matricule").to_string())
            .collect()
    };
    let mut inverses = matricules("-matricule").await;
    inverses.reverse();
    assert_eq!(matricules("matricule").await, inverses);
    for tri in ["birth_date", "status", "-status"] {
        assert_eq!(lister(&format!("?sort={tri}")).await["total"], 7, "{tri}");
    }
    refuse(
        &banc,
        "GET",
        "/api/v1/students?sort=phone",
        &banc.directeur,
        None,
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    let page = lister("?page=2&page_size=5").await;
    assert_eq!(
        (page["page"].as_i64(), page["total"].as_i64()),
        (Some(2), Some(7))
    );
    assert_eq!(page["items"].as_array().map(Vec::len), Some(2));
    refuse(
        &banc,
        "GET",
        "/api/v1/students?class_id=abc&status=parti",
        &banc.directeur,
        None,
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_correction_garde_l_avant_et_l_apres() {
    let (banc, _) = banc().await;
    let eleve = creer(&banc, nouvel_eleve("Ilunga", "Elodi")).await;
    let autre = creer(&banc, nouvel_eleve("Ngoy", "Sarah")).await;
    let chemin = format!("/api/v1/students/{}", eleve["id"].as_str().expect("id"));
    let mut saisie = json!({
        "last_name": "Ilunga", "first_name": "Élodie", "gender": "F", "birth_date": "2012-03-14",
        "matricule": eleve["matricule"], "admission_date": eleve["admission_date"],
        "address": "12, av. Lumumba, Gombe", "notes": "Entretien prévu", "version": 1,
    });
    let (statut, corrige) = banc
        .appeler("PUT", &chemin, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corrige}");
    assert_eq!(corrige["first_name"], "Élodie");
    assert_eq!(corrige["version"], 2);
    let (avant, apres) = dernier_audit(&banc, "student.updated").await;
    assert_eq!(avant.expect("avant")["first_name"], "Elodi");
    let apres = apres.expect("après");
    assert_eq!(apres["first_name"], "Élodie");
    assert!(apres.get("last_name").is_none(), "champ inchangé : {apres}");

    refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;
    saisie["version"] = json!(2);
    saisie["matricule"] = autre["matricule"].clone();
    refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(saisie.clone()),
        (StatusCode::CONFLICT, "MATRICULE_TAKEN"),
    )
    .await;
    saisie["matricule"] = json!("");
    refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(saisie),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_matricule_saisi_a_la_main_est_saute_par_la_sequence() {
    let (banc, _) = banc().await;
    let premier = creer(&banc, nouvel_eleve("Ilunga", "Un")).await;
    let suivant = premier["matricule"]
        .as_str()
        .expect("matricule")
        .replace("00001", "00002");
    let mut saisie = nouvel_eleve("Ilunga", "Deux");
    saisie["matricule"] = json!(suivant);
    assert_eq!(creer(&banc, saisie.clone()).await["matricule"], suivant);
    saisie["first_name"] = json!("Copie");
    saisie["guardians"][0]["first_name"] = json!("Mère de Copie");
    refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "MATRICULE_TAKEN"),
    )
    .await;
    let troisieme = creer(&banc, nouvel_eleve("Ilunga", "Trois")).await;
    assert!(
        troisieme["matricule"]
            .as_str()
            .is_some_and(|m| m.ends_with("-00003"))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_archivage_garde_l_historique_et_coupe_les_acces() {
    let (banc, ecole) = banc().await;
    let aline = &ecole.eleves_a[0];
    let fiche = format!("/api/v1/students/{}", aline.id);
    let motif = Some(json!({ "reason": "Départ à l'étranger" }));
    refuse(
        &banc,
        "POST",
        &format!("{fiche}/archive"),
        &banc.directeur,
        motif.clone(),
        (StatusCode::CONFLICT, "ACTIVE_ENROLLMENT"),
    )
    .await;
    let (statut, _) = banc
        .appeler(
            "POST",
            &format!("/api/v1/enrollments/{}/withdraw", aline.inscription),
            &banc.directeur,
            motif.clone(),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    refuse(
        &banc,
        "POST",
        &format!("{fiche}/archive"),
        &banc.directeur,
        Some(json!({})),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert_eq!(
        banc.appeler("GET", &fiche, &ecole.parent, None).await.0,
        StatusCode::OK
    );
    let (statut, archive) = banc
        .appeler("POST", &format!("{fiche}/archive"), &banc.directeur, motif)
        .await;
    assert_eq!(statut, StatusCode::OK, "{archive}");
    assert_eq!(archive["status"], "archived");
    assert_eq!(archive["archive_reason"], "Départ à l'étranger");
    assert_eq!(archive["enrollments"].as_array().map(Vec::len), Some(1));
    assert_eq!(archive["guardians"].as_array().map(Vec::len), Some(1));

    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND");
    refuse(&banc, "GET", &fiche, &ecole.parent, None, absent).await;
    refuse(&banc, "GET", &fiche, &ecole.eleve, None, absent).await;
    let (_, liste) = banc
        .appeler("GET", "/api/v1/students", &banc.directeur, None)
        .await;
    assert_eq!(liste["total"], 5);
    let (_, archives) = banc
        .appeler(
            "GET",
            "/api/v1/students?status=archived",
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(noms(&archives), ["Kabila Aline"]);

    let (statut, restaure) = banc
        .appeler("POST", &format!("{fiche}/restore"), &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{restaure}");
    assert_eq!(restaure["status"], "active");
    assert_eq!(
        banc.appeler("GET", &fiche, &ecole.parent, None).await.0,
        StatusCode::OK
    );
    refuse(
        &banc,
        "POST",
        &format!("{fiche}/restore"),
        &banc.directeur,
        None,
        (StatusCode::CONFLICT, "STUDENT_NOT_ARCHIVED"),
    )
    .await;
    assert_eq!(banc.audits("student.archived").await, 1);
    assert_eq!(banc.audits("student.restored").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chacun_ne_voit_que_son_perimetre() {
    let (banc, ecole) = banc().await;
    let lister = async |compte| {
        banc.appeler("GET", "/api/v1/students", compte, None)
            .await
            .1
    };
    // Parent : enfant au lien vérifié ; élève : lui-même.
    assert_eq!(noms(&lister(&ecole.parent).await), ["Kabila Aline"]);
    assert_eq!(noms(&lister(&ecole.eleve).await), ["Kabila Aline"]);
    // Enseignant : classe A ; titulaire de B et enseignant en A : les deux.
    assert_eq!(lister(&ecole.enseignant).await["total"], 4);
    assert_eq!(lister(&ecole.enseignant_b).await["total"], 6);

    let fiche = |rang: usize| format!("/api/v1/students/{}", ecole.eleves_a[rang].id);
    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND");
    refuse(&banc, "GET", &fiche(1), &ecole.parent, None, absent).await;
    refuse(&banc, "GET", &fiche(1), &ecole.eleve, None, absent).await;
    let hors_classe = format!("/api/v1/students/{}", ecole.eleves_b[0].id);
    refuse(&banc, "GET", &hors_classe, &ecole.enseignant, None, absent).await;

    sqlx::query("UPDATE students SET notes = 'Observation interne' WHERE id = $1")
        .bind(ecole.eleves_a[0].id)
        .execute(&banc.admin)
        .await
        .expect("observation");
    for compte in [&ecole.parent, &ecole.enseignant] {
        let (statut, corps) = banc.appeler("GET", &fiche(0), compte, None).await;
        assert_eq!(statut, StatusCode::OK);
        assert_eq!(corps["notes"], Value::Null);
        assert_eq!(corps["guardians"], json!([]));
        assert_eq!(corps["guardians_visible"], false);
    }
    let (_, corps) = banc.appeler("GET", &fiche(0), &banc.directeur, None).await;
    assert_eq!(corps["notes"], "Observation interne");
    assert_eq!(corps["guardians_visible"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_ecritures_exigent_leur_permission() {
    let (banc, ecole) = banc().await;
    let comptable = banc.compte("COMPTABLE").await;
    let sans_role = banc.compte_sans_role().await;
    let interdit = (StatusCode::FORBIDDEN, "FORBIDDEN");
    let fiche = format!("/api/v1/students/{}", ecole.eleves_a[0].id);
    refuse(&banc, "GET", "/api/v1/students", &sans_role, None, interdit).await;
    for compte in [&comptable, &ecole.enseignant, &ecole.parent] {
        for (methode, chemin, corps) in [
            (
                "POST",
                "/api/v1/students".to_string(),
                nouvel_eleve("A", "B"),
            ),
            ("PUT", fiche.clone(), json!({})),
            ("POST", format!("{fiche}/archive"), json!({ "reason": "x" })),
            ("POST", format!("{fiche}/restore"), json!({})),
            ("POST", format!("{fiche}/guardians"), json!({})),
            (
                "POST",
                format!("{fiche}/account"),
                json!({ "email": "a@b.cd" }),
            ),
        ] {
            refuse(&banc, methode, &chemin, compte, Some(corps), interdit).await;
        }
    }
    // Le comptable, lui, tient les catégories que ses frais ciblent.
    for compte in [&ecole.enseignant, &ecole.parent] {
        refuse(
            &banc,
            "POST",
            "/api/v1/students/categories",
            compte,
            Some(json!({ "code": "B", "name": "Boursier" })),
            interdit,
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_obtient_404_partout() {
    let (banc, ecole) = banc().await;
    let (_, voisin) = banc.autre_etablissement().await;
    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND");
    let eleve = ecole.eleves_a[0].id;
    let inscription = ecole.eleves_a[0].inscription;
    let lien: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM guardian_students WHERE student_id = $1")
            .bind(eleve)
            .fetch_one(&banc.admin)
            .await
            .expect("lien");
    let motif = json!({ "reason": "x" });
    let mut identite = nouvel_eleve("A", "B");
    identite["matricule"] = json!("X-1");
    identite["version"] = json!(1);
    for (methode, chemin, corps) in [
        ("GET", format!("/api/v1/students/{eleve}"), None),
        (
            "PUT",
            format!("/api/v1/students/{eleve}"),
            Some(identite.clone()),
        ),
        (
            "POST",
            format!("/api/v1/students/{eleve}/archive"),
            Some(motif.clone()),
        ),
        ("POST", format!("/api/v1/students/{eleve}/restore"), None),
        ("GET", format!("/api/v1/students/{eleve}/medical"), None),
        (
            "PUT",
            format!("/api/v1/students/{eleve}/medical"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/api/v1/students/{eleve}/guardians"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/api/v1/students/{eleve}/account"),
            Some(json!({ "email": "a@b.cd" })),
        ),
        (
            "GET",
            format!("/api/v1/guardians/{}", ecole.tuteur_id),
            None,
        ),
        (
            "PUT",
            format!("/api/v1/guardians/{}", ecole.tuteur_id),
            Some(identite),
        ),
        (
            "POST",
            format!("/api/v1/guardians/{}/account", ecole.tuteur_id),
            Some(json!({ "email": "a@b.cd" })),
        ),
        (
            "PUT",
            format!("/api/v1/guardians/links/{lien}"),
            Some(json!({})),
        ),
        ("DELETE", format!("/api/v1/guardians/links/{lien}"), None),
        (
            "POST",
            format!("/api/v1/guardians/links/{lien}/verify"),
            None,
        ),
        (
            "POST",
            format!("/api/v1/enrollments/{inscription}/change-class"),
            Some(json!({ "class_id": ecole.classe_b, "reason": "x" })),
        ),
        (
            "POST",
            format!("/api/v1/enrollments/{inscription}/transfer"),
            Some(motif.clone()),
        ),
        (
            "POST",
            format!("/api/v1/enrollments/{inscription}/withdraw"),
            Some(motif.clone()),
        ),
        (
            "POST",
            format!("/api/v1/enrollments/{inscription}/complete"),
            Some(json!({})),
        ),
        (
            "GET",
            format!("/api/v1/enrollments/{inscription}/fees"),
            None,
        ),
        (
            "POST",
            "/api/v1/enrollments".into(),
            Some(json!({ "student_id": eleve, "class_id": ecole.classe_b })),
        ),
        ("GET", "/api/v1/students/pas-un-uuid".into(), None),
    ] {
        refuse(&banc, methode, &chemin, &voisin, corps, absent).await;
    }
    let (_, liste) = banc.appeler("GET", "/api/v1/students", &voisin, None).await;
    assert_eq!(liste["total"], 0);
    let (_, liste) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students?class_id={}", ecole.classe_a),
            &voisin,
            None,
        )
        .await;
    assert_eq!(liste["total"], 0);
    let (_, liste) = banc
        .appeler("GET", "/api/v1/guardians", &voisin, None)
        .await;
    assert_eq!(liste["total"], 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_categories_se_creent_et_s_affichent_sur_la_fiche() {
    let (banc, _) = banc().await;
    let chemin = "/api/v1/students/categories";
    let boursier = json!({ "code": "bou", "name": "Boursier" });
    let (statut, categorie) = banc
        .appeler("POST", chemin, &banc.directeur, Some(boursier.clone()))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{categorie}");
    assert_eq!(categorie["code"], "BOU");
    refuse(
        &banc,
        "POST",
        chemin,
        &banc.directeur,
        Some(boursier),
        (StatusCode::CONFLICT, "CATEGORY_EXISTS"),
    )
    .await;
    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    saisie["category_id"] = categorie["id"].clone();
    let eleve = creer(&banc, saisie).await;
    assert_eq!(eleve["category"]["name"], "Boursier");
    let (_, liste) = banc.appeler("GET", chemin, &banc.directeur, None).await;
    assert_eq!(id(&liste["items"][0]["id"]), id(&categorie["id"]));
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
async fn diriger_une_classe_n_ouvre_pas_les_dossiers_de_celle_ou_l_on_enseigne() {
    let (banc, ecole) = banc().await;
    // Enseigne en classe A et dirige la classe B.
    let compte = &ecole.enseignant;
    second_role(&banc, compte, "DIRECTEUR", ecole.classe_b).await;
    let lire = async |eleve: Uuid| {
        let (statut, fiche) = banc
            .appeler("GET", &format!("/api/v1/students/{eleve}"), compte, None)
            .await;
        assert_eq!(statut, StatusCode::OK, "{fiche}");
        fiche
    };
    let enseigne = lire(ecole.eleves_a[0].id).await;
    assert_eq!(enseigne["guardians_visible"], false, "{enseigne}");
    assert_eq!(enseigne["guardians"], json!([]));
    assert_eq!(
        (&enseigne["notes"], &enseigne["account"]),
        (&Value::Null, &Value::Null)
    );
    let dirige = lire(ecole.eleves_b[0].id).await;
    assert_eq!(dirige["guardians_visible"], true, "{dirige}");
    assert!(dirige["account"].is_object(), "{dirige}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_n_agit_que_sur_elle() {
    let (banc, ecole) = banc().await;
    let adjoint = banc.compte("DIRECTEUR").await;
    sqlx::query(
        "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
         SELECT gen_random_uuid(), tenant_id, id, 'class', $2
         FROM membership_role_assignments WHERE membership_id = $1",
    )
    .bind(adjoint.membership_id)
    .bind(ecole.classe_a)
    .execute(&banc.admin)
    .await
    .expect("portée");
    // Irène a un enfant dans chaque classe.
    let esther = format!("/api/v1/students/{}", ecole.eleves_b[0].id);
    let lien = json!({ "guardian_id": ecole.tuteur_id, "relationship_type": "mother" });
    let (statut, _) = banc
        .appeler(
            "POST",
            &format!("{esther}/guardians"),
            &banc.directeur,
            Some(lien.clone()),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED);

    let (_, liste) = banc
        .appeler("GET", "/api/v1/students", &adjoint, None)
        .await;
    assert_eq!(liste["total"], 4);
    let absent = (StatusCode::NOT_FOUND, "NOT_FOUND");
    refuse(&banc, "GET", &esther, &adjoint, None, absent).await;
    refuse(
        &banc,
        "POST",
        &format!("{esther}/guardians"),
        &adjoint,
        Some(lien),
        absent,
    )
    .await;
    let (_, tuteur) = banc
        .appeler(
            "GET",
            &format!("/api/v1/guardians/{}", ecole.tuteur_id),
            &adjoint,
            None,
        )
        .await;
    let enfants: Vec<&Value> = tuteur["children"]
        .as_array()
        .expect("enfants")
        .iter()
        .map(|enfant| &enfant["student"]["display_name"])
        .collect();
    assert_eq!(enfants, ["Kabila Aline", "Mbuyi Benoît"]);

    let mut saisie = nouvel_eleve("Ilunga", "Élodie");
    let reponse = refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &adjoint,
        Some(saisie.clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert!(details(&reponse)[0].starts_with("class_id : "), "{reponse}");
    saisie["class_id"] = json!(ecole.classe_b);
    refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &adjoint,
        Some(saisie.clone()),
        absent,
    )
    .await;
    saisie["class_id"] = json!(ecole.classe_a);
    let (statut, _) = banc
        .appeler("POST", "/api/v1/students", &adjoint, Some(saisie))
        .await;
    assert_eq!(statut, StatusCode::CREATED);

    // Un doublon hors de sa charge est signalé sans montrer ni l'élève ni son
    // tuteur.
    let mut ailleurs = nouvel_eleve("Mukendi", "Paul");
    ailleurs["class_id"] = json!(ecole.classe_b);
    creer(&banc, ailleurs.clone()).await;
    ailleurs["class_id"] = json!(ecole.classe_a);
    let reponse = refuse(
        &banc,
        "POST",
        "/api/v1/students",
        &adjoint,
        Some(ailleurs),
        (StatusCode::CONFLICT, "POSSIBLE_DUPLICATE"),
    )
    .await;
    assert_eq!(reponse["data"]["duplicates"], json!([]));
    assert_eq!(reponse["data"]["outside_scope_count"], 1);
    assert_eq!(reponse["data"]["guardian_duplicates"], json!([]));

    let changer = format!(
        "/api/v1/enrollments/{}/change-class",
        ecole.eleves_a[0].inscription
    );
    refuse(
        &banc,
        "POST",
        &changer,
        &adjoint,
        Some(json!({ "class_id": ecole.classe_b, "reason": "Hors périmètre" })),
        absent,
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_categorie_d_eleves_se_cree_avec_un_role_d_ecole_entiere() {
    let (banc, ecole) = banc().await;
    let adjoint = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let directeur = banc.compte("DIRECTEUR").await;
    let chemin = "/api/v1/students/categories";
    let saisie = json!({ "code": "BOURSE", "name": "Boursiers" });
    refuse(
        &banc,
        "POST",
        chemin,
        &adjoint,
        Some(saisie.clone()),
        (StatusCode::FORBIDDEN, "FORBIDDEN"),
    )
    .await;
    let (statut, corps) = banc.appeler("POST", chemin, &directeur, Some(saisie)).await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    // La liste reste lisible : l'adjoint classe ses propres élèves.
    let (statut, liste) = banc.appeler("GET", chemin, &adjoint, None).await;
    assert_eq!(
        (statut, liste["items"].as_array().map(Vec::len)),
        (StatusCode::OK, Some(1))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_categorie_se_renomme_se_desactive_et_ne_s_ecrase_pas() {
    let (banc, ecole) = banc().await;
    let chemin = "/api/v1/students/categories";
    let creer = async |nom: &str| {
        let (statut, corps) = banc
            .appeler(
                "POST",
                chemin,
                &banc.directeur,
                Some(json!({ "name": nom })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        corps
    };
    // Le nom suffit : le code s'en déduit.
    let internes = creer("Élèves internes").await;
    assert_eq!(internes["code"], "ELEVES-INTERNES");
    // Le comptable, qui en cible un frais, tient aussi cette liste.
    let comptable = banc.compte("COMPTABLE").await;
    let (statut, corps) = banc
        .appeler(
            "POST",
            chemin,
            &comptable,
            Some(json!({ "name": "Enfants du personnel" })),
        )
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    creer("Boursiers").await;
    assert_eq!(banc.audits("student_category.saved").await, 3);
    let doublon = refuse(
        &banc,
        "POST",
        chemin,
        &banc.directeur,
        Some(json!({ "name": "  eleves INTERNES " })),
        (StatusCode::CONFLICT, "CATEGORY_EXISTS"),
    )
    .await;
    assert_eq!(
        doublon["details"],
        json!(["name : Une catégorie porte déjà ce nom."])
    );

    sqlx::query("UPDATE students SET category_id = $2 WHERE id = $1")
        .bind(ecole.eleves_a[0].id)
        .bind(id(&internes["id"]))
        .execute(&banc.admin)
        .await
        .expect("élève interne");
    let adresse = format!("{chemin}/{}", id(&internes["id"]));
    let saisie = json!({ "name": "Internat", "active": false, "version": 1 });
    let (statut, modifiee) = banc
        .appeler("PUT", &adresse, &banc.directeur, Some(saisie.clone()))
        .await;
    assert_eq!(statut, StatusCode::OK, "{modifiee}");
    assert_eq!(
        (&modifiee["name"], &modifiee["active"], &modifiee["version"]),
        (&json!("Internat"), &json!(false), &json!(2))
    );
    refuse(
        &banc,
        "PUT",
        &adresse,
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;
    // Désactivée, elle reste sur l'élève qui la porte.
    let fiche = format!("/api/v1/students/{}", ecole.eleves_a[0].id);
    let (_, eleve) = banc.appeler("GET", &fiche, &banc.directeur, None).await;
    assert_eq!(eleve["category"]["name"], "Internat");

    // La direction voit combien d'élèves ; une famille n'a pas à le savoir.
    let (_, liste) = banc.appeler("GET", chemin, &banc.directeur, None).await;
    assert_eq!(liste["items"][2]["name"], "Internat");
    assert_eq!(liste["items"][2]["student_count"], 1);
    let (_, liste) = banc.appeler("GET", chemin, &ecole.parent, None).await;
    assert_eq!(liste["items"][2].get("student_count"), None);

    // Un rôle limité, ou une autre école, ne la modifie pas.
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let (_, voisin) = banc.autre_etablissement().await;
    let saisie = json!({ "name": "Autre", "version": 2 });
    for (compte, attendu) in [
        (&limite, (StatusCode::FORBIDDEN, "FORBIDDEN")),
        (&voisin, (StatusCode::NOT_FOUND, "NOT_FOUND")),
    ] {
        refuse(
            &banc,
            "PUT",
            &adresse,
            compte,
            Some(saisie.clone()),
            attendu,
        )
        .await;
    }
}
