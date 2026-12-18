//! Tests d'intégration PostgreSQL des clés et références intra-tenant (US-04-02).
//!
//! Exécuté par la CI avec un service PostgreSQL éphémère ; localement, après
//! `docker compose up -d` (rôle `app_rw` initialisé par le conteneur) :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored` afin que
//! `cargo test --workspace` reste utilisable sans base démarrée.
//!
//! SQL dynamique : les seuls fragments interpolés dans les requêtes DDL/DML
//! sont les constantes de compilation `SCHEMA_TEST` et `APP_ROLE` ; toutes les
//! valeurs sont transmises par paramètres liés (`$1`, `$2`, ...). `AssertSqlSafe`
//! documente cet audit exigé par SQLx 0.9.

use std::str::FromStr;

use anyhow::Context;
use kernel::{TenantId, UserId};
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use tenant_db::TenantDb;
use uuid::Uuid;

const APP_ROLE: &str = "app_rw";
/// Mot de passe éphémère du rôle applicatif pour les tests (jamais utilisé hors
/// base de test/CI par défaut).
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";
/// Schéma de test isolé reproduisant une relation parent/enfant entre deux
/// tables métier (aucune relation de ce type n'existe encore dans le schéma
/// métier) avec la clé primaire et la clé étrangère composites exigées.
const SCHEMA_TEST: &str = "test_intra_tenant";

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_cles_et_references_intra_tenant_rejettent_les_croisements() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL")?;

    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .context("connexion PostgreSQL (rôle admin) impossible")?;

    sqlx::migrate!("../../migrations")
        .run(&admin)
        .await
        .context("application des migrations")?;

    // Le mot de passe du rôle applicatif est provisionné hors migration ; en CI
    // le rôle admin est superutilisateur et peut le définir pour le test.
    sqlx::query("ALTER ROLE app_rw WITH LOGIN PASSWORD 'app_rw_test_password'")
        .execute(&admin)
        .await
        .context("provisionnement du mot de passe de test de app_rw")?;

    let options = PgConnectOptions::from_str(&database_url)
        .context("DATABASE_URL invalide")?
        .username(APP_ROLE)
        .password(APP_ROLE_TEST_PASSWORD);
    let app = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .context("connexion PostgreSQL avec le rôle applicatif app_rw impossible")?;

    preparer_schema_test(&admin).await?;

    // Données de base préparées avec le rôle admin (superutilisateur).
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let user_a = UserId::new();
    let user_b = UserId::new();
    let user_c = UserId::new();
    let membership_a = Uuid::now_v7();
    let membership_a2 = Uuid::now_v7();
    let membership_b = Uuid::now_v7();

    for (tenant, suffix) in [(tenant_a, "a"), (tenant_b, "b")] {
        let code = format!("keys-{suffix}-{}", tenant.as_uuid().simple());
        sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
            .bind(tenant.as_uuid())
            .bind(code)
            .bind(format!("Tenant clés {suffix}"))
            .execute(&admin)
            .await
            .context("création du tenant de test")?;
    }
    for (user, suffix) in [(user_a, "a"), (user_b, "b"), (user_c, "c")] {
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, status)
             VALUES ($1, $2, 'test-hash', 'active')",
        )
        .bind(user.as_uuid())
        .bind(format!(
            "keys-{suffix}-{}@example.rdc",
            user.as_uuid().simple()
        ))
        .execute(&admin)
        .await
        .context("création de l'utilisateur de test")?;
    }
    for (membership, tenant, user) in [
        (membership_a, tenant_a, user_a),
        (membership_a2, tenant_a, user_c),
        (membership_b, tenant_b, user_b),
    ] {
        sqlx::query(
            "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
             VALUES ($1, $2, $3, 'active')",
        )
        .bind(membership)
        .bind(tenant.as_uuid())
        .bind(user.as_uuid())
        .execute(&admin)
        .await
        .context("création de l'appartenance de test")?;
    }

    // 1. Une référence intra-tenant valide est acceptée.
    let detail_ok = Uuid::now_v7();
    inserer_detail(&admin, detail_ok, tenant_a, membership_a)
        .await
        .context("une référence intra-tenant valide doit être acceptée")?;

    // 2. Une référence croisée (enfant du tenant B pointant une appartenance
    //    du tenant A) est rejetée par la clé étrangère composite, même avec un
    //    rôle qui contourne la RLS (le contrôle est structurel).
    let cross_insert = Uuid::now_v7();
    let insert_error = inserer_detail(&admin, cross_insert, tenant_b, membership_a)
        .await
        .expect_err("une référence inter-tenant doit être rejetée par la clé étrangère");
    assert_eq!(
        code_sqlstate(&insert_error).as_deref(),
        Some("23503"),
        "violation de clé étrangère attendue (SQLSTATE 23503) : {insert_error:?}"
    );

    // 3. Un déplacement de l'enfant vers un autre tenant casse la référence et
    //    est rejeté par la même clé étrangère.
    let update_error = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {SCHEMA_TEST}.appartenance_detail SET tenant_id = $1 WHERE id = $2"
    )))
    .bind(tenant_b.as_uuid())
    .bind(detail_ok)
    .execute(&admin)
    .await
    .expect_err("un déplacement inter-tenant doit être rejeté par la clé étrangère");
    assert_eq!(
        code_sqlstate(&update_error).as_deref(),
        Some("23503"),
        "violation de clé étrangère attendue (SQLSTATE 23503) : {update_error:?}"
    );

    // 4. La clé primaire composite (tenant_id, id) interdit les doublons dans
    //    un même tenant.
    let duplicate_error = inserer_detail(&admin, detail_ok, tenant_a, membership_a2)
        .await
        .expect_err("la clé primaire (tenant_id, id) doit refuser un doublon");
    assert_eq!(
        code_sqlstate(&duplicate_error).as_deref(),
        Some("23505"),
        "violation d'unicité attendue (SQLSTATE 23505) : {duplicate_error:?}"
    );

    // 5. Sous le rôle applicatif avec le contexte du tenant B, une ligne dont le
    //    tenant correspond au contexte (WITH CHECK satisfait) mais qui référence
    //    une appartenance du tenant A est rejetée par la clé étrangère : la RLS
    //    n'est pas le seul rempart.
    let tenant_db = TenantDb::new(app.clone());
    let mut tx_b = tenant_db
        .begin(tenant_b, Some(user_b))
        .await
        .context("ouverture du contexte tenant B")?;
    let cross_app = Uuid::now_v7();
    let cross_error = inserer_detail(&mut *tx_b, cross_app, tenant_b, membership_a)
        .await
        .expect_err("une référence inter-tenant doit être rejetée sous le rôle applicatif");
    assert_eq!(
        code_sqlstate(&cross_error).as_deref(),
        Some("23503"),
        "violation de clé étrangère attendue (SQLSTATE 23503) : {cross_error:?}"
    );
    tx_b.rollback().await?;

    // 6. La même insertion avec une appartenance du tenant courant est acceptée
    //    sous le rôle applicatif.
    let mut tx_b2 = tenant_db
        .begin(tenant_b, Some(user_b))
        .await
        .context("ouverture du second contexte tenant B")?;
    inserer_detail(&mut *tx_b2, Uuid::now_v7(), tenant_b, membership_b)
        .await
        .context("référence intra-tenant valide sous le rôle applicatif")?;
    tx_b2.commit().await?;

    // Nettoyage du schéma de test.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {SCHEMA_TEST} CASCADE"
    )))
    .execute(&admin)
    .await
    .context("nettoyage du schéma de test")?;

    Ok(())
}

/// Crée le schéma de test isolé : table enfant de `tenant_memberships` avec
/// clé primaire composite `(tenant_id, id)` et clé étrangère composite
/// `(tenant_id, membership_id) → tenant_memberships (tenant_id, id)`, RLS
/// activée/forcée et politique `tenant_isolation`, accès accordé à `app_rw`.
async fn preparer_schema_test(admin: &PgPool) -> anyhow::Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {SCHEMA_TEST} CASCADE"
    )))
    .execute(admin)
    .await
    .context("suppression du schéma de test précédent")?;
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {SCHEMA_TEST}")))
        .execute(admin)
        .await
        .context("création du schéma de test")?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE TABLE {SCHEMA_TEST}.appartenance_detail (
            id            uuid NOT NULL,
            tenant_id     uuid NOT NULL,
            membership_id uuid NOT NULL,
            PRIMARY KEY (tenant_id, id),
            CONSTRAINT appartenance_detail_membership_fk
                FOREIGN KEY (tenant_id, membership_id)
                REFERENCES public.tenant_memberships (tenant_id, id)
        )"
    )))
    .execute(admin)
    .await
    .context("création de la table enfant de test")?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "ALTER TABLE {SCHEMA_TEST}.appartenance_detail ENABLE ROW LEVEL SECURITY"
    )))
    .execute(admin)
    .await
    .context("activation de la RLS sur la table de test")?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "ALTER TABLE {SCHEMA_TEST}.appartenance_detail FORCE ROW LEVEL SECURITY"
    )))
    .execute(admin)
    .await
    .context("forçage de la RLS sur la table de test")?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE POLICY tenant_isolation ON {SCHEMA_TEST}.appartenance_detail
             USING (tenant_id = current_setting('app.tenant_id')::uuid)
             WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid)"
    )))
    .execute(admin)
    .await
    .context("politique RLS de la table de test")?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "GRANT USAGE ON SCHEMA {SCHEMA_TEST} TO {APP_ROLE}"
    )))
    .execute(admin)
    .await
    .context("privilège d'usage du schéma de test")?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON {SCHEMA_TEST}.appartenance_detail TO {APP_ROLE}"
    )))
    .execute(admin)
    .await
    .context("privilèges sur la table enfant de test")?;
    Ok(())
}

async fn inserer_detail<'e, E>(
    executor: E,
    id: Uuid,
    tenant: TenantId,
    membership: Uuid,
) -> Result<(), sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO {SCHEMA_TEST}.appartenance_detail (id, tenant_id, membership_id)
         VALUES ($1, $2, $3)"
    )))
    .bind(id)
    .bind(tenant.as_uuid())
    .bind(membership)
    .execute(executor)
    .await
    .map(|_| ())
}
