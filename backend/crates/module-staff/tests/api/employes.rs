//! US-08-01 : fiches du personnel, homonymes, comptes, profils enseignants.

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{
    banc, code, details, ecrire, employe, employe_de, id, limiter, lire, refuser, reussir,
    role_sur_mesure, type_contrat, version,
};

const INTROUVABLE: (StatusCode, &str) = (StatusCode::NOT_FOUND, "NOT_FOUND");
const INTERDIT: (StatusCode, &str) = (StatusCode::FORBIDDEN, "FORBIDDEN");
const INVALIDE: (StatusCode, &str) = (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR");

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_employe_se_cree_avec_profil_contrat_et_compte_en_une_fois() {
    let banc = banc().await;
    let direction = banc.compte("DIRECTEUR").await;
    let compte = banc.compte("ENSEIGNANT").await;
    let cdi = type_contrat(&banc, "CDI").await;

    let cree = reussir(
        &banc,
        &direction,
        "POST",
        "/employees",
        json!({
            "last_name": "  Mbuyi ", "middle_name": "wa  Ilunga", "first_name": "Élodie",
            "gender": "F", "birth_date": "1990-04-12", "phone": "+243 810 000 001",
            "email": "elodie@example.cd", "function_title": "Enseignante",
            "hire_date": "2026-09-01", "user_id": compte.user_id,
            "teacher": { "teacher_type": "secondary", "qualifications": "Licence en physique" },
            "contract": {
                "contract_type_id": cdi, "start_date": "2026-09-01", "weekly_hours": "20",
                "base_salary_minor": 45000, "currency": "USD", "activate": true,
            },
        }),
    )
    .await;
    assert_eq!(cree["display_name"], "Mbuyi wa Ilunga Élodie");
    assert_eq!(cree["employee_number"], "EMP-00001");
    assert_eq!(cree["status"], "active");
    assert_eq!(cree["teacher"]["code"], "EMP-00001");
    assert_eq!(cree["account"]["email"], json!(compte.email));
    assert_eq!(cree["current_contract"]["state"], "in_force");
    assert_eq!(cree["current_contract"]["weekly_hours"], "20.0");
    for action in [
        "employee.created",
        "teacher.saved",
        "contract.created",
        "contract.activated",
        "person.account_linked",
        "contract_type.saved",
    ] {
        assert_eq!(banc.audits(action).await, 1, "{action}");
    }

    // Un employé n'a pas forcément de compte, ni de contrat.
    let gardien = employe(&banc, "Kasongo", "Paul", "Gardien").await;
    assert_eq!(gardien["employee_number"], "EMP-00002");
    assert_eq!(gardien["has_account"], false);
    assert_eq!(gardien["account"], Value::Null);
    assert_eq!(gardien["current_contract"], Value::Null);
    assert_eq!(gardien["teacher"], Value::Null);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_liste_se_filtre_se_trie_et_se_cherche_sans_accents() {
    let banc = banc().await;
    let mbuyi = employe(&banc, "Mbuyi", "Élodie", "Enseignante").await;
    employe(&banc, "Kasongo", "Paul", "Gardien").await;
    let ngoy = employe(&banc, "Ngoy", "Aline", "Gardien").await;

    let noms = |liste: &Value| -> Vec<String> {
        liste["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|ligne| {
                ligne["display_name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect()
    };
    let liste = lire(&banc, &banc.directeur, "/employees").await;
    assert_eq!(liste["total"], 3);
    assert_eq!(noms(&liste), ["Kasongo Paul", "Mbuyi Élodie", "Ngoy Aline"]);
    let liste = lire(&banc, &banc.directeur, "/employees?q=elodie%20MBUYI").await;
    assert_eq!(noms(&liste), ["Mbuyi Élodie"]);
    let liste = lire(&banc, &banc.directeur, "/employees?q=emp-00003").await;
    assert_eq!(noms(&liste), ["Ngoy Aline"]);
    let liste = lire(
        &banc,
        &banc.directeur,
        "/employees?function=Gardien&sort=-last_name",
    )
    .await;
    assert_eq!(noms(&liste), ["Ngoy Aline", "Kasongo Paul"]);
    let liste = lire(&banc, &banc.directeur, "/employees?page=2&page_size=2").await;
    assert_eq!((liste["total"].clone(), noms(&liste).len()), (json!(3), 1));

    // Les archivés sortent de la liste courante et restent consultables.
    for (statut, motif) in [("terminated", "Démission"), ("archived", "Dossier clos")] {
        let employe = id(&ngoy);
        reussir(
            &banc,
            &banc.directeur,
            "POST",
            &format!("/employees/{employe}/status"),
            json!({
                "status": statut, "reason": motif, "version": version(&banc, employe).await,
            }),
        )
        .await;
    }
    assert_eq!(banc.audits("employee.archived").await, 1);
    assert_eq!(lire(&banc, &banc.directeur, "/employees").await["total"], 2);
    let liste = lire(&banc, &banc.directeur, "/employees?status=archived").await;
    assert_eq!(noms(&liste), ["Ngoy Aline"]);

    let fonctions = lire(&banc, &banc.directeur, "/functions").await;
    assert_eq!(
        fonctions["items"],
        json!([{ "name": "Enseignante", "count": 1 }, { "name": "Gardien", "count": 1 }])
    );
    refuser(
        &banc,
        &banc.directeur,
        "GET",
        "/employees?status=inconnu",
        Value::Null,
        INVALIDE,
    )
    .await;
    assert!(id(&mbuyi) != id(&ngoy));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_saisie_invalide_et_le_numero_deja_pris_sont_refuses() {
    let banc = banc().await;
    let refus = refuser(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        json!({
            "last_name": " ", "email": "sans-arobase", "phone": "12", "birth_date": "2090-01-01",
            "teacher": { "teacher_type": "autre" },
            "contract": { "start_date": "2026-09-01", "end_date": "2026-08-01",
                          "weekly_hours": "80", "base_salary_minor": -1, "currency": "EUR" },
        }),
        INVALIDE,
    )
    .await;
    for champ in [
        "last_name",
        "first_name",
        "email",
        "phone",
        "birth_date",
        "function_title",
        "hire_date",
        "teacher.teacher_type",
        "contract.contract_type_id",
        "contract.end_date",
        "contract.weekly_hours",
        "contract.base_salary_minor",
        "contract.currency",
    ] {
        assert!(
            details(&refus).contains(&format!("\"{champ} : ")),
            "{champ} absent de {}",
            details(&refus)
        );
    }
    assert_eq!(lire(&banc, &banc.directeur, "/employees").await["total"], 0);

    // Un numéro repris d'un ancien registre n'est pas réattribué.
    let saisie = |nom: &str| {
        json!({
            "last_name": nom, "first_name": "Jean", "function_title": "Secrétaire",
            "hire_date": "2026-09-01", "employee_number": "emp-00001",
        })
    };
    let premier = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        saisie("Kanku"),
    )
    .await;
    assert_eq!(premier["employee_number"], "EMP-00001");
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        saisie("Lumbala"),
        (StatusCode::CONFLICT, "EMPLOYEE_NUMBER_TAKEN"),
    )
    .await;
    let suivant = employe(&banc, "Lumbala", "Jean", "Secrétaire").await;
    assert_eq!(suivant["employee_number"], "EMP-00002");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_homonyme_est_signale_et_une_personne_connue_garde_son_identite() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    // Le jeu du banc garde les accents dans la clé de recherche, que
    // l'application retire toujours (`kernel::texte::cle_recherche`).
    sqlx::query(
        "UPDATE persons SET search_name = translate(search_name, 'îè', 'ie') WHERE tenant_id = $1",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("clés de recherche");
    // Irène Kabila est déjà connue comme mère d'élève.
    let saisie = |extra: Value| {
        let mut corps = json!({
            "last_name": "KABILA", "first_name": "Irene", "function_title": "Comptable",
            "hire_date": "2026-09-01", "phone": "+243 810 000 009",
        });
        for (cle, valeur) in extra.as_object().cloned().unwrap_or_default() {
            corps[cle] = valeur;
        }
        corps
    };
    let refus = refuser(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        saisie(json!({})),
        (StatusCode::CONFLICT, "POSSIBLE_DUPLICATE"),
    )
    .await;
    let candidat = &refus["data"]["candidates"][0];
    assert_eq!(candidat["profiles"], json!(["guardian"]));
    let personne = candidat["person"]["id"].clone();

    let rattache = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        saisie(json!({ "person_id": personne })),
    )
    .await;
    assert_eq!(rattache["person"]["id"], personne);
    assert_eq!(
        rattache["display_name"], "Kabila Irène",
        "identité conservée"
    );
    assert_eq!(
        rattache["phone"], "+243 810 000 009",
        "coordonnée vide complétée"
    );
    assert_eq!(rattache["is_guardian"], true);
    assert_eq!(rattache["account"]["email"], json!(ecole.parent.email));
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        saisie(json!({ "person_id": personne })),
        (StatusCode::CONFLICT, "EMPLOYEE_EXISTS"),
    )
    .await;

    // Un véritable homonyme se crée après confirmation.
    let homonyme = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        saisie(json!({ "allow_duplicate": true })),
    )
    .await;
    assert_ne!(homonyme["person"]["id"], personne);
    // L'identité d'un élève homonyme n'est jamais proposée.
    let (statut, corps) = ecrire(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        json!({
            "last_name": "Mbuyi", "first_name": "Benoît", "function_title": "Gardien",
            "hire_date": "2026-09-01",
        }),
    )
    .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_fiche_se_modifie_avec_la_version_lue() {
    let banc = banc().await;
    let cdi = type_contrat(&banc, "CDI").await;
    let fiche = employe(&banc, "Kasongo", "Paul", "Gardien").await;
    let chemin = format!("/employees/{}", id(&fiche));
    let saisie = |version: &Value| {
        json!({
            "last_name": "Kasongo", "first_name": "Jean-Paul", "function_title": "Chef gardien",
            "hire_date": "2024-09-02", "address": "12, avenue du Lac\nLimete", "version": version,
        })
    };
    let modifie = reussir(
        &banc,
        &banc.directeur,
        "PUT",
        &chemin,
        saisie(&fiche["version"]),
    )
    .await;
    assert_eq!(modifie["display_name"], "Kasongo Jean-Paul");
    assert_eq!(modifie["function_title"], "Chef gardien");
    assert_eq!(modifie["address"], "12, avenue du Lac\nLimete");
    assert!(modifie["version"].as_i64() > fiche["version"].as_i64());
    assert_eq!(banc.audits("employee.updated").await, 1);
    refuser(
        &banc,
        &banc.directeur,
        "PUT",
        &chemin,
        saisie(&fiche["version"]),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;

    // L'embauche ne peut pas passer après le début d'un contrat.
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("{chemin}/contracts"),
        json!({
            "contract_type_id": cdi, "start_date": "2024-09-02",
            "base_salary_minor": 100, "currency": "USD",
        }),
    )
    .await;
    let mut tardive = saisie(&modifie["version"]);
    tardive["hire_date"] = json!("2025-01-01");
    refuser(
        &banc,
        &banc.directeur,
        "PUT",
        &chemin,
        tardive,
        (StatusCode::UNPROCESSABLE_ENTITY, "HIRE_DATE_AFTER_CONTRACT"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_compte_ne_sert_qu_a_une_personne_et_se_detache() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let compte = banc.compte("COMPTABLE").await;
    let paul = id(&employe(&banc, "Kasongo", "Paul", "Comptable").await);
    let aline = id(&employe(&banc, "Ngoy", "Aline", "Comptable").await);
    let chemin = |employe: Uuid| format!("/employees/{employe}/account");
    let corps = json!({ "user_id": compte.user_id });

    let libres = lire(&banc, &banc.directeur, "/accounts").await;
    let trouver = |liste: &Value, compte: Uuid| -> Value {
        liste["items"]
            .as_array()
            .and_then(|items| items.iter().find(|ligne| ligne["user_id"] == json!(compte)))
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(trouver(&libres, compte.user_id)["linkable"], true);
    assert_eq!(
        trouver(&libres, compte.user_id)["roles"],
        json!(["Comptable"])
    );
    assert_eq!(
        trouver(&libres, ecole.enseignant.user_id)["linked_person"]["display_name"],
        "Kalala Grâce"
    );

    let disponibles = lire(&banc, &banc.directeur, "/accounts?available=true").await;
    assert!(
        disponibles["items"]
            .as_array()
            .is_some_and(|items| items.iter().all(|ligne| ligne["linkable"] == true))
    );
    let fiche = reussir(&banc, &banc.directeur, "POST", &chemin(paul), corps.clone()).await;
    assert_eq!(fiche["account"]["user_id"], json!(compte.user_id));
    assert_eq!(banc.audits("person.account_linked").await, 1);
    let refus = refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(aline),
        corps.clone(),
        (StatusCode::CONFLICT, "ACCOUNT_ALREADY_LINKED"),
    )
    .await;
    assert_eq!(refus["data"]["person"]["display_name"], "Kasongo Paul");
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(paul),
        json!({ "user_id": banc.directeur.user_id }),
        (StatusCode::CONFLICT, "PERSON_HAS_ACCOUNT"),
    )
    .await;
    // Un compte d'un autre établissement est introuvable.
    let (_, etranger) = banc.autre_etablissement().await;
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin(aline),
        json!({ "user_id": etranger.user_id }),
        INTROUVABLE,
    )
    .await;
    // Rattacher un compte demande aussi de pouvoir lire les utilisateurs.
    refuser(
        &banc,
        &compte,
        "POST",
        &chemin(aline),
        corps.clone(),
        INTERDIT,
    )
    .await;

    let fiche = reussir(
        &banc,
        &banc.directeur,
        "DELETE",
        &format!("{}?version={}", chemin(paul), fiche["version"]),
        Value::Null,
    )
    .await;
    assert_eq!(fiche["has_account"], false);
    reussir(&banc, &banc.directeur, "POST", &chemin(aline), corps).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_peut_etre_benevole_puis_devenir_employe() {
    let banc = banc().await;
    let prefet = banc.compte("PREFET_ETUDES").await;
    let benevole = reussir(
        &banc,
        &prefet,
        "POST",
        "/teachers",
        json!({ "last_name": "Tshala", "first_name": "Marie", "teacher_type": "both" }),
    )
    .await;
    assert_eq!(benevole["code"], "ENS-0001");
    assert_eq!(benevole["employee"], Value::Null);
    assert_eq!(benevole["assignable"], true);
    let personne = benevole["person"]["id"].clone();
    refuser(
        &banc,
        &prefet,
        "POST",
        "/teachers",
        json!({ "person_id": personne, "teacher_type": "both" }),
        (StatusCode::CONFLICT, "TEACHER_EXISTS"),
    )
    .await;

    let embauchee = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/employees",
        json!({ "person_id": personne, "function_title": "Enseignante", "hire_date": "2026-09-01" }),
    )
    .await;
    assert_eq!(embauchee["teacher"]["id"], benevole["id"]);
    let chemin = format!("/teachers/{}", id(&benevole));
    let relu = lire(&banc, &prefet, &chemin).await;
    assert_eq!(relu["employee"]["employee_number"], "EMP-00001");

    // Un employé existant reçoit un profil, au numéro d'employé par défaut.
    let paul = employe(&banc, "Kasongo", "Paul", "Enseignant").await;
    let profil = reussir(
        &banc,
        &banc.directeur,
        "POST",
        "/teachers",
        json!({ "employee_id": paul["id"], "teacher_type": "fundamental" }),
    )
    .await;
    assert_eq!(profil["code"], paul["employee_number"]);
    refuser(
        &banc,
        &prefet,
        "PUT",
        &chemin,
        json!({
            "code": profil["code"], "teacher_type": "both", "version": relu["version"],
        }),
        (StatusCode::CONFLICT, "TEACHER_CODE_TAKEN"),
    )
    .await;
    let modifie = reussir(
        &banc,
        &prefet,
        "PUT",
        &chemin,
        json!({ "teacher_type": "secondary", "status": "inactive", "version": relu["version"] }),
    )
    .await;
    assert_eq!(modifie["status"], "inactive");
    assert_eq!(modifie["assignable"], false);
    let affectables = lire(&banc, &prefet, "/teachers?assignable=true&q=marie").await;
    assert_eq!(affectables["total"], 0);
    let tous = lire(&banc, &prefet, "/teachers?q=tshala").await;
    assert_eq!(tous["total"], 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chaque_acces_exige_sa_permission() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let employe = employe_de(&banc, &ecole.enseignant).await;
    let comptable = banc.compte("COMPTABLE").await;
    let sans_role = banc.compte_sans_role().await;
    let identite = json!({
        "last_name": "Kanku", "first_name": "Jean", "function_title": "Gardien",
        "hire_date": "2026-09-01",
    });
    let lectures = [
        "/employees".to_string(),
        format!("/employees/{employe}"),
        "/functions".into(),
        "/accounts".into(),
        "/teachers".into(),
        format!("/teachers/{}", ecole.enseignant_id),
        format!("/teachers/{}/workload", ecole.enseignant_id),
        "/contract-types".into(),
        format!("/employees/{employe}/contracts"),
        format!("/employees/{employe}/status-impact?status=suspended"),
        "/assignments/overview".into(),
        "/assignments/homeroom".into(),
        "/assignments/courses".into(),
    ];
    for compte in [&ecole.enseignant, &ecole.parent, &ecole.eleve, &sans_role] {
        for chemin in &lectures {
            refuser(&banc, compte, "GET", chemin, Value::Null, INTERDIT).await;
        }
        refuser(
            &banc,
            compte,
            "POST",
            "/employees",
            identite.clone(),
            INTERDIT,
        )
        .await;
        refuser(
            &banc,
            compte,
            "POST",
            "/assignments/courses",
            json!({ "class_subject_id": ecole.cours_b[0], "teacher_id": ecole.enseignant_id }),
            INTERDIT,
        )
        .await;
    }

    // Le comptable lit les employés pour les payer ; il n'en crée ni n'en modifie.
    lire(&banc, &comptable, &format!("/employees/{employe}")).await;
    refuser(
        &banc,
        &comptable,
        "POST",
        "/employees",
        identite.clone(),
        INTERDIT,
    )
    .await;
    // Créer un employé ne donne ni profil, ni contrat, ni compte : chacun a sa permission.
    let secretaire = role_sur_mesure(&banc, &["employee.read", "employee.create"]).await;
    reussir(&banc, &secretaire, "POST", "/employees", identite.clone()).await;
    for (cle, valeur) in [
        ("teacher", json!({ "teacher_type": "both" })),
        ("contract", json!({ "start_date": "2026-09-01" })),
        ("user_id", json!(comptable.user_id)),
    ] {
        let mut corps = identite.clone();
        corps[cle] = valeur;
        refuser(&banc, &secretaire, "POST", "/employees", corps, INTERDIT).await;
    }
    for compte in [&comptable, &secretaire] {
        refuser(
            &banc,
            compte,
            "POST",
            &format!("/employees/{employe}/status"),
            json!({
                "status": "terminated", "reason": "Essai",
                "version": version(&banc, employe).await,
            }),
            INTERDIT,
        )
        .await;
    }
    for (chemin, corps) in [
        ("/contract-types", json!({ "code": "CDD", "name": "CDD" })),
        (
            "/teachers",
            json!({ "last_name": "A", "first_name": "B", "teacher_type": "both" }),
        ),
        (
            "/assignments/homeroom",
            json!({ "class_id": ecole.classe_a, "teacher_id": ecole.enseignant_id }),
        ),
    ] {
        refuser(&banc, &comptable, "POST", chemin, corps, INTERDIT).await;
    }
    // Le bibliothécaire consulte les enseignants, plus le fichier du personnel.
    let bibliothecaire = banc.compte("BIBLIOTHECAIRE").await;
    refuser(
        &banc,
        &bibliothecaire,
        "GET",
        "/employees",
        Value::Null,
        INTERDIT,
    )
    .await;
    // Lire les employés donne un nom et un téléphone : ni état civil, ni compte, ni
    // contrat, ni motif de suspension.
    let lecteur = role_sur_mesure(&banc, &["employee.read"]).await;
    let fiche = lire(&banc, &lecteur, &format!("/employees/{employe}")).await;
    for champ in [
        "account",
        "current_contract",
        "birth_date",
        "address",
        "status_reason",
    ] {
        assert!(fiche.get(champ).is_none(), "{champ}");
    }
    assert_eq!(fiche["has_account"], true);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_limite_a_une_classe_n_ouvre_pas_le_fichier_du_personnel() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let agent = id(&employe(&banc, "Mukendi", "Paul", "Intendant").await);
    let limitee = banc.compte("DIRECTEUR").await;
    limiter(&banc, &limitee, ecole.classe_a).await;
    let fiche = format!("/employees/{agent}");
    for chemin in [
        "/employees".to_string(),
        "/functions".to_string(),
        "/accounts".to_string(),
        fiche.clone(),
        format!("{fiche}/status-impact?status=on_leave"),
    ] {
        let (statut, corps) = banc
            .appeler("GET", &format!("/api/v1/staff{chemin}"), &limitee, None)
            .await;
        assert_eq!((statut, code(&corps)), INTERDIT, "{chemin} : {corps}");
    }
    let libre = banc.compte_sans_role().await.user_id;
    for (methode, chemin, corps) in [
        (
            "POST",
            "/employees".to_string(),
            json!({ "last_name": "Kasongo", "first_name": "Rose", "function_title": "Caissière",
                    "hire_date": "2026-09-01" }),
        ),
        (
            "PUT",
            fiche.clone(),
            json!({ "function_title": "Portier", "version": 2 }),
        ),
        (
            "POST",
            format!("{fiche}/status"),
            json!({ "status": "on_leave", "reason": "Congé annuel", "version": 2 }),
        ),
        (
            "POST",
            format!("{fiche}/account"),
            json!({ "user_id": libre }),
        ),
        (
            "POST",
            "/contract-types".to_string(),
            json!({ "code": "STG", "name": "Stage" }),
        ),
        (
            "POST",
            "/teachers".to_string(),
            json!({ "last_name": "Tshala", "first_name": "Marie", "teacher_type": "both" }),
        ),
        (
            "PUT",
            format!("/teachers/{}", ecole.enseignant_b_id),
            json!({ "code": "PRIS", "teacher_type": "both", "version": 1 }),
        ),
    ] {
        refuser(&banc, &limitee, methode, &chemin, corps, INTERDIT).await;
    }
    // Affecter les enseignants de sa classe suppose de lire leur liste.
    let enseignants = lire(&banc, &limitee, "/teachers").await;
    assert_eq!(enseignants["total"], 2, "{enseignants}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_autre_etablissement_ne_voit_ni_ne_modifie_rien() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (_, etranger) = banc.autre_etablissement().await;
    let cdi = type_contrat(&banc, "CDI").await;
    let employe = employe_de(&banc, &ecole.enseignant).await;
    let contrat = id(&reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{employe}/contracts"),
        json!({
            "contract_type_id": cdi, "start_date": "2024-09-02",
            "base_salary_minor": 100, "currency": "USD",
        }),
    )
    .await);
    let version = version(&banc, employe).await;
    let (titulariat, affectation): (Uuid, Uuid) = sqlx::query_as(
        "SELECT (SELECT id FROM homeroom_assignments WHERE tenant_id = $1 LIMIT 1),
                (SELECT id FROM teaching_assignments WHERE tenant_id = $1 LIMIT 1)",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("affectations");

    for chemin in [
        format!("/employees/{employe}"),
        format!("/employees/{employe}/contracts"),
        format!("/employees/{employe}/status-impact?status=suspended"),
        format!("/teachers/{}", ecole.enseignant_id),
        format!(
            "/teachers/{}/workload?year_id={}",
            ecole.enseignant_id, ecole.annee
        ),
        format!("/contracts/{contrat}"),
        format!("/contracts/{contrat}/salary-revisions"),
        format!("/assignments/overview?year_id={}", ecole.annee),
        "/employees/pas-un-identifiant".into(),
    ] {
        refuser(&banc, &etranger, "GET", &chemin, Value::Null, INTROUVABLE).await;
    }
    let identite = json!({
        "last_name": "X", "first_name": "Y", "function_title": "Z", "hire_date": "2024-09-02",
        "version": version,
    });
    for (methode, chemin, corps) in [
        ("PUT", format!("/employees/{employe}"), identite),
        (
            "POST",
            format!("/employees/{employe}/status"),
            json!({ "status": "terminated", "reason": "X", "version": version }),
        ),
        (
            "POST",
            format!("/employees/{employe}/account"),
            json!({ "user_id": etranger.user_id }),
        ),
        (
            "POST",
            "/teachers".into(),
            json!({ "employee_id": employe, "teacher_type": "both" }),
        ),
        (
            "PUT",
            format!("/teachers/{}", ecole.enseignant_id),
            json!({ "teacher_type": "both", "version": 1 }),
        ),
        (
            "PUT",
            format!("/contract-types/{cdi}"),
            json!({ "code": "CDI", "name": "CDI" }),
        ),
        (
            "POST",
            format!("/contracts/{contrat}/activate"),
            json!({ "version": 1 }),
        ),
        (
            "POST",
            format!("/contracts/{contrat}/end"),
            json!({ "end_date": "2026-01-01", "reason": "X", "version": 1 }),
        ),
        (
            "POST",
            format!("/contracts/{contrat}/salary-revisions"),
            json!({
                "effective_date": "2026-01-01", "base_salary_minor": 1, "currency": "USD",
                "reason": "X",
            }),
        ),
        (
            "POST",
            "/assignments/homeroom".into(),
            json!({ "class_id": ecole.classe_a, "teacher_id": ecole.enseignant_id }),
        ),
        (
            "POST",
            "/assignments/courses".into(),
            json!({ "class_subject_id": ecole.cours_a[0], "teacher_id": ecole.enseignant_id }),
        ),
        (
            "POST",
            format!("/assignments/homeroom/{titulariat}/end"),
            json!({}),
        ),
        (
            "POST",
            format!("/assignments/courses/{affectation}/end"),
            json!({}),
        ),
    ] {
        refuser(&banc, &etranger, methode, &chemin, corps, INTROUVABLE).await;
    }
    let (statut, vide) = ecrire(&banc, &etranger, "GET", "/employees", Value::Null).await;
    assert_eq!((statut, vide["total"].clone()), (StatusCode::OK, json!(0)));
    let (_, sans_annee) = ecrire(
        &banc,
        &etranger,
        "GET",
        "/assignments/overview",
        Value::Null,
    )
    .await;
    assert_eq!(code(&sans_annee), "NO_ACTIVE_YEAR");
}
