//! Dépôt de notifications in-app (E-16) dans la transaction de l'événement
//! métier, et résolution des destinataires.

use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

/// Notification à déposer. Le texte ne contient ni note, ni montant, ni donnée
/// médicale : le détail se lit dans l'application, après contrôle des droits.
#[derive(Debug, Clone)]
pub struct Notification<'a> {
    /// Type stable `domaine.evenement` (ex. `reportcard.published`).
    pub type_code: &'a str,
    pub titre: &'a str,
    pub corps: &'a str,
    /// Chemin interne ouvert au clic (`/famille/…`).
    pub lien: Option<&'a str>,
    pub donnees: Value,
}

/// Insère la notification pour chaque destinataire distinct, membre actif de
/// l'établissement et n'ayant pas désactivé ce type.
pub async fn notifier(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    destinataires: &[Uuid],
    notification: &Notification<'_>,
) -> Result<u64, sqlx::Error> {
    if destinataires.is_empty() {
        return Ok(0);
    }
    Ok(sqlx::query(
        "INSERT INTO notifications
             (id, tenant_id, recipient_user_id, notification_type, title, body, link, data)
         SELECT gen_random_uuid(), $1, m.user_id, $3, $4, $5, $6, $7
         FROM tenant_memberships m
         LEFT JOIN notification_preferences p
           ON p.tenant_id = m.tenant_id AND p.user_id = m.user_id AND p.notification_type = $3
         WHERE m.tenant_id = $1 AND m.status = 'active' AND m.user_id = ANY($2)
           AND coalesce(p.in_app, true)",
    )
    .bind(tenant_id)
    .bind(destinataires)
    .bind(notification.type_code)
    .bind(notification.titre)
    .bind(notification.corps)
    .bind(notification.lien)
    .bind(&notification.donnees)
    .execute(&mut *conn)
    .await?
    .rows_affected())
}

/// Comptes à prévenir pour des élèves : leur propre compte et ceux de leurs
/// tuteurs dont le lien est actif et vérifié.
pub async fn comptes_des_eleves(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    eleves: &[Uuid],
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT p.user_id
         FROM students s JOIN persons p ON p.tenant_id = s.tenant_id AND p.id = s.person_id
         WHERE s.tenant_id = $1 AND s.id = ANY($2) AND p.user_id IS NOT NULL
         UNION
         SELECT p.user_id
         FROM guardian_students gs
         JOIN guardians g ON g.tenant_id = gs.tenant_id AND g.id = gs.guardian_id
         JOIN persons p ON p.tenant_id = g.tenant_id AND p.id = g.person_id
         WHERE gs.tenant_id = $1 AND gs.student_id = ANY($2)
           AND gs.status = 'active' AND gs.verified_at IS NOT NULL
           AND g.status = 'active' AND p.user_id IS NOT NULL",
    )
    .bind(tenant_id)
    .bind(eleves)
    .fetch_all(&mut *conn)
    .await
}

/// Comptes détenant l'un des rôles système donnés (et les propriétaires).
pub async fn comptes_avec_roles(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    roles: &[&str],
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT m.user_id
         FROM tenant_memberships m
         LEFT JOIN membership_role_assignments a
           ON a.tenant_id = m.tenant_id AND a.membership_id = m.id AND a.role_kind = 'system'
         WHERE m.tenant_id = $1 AND m.status = 'active'
           AND (m.is_owner OR a.role_code = ANY($2))",
    )
    .bind(tenant_id)
    .bind(roles)
    .fetch_all(&mut *conn)
    .await
}
