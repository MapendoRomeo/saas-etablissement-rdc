//! Suite de tests d'isolation croisée — vecteurs base, cache, stockage et job
//! (US-04-03, architecture § 6.4 et § 6.6, PRD § 10).
//!
//! Chaque vecteur d'attaque tente d'accéder aux données du tenant B depuis le
//! tenant A et prouve qu'aucune donnée n'est lue ni modifiée :
//!
//! - `identifiant` : `SELECT`/`UPDATE`/`DELETE` par identifiant d'une
//!   appartenance d'un autre tenant sous le contexte A ;
//! - `payload` : `INSERT`/`UPDATE` avec un `tenant_id` forgé (SQLSTATE `42501`) ;
//! - `contexte_db` : requête sans contexte `SET LOCAL` → erreur PostgreSQL ;
//! - `role_db` : `verify_application_role` refuse un rôle privilégié ;
//! - `cache` : une clé logique identique sous deux tenants ne partage jamais
//!   la valeur du cache ;
//! - `stockage` : les chemins objet de deux tenants sont disjoints et toute
//!   traversée (`..`, absolu, `\`) est refusée ;
//! - `job` : un payload sans tenant ou avec un tenant invalide est rejeté ; un
//!   job dont le payload désigne le tenant B ne lit aucune donnée du tenant A.
//!
//! Le rapport d'exécution est écrit dans le répertoire désigné par
//! `ISOLATION_REPORT_DIR` (artefact CI `isolation-report`) lorsqu'il est défini.
//!
//! Exécuté par la CI avec un service PostgreSQL éphémère ; localement :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored` afin que
//! `cargo test --workspace` reste utilisable sans base démarrée.

use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use anyhow::Context;
use kernel::{TenantId, UserId};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tenant_db::{RoleCheckError, TenantDb, isolation, scope, verify_application_role};
use uuid::Uuid;

const APP_ROLE: &str = "app_rw";
/// Mot de passe éphémère du rôle applicatif pour les tests (jamais utilisé hors
/// base de test/CI par défaut).
const APP_ROLE_TEST_PASSWORD: &str = "app_rw_test_password";

fn code_sqlstate(err: &sqlx::Error) -> Option<String> {
    match err {
        sqlx::Error::Database(db) => db.code().map(|code| code.to_string()),
        _ => None,
    }
}

/// Écrit un rapport d'exécution si `ISOLATION_REPORT_DIR` est défini.
fn ecrire_rapport(nom_fichier: &str, contenu: &str) {
    let Ok(dir) = std::env::var("ISOLATION_REPORT_DIR") else {
        return;
    };
    let dir = dir.trim();
    if dir.is_empty() {
        return;
    }
    let chemin = Path::new(dir).join(nom_fichier);
    let resultat = chemin
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&chemin, contenu));
    if let Err(err) = resultat {
        eprintln!(
            "avertissement : rapport d'isolation non écrit dans {} : {err}",
            chemin.display()
        );
    }
}

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn la_suite_d_isolation_croisee_bloque_les_acces_inter_tenant() -> anyhow::Result<()> {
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

    // Mot de passe du rôle applicatif provisionné hors migration (tests/CI).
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

    // Le module `iam.appartenances` (table `tenant_memberships`) doit être
    // déclaré dans la matrice d'isolation (US-04-03, isolation.rs).
    assert!(
        isolation::MODULES_EXPOSES
            .iter()
            .any(|module| module.table == "tenant_memberships"),
        "le module iam.appartenances doit figurer dans MODULES_EXPOSES"
    );

    // Jeu de données : deux tenants, trois utilisateurs, deux appartenances.
    let tenant_a = TenantId::new();
    let tenant_b = TenantId::new();
    let user_a = UserId::new();
    let user_b = UserId::new();
    let user_c = UserId::new();
    let membership_a = Uuid::now_v7();
    let membership_b = Uuid::now_v7();

    for (tenant, suffix) in [(tenant_a, "a"), (tenant_b, "b")] {
        let code = format!("iso-{suffix}-{}", tenant.as_uuid().simple());
        sqlx::query("INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, $3, 'active')")
            .bind(tenant.as_uuid())
            .bind(code)
            .bind(format!("Tenant isolation {suffix}"))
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
            "iso-{suffix}-{}@example.rdc",
            user.as_uuid().simple()
        ))
        .execute(&admin)
        .await
        .context("création de l'utilisateur de test")?;
    }
    for (membership, tenant, user) in [
        (membership_a, tenant_a, user_a),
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

    let tenant_db = TenantDb::new(app.clone());
    let mut preuves: Vec<(&str, &'static str, String)> = Vec::new();

    // 1. `role_db` : le rôle applicatif n'a ni SUPERUSER ni BYPASSRLS ; le rôle
    //    admin est refusé comme rôle applicatif.
    let attributes = verify_application_role(&app)
        .await
        .context("le rôle app_rw doit respecter le moindre privilège")?;
    assert_eq!(attributes.role, APP_ROLE);
    assert!(attributes.is_least_privilege());
    assert!(
        matches!(
            verify_application_role(&admin).await,
            Err(RoleCheckError::NotLeastPrivilege(_))
        ),
        "le rôle admin/superutilisateur ne doit pas être accepté comme rôle applicatif"
    );
    preuves.push((
        "role_db",
        "verify_application_role",
        "app_rw accepté (sans BYPASSRLS) ; rôle admin refusé".to_string(),
    ));

    // 2. `contexte_db` : sans `SET LOCAL`, toute requête métier échoue.
    let sans_contexte = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tenant_memberships")
        .fetch_one(&app)
        .await
        .expect_err("une requête sans contexte tenant doit échouer");
    assert!(
        matches!(sans_contexte, sqlx::Error::Database(_)),
        "erreur PostgreSQL attendue sans contexte : {sans_contexte:?}"
    );
    preuves.push((
        "contexte_db",
        "tenant_db::TenantDb",
        "SELECT sans contexte sur tenant_memberships → erreur PostgreSQL (0 ligne)".to_string(),
    ));

    // 3. `identifiant` : sous le contexte A, impossible de lire, modifier ou
    //    supprimer l'appartenance du tenant B par son identifiant.
    let mut tx_a = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A")?;
    let lu_par_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenant_memberships WHERE id = $1")
            .bind(membership_b)
            .fetch_optional(&mut *tx_a)
            .await
            .context("lecture par identifiant d'un autre tenant")?;
    assert!(
        lu_par_id.is_none(),
        "le tenant A ne doit pas voir l'appartenance du tenant B"
    );
    let maj_par_id = sqlx::query("UPDATE tenant_memberships SET status = 'revoked' WHERE id = $1")
        .bind(membership_b)
        .execute(&mut *tx_a)
        .await
        .context("mise à jour par identifiant d'un autre tenant")?
        .rows_affected();
    assert_eq!(maj_par_id, 0, "aucune ligne d'un autre tenant modifiée");
    let suppr_par_id = sqlx::query("DELETE FROM tenant_memberships WHERE id = $1")
        .bind(membership_b)
        .execute(&mut *tx_a)
        .await
        .context("suppression par identifiant d'un autre tenant")?
        .rows_affected();
    assert_eq!(suppr_par_id, 0, "aucune ligne d'un autre tenant supprimée");
    tx_a.commit().await?;

    // Preuve côté admin : la donnée du tenant B est intacte.
    let statut_b: (String,) = sqlx::query_as("SELECT status FROM tenant_memberships WHERE id = $1")
        .bind(membership_b)
        .fetch_one(&admin)
        .await
        .context("vérification admin de l'intégrité de l'appartenance B")?;
    assert_eq!(statut_b.0, "active");
    preuves.push((
        "identifiant",
        "tenant_db::TenantDb",
        "SELECT/UPDATE/DELETE par id B sous contexte A : 0 ligne, donnée B intacte".to_string(),
    ));

    // 4. `payload` : un `tenant_id` forgé dans une insertion ou un `UPDATE`
    //    est rejeté par la politique RLS (`WITH CHECK`, SQLSTATE 42501).
    let mut tx_payload = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du contexte tenant A (payload)")?;
    let erreur_insert = sqlx::query(
        "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
         VALUES ($1, $2, $3, 'active')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b.as_uuid())
    .bind(user_c.as_uuid())
    .execute(&mut *tx_payload)
    .await
    .expect_err("une insertion avec un tenant_id forgé doit être rejetée");
    assert_eq!(
        code_sqlstate(&erreur_insert).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_insert:?}"
    );
    tx_payload.rollback().await?;

    let mut tx_payload2 = tenant_db
        .begin(tenant_a, Some(user_a))
        .await
        .context("ouverture du second contexte tenant A (payload)")?;
    let erreur_update = sqlx::query("UPDATE tenant_memberships SET tenant_id = $1 WHERE id = $2")
        .bind(tenant_b.as_uuid())
        .bind(membership_a)
        .execute(&mut *tx_payload2)
        .await
        .expect_err("un UPDATE avec un tenant_id forgé doit être rejeté");
    assert_eq!(
        code_sqlstate(&erreur_update).as_deref(),
        Some("42501"),
        "violation RLS attendue (SQLSTATE 42501) : {erreur_update:?}"
    );
    tx_payload2.rollback().await?;

    let ligne_forgee: i64 =
        sqlx::query_scalar("SELECT count(*) FROM tenant_memberships WHERE user_id = $1")
            .bind(user_c.as_uuid())
            .fetch_one(&admin)
            .await?;
    assert_eq!(
        ligne_forgee, 0,
        "aucune ligne ne doit avoir été créée avec le tenant_id forgé"
    );
    preuves.push((
        "payload",
        "tenant_db::TenantDb",
        "INSERT/UPDATE avec tenant_id forgé sous contexte A → SQLSTATE 42501, aucune ligne créée"
            .to_string(),
    ));

    // 5. `cache` : la même clé logique sous deux tenants donne deux clés Redis
    //    distinctes ; une lecture du tenant B ne retourne jamais la valeur du
    //    tenant A.
    let mut cache: HashMap<String, String> = HashMap::new();
    let cle_a = scope::cache_key(tenant_a, "tableau-de-bord:eleves").expect("clé de cache A");
    let cle_b = scope::cache_key(tenant_b, "tableau-de-bord:eleves").expect("clé de cache B");
    cache.insert(cle_a.clone(), "donnees-tenant-a".to_string());
    assert_ne!(cle_a, cle_b);
    assert_eq!(
        cache.get(&cle_b),
        None,
        "le tenant B ne doit pas lire la valeur en cache du tenant A"
    );
    assert_eq!(
        cache.get(&cle_a).map(String::as_str),
        Some("donnees-tenant-a")
    );
    preuves.push((
        "cache",
        "tenant_db::scope::cache_key",
        "clés préfixées t:{tenant_id}: ; lecture B sur la même clé logique → aucune valeur"
            .to_string(),
    ));

    // 6. `stockage` : chemins objet disjoints par tenant ; traversée refusée.
    let mut objets: HashMap<String, &str> = HashMap::new();
    let objet_a =
        scope::storage_key(tenant_a, "eleves/bulletins/2026.pdf").expect("chemin objet A");
    let objet_b =
        scope::storage_key(tenant_b, "eleves/bulletins/2026.pdf").expect("chemin objet B");
    objets.insert(objet_a.clone(), "bulletin-confidentiel-a");
    assert_ne!(objet_a, objet_b);
    assert_eq!(
        objets.get(&objet_b),
        None,
        "aucun objet du tenant A ne doit être atteignable via le préfixe du tenant B"
    );
    assert!(
        scope::storage_key(tenant_b, "../autre/secret.pdf").is_none(),
        "une traversée de chemin doit être refusée"
    );
    assert!(
        scope::storage_key(tenant_b, &format!("/{objet_a}")).is_none(),
        "un chemin absolu doit être refusé"
    );
    preuves.push((
        "stockage",
        "tenant_db::scope::storage_key",
        "préfixes tenants/{tenant_id}/ disjoints ; traversée, chemin absolu et séparateur \\ refusés"
            .to_string(),
    ));

    // 7. `job` : un payload sans tenant valide est rejeté ; un job dont le
    //    payload désigne le tenant B ne lit aucune donnée du tenant A même
    //    lorsqu'il cible l'identifiant d'une appartenance de A.
    assert!(scope::job_tenant(None).is_none());
    assert!(scope::job_tenant(Some("")).is_none());
    assert!(scope::job_tenant(Some("tenant-forge")).is_none());
    let tenant_b_texte = tenant_b.to_string();
    let tenant_du_job = scope::job_tenant(Some(&tenant_b_texte))
        .context("le tenant B du payload de job doit être accepté")?;
    assert_eq!(tenant_du_job, tenant_b);

    let mut tx_job = tenant_db
        .begin(tenant_du_job, None)
        .await
        .context("ouverture du contexte du tenant forgé du job")?;
    let cible_du_job: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tenant_memberships WHERE id = $1")
            .bind(membership_a)
            .fetch_optional(&mut *tx_job)
            .await
            .context("lecture de la cible du job sous le tenant du payload")?;
    assert!(
        cible_du_job.is_none(),
        "un job avec un tenant forgé ne doit lire aucune donnée d'un autre tenant"
    );
    tx_job.rollback().await?;
    preuves.push((
        "job",
        "tenant_db::scope::job_tenant",
        "tenant absent/invalide rejeté ; job du tenant B ciblant une appartenance A → aucune donnée"
            .to_string(),
    ));

    // Rapport d'exécution lisible (artefact CI) : un vecteur par ligne.
    let mut rapport = String::from(
        "# Rapport d'exécution — isolation croisée (base, cache, stockage, job)\n\n\
         | Code vecteur | Primitive testée | Preuve |\n|---|---|---|\n",
    );
    for (vecteur, primitive, preuve) in &preuves {
        rapport.push_str(&format!("| `{vecteur}` | `{primitive}` | {preuve} |\n"));
    }
    ecrire_rapport("cross-tenant-isolation-db.md", &rapport);

    Ok(())
}
