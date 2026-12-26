//! FR-TCH-005, FR-TTB-006, BR-TCH-04 : remplacer un enseignant pour une période, sans
//! toucher à son affectation.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

use crate::outils::{
    banc, cours_accessibles, details, employe_de, id, lire, refuser, reussir, version,
};

const CHEMIN: &str = "/replacements";
const AVIS: &str = "assignment.changed";

struct Scene {
    banc: Banc,
    ecole: Ecole,
    remplacant: Compte,
    remplacant_id: Uuid,
}

async fn scene() -> Scene {
    let banc = banc().await;
    let ecole = banc.ecole().await;
    let (remplacant, remplacant_id) = banc.enseignant("Mwamba", "Joël", "ENS-C").await;
    Scene {
        banc,
        ecole,
        remplacant,
        remplacant_id,
    }
}

impl Scene {
    /// Demande de remplacement, du premier au dernier jour comptés depuis aujourd'hui.
    async fn saisie(&self, cours: &[Uuid], (premier, dernier): (i64, i64)) -> Value {
        json!({
            "substitute_id": self.remplacant_id,
            "courses": cours,
            "start_date": self.banc.jour(premier).await,
            "end_date": self.banc.jour(dernier).await,
            "reason": "Congé de maternité",
        })
    }

    async fn creer(&self, cours: &[Uuid], dates: (i64, i64)) -> Value {
        let saisie = self.saisie(cours, dates).await;
        reussir(&self.banc, &self.banc.directeur, "POST", CHEMIN, saisie).await
    }

    async fn refus(&self, saisie: Value, attendu: (StatusCode, &str)) -> Value {
        refuser(
            &self.banc,
            &self.banc.directeur,
            "POST",
            CHEMIN,
            saisie,
            attendu,
        )
        .await
    }

    async fn etats(&self, filtre: &str) -> Vec<(Value, Value)> {
        let liste = lire(
            &self.banc,
            &self.banc.directeur,
            &format!("{CHEMIN}?{filtre}"),
        )
        .await;
        assert_eq!(
            liste["total"],
            json!(liste["items"].as_array().map(Vec::len))
        );
        liste["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|ligne| (ligne["state"].clone(), ligne["end_date"].clone()))
            .collect()
    }

    async fn avis(&self, compte: &Compte) -> Vec<String> {
        self.banc
            .notifications(compte, AVIS)
            .await
            .into_iter()
            .map(|(texte, ..)| texte)
            .collect()
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remplacement_garde_l_affectation_d_origine_et_previent_les_deux_enseignants() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let (maths, francais) = (ecole.cours_a[0], ecole.cours_a[1]);
    let cree = scene.creer(&[maths, francais], (0, 10)).await;
    assert_eq!(cree["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(cree["items"][0]["state"], "current");
    assert_eq!(cree["items"][0]["replaced"]["display_name"], "Kalala Grâce");
    assert_eq!(
        cree["items"][0]["substitute"]["display_name"],
        "Mwamba Joël"
    );
    assert_eq!(cree["warnings"], json!([]));
    assert_eq!(banc.audits("assignment.replaced").await, 2);

    // L'affectation d'origine n'a pas bougé d'une ligne.
    let affectations = lire(
        banc,
        &banc.directeur,
        &format!("/assignments/courses?class_subject_id={maths}&status=all"),
    )
    .await;
    assert_eq!(affectations["total"], 1, "{affectations}");
    assert_eq!(affectations["items"][0]["status"], "active");
    assert_eq!(affectations["items"][0]["end_date"], Value::Null);
    let mut ouverts = cours_accessibles(banc, &scene.remplacant).await;
    ouverts.sort();
    let mut attendus = vec![maths, francais];
    attendus.sort();
    assert_eq!(ouverts, attendus);

    let (debut, fin) = (banc.jour(0).await, banc.jour(10).await);
    let dates = format!(
        "du {} au {}",
        debut.format("%d/%m/%Y"),
        fin.format("%d/%m/%Y")
    );
    let recus = scene.avis(&scene.remplacant).await;
    assert_eq!(recus.len(), 1, "un seul avis pour deux cours : {recus:?}");
    assert!(
        recus[0].contains(&format!("Vous remplacez Kalala Grâce {dates} : ")),
        "{}",
        recus[0]
    );
    assert!(
        recus[0].contains("Mathématiques, 1re Électronique A"),
        "{}",
        recus[0]
    );
    let recus = scene.avis(&ecole.enseignant).await;
    assert_eq!(recus.len(), 1, "{recus:?}");
    assert!(
        recus[0].contains(&format!("Mwamba Joël vous remplace {dates}")),
        "{}",
        recus[0]
    );
    // Le motif peut toucher à la santé : il reste à la direction.
    assert!(!recus[0].contains("maternité"), "{}", recus[0]);

    // La vue des affectations montre les deux personnes.
    let vue = lire(
        banc,
        &banc.directeur,
        &format!("/assignments/overview?class_id={}", ecole.classe_a),
    )
    .await;
    let cours = vue["items"][0]["courses"]
        .as_array()
        .and_then(|cours| cours.iter().find(|c| c["class_subject_id"] == json!(maths)))
        .expect("cours");
    assert_eq!(
        cours["assignment"]["teacher"]["display_name"],
        "Kalala Grâce"
    );
    assert_eq!(
        cours["replacements"][0]["substitute"]["display_name"],
        "Mwamba Joël"
    );
    assert_eq!(
        vue["summary"]["unassigned_courses"], 0,
        "le cours reste pourvu"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_seul_cours_un_seul_jour_est_le_meme_geste() {
    let scene = scene().await;
    let mut saisie = scene.saisie(&[scene.ecole.cours_a[0]], (3, 3)).await;
    saisie.as_object_mut().expect("objet").remove("end_date");
    let cree = reussir(&scene.banc, &scene.banc.directeur, "POST", CHEMIN, saisie).await;
    let jour = json!(scene.banc.jour(3).await);
    assert_eq!(
        (
            &cree["items"][0]["start_date"],
            &cree["items"][0]["end_date"]
        ),
        (&jour, &jour)
    );
    assert_eq!(cree["items"][0]["state"], "upcoming");
    assert!(
        cours_accessibles(&scene.banc, &scene.remplacant)
            .await
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn les_remplacements_impossibles_sont_refuses_avec_leur_raison() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let maths = ecole.cours_a[0];
    scene.creer(&[maths], (5, 10)).await;

    // Deux remplaçants le même jour, même pour un seul jour commun.
    for dates in [(0, 5), (10, 12), (7, 7), (1, 20)] {
        let refus = scene
            .refus(
                scene.saisie(&[maths], dates).await,
                (StatusCode::CONFLICT, "REPLACEMENT_OVERLAP"),
            )
            .await;
        let message = refus["message"].as_str().unwrap_or_default();
        assert!(message.contains("Mwamba Joël assure déjà"), "{message}");
    }
    // Avant, après, et l'autre cours : rien ne s'oppose.
    scene.creer(&[maths], (0, 4)).await;
    scene.creer(&[maths], (11, 12)).await;
    scene.creer(&[ecole.cours_a[1]], (5, 10)).await;

    let soi_meme = json!({
        "substitute_id": ecole.enseignant_id, "courses": [maths], "reason": "Congé",
        "start_date": banc.jour(20).await,
    });
    scene
        .refus(soi_meme, (StatusCode::CONFLICT, "SUBSTITUTE_IS_TEACHER"))
        .await;
    // Personne n'est affecté au cours de la classe B : rien à remplacer.
    scene
        .refus(
            scene.saisie(&[ecole.cours_b[0]], (0, 1)).await,
            (StatusCode::CONFLICT, "NO_TEACHER_TO_REPLACE"),
        )
        .await;
    scene
        .refus(
            scene.saisie(&[maths], (-9, -5)).await,
            (StatusCode::UNPROCESSABLE_ENTITY, "END_DATE_OUT_OF_RANGE"),
        )
        .await;
    scene
        .refus(
            scene.saisie(&[Uuid::now_v7()], (0, 1)).await,
            (StatusCode::NOT_FOUND, "NOT_FOUND"),
        )
        .await;
    let vide = scene
        .refus(
            json!({ "courses": [] }),
            (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION_ERROR"),
        )
        .await;
    for champ in ["substitute_id", "start_date", "reason", "courses"] {
        assert!(details(&vide).contains(&format!("{champ} : ")), "{champ}");
    }
    // Un rôle limité à une autre classe ne sait pas que ce cours existe.
    let limite = banc.compte_limite("DIRECTEUR_ETUDES", ecole.classe_b).await;
    refuser(
        banc,
        &limite,
        "POST",
        CHEMIN,
        scene.saisie(&[maths], (30, 31)).await,
        (StatusCode::NOT_FOUND, "NOT_FOUND"),
    )
    .await;
    assert_eq!(
        lire(banc, &limite, &format!("{CHEMIN}?state=all")).await["total"],
        0
    );
    refuser(
        banc,
        &ecole.enseignant,
        "POST",
        CHEMIN,
        scene.saisie(&[maths], (30, 31)).await,
        (StatusCode::FORBIDDEN, "FORBIDDEN"),
    )
    .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_motif_reste_a_qui_gere_les_affectations() {
    let scene = scene().await;
    let banc = &scene.banc;
    scene.creer(&[scene.ecole.cours_a[0]], (0, 10)).await;
    let direction = lire(banc, &banc.directeur, CHEMIN).await;
    assert_eq!(direction["items"][0]["reason"], "Congé de maternité");
    assert_eq!(direction["items"][0]["editable"], true);
    // Le bibliothécaire consulte les enseignants : il voit qui remplace, pas pourquoi.
    let bibliothecaire = banc.compte("BIBLIOTHECAIRE").await;
    let sienne = lire(banc, &bibliothecaire, CHEMIN).await;
    assert_eq!(sienne["total"], 1);
    assert_eq!(sienne["items"][0]["editable"], false);
    let vue = format!("/assignments/overview?class_id={}", scene.ecole.classe_a);
    let charge = format!("/teachers/{}/workload", scene.ecole.enseignant_id);
    let historique = format!("/teachers/{}/history", scene.ecole.enseignant_id);
    for chemin in [CHEMIN, &vue, &charge, &historique] {
        let corps = lire(banc, &bibliothecaire, chemin).await;
        assert!(
            !corps.to_string().contains("maternité"),
            "{chemin} : {corps}"
        );
    }
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn arreter_un_remplacement_rend_le_cours_tout_de_suite_et_garde_l_historique() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let maths = ecole.cours_a[0];
    // En cours depuis deux jours, et un autre à venir.
    let en_cours = banc
        .remplacer(
            (ecole.classe_a, Some(maths)),
            ecole.enseignant_id,
            scene.remplacant_id,
            (-2, 5),
        )
        .await;
    let a_venir = id(&scene.creer(&[maths], (8, 9)).await["items"][0]);
    assert_eq!(cours_accessibles(banc, &scene.remplacant).await, [maths]);

    let arret = |id: Uuid| format!("{CHEMIN}/{id}/cancel");
    let arrete = reussir(banc, &banc.directeur, "POST", &arret(en_cours), json!({})).await;
    // Les deux jours assurés restent écrits.
    assert_eq!(
        (&arrete["state"], &arrete["end_date"]),
        (&json!("past"), &json!(banc.jour(-1).await))
    );
    assert!(arrete["stopped_at"].is_string(), "{arrete}");
    assert!(cours_accessibles(banc, &scene.remplacant).await.is_empty());

    let annule = reussir(banc, &banc.directeur, "POST", &arret(a_venir), json!({})).await;
    assert_eq!(annule["state"], "cancelled");
    assert_eq!(banc.audits("assignment.replacement_stopped").await, 2);
    for fini in [en_cours, a_venir] {
        refuser(
            banc,
            &banc.directeur,
            "POST",
            &arret(fini),
            json!({}),
            (StatusCode::CONFLICT, "REPLACEMENT_OVER"),
        )
        .await;
    }
    assert_eq!(scene.etats("").await, []);
    assert_eq!(scene.etats("state=past").await.len(), 2);
    let recus = scene.avis(&ecole.enseignant).await;
    assert!(
        recus
            .iter()
            .any(|texte| texte.contains("tout vous revient dès aujourd'hui")),
        "{recus:?}"
    );
    // Celui qui n'avait pas commencé ne « revient » pas : elle n'avait rien quitté.
    assert!(
        recus
            .last()
            .is_some_and(|texte| texte.contains("Le remplacement prévu est annulé")),
        "{recus:?}"
    );
    // Les dates libérées se reprennent.
    scene.creer(&[maths], (0, 9)).await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn au_retour_de_conge_les_cours_reviennent_seuls() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let grace = employe_de(banc, &ecole.enseignant).await;
    let statut = |vers: &'static str, version: i64| json!({ "status": vers, "version": version });
    let chemin = format!("/employees/{grace}/status");
    let en_conge = reussir(
        banc,
        &banc.directeur,
        "POST",
        &chemin,
        statut("on_leave", version(banc, grace).await),
    )
    .await;
    assert_eq!(en_conge["effects"]["replacements"], json!([]));
    // En congé, elle reste titulaire de ses cours, et un remplaçant les tient.
    scene.creer(&ecole.cours_a[..2], (0, 60)).await;
    assert_eq!(cours_accessibles(banc, &scene.remplacant).await.len(), 2);

    let prevu = lire(
        banc,
        &banc.directeur,
        &format!("/employees/{grace}/status-impact?status=active"),
    )
    .await;
    assert_eq!(
        prevu["replacements"].as_array().map(Vec::len),
        Some(2),
        "le retour annonce ce qui s'arrête : {prevu}"
    );
    reussir(
        banc,
        &banc.directeur,
        "POST",
        &chemin,
        statut("active", version(banc, grace).await),
    )
    .await;
    assert!(cours_accessibles(banc, &scene.remplacant).await.is_empty());
    assert_eq!(cours_accessibles(banc, &ecole.enseignant).await.len(), 2);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remplacant_qui_s_en_va_rend_ses_cours_et_un_cours_repris_arrete_le_remplacement() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let (maths, francais) = (ecole.cours_a[0], ecole.cours_a[1]);
    scene.creer(&[maths, francais], (0, 30)).await;

    // Le cours est confié pour de bon à quelqu'un d'autre : le remplacement n'a plus d'objet.
    reussir(
        banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({ "class_subject_id": francais, "teacher_id": ecole.enseignant_b_id }),
    )
    .await;
    assert_eq!(cours_accessibles(banc, &scene.remplacant).await, [maths]);
    // Prévu pendant le remplacement, le changement se refuse : on l'arrête d'abord.
    refuser(
        banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({
            "class_subject_id": maths, "teacher_id": ecole.enseignant_b_id,
            "start_date": banc.jour(10).await,
        }),
        (StatusCode::CONFLICT, "REPLACEMENT_IN_PROGRESS"),
    )
    .await;

    // Un profil qui assure un remplacement ne se désactive pas.
    let profil = lire(
        banc,
        &banc.directeur,
        &format!("/teachers/{}", scene.remplacant_id),
    )
    .await;
    refuser(
        banc,
        &banc.directeur,
        "PUT",
        &format!("/teachers/{}", scene.remplacant_id),
        json!({ "teacher_type": "secondary", "status": "inactive", "version": profil["version"] }),
        (StatusCode::CONFLICT, "TEACHER_HAS_ASSIGNMENTS"),
    )
    .await;
    let joel = employe_de(banc, &scene.remplacant).await;
    let parti = reussir(
        banc,
        &banc.directeur,
        "POST",
        &format!("/employees/{joel}/status"),
        json!({
            "status": "terminated", "reason": "Démission", "version": version(banc, joel).await,
        }),
    )
    .await;
    assert_eq!(
        parti["effects"]["replacements"][0]["subject"]["name"],
        "Mathématiques"
    );
    assert_eq!(scene.etats("").await, []);
    let recus = scene.avis(&ecole.enseignant).await;
    assert!(
        recus
            .last()
            .is_some_and(|texte| texte.contains("Mathématiques, 1re Électronique A")),
        "la personne remplacée sait que le cours lui revient : {recus:?}"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_remplacant_deja_occupe_est_signale_sans_etre_refuse() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    // Grâce et Henri ont cours à la même heure, chacun dans une classe, le jour de dans trois
    // jours : Henri ne peut pas remplacer Grâce ce jour-là.
    let jour = banc.jour(3).await;
    sqlx::query(
        "WITH creneau AS (
             INSERT INTO time_slots (id, tenant_id, day_of_week, start_time, end_time, label,
                                     sequence)
             VALUES (gen_random_uuid(), $1, extract(isodow FROM $2::date), '08:00', '08:50',
                     'Première heure', 1)
             RETURNING id
         ), emplois AS (
             INSERT INTO timetables (id, tenant_id, academic_year_id, class_id, revision, status,
                                     published_at, created_by)
             SELECT gen_random_uuid(), $1, $3, c.classe, 1, 'published', now(), $4
             FROM unnest($5::uuid[]) AS c (classe)
             RETURNING id, class_id
         )
         INSERT INTO timetable_entries (id, tenant_id, timetable_id, class_subject_id, teacher_id,
                                        time_slot_id)
         SELECT gen_random_uuid(), $1, e.id, x.cours, x.enseignant, creneau.id
         FROM creneau, emplois e
         JOIN unnest($5::uuid[], $6::uuid[], $7::uuid[]) AS x (classe, cours, enseignant)
           ON x.classe = e.class_id",
    )
    .bind(banc.tenant)
    .bind(jour)
    .bind(ecole.annee)
    .bind(banc.directeur.user_id)
    .bind(vec![ecole.classe_a, ecole.classe_b])
    .bind(vec![ecole.cours_a[0], ecole.cours_b[0]])
    .bind(vec![ecole.enseignant_id, ecole.enseignant_b_id])
    .execute(&banc.admin)
    .await
    .expect("emplois du temps");
    let demande = async |decalage: i64| {
        let jour = banc.jour(decalage).await;
        json!({
            "substitute_id": ecole.enseignant_b_id, "courses": [ecole.cours_a[0]],
            "start_date": jour, "reason": "Formation",
        })
    };
    let conflit = reussir(banc, &banc.directeur, "POST", CHEMIN, demande(3).await).await;
    assert_eq!(conflit["warnings"][0]["code"], "TEACHER_BUSY", "{conflit}");
    let message = conflit["warnings"][0]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(
        message.contains("Ngoy Henri a déjà cours à la même heure"),
        "{message}"
    );
    // Le lendemain, il est libre.
    let libre = reussir(banc, &banc.directeur, "POST", CHEMIN, demande(4).await).await;
    assert_eq!(libre["warnings"], json!([]), "{libre}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_titulaire_d_une_classe_se_remplace_comme_un_cours() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let demande = async |classe: Uuid| {
        json!({
            "substitute_id": scene.remplacant_id, "homerooms": [classe],
            "start_date": banc.jour(0).await, "end_date": banc.jour(4).await,
            "reason": "Formation",
        })
    };
    // La classe A n'a pas de titulaire : personne à y remplacer.
    scene
        .refus(
            demande(ecole.classe_a).await,
            (StatusCode::CONFLICT, "NO_TEACHER_TO_REPLACE"),
        )
        .await;
    let cree = reussir(
        banc,
        &banc.directeur,
        "POST",
        CHEMIN,
        demande(ecole.classe_b).await,
    )
    .await;
    let ligne = &cree["items"][0];
    assert_eq!(ligne["replaced"]["display_name"], "Ngoy Henri");
    assert_eq!(
        (&ligne["subject"], &ligne["class_subject_id"]),
        (&Value::Null, &Value::Null)
    );
    scene
        .refus(
            demande(ecole.classe_b).await,
            (StatusCode::CONFLICT, "REPLACEMENT_OVERLAP"),
        )
        .await;

    // Comme un titulaire, il lit tous les cours de la classe ; la titularisation reste.
    let mut ouverts = cours_accessibles(banc, &scene.remplacant).await;
    ouverts.sort();
    let mut de_la_classe = ecole.cours_b.to_vec();
    de_la_classe.sort();
    assert_eq!(ouverts, de_la_classe);
    let vue = lire(
        banc,
        &banc.directeur,
        &format!("/assignments/overview?class_id={}", ecole.classe_b),
    )
    .await;
    let classe = &vue["items"][0];
    assert_eq!(classe["homeroom"]["teacher"]["display_name"], "Ngoy Henri");
    assert_eq!(
        classe["homeroom_replacements"][0]["substitute"]["display_name"],
        "Mwamba Joël"
    );
    let recus = scene.avis(&ecole.enseignant_b).await;
    assert!(
        recus[0].contains("titulaire de 1re Électronique B"),
        "{recus:?}"
    );

    // Arrêté, tout revient à Henri et se ferme pour Joël.
    reussir(
        banc,
        &banc.directeur,
        "POST",
        &format!("{CHEMIN}/{}/cancel", id(ligne)),
        json!({}),
    )
    .await;
    assert!(cours_accessibles(banc, &scene.remplacant).await.is_empty());
}

/// Entre ces deux fuseaux, il y a toujours au moins un jour d'écart.
#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn le_jour_qui_compte_est_celui_de_l_ecole() {
    let scene = scene().await;
    let banc = &scene.banc;
    let maths = scene.ecole.cours_a[0];
    let fuseau = async |nom: &str| {
        sqlx::query("UPDATE tenants SET timezone = $2 WHERE id = $1")
            .bind(banc.tenant)
            .bind(nom)
            .execute(&banc.admin)
            .await
            .expect("fuseau");
    };
    fuseau("Pacific/Kiritimati").await;
    banc.remplacer(
        (scene.ecole.classe_a, Some(maths)),
        scene.ecole.enseignant_id,
        scene.remplacant_id,
        (0, 0),
    )
    .await;
    assert_eq!(cours_accessibles(banc, &scene.remplacant).await, [maths]);
    fuseau("Pacific/Pago_Pago").await;
    assert!(
        cours_accessibles(banc, &scene.remplacant).await.is_empty(),
        "là-bas, c'est encore la veille"
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_cours_confie_pour_de_bon_n_est_pas_annonce_comme_rendu() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let maths = ecole.cours_a[0];
    // Un remplacement en cours et un autre à venir : les deux s'arrêtent avec l'affectation.
    scene.creer(&[maths], (0, 5)).await;
    scene.creer(&[maths], (10, 12)).await;
    let deja = scene.avis(&ecole.enseignant).await.len();
    reussir(
        banc,
        &banc.directeur,
        "POST",
        "/assignments/courses",
        json!({ "class_subject_id": maths, "teacher_id": scene.remplacant_id }),
    )
    .await;
    assert_eq!(scene.etats("").await, []);
    let recus = scene.avis(&ecole.enseignant).await.split_off(deja);
    assert_eq!(recus.len(), 1, "{recus:?}");
    assert!(recus[0].contains("ne vous est plus confié"), "{recus:?}");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn reembaucher_ne_retire_pas_le_remplacant_d_un_cours_qui_n_est_plus_a_elle() {
    let scene = scene().await;
    let (banc, ecole) = (&scene.banc, &scene.ecole);
    let maths = ecole.cours_a[0];
    scene.creer(&[maths], (0, 30)).await;
    let grace = employe_de(banc, &ecole.enseignant).await;
    let chemin = format!("/employees/{grace}/status");
    // Partie, elle perd ses cours ; les élèves gardent leur remplaçant.
    reussir(
        banc,
        &banc.directeur,
        "POST",
        &chemin,
        json!({
            "status": "terminated", "reason": "Démission", "version": version(banc, grace).await,
        }),
    )
    .await;
    assert_eq!(cours_accessibles(banc, &scene.remplacant).await, [maths]);
    let avant = scene.avis(&ecole.enseignant).await.len();
    let reprise = reussir(
        banc,
        &banc.directeur,
        "POST",
        &chemin,
        json!({ "status": "active", "version": version(banc, grace).await }),
    )
    .await;
    assert_eq!(reprise["effects"]["replacements"], json!([]), "{reprise}");
    assert_eq!(cours_accessibles(banc, &scene.remplacant).await, [maths]);
    // On ne lui dit pas que tout lui revient : rien n'est à elle.
    assert_eq!(scene.avis(&ecole.enseignant).await.len(), avant);
}
