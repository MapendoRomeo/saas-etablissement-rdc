//! Importer ses élèves (FR-STD-014, US-07-07, US-23-01) : déposer, relire, corriger,
//! confirmer, annuler.

use std::time::{Duration, Instant};

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte};
use uuid::Uuid;

use crate::{banc, dernier_audit, id, refuse};

const IMPORTS: &str = "/api/v1/students/imports";
const TITRES: &str = "Nom;Post-nom;Prénom;Sexe;Date de naissance;Classe;Matricule;Catégorie;\
                      Tuteur 1 : nom;Tuteur 1 : prénom;Tuteur 1 : lien;Tuteur 1 : téléphone;\
                      Tuteur 2 : nom;Tuteur 2 : prénom;Tuteur 2 : lien";

fn depot(octets: &[u8]) -> Value {
    json!({ "file_name": "C:\\Élèves\\liste.csv", "content_base64": STANDARD.encode(octets) })
}

/// Fichier de l'école : cinq lignes, dont trois à régler.
fn liste() -> String {
    [
        TITRES,
        "Ngoy;wa;Sarah;Fille;14/03/2012;1re Électronique A;;;Ngoy;Paul;Père;0812 345 670;Mbuyi;Rose;Mère",
        "Ngoy;;Daniel;M;2 mai 2014;1ère electronique a;A-77;;NGOY;Paul;papa;812345670;Mbuyi;Rose;maman",
        "Lukusa;;Merveille;F;31/02/2013;1re Électronique B;;;Lukusa;Jean;Oncle;0998765432;;;",
        "Tshala;;Ruth;F;05/06/2013;1 B;;;Tshala;Anne;Mère;0998765431;;;",
        "Ngoy;Wa;Sarah;F;14-03-2012;;;;Ngoy;Paul;Père;0812345670;;;",
    ]
    .join("\r\n")
}

async fn deposer(banc: &Banc, octets: &[u8]) -> Value {
    let (statut, corps) = banc
        .appeler("POST", IMPORTS, &banc.directeur, Some(depot(octets)))
        .await;
    assert_eq!(statut, StatusCode::CREATED, "{corps}");
    corps
}

async fn lire(banc: &Banc, chemin: &str) -> Value {
    let (statut, corps) = banc
        .appeler("GET", &format!("{IMPORTS}/{chemin}"), &banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

async fn corriger(banc: &Banc, import: Uuid, correction: Value) -> Value {
    let chemin = format!("{IMPORTS}/{import}/rows");
    let (statut, corps) = banc
        .appeler("PUT", &chemin, &banc.directeur, Some(correction))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    corps
}

async fn confirmer(banc: &Banc, import: Uuid, cle: &str, ajout: Value) -> (StatusCode, Value) {
    let resume = lire(banc, &import.to_string()).await;
    let mut saisie = json!({ "version": resume["version"], "count": resume["counts"]["ready"] });
    for (champ, valeur) in ajout.as_object().expect("objet") {
        saisie[champ] = valeur.clone();
    }
    banc.appeler_avec(
        "POST",
        &format!("{IMPORTS}/{import}/confirm"),
        &banc.directeur,
        Some(saisie),
        &[("Idempotency-Key", cle)],
    )
    .await
}

/// Lignes d'une table de cette école.
async fn compter(banc: &Banc, table: &'static str) -> i64 {
    let instruction = match table {
        "students" => "SELECT count(*) FROM students WHERE tenant_id = $1",
        "persons" => "SELECT count(*) FROM persons WHERE tenant_id = $1",
        "guardians" => "SELECT count(*) FROM guardians WHERE tenant_id = $1",
        "guardian_students" => "SELECT count(*) FROM guardian_students WHERE tenant_id = $1",
        "enrollments" => "SELECT count(*) FROM enrollments WHERE tenant_id = $1",
        "enrollment_class_history" => {
            "SELECT count(*) FROM enrollment_class_history WHERE tenant_id = $1"
        }
        "student_import_rows" => "SELECT count(*) FROM student_import_rows WHERE tenant_id = $1",
        "student_imports" => "SELECT count(*) FROM student_imports WHERE tenant_id = $1",
        autre => panic!("table inconnue : {autre}"),
    };
    sqlx::query_scalar(instruction)
        .bind(banc.tenant)
        .fetch_one(&banc.admin)
        .await
        .expect("décompte")
}

const TABLES: [&str; 6] = [
    "students",
    "persons",
    "guardians",
    "guardian_students",
    "enrollments",
    "enrollment_class_history",
];

async fn photographie(banc: &Banc) -> Vec<i64> {
    let mut nombres = Vec::new();
    for table in TABLES {
        nombres.push(compter(banc, table).await);
    }
    nombres
}

fn champs(liste: &Value) -> Vec<&str> {
    let liste = liste.as_array().expect("liste");
    liste.iter().filter_map(|c| c["field"].as_str()).collect()
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_apercu_montre_chaque_ligne_sans_rien_ecrire() {
    let (banc, _) = banc().await;
    let avant = photographie(&banc).await;
    let resume = deposer(&banc, liste().as_bytes()).await;
    assert_eq!(resume["file_name"], "liste.csv", "sans le chemin du poste");
    assert_eq!(resume["academic_year"]["name"], "2026-2027");
    assert_eq!(
        resume["counts"],
        json!({ "total": 5, "ready": 2, "duplicate": 1, "error": 2, "skipped": 0, "imported": 0 })
    );
    assert_eq!(
        resume["unknown_classes"],
        json!([{ "label": "1 B", "count": 1 }])
    );
    assert_eq!(
        photographie(&banc).await,
        avant,
        "aucun élève avant la confirmation"
    );
    assert_eq!(banc.audits("student.created").await, 0);

    let import = resume["id"].as_str().expect("identifiant");
    let lignes = lire(&banc, &format!("{import}/rows")).await;
    assert_eq!(lignes["total"], 5);
    let lignes = lignes["items"].as_array().expect("lignes");
    let numeros: Vec<i64> = lignes.iter().filter_map(|l| l["line"].as_i64()).collect();
    assert_eq!(numeros, [2, 3, 4, 5, 6], "numéros du tableur");
    assert_eq!(lignes[0]["state"], "ready");
    // Ligne 4 : la colonne, et quoi corriger.
    assert_eq!(lignes[2]["state"], "error");
    assert_eq!(champs(&lignes[2]["errors"]), ["birth_date"]);
    assert_eq!(lignes[2]["errors"][0]["column"], "Date de naissance");
    let message = lignes[2]["errors"][0]["message"].as_str().expect("message");
    assert!(
        message.contains("31/02/2013") && message.contains("jour/mois/année"),
        "{message}"
    );
    assert_eq!(champs(&lignes[3]["errors"]), ["class"]);
    // Ligne 6 : la même élève que la ligne 2, écrite autrement.
    assert_eq!(lignes[4]["state"], "duplicate");
    assert_eq!(lignes[4]["duplicates"][0]["line"], 2);
    assert_eq!(
        champs(&lignes[4]["notices"]),
        ["class"],
        "sans classe : un avis"
    );

    let erreurs = lire(
        &banc,
        &format!("{import}/rows?state=error&page_size=1&page=2"),
    )
    .await;
    assert_eq!(
        (&erreurs["total"], &erreurs["items"][0]["line"]),
        (&json!(2), &json!(5))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_lignes_bonnes_s_importent_et_les_autres_attendent() {
    let (banc, ecole) = banc().await;
    let resume = deposer(&banc, liste().as_bytes()).await;
    let import = id(&resume["id"]);
    let (statut, corps) = confirmer(
        &banc,
        import,
        "import-un",
        json!({ "enrollment_date": "2026-09-07" }),
    )
    .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["status"], "imported");
    assert_eq!(corps["imported_count"], 2);
    assert_eq!(corps["pending_count"], 3);
    let resume = lire(&banc, &import.to_string()).await;
    assert_eq!(resume["counts"]["imported"], 2);
    assert_eq!(resume["counts"]["error"], 2, "gardées pour être corrigées");

    let lignes = lire(&banc, &format!("{import}/rows?state=imported")).await;
    let sarah = id(&lignes["items"][0]["student"]["id"]);
    assert_eq!(
        lignes["items"][0]["values"],
        json!({}),
        "le texte lu n'est plus gardé"
    );
    let (_, fiche) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{sarah}"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(fiche["display_name"], "Ngoy wa Sarah");
    assert_eq!(
        (&fiche["gender"], &fiche["birth_date"]),
        (&json!("F"), &json!("2012-03-14"))
    );
    assert!(
        fiche["matricule"]
            .as_str()
            .is_some_and(|m| m.starts_with("ELV-2026-")),
        "{fiche}"
    );
    assert_eq!(fiche["admission_date"], "2026-09-07");
    let inscription = &fiche["current_enrollment"];
    assert_eq!(id(&inscription["class"]["id"]), ecole.classe_a);
    assert_eq!(inscription["enrollment_date"], "2026-09-07");
    assert_eq!(inscription["class_history"][0]["end_date"], Value::Null);
    let tuteurs = fiche["guardians"].as_array().expect("tuteurs");
    assert_eq!(tuteurs.len(), 2);
    assert_eq!(tuteurs[0]["is_primary"], true);
    assert_eq!(tuteurs[0]["phone"], "+243812345670");
    assert_eq!(tuteurs[0]["relationship_type"], "father");
    assert_eq!(
        tuteurs[0]["verified"], false,
        "l'accès du parent attend une vérification"
    );

    // Daniel, son frère : même père et même mère, une seule fiche chacun.
    let daniel = id(&lignes["items"][1]["student"]["id"]);
    let (_, frere) = banc
        .appeler(
            "GET",
            &format!("/api/v1/students/{daniel}"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(frere["matricule"], "A-77");
    for rang in [0, 1] {
        assert_eq!(
            frere["guardians"][rang]["guardian_id"], tuteurs[rang]["guardian_id"],
            "tuteur {rang}"
        );
    }
    for (action, nombre) in [
        ("student_import.deposited", 1),
        ("student_import.confirmed", 1),
        ("student.created", 2),
        ("guardian.created", 2),
        ("guardian.linked", 4),
        ("enrollment.created", 2),
    ] {
        assert_eq!(banc.audits(action).await, nombre, "{action}");
    }
    // Chaque fiche garde son auteur et son import ; un téléphone y est masqué.
    let (auteur, masque, trace): (Uuid, String, Value) = sqlx::query_as(
        "SELECT actor_user_id, after_data->>'phone', metadata FROM audit_events
         WHERE tenant_id = $1 AND action = 'guardian.created' AND after_data->>'first_name' = 'Paul'",
    )
    .bind(banc.tenant)
    .fetch_one(&banc.admin)
    .await
    .expect("audit");
    assert_eq!(auteur, banc.directeur.user_id);
    assert_eq!(masque, "••••70");
    assert_eq!(id(&trace["import_id"]), import);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ligne_se_corrige_et_une_classe_inconnue_s_associe_une_fois_pour_toutes() {
    let (banc, ecole) = banc().await;
    let resume = deposer(&banc, liste().as_bytes()).await;
    let import = id(&resume["id"]);

    let ligne = corriger(
        &banc,
        import,
        json!({ "line": 4, "version": 1, "values": { "birth_date": "28 fév 2013", "class": "9e Z" } }),
    )
    .await;
    assert_eq!(
        champs(&ligne["errors"]),
        ["class"],
        "la date est comprise, la classe non"
    );
    // Quelqu'un corrige la même ligne d'après un écran plus ancien.
    refuse(
        &banc,
        "PUT",
        &format!("{IMPORTS}/{import}/rows"),
        &banc.directeur,
        Some(json!({ "line": 4, "version": 1, "values": { "class": "" } })),
        (StatusCode::CONFLICT, "VERSION_CONFLICT"),
    )
    .await;

    // « 1 B » et « 9e Z » : un geste par nom, quel que soit le nombre d'élèves.
    for nom in ["1 B", "9e Z"] {
        let (statut, corps) = banc
            .appeler(
                "PUT",
                &format!("{IMPORTS}/{import}/classes"),
                &banc.directeur,
                Some(json!({ "label": nom, "class_id": ecole.classe_b })),
            )
            .await;
        assert_eq!(
            (statut, &corps["count"]),
            (StatusCode::OK, &json!(1)),
            "{corps}"
        );
    }
    // Le doublon de la ligne 6 est créé malgré tout, puis laissé de côté.
    let ligne = corriger(
        &banc,
        import,
        json!({ "line": 6, "version": 1, "decision": "create" }),
    )
    .await;
    assert_eq!(ligne["state"], "ready");
    // Prête, mais sans classe : l'écran le compte et mène à elle avant de confirmer.
    let resume = lire(&banc, &import.to_string()).await;
    assert_eq!(
        (&resume["without_class"], &resume["noticed"]),
        (&json!(1), &json!(1))
    );
    let remarquees = lire(&banc, &format!("{import}/rows?state=noticed")).await;
    assert_eq!(
        (&remarquees["total"], &remarquees["items"][0]["line"]),
        (&json!(1), &json!(6))
    );
    // Une identité retouchée se juge de nouveau : la décision portait sur l'ancienne.
    let ligne = corriger(
        &banc,
        import,
        json!({ "line": 6, "version": 2, "values": { "birth_date": "14 mars 2012" } }),
    )
    .await;
    assert_eq!(ligne["state"], "duplicate");
    let ligne = corriger(
        &banc,
        import,
        json!({ "line": 6, "version": 3, "decision": "skip" }),
    )
    .await;
    assert_eq!(ligne["state"], "skipped");

    let (statut, corps) = confirmer(&banc, import, "import-corrige", json!({})).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["pending_count"], 0);
    assert_eq!(
        lire(&banc, &import.to_string()).await["counts"],
        json!({ "total": 5, "ready": 0, "duplicate": 0, "error": 0, "skipped": 1, "imported": 4 })
    );
    let effectif: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM enrollments WHERE class_id = $1 AND status = 'active'",
    )
    .bind(ecole.classe_b)
    .fetch_one(&banc.admin)
    .await
    .expect("effectif");
    assert_eq!(
        effectif,
        i64::try_from(ecole.eleves_b.len()).expect("nombre") + 2
    );

    // Une colonne inventée ou une ligne déjà importée ne se corrige pas.
    let chemin = format!("{IMPORTS}/{import}/rows");
    refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(json!({ "line": 6, "version": 3, "values": { "salaire": "1" } })),
        (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
    )
    .await;
    refuse(
        &banc,
        "PUT",
        &chemin,
        &banc.directeur,
        Some(json!({ "line": 2, "version": 2, "values": { "last_name": "X" } })),
        (StatusCode::CONFLICT, "ROW_IMPORTED"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn confirmer_deux_fois_ne_cree_rien_de_plus() {
    let (banc, _) = banc().await;
    let resume = deposer(&banc, liste().as_bytes()).await;
    let import = id(&resume["id"]);
    let chemin = format!("{IMPORTS}/{import}/confirm");
    let saisie = json!({ "version": resume["version"], "count": 2 });
    let envoyer = async |cle: &str, saisie: &Value| {
        banc.appeler_avec(
            "POST",
            &chemin,
            &banc.directeur,
            Some(saisie.clone()),
            &[("Idempotency-Key", cle)],
        )
        .await
    };
    let (statut, corps) = envoyer("cle-perimee", &json!({ "version": 1, "count": 5 })).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("IMPORT_CHANGED"))
    );
    let premiere = envoyer("cle-import-1", &saisie).await;
    assert_eq!(premiere.0, StatusCode::OK, "{}", premiere.1);
    let apres = photographie(&banc).await;
    // Le réseau a coupé : le même envoi rend la même réponse.
    assert_eq!(envoyer("cle-import-1", &saisie).await, premiere);
    // Une autre clé, d'après l'écran d'avant.
    let (statut, corps) = envoyer("cle-import-2", &saisie).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("VERSION_CONFLICT"))
    );
    assert_eq!(photographie(&banc).await, apres);

    // Le même fichier déposé de nouveau : ses élèves sont reconnus, un par un.
    let second = deposer(&banc, liste().as_bytes()).await;
    assert_ne!(second["already_imported_at"], Value::Null);
    assert_eq!(second["counts"]["ready"], 0);
    assert_eq!(second["counts"]["duplicate"], 3);
    let ligne = lire(
        &banc,
        &format!("{}/rows?state=duplicate", id(&second["id"])),
    )
    .await;
    assert_eq!(
        ligne["items"][1]["duplicates"][0]["student"]["matricule"],
        "A-77"
    );
    refuse(
        &banc,
        "POST",
        &format!("{IMPORTS}/{}/cancel", id(&second["id"])),
        &banc.directeur,
        None,
        (StatusCode::CONFLICT, "IMPORT_NOT_CONFIRMED"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_import_s_annule_en_bloc_tant_que_rien_n_a_ete_fait() {
    let (banc, _) = banc().await;
    let avant = photographie(&banc).await;
    let importer = async |cle: &str| {
        let import = id(&deposer(&banc, liste().as_bytes()).await["id"]);
        let (statut, corps) = confirmer(&banc, import, cle, json!({})).await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        import
    };
    let import = importer("import-a-annuler").await;
    let (statut, corps) = banc
        .appeler(
            "POST",
            &format!("{IMPORTS}/{import}/cancel"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(
        (statut, corps),
        (StatusCode::OK, json!({ "students": 2, "guardians": 2 }))
    );
    assert_eq!(
        photographie(&banc).await,
        avant,
        "tout ce qui a été créé est retiré"
    );
    assert_eq!(compter(&banc, "student_import_rows").await, 0);
    assert_eq!(banc.audits("student_import.cancelled").await, 1);
    assert_eq!(banc.audits("student.removed").await, 2);
    let (retire, _) = dernier_audit(&banc, "student.removed").await;
    assert!(
        retire.expect("avant")["display_name"]
            .as_str()
            .is_some_and(|n| n.starts_with("Ngoy"))
    );
    let (_, liste_des_imports) = banc.appeler("GET", IMPORTS, &banc.directeur, None).await;
    assert_eq!(liste_des_imports["items"][0]["status"], "cancelled");
    assert_eq!(liste_des_imports["items"][0]["imported_count"], 2);
    refuse(
        &banc,
        "POST",
        &format!("{IMPORTS}/{import}/cancel"),
        &banc.directeur,
        None,
        (StatusCode::CONFLICT, "IMPORT_CANCELLED"),
    )
    .await;

    // Chaque usage d'un élève importé arrête tout, et dit pourquoi.
    let import = importer("import-utilise").await;
    let lignes = lire(&banc, &format!("{import}/rows?state=imported")).await;
    let eleve = id(&lignes["items"][0]["student"]["id"]);
    let photo = photographie(&banc).await;
    let refuser = async |attendu: &str| {
        let corps = refuse(
            &banc,
            "POST",
            &format!("{IMPORTS}/{import}/cancel"),
            &banc.directeur,
            None,
            (StatusCode::CONFLICT, "IMPORT_IN_USE"),
        )
        .await;
        let message = corps["message"].as_str().unwrap_or_default().to_string();
        assert!(message.contains(attendu), "{message}");
        assert_eq!(photographie(&banc).await, photo, "rien n'a été retiré");
    };
    let executer = async |instruction: &'static str| {
        sqlx::query(instruction)
            .bind(banc.tenant)
            .bind(eleve)
            .bind(banc.directeur.user_id)
            .execute(&banc.admin)
            .await
            .expect("préparation");
    };
    executer(
        "INSERT INTO invoices (id, tenant_id, academic_year_id, student_id, enrollment_id, currency,
                               created_by)
         SELECT gen_random_uuid(), $1, academic_year_id, $2, id, 'USD', $3
         FROM enrollments WHERE tenant_id = $1 AND student_id = $2",
    )
    .await;
    refuser("a déjà une facture").await;
    executer(
        "DELETE FROM invoices WHERE tenant_id = $1 AND student_id = $2 AND $3::uuid IS NOT NULL",
    )
    .await;
    executer(
        "UPDATE guardian_students SET verified_at = now(), verified_by = $3, updated_at = now()
         WHERE tenant_id = $1 AND student_id = $2",
    )
    .await;
    refuser("tuteurs a été modifié, vérifié ou lié").await;
    executer(
        "UPDATE guardian_students SET verified_at = NULL, verified_by = NULL, updated_at = created_at
         WHERE tenant_id = $1 AND student_id = $2 AND $3::uuid IS NOT NULL",
    )
    .await;
    // Une fiche corrigée à la main depuis l'import : la retirer effacerait ce travail.
    let chemin = format!("/api/v1/students/{eleve}");
    let (_, fiche) = banc.appeler("GET", &chemin, &banc.directeur, None).await;
    let corrigee = json!({
        "last_name": fiche["last_name"], "middle_name": fiche["middle_name"], "first_name": "Sara",
        "gender": "F", "birth_date": fiche["birth_date"], "matricule": fiche["matricule"],
        "admission_date": fiche["admission_date"], "version": fiche["version"],
        "confirm_duplicate": true,
    });
    let (statut, corps) = banc
        .appeler("PUT", &chemin, &banc.directeur, Some(corrigee))
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    refuser("la fiche d'un de ses élèves a été modifiée").await;

    // Notes, appels, bulletins, factures, photos : la base les retient. Une table qui
    // s'effacerait avec l'élève rendrait l'annulation muette.
    let silencieuses: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT conrelid::regclass::text FROM pg_constraint
         WHERE contype = 'f' AND confdeltype NOT IN ('a', 'r')
           AND confrelid IN ('students'::regclass, 'enrollments'::regclass,
                             'guardians'::regclass, 'persons'::regclass)",
    )
    .fetch_all(&banc.admin)
    .await
    .expect("clés étrangères");
    assert_eq!(silencieuses, ["student_duplicate_dismissals"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_annee_cloturee_apres_le_depot_n_accueille_plus_personne() {
    let (banc, _) = banc().await;
    let resume = deposer(&banc, liste().as_bytes()).await;
    let avant = photographie(&banc).await;
    sqlx::query("UPDATE academic_years SET status = 'closed' WHERE tenant_id = $1 AND id = $2")
        .bind(banc.tenant)
        .bind(id(&resume["academic_year"]["id"]))
        .execute(&banc.admin)
        .await
        .expect("clôture");
    let (statut, corps) = confirmer(&banc, id(&resume["id"]), "annee-close", json!({})).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("YEAR_CLOSED"))
    );
    assert_eq!(photographie(&banc).await, avant);
    let mut saisie = depot(liste().as_bytes());
    saisie["year_id"] = resume["academic_year"]["id"].clone();
    refuse(
        &banc,
        "POST",
        IMPORTS,
        &banc.directeur,
        Some(saisie),
        (StatusCode::CONFLICT, "NO_OPEN_YEAR"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_matricule_ecrit_sur_une_ligne_a_corriger_ne_va_a_personne_d_autre() {
    let (banc, _) = banc().await;
    let fichier = format!(
        "{TITRES}\nNgoy;;Sarah;F;14/03/2012;;;;Ngoy;Paul;Père;0812345670\n\
         Lukusa;;Jean;M;31/02/2013;;ELV-2026-00001;;Lukusa;Anne;Mère;0998765432"
    );
    let import = id(&deposer(&banc, fichier.as_bytes()).await["id"]);
    let (statut, corps) = confirmer(
        &banc,
        import,
        "matricule-ecrit",
        json!({ "enrollment_date": "2026-09-07" }),
    )
    .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let ligne = corriger(
        &banc,
        import,
        json!({ "line": 3, "version": 1, "values": { "birth_date": "28/02/2013" } }),
    )
    .await;
    assert_eq!(ligne["state"], "ready", "{ligne}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_pleine_se_confirme_ou_se_refuse_selon_l_ecole() {
    let (banc, ecole) = banc().await;
    sqlx::query("UPDATE classes SET capacity = 5 WHERE id = $1")
        .bind(ecole.classe_a)
        .execute(&banc.admin)
        .await
        .expect("capacité");
    let resume = deposer(&banc, liste().as_bytes()).await;
    let import = id(&resume["id"]);
    assert_eq!(resume["full_classes"][0]["requested"], 2);
    assert_eq!(resume["full_classes"][0]["student_count"], 4);
    let avant = photographie(&banc).await;
    let (statut, corps) = confirmer(&banc, import, "classe-pleine", json!({})).await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("CLASS_FULL"))
    );
    assert_eq!(photographie(&banc).await, avant);
    sqlx::query(
        "INSERT INTO class_settings (id, tenant_id, name_parts, name_separator, capacity_policy)
         VALUES (gen_random_uuid(), $1, ARRAY['grade', 'parallel'], 'space', 'block')",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("règle");
    let (statut, corps) = confirmer(
        &banc,
        import,
        "classe-fermee",
        json!({ "confirm_capacity": true }),
    )
    .await;
    assert_eq!(
        (statut, &corps["code"]),
        (StatusCode::CONFLICT, &json!("CLASS_CAPACITY_REACHED"))
    );
    sqlx::query("DELETE FROM class_settings WHERE tenant_id = $1")
        .bind(banc.tenant)
        .execute(&banc.admin)
        .await
        .expect("règle retirée");
    let (statut, corps) = confirmer(
        &banc,
        import,
        "classe-depassee",
        json!({ "confirm_capacity": true }),
    )
    .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_import_demande_le_droit_de_creer_un_eleve_dans_toute_l_ecole() {
    let (banc, ecole) = banc().await;
    let resume = deposer(&banc, liste().as_bytes()).await;
    let import = id(&resume["id"]);
    let limite = banc.compte_limite("DIRECTEUR", ecole.classe_a).await;
    let refuses: [(&Compte, StatusCode, &str); 4] = [
        (&limite, StatusCode::FORBIDDEN, "FORBIDDEN"),
        (&ecole.enseignant, StatusCode::FORBIDDEN, "FORBIDDEN"),
        (&ecole.parent, StatusCode::FORBIDDEN, "FORBIDDEN"),
        (
            &banc.autre_etablissement().await.1,
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
        ),
    ];
    let un = format!("{IMPORTS}/{import}");
    let actions: [(&str, String, Option<Value>); 8] = [
        ("GET", un.clone(), None),
        ("GET", format!("{un}/rows"), None),
        ("GET", format!("{un}/file"), None),
        (
            "PUT",
            format!("{un}/rows"),
            Some(json!({ "line": 2, "version": 1, "decision": "skip" })),
        ),
        (
            "PUT",
            format!("{un}/classes"),
            Some(json!({ "label": "1 B" })),
        ),
        (
            "POST",
            format!("{un}/confirm"),
            Some(json!({ "version": 1, "count": 2 })),
        ),
        ("POST", format!("{un}/cancel"), None),
        ("DELETE", un.clone(), None),
    ];
    for (compte, statut, code) in refuses {
        for (methode, chemin, corps) in &actions {
            let (recu, reponse) = banc
                .appeler_avec(
                    methode,
                    chemin,
                    compte,
                    corps.clone(),
                    &[("Idempotency-Key", "cle-refusee")],
                )
                .await;
            assert_eq!(
                (recu, reponse["code"].as_str()),
                (statut, Some(code)),
                "{methode} {chemin}"
            );
        }
        if statut == StatusCode::FORBIDDEN {
            for (methode, chemin, corps) in [
                ("GET", IMPORTS.to_string(), None),
                ("GET", format!("{IMPORTS}/template"), None),
                ("POST", IMPORTS.to_string(), Some(depot(liste().as_bytes()))),
            ] {
                refuse(&banc, methode, &chemin, compte, corps, (statut, code)).await;
            }
        }
    }
    // L'autre école a sa propre liste, vide.
    let (_, autre) = banc.autre_etablissement().await;
    let (_, corps) = banc.appeler("GET", IMPORTS, &autre, None).await;
    assert_eq!(corps["total"], 0);
    assert_eq!(compter(&banc, "student_imports").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_modele_se_telecharge_et_le_fichier_annote_se_depose_de_nouveau() {
    let (banc, _) = banc().await;
    for (format, genre) in [
        (
            "xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        ("csv", "text/csv; charset=utf-8"),
    ] {
        let (statut, entetes, octets) = banc
            .appeler_brut(
                "GET",
                &format!("{IMPORTS}/template?format={format}"),
                Some(&banc.directeur),
                None,
                &[],
            )
            .await;
        assert_eq!(
            (statut, &entetes["content-type"]),
            (StatusCode::OK, &genre.parse().expect("type"))
        );
        // Le modèle tel quel : ses colonnes sont comprises, et son exemple n'est personne.
        refuse(
            &banc,
            "POST",
            IMPORTS,
            &banc.directeur,
            Some(depot(&octets)),
            (StatusCode::UNPROCESSABLE_ENTITY, "IMPORT_EMPTY"),
        )
        .await;
    }
    let import = id(&deposer(&banc, liste().as_bytes()).await["id"]);
    let (statut, corps) = confirmer(&banc, import, "avant-annotation", json!({})).await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    for format in ["xlsx", "csv"] {
        let (statut, _, octets) = banc
            .appeler_brut(
                "GET",
                &format!("{IMPORTS}/{import}/file?format={format}"),
                Some(&banc.directeur),
                None,
                &[],
            )
            .await;
        assert_eq!(statut, StatusCode::OK);
        if format == "csv" {
            let texte = String::from_utf8(octets.clone()).expect("texte");
            assert!(
                texte.contains("Date de naissance : Date illisible : « 31/02/2013 »."),
                "{texte}"
            );
            assert!(
                texte.contains("Doublon probable : Ngoy wa Sarah, matricule ELV-"),
                "{texte}"
            );
            assert!(
                !texte.contains("Daniel"),
                "un élève importé n'y revient pas"
            );
        }
        let second = deposer(&banc, &octets).await;
        assert_eq!(second["counts"]["total"], 3, "{format}");
        assert_eq!(second["ignored_columns"], json!([]));
        assert_eq!(second["counts"]["error"], 2);
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_fichier_hostile_est_refuse_sans_laisser_de_trace() {
    let (banc, _) = banc().await;
    let mille_colonnes = format!("{}\nNgoy", vec!["Nom"; 1_000].join(";"));
    let trop_long = format!("{TITRES}\n{}", "Ngoy;;Sarah\n".repeat(2_001));
    let lourd = vec![b'a'; 760 * 1024];
    let mut bombe = edition::Archive::nouvelle();
    bombe.fichier("xl/workbook.xml", |xml| {
        use std::fmt::Write;
        (0..30_000).try_for_each(|_| xml.write_str(&" ".repeat(1_000)))
    });
    let bombe = bombe.terminer();
    for (octets, code) in [
        (mille_colonnes.as_bytes(), "IMPORT_FILE_TOO_LARGE"),
        (trop_long.as_bytes(), "IMPORT_FILE_TOO_LARGE"),
        (&lourd[..], "IMPORT_FILE_TOO_LARGE"),
        (&bombe[..], "IMPORT_FILE_UNREADABLE"),
        (b"%PDF-1.7\0", "IMPORT_FILE_UNREADABLE"),
        (b"", "IMPORT_FILE_UNREADABLE"),
        (b"Nom;Classe\nNgoy;1A", "IMPORT_COLUMNS_INVALID"),
    ] {
        refuse(
            &banc,
            "POST",
            IMPORTS,
            &banc.directeur,
            Some(depot(octets)),
            (StatusCode::UNPROCESSABLE_ENTITY, code),
        )
        .await;
    }
    // Au-delà d'un mébioctet, le corps n'est même pas lu.
    let (statut, _) = banc
        .appeler(
            "POST",
            IMPORTS,
            &banc.directeur,
            Some(depot(&vec![0; 2 * 1024 * 1024])),
        )
        .await;
    assert_eq!(statut, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(compter(&banc, "student_imports").await, 0);

    // Une formule n'est ni calculée ni gardée comme un nom : la ligne attend.
    let formule = format!(
        "{TITRES}\n=HYPERLINK(\"http://x\");;Sarah;F;14/03/2012;;;;Ngoy;Paul;Père;0812345670"
    );
    let resume = deposer(&banc, formule.as_bytes()).await;
    let lignes = lire(&banc, &format!("{}/rows", id(&resume["id"]))).await;
    assert_eq!(champs(&lignes["items"][0]["errors"]), ["last_name"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_brouillon_s_abandonne_et_s_oublie_tout_seul() {
    let (banc, _) = banc().await;
    let abandonne = id(&deposer(&banc, liste().as_bytes()).await["id"]);
    let chemin = format!("{IMPORTS}/{abandonne}");
    let (statut, _) = banc.appeler("DELETE", &chemin, &banc.directeur, None).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    assert_eq!(compter(&banc, "student_import_rows").await, 0);
    assert_eq!(compter(&banc, "student_imports").await, 0);
    assert_eq!(banc.audits("student_import.abandoned").await, 1);

    let oublie = id(&deposer(&banc, liste().as_bytes()).await["id"]);
    let importe = id(&deposer(&banc, liste().as_bytes()).await["id"]);
    confirmer(&banc, importe, "import-ancien", json!({})).await;
    sqlx::query(
        "UPDATE student_imports SET updated_at = now() - interval '31 days' WHERE tenant_id = $1",
    )
    .bind(banc.tenant)
    .execute(&banc.admin)
    .await
    .expect("vieillissement");
    deposer(&banc, liste().as_bytes()).await;
    refuse(
        &banc,
        "GET",
        &format!("{IMPORTS}/{oublie}"),
        &banc.directeur,
        None,
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
    // Un import confirmé reste, sans les noms des lignes jamais importées.
    let resume = lire(&banc, &importe.to_string()).await;
    assert_eq!(resume["counts"]["total"], 2);
    assert_eq!(resume["imported_count"], 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_envoi_coupe_va_au_bout_et_la_meme_cle_en_rend_le_resultat() {
    let (banc, _) = banc().await;
    let resume = deposer(&banc, liste().as_bytes()).await;
    let import = id(&resume["id"]);
    let chemin = format!("{IMPORTS}/{import}/confirm");
    let envoyer = || {
        banc.appeler_avec(
            "POST",
            &chemin,
            &banc.directeur,
            Some(json!({ "version": resume["version"], "count": 2 })),
            &[("Idempotency-Key", "cle-coupee")],
        )
    };
    // L'import attend ce verrou, comme il attendrait un serveur trop lent.
    let mut verrou = banc.admin.begin().await.expect("transaction");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('people.import:' || $1, 0))")
        .bind(banc.tenant.to_string())
        .execute(&mut *verrou)
        .await
        .expect("verrou");
    let en_attente = async {
        loop {
            let attend: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_locks
                  WHERE locktype = 'advisory' AND NOT granted
                    AND ((classid::bigint << 32) | objid::bigint)
                        = hashtextextended('people.import:' || $1, 0))",
            )
            .bind(banc.tenant.to_string())
            .fetch_one(&banc.admin)
            .await
            .expect("verrous");
            if attend {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    // La requête est abandonnée en plein travail : c'est ce que fait un délai dépassé.
    tokio::select! {
        (statut, corps) = envoyer() => panic!("réponse avant le verrou : {statut} {corps}"),
        () = en_attente => {}
    }
    verrou.rollback().await.expect("verrou rendu");
    // Personne ne renvoie rien : l'import aboutit quand même.
    let mut status = Value::Null;
    for _ in 0..200 {
        status = lire(&banc, &import.to_string()).await["status"].clone();
        if status == "imported" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(status, "imported", "sans nouvel envoi");
    // La même clé rend la réponse du premier envoi ; rien n'est créé deux fois.
    let (statut, corps) = envoyer().await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["imported_count"], 2);
    assert_eq!(banc.audits("student_import.confirmed").await, 1);
    assert_eq!(banc.audits("student.created").await, 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_mille_eleves_s_importent_en_moins_d_une_minute() {
    let (banc, ecole) = banc().await;
    sqlx::query("UPDATE classes SET capacity = NULL WHERE id = $1")
        .bind(ecole.classe_a)
        .execute(&banc.admin)
        .await
        .expect("capacité");
    // Des noms sans rapport entre eux : huit syllabes tirées du rang.
    let syllabes = ["ka", "bo", "lu", "mi", "te", "zo", "ndu", "sha", "pe", "ri"];
    let nom = |rang: u64| -> String {
        format!("{rang:04}{:04}", rang * 7_919 % 10_000)
            .bytes()
            .map(|chiffre| syllabes[usize::from(chiffre - b'0')])
            .collect()
    };
    // Quinze ans de naissances, comme dans une vraie école.
    let premier = chrono::NaiveDate::from_ymd_opt(2005, 1, 1).expect("date");
    let mut fichier = TITRES.to_string();
    for rang in 0..2_000 {
        let naissance = premier + chrono::Days::new(rang * 7_919 % 5_479);
        fichier.push_str(&format!(
            "\n{};;{};{};{};1re Électronique A;;;{};Paul;Père;09{:08};;;",
            nom(rang),
            nom(rang + 5_000),
            if rang % 2 == 0 { "F" } else { "M" },
            naissance.format("%d/%m/%Y"),
            nom(rang),
            rang,
        ));
    }
    let debut = Instant::now();
    let resume = deposer(&banc, fichier.as_bytes()).await;
    let depose = debut.elapsed();
    assert_eq!(resume["counts"]["ready"], 2_000, "{}", resume["counts"]);
    let debut = Instant::now();
    let import = id(&resume["id"]);
    // Comme l'écran : au-delà du délai d'une requête, la même clé attend le résultat.
    let (statut, corps) = loop {
        let recu = banc
            .appeler_avec(
                "POST",
                &format!("{IMPORTS}/{import}/confirm"),
                &banc.directeur,
                Some(json!({ "version": 1, "count": 2_000 })),
                &[("Idempotency-Key", "deux-mille")],
            )
            .await;
        if recu.0 != StatusCode::GATEWAY_TIMEOUT || debut.elapsed() > Duration::from_secs(120) {
            break recu;
        }
    };
    let confirme = debut.elapsed();
    assert_eq!(statut, StatusCode::OK, "{corps}");
    println!("dépôt : {depose:?} ; confirmation : {confirme:?}");
    assert!(
        depose + confirme < Duration::from_secs(60),
        "{depose:?} puis {confirme:?}"
    );
    // Les matricules se suivent dans l'ordre du fichier, et la séquence reprend après eux.
    let lignes = lire(
        &banc,
        &format!("{import}/rows?state=imported&page_size=100&page=20"),
    )
    .await;
    let matricule = |ligne: &Value| -> String {
        let texte = ligne["student"]["matricule"].as_str().expect("matricule");
        texte.rsplit('-').next().expect("numéro").to_string()
    };
    let derniers = lignes["items"].as_array().expect("lignes");
    assert_eq!(
        (matricule(&derniers[0]), matricule(&derniers[99])),
        ("01901".into(), "02000".into())
    );
    let suivant: String = sqlx::query_scalar("SELECT prochain_numero($1, 'student', $2)")
        .bind(banc.tenant)
        .bind(chrono::Datelike::year(&chrono::Utc::now()))
        .fetch_one(&banc.admin)
        .await
        .expect("numéro");
    assert!(suivant.ends_with("-02001"), "{suivant}");
    let debut = Instant::now();
    let (statut, corps) = banc
        .appeler(
            "POST",
            &format!("{IMPORTS}/{import}/cancel"),
            &banc.directeur,
            None,
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    println!("annulation : {:?}", debut.elapsed());
    assert_eq!(corps["students"], 2_000);
}
