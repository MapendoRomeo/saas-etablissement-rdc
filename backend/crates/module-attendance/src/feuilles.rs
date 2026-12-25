//! Feuilles d'appel : journée, ouverture, consultation, validation et
//! verrouillage (US-10-01, US-10-02).

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::absences::{appliquer_justificatifs, prevenir_parents};
use crate::regles::{
    Cadre, CleSeance, Feuille, auteurs, classe_introuvable, feuille, feuille_reservee,
    sql_effectif, trouver_ou_creer,
};

#[derive(Debug, Deserialize)]
pub struct FiltreJournee {
    pub date: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
struct ResumeFeuille {
    id: Uuid,
    class_id: Uuid,
    class_name: String,
    session_date: NaiveDate,
    session_type: String,
    half_day: Option<String>,
    time_slot_id: Option<Uuid>,
    slot_label: Option<String>,
    subject_name: Option<String>,
    status: String,
    taken_by: Uuid,
    submitted_at: Option<DateTime<Utc>>,
    present: i64,
    absent: i64,
    justified: i64,
    late: i64,
}

impl ResumeFeuille {
    /// `absent` compte toutes les absences ; `justified` en donne la part
    /// justifiée. Ainsi présents + absents + retards = élèves appelés.
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "status": self.status,
            "session_type": self.session_type,
            "half_day": self.half_day,
            "slot_id": self.time_slot_id,
            "slot_label": self.slot_label,
            "subject_name": self.subject_name,
            "present": self.present,
            "absent": self.absent,
            "justified": self.justified,
            "late": self.late,
            "submitted_at": self.submitted_at,
        })
    }
}

macro_rules! sql_resumes {
    ($suite:literal) => {
        concat!(
            "SELECT f.id, f.class_id, c.display_name AS class_name, f.session_date, f.session_type,
                    f.half_day, f.time_slot_id, t.label AS slot_label, m.name AS subject_name,
                    f.status, f.taken_by, f.submitted_at,
                    n.present, n.absent, n.justified, n.late
             FROM attendance_sessions f
             JOIN classes c ON c.tenant_id = f.tenant_id AND c.id = f.class_id
             LEFT JOIN time_slots t ON t.tenant_id = f.tenant_id AND t.id = f.time_slot_id
             LEFT JOIN class_subjects cs
               ON cs.tenant_id = f.tenant_id AND cs.id = f.class_subject_id
             LEFT JOIN subject_offerings o
               ON o.tenant_id = cs.tenant_id AND o.id = cs.subject_offering_id
             LEFT JOIN subjects m ON m.tenant_id = o.tenant_id AND m.id = o.subject_id
             CROSS JOIN LATERAL (
                 SELECT count(*) FILTER (WHERE r.status = 'present') AS present,
                        count(*) FILTER (WHERE r.status IN ('absent', 'absent_justified')) AS absent,
                        count(*) FILTER (WHERE r.status = 'absent_justified') AS justified,
                        count(*) FILTER (WHERE r.status = 'late') AS late
                 FROM attendance_records r
                 WHERE r.tenant_id = f.tenant_id AND r.session_id = f.id) n ",
            $suite
        )
    };
}

/// `GET /attendance/today` : classes à appeler et état de leur appel.
pub async fn journee(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreJournee>,
) -> Resultat {
    let tenant = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, "attendance.read").await?;
    let lecture = op.perimetre("attendance.read").await?;
    let saisie = op.perimetre("attendance.create").await?;
    let aujourd_hui: NaiveDate =
        sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenant_courant()")
            .fetch_one(&mut *op)
            .await?;
    let date = filtre.date.unwrap_or(aujourd_hui);
    let annee: Uuid = sqlx::query_scalar(
        "SELECT id FROM academic_years WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(tenant)
    .fetch_optional(&mut *op)
    .await?
    .ok_or_else(|| ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active."))?;
    let classes: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, display_name FROM classes
         WHERE tenant_id = $1 AND academic_year_id = $2 AND status <> 'archived'
           AND ($3 OR id = ANY($4))
         ORDER BY display_name",
    )
    .bind(tenant)
    .bind(annee)
    .bind(lecture.complet)
    .bind(lecture.classes_visibles())
    .fetch_all(&mut *op)
    .await?;
    let identifiants: Vec<Uuid> = classes.iter().map(|(id, _)| *id).collect();
    let effectifs: BTreeMap<Uuid, i64> = sqlx::query_as::<_, (Uuid, i64)>(concat!(
        "WITH ",
        sql_effectif!(),
        " SELECT class_id, count(*) FROM effectif GROUP BY class_id"
    ))
    .bind(tenant)
    .bind(date)
    .bind(&identifiants)
    .fetch_all(&mut *op)
    .await?
    .into_iter()
    .collect();
    let resumes: Vec<ResumeFeuille> = sqlx::query_as(sql_resumes!(
        "WHERE f.tenant_id = $1 AND f.session_date = $2 AND f.class_id = ANY($3)
         ORDER BY f.session_type, t.start_time, f.half_day DESC"
    ))
    .bind(tenant)
    .bind(date)
    .bind(&identifiants)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    let classes: Vec<Value> = classes
        .iter()
        .map(|(id, nom)| {
            let feuilles: Vec<&ResumeFeuille> = resumes
                .iter()
                .filter(|resume| resume.class_id == *id)
                .collect();
            let quotidienne = feuilles
                .iter()
                .find(|resume| resume.session_type == "daily");
            json!({
                "class": { "id": id, "display_name": nom },
                "student_count": effectifs.get(id).copied().unwrap_or(0),
                "can_record": date <= aujourd_hui && saisie.couvre_classe(*id),
                "session": quotidienne.map(|resume| resume.json()),
                "sessions": feuilles.iter().map(|resume| resume.json()).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(Json(json!({ "date": date, "today": aujourd_hui, "classes": classes })).into_response())
}

#[derive(Debug, Deserialize)]
pub struct FiltreFeuilles {
    pub class_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub status: Option<String>,
}

/// `GET /attendance/sessions` : appels passés, du plus récent au plus ancien.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Query(filtre): Query<FiltreFeuilles>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let tenant = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, "attendance.read").await?;
    let perimetre = op.perimetre("attendance.read").await?;
    if let Some(classe) = filtre.class_id
        && !perimetre.couvre_classe(classe)
    {
        return Err(classe_introuvable());
    }
    let visibles = perimetre.classes_visibles();
    let resumes: Vec<ResumeFeuille> = sqlx::query_as(sql_resumes!(
        "WHERE f.tenant_id = $1 AND ($2 OR f.class_id = ANY($3))
           AND ($4::uuid IS NULL OR f.class_id = $4)
           AND ($5::date IS NULL OR f.session_date >= $5)
           AND ($6::date IS NULL OR f.session_date <= $6)
           AND ($7::text IS NULL OR f.status = $7)
         ORDER BY f.session_date DESC, c.display_name, t.start_time, f.id
         LIMIT $8 OFFSET $9"
    ))
    .bind(tenant)
    .bind(perimetre.complet)
    .bind(&visibles)
    .bind(filtre.class_id)
    .bind(filtre.from)
    .bind(filtre.to)
    .bind(&filtre.status)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM attendance_sessions f
         WHERE f.tenant_id = $1 AND ($2 OR f.class_id = ANY($3))
           AND ($4::uuid IS NULL OR f.class_id = $4)
           AND ($5::date IS NULL OR f.session_date >= $5)
           AND ($6::date IS NULL OR f.session_date <= $6)
           AND ($7::text IS NULL OR f.status = $7)",
    )
    .bind(tenant)
    .bind(perimetre.complet)
    .bind(&visibles)
    .bind(filtre.class_id)
    .bind(filtre.from)
    .bind(filtre.to)
    .bind(&filtre.status)
    .fetch_one(&mut *op)
    .await?;
    let comptes = resumes.iter().map(|resume| resume.taken_by).collect();
    let auteurs = auteurs(&mut op, comptes).await?;
    op.valider().await?;
    let items: Vec<Value> = resumes
        .iter()
        .map(|resume| {
            let mut ligne = resume.json();
            ligne["class"] = json!({ "id": resume.class_id, "display_name": resume.class_name });
            ligne["date"] = json!(resume.session_date);
            ligne["taken_by"] = auteurs
                .get(&resume.taken_by)
                .cloned()
                .unwrap_or(Value::Null);
            ligne
        })
        .collect();
    Ok(Json(page(items, total, &pagination)).into_response())
}

/// `POST /attendance/sessions` : crée la feuille, ou renvoie celle qui existe.
pub async fn ouvrir(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(cle): Corps<CleSeance>,
) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "attendance.create").await?;
    if !op
        .perimetre("attendance.create")
        .await?
        .couvre_classe(cle.class_id)
    {
        return Err(classe_introuvable());
    }
    cle.verifier()?;
    let (feuille, creee) = trouver_ou_creer(&mut op, &cle).await?;
    let corps = feuille_json(&mut op, &feuille).await?;
    op.valider().await?;
    let statut = if creee {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((statut, Json(corps)).into_response())
}

/// `GET /attendance/sessions/{id}`.
pub async fn lire(acteur: Acteur, State(etat): State<AppState>, Path(id): Path<Uuid>) -> Resultat {
    let mut op = acteur.ouvrir(&etat, "attendance.read").await?;
    let feuille = feuille(&mut op, id).await?;
    exiger_classe(&mut op, "attendance.read", &feuille).await?;
    let corps = feuille_json(&mut op, &feuille).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// `POST /attendance/sessions/{id}/submit` : valide l'appel quand chaque élève
/// a un statut. Un renvoi sur une feuille déjà validée ne change rien.
pub async fn valider(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let tenant = acteur.tenant_id();
    let mut op = acteur.ouvrir(&etat, "attendance.create").await?;
    let feuille = feuille_reservee(&mut op, id).await?;
    exiger_classe(&mut op, "attendance.create", &feuille).await?;
    if feuille.status == "open" {
        let cadre = Cadre::charger(&mut op, feuille.class_id, feuille.session_date).await?;
        cadre
            .verifier_ecriture(&mut op, feuille.session_date)
            .await?;
        exiger_appel_complet(&mut op, &feuille).await?;
        sqlx::query(
            "UPDATE attendance_sessions
             SET status = 'submitted', submitted_at = now(), updated_at = now(),
                 version = version + 1
             WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(id)
        .execute(&mut *op)
        .await?;
        let justifiees = appliquer_justificatifs(&mut op, &feuille).await?;
        let comptes: Vec<(String, i64)> = sqlx::query_as(
            "SELECT status, count(*) FROM attendance_records
             WHERE tenant_id = $1 AND session_id = $2 GROUP BY status",
        )
        .bind(tenant)
        .bind(id)
        .fetch_all(&mut *op)
        .await?;
        let compte = |statut: &str| {
            comptes
                .iter()
                .find(|(code, _)| code == statut)
                .map_or(0, |(_, nombre)| *nombre)
        };
        op.auditer(
            "attendance.submitted",
            "attendance_session",
            Some(id),
            Some(&json!({ "status": "open" })),
            Some(&json!({
                "status": "submitted", "class_id": feuille.class_id,
                "date": feuille.session_date, "session_type": feuille.session_type,
                "present": compte("present"), "absent": compte("absent"),
                "justified": compte("absent_justified"), "late": compte("late"),
                "justified_by_accepted_document": justifiees,
            })),
        )
        .await?;
        prevenir_parents(&mut op, &feuille).await?;
    }
    repondre(op, id).await
}

/// `POST /attendance/sessions/{id}/lock` : plus aucune correction ensuite.
pub async fn verrouiller(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
) -> Resultat {
    let (tenant, auteur) = (acteur.tenant_id(), acteur.user_id());
    let mut op = acteur.ouvrir(&etat, "attendance.update").await?;
    let feuille = feuille_reservee(&mut op, id).await?;
    exiger_classe(&mut op, "attendance.update", &feuille).await?;
    match feuille.status.as_str() {
        "locked" => {}
        "open" => {
            return Err(ErreurApi::regle(
                "ATTENDANCE_NOT_SUBMITTED",
                "Validez l'appel avant de verrouiller la feuille.",
            ));
        }
        _ => {
            sqlx::query(
                "UPDATE attendance_sessions
                 SET status = 'locked', locked_at = now(), locked_by = $3, updated_at = now(),
                     version = version + 1
                 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant)
            .bind(id)
            .bind(auteur)
            .execute(&mut *op)
            .await?;
            op.auditer(
                "attendance.locked",
                "attendance_session",
                Some(id),
                Some(&json!({ "status": "submitted" })),
                Some(&json!({
                    "status": "locked", "class_id": feuille.class_id,
                    "date": feuille.session_date, "session_type": feuille.session_type,
                })),
            )
            .await?;
        }
    }
    repondre(op, id).await
}

/// Relit la feuille, valide la transaction et répond avec l'état écrit.
pub async fn repondre(mut op: Operation<'_>, id: Uuid) -> Resultat {
    let relue = feuille(&mut op, id).await?;
    let corps = feuille_json(&mut op, &relue).await?;
    op.valider().await?;
    Ok(Json(corps).into_response())
}

/// `404` si la classe de la feuille est hors du périmètre de `permission`.
pub async fn exiger_classe(
    op: &mut Operation<'_>,
    permission: &str,
    feuille: &Feuille,
) -> Result<(), ErreurApi> {
    if op
        .perimetre(permission)
        .await?
        .couvre_classe(feuille.class_id)
    {
        Ok(())
    } else {
        Err(ErreurApi::introuvable(
            "Cette feuille d'appel est introuvable.",
        ))
    }
}

async fn exiger_appel_complet(op: &mut Operation<'_>, feuille: &Feuille) -> Result<(), ErreurApi> {
    let lignes = lignes(op, feuille).await?;
    if !lignes.iter().any(|ligne| ligne.expected) {
        return Err(ErreurApi::regle(
            "ATTENDANCE_EMPTY_CLASS",
            "Aucun élève n'est inscrit dans cette classe à cette date.",
        ));
    }
    let manquants: Vec<&Ligne> = lignes
        .iter()
        .filter(|ligne| ligne.expected && ligne.status.is_none())
        .collect();
    if manquants.is_empty() {
        return Ok(());
    }
    let message = match manquants.len() {
        1 => "Un élève n'a pas encore de statut.".to_string(),
        nombre => format!("{nombre} élèves n'ont pas encore de statut."),
    };
    Err(ErreurApi::regle("ATTENDANCE_INCOMPLETE", message)
        .avec_details(
            manquants
                .iter()
                .map(|ligne| format!("records : {} n'a pas de statut.", ligne.display_name))
                .collect(),
        )
        .avec_donnees(json!({
            "missing": manquants.iter().map(|ligne| json!({
                "enrollment_id": ligne.enrollment_id, "student": ligne.eleve(),
            })).collect::<Vec<_>>(),
        })))
}

#[derive(sqlx::FromRow)]
struct Ligne {
    enrollment_id: Uuid,
    student_id: Uuid,
    matricule: String,
    display_name: String,
    status: Option<String>,
    minutes_late: Option<i32>,
    note: Option<String>,
    version: Option<i64>,
    recorded_by: Option<Uuid>,
    recorded_at: Option<DateTime<Utc>>,
    /// Inscrit dans la classe à la date de l'appel ; faux pour une ligne
    /// conservée après un changement de classe rétroactif.
    expected: bool,
}

impl Ligne {
    fn eleve(&self) -> Value {
        json!({
            "id": self.student_id, "matricule": self.matricule, "display_name": self.display_name,
        })
    }
}

async fn lignes(op: &mut Operation<'_>, feuille: &Feuille) -> Result<Vec<Ligne>, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    Ok(sqlx::query_as(concat!(
        "WITH ",
        sql_effectif!(),
        " SELECT e.id AS enrollment_id, s.id AS student_id, s.matricule,
                 concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name) AS display_name,
                 r.status, r.minutes_late, r.note, r.version, r.recorded_by, r.recorded_at,
                 e.id IN (SELECT enrollment_id FROM effectif) AS expected
          FROM enrollments e
          JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
          JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
          LEFT JOIN attendance_records r
            ON r.tenant_id = e.tenant_id AND r.session_id = $4 AND r.enrollment_id = e.id
          WHERE e.tenant_id = $1 AND e.id IN (
              SELECT enrollment_id FROM effectif
              UNION SELECT enrollment_id FROM attendance_records
                     WHERE tenant_id = $1 AND session_id = $4)
          ORDER BY p.search_name, s.matricule"
    ))
    .bind(tenant)
    .bind(feuille.session_date)
    .bind(vec![feuille.class_id])
    .bind(feuille.id)
    .fetch_all(&mut **op)
    .await?)
}

/// Feuille complète. `editable` reflète les droits de l'appelant ; l'API reste
/// seule juge au moment d'écrire.
pub async fn feuille_json(op: &mut Operation<'_>, feuille: &Feuille) -> Result<Value, ErreurApi> {
    let lignes = lignes(op, feuille).await?;
    let comptes = lignes
        .iter()
        .filter_map(|ligne| ligne.recorded_by)
        .chain([feuille.taken_by])
        .collect();
    let auteurs = auteurs(op, comptes).await?;
    let auteur = |compte: Option<Uuid>| {
        compte
            .and_then(|compte| auteurs.get(&compte).cloned())
            .unwrap_or(Value::Null)
    };
    let permission = if feuille.status == "open" {
        "attendance.create"
    } else {
        "attendance.update"
    };
    let modifiable = feuille.status != "locked"
        && op
            .perimetre(permission)
            .await?
            .couvre_classe(feuille.class_id)
        && Cadre::charger(op, feuille.class_id, feuille.session_date)
            .await?
            .verifier_ecriture(op, feuille.session_date)
            .await
            .is_ok();
    let verrouillable = feuille.status == "submitted"
        && op
            .perimetre("attendance.update")
            .await?
            .couvre_classe(feuille.class_id);
    let nombre = |statuts: &[&str]| {
        lignes
            .iter()
            .filter(|ligne| {
                ligne
                    .status
                    .as_deref()
                    .is_some_and(|statut| statuts.contains(&statut))
            })
            .count()
    };
    Ok(json!({
        "id": feuille.id,
        "class": { "id": feuille.class_id, "display_name": feuille.class_name },
        "date": feuille.session_date,
        "session_type": feuille.session_type,
        "half_day": feuille.half_day,
        "slot_id": feuille.time_slot_id,
        "slot_label": feuille.slot_label,
        "class_subject_id": feuille.class_subject_id,
        "subject_name": feuille.subject_name,
        "status": feuille.status,
        "version": feuille.version,
        "taken_by": auteur(Some(feuille.taken_by)),
        "taken_at": feuille.taken_at,
        "submitted_at": feuille.submitted_at,
        "locked_at": feuille.locked_at,
        "editable": modifiable,
        "lockable": verrouillable,
        "summary": {
            "expected": lignes.iter().filter(|ligne| ligne.expected).count(),
            "missing": lignes.iter().filter(|ligne| ligne.expected && ligne.status.is_none()).count(),
            "present": nombre(&["present"]),
            "absent": nombre(&["absent", "absent_justified"]),
            "justified": nombre(&["absent_justified"]),
            "late": nombre(&["late"]),
        },
        "records": lignes.iter().map(|ligne| json!({
            "enrollment_id": ligne.enrollment_id,
            "student": ligne.eleve(),
            "status": ligne.status,
            "minutes_late": ligne.minutes_late,
            "note": ligne.note,
            "version": ligne.version,
            "expected": ligne.expected,
            "recorded_by": auteur(ligne.recorded_by),
            "recorded_at": ligne.recorded_at,
        })).collect::<Vec<_>>(),
    }))
}
