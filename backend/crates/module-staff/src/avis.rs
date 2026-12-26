//! Avis à l'enseignant dont les cours ou les classes changent (US-16-02).

use serde_json::json;
use socle::notifier::Notification;
use socle::{ErreurApi, Operation};
use uuid::Uuid;

/// Dépose l'avis dans la boîte de cette personne, si elle a un compte et n'a
/// pas fait le changement elle-même. `classe` est celle qu'elle reçoit.
pub async fn prevenir(
    op: &mut Operation<'_>,
    personne: Uuid,
    corps: &str,
    classe: Option<Uuid>,
) -> Result<(), ErreurApi> {
    let (tenant_id, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let compte: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM persons WHERE tenant_id = $1 AND id = $2")
            .bind(tenant_id)
            .bind(personne)
            .fetch_one(&mut **op)
            .await?;
    let Some(compte) = compte.filter(|compte| *compte != auteur) else {
        return Ok(());
    };
    let lien = classe.map_or_else(
        || "/espace".to_string(),
        |classe| format!("/scolarite/classes/{classe}"),
    );
    op.notifier(
        &[compte],
        &Notification {
            type_code: "assignment.changed",
            titre: "Affectation modifiée",
            corps,
            lien: Some(&lien),
            donnees: json!({ "class_id": classe }),
        },
    )
    .await?;
    Ok(())
}
