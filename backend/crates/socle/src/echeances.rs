//! Notifications qui dépendent d'une date (US-16-02), produites par le worker.
//!
//! Le module qui porte l'échéance cherche les siennes ; ce fichier lui donne
//! les établissements à parcourir et garantit qu'une échéance n'est signalée
//! qu'une fois.

use chrono::NaiveDate;
use sqlx::PgConnection;
use tenant_db::TenantDb;
use uuid::Uuid;

/// Établissements actifs dont l'abonnement ouvre `module`.
pub async fn etablissements(base: &TenantDb, module: &str) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT etablissements_actifs($1)")
        .bind(module)
        .fetch_all(base.pool())
        .await
}

/// Date du jour dans le fuseau de l'établissement du contexte courant.
pub async fn aujourdhui(conn: &mut PgConnection) -> Result<NaiveDate, sqlx::Error> {
    sqlx::query_scalar("SELECT (now() AT TIME ZONE timezone)::date FROM tenant_courant()")
        .fetch_one(conn)
        .await
}

/// Retient les échéances `(objet, date)` jamais signalées et ne renvoie
/// qu'elles. À appeler dans la transaction qui dépose la notification : un
/// second worker attend la fin de la première, puis ne trouve plus rien.
pub async fn retenir(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    type_code: &str,
    echeances: &[(Uuid, NaiveDate)],
) -> Result<Vec<(Uuid, NaiveDate)>, sqlx::Error> {
    if echeances.is_empty() {
        return Ok(Vec::new());
    }
    let (objets, dates): (Vec<Uuid>, Vec<NaiveDate>) = echeances.iter().copied().unzip();
    // Même ordre d'écriture partout : deux workers ne s'interbloquent pas.
    sqlx::query_as(
        "INSERT INTO deadline_notices (id, tenant_id, notification_type, subject_id, due_date)
         SELECT gen_random_uuid(), $1, $2, e.objet, e.jour
         FROM (SELECT DISTINCT * FROM unnest($3::uuid[], $4::date[]) AS v(objet, jour)) e
         ORDER BY e.objet, e.jour
         ON CONFLICT (tenant_id, notification_type, subject_id, due_date) DO NOTHING
         RETURNING subject_id, due_date",
    )
    .bind(tenant_id)
    .bind(type_code)
    .bind(objets)
    .bind(dates)
    .fetch_all(conn)
    .await
}
