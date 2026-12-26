//! Ce que l'école fait d'un cours planifié au-delà de ses heures prévues
//! (BR-TTB-05) : le signaler, ou empêcher la publication.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};

use crate::commun::{
    CADRE, Cours, CoursDeClasse, ELABORATION, PUBLICATION, cours_de_la_classe, cours_de_la_version,
};

/// `warn` : signaler ; `block` : empêcher la publication.
const POLITIQUES: [&str; 2] = ["warn", "block"];

#[derive(Debug, sqlx::FromRow)]
pub struct Reglages {
    hours_policy: String,
    version: i64,
}

impl Reglages {
    /// Une école qui n'a rien choisi est avertie, sans être bloquée.
    pub async fn charger(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let tenant_id = op.acteur.tenant_id();
        Ok(sqlx::query_as(
            "SELECT hours_policy, version FROM timetable_settings WHERE tenant_id = $1",
        )
        .bind(tenant_id)
        .fetch_optional(&mut **op)
        .await?
        .unwrap_or_else(|| Self {
            hours_policy: "warn".to_string(),
            version: 0,
        }))
    }

    pub fn bloque_les_depassements(&self) -> bool {
        self.hours_policy == "block"
    }

    pub fn json(&self) -> Value {
        json!({ "hours_policy": self.hours_policy, "version": self.version })
    }
}

/// Cours planifié au-delà de ses heures prévues.
pub struct Depassement {
    cours: Uuid,
    matiere: (Uuid, String),
    planifiees: Decimal,
    prevues: Decimal,
}

/// « 4,5 » ; pas de zéro inutile.
fn heures(valeur: Decimal) -> String {
    valeur.normalize().to_string().replace('.', ",")
}

fn accord(valeur: Decimal) -> &'static str {
    if valeur < Decimal::TWO { "" } else { "s" }
}

impl Depassement {
    pub fn message(&self) -> String {
        format!(
            "{} h placée{} en {}, pour {} h prévue{}.",
            heures(self.planifiees),
            accord(self.planifiees),
            self.matiere.1,
            heures(self.prevues),
            accord(self.prevues)
        )
    }

    pub fn json(&self) -> Value {
        json!({
            "class_subject_id": self.cours,
            "subject": { "id": self.matiere.0, "name": self.matiere.1 },
            "planned_hours": self.planifiees,
            "weekly_hours": self.prevues,
            "message": self.message(),
        })
    }
}

/// Cours du programme qui dépassent leurs heures dans cette grille. Un cours sans
/// volume défini ne dépasse rien.
pub fn depassements(programme: &[CoursDeClasse], places: &[Cours]) -> Vec<Depassement> {
    programme
        .iter()
        .filter_map(|cours| {
            let prevues = cours.weekly_hours?;
            let planifiees = Decimal::from(cours.heures_placees(places));
            (planifiees > prevues).then(|| Depassement {
                cours: cours.id,
                matiere: (cours.subject_id, cours.subject_name.clone()),
                planifiees,
                prevues,
            })
        })
        .collect()
}

/// Allonger un créneau allonge les cours déjà publiés qui l'occupent : l'école qui
/// bloque les dépassements les refuse ici comme à la publication.
pub async fn refuser_un_allongement(
    op: &mut Operation<'_>,
    creneau: Uuid,
) -> Result<(), ErreurApi> {
    if !Reglages::charger(op).await?.bloque_les_depassements() {
        return Ok(());
    }
    let tenant_id = op.acteur.tenant_id();
    let publies: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT t.id, c.id, c.display_name
         FROM timetable_entries e
         JOIN timetables t ON t.tenant_id = e.tenant_id AND t.id = e.timetable_id
         JOIN classes c ON c.tenant_id = t.tenant_id AND c.id = t.class_id
         WHERE e.tenant_id = $1 AND e.time_slot_id = $2 AND t.status = 'published'
         ORDER BY c.display_name, t.id",
    )
    .bind(tenant_id)
    .bind(creneau)
    .fetch_all(&mut **op)
    .await?;
    let mut messages = Vec::new();
    for (version, classe, nom) in publies {
        let mut cours = cours_de_la_classe(op, tenant_id, classe).await?;
        let places = cours_de_la_version(op, tenant_id, version).await?;
        cours.retain(|c| {
            places
                .iter()
                .any(|p| p.slot_id == creneau && p.class_subject_id == c.id)
        });
        messages.extend(
            depassements(&cours, &places)
                .iter()
                .map(|depassement| format!("{nom} : {}", depassement.message())),
        );
    }
    if messages.is_empty() {
        return Ok(());
    }
    Err(ErreurApi::regle(
        "HOURS_EXCEEDED",
        "Cette durée ferait dépasser les heures prévues dans un emploi du temps publié.",
    )
    .avec_details(messages))
}

pub async fn lire(acteur: Acteur, State(etat): State<AppState>) -> Resultat {
    let mut op = acteur
        .ouvrir_avec_une(&etat, &[ELABORATION, PUBLICATION, CADRE])
        .await?;
    let reglages = Reglages::charger(&mut op).await?;
    op.valider().await?;
    Ok(Json(reglages.json()).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Saisie {
    hours_policy: String,
    /// Version lue ; zéro tant que l'école n'a rien choisi.
    version: i64,
}

/// La règle vaut pour toute l'école : elle demande un rôle d'école entière.
pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(saisie): Corps<Saisie>,
) -> Resultat {
    let tenant_id = acteur.tenant_id();
    let mut op = acteur.ouvrir_etablissement(&etat, CADRE).await?;
    if !POLITIQUES.contains(&saisie.hours_policy.as_str()) {
        return Err(ErreurApi::validation(vec![
            "hours_policy : Choisissez de signaler ou de bloquer.".to_string(),
        ]));
    }
    let avant = Reglages::charger(&mut op).await?;
    // L'insertion ne crée que la première version ; ensuite, seule la version lue
    // peut être remplacée.
    let apres: Option<Reglages> = sqlx::query_as(
        "INSERT INTO timetable_settings (id, tenant_id, hours_policy, updated_by)
         SELECT $1, $2, $3, $4 WHERE $5::bigint = 0
            OR EXISTS (SELECT 1 FROM timetable_settings WHERE tenant_id = $2)
         ON CONFLICT (tenant_id) DO UPDATE
            SET hours_policy = excluded.hours_policy, updated_by = excluded.updated_by,
                updated_at = now(), version = timetable_settings.version + 1
          WHERE timetable_settings.version = $5::bigint
         RETURNING hours_policy, version",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(&saisie.hours_policy)
    .bind(acteur.user_id())
    .bind(saisie.version)
    .fetch_optional(&mut *op)
    .await?;
    let apres = apres.ok_or_else(ErreurApi::version_perimee)?;
    if avant.hours_policy != apres.hours_policy {
        op.auditer(
            "timetable.settings_saved",
            "timetable_settings",
            None,
            Some(&json!({ "hours_policy": avant.hours_policy })),
            Some(&json!({ "hours_policy": apres.hours_policy })),
        )
        .await?;
    }
    op.valider().await?;
    Ok(Json(apres.json()).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_depassement_se_lit_en_clair() {
        let depassement = Depassement {
            cours: Uuid::nil(),
            matiere: (Uuid::nil(), "Mathématiques".into()),
            planifiees: Decimal::from(5),
            prevues: Decimal::new(450, 2),
        };
        assert_eq!(
            depassement.message(),
            "5 h placées en Mathématiques, pour 4,5 h prévues."
        );
    }
}
