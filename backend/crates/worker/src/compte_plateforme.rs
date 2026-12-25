//! Accès à la plateforme (`SUPER_ADMIN`, `SUPER_COMPTABLE`), donnés et retirés par
//! l'exploitation avec le compte propriétaire de la base. L'application ne le permet
//! pas : au premier jour, personne ne pourrait inviter personne.
//!
//! Aucun mot de passe n'est créé ni affiché. La personne choisit le sien par « Mot
//! de passe oublié », ce qui prouve aussi son adresse ; le second facteur lui est
//! demandé à la première connexion.

use anyhow::{Context, bail, ensure};
use kernel::{TenantId, UserId};
use serde_json::json;
use socle::audit_matrice::{ACTION_PLATFORM_ACCESS_GRANTED, ACTION_PLATFORM_ACCESS_REVOKED};
use socle::journal_audit::{ContexteAudit, EntreeAudit, ecrire_evenement};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

/// Une session appartient toujours à un établissement : celui-ci accueille les
/// comptes de la plateforme et ne contient aucune donnée d'école.
const ESPACE: &str = "plateforme";
const NOM_ESPACE: &str = "Administration de la plateforme";

/// Donne un rôle de plateforme à une adresse, en créant son compte s'il manque.
/// Rend `false` si elle l'avait déjà.
pub async fn donner(pool: &PgPool, adresse: &str, role: &str) -> anyhow::Result<bool> {
    let adresse = iam::normalize_email(adresse).map_err(|err| anyhow::anyhow!("{err}"))?;
    ensure!(
        iam::ROLES_SAAS.contains(&role),
        "rôle inconnu : {}",
        iam::ROLES_SAAS.join(" ou ")
    );
    let mut tx = pool.begin().await.context("transaction impossible")?;
    let (espace, etat): (Uuid, String) = sqlx::query_as(
        "INSERT INTO tenants (id, code, name, status, activated_at)
         VALUES ($1, $2, $3, 'active', now())
         ON CONFLICT (code) DO UPDATE SET code = excluded.code
         RETURNING id, status",
    )
    .bind(TenantId::new().as_uuid())
    .bind(ESPACE)
    .bind(NOM_ESPACE)
    .fetch_one(&mut *tx)
    .await
    .context("espace de la plateforme")?;
    ensure!(
        etat == "active",
        "l'espace « {ESPACE} » est fermé ({etat}) : aucun compte ne pourrait s'y connecter"
    );
    contexte(&mut tx, espace).await?;

    // Un mot de passe que personne ne connaît, en attendant celui de la personne.
    let introuvable = format!("{}{}", Uuid::new_v4(), Uuid::new_v4());
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, $3, 'active')
         ON CONFLICT (lower(email)) DO NOTHING",
    )
    .bind(UserId::new().as_uuid())
    .bind(&adresse)
    .bind(crate::seed::hash_password(&introuvable)?)
    .execute(&mut *tx)
    .await
    .context("création du compte")?;
    let (compte, etat): (Uuid, String) =
        sqlx::query_as("SELECT id, status FROM users WHERE lower(email) = $1 FOR UPDATE")
            .bind(&adresse)
            .fetch_one(&mut *tx)
            .await
            .context("lecture du compte")?;
    match etat.as_str() {
        "active" => {}
        // Invité par une école, jamais venu : le lien envoyé prouvera son adresse.
        "invited" => {
            sqlx::query("UPDATE users SET status = 'active', updated_at = now() WHERE id = $1")
                .bind(compte)
                .execute(&mut *tx)
                .await
                .context("activation du compte")?;
        }
        _ => bail!("ce compte est désactivé ou verrouillé ({etat})"),
    }
    sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status, joined_at)
         VALUES ($1, $2, $3, 'active', now())
         ON CONFLICT (tenant_id, user_id) DO UPDATE SET status = 'active', updated_at = now()",
    )
    .bind(Uuid::now_v7())
    .bind(espace)
    .bind(compte)
    .execute(&mut *tx)
    .await
    .context("accès à l'espace de la plateforme")?;
    let donne = sqlx::query(
        "INSERT INTO global_role_assignments (user_id, role_code) VALUES ($1, $2)
         ON CONFLICT DO NOTHING",
    )
    .bind(compte)
    .bind(role)
    .execute(&mut *tx)
    .await
    .context("attribution du rôle")?
    .rows_affected()
        > 0;
    if donne {
        auditer(
            &mut tx,
            espace,
            compte,
            ACTION_PLATFORM_ACCESS_GRANTED,
            &[role],
        )
        .await?;
    }
    tx.commit().await.context("validation impossible")?;
    Ok(donne)
}

/// Retire tous les rôles de plateforme d'une adresse et ferme ses sessions. Le
/// compte reste : il peut appartenir à une école. Rend les rôles retirés.
pub async fn retirer(pool: &PgPool, adresse: &str) -> anyhow::Result<Vec<String>> {
    let adresse = iam::normalize_email(adresse).map_err(|err| anyhow::anyhow!("{err}"))?;
    let mut tx = pool.begin().await.context("transaction impossible")?;
    let compte: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE lower(email) = $1")
        .bind(&adresse)
        .fetch_optional(&mut *tx)
        .await
        .context("lecture du compte")?
        .context("aucun compte n'a cette adresse")?;
    let mut roles: Vec<String> = sqlx::query_scalar(
        "DELETE FROM global_role_assignments WHERE user_id = $1 RETURNING role_code",
    )
    .bind(compte)
    .fetch_all(&mut *tx)
    .await
    .context("retrait des rôles")?;
    roles.sort();
    if !roles.is_empty() {
        let espace: Uuid = sqlx::query_scalar("SELECT id FROM tenants WHERE code = $1")
            .bind(ESPACE)
            .fetch_optional(&mut *tx)
            .await
            .context("espace de la plateforme")?
            .context("l'espace « plateforme » n'existe pas : rôle donné autrement")?;
        contexte(&mut tx, espace).await?;
        sqlx::query(
            "UPDATE sessions SET status = 'revoked', revoked_at = now(),
                    revoked_reason = 'platform_access_revoked', version = version + 1
              WHERE user_id = $1 AND status = 'active'",
        )
        .bind(compte)
        .execute(&mut *tx)
        .await
        .context("fermeture des sessions")?;
        let retires: Vec<&str> = roles.iter().map(String::as_str).collect();
        auditer(
            &mut tx,
            espace,
            compte,
            ACTION_PLATFORM_ACCESS_REVOKED,
            &retires,
        )
        .await?;
    }
    tx.commit().await.context("validation impossible")?;
    Ok(roles)
}

async fn contexte(tx: &mut Transaction<'_, Postgres>, espace: Uuid) -> anyhow::Result<()> {
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(espace.to_string())
        .execute(&mut **tx)
        .await
        .context("contexte de l'espace de la plateforme")?;
    Ok(())
}

/// Sans acteur : c'est l'exploitation, dont l'hébergeur garde la trace.
async fn auditer(
    tx: &mut Transaction<'_, Postgres>,
    espace: Uuid,
    compte: Uuid,
    action: &str,
    roles: &[&str],
) -> anyhow::Result<()> {
    ecrire_evenement(
        tx,
        &ContexteAudit {
            tenant_id: espace,
            acteur: None,
            request_id: "exploitation",
            ip: None,
            appareil: None,
        },
        EntreeAudit {
            action,
            ressource_type: "user",
            ressource_id: Some(compte),
            avant: None,
            apres: None,
            metadata: &json!({ "roles": roles }),
        },
    )
    .await
    .context("journal d'audit")
}
