//! `GET /family/children/{id}/report-cards` : bulletins publiés. L'index
//! `report_cards_publie_unique` n'admet qu'une révision publiée à la fois : la
//! précédente passe à `amended` et disparaît d'ici. Le PDF se lit sur
//! `GET /report-cards/{id}/pdf`.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use socle::{Acteur, AppState, Resultat};
use uuid::Uuid;

use crate::acces;
use crate::regles::bulletin_non_lu;
use crate::reponse::json_validable;

#[derive(sqlx::FromRow)]
struct Bulletin {
    id: Uuid,
    number: String,
    report_card_type: String,
    revision: i32,
    general_percentage: Decimal,
    rank: Option<i32>,
    class_size: i32,
    decision: Option<String>,
    published_at: Option<DateTime<Utc>>,
    period_id: Option<Uuid>,
    period_name: Option<String>,
    year_id: Uuid,
    year_name: String,
    class_id: Uuid,
    class_name: String,
    unread: bool,
}

pub async fn lister(
    acteur: Acteur,
    State(etat): State<AppState>,
    Path(eleve): Path<String>,
    entetes: HeaderMap,
) -> Resultat {
    let mut op = acteur.ouvrir_membre(&etat).await?;
    let dossier = acces::exiger(&mut op, &eleve).await?;
    let bulletins: Vec<Bulletin> = sqlx::query_as(concat!(
        "SELECT rc.id, rc.number, rc.report_card_type, rc.revision, rc.general_percentage,
                rc.rank, rc.class_size, rc.decision, rc.published_at,
                pe.id AS period_id, pe.name AS period_name, y.id AS year_id, y.name AS year_name,
                c.id AS class_id, c.display_name AS class_name, ",
        bulletin_non_lu!(),
        " AS unread
         FROM enrollments e
         JOIN report_cards rc ON rc.tenant_id = e.tenant_id AND rc.enrollment_id = e.id
         JOIN academic_years y ON y.tenant_id = rc.tenant_id AND y.id = rc.academic_year_id
         JOIN classes c ON c.tenant_id = rc.tenant_id AND c.id = rc.class_id
         LEFT JOIN academic_periods pe ON pe.tenant_id = rc.tenant_id AND pe.id = rc.period_id
         WHERE e.tenant_id = $1 AND e.student_id = $3 AND rc.status = 'published'
         ORDER BY y.start_date DESC, rc.published_at DESC, rc.id DESC",
    ))
    .bind(acteur.tenant_id())
    .bind(acteur.user_id())
    .bind(dossier.eleve)
    .fetch_all(&mut *op)
    .await?;
    op.auditer(
        "family.report_cards_read",
        "student",
        Some(dossier.eleve),
        None,
        None,
    )
    .await?;
    op.valider().await?;

    let items: Vec<Value> = bulletins
        .iter()
        .map(|bulletin| {
            json!({
                "id": bulletin.id,
                "number": bulletin.number,
                "period": bulletin.period_id.zip(bulletin.period_name.as_ref())
                    .map(|(id, name)| json!({ "id": id, "name": name })),
                "type": bulletin.report_card_type,
                "revision": bulletin.revision,
                "year": { "id": bulletin.year_id, "name": bulletin.year_name },
                "class": { "id": bulletin.class_id, "display_name": bulletin.class_name },
                "percentage": bulletin.general_percentage.normalize(),
                "rank": bulletin.rank,
                "class_size": bulletin.class_size,
                "decision": bulletin.decision,
                "published_at": bulletin.published_at,
                "unread": bulletin.unread,
            })
        })
        .collect();
    json_validable(&entetes, &json!({ "items": items }))
}
