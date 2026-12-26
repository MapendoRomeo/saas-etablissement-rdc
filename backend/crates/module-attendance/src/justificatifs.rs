//! Justificatifs d'absence (US-10-04, BR-ATT-03). Le motif peut toucher à la
//! santé ou à la famille : il n'est lu que par les comptes qui justifient les
//! absences et par la famille de l'élève.

use std::collections::BTreeSet;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use chrono::{DateTime, NaiveDate, Utc};
use module_document::Services;
use serde::Deserialize;
use serde_json::{Value, json};
use socle::notifier::{Notification, comptes_habilites};
use socle::{Acteur, AppState, Corps, ErreurApi, Operation, Pagination, Resultat, page};
use uuid::Uuid;

use crate::absences::annoncer_decision;
use crate::pieces;
use crate::regles::auteurs;

#[derive(sqlx::FromRow)]
struct Justificatif {
    id: Uuid,
    enrollment_id: Uuid,
    student_id: Uuid,
    matricule: String,
    display_name: String,
    class_id: Uuid,
    class_name: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
    reason: String,
    document_id: Option<Uuid>,
    document_name: Option<String>,
    status: String,
    submitted_by: Uuid,
    created_at: DateTime<Utc>,
    reviewed_by: Option<Uuid>,
    reviewed_at: Option<DateTime<Utc>>,
    review_note: Option<String>,
    /// Jours d'absence, comme le justificatif : une journée et ses six cours n'en
    /// font qu'un.
    unjustified_count: i64,
    total: i64,
}

macro_rules! sql_justificatifs {
    ($suite:literal) => {
        concat!(
            "SELECT j.id, j.enrollment_id, s.id AS student_id, s.matricule,
                    concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name)
                        AS display_name,
                    c.id AS class_id, c.display_name AS class_name, j.start_date, j.end_date,
                    j.reason, piece.id AS document_id, piece.original_filename AS document_name,
                    j.status, j.submitted_by, j.created_at,
                    j.reviewed_by, j.reviewed_at, j.review_note,
                    (SELECT count(DISTINCT f.session_date) FROM attendance_records r
                      JOIN attendance_sessions f ON f.tenant_id = r.tenant_id AND f.id = r.session_id
                      WHERE r.tenant_id = j.tenant_id AND r.enrollment_id = j.enrollment_id
                        AND r.status = 'absent' AND f.status <> 'locked'
                        AND f.session_date BETWEEN j.start_date AND j.end_date)
                        AS unjustified_count,
                    count(*) OVER () AS total
             FROM absence_justifications j
             JOIN enrollments e ON e.tenant_id = j.tenant_id AND e.id = j.enrollment_id
             JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
             JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
             JOIN classes c ON c.tenant_id = e.tenant_id AND c.id = e.class_id
             LEFT JOIN LATERAL (
                 SELECT d.id, d.original_filename FROM documents d
                 WHERE d.tenant_id = j.tenant_id
                   AND (d.id = j.document_id
                        OR d.owner_type = 'justification' AND d.owner_id = j.id)
                   AND d.status NOT IN ('pending', 'deleted', 'quarantined')
                 ORDER BY d.created_at DESC, d.id LIMIT 1) piece ON true ",
            $suite
        )
    };
}

/// `equipe` : l'acteur traite les justificatifs de cette classe. Sinon il est de
/// la famille : il reconnaît ses propres demandes et suit la décision, sans
/// savoir quel agent l'a saisie ou prise.
async fn en_json(
    op: &mut Operation<'_>,
    justificatifs: &[Justificatif],
    equipe: impl Fn(&Justificatif) -> bool,
) -> Result<Vec<Value>, ErreurApi> {
    let moi = op.acteur.user_id();
    let visible = |ligne: &Justificatif, compte: Uuid| compte == moi || equipe(ligne);
    let comptes = justificatifs
        .iter()
        .flat_map(|ligne| {
            [Some(ligne.submitted_by), ligne.reviewed_by]
                .into_iter()
                .flatten()
                .filter(|compte| visible(ligne, *compte))
        })
        .collect();
    let auteurs = auteurs(op, comptes).await?;
    let auteur = |ligne: &Justificatif, compte: Option<Uuid>| {
        compte
            .filter(|compte| visible(ligne, *compte))
            .and_then(|compte| auteurs.get(&compte).cloned())
            .unwrap_or(Value::Null)
    };
    Ok(justificatifs
        .iter()
        .map(|ligne| {
            json!({
                "id": ligne.id,
                "enrollment_id": ligne.enrollment_id,
                "student": {
                    "id": ligne.student_id, "matricule": ligne.matricule,
                    "display_name": ligne.display_name,
                },
                "class": { "id": ligne.class_id, "display_name": ligne.class_name },
                "start_date": ligne.start_date,
                "end_date": ligne.end_date,
                "reason": ligne.reason,
                "document_id": ligne.document_id,
                "document_name": ligne.document_name,
                "status": ligne.status,
                "submitted_by": auteur(ligne, Some(ligne.submitted_by)),
                "created_at": ligne.created_at,
                "reviewed_by": auteur(ligne, ligne.reviewed_by),
                "reviewed_at": ligne.reviewed_at,
                "review_note": ligne.review_note,
                "unjustified_count": ligne.unjustified_count,
            })
        })
        .collect())
}

/// Élèves que l'acteur suit par sa famille, quel que soit son rôle dans l'école. Le
/// périmètre d'un surveillant, qui lit toutes les classes, ne dit pas quel élève
/// est son enfant : le lien vérifié, si.
pub struct Famille {
    pub enfants: Vec<Uuid>,
    /// Sa propre fiche, s'il est élève.
    soi: Vec<Uuid>,
}

impl Famille {
    pub async fn charger(op: &mut Operation<'_>) -> Result<Self, ErreurApi> {
        let (tenant, moi) = (op.acteur.tenant_id(), op.acteur.user_id());
        let eleves: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT s.id, true
             FROM persons p
             JOIN guardians g ON g.tenant_id = p.tenant_id AND g.person_id = p.id
                  AND g.status = 'active'
             JOIN guardian_students gs ON gs.tenant_id = g.tenant_id AND gs.guardian_id = g.id
                  AND gs.status = 'active' AND gs.verified_at IS NOT NULL
             JOIN students s ON s.tenant_id = gs.tenant_id AND s.id = gs.student_id
                  AND s.status <> 'archived'
             WHERE p.tenant_id = $1 AND p.user_id = $2
             UNION ALL
             SELECT s.id, false
             FROM persons p
             JOIN students s ON s.tenant_id = p.tenant_id AND s.person_id = p.id
                  AND s.status <> 'archived'
             WHERE p.tenant_id = $1 AND p.user_id = $2",
        )
        .bind(tenant)
        .bind(moi)
        .fetch_all(&mut **op)
        .await?;
        let (enfants, soi): (Vec<_>, Vec<_>) = eleves.into_iter().partition(|(_, enfant)| *enfant);
        let ids = |eleves: Vec<(Uuid, bool)>| eleves.into_iter().map(|(id, _)| id).collect();
        Ok(Self {
            enfants: ids(enfants),
            soi: ids(soi),
        })
    }

    fn tous(&self) -> Vec<Uuid> {
        [self.enfants.as_slice(), &self.soi].concat()
    }
}

#[derive(Debug, Deserialize)]
pub struct Filtre {
    pub status: Option<String>,
    pub class_id: Option<Uuid>,
    pub student_id: Option<Uuid>,
}

/// `GET /attendance/justifications` : à traiter d'abord, puis les plus récents.
pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Extension(services): Extension<Services>,
    Query(filtre): Query<Filtre>,
    Query(pagination): Query<Pagination>,
) -> Resultat {
    let tenant = acteur.tenant_id();
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["attendance.justify", "attendance.read"])
        .await?;
    let traitement = op.perimetre("attendance.justify").await?;
    let famille = Famille::charger(&mut op).await?.tous();
    let lignes: Vec<Justificatif> = sqlx::query_as(sql_justificatifs!(
        "WHERE j.tenant_id = $1
           AND ($2 OR e.class_id = ANY($3) OR e.student_id = ANY($4))
           AND ($5::text IS NULL OR j.status = $5)
           AND ($6::uuid IS NULL OR e.class_id = $6)
           AND ($7::uuid IS NULL OR e.student_id = $7)
         ORDER BY (j.status = 'pending') DESC, j.created_at DESC, j.id
         LIMIT $8 OFFSET $9"
    ))
    .bind(tenant)
    .bind(traitement.complet)
    .bind(traitement.classes_visibles())
    .bind(&famille)
    .bind(&filtre.status)
    .bind(filtre.class_id)
    .bind(filtre.student_id)
    .bind(pagination.limite())
    .bind(pagination.decalage())
    .fetch_all(&mut *op)
    .await?;
    let total = lignes.first().map_or(0, |ligne| ligne.total);
    let items = en_json(&mut op, &lignes, |ligne| {
        traitement.couvre_classe(ligne.class_id)
    })
    .await?;
    let pieces_admises = pieces::admises(&mut op, &services).await?;
    op.valider().await?;
    let mut corps = page(items, total, &pagination);
    corps["documents_available"] = json!(pieces_admises);
    Ok(Json(corps).into_response())
}

#[derive(Debug, Deserialize)]
pub struct Depot {
    /// L'inscription, ou l'élève (son inscription active est alors retenue).
    pub enrollment_id: Option<Uuid>,
    pub student_id: Option<Uuid>,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub reason: String,
    pub document_id: Option<Uuid>,
}

/// Demandes d'une même famille : au-delà, elle attend une réponse ou appelle.
const EN_ATTENTE_PAR_ELEVE: i64 = 5;
const DEPOTS_PAR_JOUR: i64 = 10;

/// Une famille ne noie pas l'école sous les demandes. À appeler une fois
/// l'inscription réservée, pour que deux envois simultanés se comptent.
async fn limiter_la_famille(op: &mut Operation<'_>, inscription: Uuid) -> Result<(), ErreurApi> {
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let (en_attente, du_jour): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE enrollment_id = $2 AND status = 'pending'),
                count(*) FILTER (WHERE submitted_by = $3
                                   AND created_at > now() - interval '1 day')
         FROM absence_justifications
         WHERE tenant_id = $1 AND (enrollment_id = $2 OR submitted_by = $3)",
    )
    .bind(tenant)
    .bind(inscription)
    .bind(auteur)
    .fetch_one(&mut **op)
    .await?;
    if en_attente >= EN_ATTENTE_PAR_ELEVE || du_jour >= DEPOTS_PAR_JOUR {
        return Err(ErreurApi::nouvelle(
            StatusCode::TOO_MANY_REQUESTS,
            "TOO_MANY_JUSTIFICATIONS",
            "Plusieurs justificatifs attendent déjà une réponse. Contactez l'école si c'est urgent.",
        ));
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Inscription {
    id: Uuid,
    student_id: Uuid,
    class_id: Uuid,
    start_date: NaiveDate,
    end_date: NaiveDate,
    year_status: String,
}

/// `POST /attendance/justifications` : enregistre une demande, sans effet sur
/// les présences tant qu'elle n'est pas acceptée. L'école enregistre le mot
/// qu'on lui remet ; un parent dépose le sien, pour la même décision. L'élève n'en
/// dépose pas pour lui-même, sauf s'il est son propre tuteur.
pub async fn deposer(
    acteur: Acteur,
    State(etat): State<AppState>,
    Corps(depot): Corps<Depot>,
) -> Resultat {
    let (tenant, auteur) = (acteur.tenant_id(), acteur.user_id());
    let mut op = acteur
        .ouvrir_avec_une(&etat, &["attendance.justify", "attendance.read"])
        .await?;
    let traitement = op.perimetre("attendance.justify").await?;
    let famille = Famille::charger(&mut op).await?;
    if traitement.est_vide() && famille.tous().is_empty() {
        return Err(ErreurApi::interdit());
    }
    let inscription: Option<Inscription> = sqlx::query_as(
        "SELECT e.id, e.student_id, e.class_id, y.start_date, y.end_date,
                y.status AS year_status
         FROM enrollments e
         JOIN academic_years y ON y.tenant_id = e.tenant_id AND y.id = e.academic_year_id
         WHERE e.tenant_id = $1 AND e.status NOT IN ('draft', 'archived')
           AND (e.id = $2 OR ($2 IS NULL AND e.student_id = $3 AND y.status = 'active'))
         ORDER BY (e.status = 'active') DESC, e.enrollment_date DESC
         LIMIT 1",
    )
    .bind(tenant)
    .bind(depot.enrollment_id)
    .bind(depot.student_id)
    .fetch_optional(&mut *op)
    .await?;
    let inscription = inscription
        .filter(|inscription| {
            traitement.couvre_classe(inscription.class_id)
                || famille.tous().contains(&inscription.student_id)
        })
        .ok_or_else(|| {
            ErreurApi::introuvable("Cet élève n'a pas d'inscription dans l'année en cours.")
        })?;
    let de_la_famille = !traitement.couvre_classe(inscription.class_id);
    if de_la_famille && !famille.enfants.contains(&inscription.student_id) {
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "GUARDIAN_REQUIRED",
            "Un parent ou un tuteur dépose le justificatif. Demandez-lui, ou remettez-le à l'école.",
        ));
    }

    let motif = depot.reason.trim();
    let mut erreurs = Vec::new();
    if !(3..=1000).contains(&motif.chars().count()) {
        erreurs.push("reason : indiquez le motif (3 à 1000 caractères).".to_string());
    }
    if depot.start_date > depot.end_date {
        erreurs.push("end_date : la fin précède le début de l'absence.".to_string());
    }
    if depot.start_date < inscription.start_date || depot.end_date > inscription.end_date {
        erreurs.push("start_date : l'absence sort de l'année scolaire.".to_string());
    }
    if let Some(document) = depot.document_id
        && !module_document::acces::est_lisible(&mut op, document).await?
    {
        erreurs.push("document_id : ce document est introuvable.".to_string());
    }
    if !erreurs.is_empty() {
        return Err(ErreurApi::validation(erreurs));
    }
    if inscription.year_status != "active" {
        return Err(ErreurApi::regle(
            "ACADEMIC_YEAR_NOT_ACTIVE",
            "L'année scolaire de cette inscription n'est pas active.",
        ));
    }
    // Sérialise les dépôts d'une même inscription avant de chercher un doublon.
    sqlx::query("SELECT 1 FROM enrollments WHERE tenant_id = $1 AND id = $2 FOR NO KEY UPDATE")
        .bind(tenant)
        .bind(inscription.id)
        .execute(&mut *op)
        .await?;
    if de_la_famille {
        limiter_la_famille(&mut op, inscription.id).await?;
    }
    let double: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM absence_justifications
                         WHERE tenant_id = $1 AND enrollment_id = $2 AND status <> 'rejected'
                           AND start_date <= $4 AND end_date >= $3)",
    )
    .bind(tenant)
    .bind(inscription.id)
    .bind(depot.start_date)
    .bind(depot.end_date)
    .fetch_one(&mut *op)
    .await?;
    if double {
        return Err(ErreurApi::conflit(
            "JUSTIFICATION_OVERLAP",
            "Un justificatif couvre déjà une partie de ces dates pour cet élève.",
        ));
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO absence_justifications
             (id, tenant_id, enrollment_id, start_date, end_date, reason, document_id, submitted_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(tenant)
    .bind(inscription.id)
    .bind(depot.start_date)
    .bind(depot.end_date)
    .bind(motif)
    .bind(depot.document_id)
    .bind(auteur)
    .execute(&mut *op)
    .await?;
    // Le motif reste hors du journal d'audit, lu par d'autres rôles.
    op.auditer(
        "attendance.justification_submitted",
        "absence_justification",
        Some(id),
        None,
        Some(&json!({
            "enrollment_id": inscription.id, "start_date": depot.start_date,
            "end_date": depot.end_date, "document_id": depot.document_id, "status": "pending",
        })),
    )
    .await?;
    let mut traitants = comptes_habilites(
        &mut op,
        tenant,
        "attendance.justify",
        Some(inscription.class_id),
    )
    .await?;
    traitants.retain(|compte| *compte != auteur);
    op.notifier(
        &traitants,
        &Notification {
            type_code: "attendance.justification_submitted",
            titre: "Justificatif à traiter",
            corps: if de_la_famille {
                "Une famille a déposé un justificatif d'absence. Il attend une décision."
            } else {
                "Un justificatif d'absence attend une décision."
            },
            lien: Some("/scolarite/presences?onglet=justificatifs&status=pending"),
            donnees: json!({ "justification_id": id }),
        },
    )
    .await?;
    let corps = relire(&mut op, id, !de_la_famille).await?;
    op.valider().await?;
    Ok((StatusCode::CREATED, Json(corps)).into_response())
}

pub async fn relire(op: &mut Operation<'_>, id: Uuid, equipe: bool) -> Result<Value, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let ligne: Justificatif =
        sqlx::query_as(sql_justificatifs!("WHERE j.tenant_id = $1 AND j.id = $2"))
            .bind(tenant)
            .bind(id)
            .fetch_one(&mut **op)
            .await?;
    Ok(en_json(op, &[ligne], |_| equipe).await?.remove(0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Accepted,
    Rejected,
}

#[derive(Debug, Deserialize)]
pub struct Traitement {
    pub status: Decision,
    pub note: Option<String>,
}

/// `POST /attendance/justifications/{id}/review`. Une acceptation justifie les
/// absences couvertes dans la même transaction ; une feuille verrouillée ne
/// change pas, et la réponse compte ces absences restées telles quelles.
pub async fn traiter(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(id): Path<Uuid>,
    Corps(traitement): Corps<Traitement>,
) -> Resultat {
    let (tenant, auteur) = (acteur.tenant_id(), acteur.user_id());
    let mut op = acteur.ouvrir(&etat, "attendance.justify").await?;
    let perimetre = op.perimetre("attendance.justify").await?;
    let demande: Option<(Uuid, Uuid, NaiveDate, NaiveDate, String)> = sqlx::query_as(
        "SELECT j.enrollment_id, e.class_id, j.start_date, j.end_date, j.status
         FROM absence_justifications j
         JOIN enrollments e ON e.tenant_id = j.tenant_id AND e.id = j.enrollment_id
         WHERE j.tenant_id = $1 AND j.id = $2
         FOR UPDATE OF j",
    )
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut *op)
    .await?;
    let (inscription, _, debut, fin, statut) = demande
        .filter(|(_, classe, ..)| perimetre.couvre_classe(*classe))
        .ok_or_else(|| ErreurApi::introuvable("Ce justificatif est introuvable."))?;
    if statut != "pending" {
        return Err(ErreurApi::conflit(
            "JUSTIFICATION_ALREADY_REVIEWED",
            "Ce justificatif a déjà été traité.",
        ));
    }
    let note = traitement
        .note
        .as_deref()
        .map(str::trim)
        .filter(|note| !note.is_empty());
    if traitement.status == Decision::Rejected && note.is_none() {
        return Err(ErreurApi::validation(vec![
            "note : indiquez le motif du refus.".to_string(),
        ]));
    }
    if note.is_some_and(|note| note.chars().count() > 500) {
        return Err(ErreurApi::validation(vec![
            "note : 500 caractères au plus.".to_string(),
        ]));
    }
    let decision = match traitement.status {
        Decision::Accepted => "accepted",
        Decision::Rejected => "rejected",
    };
    sqlx::query(
        "UPDATE absence_justifications
         SET status = $3, reviewed_by = $4, reviewed_at = now(), review_note = $5, updated_at = now()
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant)
    .bind(id)
    .bind(decision)
    .bind(auteur)
    .bind(note)
    .execute(&mut *op)
    .await?;
    let (mut justifiees, mut verrouillees): (Vec<(Uuid, NaiveDate)>, i64) = (Vec::new(), 0);
    if traitement.status == Decision::Accepted {
        // Réserver les feuilles d'abord : une saisie ou un verrouillage en
        // cours se termine avant que ses absences soient relues.
        let feuilles: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT f.id, f.status FROM attendance_sessions f
             WHERE f.tenant_id = $1 AND f.session_date BETWEEN $3 AND $4
               AND EXISTS (SELECT 1 FROM attendance_records r
                            WHERE r.tenant_id = f.tenant_id AND r.session_id = f.id
                              AND r.enrollment_id = $2)
             ORDER BY f.id FOR UPDATE OF f",
        )
        .bind(tenant)
        .bind(inscription)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *op)
        .await?;
        let (closes, modifiables): (Vec<_>, Vec<_>) = feuilles
            .into_iter()
            .partition(|(_, statut)| statut == "locked");
        let ids =
            |feuilles: &[(Uuid, String)]| feuilles.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        justifiees = sqlx::query_as(
            "UPDATE attendance_records r
             SET status = 'absent_justified', recorded_by = $4, version = r.version + 1,
                 updated_at = now()
             FROM attendance_sessions f
             WHERE r.tenant_id = $1 AND r.enrollment_id = $2 AND r.session_id = ANY($3)
               AND r.status = 'absent' AND f.tenant_id = r.tenant_id AND f.id = r.session_id
             RETURNING r.session_id, f.session_date",
        )
        .bind(tenant)
        .bind(inscription)
        .bind(ids(&modifiables))
        .bind(auteur)
        .fetch_all(&mut *op)
        .await?;
        verrouillees = sqlx::query_scalar(
            "SELECT count(*) FROM attendance_records
             WHERE tenant_id = $1 AND enrollment_id = $2 AND session_id = ANY($3)
               AND status = 'absent'",
        )
        .bind(tenant)
        .bind(inscription)
        .bind(ids(&closes))
        .fetch_one(&mut *op)
        .await?;
    }
    op.auditer(
        "attendance.justification_reviewed",
        "absence_justification",
        Some(id),
        Some(&json!({ "status": "pending", "attendance_status": "absent" })),
        Some(&json!({
            "status": decision, "enrollment_id": inscription,
            "start_date": debut, "end_date": fin,
            "attendance_status": if justifiees.is_empty() { "absent" } else { "absent_justified" },
            "justified_records": justifiees.iter().map(|(feuille, date)| json!({
                "session_id": feuille, "date": date,
            })).collect::<Vec<_>>(),
            "locked_records": verrouillees,
        })),
    )
    .await?;
    let accepte = traitement.status == Decision::Accepted;
    annoncer_decision(&mut op, inscription, (debut, fin), accepte).await?;
    let mut corps = relire(&mut op, id, true).await?;
    op.valider().await?;
    let jours: BTreeSet<NaiveDate> = justifiees.iter().map(|(_, jour)| *jour).collect();
    corps["justified_records"] = json!(jours.len());
    corps["locked_records"] = json!(verrouillees);
    Ok(Json(corps).into_response())
}
