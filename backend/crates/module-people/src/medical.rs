//! Données de santé d'un élève (US-18-04) : permission dédiée, chaque lecture
//! auditée, jamais présentes dans une liste, une notification ou un export.

use axum::Json;
use axum::extract::State;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Resultat};
use sqlx::FromRow;
use uuid::Uuid;

use crate::commun::{Controle, Identifiant};
use crate::eleves::exiger_visible;

const PERMISSION: &str = "student.medical.read";
const GROUPES: [&str; 8] = ["A+", "A-", "B+", "B-", "AB+", "AB-", "O+", "O-"];

#[derive(FromRow)]
struct Sante {
    blood_type: Option<String>,
    allergies: Option<String>,
    conditions: Option<String>,
    emergency_contact_name: Option<String>,
    emergency_contact_phone: Option<String>,
    consent_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
    updated_by: Uuid,
    updated_by_label: Option<String>,
    version: i64,
}

async fn charger(op: &mut Operation<'_>, eleve: Uuid) -> Result<Option<Sante>, ErreurApi> {
    Ok(sqlx::query_as(
        "SELECT m.blood_type, m.allergies, m.conditions, m.emergency_contact_name,
                m.emergency_contact_phone, m.consent_at, m.updated_at, m.updated_by,
                l.label AS updated_by_label, m.version
         FROM student_medical_info m
         LEFT JOIN LATERAL libelles_comptes(ARRAY[m.updated_by]) l ON true
         WHERE m.tenant_id = $1 AND m.student_id = $2",
    )
    .bind(op.acteur.tenant_id())
    .bind(eleve)
    .fetch_optional(&mut **op)
    .await?)
}

/// Un dossier jamais rempli se lit comme vide, en version 0.
fn corps(eleve: Uuid, sante: Option<&Sante>) -> Value {
    json!({
        "student_id": eleve,
        "blood_type": sante.and_then(|s| s.blood_type.as_deref()),
        "allergies": sante.and_then(|s| s.allergies.as_deref()),
        "conditions": sante.and_then(|s| s.conditions.as_deref()),
        "emergency_contact_name": sante.and_then(|s| s.emergency_contact_name.as_deref()),
        "emergency_contact_phone": sante.and_then(|s| s.emergency_contact_phone.as_deref()),
        "consent_at": sante.and_then(|s| s.consent_at),
        "updated_at": sante.map(|s| s.updated_at),
        "updated_by": sante.map(|s| json!({
            "user_id": s.updated_by, "label": s.updated_by_label,
        })),
        "version": sante.map_or(0, |s| s.version),
    })
}

pub async fn lire(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(eleve): Identifiant,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, PERMISSION).await?;
    exiger_visible(&mut op, PERMISSION, eleve).await?;
    let sante = charger(&mut op, eleve).await?;
    op.auditer("student.medical_read", "student", Some(eleve), None, None)
        .await?;
    op.valider().await?;
    Ok(Json(corps(eleve, sante.as_ref())).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct SanteSaisie {
    blood_type: Option<String>,
    allergies: Option<String>,
    conditions: Option<String>,
    emergency_contact_name: Option<String>,
    emergency_contact_phone: Option<String>,
    /// Accord de la famille recueilli : informatif, jamais bloquant (une
    /// allergie connue doit pouvoir être notée sans attendre).
    consent: bool,
    version: i64,
}

pub async fn enregistrer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Identifiant(eleve): Identifiant,
    Corps(saisie): Corps<SanteSaisie>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, PERMISSION).await?;
    op.exiger("student.update")?;
    exiger_visible(&mut op, PERMISSION, eleve).await?;
    let mut controle = Controle::default();
    let groupe = controle.choix("blood_type", saisie.blood_type.as_deref(), &GROUPES);
    let allergies = controle.texte("allergies", saisie.allergies.as_deref(), 2_000);
    let affections = controle.texte("conditions", saisie.conditions.as_deref(), 2_000);
    let contact = controle.texte(
        "emergency_contact_name",
        saisie.emergency_contact_name.as_deref(),
        120,
    );
    let telephone = controle.telephone(
        "emergency_contact_phone",
        saisie.emergency_contact_phone.as_deref(),
    );
    controle.terminer()?;

    let ancien = charger(&mut op, eleve).await?;
    let lignes = sqlx::query(
        "INSERT INTO student_medical_info
             (id, tenant_id, student_id, blood_type, allergies, conditions,
              emergency_contact_name, emergency_contact_phone, consent_at, updated_by)
         SELECT $1, $2, $3, $4, $5, $6, $7, $8, CASE WHEN $9 THEN now() END, $10
         WHERE $11 = 0
            OR EXISTS (SELECT 1 FROM student_medical_info WHERE tenant_id = $2 AND student_id = $3)
         ON CONFLICT (tenant_id, student_id) DO UPDATE
            SET blood_type = excluded.blood_type, allergies = excluded.allergies,
                conditions = excluded.conditions,
                emergency_contact_name = excluded.emergency_contact_name,
                emergency_contact_phone = excluded.emergency_contact_phone,
                consent_at = CASE WHEN $9 THEN coalesce(student_medical_info.consent_at, now()) END,
                updated_by = excluded.updated_by, updated_at = now(),
                version = student_medical_info.version + 1
          WHERE student_medical_info.version = $11",
    )
    .bind(Uuid::now_v7())
    .bind(acteur.tenant_id())
    .bind(eleve)
    .bind(&groupe)
    .bind(&allergies)
    .bind(&affections)
    .bind(&contact)
    .bind(&telephone)
    .bind(saisie.consent)
    .bind(acteur.user_id())
    .bind(saisie.version)
    .execute(&mut *op)
    .await?
    .rows_affected();
    if lignes == 0 {
        return Err(ErreurApi::version_perimee());
    }
    let nouveau = charger(&mut op, eleve).await?;
    // Le journal dit quels champs ont changé, jamais leur contenu.
    let (avant, apres) = (
        corps(eleve, ancien.as_ref()),
        corps(eleve, nouveau.as_ref()),
    );
    let champs: Vec<&str> = [
        "blood_type",
        "allergies",
        "conditions",
        "emergency_contact_name",
        "emergency_contact_phone",
        "consent_at",
    ]
    .into_iter()
    .filter(|champ| avant[champ] != apres[champ])
    .collect();
    op.auditer(
        "student.medical_updated",
        "student",
        Some(eleve),
        None,
        Some(&json!({ "changed_fields": champs })),
    )
    .await?;
    op.valider().await?;
    Ok(Json(apres).into_response())
}
