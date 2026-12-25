//! Suites d'un appel validé : absence déjà justifiée, ou information des
//! parents.

use chrono::NaiveDate;
use serde_json::json;
use socle::notifier::Notification;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

use crate::regles::{Feuille, date_longue};

/// Passe en « justifiées » les absences de la feuille déjà couvertes par un
/// justificatif accepté avant l'appel. Renvoie les inscriptions concernées.
pub async fn appliquer_justificatifs(
    op: &mut Operation<'_>,
    feuille: &Feuille,
) -> Result<Vec<Uuid>, ErreurApi> {
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    Ok(sqlx::query_scalar(
        "UPDATE attendance_records r
         SET status = 'absent_justified', recorded_by = $4, version = r.version + 1,
             updated_at = now()
         WHERE r.tenant_id = $1 AND r.session_id = $2 AND r.status = 'absent'
           AND EXISTS (SELECT 1 FROM absence_justifications j
                        WHERE j.tenant_id = r.tenant_id AND j.enrollment_id = r.enrollment_id
                          AND j.status = 'accepted' AND $3 BETWEEN j.start_date AND j.end_date)
         RETURNING r.enrollment_id",
    )
    .bind(tenant)
    .bind(feuille.id)
    .bind(feuille.session_date)
    .bind(auteur)
    .fetch_all(&mut **op)
    .await?)
}

/// Constat d'appel signalé aux parents.
struct Constat {
    statut: &'static str,
    /// Portée de la clé qui garantit un seul message par élève et par jour.
    portee: &'static str,
    type_code: &'static str,
    titre: &'static str,
    libelle: &'static str,
}

const CONSTATS: [Constat; 2] = [
    Constat {
        statut: "absent",
        portee: "attendance.absence_notified",
        type_code: "attendance.absence",
        titre: "Absence signalée",
        libelle: "absence constatée",
    },
    Constat {
        statut: "late",
        portee: "attendance.late_notified",
        type_code: "attendance.late",
        titre: "Retard signalé",
        libelle: "retard constaté",
    },
];

/// Prévient les parents des absences et des retards d'une feuille validée, une
/// seule fois de chaque par élève et par jour, quel que soit le nombre de
/// feuilles, de corrections ou de renvois. Un justificatif accepté pour ce jour
/// dispense du message, qui ne porte ni motif ni remarque.
pub async fn prevenir_parents(op: &mut Operation<'_>, feuille: &Feuille) -> Result<(), ErreurApi> {
    for constat in &CONSTATS {
        signaler(op, feuille, constat).await?;
    }
    Ok(())
}

async fn signaler(
    op: &mut Operation<'_>,
    feuille: &Feuille,
    constat: &Constat,
) -> Result<(), ErreurApi> {
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    // La clé unique fait foi : deux validations simultanées ne préviennent
    // pas deux fois.
    let nouvelles: Vec<Uuid> = sqlx::query_scalar(
        "INSERT INTO idempotency_keys
             (id, tenant_id, scope, idempotency_key, user_id, request_hash)
         SELECT gen_random_uuid(), r.tenant_id, $5,
                r.enrollment_id::text || ':' || $3::date::text, $4, ''
         FROM attendance_records r
         WHERE r.tenant_id = $1 AND r.session_id = $2 AND r.status = $6
           AND NOT EXISTS (SELECT 1 FROM absence_justifications j
                            WHERE j.tenant_id = r.tenant_id AND j.enrollment_id = r.enrollment_id
                              AND j.status = 'accepted' AND $3 BETWEEN j.start_date AND j.end_date)
         ON CONFLICT (tenant_id, scope, idempotency_key) DO NOTHING
         RETURNING split_part(idempotency_key, ':', 1)::uuid",
    )
    .bind(tenant)
    .bind(feuille.id)
    .bind(feuille.session_date)
    .bind(auteur)
    .bind(constat.portee)
    .bind(constat.statut)
    .fetch_all(&mut **op)
    .await?;
    for (eleve, nom, parents) in familles(op, &nouvelles).await? {
        let corps = format!(
            "{nom} : {} le {}. Le détail se consulte dans l'application.",
            constat.libelle,
            date_longue(feuille.session_date)
        );
        op.notifier(
            &parents,
            &Notification {
                type_code: constat.type_code,
                titre: constat.titre,
                corps: &corps,
                lien: Some(&format!("/famille/{eleve}?onglet=absences")),
                donnees: json!({ "student_id": eleve, "date": feuille.session_date }),
            },
        )
        .await?;
    }
    Ok(())
}

/// Annonce à la famille la décision prise sur un justificatif. La note de
/// l'agent, qui peut toucher à la santé, se lit dans l'application.
pub async fn annoncer_decision(
    op: &mut Operation<'_>,
    inscription: Uuid,
    (debut, fin): (NaiveDate, NaiveDate),
    accepte: bool,
) -> Result<(), ErreurApi> {
    let jours = if debut == fin {
        format!("du {}", date_longue(debut))
    } else {
        format!("du {} au {}", date_longue(debut), date_longue(fin))
    };
    let (titre, issue) = if accepte {
        ("Justificatif accepté", "accepté")
    } else {
        ("Justificatif refusé", "refusé")
    };
    for (eleve, nom, parents) in familles(op, &[inscription]).await? {
        op.notifier(
            &parents,
            &Notification {
                type_code: "attendance.justification_reviewed",
                titre,
                corps: &format!("{nom} : le justificatif d'absence {jours} est {issue}."),
                lien: Some(&format!("/famille/{eleve}?onglet=absences")),
                donnees: json!({ "student_id": eleve }),
            },
        )
        .await?;
    }
    Ok(())
}

/// Élèves de ces inscriptions : identifiant, nom et comptes des parents dont le
/// lien est actif et vérifié. Un élève sans compte parent n'y figure pas.
async fn familles(
    op: &mut Operation<'_>,
    inscriptions: &[Uuid],
) -> Result<Vec<(Uuid, String, Vec<Uuid>)>, ErreurApi> {
    if inscriptions.is_empty() {
        return Ok(Vec::new());
    }
    let tenant = op.acteur.tenant_id();
    Ok(sqlx::query_as(
        "SELECT s.id, concat_ws(' ', p.last_name, nullif(p.middle_name, ''), p.first_name),
                array_agg(DISTINCT q.user_id)
         FROM enrollments e
         JOIN students s ON s.tenant_id = e.tenant_id AND s.id = e.student_id
         JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         JOIN guardian_students gs ON gs.tenant_id = s.tenant_id AND gs.student_id = s.id
              AND gs.status = 'active' AND gs.verified_at IS NOT NULL
         JOIN guardians g ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id
              AND g.status = 'active'
         JOIN persons q ON q.tenant_id = g.tenant_id AND q.id = g.person_id
              AND q.user_id IS NOT NULL
         WHERE e.tenant_id = $1 AND e.id = ANY($2)
         GROUP BY s.id, p.last_name, p.middle_name, p.first_name",
    )
    .bind(tenant)
    .bind(inscriptions)
    .fetch_all(&mut **op)
    .await?)
}
