//! Jeu d'essai : une école, des résultats par cours, une règle de décision.
//! Les notes ci-dessous n'existent que dans la base jetable des tests.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole, EleveTest};
use uuid::Uuid;

pub struct Jeu {
    pub banc: Banc,
    pub ecole: Ecole,
    pub travaux: Uuid,
    pub examen: Uuid,
    pub repechage: Uuid,
}

/// Notes d'un cours sur un semestre : TJ1 /10, TJ2 /10, examen /20.
pub type Notes = [Option<&'static str>; 3];

/// Notes complètes ; le total sur 40 est leur somme.
pub const fn notes(tj1: &'static str, tj2: &'static str, examen: &'static str) -> Notes {
    [Some(tj1), Some(tj2), Some(examen)]
}

impl Jeu {
    pub async fn nouveau() -> Self {
        let banc = Banc::nouveau(module_reportcard::routes()).await;
        let ecole = banc.ecole().await;
        let jeu = Self {
            travaux: Uuid::now_v7(),
            examen: Uuid::now_v7(),
            repechage: Uuid::now_v7(),
            banc,
            ecole,
        };
        for (id, code, nom, genre, rang) in [
            (jeu.travaux, "TJ", "Travaux journaliers", "continuous", 1),
            (jeu.examen, "EX", "Examen", "exam", 2),
            (jeu.repechage, "REP", "Repêchage", "remedial", 3),
        ] {
            sqlx::query(
                "INSERT INTO evaluation_categories
                     (id, tenant_id, academic_year_id, code, name, kind, sequence)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(id)
            .bind(jeu.banc.tenant)
            .bind(jeu.ecole.annee)
            .bind(code)
            .bind(nom)
            .bind(genre)
            .bind(rang)
            .execute(&jeu.banc.admin)
            .await
            .expect("catégorie");
        }
        jeu
    }

    /// Classe A : quatre élèves, trois cours, premier semestre complet.
    /// Kabila et Mbuyi sont ex æquo à 75 %.
    pub async fn complet() -> Self {
        let jeu = Self::nouveau().await;
        let [math, francais, info] = jeu.ecole.cours_a;
        for (eleve, par_cours) in [
            // 30/40, 30/40, 30/40.
            (
                0,
                [
                    notes("8", "7", "15"),
                    notes("8", "7", "15"),
                    notes("7", "8", "15"),
                ],
            ),
            (
                1,
                [
                    notes("7", "7", "16"),
                    notes("10", "5", "15"),
                    notes("8", "6", "16"),
                ],
            ),
            // 28/40, 12/40, 35/40.
            (
                2,
                [
                    notes("8", "7", "13"),
                    notes("3", "4", "5"),
                    notes("9", "9", "17"),
                ],
            ),
            // 10/40, 13/40, 11/40.
            (
                3,
                [
                    notes("2", "3", "5"),
                    notes("3", "4", "6"),
                    notes("2", "2", "7"),
                ],
            ),
        ] {
            let eleve = &jeu.ecole.eleves_a[eleve];
            for (cours, notes) in [math, francais, info].into_iter().zip(par_cours) {
                jeu.resultat(eleve, cours, 0, notes).await;
            }
        }
        jeu.cloturer(0).await;
        jeu.regle_de_decision(json!({})).await;
        jeu
    }

    /// Remplace le résultat d'un élève dans un cours, comme le ferait le module
    /// Évaluations.
    pub async fn resultat(&self, eleve: &EleveTest, cours: Uuid, semestre: usize, notes: Notes) {
        self.resultat_avec(eleve, cours, semestre, notes, None)
            .await;
    }

    pub async fn resultat_avec(
        &self,
        eleve: &EleveTest,
        cours: Uuid,
        semestre: usize,
        notes: Notes,
        repechage: Option<&str>,
    ) {
        let periodes = [
            Some(self.ecole.periodes[semestre * 2]),
            Some(self.ecole.periodes[semestre * 2 + 1]),
            None,
        ];
        let mut categories: Vec<Value> = (0..3)
            .map(|rang| {
                let examen = rang == 2;
                json!({
                    "category_id": if examen { self.examen } else { self.travaux },
                    "code": if examen { "EX" } else { "TJ" },
                    "name": if examen { "Examen" } else { "Travaux journaliers" },
                    "kind": if examen { "exam" } else { "continuous" },
                    "period_id": periodes[rang],
                    "score": notes[rang],
                    "max_score": if examen { "20" } else { "10" },
                    "counted": notes[rang].is_some() && !(examen && repechage.is_some()),
                    "evaluation_count": 1,
                    "missing": u32::from(notes[rang].is_none()),
                    "absences": 0,
                })
            })
            .collect();
        if let Some(note) = repechage {
            categories.push(json!({
                "category_id": self.repechage, "code": "REP", "name": "Repêchage",
                "kind": "remedial", "period_id": null, "score": note, "max_score": "20",
                "counted": true, "evaluation_count": 1, "missing": 0, "absences": 0,
            }));
        }
        sqlx::query(
            "INSERT INTO subject_results
                 (id, tenant_id, enrollment_id, class_subject_id, period_id, category_totals, total,
                  max_total, percentage, coefficient, weighted_points, weighted_max, missing_marks)
             SELECT gen_random_uuid(), $1, $2, $3, $4, $5, n.total, n.maximum,
                    n.total * 100 / n.maximum, k.coefficient, n.total * k.coefficient,
                    n.maximum * k.coefficient, n.manquantes
             FROM (SELECT sum((c ->> 'score')::numeric) FILTER (WHERE (c ->> 'counted')::boolean)
                              AS total,
                          sum((c ->> 'max_score')::numeric) FILTER (WHERE (c ->> 'counted')::boolean)
                              AS maximum,
                          sum((c ->> 'missing')::integer) AS manquantes
                   FROM jsonb_array_elements($5) c) n,
                  (SELECT coalesce(cs.coefficient_override, o.coefficient) AS coefficient
                   FROM class_subjects cs
                   JOIN subject_offerings o
                     ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
                   WHERE cs.id = $3) k
             ON CONFLICT ON CONSTRAINT subject_results_unique DO UPDATE
             SET category_totals = excluded.category_totals, total = excluded.total,
                 max_total = excluded.max_total, percentage = excluded.percentage,
                 coefficient = excluded.coefficient, weighted_points = excluded.weighted_points,
                 weighted_max = excluded.weighted_max, missing_marks = excluded.missing_marks, computed_at = now()",
        )
        .bind(self.banc.tenant)
        .bind(eleve.inscription)
        .bind(cours)
        .bind(self.ecole.semestres[semestre])
        .bind(Value::Array(categories))
        .execute(&self.banc.admin)
        .await
        .expect("résultat");
    }

    /// Change le contenu d'un bulletin publié directement en base, protections contournées
    /// par le propriétaire. Un seul : les autres essais partagent la table.
    pub async fn alterer(&self, id: &Value) {
        let mut tx = self.banc.admin.begin().await.expect("transaction");
        sqlx::query("ALTER TABLE report_cards DISABLE TRIGGER report_cards_immuables")
            .execute(&mut *tx)
            .await
            .expect("déclencheur");
        sqlx::query(
            "UPDATE report_cards
             SET snapshot = jsonb_set(snapshot, '{result,percentage}', '\"99\"')
             WHERE id = $1::uuid",
        )
        .bind(id.as_str())
        .execute(&mut *tx)
        .await
        .expect("altération");
        sqlx::query("ALTER TABLE report_cards ENABLE TRIGGER report_cards_immuables")
            .execute(&mut *tx)
            .await
            .expect("déclencheur");
        tx.commit().await.expect("validation");
    }

    /// Douze cours de plus dans la classe A : quinze, comme dans une vraie classe.
    pub async fn douze_cours_de_plus(&self) {
        sqlx::query(
            "WITH matieres AS (
                 INSERT INTO subjects (id, tenant_id, code, name)
                 SELECT gen_random_uuid(), $1, 'M' || n, 'Matière ' || n
                 FROM generate_series(1, 12) n RETURNING id),
             offres AS (
                 INSERT INTO subject_offerings
                     (id, tenant_id, academic_year_id, grade_id, section_id, subject_id,
                      coefficient)
                 SELECT gen_random_uuid(), $1, $2, $3, $4, id, 2 FROM matieres RETURNING id)
             INSERT INTO class_subjects (id, tenant_id, class_id, subject_offering_id)
             SELECT gen_random_uuid(), $1, $5, id FROM offres",
        )
        .bind(self.banc.tenant)
        .bind(self.ecole.annee)
        .bind(self.ecole.grade)
        .bind(self.ecole.section)
        .bind(self.ecole.classe_a)
        .execute(&self.banc.admin)
        .await
        .expect("cours");
    }

    pub async fn cloturer(&self, semestre: usize) {
        self.statut_periode(semestre, "closed").await;
    }

    pub async fn statut_periode(&self, semestre: usize, statut: &str) {
        sqlx::query(
            "UPDATE academic_periods SET status = $3
             WHERE tenant_id = $1 AND (id = $2 OR parent_period_id = $2)",
        )
        .bind(self.banc.tenant)
        .bind(self.ecole.semestres[semestre])
        .bind(statut)
        .execute(&self.banc.admin)
        .await
        .expect("période");
    }

    pub async fn regle_de_decision(&self, conditions: Value) {
        sqlx::query(
            "INSERT INTO decision_rules
                 (id, tenant_id, academic_year_id, name, pass_percentage, conditions,
                  decision_labels)
             VALUES (gen_random_uuid(), $1, $2, 'Règle d''essai', 55, $3, $4)",
        )
        .bind(self.banc.tenant)
        .bind(self.ecole.annee)
        .bind(conditions)
        .bind(json!({
            "passed": "Satisfaisant", "failed": "Insuffisant", "conditional": "À surveiller",
        }))
        .execute(&self.banc.admin)
        .await
        .expect("règle de décision");
    }

    pub async fn appeler(
        &self,
        methode: &str,
        chemin: &str,
        compte: &Compte,
        corps: Option<Value>,
    ) -> (StatusCode, Value) {
        let chemin = format!("/api/v1/report-cards{chemin}");
        self.banc.appeler(methode, &chemin, compte, corps).await
    }

    /// Appel du directeur, dont la réussite est exigée.
    pub async fn reussir(&self, methode: &str, chemin: &str, corps: Option<Value>) -> Value {
        let (statut, reponse) = self
            .appeler(methode, chemin, &self.banc.directeur, corps)
            .await;
        assert!(
            statut.is_success(),
            "{methode} {chemin} : {statut} {reponse}"
        );
        reponse
    }

    /// Appel du directeur, dont le refus est exigé avec ce statut et ce code.
    pub async fn refuser(
        &self,
        methode: &str,
        chemin: &str,
        corps: Option<Value>,
        (statut, code): (u16, &str),
    ) -> Value {
        let (obtenu, reponse) = self
            .appeler(methode, chemin, &self.banc.directeur, corps)
            .await;
        assert_eq!(
            (obtenu.as_u16(), &reponse["code"]),
            (statut, &json!(code)),
            "{reponse}"
        );
        reponse
    }

    pub fn semestre(&self) -> Value {
        json!({ "class_id": self.ecole.classe_a, "period_id": self.ecole.semestres[0] })
    }

    /// Paramètres de requête de la classe A au premier semestre.
    pub fn cible(&self) -> String {
        format!(
            "?class_id={}&period_id={}",
            self.ecole.classe_a, self.ecole.semestres[0]
        )
    }

    pub async fn generer(&self) -> Value {
        self.reussir("POST", "/generate", Some(self.semestre()))
            .await
    }

    /// Bulletins de la classe A au premier semestre, par ordre alphabétique :
    /// Ilunga, Kabila, Mbuyi, Tshibangu.
    pub async fn bulletins(&self) -> Vec<Value> {
        let liste = self.reussir("GET", &self.cible(), None).await;
        liste["items"].as_array().expect("liste").clone()
    }

    pub async fn ids(&self) -> Vec<Value> {
        self.bulletins()
            .await
            .iter()
            .map(|bulletin| bulletin["id"].clone())
            .collect()
    }

    pub async fn publier(&self, ids: &[Value]) -> Value {
        self.reussir("POST", "/review", Some(json!({ "ids": ids })))
            .await;
        self.reussir("POST", "/publish", Some(json!({ "ids": ids })))
            .await
    }

    /// Génère, relit et publie toute la classe A ; rend les identifiants.
    pub async fn tout_publier(&self) -> Vec<Value> {
        self.generer().await;
        let ids = self.ids().await;
        self.publier(&ids).await;
        ids
    }
}

pub fn chemin(id: &Value) -> String {
    format!("/{}", id.as_str().expect("identifiant"))
}
