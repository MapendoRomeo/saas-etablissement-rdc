//! US-12-02, US-12-03, US-12-08 : génération, classement, synthèse annuelle.

use serde_json::{Value, json};

use crate::jeu::{Jeu, chemin, notes};

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ligne_par_cours_actif_avec_totaux_ponderes_et_rang() {
    let jeu = Jeu::complet().await;
    let resume = jeu.generer().await;
    assert_eq!(
        (&resume["created"], &resume["type"]),
        (&json!(4), &json!("semester"))
    );
    assert_eq!(resume["without_result"], json!([]));

    let bulletins = jeu.bulletins().await;
    let ligne = |b: &Value| {
        (
            b["student"]["display_name"]
                .as_str()
                .expect("nom")
                .to_owned(),
            b["percentage"].as_str().expect("pourcentage").to_owned(),
            b["rank"].as_i64().expect("rang"),
            b["decision"].as_str().expect("décision").to_owned(),
        )
    };
    let lignes: Vec<_> = bulletins.iter().map(ligne).collect();
    // Ilunga : (28×2 + 12×1 + 35×1,5) / (40 × 4,5) = 120,5 / 180.
    assert_eq!(lignes[0].0, "Ilunga Chantal");
    assert!(lignes[0].1.starts_with("66.944444"), "{}", lignes[0].1);
    assert_eq!((lignes[0].2, lignes[0].3.as_str()), (3, "Satisfaisant"));
    // Ex æquo à 75 % : Kabila avant Mbuyi, chacun son rang.
    assert_eq!(
        lignes[1],
        ("Kabila Aline".into(), "75".into(), 1, "Satisfaisant".into())
    );
    assert_eq!(
        lignes[2],
        ("Mbuyi Benoît".into(), "75".into(), 2, "Satisfaisant".into())
    );
    assert_eq!((lignes[3].2, lignes[3].3.as_str()), (4, "Insuffisant"));

    let detail = jeu.reussir("GET", &chemin(&bulletins[0]["id"]), None).await;
    let instantane = &detail["snapshot"];
    assert_eq!(detail["checksum_valid"], json!(true));
    assert_eq!(instantane["format_code"], "RDC-REF-V1");
    assert_eq!(instantane["class_size"], 4);
    assert_eq!(instantane["result"]["subject_count"], 3);
    assert_eq!(instantane["result"]["points"], "120.5");
    assert_eq!(instantane["result"]["max"], "180");
    let bloc = &instantane["blocks"][0];
    let titres: Vec<&str> = bloc["columns"]
        .as_array()
        .expect("colonnes")
        .iter()
        .map(|colonne| colonne["label"].as_str().expect("titre"))
        .collect();
    // Aucune colonne de repêchage : personne n'en a passé.
    assert_eq!(titres, ["TJ1", "TJ2", "Examen"]);
    let cours = bloc["subjects"].as_array().expect("cours");
    let noms: Vec<_> = cours
        .iter()
        .map(|c| (c["name"].as_str(), c["is_optional"].as_bool()))
        .collect();
    assert_eq!(
        noms,
        [
            (Some("Français"), Some(false)),
            (Some("Mathématiques"), Some(false)),
            (Some("Informatique"), Some(true)),
        ]
    );
    assert_eq!(cours[1]["coefficient"], "2");
    assert_eq!(cours[1]["result"]["weighted_points"], "56");
    assert_eq!(cours[1]["cells"][2]["score"], "13");
    assert_eq!(instantane["rules"]["tie_break"], "alphabetical");
    assert_eq!(instantane["rules"]["rounding_decimals"], 1);
    assert_eq!(instantane["decision"]["rule"]["pass_percentage"], "55");
    assert_eq!(jeu.banc.audits("reportcard.generated").await, 1);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn regenerer_garde_les_numeros_et_ne_reecrit_que_ce_qui_change() {
    let jeu = Jeu::complet().await;
    jeu.generer().await;
    let avant = jeu.bulletins().await;
    let numeros: Vec<&Value> = avant.iter().map(|b| &b["number"]).collect();

    let resume = jeu.generer().await;
    assert_eq!(
        (&resume["created"], &resume["updated"], &resume["unchanged"]),
        (&json!(0), &json!(0), &json!(4))
    );
    // Rien d'écrit : rien à auditer.
    assert_eq!(jeu.banc.audits("reportcard.generated").await, 1);

    // La conduite saisie survit à une nouvelle génération.
    let kabila = &avant[1];
    jeu.reussir(
        "PUT",
        &format!("{}/appraisal", chemin(&kabila["id"])),
        Some(
            json!({ "conduct": "Bonne", "application": "Très bien", "version": kabila["version"] }),
        ),
    )
    .await;
    // Tshibangu passe devant tout le monde : tous les rangs bougent.
    let [math, ..] = jeu.ecole.cours_a;
    let tshibangu = &jeu.ecole.eleves_a[3];
    for cours in jeu.ecole.cours_a {
        jeu.resultat(tshibangu, cours, 0, notes("10", "10", "20"))
            .await;
    }
    let resume = jeu.generer().await;
    assert_eq!(
        (&resume["updated"], &resume["unchanged"]),
        (&json!(4), &json!(0))
    );
    let apres = jeu.bulletins().await;
    assert_eq!(
        apres.iter().map(|b| &b["number"]).collect::<Vec<_>>(),
        numeros
    );
    assert_eq!(apres[3]["rank"], 1);
    assert_eq!(
        (&apres[1]["conduct"], &apres[1]["rank"]),
        (&json!("Bonne"), &json!(2))
    );
    let detail = jeu.reussir("GET", &chemin(&apres[1]["id"]), None).await;
    assert_eq!(detail["snapshot"]["conduct"], "Bonne");
    assert_eq!(detail["snapshot"]["application"], "Très bien");

    // Un changement qui ne touche qu'un élève ne réécrit que les bulletins
    // concernés (le sien, et les statistiques de classe qu'ils affichent).
    jeu.resultat(tshibangu, math, 0, notes("10", "10", "20"))
        .await;
    assert_eq!(jeu.generer().await["unchanged"], 4);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_note_manquante_est_signalee_et_jamais_comptee_zero() {
    let jeu = Jeu::complet().await;
    let kabila = &jeu.ecole.eleves_a[0];
    // Pas d'examen de mathématiques : 15/20 au lieu de 30/40.
    jeu.resultat(
        kabila,
        jeu.ecole.cours_a[0],
        0,
        [Some("8"), Some("7"), None],
    )
    .await;
    // Aucune note en français : pas de ligne de résultat du tout.
    sqlx::query("DELETE FROM subject_results WHERE enrollment_id = $1 AND class_subject_id = $2")
        .bind(kabila.inscription)
        .bind(jeu.ecole.cours_a[1])
        .execute(&jeu.banc.admin)
        .await
        .expect("suppression");
    // Tshibangu n'a rien : pas de bulletin, et il n'est pas classé.
    sqlx::query("DELETE FROM subject_results WHERE enrollment_id = $1")
        .bind(jeu.ecole.eleves_a[3].inscription)
        .execute(&jeu.banc.admin)
        .await
        .expect("suppression");

    let controles = jeu
        .reussir("GET", &format!("/checks{}", jeu.cible()), None)
        .await;
    assert_eq!(
        (&controles["can_generate"], &controles["can_publish"]),
        (&json!(true), &json!(true))
    );
    let avertissement = |code: &str| {
        controles["warnings"]
            .as_array()
            .expect("avertissements")
            .iter()
            .find(|controle| controle["code"] == code)
            .unwrap_or_else(|| panic!("{code} attendu : {controles}"))
            .clone()
    };
    assert_eq!(
        avertissement("MISSING_MARKS")["students"][0]["display_name"],
        "Kabila Aline"
    );
    assert_eq!(
        avertissement("STUDENT_WITHOUT_RESULT")["students"][0]["display_name"],
        "Tshibangu David"
    );

    let resume = jeu.generer().await;
    assert_eq!(resume["created"], 3);
    assert_eq!(
        resume["without_result"][0]["display_name"],
        "Tshibangu David"
    );
    let bulletins = jeu.bulletins().await;
    // (15×2 + 30×1,5) / (20×2 + 40×1,5) = 75 / 100.
    assert_eq!(bulletins[1]["percentage"], "75");
    assert_eq!(
        (
            &bulletins[1]["missing_marks"],
            &bulletins[1]["ungraded_subjects"]
        ),
        (&json!(1), &json!(1))
    );
    let detail = jeu.reussir("GET", &chemin(&bulletins[1]["id"]), None).await;
    let cours = &detail["snapshot"]["blocks"][0]["subjects"];
    assert_eq!(
        cours.as_array().map(Vec::len),
        Some(3),
        "le cours sans note garde sa ligne"
    );
    assert_eq!(cours[0]["result"], Value::Null);
    assert_eq!(cours[1]["cells"][2]["score"], Value::Null);
    assert_eq!(cours[1]["result"]["max"], "20");
    assert_eq!(detail["snapshot"]["result"]["ranked_count"], 3);
    assert_eq!(detail["snapshot"]["class_size"], 4);

    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": ids })))
        .await;
    let refus = jeu
        .refuser(
            "POST",
            "/publish",
            Some(json!({ "ids": ids })),
            (409, "REPORTCARD_INCOMPLETE"),
        )
        .await;
    assert_eq!(refus["data"]["count"], 1);
    let lot = json!({ "ids": ids, "accept_incomplete": true });
    assert_eq!(
        jeu.reussir("POST", "/publish", Some(lot)).await["published"],
        3
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_ouverte_se_genere_sur_autorisation_mais_ne_se_publie_pas() {
    let jeu = Jeu::complet().await;
    jeu.statut_periode(0, "open").await;
    jeu.refuser(
        "POST",
        "/generate",
        Some(jeu.semestre()),
        (409, "PERIOD_OPEN"),
    )
    .await;
    let mut demande = jeu.semestre();
    demande["allow_open_period"] = json!(true);
    let resume = jeu.reussir("POST", "/generate", Some(demande)).await;
    assert_eq!(
        (&resume["created"], &resume["provisional"]),
        (&json!(4), &json!(true))
    );

    let ids = jeu.ids().await;
    jeu.reussir("POST", "/review", Some(json!({ "ids": ids })))
        .await;
    jeu.refuser(
        "POST",
        "/publish",
        Some(json!({ "ids": ids })),
        (409, "PERIOD_OPEN"),
    )
    .await;
    // Une période du semestre restée ouverte suffit à bloquer.
    jeu.cloturer(0).await;
    sqlx::query("UPDATE academic_periods SET status = 'open' WHERE id = $1")
        .bind(jeu.ecole.periodes[1])
        .execute(&jeu.banc.admin)
        .await
        .expect("période");
    jeu.refuser(
        "POST",
        "/publish",
        Some(json!({ "ids": ids })),
        (409, "PERIOD_OPEN"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_classe_sans_resultat_ni_cours_dit_pourquoi_elle_est_bloquee() {
    let jeu = Jeu::nouveau().await;
    jeu.cloturer(0).await;
    let controles = jeu
        .reussir("GET", &format!("/checks{}", jeu.cible()), None)
        .await;
    let codes: Vec<&str> = controles["blocking"]
        .as_array()
        .expect("contrôles")
        .iter()
        .map(|controle| controle["code"].as_str().expect("code"))
        .collect();
    assert_eq!(codes, ["NO_RESULTS", "DECISION_RULE_MISSING"]);
    assert_eq!(controles["can_generate"], false);
    assert!(
        controles["blocking"][0]["href"]
            .as_str()
            .is_some_and(|lien| lien.starts_with('/'))
    );
    jeu.refuser(
        "POST",
        "/generate",
        Some(jeu.semestre()),
        (422, "NO_RESULTS"),
    )
    .await;

    sqlx::query("UPDATE class_subjects SET active = false WHERE class_id = $1")
        .bind(jeu.ecole.classe_a)
        .execute(&jeu.banc.admin)
        .await
        .expect("cours");
    jeu.refuser(
        "POST",
        "/generate",
        Some(jeu.semestre()),
        (422, "NO_SUBJECTS"),
    )
    .await;
    let ailleurs = json!({ "class_id": jeu.ecole.classe_a, "period_id": uuid::Uuid::now_v7() });
    jeu.refuser("POST", "/generate", Some(ailleurs), (404, "NOT_FOUND"))
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_repechage_n_apparait_que_chez_l_eleve_qui_l_a_passe() {
    let jeu = Jeu::complet().await;
    let tshibangu = &jeu.ecole.eleves_a[3];
    let francais = jeu.ecole.cours_a[1];
    jeu.resultat_avec(tshibangu, francais, 0, notes("3", "4", "6"), Some("14"))
        .await;
    jeu.generer().await;
    let bulletins = jeu.bulletins().await;
    let colonnes = |detail: &Value| -> Vec<String> {
        detail["snapshot"]["blocks"][0]["columns"]
            .as_array()
            .expect("colonnes")
            .iter()
            .map(|colonne| colonne["kind"].as_str().expect("nature").to_owned())
            .collect()
    };
    let repeche = jeu.reussir("GET", &chemin(&bulletins[3]["id"]), None).await;
    assert_eq!(
        colonnes(&repeche),
        ["continuous", "continuous", "exam", "remedial"]
    );
    let ligne = &repeche["snapshot"]["blocks"][0]["subjects"][0];
    // L'examen reste lisible mais n'est plus compté : 3 + 4 + 14 = 21.
    assert_eq!(
        (&ligne["cells"][2]["score"], &ligne["cells"][2]["counted"]),
        (&json!("6"), &json!(false))
    );
    assert_eq!(ligne["result"]["total"], "21");
    // Un cours sans repêchage n'a simplement pas de case.
    assert_eq!(
        repeche["snapshot"]["blocks"][0]["subjects"][1]["cells"][3],
        Value::Null
    );
    let autre = jeu.reussir("GET", &chemin(&bulletins[0]["id"]), None).await;
    assert_eq!(colonnes(&autre), ["continuous", "continuous", "exam"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_decision_suit_la_regle_la_plus_precise_et_ses_conditions() {
    let jeu = Jeu::complet().await;
    sqlx::query(
        "INSERT INTO decision_rules
             (id, tenant_id, academic_year_id, grade_id, section_id, name, pass_percentage,
              conditions, decision_labels)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'Section', 60, $5, $6)",
    )
    .bind(jeu.banc.tenant)
    .bind(jeu.ecole.annee)
    .bind(jeu.ecole.grade)
    .bind(jeu.ecole.section)
    .bind(json!({
        "min_subject_percentage": "50", "max_failed_subjects": 0,
        "conditional_min_percentage": "60",
    }))
    .bind(json!({ "passed": "Admis", "failed": "Refusé", "conditional": "Sous condition" }))
    .execute(&jeu.banc.admin)
    .await
    .expect("règle");
    jeu.generer().await;
    let bulletins = jeu.bulletins().await;
    let decisions: Vec<_> = bulletins
        .iter()
        .map(|b| b["decision"].as_str().expect("décision"))
        .collect();
    // Ilunga a 66,9 % mais un cours à 30 % : sous condition.
    assert_eq!(decisions, ["Sous condition", "Admis", "Admis", "Refusé"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_synthese_annuelle_suit_la_regle_configuree() {
    let jeu = Jeu::complet().await;
    let classe = json!({ "class_id": jeu.ecole.classe_a });
    // Deuxième semestre sans résultat : pas de bulletin annuel inventé.
    jeu.refuser(
        "POST",
        "/generate",
        Some(classe.clone()),
        (422, "NO_RESULTS"),
    )
    .await;
    for eleve in &jeu.ecole.eleves_a {
        for cours in jeu.ecole.cours_a {
            // 20/20 : l'examen du second semestre n'a pas eu lieu.
            jeu.resultat(eleve, cours, 1, [Some("10"), Some("10"), None])
                .await;
        }
    }
    jeu.cloturer(1).await;

    let cible = format!("/annual?class_id={}", jeu.ecole.classe_a);
    let synthese = jeu.reussir("GET", &cible, None).await;
    assert_eq!(synthese["rule"], "annual_weighted_percentage");
    let kabila = &synthese["items"][1];
    // (135 + 90) / (180 + 90) = 83,33 %.
    assert!(
        kabila["percentage"]
            .as_str()
            .is_some_and(|p| p.starts_with("83.3333")),
        "{kabila}"
    );
    assert_eq!(kabila["semesters"][0]["percentage"], "75");
    assert_eq!(kabila["report_card"], Value::Null);

    let modele = jeu.reussir("GET", "/template", None).await;
    jeu.reussir(
        "PUT",
        "/template",
        Some(json!({
            "annual_aggregation": "average_semester_percentages",
            "settings": modele["settings"], "version": modele["version"],
        })),
    )
    .await;
    let synthese = jeu.reussir("GET", &cible, None).await;
    assert_eq!(synthese["items"][1]["percentage"], "87.5");

    let resume = jeu.reussir("POST", "/generate", Some(classe)).await;
    assert_eq!(
        (&resume["created"], &resume["type"]),
        (&json!(4), &json!("annual"))
    );
    let liste = format!("?class_id={}&type=annual", jeu.ecole.classe_a);
    let annuels = jeu.reussir("GET", &liste, None).await;
    let detail = jeu
        .reussir("GET", &chemin(&annuels["items"][1]["id"]), None)
        .await;
    let instantane = &detail["snapshot"];
    assert_eq!(instantane["blocks"].as_array().map(Vec::len), Some(2));
    assert_eq!(instantane["annual"]["rule"], "average_semester_percentages");
    assert_eq!(instantane["period"], Value::Null);
    let titres: Vec<_> = instantane["blocks"][1]["columns"]
        .as_array()
        .expect("colonnes")
        .iter()
        .map(|colonne| colonne["label"].clone())
        .collect();
    assert_eq!(titres, [json!("TJ3"), json!("TJ4"), json!("Examen")]);
    // Les bulletins du semestre ne sont pas touchés par ceux de l'année.
    assert!(jeu.bulletins().await.is_empty());
}

/// FR-RCP-012, FR-TNT-004 : trois trimestres, dont un sans période à l'intérieur.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ecole_en_trimestres_a_ses_bulletins_et_sa_synthese() {
    let jeu = Jeu::nouveau().await;
    let ([t1, t2], [p1, _, p3, t3]) = (jeu.ecole.semestres, jeu.ecole.periodes);
    for (periode, nom, rang, fin) in [
        (t1, "1er trimestre", 1, "2027-01-30"),
        (t2, "2e trimestre", 2, "2027-04-10"),
        (t3, "3e trimestre", 3, "2027-07-02"),
    ] {
        sqlx::query(
            "UPDATE academic_periods
             SET name = $2, sequence = $3, end_date = $4::date, period_type = 'trimester',
                 parent_period_id = NULL, status = 'closed'
             WHERE id = $1",
        )
        .bind(periode)
        .bind(nom)
        .bind(rang)
        .bind(fin)
        .execute(&jeu.banc.admin)
        .await
        .expect("trimestre");
    }
    sqlx::query("UPDATE academic_periods SET status = 'closed' WHERE academic_year_id = $1")
        .bind(jeu.ecole.annee)
        .execute(&jeu.banc.admin)
        .await
        .expect("année à clore");
    // 18, 21 puis 24 points sur 30 : 60, 70 et 80 %.
    for (trimestre, periode, travaux, examen) in [(t1, p1, 6, 12), (t2, p3, 7, 14), (t3, t3, 8, 16)]
    {
        let categorie = |id, code, nom, genre, periode: Option<uuid::Uuid>, note, maximum| {
            json!({
                "category_id": id, "code": code, "name": nom, "kind": genre,
                "period_id": periode, "score": note, "max_score": maximum, "counted": true,
                "evaluation_count": 1, "missing": 0, "absences": 0,
            })
        };
        let categories = json!([
            categorie(
                jeu.travaux,
                "TJ",
                "Travaux journaliers",
                "continuous",
                Some(periode),
                travaux.to_string(),
                "10"
            ),
            categorie(
                jeu.examen,
                "EX",
                "Examen",
                "exam",
                None,
                examen.to_string(),
                "20"
            ),
        ]);
        sqlx::query(
            "INSERT INTO subject_results
                 (id, tenant_id, enrollment_id, class_subject_id, period_id, category_totals, total,
                  max_total, percentage, coefficient, weighted_points, weighted_max, missing_marks)
             SELECT gen_random_uuid(), $1, e.id, cs.id, $2, $3, $4, 30, $4 * 100.0 / 30,
                    o.coefficient, $4 * o.coefficient, 30 * o.coefficient, 0
             FROM enrollments e
             JOIN class_subjects cs ON cs.tenant_id = e.tenant_id AND cs.class_id = e.class_id
             JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             WHERE e.tenant_id = $1 AND e.class_id = $5",
        )
        .bind(jeu.banc.tenant)
        .bind(trimestre)
        .bind(categories)
        .bind(travaux + examen)
        .bind(jeu.ecole.classe_a)
        .execute(&jeu.banc.admin)
        .await
        .expect("résultats");
    }

    // Le bulletin d'un trimestre, puis celui de l'année.
    let classe = jeu.ecole.classe_a;
    let trimestriel = json!({ "class_id": classe, "period_id": t3 });
    let resume = jeu.reussir("POST", "/generate", Some(trimestriel)).await;
    assert_eq!(resume["created"], 4, "{resume}");
    let modele = jeu.reussir("GET", "/template", None).await;
    jeu.reussir(
        "PUT",
        "/template",
        Some(json!({
            "annual_aggregation": "average_semester_percentages",
            "settings": modele["settings"], "version": modele["version"],
        })),
    )
    .await;
    let synthese = jeu
        .reussir("GET", &format!("/annual?class_id={classe}"), None)
        .await;
    assert_eq!(
        synthese["rule_label"],
        "moyenne des pourcentages trimestriels"
    );
    assert_eq!(synthese["items"][0]["percentage"], "70");
    let resume = jeu
        .reussir("POST", "/generate", Some(json!({ "class_id": classe })))
        .await;
    assert_eq!(resume["created"], 4, "{resume}");
    let annuels = jeu
        .reussir("GET", &format!("?class_id={classe}&type=annual"), None)
        .await;
    let id = &annuels["items"][0]["id"];
    let detail = jeu.reussir("GET", &chemin(id), None).await;
    let blocs = detail["snapshot"]["blocks"].as_array().expect("blocs");
    assert_eq!(blocs.len(), 3);
    assert_eq!(blocs[2]["total"]["percentage"], "80");

    // Le PDF nomme les trimestres et ne parle pas de semestre.
    let (statut, _, pdf) = jeu
        .banc
        .appeler_brut(
            "GET",
            &format!("/api/v1/report-cards{}/pdf", chemin(id)),
            Some(&jeu.banc.directeur),
            None,
            &[],
        )
        .await;
    assert_eq!(statut.as_u16(), 200);
    let textes = socle::banc::textes_du_pdf(&pdf).join(" | ");
    for attendu in [
        "1er trimestre",
        "2e trimestre",
        "3e trimestre",
        "trimestriels",
    ] {
        assert!(textes.contains(attendu), "{attendu} absent de {textes}");
    }
    assert!(!textes.to_lowercase().contains("semestr"), "{textes}");
}
