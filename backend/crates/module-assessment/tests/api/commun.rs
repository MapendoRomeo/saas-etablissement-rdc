//! Outils des tests : un établissement dont la notation est configurée par
//! l'API, comme le ferait la direction.

use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use socle::synchro::Mutation;
use socle::{Acteur, AppState, Corps, Resultat};
use uuid::Uuid;

pub const BASE: &str = "/api/v1/assessment";

pub struct Contexte {
    pub banc: Banc,
    pub ecole: Ecole,
    /// Travaux journaliers, examen et repêchage.
    pub categories: [Uuid; 3],
    pub bareme: Uuid,
}

/// Applique des mutations dans une seule transaction, comme `module-sync`.
async fn pousser(
    acteur: Acteur,
    axum::extract::State(etat): axum::extract::State<AppState>,
    Corps(mutations): Corps<Vec<Mutation>>,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let mut resultats = Vec::new();
    for mutation in &mutations {
        resultats.push(module_assessment::appliquer_mutation(&mut op, mutation).await?);
    }
    op.valider().await?;
    Ok(Json(json!({ "results": resultats })).into_response())
}

pub fn routes() -> Router<AppState> {
    module_assessment::routes().route("/api/v1/essai/mutations", post(pousser))
}

pub fn identifiant(corps: &Value, champ: &str) -> Uuid {
    corps[champ]
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .unwrap_or_else(|| panic!("{champ} attendu dans {corps}"))
}

impl Contexte {
    /// Barème 20 (travaux journaliers) + 20 (examen), sans repêchage.
    pub async fn nouveau() -> Self {
        Self::avec_maxima("20", "20").await
    }

    pub async fn avec_maxima(tj: &str, examen: &str) -> Self {
        let banc = Banc::nouveau(routes()).await;
        let ecole = banc.ecole().await;
        let mut categories = [Uuid::nil(); 3];
        for (rang, (code, nom, nature)) in [
            ("TJ", "Travaux journaliers", "continuous"),
            ("EX", "Examen", "exam"),
            ("REP", "Repêchage", "remedial"),
        ]
        .into_iter()
        .enumerate()
        {
            let (statut, corps) = banc
                .appeler(
                    "POST",
                    &format!("{BASE}/categories"),
                    &banc.directeur,
                    Some(json!({ "code": code, "name": nom, "kind": nature })),
                )
                .await;
            assert_eq!(statut, StatusCode::CREATED, "{corps}");
            categories[rang] = identifiant(&corps, "id");
        }
        let (statut, corps) = banc
            .appeler(
                "POST",
                &format!("{BASE}/schemes"),
                &banc.directeur,
                Some(json!({
                    "grade_id": ecole.grade, "pass_threshold": "50", "maxima_scheme": "custom",
                    "absence_rule": "exclude",
                    "categories": [
                        { "category_id": categories[0], "max_score": tj },
                        { "category_id": categories[1], "max_score": examen },
                    ],
                })),
            )
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        let bareme = identifiant(&corps, "id");
        Self {
            banc,
            ecole,
            categories,
            bareme,
        }
    }

    pub async fn appeler(
        &self,
        methode: &str,
        chemin: &str,
        compte: &Compte,
        corps: Option<Value>,
    ) -> (StatusCode, Value) {
        self.banc
            .appeler(methode, &format!("{BASE}{chemin}"), compte, corps)
            .await
    }

    pub fn evaluation(&self, cours: Uuid) -> Value {
        json!({
            "title": "Interrogation 1", "class_subject_id": cours,
            "period_id": self.ecole.periodes[0], "category_id": self.categories[0],
            "evaluation_date": "2026-10-05", "max_score": "20", "weight": "1",
        })
    }

    /// Crée une évaluation, avec des champs remplacés par `change`.
    pub async fn creer(&self, compte: &Compte, cours: Uuid, change: Value) -> Uuid {
        let mut corps = self.evaluation(cours);
        for (cle, valeur) in change.as_object().expect("objet") {
            corps[cle] = valeur.clone();
        }
        let (statut, corps) = self
            .appeler("POST", "/evaluations", compte, Some(corps))
            .await;
        assert_eq!(statut, StatusCode::CREATED, "{corps}");
        identifiant(&corps, "id")
    }

    /// Notes des élèves de la classe A, dans l'ordre du jeu scolaire : Kabila,
    /// Mbuyi, Ilunga, Tshibangu. « A » : absent ; vide : non saisi.
    pub fn lignes(&self, notes: &[&str]) -> Value {
        self.ecole
            .eleves_a
            .iter()
            .zip(notes)
            .filter(|(_, note)| !note.is_empty())
            .map(|(eleve, note)| match *note {
                "A" => json!({
                    "enrollment_id": eleve.inscription, "score": null, "is_absent": true,
                }),
                note => json!({
                    "enrollment_id": eleve.inscription, "score": note, "is_absent": false,
                }),
            })
            .collect()
    }

    pub async fn noter(&self, compte: &Compte, evaluation: Uuid, notes: &[&str]) -> Value {
        let (statut, corps) = self
            .appeler(
                "PUT",
                &format!("/evaluations/{evaluation}/marks"),
                compte,
                Some(json!({ "marks": self.lignes(notes) })),
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    pub async fn publier(&self, evaluation: Uuid) -> Value {
        let (statut, corps) = self
            .appeler(
                "POST",
                &format!("/evaluations/{evaluation}/publish"),
                &self.banc.directeur,
                Some(json!({ "accept_missing": true })),
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    /// Évaluation publiée d'un cours de la classe A.
    pub async fn publiee(&self, cours: Uuid, notes: &[&str], change: Value) -> Uuid {
        let directeur = &self.banc.directeur;
        let evaluation = self.creer(directeur, cours, change).await;
        self.noter(directeur, evaluation, notes).await;
        self.publier(evaluation).await;
        evaluation
    }

    pub async fn resultats(&self, compte: &Compte, classe: Uuid, periode: Uuid) -> Value {
        let (statut, corps) = self
            .appeler(
                "GET",
                &format!("/results?class_id={classe}&period_id={periode}"),
                compte,
                None,
            )
            .await;
        assert_eq!(statut, StatusCode::OK, "{corps}");
        corps
    }

    pub async fn executer(&self, sql: &'static str, ids: &[Uuid]) {
        let mut requete = sqlx::query(sql).bind(self.banc.tenant);
        for id in ids {
            requete = requete.bind(*id);
        }
        requete
            .execute(&self.banc.admin)
            .await
            .expect("préparation");
    }

    /// Bulletin publié d'un élève de la classe A ; sans période, le bulletin annuel.
    pub async fn bulletin_publie(&self, inscription: Uuid, periode: Option<Uuid>) {
        let auteur = self.banc.directeur.user_id;
        let modele: Uuid = sqlx::query_scalar(
            "INSERT INTO report_card_templates (id, tenant_id, name, created_by)
             VALUES (gen_random_uuid(), $1, 'Référence', $2)
             ON CONFLICT ON CONSTRAINT report_card_templates_unique DO UPDATE SET name = 'Référence'
             RETURNING id",
        )
        .bind(self.banc.tenant)
        .bind(auteur)
        .fetch_one(&self.banc.admin)
        .await
        .expect("modèle");
        sqlx::query(
            "INSERT INTO report_cards
                 (id, tenant_id, number, enrollment_id, academic_year_id, class_id, period_id,
                  report_card_type, template_id, template_version, status, subject_count,
                  general_total, general_max, general_percentage, class_size, snapshot, checksum,
                  generated_by)
             VALUES (gen_random_uuid(), $1, gen_random_uuid()::text, $2, $3, $4, $5,
                     CASE WHEN $5::uuid IS NULL THEN 'annual' ELSE 'periodic' END, $6, 1,
                     'published', 1, 11, 20, 55, 4, '{}', 'x', $7)",
        )
        .bind(self.banc.tenant)
        .bind(inscription)
        .bind(self.ecole.annee)
        .bind(self.ecole.classe_a)
        .bind(periode)
        .bind(modele)
        .bind(auteur)
        .execute(&self.banc.admin)
        .await
        .expect("bulletin");
    }

    /// Dernier événement d'audit d'une action : (avant, après).
    pub async fn audit(&self, action: &str) -> (Value, Value) {
        let (avant, apres): (Option<Value>, Option<Value>) = sqlx::query_as(
            "SELECT before_data, after_data FROM audit_events
             WHERE tenant_id = $1 AND action = $2 ORDER BY id DESC LIMIT 1",
        )
        .bind(self.banc.tenant)
        .bind(action)
        .fetch_one(&self.banc.admin)
        .await
        .expect("audit");
        (avant.unwrap_or_default(), apres.unwrap_or_default())
    }

    /// Notifications reçues : (type, titre, corps, données).
    pub async fn notifications(&self, compte: &Compte) -> Vec<(String, String, String, Value)> {
        sqlx::query_as(
            "SELECT notification_type, title, body, data FROM notifications
             WHERE tenant_id = $1 AND recipient_user_id = $2 ORDER BY created_at, id",
        )
        .bind(self.banc.tenant)
        .bind(compte.user_id)
        .fetch_all(&self.banc.admin)
        .await
        .expect("notifications")
    }
}

/// Élève d'une matrice de résultats, par son nom affiché.
pub fn eleve<'a>(resultats: &'a Value, nom: &str) -> &'a Value {
    resultats["students"]
        .as_array()
        .expect("élèves")
        .iter()
        .find(|eleve| eleve["student"]["display_name"] == nom)
        .unwrap_or_else(|| panic!("{nom} absent de {resultats}"))
}

pub fn details(corps: &Value) -> Vec<&str> {
    corps["details"]
        .as_array()
        .map(|details| details.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

pub fn champs(corps: &Value) -> Vec<&str> {
    details(corps)
        .into_iter()
        .filter_map(|detail| detail.split(" : ").next())
        .collect()
}
