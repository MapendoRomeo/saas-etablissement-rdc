//! `GET /family/children` : les enfants, ce qui demande une action et l'état
//! de chaque dossier. Tout l'accueil tient dans cette réponse, en deux
//! requêtes SQL quel que soit le nombre d'enfants.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Resultat};
use uuid::Uuid;

use crate::acces::{self, Dossier};
use crate::regles::{bulletin_non_lu, jour_local, montant_en_retard};
use crate::reponse::json_validable;

#[derive(sqlx::FromRow)]
struct Situation {
    eleve: Uuid,
    absences: i64,
    /// Part des absences qui sont des cours manqués, non des journées.
    cours_manques: i64,
    retards: i64,
    non_lus: i64,
    bulletin: Option<Uuid>,
    report_card_type: Option<String>,
    general_percentage: Option<Decimal>,
    rank: Option<i32>,
    class_size: Option<i32>,
    published_at: Option<DateTime<Utc>>,
    periode: Option<Uuid>,
    periode_nom: Option<String>,
    factures_en_retard: i64,
    soldes: Value,
}

impl Situation {
    fn dernier_bulletin(&self) -> Value {
        let Some(id) = self.bulletin else {
            return Value::Null;
        };
        json!({
            "id": id,
            "type": self.report_card_type,
            "period": self.periode.zip(self.periode_nom.as_ref())
                .map(|(id, name)| json!({ "id": id, "name": name })),
            "percentage": self.general_percentage.map(|valeur| valeur.normalize()),
            "rank": self.rank,
            "class_size": self.class_size,
            "published_at": self.published_at,
        })
    }
}

pub async fn lister(acteur: Acteur, State(etat): State<AppState>, entetes: HeaderMap) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let dossiers = acces::dossiers(&mut op, None).await?;
    let eleves: Vec<Uuid> = dossiers.iter().map(|dossier| dossier.eleve).collect();
    // Les finances ne regardent l'élève que si son rôle le prévoit.
    let finances_pour_soi = op.peut("invoice.read");

    let situations: Vec<Situation> = sqlx::query_as(concat!(
        "SELECT eleve.id AS eleve, p.absences, p.cours_manques, p.retards, n.non_lus,
                d.id AS bulletin, d.report_card_type, d.general_percentage, d.rank, d.class_size,
                d.published_at, d.periode, d.periode_nom, c.factures_en_retard, c.soldes
         FROM unnest($3::uuid[]) AS eleve(id)
         CROSS JOIN ",
        jour_local!(),
        "
         CROSS JOIN LATERAL (
             SELECT count(*) FILTER (WHERE r.status = 'absent') AS absences,
                    count(*) FILTER (WHERE r.status = 'absent' AND a.session_type = 'course')
                        AS cours_manques,
                    count(*) FILTER (WHERE r.status = 'late') AS retards
             FROM enrollments e
             JOIN attendance_records r
               ON r.tenant_id = e.tenant_id AND r.enrollment_id = e.id
              AND r.status IN ('absent', 'late')
             JOIN appels_comptes($1) a ON a.tenant_id = r.tenant_id AND a.id = r.session_id
             WHERE e.tenant_id = $1 AND e.student_id = eleve.id
               AND a.session_date > j.jour - 30 AND a.session_date <= j.jour) p
         CROSS JOIN LATERAL (
             SELECT count(*) AS non_lus
             FROM enrollments e
             JOIN report_cards rc
               ON rc.tenant_id = e.tenant_id AND rc.enrollment_id = e.id
              AND rc.status = 'published'
             WHERE e.tenant_id = $1 AND e.student_id = eleve.id AND ",
        bulletin_non_lu!(),
        ") n
         LEFT JOIN LATERAL (
             SELECT rc.id, rc.report_card_type, rc.general_percentage, rc.rank, rc.class_size,
                    rc.published_at, pe.id AS periode, pe.name AS periode_nom
             FROM enrollments e
             JOIN report_cards rc
               ON rc.tenant_id = e.tenant_id AND rc.enrollment_id = e.id
              AND rc.status = 'published'
             LEFT JOIN academic_periods pe ON pe.tenant_id = rc.tenant_id AND pe.id = rc.period_id
             WHERE e.tenant_id = $1 AND e.student_id = eleve.id
             ORDER BY rc.published_at DESC, rc.id DESC
             LIMIT 1) d ON true
         CROSS JOIN LATERAL (
             SELECT coalesce(sum(s.nombre), 0)::bigint AS factures_en_retard,
                    coalesce(jsonb_agg(jsonb_build_object(
                        'currency', s.currency, 'balance_minor', s.solde,
                        'overdue_minor', s.retard) ORDER BY s.currency), '[]') AS soldes
             FROM (
                 SELECT f.currency, sum(f.balance_minor)::bigint AS solde,
                        sum(m.retard)::bigint AS retard,
                        count(*) FILTER (WHERE m.retard > 0) AS nombre
                 FROM invoices f
                 CROSS JOIN LATERAL (SELECT ",
        montant_en_retard!(),
        " AS retard) m
                 WHERE f.tenant_id = $1 AND f.student_id = eleve.id
                   AND f.status IN ('issued', 'partially_paid')
                 GROUP BY f.currency) s) c",
    ))
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(&eleves)
    .fetch_all(&mut *op)
    .await?;
    op.valider().await?;

    let situations: HashMap<Uuid, Situation> = situations
        .into_iter()
        .map(|situation| (situation.eleve, situation))
        .collect();
    let items: Vec<Value> = dossiers
        .iter()
        .filter_map(|dossier| Some((dossier, situations.get(&dossier.eleve)?)))
        .map(|(dossier, situation)| {
            // `null` plutôt que `0` : on ne dit pas « rien en retard » à un
            // élève qui n'a pas à connaître la situation financière.
            let finances = finances_visibles(dossier, finances_pour_soi);
            json!({
                "student": dossier.ref_eleve(),
                "class": dossier.ref_classe(),
                "relationship_type": dossier.relation,
                "year": dossier.ref_annee(),
                "alerts": {
                    "absences_30d": situation.absences,
                    "absent_lessons_30d": situation.cours_manques,
                    "late_30d": situation.retards,
                    "unread_report_cards": situation.non_lus,
                    "overdue_invoices": finances.then_some(situation.factures_en_retard),
                },
                "latest_report_card": situation.dernier_bulletin(),
                "balances": finances.then_some(&situation.soldes),
            })
        })
        .collect();
    json_validable(&entetes, &json!({ "items": items }))
}

/// Un tuteur voit les finances de l'enfant ; l'élève, seulement si l'un de ses
/// rôles lui donne `invoice.read` (le rôle ELEVE ne l'a pas).
pub fn finances_visibles(dossier: &Dossier, permission: bool) -> bool {
    !dossier.est_soi_meme() || permission
}
