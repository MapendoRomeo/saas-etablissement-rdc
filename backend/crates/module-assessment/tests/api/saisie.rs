//! US-11-03 : grille de saisie, bornes, absences et conflits ligne à ligne.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::commun::{Contexte, details};

fn ligne<'a>(corps: &'a Value, nom: &str) -> &'a Value {
    corps["marks"]
        .as_array()
        .expect("notes")
        .iter()
        .find(|ligne| ligne["student"]["display_name"] == nom)
        .unwrap_or_else(|| panic!("{nom} absent"))
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_notes_s_enregistrent_avec_absences_et_manquantes_distinctes() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let id = contexte
        .creer(enseignant, contexte.ecole.cours_a[0], json!({}))
        .await;
    let corps = contexte
        .noter(enseignant, id, &["16.5", "0", "A", ""])
        .await;
    let noms: Vec<_> = corps["marks"]
        .as_array()
        .expect("notes")
        .iter()
        .map(|ligne| ligne["student"]["display_name"].as_str().unwrap())
        .collect();
    assert_eq!(
        noms,
        [
            "Ilunga Chantal",
            "Kabila Aline",
            "Mbuyi Benoît",
            "Tshibangu David"
        ],
        "ordre alphabétique"
    );
    assert_eq!(ligne(&corps, "Kabila Aline")["score"], "16.50");
    assert_eq!(
        ligne(&corps, "Mbuyi Benoît")["score"],
        "0",
        "un zéro reste un zéro"
    );
    let absente = ligne(&corps, "Ilunga Chantal");
    assert_eq!(
        (&absente["score"], &absente["is_absent"]),
        (&Value::Null, &json!(true))
    );
    let manquante = ligne(&corps, "Tshibangu David");
    assert_eq!(
        (
            &manquante["mark_id"],
            &manquante["score"],
            &manquante["is_absent"],
            &manquante["version"]
        ),
        (&Value::Null, &Value::Null, &json!(false), &Value::Null)
    );
    let evaluation = &corps["evaluation"];
    assert_eq!(
        [
            &evaluation["entered_count"],
            &evaluation["absent_count"],
            &evaluation["missing_count"],
            &evaluation["student_count"],
        ],
        [&json!(3), &json!(1), &json!(1), &json!(4)]
    );

    // Rejouer la même saisie ne change rien et n'ajoute pas d'audit.
    let corps = contexte
        .noter(enseignant, id, &["16.5", "0", "A", ""])
        .await;
    let statuts: Vec<_> = corps["results"]
        .as_array()
        .expect("résultats")
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuts, ["unchanged"; 3]);
    assert_eq!(contexte.banc.audits("mark.recorded").await, 1);

    // Modifier, avec la version lue : l'audit garde l'avant et l'après.
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &format!("/evaluations/{id}/marks"),
            enseignant,
            Some(json!({ "marks": [{
                "enrollment_id": contexte.ecole.eleves_a[0].inscription, "score": 17,
                "is_absent": false, "comment": " Bon travail ", "version": 1,
            }] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    let kabila = ligne(&corps, "Kabila Aline");
    assert_eq!(
        (&kabila["score"], &kabila["comment"], &kabila["version"]),
        (&json!("17.00"), &json!("Bon travail"), &json!(2))
    );
    let (avant, apres) = contexte.audit("mark.recorded").await;
    assert_eq!(avant["marks"][0]["score"], "16.50");
    assert_eq!(apres["marks"][0]["score"], "17.00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_note_hors_bornes_refuse_la_saisie_sans_rien_ecrire() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let id = contexte
        .creer(enseignant, contexte.ecole.cours_a[0], json!({}))
        .await;
    let chemin = format!("/evaluations/{id}/marks");
    let eleves = &contexte.ecole.eleves_a;
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &chemin,
            enseignant,
            Some(json!({ "marks": [
                { "enrollment_id": eleves[0].inscription, "score": "12" },
                { "enrollment_id": eleves[1].inscription, "score": "20.5" },
                { "enrollment_id": eleves[2].inscription, "score": "-1" },
                { "enrollment_id": eleves[3].inscription, "score": "5", "is_absent": true },
            ] })),
        )
        .await;
    assert_eq!(
        (statut, corps["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("MARK_OUT_OF_RANGE"))
    );
    assert_eq!(
        details(&corps)[0],
        "marks[1].score : la note doit être comprise entre 0 et 20."
    );
    assert_eq!(details(&corps).len(), 3);
    let (_, corps) = contexte.appeler("GET", &chemin, enseignant, None).await;
    assert_eq!(corps["evaluation"]["entered_count"], 0, "rien n'est écrit");

    for (marques, attendu) in [
        (json!([]), StatusCode::UNPROCESSABLE_ENTITY),
        (
            json!([
                { "enrollment_id": eleves[0].inscription, "score": 1 },
                { "enrollment_id": eleves[0].inscription, "score": 2 },
            ]),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        // Élève d'une autre classe.
        (
            json!([{ "enrollment_id": contexte.ecole.eleves_b[0].inscription, "score": 1 }]),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (statut, _) = contexte
            .appeler(
                "PUT",
                &chemin,
                enseignant,
                Some(json!({ "marks": marques })),
            )
            .await;
        assert_eq!(statut, attendu, "{marques}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_ligne_en_conflit_n_ecrase_rien_et_rend_la_valeur_du_serveur() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let directeur = &contexte.banc.directeur;
    let eleves = &contexte.ecole.eleves_a;
    let id = contexte
        .creer(enseignant, contexte.ecole.cours_a[0], json!({}))
        .await;
    contexte.noter(enseignant, id, &["10", "11"]).await;
    // Le directeur corrige Kabila pendant que l'enseignant a la grille ouverte.
    let chemin = format!("/evaluations/{id}/marks");
    let (statut, _) = contexte
        .appeler(
            "PUT",
            &chemin,
            directeur,
            Some(json!({ "marks": [
                { "enrollment_id": eleves[0].inscription, "score": "14", "version": 1 },
            ] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK);
    let (statut, corps) = contexte
        .appeler(
            "PUT",
            &chemin,
            enseignant,
            Some(json!({ "marks": [
                { "enrollment_id": eleves[0].inscription, "score": "9", "version": 1 },
                { "enrollment_id": eleves[1].inscription, "score": "12", "version": 1 },
                { "enrollment_id": eleves[2].inscription, "score": "13" },
            ] })),
        )
        .await;
    assert_eq!(statut, StatusCode::OK, "{corps}");
    assert_eq!(corps["conflict_count"], 1);
    let resultats = corps["results"].as_array().expect("résultats");
    assert_eq!(resultats[0]["status"], "conflict");
    assert_eq!(resultats[0]["mark"]["score"], "14.00", "valeur du serveur");
    assert_eq!(resultats[0]["mark"]["version"], 2);
    assert_eq!(
        (&resultats[1]["status"], &resultats[2]["status"]),
        (&json!("applied"), &json!("applied")),
        "les autres lignes sont enregistrées"
    );
    // Sans version alors qu'une note existe : le client ignorait cette note.
    let corps = contexte.noter(enseignant, id, &["3"]).await;
    assert_eq!(corps["results"][0]["status"], "conflict");
    assert_eq!(ligne(&corps, "Kabila Aline")["score"], "14.00");
    // Même valeur que le serveur : rien à arbitrer.
    let corps = contexte.noter(enseignant, id, &["14"]).await;
    assert_eq!(corps["results"][0]["status"], "unchanged");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_premieres_saisies_simultanees_ne_s_ecrasent_pas() {
    let contexte = Contexte::nouveau().await;
    let id = contexte
        .creer(
            &contexte.ecole.enseignant,
            contexte.ecole.cours_a[0],
            json!({}),
        )
        .await;
    let (a, b) = tokio::join!(
        contexte.noter(&contexte.ecole.enseignant, id, &["10", "10", "10", "10"]),
        contexte.noter(&contexte.banc.directeur, id, &["15", "15", "15", "15"]),
    );
    let ecrites = |corps: &Value| {
        corps["results"]
            .as_array()
            .expect("résultats")
            .iter()
            .filter(|r| r["status"] == "applied")
            .count()
    };
    assert_eq!(
        ecrites(&a) + ecrites(&b),
        4,
        "chaque élève n'a qu'une saisie retenue"
    );
    assert_eq!(
        a["conflict_count"].as_i64().unwrap() + b["conflict_count"].as_i64().unwrap(),
        4
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_saisie_respecte_la_periode_et_sa_fenetre() {
    let contexte = Contexte::nouveau().await;
    let enseignant = &contexte.ecole.enseignant;
    let p1 = contexte.ecole.periodes[0];
    let id = contexte
        .creer(enseignant, contexte.ecole.cours_a[0], json!({}))
        .await;
    let chemin = format!("/evaluations/{id}/marks");
    for (sql, raison) in [
        (
            "UPDATE academic_periods SET grading_close_at = now() - interval '1 hour'
             WHERE tenant_id = $1 AND id = $2",
            "fermée",
        ),
        (
            "UPDATE academic_periods SET grading_close_at = NULL,
                    grading_open_at = now() + interval '1 day'
             WHERE tenant_id = $1 AND id = $2",
            "pas encore ouverte",
        ),
        (
            "UPDATE academic_periods SET grading_open_at = NULL, status = 'closed'
             WHERE tenant_id = $1 AND id = $2",
            "clôturée",
        ),
        (
            "UPDATE academic_periods SET status = 'locked' WHERE tenant_id = $1 AND id = $2",
            "verrouillée",
        ),
    ] {
        contexte.executer(sql, &[p1]).await;
        for compte in [enseignant, &contexte.banc.directeur] {
            let (statut, corps) = contexte
                .appeler(
                    "PUT",
                    &chemin,
                    compte,
                    Some(json!({ "marks": contexte.lignes(&["9"]) })),
                )
                .await;
            assert_eq!(
                (statut, corps["code"].as_str()),
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Some("GRADE_PERIOD_LOCKED")
                ),
                "{raison}"
            );
        }
        let (statut, corps) = contexte.appeler("GET", &chemin, enseignant, None).await;
        assert_eq!(
            (statut, &corps["editable"]),
            (StatusCode::OK, &json!(false))
        );
        assert!(
            corps["lock_reason"]
                .as_str()
                .is_some_and(|texte| texte.contains(raison)),
            "{raison} : {}",
            corps["lock_reason"]
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seul_l_enseignant_affecte_ou_la_direction_saisit() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let en_a = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let en_b = contexte
        .creer(&contexte.banc.directeur, ecole.cours_b[0], json!({}))
        .await;
    let marques = json!({ "marks": contexte.lignes(&["9"]) });
    let (statut, _) = contexte
        .appeler(
            "PUT",
            &format!("/evaluations/{en_a}/marks"),
            &ecole.enseignant_b,
            Some(marques.clone()),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "cours d'un collègue");
    let en_classe_b = json!({ "marks": [
        { "enrollment_id": ecole.eleves_b[0].inscription, "score": 9 },
    ] });
    let (statut, _) = contexte
        .appeler(
            "PUT",
            &format!("/evaluations/{en_b}/marks"),
            &ecole.enseignant_b,
            Some(en_classe_b),
        )
        .await;
    assert_eq!(
        statut,
        StatusCode::FORBIDDEN,
        "titulaire non affecté au cours"
    );
    let (statut, corps) = contexte
        .appeler(
            "GET",
            &format!("/evaluations/{en_b}/marks"),
            &ecole.enseignant_b,
            None,
        )
        .await;
    assert_eq!(
        statut,
        StatusCode::OK,
        "mais il consulte les notes de sa classe"
    );
    assert_eq!(corps["editable"], false);

    // Affectation terminée : l'accès disparaît aussitôt.
    contexte
        .executer(
            "UPDATE teaching_assignments SET status = 'ended', end_date = DATE '2026-10-01'
             WHERE tenant_id = $1 AND class_subject_id = $2",
            &[ecole.cours_a[0]],
        )
        .await;
    let (statut, _) = contexte
        .appeler(
            "PUT",
            &format!("/evaluations/{en_a}/marks"),
            &ecole.enseignant,
            Some(marques),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_role_de_direction_limite_a_une_classe_saisit_dans_cette_classe_seulement() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let prefet = contexte.banc.compte("PREFET_ETUDES").await;
    contexte
        .executer(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), a.tenant_id, a.id, 'class', $3
             FROM membership_role_assignments a
             WHERE a.tenant_id = $1 AND a.membership_id = $2",
            &[prefet.membership_id, ecole.classe_a],
        )
        .await;
    let en_a = contexte.creer(&prefet, ecole.cours_a[1], json!({})).await;
    contexte.noter(&prefet, en_a, &["12"]).await;
    let (statut, _) = contexte
        .appeler(
            "POST",
            "/evaluations",
            &prefet,
            Some(contexte.evaluation(ecole.cours_b[0])),
        )
        .await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "hors de sa portée");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_eleve_arrive_apres_l_evaluation_n_a_pas_de_note_manquante() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    contexte
        .executer(
            "UPDATE enrollment_class_history SET start_date = DATE '2026-10-20'
             WHERE tenant_id = $1 AND enrollment_id = $2",
            &[ecole.eleves_a[3].inscription],
        )
        .await;
    let id = contexte
        .creer(&ecole.enseignant, ecole.cours_a[0], json!({}))
        .await;
    let corps = contexte.noter(&ecole.enseignant, id, &["12", "13"]).await;
    assert_eq!(corps["evaluation"]["missing_count"], 1, "Ilunga seulement");
    assert_eq!(ligne(&corps, "Tshibangu David")["joined_after"], true);
    // Une note de rattrapage reste possible.
    let corps = contexte
        .noter(&ecole.enseignant, id, &["12", "13", "", "8"])
        .await;
    assert_eq!(ligne(&corps, "Tshibangu David")["score"], "8.00");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remplacant_saisit_les_notes_et_la_personne_remplacee_les_lit() {
    let contexte = Contexte::nouveau().await;
    let ecole = &contexte.ecole;
    let maths = ecole.cours_a[0];
    let (joel, joel_id) = contexte.banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    let interrogation = contexte.creer(&ecole.enseignant, maths, json!({})).await;
    let notes = format!("/evaluations/{interrogation}/marks");
    let marques = || Some(json!({ "marks": contexte.lignes(&["9"]) }));
    let (statut, _) = contexte.appeler("PUT", &notes, &joel, marques()).await;
    assert_eq!(statut, StatusCode::NOT_FOUND, "avant le remplacement");

    let remplacement = contexte
        .banc
        .remplacer(
            (ecole.classe_a, Some(maths)),
            ecole.enseignant_id,
            joel_id,
            (0, 3),
        )
        .await;
    contexte.noter(&joel, interrogation, &["9", "14"]).await;
    contexte
        .creer(&joel, maths, json!({ "title": "Interrogation 2" }))
        .await;
    // Elle lit tout, et n'écrit plus : le refus le dit, au lieu de nier l'évaluation.
    let (statut, lues) = contexte
        .appeler("GET", &notes, &ecole.enseignant, None)
        .await;
    assert_eq!((statut, &lues["editable"]), (StatusCode::OK, &json!(false)));
    for (methode, chemin, corps) in [
        ("PUT", notes.as_str(), marques()),
        ("POST", "/evaluations", Some(contexte.evaluation(maths))),
    ] {
        let (statut, refus) = contexte
            .appeler(methode, chemin, &ecole.enseignant, corps)
            .await;
        assert_eq!(statut, StatusCode::FORBIDDEN, "{refus}");
        assert!(
            refus["message"]
                .as_str()
                .is_some_and(|message| message.contains("Quelqu'un vous remplace en ce moment")),
            "{refus}"
        );
    }
    // Son autre cours lui reste.
    contexte
        .creer(&ecole.enseignant, ecole.cours_a[1], json!({}))
        .await;

    // La direction relance la personne qui peut saisir.
    let (statut, manquantes) = contexte
        .appeler("GET", "/missing-marks", &contexte.banc.directeur, None)
        .await;
    assert_eq!(statut, StatusCode::OK, "{manquantes}");
    let de_maths = manquantes["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|ligne| ligne["class_subject_id"] == json!(maths))
        .map(|ligne| ligne["teacher"]["display_name"].clone())
        .collect::<Vec<_>>();
    assert_eq!(de_maths, [json!("Mwamba Joël"), json!("Mwamba Joël")]);

    // Le lendemain du dernier jour, tout revient.
    let fin = contexte.banc.jour(-1).await;
    sqlx::query(
        "UPDATE assignment_replacements SET start_date = $3, end_date = $3
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(contexte.banc.tenant)
    .bind(remplacement)
    .bind(fin)
    .execute(&contexte.banc.admin)
    .await
    .expect("fin du remplacement");
    let (statut, _) = contexte.appeler("GET", &notes, &joel, None).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    contexte
        .noter(&ecole.enseignant, interrogation, &["", "", "12"])
        .await;
}
