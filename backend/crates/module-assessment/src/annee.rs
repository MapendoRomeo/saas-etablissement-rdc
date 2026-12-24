//! Année scolaire d'une requête : celle demandée, sinon l'année active.

use socle::{ErreurApi, Operation};
use uuid::Uuid;

pub async fn annee_demandee(
    op: &mut Operation<'_>,
    demandee: Option<Uuid>,
) -> Result<Uuid, ErreurApi> {
    let tenant = op.acteur.tenant_id();
    if let Some(annee) = demandee {
        return sqlx::query_scalar(
            "SELECT id FROM academic_years WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(annee)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::introuvable("Année scolaire introuvable."));
    }
    sqlx::query_scalar("SELECT id FROM academic_years WHERE tenant_id = $1 AND status = 'active'")
        .bind(tenant)
        .fetch_optional(&mut **op)
        .await?
        .ok_or_else(|| ErreurApi::conflit("NO_ACTIVE_YEAR", "Aucune année scolaire n'est active."))
}
