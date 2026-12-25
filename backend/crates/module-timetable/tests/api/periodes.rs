//! Emploi du temps d'une période : l'année, puis une autre grille pour un
//! semestre ou l'une de ses périodes (US-09-02).

use axum::http::StatusCode;
use chrono::NaiveDate;
use kernel::TenantId;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::outils::{BASE, Essai, uuid};

fn nombre(liste: &Value) -> usize {
    liste.as_array().map_or(0, Vec::len)
}

impl Essai {
    /// Place l'année autour d'aujourd'hui : le premier semestre et sa seconde
    /// période sont en cours, le second semestre commence dans un mois.
    async fn aujourd_hui_au_premier_semestre(&self) {
        let ecole = &self.ecole;
        self.executer(
            "UPDATE academic_years SET start_date = current_date - 60, end_date = current_date + 90
             WHERE tenant_id = $1",
            &[],
        )
        .await;
        let mut ids = ecole.semestres.to_vec();
        ids.extend(ecole.periodes);
        self.executer(
            "UPDATE academic_periods p
             SET start_date = current_date + d.debut, end_date = current_date + d.fin
             FROM (VALUES ($2::uuid, -60, 30), ($3, 31, 90), ($4, -60, -10), ($5, -9, 30),
                          ($6, 31, 60), ($7, 61, 90)) AS d (id, debut, fin)
             WHERE p.tenant_id = $1 AND p.id = d.id",
            &ids,
        )
        .await;
    }

    async fn placer_pour(
        &self,
        classe: Uuid,
        periode: Option<Uuid>,
        creneau: Uuid,
        cours: Uuid,
    ) -> (StatusCode, Value) {
        self.appel(
            "PUT",
            &format!("/classes/{classe}/entries"),
            &self.banc.directeur,
            Some(json!({
                "slot_id": creneau, "class_subject_id": cours, "period_id": periode,
            })),
        )
        .await
    }

    async fn poser_pour(
        &self,
        classe: Uuid,
        periode: Option<Uuid>,
        creneau: Uuid,
        cours: Uuid,
    ) -> Value {
        let (statut, vue) = self.placer_pour(classe, periode, creneau, cours).await;
        assert_eq!(statut, StatusCode::OK, "{vue}");
        vue
    }

    async fn publier_pour(&self, classe: Uuid, periode: Uuid) -> Value {
        self.reussir(
            "POST",
            &format!("/classes/{classe}/publish?period_id={periode}"),
            None,
        )
        .await
    }

    async fn copier(&self, classe: Uuid, periode: Uuid) -> (StatusCode, Value) {
        self.appel(
            "POST",
            &format!("/classes/{classe}/draft"),
            &self.banc.directeur,
            Some(json!({ "period_id": periode })),
        )
        .await
    }

    /// Révision en vigueur d'une classe un jour donné, d'après la base.
    async fn en_vigueur(&self, classe: Uuid, jour: &str) -> Option<i32> {
        sqlx::query_scalar(
            "SELECT revision FROM timetables
             WHERE class_id = $2 AND id IN (SELECT timetable_id FROM emplois_en_vigueur($1, $3))",
        )
        .bind(self.banc.tenant)
        .bind(classe)
        .bind(jour.parse::<NaiveDate>().expect("date"))
        .fetch_optional(&self.banc.admin)
        .await
        .expect("emploi du temps en vigueur")
    }
}

/// Heure de début et matière de chaque cours.
fn cours(vue: &Value) -> Vec<(String, String)> {
    let texte = |valeur: &Value| valeur.as_str().unwrap_or_default().to_string();
    vue["entries"]
        .as_array()
        .expect("cours")
        .iter()
        .map(|c| (texte(&c["start_time"]), texte(&c["subject"]["name"])))
        .collect()
}

fn paire(heure: &str, matiere: &str) -> (String, String) {
    (heure.to_string(), matiere.to_string())
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn un_semestre_part_d_une_copie_de_l_annee_puis_vit_sa_vie() {
    let essai = Essai::nouveau().await;
    essai.aujourd_hui_au_premier_semestre().await;
    let ecole = &essai.ecole;
    let (classe, second) = (ecole.classe_a, ecole.semestres[1]);
    let creneaux = essai.horaire().await;

    // Rien à copier tant que l'année n'a pas son emploi du temps publié.
    let (statut, refus) = essai.copier(classe, second).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("NOTHING_TO_COPY"))
    );
    essai
        .pose(classe, creneaux[0], ecole.cours_a[0], None)
        .await;
    let annee = essai.publier(classe).await;
    assert_eq!(annee["period"], Value::Null);

    let (statut, copie) = essai.copier(classe, second).await;
    assert_eq!(statut, StatusCode::CREATED, "{copie}");
    assert_eq!(
        (&copie["status"], &copie["revision"]),
        (&json!("draft"), &json!(2))
    );
    assert_eq!(uuid(&copie["period"]["id"]), second);
    assert_eq!(copie["period"]["name"], "Semestre 2");
    assert!(copie["period"]["start_date"].is_string());
    assert_eq!(cours(&copie), [paire("08:00", "Mathématiques")]);
    // Une seconde copie n'écrase pas le travail commencé.
    let (statut, refus) = essai.copier(classe, second).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("DRAFT_EXISTS"))
    );

    essai
        .poser_pour(classe, Some(second), creneaux[1], ecole.cours_a[1])
        .await;
    let bilan = essai
        .reussir(
            "GET",
            &format!("/classes/{classe}/review?period_id={second}"),
            None,
        )
        .await;
    // Comparé à la grille que la classe suivait : un seul cours s'ajoute.
    assert_eq!(
        (
            &bilan["ready"],
            &bilan["published"],
            &bilan["followed"]["revision"]
        ),
        (&json!(true), &Value::Null, &json!(1))
    );
    assert_eq!(nombre(&bilan["changes"]["added"]), 1);
    let publiee = essai.publier_pour(classe, second).await;
    assert_eq!(
        (&publiee["status"], &publiee["period"]["name"]),
        (&json!("published"), &json!("Semestre 2"))
    );
    let (_, corps) = &essai.notifications(&ecole.parent).await[1];
    assert!(
        corps.contains("Semestre 2 (du ") && corps.ends_with("a été modifié."),
        "{corps}"
    );
    let (statut, refus) = essai.copier(classe, second).await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("TIMETABLE_EXISTS"))
    );

    // Celui de l'année reste publié, et en vigueur jusqu'au second semestre.
    let lire = async |periode: &str| {
        essai
            .reussir("GET", &format!("/classes/{classe}{periode}"), None)
            .await
    };
    let actuelle = lire("").await;
    assert_eq!(
        (&actuelle["period"], &actuelle["revision"]),
        (&Value::Null, &json!(1))
    );
    assert_eq!(
        lire("?period_id=year").await["entries"],
        actuelle["entries"]
    );
    let future = lire(&format!("?period_id={second}")).await;
    assert_eq!(
        cours(&future),
        [paire("08:00", "Mathématiques"), paire("08:50", "Français")]
    );
    // Une période suit son semestre, à défaut l'année.
    let etat = |periode: Option<Uuid>| {
        let grille = actuelle["grids"]
            .as_array()
            .expect("grilles")
            .iter()
            .find(|g| g["period"]["id"].as_str().map(|id| id.parse().ok()) == periode.map(Some))
            .expect("grille")
            .clone();
        (
            grille["published"] == true,
            grille["in_force"] == true,
            grille["follows"].as_str().map(str::to_string),
        )
    };
    assert_eq!(etat(None), (true, true, None));
    assert_eq!(etat(Some(second)), (true, false, None));
    assert_eq!(
        etat(Some(ecole.periodes[2])),
        (false, false, Some("parent".to_string()))
    );
    assert_eq!(
        etat(Some(ecole.periodes[0])),
        (false, false, Some("year".to_string()))
    );

    // Republier un semestre archive sa version, jamais celle de l'année.
    essai
        .poser_pour(classe, Some(second), creneaux[2], ecole.cours_a[2])
        .await;
    essai.publier_pour(classe, second).await;
    let versions = essai
        .reussir("GET", &format!("/classes/{classe}/history"), None)
        .await;
    let etats: Vec<(&Value, &Value, &Value)> = versions["items"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| (&v["revision"], &v["status"], &v["period"]["name"]))
        .collect();
    assert_eq!(
        etats,
        [
            (&json!(3), &json!("published"), &json!("Semestre 2")),
            (&json!(2), &json!("archived"), &json!("Semestre 2")),
            (&json!(1), &json!("published"), &Value::Null),
        ]
    );
    let archive = lire("?revision=2").await;
    assert_eq!(archive["period"]["name"], "Semestre 2");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn la_grille_la_plus_precise_est_en_vigueur_a_ses_dates() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let classe = ecole.classe_a;
    let creneaux = essai.horaire().await;
    essai
        .pose(classe, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai.publier(classe).await;
    for periode in [ecole.semestres[1], ecole.periodes[2]] {
        essai
            .poser_pour(classe, Some(periode), creneaux[1], ecole.cours_a[1])
            .await;
        essai.publier_pour(classe, periode).await;
    }
    // Révision 1 : l'année ; 2 : le second semestre ; 3 : sa première période.
    for (jour, revision) in [
        ("2026-08-15", 1),
        ("2026-09-07", 1),
        ("2027-01-30", 1),
        // Le dimanche entre deux semestres n'appartient à aucun.
        ("2027-01-31", 1),
        ("2027-02-01", 3),
        ("2027-04-10", 3),
        ("2027-04-11", 2),
        ("2027-07-02", 2),
        ("2027-08-15", 2),
    ] {
        assert_eq!(
            essai.en_vigueur(classe, jour).await,
            Some(revision),
            "{jour}"
        );
    }
    // Un brouillon n'est jamais en vigueur.
    assert_eq!(essai.en_vigueur(ecole.classe_b, "2026-10-01").await, None);

    // La fonction n'ouvre rien à une autre école, même en citant celle-ci.
    let (autre, _) = essai.banc.autre_etablissement().await;
    let mut tx = essai
        .banc
        .etat
        .tenant_db
        .begin(TenantId::from_uuid(autre), None)
        .await
        .expect("transaction de l'autre école");
    let vues: i64 = sqlx::query_scalar("SELECT count(*) FROM emplois_en_vigueur($1, '2026-10-01')")
        .bind(essai.banc.tenant)
        .fetch_one(&mut *tx)
        .await
        .expect("lecture isolée");
    assert_eq!(vues, 0);
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn enseignants_salles_et_eleves_voient_la_grille_en_vigueur() {
    let essai = Essai::nouveau().await;
    essai.aujourd_hui_au_premier_semestre().await;
    let ecole = &essai.ecole;
    let classe = ecole.classe_a;
    let creneaux = essai.horaire().await;
    let salle = essai.salle("S1").await;
    // L'année à 8 h, le semestre en cours à 8 h 50, le prochain à 10 h.
    for (periode, creneau) in [
        (None, creneaux[0]),
        (Some(ecole.semestres[0]), creneaux[1]),
        (Some(ecole.semestres[1]), creneaux[2]),
    ] {
        let vue = essai
            .reussir(
                "PUT",
                &format!("/classes/{classe}/entries"),
                Some(json!({
                    "slot_id": creneau, "class_subject_id": ecole.cours_a[0], "room_id": salle,
                    "period_id": periode,
                })),
            )
            .await;
        assert_eq!(nombre(&vue["entries"]), 1);
        match periode {
            Some(periode) => essai.publier_pour(classe, periode).await,
            None => essai.publier(classe).await,
        };
    }
    let attendus = [paire("08:50", "Mathématiques")];
    for (compte, chemin) in [
        (&ecole.enseignant, "/me".to_string()),
        (&ecole.eleve, "/me".to_string()),
        (&ecole.parent, format!("/classes/{classe}")),
        (&essai.banc.directeur, format!("/classes/{classe}")),
        (
            &essai.banc.directeur,
            format!("/teachers/{}", ecole.enseignant_id),
        ),
        (&essai.banc.directeur, format!("/rooms/{salle}/week")),
    ] {
        let (statut, vue) = essai.appel("GET", &chemin, compte, None).await;
        assert_eq!(statut, StatusCode::OK, "{vue}");
        assert_eq!(cours(&vue), attendus, "{chemin}");
    }
    // Une famille lit la grille d'un semestre publié, sans rien de la gestion.
    let (_, vue) = essai
        .appel("GET", &format!("/classes/{classe}"), &ecole.parent, None)
        .await;
    assert_eq!(vue["period"]["name"], "Semestre 1");
    assert!(vue.get("grids").is_none(), "{vue}");
    let salles = essai.reussir("GET", "/rooms", None).await;
    assert_eq!(salles["items"][0]["planned_sessions"], 1);
    // Une classe, une ligne, une charge : les grilles ne s'additionnent pas.
    let ensemble = essai.reussir("GET", "/overview", None).await;
    assert_eq!(nombre(&ensemble["classes"]), 2);
    let suivie = &ensemble["classes"][0];
    assert_eq!(
        (
            &suivie["published"]["period_name"],
            &suivie["planned_hours"]
        ),
        (&json!("Semestre 1"), &json!("1"))
    );
    assert_eq!(ensemble["teachers"][0]["planned_hours"], "1");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_grilles_ne_se_genent_que_si_elles_ont_un_jour_commun() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let (a, b) = (ecole.classe_a, ecole.classe_b);
    let [premier, second] = ecole.semestres;
    let creneaux = essai.horaire().await;
    essai.affecter(ecole.cours_b[0], ecole.enseignant_id).await;
    essai.pose(a, creneaux[0], ecole.cours_a[0], None).await;
    essai.publier(a).await;

    // L'année de la classe A et le second semestre de la classe B.
    let (statut, refus) = essai
        .placer_pour(b, Some(second), creneaux[0], ecole.cours_b[0])
        .await;
    assert_eq!(
        (statut, &refus["code"]),
        (StatusCode::CONFLICT, &json!("TIMETABLE_CONFLICT"))
    );
    assert_eq!(
        refus["message"],
        "Kalala Grâce a déjà cours en 1re Électronique A (Mathématiques), lundi de 08:00 à \
         08:50, grille de l'année."
    );
    let options = async |periode: Uuid| {
        let options = essai
            .reussir(
                "GET",
                &format!(
                    "/classes/{b}/options?slot_id={}&period_id={periode}",
                    creneaux[0]
                ),
                None,
            )
            .await;
        options["courses"]
            .as_array()
            .expect("cours")
            .iter()
            .find(|c| c["subject"]["name"] == "Mathématiques")
            .expect("Mathématiques")["available"]
            .clone()
    };
    assert_eq!(options(second).await, false);

    // La classe A change de grille au second semestre : l'heure se libère, pour
    // ce semestre seulement.
    essai
        .poser_pour(a, Some(second), creneaux[1], ecole.cours_a[0])
        .await;
    essai.publier_pour(a, second).await;
    assert_eq!(options(second).await, true);
    assert_eq!(options(premier).await, false);
    essai
        .poser_pour(b, Some(second), creneaux[0], ecole.cours_b[0])
        .await;
    essai.publier_pour(b, second).await;
    for periode in [None, Some(premier), Some(ecole.periodes[0])] {
        let (statut, _) = essai
            .placer_pour(b, periode, creneaux[0], ecole.cours_b[0])
            .await;
        assert_eq!(statut, StatusCode::CONFLICT, "{periode:?}");
    }
    // Deux semestres sans jour commun ; même semestre, le conflit revient.
    essai
        .poser_pour(b, Some(premier), creneaux[1], ecole.cours_b[0])
        .await;
    let (statut, refus) = essai
        .placer_pour(b, Some(second), creneaux[1], ecole.cours_b[0])
        .await;
    assert_eq!(statut, StatusCode::CONFLICT);
    assert_eq!(
        refus["data"]["conflicts"][0]["with"]["period"]["name"],
        "Semestre 2"
    );
    // Dans les deux grilles d'une même classe, un cours garde son heure.
    let bilan = essai
        .reussir(
            "GET",
            &format!("/classes/{b}?status=draft&period_id={premier}"),
            None,
        )
        .await;
    assert_eq!(bilan["conflicts"], json!([]));
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_cloturee_garde_son_emploi_du_temps() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let (classe, premier) = (ecole.classe_a, ecole.semestres[0]);
    let creneaux = essai.horaire().await;
    essai
        .pose(classe, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai.publier(classe).await;
    let (statut, _) = essai.copier(classe, premier).await;
    assert_eq!(statut, StatusCode::CREATED);
    let publiee = essai.publier_pour(classe, premier).await;
    essai
        .poser_pour(classe, Some(premier), creneaux[1], ecole.cours_a[1])
        .await;
    essai
        .executer(
            "UPDATE academic_periods SET status = 'closed' WHERE tenant_id = $1 AND id = $2",
            &[premier],
        )
        .await;

    let entree = publiee["entries"][0]["id"].as_str().expect("id");
    for (methode, chemin, corps) in [
        (
            "PUT",
            format!("/classes/{classe}/entries"),
            Some(json!({
                "slot_id": creneaux[2], "class_subject_id": ecole.cours_a[0],
                "period_id": premier,
            })),
        ),
        ("DELETE", format!("/entries/{entree}"), None),
        (
            "DELETE",
            format!("/classes/{classe}/draft?period_id={premier}"),
            None,
        ),
        (
            "POST",
            format!("/classes/{classe}/draft"),
            Some(json!({ "period_id": premier })),
        ),
        (
            "POST",
            format!("/classes/{classe}/publish?period_id={premier}"),
            None,
        ),
    ] {
        let refus = essai
            .refuser(
                methode,
                &chemin,
                corps,
                StatusCode::CONFLICT,
                "PERIOD_CLOSED",
            )
            .await;
        assert!(
            refus["message"]
                .as_str()
                .is_some_and(|m| m.contains("« Semestre 1 » est clôturée")),
            "{refus}"
        );
    }
    let vue = essai
        .reussir(
            "GET",
            &format!("/classes/{classe}?period_id={premier}"),
            None,
        )
        .await;
    assert_eq!(
        (&vue["editable"], nombre(&vue["entries"])),
        (&json!(false), 1)
    );
    // Le reste de l'année se modifie toujours.
    essai
        .pose(classe, creneaux[2], ecole.cours_a[1], None)
        .await;

    // Déplacer un créneau ne réécrit pas les heures d'une période close.
    essai
        .reussir(
            "PUT",
            &format!("/slots/{}", creneaux[0]),
            Some(json!({
                "education_level_id": null, "day_of_week": 1, "start_time": "07:30",
                "end_time": "08:20", "label": "1re heure", "version": 1,
            })),
        )
        .await;
    let close = essai
        .reussir(
            "GET",
            &format!("/classes/{classe}?period_id={premier}"),
            None,
        )
        .await;
    assert_eq!(close["entries"][0]["start_time"], "08:00");
    let annee = essai
        .reussir("GET", &format!("/classes/{classe}?period_id=year"), None)
        .await;
    assert_eq!(annee["entries"][0]["start_time"], "07:30");
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_close_avant_sa_fin_occupe_encore_ses_enseignants() {
    let essai = Essai::nouveau().await;
    essai.aujourd_hui_au_premier_semestre().await;
    let ecole = &essai.ecole;
    let (a, b, premier) = (ecole.classe_a, ecole.classe_b, ecole.semestres[0]);
    let creneaux = essai.horaire().await;
    essai.affecter(ecole.cours_b[0], ecole.enseignant_id).await;
    essai
        .poser_pour(a, Some(premier), creneaux[0], ecole.cours_a[0])
        .await;
    essai.publier_pour(a, premier).await;
    // Close pour les bulletins, un mois avant son dernier jour de cours.
    essai
        .executer(
            "UPDATE academic_periods SET status = 'closed' WHERE tenant_id = $1 AND id = $2",
            &[premier],
        )
        .await;
    let (statut, refus) = essai
        .placer_pour(b, None, creneaux[0], ecole.cours_b[0])
        .await;
    assert_eq!(statut, StatusCode::CONFLICT, "{refus}");
    // Finie, elle ne bloque plus la suite de l'année.
    essai
        .executer(
            "UPDATE academic_periods SET end_date = current_date - 2
             WHERE tenant_id = $1 AND id = $2",
            &[premier],
        )
        .await;
    essai
        .poser_pour(b, None, creneaux[0], ecole.cours_b[0])
        .await;
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn une_periode_d_une_autre_annee_est_introuvable_et_refusee_par_la_base() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    let (annee, periode) = (Uuid::now_v7(), Uuid::now_v7());
    essai
        .executer(
            "INSERT INTO academic_years (tenant_id, id, name, start_date, end_date, status)
             VALUES ($1, $2, '2027-2028', DATE '2027-09-06', DATE '2028-07-01', 'planned')",
            &[annee],
        )
        .await;
    essai
        .executer(
            "INSERT INTO academic_periods (tenant_id, id, academic_year_id, name, sequence,
                                           period_type, start_date, end_date)
             VALUES ($1, $2, $3, 'Semestre 1', 1, 'semester', DATE '2027-09-06',
                     DATE '2028-01-29')",
            &[periode, annee],
        )
        .await;
    for inconnue in [periode, Uuid::now_v7()] {
        let (statut, _) = essai
            .placer_pour(
                ecole.classe_a,
                Some(inconnue),
                creneaux[0],
                ecole.cours_a[0],
            )
            .await;
        assert_eq!(statut, StatusCode::NOT_FOUND);
        for chemin in [
            format!("/classes/{}?period_id={inconnue}", ecole.classe_a),
            format!(
                "/classes/{}?status=draft&period_id={inconnue}",
                ecole.classe_a
            ),
            format!("/classes/{}/review?period_id={inconnue}", ecole.classe_a),
        ] {
            let (statut, _) = essai
                .appel("GET", &chemin, &essai.banc.directeur, None)
                .await;
            assert_eq!(statut, StatusCode::NOT_FOUND, "{chemin}");
        }
    }
    let ecriture = sqlx::query(
        "INSERT INTO timetables
             (id, tenant_id, academic_year_id, class_id, academic_period_id, created_by)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, $5)",
    )
    .bind(essai.banc.tenant)
    .bind(ecole.annee)
    .bind(ecole.classe_a)
    .bind(periode)
    .bind(essai.banc.directeur.user_id)
    .execute(&essai.banc.admin)
    .await
    .expect_err("la période est d'une autre année");
    assert_eq!(
        ecriture.as_database_error().and_then(|e| e.constraint()),
        Some("timetables_period_fk")
    );
}

#[tokio::test]
#[ignore = "PostgreSQL requis"]
async fn deux_copies_simultanees_n_ouvrent_qu_un_brouillon() {
    let essai = Essai::nouveau().await;
    let ecole = &essai.ecole;
    let creneaux = essai.horaire().await;
    essai
        .pose(ecole.classe_a, creneaux[0], ecole.cours_a[0], None)
        .await;
    essai.publier(ecole.classe_a).await;
    let chemin = format!("{BASE}/classes/{}/draft", ecole.classe_a);
    let corps = || Some(json!({ "period_id": ecole.semestres[1] }));
    let ((premier, _), (second, refus)) = tokio::join!(
        essai
            .banc
            .appeler("POST", &chemin, &essai.banc.directeur, corps()),
        essai
            .banc
            .appeler("POST", &chemin, &essai.banc.directeur, corps()),
    );
    let mut statuts = [premier, second];
    statuts.sort();
    assert_eq!(
        statuts,
        [StatusCode::CREATED, StatusCode::CONFLICT],
        "{refus}"
    );
    let brouillons = essai
        .compter("SELECT count(*) FROM timetables WHERE tenant_id = $1 AND status = 'draft'")
        .await;
    assert_eq!(brouillons, 1);
}
