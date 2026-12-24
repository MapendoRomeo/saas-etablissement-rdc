//! Trace des conflits et de leur résolution (US-20-04, BR-ATT-07). Le conflit
//! annoncé à un utilisateur est retenu jusqu'à sa prochaine saisie sur la même
//! cible, qui vaut décision : garder la valeur du serveur ou imposer la sienne.

use serde_json::{Value, json};
use socle::synchro::{Mutation, ResultatMutation, StatutMutation};
use socle::{ErreurApi, Operation};

const PORTEE: &str = "sync.conflict";

/// Champs qui désignent la donnée visée, quelle que soit la valeur saisie.
const CIBLE: [&str; 7] = [
    "class_id",
    "date",
    "session_type",
    "half_day",
    "slot_id",
    "evaluation_id",
    "enrollment_id",
];

fn cible(op: &Operation<'_>, mutation: &Mutation) -> String {
    let champs = CIBLE.map(|champ| {
        mutation
            .payload
            .get(champ)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase()
    });
    format!(
        "{}|{}|{}",
        op.acteur.user_id(),
        mutation.type_mutation,
        champs.join("|")
    )
}

pub async fn retenir(
    op: &mut Operation<'_>,
    mutation: &Mutation,
    resultat: &ResultatMutation,
) -> Result<(), ErreurApi> {
    let (tenant, auteur) = (op.acteur.tenant_id(), op.acteur.user_id());
    let cible = cible(op, mutation);
    sqlx::query(
        "INSERT INTO idempotency_keys
             (id, tenant_id, scope, idempotency_key, user_id, request_hash, response)
         VALUES (gen_random_uuid(), $1, $2, md5($3), $4, '', $5)
         ON CONFLICT (tenant_id, scope, idempotency_key)
         DO UPDATE SET response = excluded.response, created_at = now()",
    )
    .bind(tenant)
    .bind(PORTEE)
    .bind(cible)
    .bind(auteur)
    .bind(resultat.server.as_ref().unwrap_or(&Value::Null))
    .execute(&mut **op)
    .await?;
    Ok(())
}

/// Consigne la décision si cette saisie tranche un conflit annoncé.
pub async fn solder(
    op: &mut Operation<'_>,
    mutation: &Mutation,
    resultat: &ResultatMutation,
) -> Result<(), ErreurApi> {
    let tenant = op.acteur.tenant_id();
    let cible = cible(op, mutation);
    let retenu: Option<Value> = sqlx::query_scalar(
        "DELETE FROM idempotency_keys
         WHERE tenant_id = $1 AND scope = $2 AND idempotency_key = md5($3)
         RETURNING response",
    )
    .bind(tenant)
    .bind(PORTEE)
    .bind(cible)
    .fetch_optional(&mut **op)
    .await?;
    let Some(serveur) = retenu else {
        return Ok(());
    };
    let decision = match resultat.status {
        StatutMutation::Applied => "client",
        _ => "server",
    };
    let ressource = match mutation.type_mutation.as_str() {
        module_attendance::TYPE_MUTATION => "attendance_record",
        _ => "mark",
    };
    op.auditer(
        "sync.conflict_resolved",
        ressource,
        None,
        Some(&serveur),
        Some(&json!({
            "decision": decision,
            "client_mutation_id": mutation.client_mutation_id,
            "client_recorded_at": mutation.recorded_at,
            "version": resultat.version,
            "value": mutation.payload,
        })),
    )
    .await
}
