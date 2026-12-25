//! Wrapper d'accès PostgreSQL avec contexte tenant transactionnel (US-04-01,
//! architecture § 6.3).
//!
//! `TenantDb` est le point d'entrée des tables métier soumises à RLS : chaque
//! opération ouvre une transaction et positionne le contexte via
//! `set_config('app.tenant_id', ..., true)`, équivalent paramétré de
//! `SET LOCAL app.tenant_id = ...`. La portée est strictement transactionnelle :
//! au COMMIT ou au ROLLBACK, PostgreSQL réinitialise la valeur, ce qui empêche
//! toute fuite de contexte entre deux requêtes réutilisant la même connexion
//! du pool.
//!
//! Le rôle applicatif (`app_rw`) ne possède ni `SUPERUSER`, ni `BYPASSRLS`,
//! ni les tables ; [`verify_application_role`] contrôle ces attributs au
//! démarrage de l'API et du worker.

use std::fmt;
use std::ops::{Deref, DerefMut};

use kernel::{TenantId, UserId};
use sqlx::postgres::PgPool;
use sqlx::{PgConnection, Postgres, Transaction};

pub mod cache;
pub mod isolation;
pub mod jobs;
pub mod rate_limit;
mod redis;
pub mod scope;
pub mod storage;

pub use redis::verifier as verifier_redis;

/// Point d'accès aux tables métier soumises à la RLS.
#[derive(Debug, Clone)]
pub struct TenantDb {
    pool: PgPool,
}

impl TenantDb {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Accès au pool brut réservé aux tables de plateforme et aux sondes
    /// techniques ; les tables métier passent par [`TenantDb::begin`].
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Ouvre une transaction avec le contexte tenant positionné localement.
    ///
    /// Les valeurs `app.tenant_id` et `app.user_id` sont écrites avec
    /// `is_local = true` (équivalent `SET LOCAL`, paramètres liés) : elles
    /// disparaissent au COMMIT ou au ROLLBACK et ne fuient jamais vers une
    /// autre requête de la même connexion.
    pub async fn begin(
        &self,
        tenant_id: TenantId,
        user_id: Option<UserId>,
    ) -> Result<TenantTx<'_>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await?;
        let user = user_id.map(|id| id.to_string()).unwrap_or_default();
        sqlx::query("SELECT set_config('app.user_id', $1, true)")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        Ok(TenantTx { tx, tenant_id })
    }
}

/// Transaction portant le contexte tenant, limitée à sa durée de vie.
///
/// Si elle est abandonnée sans `commit`, SQLx déclenche le ROLLBACK et
/// PostgreSQL réinitialise le contexte local.
pub struct TenantTx<'a> {
    tx: Transaction<'a, Postgres>,
    tenant_id: TenantId,
}

impl TenantTx<'_> {
    /// Tenant courant de la transaction.
    pub fn tenant_id(&self) -> TenantId {
        self.tenant_id
    }

    /// Valide la transaction (le contexte tenant est alors réinitialisé).
    pub async fn commit(self) -> Result<(), sqlx::Error> {
        self.tx.commit().await
    }

    /// Annule la transaction (le contexte tenant est alors réinitialisé).
    pub async fn rollback(self) -> Result<(), sqlx::Error> {
        self.tx.rollback().await
    }
}

impl Deref for TenantTx<'_> {
    type Target = PgConnection;

    fn deref(&self) -> &Self::Target {
        &self.tx
    }
}

impl DerefMut for TenantTx<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.tx
    }
}

/// Attributs de privilège du rôle PostgreSQL courant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleAttributes {
    pub role: String,
    pub superuser: bool,
    pub bypass_rls: bool,
    pub create_role: bool,
    pub create_db: bool,
}

impl RoleAttributes {
    /// `true` si le rôle est acceptable pour l'application : ni superuser, ni
    /// `BYPASSRLS`, ni `CREATEROLE`/`CREATEDB`.
    pub fn is_least_privilege(&self) -> bool {
        !self.superuser && !self.bypass_rls && !self.create_role && !self.create_db
    }
}

/// Erreur de vérification du rôle applicatif.
#[derive(Debug)]
pub enum RoleCheckError {
    Database(sqlx::Error),
    NotLeastPrivilege(RoleAttributes),
}

impl fmt::Display for RoleCheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(err) => write!(f, "lecture des attributs du rôle impossible : {err}"),
            Self::NotLeastPrivilege(attributes) => write!(
                f,
                "le rôle PostgreSQL « {} » ne respecte pas le moindre privilège \
                 (SUPERUSER={}, BYPASSRLS={}, CREATEROLE={}, CREATEDB={}) : \
                 utiliser le rôle applicatif app_rw (APP_DATABASE_URL)",
                attributes.role,
                attributes.superuser,
                attributes.bypass_rls,
                attributes.create_role,
                attributes.create_db
            ),
        }
    }
}

impl std::error::Error for RoleCheckError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(err) => Some(err),
            Self::NotLeastPrivilege(_) => None,
        }
    }
}

impl From<sqlx::Error> for RoleCheckError {
    fn from(err: sqlx::Error) -> Self {
        Self::Database(err)
    }
}

/// Lit les attributs de privilège du rôle de la connexion.
pub async fn application_role_attributes(pool: &PgPool) -> Result<RoleAttributes, sqlx::Error> {
    let (role, superuser, bypass_rls, create_role, create_db): (String, bool, bool, bool, bool) =
        sqlx::query_as(
            "SELECT current_user::text, rolsuper, rolbypassrls, rolcreaterole, rolcreatedb
             FROM pg_roles
             WHERE rolname = current_user",
        )
        .fetch_one(pool)
        .await?;
    Ok(RoleAttributes {
        role,
        superuser,
        bypass_rls,
        create_role,
        create_db,
    })
}

/// Vérifie que le rôle applicatif ne peut pas contourner la RLS.
pub async fn verify_application_role(pool: &PgPool) -> Result<RoleAttributes, RoleCheckError> {
    let attributes = application_role_attributes(pool).await?;
    if attributes.is_least_privilege() {
        Ok(attributes)
    } else {
        Err(RoleCheckError::NotLeastPrivilege(attributes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_role_sans_bypass_rls_est_conforme() {
        let attributes = RoleAttributes {
            role: "app_rw".to_string(),
            superuser: false,
            bypass_rls: false,
            create_role: false,
            create_db: false,
        };
        assert!(attributes.is_least_privilege());
    }

    #[test]
    fn un_role_superuser_ou_bypass_rls_est_refuse() {
        for attributes in [
            RoleAttributes {
                role: "saas".to_string(),
                superuser: true,
                bypass_rls: false,
                create_role: false,
                create_db: false,
            },
            RoleAttributes {
                role: "app_rw".to_string(),
                superuser: false,
                bypass_rls: true,
                create_role: false,
                create_db: false,
            },
            RoleAttributes {
                role: "app_rw".to_string(),
                superuser: false,
                bypass_rls: false,
                create_role: true,
                create_db: false,
            },
            RoleAttributes {
                role: "app_rw".to_string(),
                superuser: false,
                bypass_rls: false,
                create_role: false,
                create_db: true,
            },
        ] {
            assert!(!attributes.is_least_privilege());
            let error = RoleCheckError::NotLeastPrivilege(attributes.clone());
            assert!(error.to_string().contains("moindre privilège"));
        }
    }
}
