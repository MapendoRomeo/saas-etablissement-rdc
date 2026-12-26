//! FR-TCH-001, 006, 009 et 010 : compte d'un enseignant sans fiche d'employé, heures
//! confiées contre emploi du temps, historique, et coordonnées corrigées par la personne.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use crate::outils::{
    banc, cours_accessibles, details, ecrire, employe, employe_de, id, lire, refuser, reussir,
};

const INTROUVABLE: (StatusCode, &str) = (StatusCode::NOT_FOUND, "NOT_FOUND");
const PERIMEE: (StatusCode, &str) = (StatusCode::CONFLICT, "VERSION_CONFLICT");
const MOT_DE_PASSE: &str = "Fleuve-Congo-2026-enseignante";

/// Enseignante qui donne des cours sans être employée de l'école.
async fn benevole(banc: &Banc) -> Uuid {
    id(&reussir(
        banc,
        &banc.directeur,
        "POST",
        "/teachers",
        json!({
            "last_name": "Ilunga", "first_name": "Sara", "teacher_type": "secondary",
        }),
    )
    .await)
}

async fn confier(banc: &Banc, cours: Uuid, enseignant: Uuid) {
    reussir(
        banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({ "class_subject_id": cours, "teacher_id": enseignant }),
    )
    .await;
}

/// Avant et après du dernier événement d'audit de ce type.
async fn dernier_audit(banc: &Banc, action: &str) -> (Value, Value) {
    let (avant, apres): (Option<Value>, Option<Value>) = sqlx::query_as(
        "SELECT before_data, after_data FROM audit_events
         WHERE tenant_id = $1 AND action = $2 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(banc.tenant)
    .bind(action)
    .fetch_one(&banc.admin)
    .await
    .expect("audit");
    (avant.unwrap_or_default(), apres.unwrap_or_default())
}

/// Accepte l'invitation reçue à cette adresse, puis ouvre une session.
async fn accepter(banc: &Banc, jeton: &str, adresse: &str) -> Compte {
    let (statut, _, octets) = banc
        .appeler_brut(
            "POST",
            "/api/v1/invitations/accept",
            None,
            Some(json!({ "token": jeton, "password": MOT_DE_PASSE })),
            &[],
        )
        .await;
    let corps: Value = serde_json::from_slice(&octets).expect("JSON");
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let identifiant = |champ: &str| -> Uuid {
        corps[champ]
            .as_str()
            .and_then(|texte| texte.parse().ok())
            .unwrap_or_else(|| panic!("{champ} attendu : {corps}"))
    };
    let (user_id, membership_id) = (identifiant("user_id"), identifiant("membership_id"));
    let session = socle::session::creer_session(
        &banc.etat,
        user_id,
        banc.tenant,
        membership_id,
        None,
        Some("test"),
    )
    .await
    .unwrap_or_else(|_| panic!("session refusée"));
    Compte {
        user_id,
        membership_id,
        email: adresse.to_string(),
        jeton: format!("Bearer {}", session.access_token),
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_sans_fiche_d_employe_se_rattache_a_un_compte_et_s_en_detache() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let maths = ecole.cours_b[0];
    let sara = benevole(&banc).await;
    confier(&banc, maths, sara).await;
    let compte = banc.compte("ENSEIGNANT").await;
    assert!(cours_accessibles(&banc, &compte).await.is_empty());
    let chemin = format!("/teachers/{sara}/account");
    let demande = |compte: &Compte| json!({ "user_id": compte.user_id });

    // Gérer les enseignants ne suffit pas : ce lien ouvre l'accès à des élèves.
    refuser(
        &banc,
        &ecole.enseignant,
        "POST",
        &chemin,
        demande(&compte),
        (StatusCode::FORBIDDEN, "FORBIDDEN"),
    )
    .await;
    // Le compte d'une autre personne ne se partage pas.
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        demande(&ecole.enseignant),
        (StatusCode::CONFLICT, "ACCOUNT_ALREADY_LINKED"),
    )
    .await;
    let relie = reussir(&banc, &banc.directeur, "POST", &chemin, demande(&compte)).await;
    assert_eq!(relie["has_account"], true);
    assert_eq!(relie["account"]["email"], json!(compte.email));
    assert_eq!(banc.audits("person.account_linked").await, 1);
    assert_eq!(cours_accessibles(&banc, &compte).await, [maths]);
    let second = banc.compte("ENSEIGNANT").await;
    refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        demande(&second),
        (StatusCode::CONFLICT, "PERSON_HAS_ACCOUNT"),
    )
    .await;

    // Détacher ferme l'accès, sans fermer le compte.
    let version = relie["version"].as_i64().expect("version");
    let detacher = |version: i64| format!("{chemin}?version={version}");
    refuser(
        &banc,
        &banc.directeur,
        "DELETE",
        &detacher(version + 1),
        Value::Null,
        PERIMEE,
    )
    .await;
    let detache = reussir(
        &banc,
        &banc.directeur,
        "DELETE",
        &detacher(version),
        Value::Null,
    )
    .await;
    assert_eq!(
        (&detache["has_account"], &detache["account"]),
        (&json!(false), &Value::Null)
    );
    assert!(cours_accessibles(&banc, &compte).await.is_empty());
    let (avant, apres) = dernier_audit(&banc, "teacher.saved").await;
    assert_eq!(
        (&avant["account_user_id"], &apres["account_user_id"]),
        (&json!(compte.user_id), &Value::Null)
    );
    refuser(
        &banc,
        &banc.directeur,
        "DELETE",
        &detacher(version),
        Value::Null,
        (StatusCode::CONFLICT, "NO_ACCOUNT"),
    )
    .await;

    // Un enseignant employé garde une seule porte : sa fiche d'employé.
    for (methode, suite, corps) in [
        ("POST", "account".to_string(), demande(&second)),
        ("DELETE", "account?version=1".into(), Value::Null),
        ("POST", "invitation".into(), json!({ "email": "x@y.cd" })),
    ] {
        refuser(
            &banc,
            &banc.directeur,
            methode,
            &format!("/teachers/{}/{suite}", ecole.enseignant_id),
            corps,
            (StatusCode::CONFLICT, "TEACHER_IS_EMPLOYEE"),
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_enseignant_sans_fiche_d_employe_s_invite_et_trouve_ses_cours() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let sara = benevole(&banc).await;
    confier(&banc, ecole.cours_b[0], sara).await;
    let adresse = format!("sara-{}@exemple.cd", sara.simple());
    let chemin = format!("/teachers/{sara}/invitation");
    let vide = refuser(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        json!({}),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    assert!(details(&vide).contains("email : "), "{vide}");

    let (statut, invitee) = ecrire(
        &banc,
        &banc.directeur,
        "POST",
        &chemin,
        json!({ "email": adresse }),
    )
    .await;
    assert_eq!(statut, StatusCode::CREATED, "{invitee}");
    assert_eq!(invitee["invitation"]["email"], json!(adresse));
    assert_eq!(invitee["invitation_email_sent"], true);
    let jeton = banc
        .emails
        .messages()
        .iter()
        .rev()
        .find(|message| message.destinataire == adresse)
        .and_then(|message| message.corps_texte.split("token=").nth(1))
        .and_then(|suite| suite.split_whitespace().next())
        .expect("lien d'activation")
        .to_string();
    assert!(
        !invitee.to_string().contains(&jeton),
        "le jeton ne quitte jamais l'e-mail"
    );

    let compte = accepter(&banc, &jeton, &adresse).await;
    assert_eq!(cours_accessibles(&banc, &compte).await, [ecole.cours_b[0]]);
    let profil = lire(&banc, &banc.directeur, &format!("/teachers/{sara}")).await;
    assert_eq!(
        (&profil["account"]["email"], &profil["invitation"]),
        (&json!(adresse), &Value::Null)
    );
    // Ses coordonnées se corrigent, et la direction les lit sur sa fiche d'enseignante.
    let mienne = lire(&banc, &compte, "/me/contact").await;
    reussir(
        &banc,
        &compte,
        "PUT",
        "/me/contact",
        json!({ "phone": "0810000555", "version": mienne["version"] }),
    )
    .await;
    let chemin_profil = format!("/teachers/{sara}");
    assert_eq!(
        lire(&banc, &banc.directeur, &chemin_profil).await["contact"],
        json!({ "phone": "0810000555", "email": null, "address": null })
    );
    // Qui consulte seulement les enseignants ne lit ni ses coordonnées, ni son compte.
    let bibliothecaire = banc.compte("BIBLIOTHECAIRE").await;
    let vu = lire(&banc, &bibliothecaire, &chemin_profil).await;
    for reserve in ["contact", "account", "invitation"] {
        assert!(vu.get(reserve).is_none(), "{reserve} : {vu}");
    }
    // Employé, il a sa fiche : ses coordonnées n'ont pas deux adresses.
    let grace = format!("/teachers/{}", ecole.enseignant_id);
    assert!(
        lire(&banc, &banc.directeur, &grace)
            .await
            .get("contact")
            .is_none()
    );
    // Elle a son propre service, sans fiche d'employée.
    let service = lire(&banc, &compte, "/me/workload").await;
    assert_eq!(
        service["courses"][0]["class"]["display_name"],
        "1re Électronique B"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn chacun_corrige_ses_coordonnees_et_rien_d_autre() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let grace = &ecole.enseignant;
    let fiche = format!("/employees/{}", employe_de(&banc, grace).await);
    let avant = lire(&banc, &banc.directeur, &fiche).await;
    let moi = lire(&banc, grace, "/me/contact").await;
    let saisie = |version: &Value| {
        json!({
            "phone": "+243 810 000 777", "email": "grace.kalala@exemple.cd",
            "address": "12, avenue du Lac", "version": version,
            // Ce qui n'est pas une coordonnée est ignoré, même demandé.
            "last_name": "Autre", "function_title": "Directrice", "user_id": Uuid::now_v7(),
        })
    };
    let corrigees = reussir(&banc, grace, "PUT", "/me/contact", saisie(&moi["version"])).await;
    assert_eq!(corrigees["phone"], "+243 810 000 777");
    refuser(
        &banc,
        grace,
        "PUT",
        "/me/contact",
        saisie(&moi["version"]),
        PERIMEE,
    )
    .await;

    // La direction le voit ; nom et fonction n'ont pas bougé, ni l'adresse de connexion.
    let apres = lire(&banc, &banc.directeur, &fiche).await;
    assert_eq!(
        (&apres["phone"], &apres["email"], &apres["address"]),
        (
            &json!("+243 810 000 777"),
            &json!("grace.kalala@exemple.cd"),
            &json!("12, avenue du Lac")
        )
    );
    for champ in ["display_name", "function_title", "status"] {
        assert_eq!(apres[champ], avant[champ], "{champ}");
    }
    assert_eq!(apres["account"]["email"], json!(grace.email));
    assert_eq!(banc.audits("person.contact_updated").await, 1);
    let (_, trace) = dernier_audit(&banc, "person.contact_updated").await;
    assert_eq!(trace["address_changed"], true);
    assert!(
        !trace.to_string().contains("avenue du Lac"),
        "l'adresse ne se recopie pas dans le journal : {trace}"
    );

    let refus = refuser(
        &banc,
        grace,
        "PUT",
        "/me/contact",
        json!({ "phone": "abc", "email": "sans-arobase", "version": corrigees["version"] }),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    for champ in ["phone", "email"] {
        assert!(details(&refus).contains(&format!("{champ} : ")), "{refus}");
    }
    // Un membre du personnel qui n'enseigne pas a le même droit ; une famille, non.
    let gardien = employe(&banc, "Mutombo", "Paul", "Gardien").await;
    let compte = banc.compte("SURVEILLANT").await;
    reussir(
        &banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{}/account", id(&gardien)),
        json!({ "user_id": compte.user_id }),
    )
    .await;
    let sien = lire(&banc, &compte, "/me/contact").await;
    reussir(
        &banc,
        &compte,
        "PUT",
        "/me/contact",
        json!({ "phone": "0810000888", "version": sien["version"] }),
    )
    .await;
    for famille in [&ecole.parent, &ecole.eleve] {
        refuser(
            &banc,
            famille,
            "GET",
            "/me/contact",
            Value::Null,
            INTROUVABLE,
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_historique_d_un_enseignant_reunit_cours_classes_et_remplacements() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (maths, francais) = (ecole.cours_a[0], ecole.cours_a[1]);
    let (_, joel) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    // Le français passe à Joël ; il a remplacé Grâce en mathématiques la semaine passée.
    confier(&banc, francais, joel).await;
    banc.remplacer(
        (ecole.classe_a, Some(maths)),
        ecole.enseignant_id,
        joel,
        (-9, -3),
    )
    .await;
    let lignes = async |enseignant: Uuid| -> Vec<(Value, Value, Value)> {
        let page = lire(
            &banc,
            &banc.directeur,
            &format!("/teachers/{enseignant}/history"),
        )
        .await;
        assert_eq!(page["total"], json!(page["items"].as_array().map(Vec::len)));
        page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|ligne| {
                assert_eq!(ligne["year"]["name"], "2026-2027", "{ligne}");
                (
                    ligne["kind"].clone(),
                    ligne["subject"]["name"].clone(),
                    ligne["status"].clone(),
                )
            })
            .collect()
    };
    let de_grace = lignes(ecole.enseignant_id).await;
    assert_eq!(de_grace.len(), 3, "{de_grace:?}");
    for attendue in [
        (json!("course"), json!("Mathématiques"), json!("active")),
        (json!("course"), json!("Français"), json!("ended")),
        (json!("replaced"), json!("Mathématiques"), json!("dated")),
    ] {
        assert!(de_grace.contains(&attendue), "{attendue:?} : {de_grace:?}");
    }
    let de_joel = lignes(joel).await;
    assert_eq!(
        de_joel,
        [
            (json!("course"), json!("Français"), json!("active")),
            (json!("substitute"), json!("Mathématiques"), json!("dated")),
        ],
        "du plus récent au plus ancien"
    );
    let page = lire(&banc, &banc.directeur, &format!("/teachers/{joel}/history")).await;
    assert_eq!(page["items"][1]["other"]["display_name"], "Kalala Grâce");

    // Un rôle limité à l'autre classe n'y lit rien de celle-ci.
    let limite = banc.compte_limite("DIRECTEUR_ETUDES", ecole.classe_b).await;
    assert_eq!(
        lire(&banc, &limite, &format!("/teachers/{joel}/history")).await["total"],
        0
    );
    refuser(
        &banc,
        &banc.directeur,
        "GET",
        &format!("/teachers/{}/history", Uuid::now_v7()),
        Value::Null,
        INTROUVABLE,
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_heures_confiees_se_comparent_a_l_emploi_du_temps() {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let chemin = format!("/teachers/{}/workload", ecole.enseignant_id);
    // Aucun emploi du temps publié : rien à comparer, et surtout pas zéro heure.
    let sans = lire(&banc, &banc.directeur, &chemin).await;
    assert_eq!(
        (&sans["planned_hours"], &sans["planned_expected_hours"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(sans["courses"][0]["planned_hours"], Value::Null);

    // Mathématiques : une séance simple et une séance double, donc trois heures sur quatre.
    sqlx::query(
        "WITH creneaux AS (
             INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label)
             VALUES (gen_random_uuid(), $1, 1, '07:30', '08:20', 'Lundi'),
                    (gen_random_uuid(), $1, 2, '07:30', '09:10', 'Mardi')
             RETURNING id
         ), emploi AS (
             INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, status, created_by)
             VALUES (gen_random_uuid(), $1, $2, $3, 'published', $4) RETURNING id
         )
         INSERT INTO timetable_entries
             (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
         SELECT gen_random_uuid(), $1, emploi.id, $5, $6, creneaux.id FROM emploi, creneaux",
    )
    .bind(banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.classe_a)
    .bind(banc.directeur.user_id)
    .bind(ecole.cours_a[0])
    .bind(ecole.enseignant_id)
    .execute(&banc.admin)
    .await
    .expect("emploi du temps");
    let charge = lire(&banc, &banc.directeur, &chemin).await;
    let cours = |matiere: &str| -> Value {
        charge["courses"]
            .as_array()
            .and_then(|cours| cours.iter().find(|c| c["subject"]["name"] == matiere))
            .cloned()
            .expect("cours")
    };
    assert_eq!(
        (
            &cours("Mathématiques")["weekly_hours"],
            &cours("Mathématiques")["planned_hours"]
        ),
        (&json!("4.0"), &json!("3"))
    );
    assert_eq!(
        cours("Français")["planned_hours"],
        "0",
        "attendu, pas placé"
    );
    assert_eq!(charge["planned_hours"], "3");
    assert_eq!(charge["planned_expected_hours"], "8.0");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_numero_d_un_employe_se_corrige_et_reste_unique() {
    let banc = banc().await;
    let paul = employe(&banc, "Mutombo", "Paul", "Gardien").await;
    let autre = employe(&banc, "Kasongo", "Aline", "Secrétaire").await;
    let chemin = format!("/employees/{}", id(&paul));
    let saisie = |numero: Value, version: &Value| {
        json!({
            "last_name": "Mutombo", "first_name": "Paul", "function_title": "Gardien",
            "hire_date": "2024-09-02", "birth_place": "Kananga", "nationality": "Congolaise",
            "employee_number": numero, "version": version,
        })
    };
    let refus = refuser(
        &banc,
        &banc.directeur,
        "PUT",
        &chemin,
        saisie(autre["employee_number"].clone(), &paul["version"]),
        (StatusCode::CONFLICT, "EMPLOYEE_NUMBER_TAKEN"),
    )
    .await;
    assert!(refus.to_string().contains("employee_number"), "{refus}");
    let corrige = reussir(
        &banc,
        &banc.directeur,
        "PUT",
        &chemin,
        saisie(json!("gar-07"), &paul["version"]),
    )
    .await;
    assert_eq!(
        (
            &corrige["employee_number"],
            &corrige["birth_place"],
            &corrige["nationality"]
        ),
        (&json!("GAR-07"), &json!("Kananga"), &json!("Congolaise"))
    );
    let (avant, apres) = dernier_audit(&banc, "employee.updated").await;
    assert_eq!(
        (&avant["employee_number"], &apres["employee_number"]),
        (&paul["employee_number"], &json!("GAR-07"))
    );
    // Un écran qui ne connaît pas ce champ ne l'efface pas.
    let mut ancien = saisie(Value::Null, &corrige["version"]);
    ancien
        .as_object_mut()
        .expect("objet")
        .remove("employee_number");
    let garde = reussir(&banc, &banc.directeur, "PUT", &chemin, ancien).await;
    assert_eq!(garde["employee_number"], "GAR-07");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_enseignants_se_trient_par_nom_code_ou_heures() {
    let banc = banc().await;
    banc.ecole().await;
    let noms = async |tri: &str| -> Vec<Value> {
        lire(&banc, &banc.directeur, &format!("/teachers?sort={tri}")).await["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|ligne| ligne["display_name"].clone())
            .collect()
    };
    let (grace, henri) = (json!("Kalala Grâce"), json!("Ngoy Henri"));
    assert_eq!(noms("last_name").await, [grace.clone(), henri.clone()]);
    assert_eq!(noms("-last_name").await, [henri.clone(), grace.clone()]);
    // Huit heures confiées à Grâce, quatre à Henri.
    assert_eq!(
        noms("-assigned_hours").await,
        [grace.clone(), henri.clone()]
    );
    assert_eq!(noms("assigned_hours").await, [henri, grace]);
    refuser(
        &banc,
        &banc.directeur,
        "GET",
        "/teachers?sort=salaire",
        Value::Null,
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_ecran_reste_ouvert_ne_detache_pas_le_compte_qu_un_autre_vient_de_rattacher() {
    let banc = banc().await;
    banc.ecole().await;
    let sara = benevole(&banc).await;
    let (premier, second) = (
        banc.compte("ENSEIGNANT").await,
        banc.compte("ENSEIGNANT").await,
    );
    let chemin = format!("/teachers/{sara}/account");
    let rattacher = async |compte: &Compte| {
        reussir(
            &banc,
            &banc.directeur,
            "POST",
            &chemin,
            json!({ "user_id": compte.user_id }),
        )
        .await["version"]
            .clone()
    };
    let lue = rattacher(&premier).await;
    // Une collègue corrige l'erreur entre-temps : l'autre écran montre encore le premier compte.
    reussir(
        &banc,
        &banc.directeur,
        "DELETE",
        &format!("{chemin}?version={lue}"),
        Value::Null,
    )
    .await;
    rattacher(&second).await;
    refuser(
        &banc,
        &banc.directeur,
        "DELETE",
        &format!("{chemin}?version={lue}"),
        Value::Null,
        PERIMEE,
    )
    .await;
    let profil = lire(&banc, &banc.directeur, &format!("/teachers/{sara}")).await;
    assert_eq!(profil["account"]["email"], json!(second.email));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn inviter_a_l_adresse_corrigee_annule_le_premier_lien() {
    let banc = banc().await;
    banc.ecole().await;
    let sara = benevole(&banc).await;
    let chemin = format!("/teachers/{sara}/invitation");
    let (fausse, bonne) = (
        format!("autre-{}@exemple.cd", sara.simple()),
        format!("sara-{}@exemple.cd", sara.simple()),
    );
    for adresse in [&fausse, &bonne] {
        let (statut, corps) = ecrire(
            &banc,
            &banc.directeur,
            "POST",
            &chemin,
            json!({ "email": adresse }),
        )
        .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        assert_eq!(corps["invitation"]["email"], json!(adresse));
    }
    let statuts: Vec<(String, String)> = sqlx::query_as(
        "SELECT email, status FROM tenant_invitations WHERE tenant_id = $1 AND email = ANY($2)
         ORDER BY created_at",
    )
    .bind(banc.tenant)
    .bind([&fausse, &bonne].map(String::as_str))
    .fetch_all(&banc.admin)
    .await
    .expect("invitations");
    assert_eq!(
        statuts,
        [
            (fausse, "revoked".to_string()),
            (bonne, "pending".to_string())
        ],
        "le lien parti chez quelqu'un d'autre ne vaut plus rien"
    );
    assert_eq!(banc.audits("iam.invitation_revoked").await, 1);
}
