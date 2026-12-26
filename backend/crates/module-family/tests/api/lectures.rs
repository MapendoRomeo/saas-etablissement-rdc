//! Contenu des lectures : formes du contrat, données publiées seulement.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::jeu::{DONNEE_MEDICALE, Jeu, REMARQUE_INTERNE};

fn cles(objet: &Value) -> Vec<&str> {
    let mut cles: Vec<&str> = objet
        .as_object()
        .expect("objet JSON")
        .keys()
        .map(String::as_str)
        .collect();
    cles.sort_unstable();
    cles
}

fn contient(objet: &Value, attendues: &[&str]) {
    let presentes = cles(objet);
    for cle in attendues {
        assert!(presentes.contains(cle), "champ « {cle} » absent de {objet}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_accueil_resume_chaque_enfant_et_ses_alertes() {
    let jeu = Jeu::nouveau().await;
    let [aine, _, cadet, _] = &jeu.ecole.eleves_a[..] else {
        panic!("quatre élèves attendus")
    };
    jeu.rattacher(&jeu.ecole.parent, cadet.id).await;

    // Deux absences récentes comptent ; l'ancienne, la justifiée, le retard et
    // l'appel encore ouvert ne comptent pas.
    jeu.appel(aine, 1, "submitted", "absent").await;
    jeu.appel(aine, 29, "locked", "absent").await;
    jeu.appel(aine, 30, "submitted", "absent").await;
    jeu.appel(aine, 2, "submitted", "absent_justified").await;
    jeu.appel(aine, 3, "submitted", "late").await;
    jeu.appel(aine, 4, "open", "absent").await;
    let bulletin = jeu.bulletin(aine, 1, "published").await;
    jeu.facture(aine, "issued", 0).await; // 1re tranche échue
    jeu.facture(aine, "partially_paid", 10_000).await; // 1re tranche réglée
    jeu.facture(aine, "void", 0).await;
    jeu.facture(aine, "draft", 0).await;

    let enfants = jeu.enfants(&jeu.ecole.parent).await;
    let noms: Vec<&Value> = enfants
        .iter()
        .map(|e| &e["student"]["display_name"])
        .collect();
    assert_eq!(
        noms,
        ["Ilunga Chantal", "Kabila Aline"],
        "ordre alphabétique"
    );
    let premier = &enfants[1];
    assert_eq!(
        cles(premier),
        [
            "alerts",
            "balances",
            "class",
            "latest_report_card",
            "relationship_type",
            "student",
            "year"
        ]
    );
    assert_eq!(
        cles(&premier["student"]),
        ["display_name", "first_name", "id", "matricule"]
    );
    assert_eq!(premier["relationship_type"], "mother");
    assert_eq!(
        premier["class"],
        json!({ "id": jeu.ecole.classe_a, "display_name": "1re Électronique A" })
    );
    assert_eq!(
        premier["year"],
        json!({ "id": jeu.ecole.annee, "name": "2026-2027" })
    );
    assert_eq!(
        premier["alerts"],
        json!({
            "absences_30d": 2, "absent_lessons_30d": 0, "late_30d": 1, "unread_report_cards": 1,
            "overdue_invoices": 1,
        })
    );
    let dernier = &premier["latest_report_card"];
    assert_eq!(dernier["id"], json!(bulletin));
    assert_eq!(dernier["period"]["name"], "Période 1");
    assert_eq!(
        (
            &dernier["percentage"],
            &dernier["rank"],
            &dernier["class_size"]
        ),
        (&json!("70.5"), &json!(3), &json!(28))
    );
    // Soldes : 300 + 200 USD, dont une première tranche de 100 USD échue.
    assert_eq!(
        premier["balances"],
        json!([{ "currency": "USD", "balance_minor": 50_000, "overdue_minor": 10_000 }])
    );
    assert_eq!(
        enfants[0]["alerts"],
        json!({
            "absences_30d": 0, "absent_lessons_30d": 0, "late_30d": 0, "unread_report_cards": 0,
            "overdue_invoices": 0,
        })
    );
    assert_eq!(enfants[0]["latest_report_card"], Value::Null);
    assert_eq!(enfants[0]["balances"], json!([]));

    // Le bulletin est lu quand ce compte ouvre le PDF ; la lecture d'un autre
    // compte ne change rien.
    let lu_par = |compte: Uuid| {
        jeu.sql(
            "INSERT INTO audit_events
                 (id, tenant_id, actor_user_id, action, resource_type, resource_id)
             SELECT gen_random_uuid(), $1, ($2 ->> 'compte')::uuid, 'reportcard.downloaded',
                    'report_card', ($2 ->> 'bulletin')::uuid",
            json!({ "compte": compte, "bulletin": bulletin }),
        )
    };
    lu_par(jeu.banc.directeur.user_id).await;
    let non_lus = |enfants: &[Value]| enfants[1]["alerts"]["unread_report_cards"].clone();
    assert_eq!(non_lus(&jeu.enfants(&jeu.ecole.parent).await), 1);
    lu_par(jeu.ecole.parent.user_id).await;
    assert_eq!(non_lus(&jeu.enfants(&jeu.ecole.parent).await), 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn l_enfant_reste_visible_hors_de_l_annee_active() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    jeu.emploi_du_temps(jeu.ecole.classe_a, jeu.ecole.cours_a[0], "published")
        .await;

    // Retiré en cours d'année : plus de classe ni d'horaires, mais un dossier.
    jeu.sql(
        "UPDATE enrollments SET status = 'withdrawn', exit_date = current_date, exit_reason = 'x'
         WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
        json!({ "id": enfant.inscription }),
    )
    .await;
    let enfants = jeu.enfants(&jeu.ecole.parent).await;
    assert_eq!(enfants[0]["class"], Value::Null);
    assert_eq!(enfants[0]["year"]["name"], "2026-2027");
    let horaires = jeu
        .ressource(&jeu.ecole.parent, enfant.id, "timetable")
        .await;
    assert_eq!(horaires["entries"], json!([]));

    // Année close, inscription terminée : la dernière classe reste affichée.
    jeu.sql(
        "UPDATE enrollments SET status = 'completed'
         WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
        json!({ "id": enfant.inscription }),
    )
    .await;
    jeu.sql(
        "UPDATE academic_years SET status = $2 ->> 'statut' WHERE tenant_id = $1",
        json!({ "statut": "closed" }),
    )
    .await;
    let enfants = jeu.enfants(&jeu.ecole.parent).await;
    assert_eq!(enfants[0]["class"]["display_name"], "1re Électronique A");
    let horaires = jeu
        .ressource(&jeu.ecole.parent, enfant.id, "timetable")
        .await;
    assert_eq!(horaires["entries"], json!([]), "horaires d'une année finie");
}

/// FR-EXM-003 : une note masquée compte au bulletin, mais la famille ne la lit pas.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_evaluation_masquee_n_apparait_plus_dans_la_famille() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let [maths, ..] = jeu.ecole.cours_a;
    let [p1, ..] = jeu.ecole.periodes;
    let publie = ("published", "published");
    jeu.note(enfant, maths, p1, "Visible", publie, Some("14"))
        .await;
    let masquee = jeu
        .note(enfant, maths, p1, "Masquée", publie, Some("3"))
        .await;
    let titres = async || {
        let corps = jeu.ressource(&jeu.ecole.parent, enfant.id, "marks").await;
        let mut titres: Vec<String> = corps["subjects"][0]["evaluations"]
            .as_array()
            .expect("évaluations")
            .iter()
            .filter_map(|note| note["title"].as_str().map(str::to_string))
            .collect();
        titres.sort_unstable();
        titres
    };
    assert_eq!(titres().await, ["Masquée", "Visible"]);
    let montrer = async |visible: bool| {
        sqlx::query(
            "UPDATE evaluations SET hidden_at = CASE WHEN $2 THEN NULL ELSE now() END,
                    hidden_by = CASE WHEN $2 THEN NULL ELSE $3 END
             WHERE id = $1",
        )
        .bind(masquee)
        .bind(visible)
        .bind(jeu.banc.directeur.user_id)
        .execute(&jeu.banc.admin)
        .await
        .expect("visibilité");
    };
    montrer(false).await;
    assert_eq!(titres().await, ["Visible"]);
    montrer(true).await;
    assert_eq!(titres().await, ["Masquée", "Visible"]);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seules_les_notes_publiees_apparaissent_par_matiere() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let [maths, francais, _] = jeu.ecole.cours_a;
    let [p1, p2, ..] = jeu.ecole.periodes;
    let publie = ("published", "published");
    jeu.note(enfant, maths, p1, "Interrogation 1", publie, Some("14.5"))
        .await;
    jeu.note(
        enfant,
        maths,
        p2,
        "Interrogation 2",
        ("published", "corrected"),
        Some("9"),
    )
    .await;
    jeu.note(enfant, francais, p1, "Dictée", publie, None).await;
    for (titre, statuts) in [
        ("Brouillon", ("draft", "draft")),
        ("En cours de saisie", ("open", "submitted")),
        ("Clôturée", ("closed", "validated")),
        ("Ajout non publié", ("published", "draft")),
    ] {
        jeu.note(enfant, maths, p1, titre, statuts, Some("3")).await;
    }
    jeu.note(
        &jeu.ecole.eleves_a[1],
        maths,
        p1,
        "Note d'un camarade",
        publie,
        Some("19"),
    )
    .await;

    let corps = jeu.ressource(&jeu.ecole.parent, enfant.id, "marks").await;
    assert_eq!(cles(&corps), ["periods", "subjects"]);
    let periodes: Vec<&Value> = corps["periods"]
        .as_array()
        .expect("periods")
        .iter()
        .map(|p| &p["name"])
        .collect();
    assert_eq!(
        periodes,
        [
            "Semestre 1",
            "Période 1",
            "Période 2",
            "Semestre 2",
            "Période 3",
            "Période 4"
        ]
    );
    let matieres = corps["subjects"].as_array().expect("subjects");
    assert_eq!(matieres.len(), 2, "{corps}");
    assert_eq!(matieres[0]["subject"]["name"], "Français");
    assert_eq!(matieres[0]["evaluations"][0]["is_absent"], true);
    assert_eq!(matieres[0]["evaluations"][0]["score"], Value::Null);
    let maths_lu = &matieres[1];
    assert_eq!(maths_lu["coefficient"], "2.00");
    assert_eq!(maths_lu["teacher"]["display_name"], "Kalala Grâce");
    let notes = maths_lu["evaluations"].as_array().expect("evaluations");
    let mut titres: Vec<&str> = notes.iter().filter_map(|n| n["title"].as_str()).collect();
    titres.sort_unstable();
    assert_eq!(titres, ["Interrogation 1", "Interrogation 2"]);
    let premiere = notes
        .iter()
        .find(|note| note["title"] == "Interrogation 1")
        .expect("note");
    contient(
        premiere,
        &[
            "id",
            "title",
            "category",
            "date",
            "score",
            "max_score",
            "is_absent",
            "comment",
        ],
    );
    assert_eq!(premiere["score"], "14.50");
    assert_eq!(premiere["max_score"], "20.00");
    assert_eq!(premiere["date"], "2026-10-05");
    assert_eq!(premiere["category"]["name"], "Travaux journaliers");

    // Une période, ou un semestre avec ses périodes.
    let filtre = |periode: Uuid| format!("marks?period_id={periode}");
    let compter = |corps: Value| -> usize {
        corps["subjects"]
            .as_array()
            .expect("subjects")
            .iter()
            .map(|m| m["evaluations"].as_array().expect("evaluations").len())
            .sum()
    };
    let parent = &jeu.ecole.parent;
    assert_eq!(
        compter(jeu.ressource(parent, enfant.id, &filtre(p1)).await),
        2
    );
    assert_eq!(
        compter(jeu.ressource(parent, enfant.id, &filtre(p2)).await),
        1
    );
    let semestre = jeu.ecole.semestres[0];
    assert_eq!(
        compter(jeu.ressource(parent, enfant.id, &filtre(semestre)).await),
        3
    );

    let chemin = |suffixe: &str| format!("/api/v1/family/children/{}/{suffixe}", enfant.id);
    let (statut, corps) = jeu.lire(parent, &chemin("marks?period_id=abc")).await;
    assert_eq!((statut, &corps["code"]), (422, &json!("VALIDATION_ERROR")));
    let voisine = Jeu::nouveau().await;
    let ailleurs = chemin(&filtre(voisine.ecole.periodes[0]));
    assert_eq!(
        jeu.lire(parent, &ailleurs).await.0,
        404,
        "période d'une autre école"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seule_la_derniere_revision_publiee_d_un_bulletin_apparait() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    let lister = || async {
        let corps = jeu.ressource(parent, enfant.id, "report-cards").await;
        corps["items"].as_array().expect("items").clone()
    };

    let premier = jeu.bulletin(enfant, 1, "reviewed").await;
    jeu.bulletin(&jeu.ecole.eleves_a[1], 1, "published").await;
    assert!(
        lister().await.is_empty(),
        "bulletin contrôlé mais non publié"
    );

    let publier = |id: Uuid, statut: &'static str| {
        jeu.sql(
            "UPDATE report_cards SET status = $2 ->> 'statut',
                    published_at = coalesce(published_at, now())
             WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
            json!({ "id": id, "statut": statut }),
        )
    };
    publier(premier, "published").await;
    let second = jeu.bulletin(enfant, 2, "generated").await;
    let items = lister().await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0]["id"],
        json!(premier),
        "la révision 2 n'est pas publiée"
    );
    contient(
        &items[0],
        &[
            "id",
            "number",
            "period",
            "type",
            "percentage",
            "rank",
            "class_size",
            "decision",
            "published_at",
        ],
    );
    assert_eq!(items[0]["type"], "periodic");
    assert_eq!(items[0]["period"]["name"], "Période 1");
    assert_eq!(items[0]["percentage"], "70.5");
    assert_eq!(
        (&items[0]["rank"], &items[0]["class_size"]),
        (&json!(3), &json!(28))
    );
    assert_eq!(items[0]["decision"], "Réussite");
    assert_eq!(items[0]["unread"], true);

    publier(premier, "amended").await;
    assert!(lister().await.is_empty(), "bulletin remplacé");
    publier(second, "published").await;
    let items = lister().await;
    assert_eq!(items.len(), 1, "une seule révision visible");
    assert_eq!(
        (&items[0]["id"], &items[0]["revision"]),
        (&json!(second), &json!(2))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_presences_viennent_d_appels_valides_et_restent_legeres() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    jeu.appel(enfant, 1, "submitted", "present").await;
    jeu.appel(enfant, 2, "locked", "absent").await;
    jeu.appel(enfant, 3, "submitted", "late").await;
    jeu.appel(enfant, 4, "submitted", "absent_justified").await;
    jeu.appel(enfant, 5, "open", "absent").await;
    jeu.appel(&jeu.ecole.eleves_a[1], 6, "submitted", "absent")
        .await;

    let corps = jeu.ressource(parent, enfant.id, "attendance").await;
    assert_eq!(
        corps["summary"],
        json!({
            "present": 1, "absent": 1, "justified": 1, "late": 1, "total": 4, "rate": "50.00",
            "absent_lessons": 0, "justified_lessons": 0,
        })
    );
    let evenements = corps["records"].as_array().expect("records");
    let statuts: Vec<&Value> = evenements.iter().map(|e| &e["status"]).collect();
    assert_eq!(
        statuts,
        ["absent", "late", "absent_justified"],
        "du plus récent au plus ancien"
    );
    contient(
        &evenements[1],
        &["date", "session_type", "status", "minutes_late", "note"],
    );
    assert_eq!(evenements[1]["minutes_late"], 12);
    assert_eq!(evenements[1]["note"], Value::Null, "remarque interne");

    let jour = evenements[1]["date"].as_str().expect("date");
    let un_jour = format!("attendance?from={jour}&to={jour}");
    let corps = jeu.ressource(parent, enfant.id, &un_jour).await;
    assert_eq!(corps["records"].as_array().map(Vec::len), Some(1));
    assert_eq!(corps["summary"]["rate"], "100.00");
    let vide = jeu
        .ressource(
            parent,
            enfant.id,
            "attendance?from=2020-01-01&to=2020-02-01",
        )
        .await;
    assert_eq!(vide["summary"]["rate"], Value::Null);

    for (requete, attendus) in [
        ("from=hier", 1),
        ("from=01/01/2026&to=demain", 2),
        ("from=2026-10-02&to=2026-10-01", 1),
    ] {
        let chemin = format!("/api/v1/family/children/{}/attendance?{requete}", enfant.id);
        let (statut, corps) = jeu.lire(parent, &chemin).await;
        assert_eq!(statut, 422, "{requete}");
        assert_eq!(
            corps["details"].as_array().map(Vec::len),
            Some(attendus),
            "{corps}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_manque_se_lit_sans_compter_deux_fois_la_journee() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    // Hier : la journée et un cours. Avant-hier : un cours seulement.
    jeu.appel(enfant, 1, "submitted", "absent").await;
    jeu.appel_de_cours(enfant, 1, "absent").await;
    jeu.appel_de_cours(enfant, 2, "absent").await;

    let corps = jeu.ressource(parent, enfant.id, "attendance").await;
    assert_eq!(
        (&corps["summary"]["absent"], &corps["summary"]["total"]),
        (&json!(2), &json!(2)),
        "{corps}"
    );
    // Une journée et un cours : l'unité de chacun est dite.
    assert_eq!(
        (
            &corps["summary"]["absent_lessons"],
            &corps["summary"]["justified_lessons"]
        ),
        (&json!(1), &json!(0))
    );
    let evenements = corps["records"].as_array().expect("records");
    assert_eq!(evenements.len(), 3, "chaque cours manqué reste lisible");
    let cours: Vec<(&Value, &Value, &Value)> = evenements
        .iter()
        .filter(|evenement| evenement["session_type"] == "course")
        .map(|e| (&e["start_time"], &e["subject_name"], &e["counted"]))
        .collect();
    let (heure, matiere) = (json!("07:30"), json!("Mathématiques"));
    assert_eq!(
        cours,
        [
            (&heure, &matiere, &json!(false)),
            (&heure, &matiere, &json!(true))
        ]
    );
    let enfants = jeu.enfants(parent).await;
    let alertes = &enfants[0]["alerts"];
    assert_eq!(
        (&alertes["absences_30d"], &alertes["absent_lessons_30d"]),
        (&json!(2), &json!(1))
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn seul_l_emploi_du_temps_publie_de_la_classe_apparait() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    let maths = jeu.ecole.cours_a[0];
    jeu.emploi_du_temps(jeu.ecole.classe_a, maths, "draft")
        .await;
    let corps = jeu.ressource(parent, enfant.id, "timetable").await;
    assert_eq!(corps["status"], Value::Null);
    assert_eq!(corps["entries"], json!([]), "brouillon");

    jeu.sql(
        "UPDATE timetables SET status = $2 ->> 'statut', published_at = now() WHERE tenant_id = $1",
        json!({ "statut": "published" }),
    )
    .await;
    let corps = jeu.ressource(parent, enfant.id, "timetable").await;
    assert_eq!(corps["status"], "published");
    assert!(corps["published_at"].is_string());
    contient(&corps, &["slots", "entries", "status", "published_at"]);
    assert_eq!(corps["slots"].as_array().map(Vec::len), Some(1));
    let cours = &corps["entries"][0];
    contient(
        cours,
        &[
            "id",
            "slot_id",
            "day_of_week",
            "start_time",
            "end_time",
            "subject",
            "class",
            "teacher",
            "room",
        ],
    );
    assert_eq!(cours["day_of_week"], 1);
    assert_eq!(
        (&cours["start_time"], &cours["end_time"]),
        (&json!("08:00"), &json!("08:45"))
    );
    assert_eq!(cours["subject"]["name"], "Mathématiques");
    assert_eq!(cours["class"]["display_name"], "1re Électronique A");
    assert_eq!(cours["teacher"]["display_name"], "Kalala Grâce");
    assert_eq!(cours["room"]["name"], "Salle 12");

    // Chaque semestre reçoit sa grille, sans jour d'écart entre les deux :
    // celle de l'année, toujours publiée, ne s'applique plus.
    jeu.sql(
        "UPDATE academic_periods SET start_date = ($2 ->> 'debut')::date
         WHERE tenant_id = $1 AND name = 'Semestre 2'",
        json!({ "debut": "2027-01-31" }),
    )
    .await;
    jeu.sql(
        "WITH emplois AS (
             INSERT INTO timetables (id, tenant_id, academic_year_id, class_id,
                                     academic_period_id, revision, status, published_at,
                                     created_by)
             SELECT gen_random_uuid(), t.tenant_id, t.academic_year_id, t.class_id, p.id,
                    (1 + row_number() OVER ())::integer, 'published', now(), t.created_by
             FROM timetables t
             JOIN academic_periods p ON p.tenant_id = t.tenant_id
              AND p.academic_year_id = t.academic_year_id AND p.parent_period_id IS NULL
             WHERE t.tenant_id = $1
             RETURNING id)
         INSERT INTO timetable_entries
             (id, tenant_id, timetable_id, class_subject_id, teacher_id, time_slot_id)
         SELECT gen_random_uuid(), $1, emplois.id, ($2 ->> 'cours')::uuid, x.teacher_id,
                x.time_slot_id
         FROM emplois, timetable_entries x WHERE x.tenant_id = $1",
        json!({ "cours": jeu.ecole.cours_a[1] }),
    )
    .await;
    let corps = jeu.ressource(parent, enfant.id, "timetable").await;
    assert_eq!(corps["entries"].as_array().map(Vec::len), Some(1));
    assert_eq!(corps["entries"][0]["subject"]["name"], "Français");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_situation_financiere_ignore_brouillons_et_annulations() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    let vide = jeu.ressource(parent, enfant.id, "finance").await;
    assert_eq!(
        vide,
        json!({ "currency_totals": [], "invoices": [], "payments": [], "refunds": [] })
    );

    let brouillon = jeu.facture(enfant, "draft", 0).await;
    let emise = jeu.facture(enfant, "partially_paid", 4_000).await;
    let annulee = jeu.facture(enfant, "void", 0).await;
    let (paiement, recu) = jeu.paiement(enfant.id, 5_000, "validated").await;
    let (contre_passe, _) = jeu.paiement(enfant.id, 7_000, "reversed").await;
    jeu.sql(
        "INSERT INTO student_credits
             (id, tenant_id, student_id, source_payment_id, currency, amount_minor, remaining_minor)
         SELECT gen_random_uuid(), $1, ($2 ->> 'eleve')::uuid, ($2 ->> 'paiement')::uuid, 'USD',
                1000, 1000",
        json!({ "eleve": enfant.id, "paiement": paiement }),
    )
    .await;
    jeu.facture(&jeu.ecole.eleves_a[1], "issued", 0).await;

    let corps = jeu.ressource(parent, enfant.id, "finance").await;
    assert_eq!(
        cles(&corps),
        ["currency_totals", "invoices", "payments", "refunds"]
    );
    assert_eq!(
        corps["currency_totals"],
        json!([{
            "currency": "USD", "invoiced_minor": 30_000, "credited_minor": 0,
            "paid_minor": 4_000, "balance_minor": 26_000, "overdue_minor": 6_000,
            "credit_minor": 1_000,
        }])
    );
    let factures = corps["invoices"].as_array().expect("invoices");
    let trouver = |id: Uuid| factures.iter().find(|f| f["id"] == json!(id));
    assert!(trouver(brouillon).is_none(), "brouillon visible");
    assert_eq!(factures.len(), 2);
    let emise = trouver(emise).expect("facture émise");
    contient(
        emise,
        &[
            "id",
            "number",
            "student",
            "class",
            "issue_date",
            "due_date",
            "currency",
            "subtotal_minor",
            "discount_minor",
            "total_minor",
            "paid_minor",
            "credited_minor",
            "balance_minor",
            "status",
            "overdue",
            "installments",
            "version",
        ],
    );
    assert_eq!(emise["lines"], json!([]), "aucun frais sur cette facture");
    assert_eq!(
        (&emise["overdue"], &emise["overdue_minor"]),
        (&json!(true), &json!(6_000))
    );
    let echeances = emise["installments"].as_array().expect("installments");
    assert_eq!(echeances.len(), 2);
    assert_eq!(echeances[0]["overdue"], true);
    assert_eq!(echeances[1]["overdue"], false);
    assert_eq!(emise["next_due_date"], echeances[0]["due_date"]);
    let annulee = trouver(annulee).expect("facture annulée");
    assert_eq!(annulee["next_due_date"], Value::Null);
    assert_eq!(
        (&annulee["status"], &annulee["overdue"]),
        (&json!("void"), &json!(false))
    );

    let paiements = corps["payments"].as_array().expect("payments");
    assert_eq!(paiements.len(), 1, "paiement contre-passé : {contre_passe}");
    assert_eq!(
        cles(&paiements[0]),
        [
            "amount_minor",
            "currency",
            "id",
            "method",
            "number",
            "paid_at",
            "receipt_id",
            "receipt_number",
        ]
    );
    assert_eq!(paiements[0]["method"]["name"], "Espèces");
    assert_eq!(paiements[0]["receipt_id"], json!(recu));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_avoir_baisse_le_reste_a_payer_montre_a_la_famille() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    let facture = jeu.facture(enfant, "issued", 0).await;
    let en_retard = &jeu.enfants(parent).await[0];
    assert_eq!(en_retard["alerts"]["overdue_invoices"], 1);
    // Avoir de 120 USD : la 1re tranche, échue, est couverte.
    jeu.sql(
        "INSERT INTO credit_notes
             (id, tenant_id, invoice_id, number, currency, amount_minor, reason, issued_by)
         SELECT gen_random_uuid(), $1, id, 'AV-1', 'USD', 12000, 'Transport abandonné', created_by
         FROM invoices WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
        json!({ "id": facture }),
    )
    .await;
    jeu.sql(
        "SELECT finance_recalculer_facture($1, ($2 ->> 'id')::uuid)",
        json!({ "id": facture }),
    )
    .await;

    let corps = jeu.ressource(parent, enfant.id, "finance").await;
    assert_eq!(
        corps["currency_totals"],
        json!([{
            "currency": "USD", "invoiced_minor": 30_000, "credited_minor": 12_000,
            "paid_minor": 0, "balance_minor": 18_000, "overdue_minor": 0, "credit_minor": 0,
        }])
    );
    let vue = &corps["invoices"][0];
    assert_eq!(
        (
            &vue["credited_minor"],
            &vue["balance_minor"],
            &vue["overdue"],
            &vue["next_due_date"],
        ),
        (
            &json!(12_000),
            &json!(18_000),
            &json!(false),
            &vue["installments"][1]["due_date"],
        )
    );
    let avoirs = vue["credit_notes"].as_array().expect("avoirs");
    assert_eq!(avoirs.len(), 1);
    assert_eq!(
        cles(&avoirs[0]),
        [
            "amount_minor",
            "id",
            "issued_at",
            "number",
            "reason",
            "released_minor"
        ],
        "le motif, jamais l'auteur"
    );
    assert_eq!(avoirs[0]["reason"], "Transport abandonné");
    let accueil = &jeu.enfants(parent).await[0];
    assert_eq!(accueil["alerts"]["overdue_invoices"], 0);
    assert_eq!(
        accueil["balances"],
        json!([{ "currency": "USD", "balance_minor": 18_000, "overdue_minor": 0 }])
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_famille_lit_l_echeancier_accorde_et_son_motif() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    let facture = jeu.facture(enfant, "partially_paid", 4_000).await;
    let lire = async || jeu.ressource(parent, enfant.id, "finance").await;
    let avant = lire().await;
    assert_eq!(avant["invoices"][0]["payment_plan"], Value::Null);
    assert_eq!(avant["currency_totals"][0]["overdue_minor"], 6_000);

    // Les 260 USD qui restent, en trois dates à venir.
    jeu.echeancier(facture, &[(15, 8_667), (45, 8_667), (75, 8_666)])
        .await;
    let corps = lire().await;
    let vue = &corps["invoices"][0];
    let accorde = &vue["payment_plan"];
    assert_eq!(
        cles(accorde),
        ["amount_minor", "granted_at", "reason"],
        "le motif, jamais l'auteur"
    );
    assert_eq!(
        (&accorde["amount_minor"], &accorde["reason"]),
        (&json!(26_000), &json!("Perte d'emploi du père"))
    );
    let echeances = vue["installments"].as_array().expect("échéances");
    assert_eq!(echeances.len(), 3);
    assert_eq!(
        cles(&echeances[0]),
        [
            "amount_minor",
            "due_date",
            "label",
            "overdue",
            "paid_minor",
            "sequence",
        ]
    );
    assert_eq!(echeances[0]["label"], "Échéance 1");
    assert_eq!(
        (&vue["next_due_date"], &vue["due_date"], &vue["overdue"]),
        (
            &echeances[0]["due_date"],
            &echeances[2]["due_date"],
            &json!(false)
        )
    );
    let derniere_date = vue["due_date"].clone();
    assert_eq!(corps["currency_totals"][0]["overdue_minor"], 0);
    assert_eq!(corps["currency_totals"][0]["balance_minor"], 26_000);
    let accueil = &jeu.enfants(parent).await[0];
    assert_eq!(accueil["alerts"]["overdue_invoices"], 0);

    // Un paiement règle la première échéance et entame la deuxième.
    jeu.sql(
        "UPDATE invoices SET paid_minor = 13000 WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
        json!({ "id": facture }),
    )
    .await;
    let corps = lire().await;
    let vue = &corps["invoices"][0];
    let regles: Vec<&Value> = vue["installments"]
        .as_array()
        .expect("échéances")
        .iter()
        .map(|echeance| &echeance["paid_minor"])
        .collect();
    assert_eq!(regles, [&json!(8_667), &json!(333), &json!(0)]);
    assert_eq!(vue["next_due_date"], vue["installments"][1]["due_date"]);

    // Soldée, la facture garde la dernière date accordée, pas celle du frais.
    jeu.sql(
        "UPDATE invoices SET paid_minor = total_minor, status = 'paid'
         WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
        json!({ "id": facture }),
    )
    .await;
    let corps = lire().await;
    let vue = &corps["invoices"][0];
    assert_eq!(
        (&vue["status"], &vue["due_date"], &vue["next_due_date"]),
        (&json!("paid"), &derniere_date, &Value::Null)
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_famille_lit_les_frais_factures_et_l_argent_rendu() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let parent = &jeu.ecole.parent;
    // Une facture émise ne reçoit plus de ligne : l'essai l'émet ensuite.
    let facture = jeu.facture(enfant, "draft", 0).await;
    jeu.sql(
        "INSERT INTO invoice_lines
             (id, tenant_id, invoice_id, description, unit_amount_minor, quantity, discount_minor,
              total_minor)
         SELECT gen_random_uuid(), $1, ($2 ->> 'id')::uuid, 'Minerval', 35000, 1, 5000, 30000",
        json!({ "id": facture }),
    )
    .await;
    jeu.sql(
        "UPDATE invoices SET status = 'issued', number = 'FAC-LIGNES'
         WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
        json!({ "id": facture }),
    )
    .await;
    let (paiement, _) = jeu.paiement(enfant.id, 5_000, "validated").await;
    let camarade = jeu
        .paiement(jeu.ecole.eleves_a[1].id, 5_000, "validated")
        .await;
    // Une demande en cours ne regarde que l'école ; versé, l'argent rendu se lit.
    for (rang, origine, statut) in [
        (1, paiement, "paid"),
        (2, paiement, "requested"),
        (3, camarade.0, "paid"),
    ] {
        jeu.sql(
            "INSERT INTO refunds
                 (id, tenant_id, payment_id, number, amount_minor, currency, base_amount_minor,
                  reason, status, requested_by, decided_by, decided_at, paid_by, paid_at,
                  payment_method_id)
             SELECT gen_random_uuid(), $1, p.id, 'RMB-' || ($2 ->> 'rang'), 1000, 'USD', 1000,
                    'Trop perçu', $2 ->> 'statut', ($2 ->> 'demandeur')::uuid,
                    CASE WHEN v.verse THEN p.cashier_user_id END, CASE WHEN v.verse THEN now() END,
                    CASE WHEN v.verse THEN p.cashier_user_id END, CASE WHEN v.verse THEN now() END,
                    CASE WHEN v.verse THEN p.payment_method_id END
             FROM payments p, (SELECT $2 ->> 'statut' = 'paid' AS verse) v
             WHERE p.tenant_id = $1 AND p.id = ($2 ->> 'origine')::uuid",
            json!({
                "rang": rang, "origine": origine, "statut": statut,
                "demandeur": jeu.ecole.enseignant.user_id,
            }),
        )
        .await;
    }
    let corps = jeu.ressource(parent, enfant.id, "finance").await;
    let lignes = corps["invoices"][0]["lines"].as_array().expect("lignes");
    assert_eq!(
        cles(&lignes[0]),
        [
            "description",
            "discount_minor",
            "id",
            "quantity",
            "total_minor",
            "unit_amount_minor",
        ]
    );
    assert_eq!(
        (&lignes[0]["description"], &lignes[0]["total_minor"]),
        (&json!("Minerval"), &json!(30_000))
    );
    let rendus = corps["refunds"].as_array().expect("remboursements");
    assert_eq!(rendus.len(), 1, "{rendus:?}");
    assert_eq!(
        cles(&rendus[0]),
        [
            "amount_minor",
            "currency",
            "id",
            "number",
            "paid_at",
            "payment",
            "reason",
        ],
        "jamais les personnes qui ont décidé"
    );
    assert_eq!(
        (&rendus[0]["number"], &rendus[0]["payment"]),
        (&json!("RMB-1"), &corps["payments"][0]["number"])
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn aucune_donnee_medicale_interne_ou_d_un_camarade_ne_sort() {
    let jeu = Jeu::nouveau().await;
    for eleve in &jeu.ecole.eleves_a {
        jeu.dossier_publie(eleve).await;
    }
    let enfant = &jeu.ecole.eleves_a[0];
    jeu.facture(enfant, "void", 0).await;
    jeu.emploi_du_temps(jeu.ecole.classe_a, jeu.ecole.cours_a[0], "published")
        .await;

    let mut tout = json!(jeu.enfants(&jeu.ecole.parent).await).to_string();
    for ressource in [
        "marks",
        "report-cards",
        "attendance",
        "timetable",
        "finance",
    ] {
        let corps = jeu.ressource(&jeu.ecole.parent, enfant.id, ressource).await;
        assert!(corps.to_string().len() > 100, "{ressource} vide : {corps}");
        tout.push_str(&corps.to_string());
    }
    for interdit in [REMARQUE_INTERNE, DONNEE_MEDICALE] {
        assert!(
            !tout.contains(interdit),
            "« {interdit} » transmis à la famille"
        );
    }
    for camarade in &jeu.ecole.eleves_a[1..] {
        for trace in [
            camarade.nom.as_str(),
            &camarade.id.to_string(),
            &camarade.inscription.to_string(),
        ] {
            assert!(
                !tout.contains(trace),
                "donnée de {} transmise",
                camarade.nom
            );
        }
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_copie_a_jour_ne_retransmet_pas_le_corps() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    jeu.dossier_publie(enfant).await;
    let base = format!("/api/v1/family/children/{}", enfant.id);
    for chemin in [
        "/api/v1/family/children".to_string(),
        format!("{base}/marks"),
        format!("{base}/report-cards"),
        format!("{base}/attendance"),
        format!("{base}/timetable"),
        format!("{base}/finance"),
    ] {
        let lire = |entetes: Vec<(&'static str, String)>| {
            let (jeu, chemin) = (&jeu, &chemin);
            async move {
                let entetes: Vec<(&str, &str)> = entetes
                    .iter()
                    .map(|(nom, valeur)| (*nom, valeur.as_str()))
                    .collect();
                jeu.banc
                    .appeler_brut("GET", chemin, Some(&jeu.ecole.parent), None, &entetes)
                    .await
            }
        };
        let (statut, entetes, corps) = lire(vec![]).await;
        assert_eq!(statut.as_u16(), 200);
        assert!(!corps.is_empty());
        let etag = entetes["etag"].to_str().expect("ETag").to_string();
        let (statut, _, corps) = lire(vec![("if-none-match", etag)]).await;
        assert_eq!((statut.as_u16(), corps.len()), (304, 0), "{chemin}");
        let (statut, _, _) = lire(vec![("if-none-match", "\"autre\"".into())]).await;
        assert_eq!(statut.as_u16(), 200, "{chemin}");
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_consultations_de_bulletins_et_de_finances_sont_auditees() {
    let jeu = Jeu::nouveau().await;
    let enfant = jeu.ecole.eleves_a[0].id;
    let camarade = jeu.ecole.eleves_a[1].id;
    for (action, ressource) in [
        ("family.report_cards_read", "report-cards"),
        ("family.finance_read", "finance"),
    ] {
        let refus = format!("/api/v1/family/children/{camarade}/{ressource}");
        assert_eq!(jeu.lire(&jeu.ecole.parent, &refus).await.0, 404);
        assert_eq!(
            jeu.banc.audits(action).await,
            0,
            "un refus n'est pas une consultation"
        );
        jeu.ressource(&jeu.ecole.parent, enfant, ressource).await;
        assert_eq!(jeu.banc.audits(action).await, 1);
        let (auteur, vise): (Uuid, Uuid) = sqlx::query_as(
            "SELECT actor_user_id, resource_id FROM audit_events
             WHERE tenant_id = $1 AND action = $2",
        )
        .bind(jeu.banc.tenant)
        .bind(action)
        .fetch_one(&jeu.banc.admin)
        .await
        .expect("audit");
        assert_eq!((auteur, vise), (jeu.ecole.parent.user_id, enfant));
    }
}

/// FR-TTB-006 : la famille lit qui donnera le cours la prochaine fois qu'il a lieu.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_horaires_de_l_enfant_disent_qui_remplace() {
    let jeu = Jeu::nouveau().await;
    let enfant = &jeu.ecole.eleves_a[0];
    let maths = jeu.ecole.cours_a[0];
    jeu.emploi_du_temps(jeu.ecole.classe_a, maths, "published")
        .await;
    let (_, joel_id) = jeu.banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    // Le cours a lieu le lundi ; le remplacement couvre les sept prochains jours.
    let remplacement = jeu
        .banc
        .remplacer(
            (jeu.ecole.classe_a, Some(maths)),
            jeu.ecole.enseignant_id,
            joel_id,
            (0, 6),
        )
        .await;
    let corps = jeu
        .ressource(&jeu.ecole.parent, enfant.id, "timetable")
        .await;
    let cours = &corps["entries"][0];
    assert_eq!(
        cours["teacher"]["display_name"],
        "Mwamba Joël (remplacement)"
    );
    assert_eq!(cours["replaces"]["display_name"], "Kalala Grâce");
    assert_eq!(cours["replaces"]["until"], json!(jeu.banc.jour(6).await));

    jeu.sql(
        "UPDATE assignment_replacements SET status = 'cancelled'
         WHERE tenant_id = $1 AND id = ($2 ->> 'id')::uuid",
        json!({ "id": remplacement }),
    )
    .await;
    let corps = jeu
        .ressource(&jeu.ecole.parent, enfant.id, "timetable")
        .await;
    assert_eq!(
        corps["entries"][0]["teacher"]["display_name"],
        "Kalala Grâce"
    );
    assert_eq!(corps["entries"][0]["replaces"], Value::Null);
}
