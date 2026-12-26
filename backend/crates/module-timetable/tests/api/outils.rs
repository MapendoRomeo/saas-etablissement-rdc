//! Établissement d'essai avec un horaire commun et des raccourcis d'appel.

use axum::http::StatusCode;
use serde_json::{Value, json};
use socle::banc::{Banc, Compte, Ecole};
use uuid::Uuid;

pub const BASE: &str = "/api/v1/timetable";

pub struct Essai {
    pub banc: Banc,
    pub ecole: Ecole,
}

pub fn uuid(valeur: &Value) -> Uuid {
    valeur
        .as_str()
        .and_then(|texte| texte.parse().ok())
        .unwrap_or_else(|| panic!("identifiant attendu : {valeur}"))
}

impl Essai {
    pub async fn nouveau() -> Self {
        let banc = Banc::nouveau(module_timetable::routes()).await;
        let ecole = banc.ecole().await;
        Self { banc, ecole }
    }

    pub async fn appel(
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

    /// Appel du propriétaire, qui doit réussir.
    pub async fn reussir(&self, methode: &str, chemin: &str, corps: Option<Value>) -> Value {
        let (statut, reponse) = self
            .appel(methode, chemin, &self.banc.directeur, corps)
            .await;
        assert!(
            statut.is_success(),
            "{methode} {chemin} : {statut} {reponse}"
        );
        reponse
    }

    /// Appel du propriétaire, refusé avec ce statut et ce code.
    pub async fn refuser(
        &self,
        methode: &str,
        chemin: &str,
        corps: Option<Value>,
        statut: StatusCode,
        code: &str,
    ) -> Value {
        let (obtenu, reponse) = self
            .appel(methode, chemin, &self.banc.directeur, corps)
            .await;
        assert_eq!(obtenu, statut, "{methode} {chemin} : {reponse}");
        assert_eq!(reponse["code"], code, "{reponse}");
        reponse
    }

    /// Horaire commun : lundi et mardi, trois heures avec une récréation.
    /// Renvoie les créneaux de lundi puis de mardi, dans l'ordre.
    pub async fn horaire(&self) -> Vec<Uuid> {
        self.reussir(
            "PUT",
            "/slots/day",
            Some(json!({
                "education_level_id": null, "day_of_week": 1,
                "slots": [
                    { "label": "1re heure", "start_time": "08:00", "end_time": "08:50" },
                    { "label": "2e heure", "start_time": "08:50", "end_time": "09:40" },
                    { "label": "3e heure", "start_time": "10:00", "end_time": "10:50" },
                ],
            })),
        )
        .await;
        let liste = self
            .reussir(
                "POST",
                "/slots/duplicate",
                Some(json!({ "education_level_id": null, "day_of_week": 1, "target_days": [2] })),
            )
            .await;
        liste["items"]
            .as_array()
            .expect("créneaux")
            .iter()
            .map(|creneau| uuid(&creneau["id"]))
            .collect()
    }

    pub async fn salle(&self, code: &str) -> Uuid {
        let salle = self
            .reussir(
                "POST",
                "/rooms",
                Some(json!({ "code": code, "name": format!("Salle {code}"), "capacity": 40 })),
            )
            .await;
        uuid(&salle["id"])
    }

    /// Exécute une requête de préparation : `$1` est l'établissement.
    pub async fn executer(&self, sql: &'static str, ids: &[Uuid]) {
        let mut requete = sqlx::query(sql).bind(self.banc.tenant);
        for id in ids {
            requete = requete.bind(*id);
        }
        requete
            .execute(&self.banc.admin)
            .await
            .unwrap_or_else(|err| panic!("préparation : {err} — {sql}"));
    }

    /// Confie un cours à un enseignant ; l'affectation précédente se termine.
    pub async fn affecter(&self, cours: Uuid, enseignant: Uuid) {
        self.terminer_affectation(cours).await;
        self.executer(
            "INSERT INTO teaching_assignments
                 (id, tenant_id, academic_year_id, class_subject_id, teacher_id, start_date,
                  created_by)
             SELECT gen_random_uuid(), cs.tenant_id, c.academic_year_id, cs.id, $3,
                    DATE '2026-09-07', $4
             FROM class_subjects cs JOIN classes c
               ON c.tenant_id = cs.tenant_id AND c.id = cs.class_id
             WHERE cs.tenant_id = $1 AND cs.id = $2",
            &[cours, enseignant, self.banc.directeur.user_id],
        )
        .await;
    }

    pub async fn terminer_affectation(&self, cours: Uuid) {
        self.executer(
            "UPDATE teaching_assignments SET status = 'ended', end_date = current_date
             WHERE tenant_id = $1 AND class_subject_id = $2 AND status = 'active'",
            &[cours],
        )
        .await;
    }

    /// Classe de primaire dont le cours unique est confié à `enseignant`.
    pub async fn classe_primaire(&self, enseignant: Uuid) -> (Uuid, Uuid) {
        let id = Uuid::now_v7;
        let (cycle, grade, classe, offre, cours) = (id(), id(), id(), id(), id());
        let annee = self.ecole.annee;
        self.executer(
            "INSERT INTO cycles (tenant_id, id, education_level_id, code, name)
             SELECT $1, $2, id, 'PRIM', 'Primaire' FROM tenant_education_levels
             WHERE tenant_id = $1 AND level_code = 'primaire'",
            &[cycle],
        )
        .await;
        self.executer(
            "INSERT INTO grades (tenant_id, id, cycle_id, code, name)
             VALUES ($1, $2, $3, 'P6', '6e primaire')",
            &[grade, cycle],
        )
        .await;
        self.executer(
            "INSERT INTO classes
                 (tenant_id, id, academic_year_id, grade_id, parallel_code, display_name)
             VALUES ($1, $2, $3, $4, 'A', '6e primaire A')",
            &[classe, annee, grade],
        )
        .await;
        self.executer(
            "INSERT INTO subject_offerings
                 (tenant_id, id, academic_year_id, grade_id, subject_id, coefficient, weekly_hours)
             VALUES ($1, $2, $3, $4, $5, 1, 2)",
            &[offre, annee, grade, self.ecole.matieres[1]],
        )
        .await;
        self.executer(
            "INSERT INTO class_subjects (tenant_id, id, class_id, subject_offering_id)
             VALUES ($1, $2, $3, $4)",
            &[cours, classe, offre],
        )
        .await;
        self.affecter(cours, enseignant).await;
        (classe, cours)
    }

    /// Restreint le rôle d'un compte à une classe.
    pub async fn limiter_a_la_classe(&self, compte: &Compte, classe: Uuid) {
        self.executer(
            "INSERT INTO membership_role_scopes (id, tenant_id, assignment_id, scope_type, scope_id)
             SELECT gen_random_uuid(), tenant_id, id, 'class', $3
             FROM membership_role_assignments WHERE tenant_id = $1 AND membership_id = $2",
            &[compte.membership_id, classe],
        )
        .await;
    }

    pub async fn placer(
        &self,
        classe: Uuid,
        creneau: Uuid,
        cours: Uuid,
        salle: Option<Uuid>,
    ) -> (StatusCode, Value) {
        self.appel(
            "PUT",
            &format!("/classes/{classe}/entries"),
            &self.banc.directeur,
            Some(json!({ "slot_id": creneau, "class_subject_id": cours, "room_id": salle })),
        )
        .await
    }

    /// Place un cours qui doit être accepté, même si un autre brouillon prend
    /// déjà l'enseignant ou la salle ; renvoie le brouillon.
    pub async fn pose(
        &self,
        classe: Uuid,
        creneau: Uuid,
        cours: Uuid,
        salle: Option<Uuid>,
    ) -> Value {
        self.reussir(
            "PUT",
            &format!("/classes/{classe}/entries"),
            Some(json!({
                "slot_id": creneau, "class_subject_id": cours, "room_id": salle,
                "confirm_conflicts": true,
            })),
        )
        .await
    }

    pub async fn publier(&self, classe: Uuid) -> Value {
        self.reussir("POST", &format!("/classes/{classe}/publish"), None)
            .await
    }

    pub async fn brouillon(&self, classe: Uuid) -> Value {
        self.reussir("GET", &format!("/classes/{classe}?status=draft"), None)
            .await
    }

    /// Notifications de publication reçues par un compte : (titre, corps).
    pub async fn notifications(&self, compte: &Compte) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT title, body FROM notifications
             WHERE tenant_id = $1 AND recipient_user_id = $2
               AND notification_type = 'timetable.published'
             ORDER BY created_at, id",
        )
        .bind(self.banc.tenant)
        .bind(compte.user_id)
        .fetch_all(&self.banc.admin)
        .await
        .expect("notifications")
    }

    pub async fn compter(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .bind(self.banc.tenant)
            .fetch_one(&self.banc.admin)
            .await
            .expect("comptage")
    }
}
