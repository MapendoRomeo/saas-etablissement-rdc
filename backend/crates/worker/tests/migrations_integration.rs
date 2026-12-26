//! Test d'intégration PostgreSQL des migrations (EN-01-02).
//!
//! Exécuté par la CI avec un service PostgreSQL éphémère ; localement, après
//! `docker compose up -d` :
//!
//! ```bash
//! cd backend
//! cargo test --workspace --all-targets -- --include-ignored
//! ```
//!
//! Le test est ignoré par défaut sans `--include-ignored` afin que
//! `cargo test --workspace` reste utilisable sans base démarrée.

use std::str::FromStr;

use anyhow::Context;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

/// Tables sans `tenant_id` isolé par RLS : le rôle applicatif n'y a aucun
/// privilège direct, il passe par des fonctions qui revérifient les droits.
const TABLES_PLATEFORME: &[&str] = &[
    "_sqlx_migrations",
    "tenants",
    "users",
    "login_throttles",
    "email_verifications",
    "sessions",
    "session_refresh_history",
    "password_reset_tokens",
    "global_role_assignments",
    "mfa_credentials",
    "mfa_recovery_codes",
    "mfa_challenges",
    "mfa_replacements",
    "permissions",
    "system_roles",
    "system_role_permissions",
    "saas_roles",
    "saas_role_permissions",
    "outbox_events",
    "worker_heartbeat",
    "saas_modules",
    "saas_plans",
    "saas_plan_modules",
    "saas_subscriptions",
    "saas_subscription_modules",
    "saas_subscription_events",
    "saas_document_sequences",
    "saas_invoices",
    "saas_exchange_rates",
    "saas_payments",
    "saas_credit_notes",
    "support_access_grants",
    "school_applications",
    "saas_settings",
    "saas_expenses",
    "saas_messages",
    "saas_message_schools",
];

#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn les_migrations_creent_le_socle_et_sont_idempotentes() -> anyhow::Result<()> {
    let database_url = std::env::var("DATABASE_URL")
        .context("DATABASE_URL doit être défini pour le test d'intégration PostgreSQL")?;

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .context("connexion PostgreSQL impossible pour le test d'intégration")?;

    worker::migrations::appliquer(&pool)
        .await
        .context("première application des migrations")?;
    worker::migrations::appliquer(&pool)
        .await
        .context("seconde application des migrations (idempotence)")?;

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name FROM information_schema.tables
         WHERE table_schema = 'public'
         ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await?;

    for expected in [
        "_sqlx_migrations",
        "tenants",
        "users",
        "tenant_memberships",
        "tenant_invitations",
        "audit_events",
        "login_throttles",
        "email_verifications",
        "sessions",
        "session_refresh_history",
        "password_reset_tokens",
        "global_role_assignments",
        "mfa_credentials",
        "mfa_recovery_codes",
        "mfa_challenges",
        "permissions",
        "system_roles",
        "system_role_permissions",
        "saas_roles",
        "saas_role_permissions",
        "custom_roles",
        "custom_role_permissions",
        "custom_role_scopes",
        "tenant_education_levels",
        "membership_role_assignments",
        "membership_role_scopes",
    ] {
        assert!(
            tables.iter().any(|table| table == expected),
            "table attendue absente : {expected}"
        );
    }

    let email_index: Option<String> = sqlx::query_scalar(
        "SELECT indexname FROM pg_indexes
         WHERE schemaname = 'public' AND indexname = 'users_email_lower_unique'",
    )
    .fetch_optional(&pool)
    .await?;
    assert_eq!(email_index.as_deref(), Some("users_email_lower_unique"));

    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await?;
    assert!(applied >= 1, "au moins une migration doit être consignée");

    verifier_couverture_rls(&pool).await?;
    verifier_cles_intra_tenant(&pool).await?;
    verifier_modules_isoles(&pool).await?;
    verifier_fonctions_iam(&pool).await?;

    Ok(())
}

/// Garde-fou des chemins applicatifs IAM (US-02-01, US-02-02, US-02-03,
/// US-02-04, US-02-05, US-02-06, US-02-07, US-02-08, US-03-01, US-03-05,
/// US-05-01, US-05-02) : les
/// fonctions `SECURITY DEFINER` `iam_*` vers les tables de plateforme, le
/// catalogue de permissions / rôles et le cycle de vie des membres existent,
/// sont exécutables par `app_rw` et jamais par `PUBLIC`.
async fn verifier_fonctions_iam(pool: &PgPool) -> anyhow::Result<()> {
    for (nom, signature) in [
        ("iam_trouver_utilisateur", "iam_trouver_utilisateur(text)"),
        (
            "iam_creer_utilisateur",
            "iam_creer_utilisateur(uuid, text, text)",
        ),
        (
            "iam_activer_utilisateur",
            "iam_activer_utilisateur(uuid, text)",
        ),
        ("iam_etat_tenant", "iam_etat_tenant(uuid)"),
        (
            "iam_credentials_utilisateur",
            "iam_credentials_utilisateur(text)",
        ),
        (
            "iam_appartenances_utilisateur",
            "iam_appartenances_utilisateur(uuid)",
        ),
        (
            "iam_marquer_connexion_utilisateur",
            "iam_marquer_connexion_utilisateur(uuid)",
        ),
        (
            "iam_secondes_verrou_connexion",
            "iam_secondes_verrou_connexion(text)",
        ),
        (
            "iam_enregistrer_echec_connexion",
            "iam_enregistrer_echec_connexion(text)",
        ),
        (
            "iam_reinitialiser_throttle_connexion",
            "iam_reinitialiser_throttle_connexion(text)",
        ),
        (
            "iam_preparer_verification_email",
            "iam_preparer_verification_email(uuid, text, integer)",
        ),
        (
            "iam_consommer_verification_email",
            "iam_consommer_verification_email(text)",
        ),
        (
            "iam_autoriser_acces_tenant",
            "iam_autoriser_acces_tenant(uuid, uuid)",
        ),
        (
            "iam_creer_session",
            "iam_creer_session(uuid, uuid, uuid, uuid, text, integer, text, text)",
        ),
        (
            "iam_session_valide",
            "iam_session_valide(uuid, uuid, uuid, bigint)",
        ),
        (
            "iam_revoquer_session",
            "iam_revoquer_session(uuid, uuid, text)",
        ),
        (
            "iam_rafraichir_session",
            "iam_rafraichir_session(text, text)",
        ),
        ("iam_lister_sessions", "iam_lister_sessions(uuid, uuid)"),
        (
            "iam_revoquer_autres_sessions",
            "iam_revoquer_autres_sessions(uuid, uuid, text)",
        ),
        ("iam_appareils_precedents", "iam_appareils_precedents(uuid)"),
        ("etablissements_actifs", "etablissements_actifs(text)"),
        ("etablissements_tous", "etablissements_tous()"),
        ("outbox_mesurer", "outbox_mesurer()"),
        ("worker_battre", "worker_battre()"),
        ("worker_dernier_battement", "worker_dernier_battement()"),
        (
            "iam_preparer_reinitialisation_mot_de_passe",
            "iam_preparer_reinitialisation_mot_de_passe(uuid, text, integer)",
        ),
        (
            "iam_consommer_reinitialisation_mot_de_passe",
            "iam_consommer_reinitialisation_mot_de_passe(text, text)",
        ),
        (
            "iam_prouver_adresse_par_invitation",
            "iam_prouver_adresse_par_invitation(text, text)",
        ),
        (
            "iam_empreinte_mot_de_passe",
            "iam_empreinte_mot_de_passe(uuid)",
        ),
        ("iam_etat_mfa_utilisateur", "iam_etat_mfa_utilisateur(uuid)"),
        (
            "iam_preparer_enrolement_mfa",
            "iam_preparer_enrolement_mfa(uuid, text)",
        ),
        (
            "iam_confirmer_enrolement_mfa",
            "iam_confirmer_enrolement_mfa(uuid, bigint, text[])",
        ),
        (
            "iam_charger_mfa_utilisateur",
            "iam_charger_mfa_utilisateur(uuid)",
        ),
        (
            "iam_consommer_step_mfa",
            "iam_consommer_step_mfa(uuid, bigint)",
        ),
        (
            "iam_consommer_code_secours",
            "iam_consommer_code_secours(uuid, text)",
        ),
        (
            "iam_creer_defi_mfa",
            "iam_creer_defi_mfa(text, uuid, integer)",
        ),
        ("iam_defi_mfa_valide", "iam_defi_mfa_valide(text, uuid)"),
        (
            "iam_consommer_defi_mfa",
            "iam_consommer_defi_mfa(text, uuid)",
        ),
        (
            "iam_preparer_remplacement_mfa",
            "iam_preparer_remplacement_mfa(uuid, uuid, uuid, text)",
        ),
        (
            "iam_secret_remplacement_mfa",
            "iam_secret_remplacement_mfa(uuid, uuid, uuid)",
        ),
        (
            "iam_confirmer_remplacement_mfa",
            "iam_confirmer_remplacement_mfa(uuid, uuid, uuid, text, bigint, text[])",
        ),
        (
            "iam_renouveler_codes_secours",
            "iam_renouveler_codes_secours(uuid, text[])",
        ),
        (
            "iam_autoriser_remplacement_mfa",
            "iam_autoriser_remplacement_mfa(uuid, text, text, integer)",
        ),
        (
            "iam_lire_lien_remplacement_mfa",
            "iam_lire_lien_remplacement_mfa(text)",
        ),
        (
            "iam_premieres_invitations",
            "iam_premieres_invitations(uuid, uuid[])",
        ),
        (
            "iam_changer_mot_de_passe",
            "iam_changer_mot_de_passe(uuid, uuid, text, text)",
        ),
        (
            "iam_lister_permissions_tenant",
            "iam_lister_permissions_tenant()",
        ),
        ("iam_lister_roles_systeme", "iam_lister_roles_systeme()"),
        (
            "iam_lister_membres_tenant",
            "iam_lister_membres_tenant(uuid)",
        ),
        ("iam_lire_membre", "iam_lire_membre(uuid, uuid)"),
        (
            "iam_lister_sessions_membre",
            "iam_lister_sessions_membre(uuid, uuid, uuid)",
        ),
        (
            "iam_revoquer_sessions_membre",
            "iam_revoquer_sessions_membre(uuid, uuid, uuid, text)",
        ),
        (
            "iam_permissions_globales_utilisateur",
            "iam_permissions_globales_utilisateur(uuid)",
        ),
        (
            "iam_creer_tenant_plateforme",
            "iam_creer_tenant_plateforme(uuid, text, text, text, text, text, uuid)",
        ),
        (
            "iam_lister_tenants_plateforme",
            "iam_lister_tenants_plateforme(uuid)",
        ),
        (
            "iam_transitionner_tenant_plateforme",
            "iam_transitionner_tenant_plateforme(uuid, text, text, uuid)",
        ),
        (
            "saas_deposer_demande",
            "saas_deposer_demande(uuid, text, text, text, text[], text, text, text, integer, \
             text, text, text, text, text, integer)",
        ),
        (
            "saas_renvoyer_suivi",
            "saas_renvoyer_suivi(text, text, text, integer, integer)",
        ),
        ("saas_repondre_demande", "saas_repondre_demande(text, text)"),
        ("saas_suivre_demande", "saas_suivre_demande(text)"),
        ("saas_demandes", "saas_demandes(uuid)"),
        (
            "saas_doublons_demandes",
            "saas_doublons_demandes(uuid, uuid[])",
        ),
        (
            "saas_trancher_demande",
            "saas_trancher_demande(uuid, uuid, bigint, text, text, uuid)",
        ),
        ("saas_effacer_demandes", "saas_effacer_demandes(integer)"),
        ("bulletin_a_verifier", "bulletin_a_verifier(uuid)"),
    ] {
        let securite_definisseur: Option<bool> = sqlx::query_scalar(
            "SELECT p.prosecdef
             FROM pg_proc p
             JOIN pg_namespace n ON n.oid = p.pronamespace
             WHERE n.nspname = 'public' AND p.proname = $1",
        )
        .bind(nom)
        .fetch_optional(pool)
        .await?;
        assert_eq!(
            securite_definisseur,
            Some(true),
            "fonction SECURITY DEFINER attendue absente ou non conforme : {nom}"
        );

        let execute_app_rw: bool =
            sqlx::query_scalar("SELECT has_function_privilege('app_rw', $1, 'EXECUTE')")
                .bind(signature)
                .fetch_one(pool)
                .await?;
        assert!(execute_app_rw, "app_rw doit pouvoir exécuter {signature}");

        let execute_public: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1
                 FROM pg_proc p
                 JOIN pg_namespace n ON n.oid = p.pronamespace,
                 LATERAL aclexplode(COALESCE(p.proacl, acldefault('f', p.proowner))) AS a
                 WHERE n.nspname = 'public'
                   AND p.proname = $1
                   AND a.grantee = 0
                   AND a.privilege_type = 'EXECUTE'
             )",
        )
        .bind(nom)
        .fetch_one(pool)
        .await?;
        assert!(!execute_public, "PUBLIC ne doit pas exécuter {signature}");
    }

    // `login_throttles`, `email_verifications`, `sessions`,
    // `session_refresh_history`, `password_reset_tokens`, les tables MFA
    // (`global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`,
    // `mfa_challenges`) et le catalogue de permissions / rôles (US-03-01 :
    // `permissions`, `system_roles`, `system_role_permissions`, `saas_roles`,
    // `saas_role_permissions`) sont des tables de plateforme : aucun privilège
    // direct pour `app_rw`, uniquement les fonctions `iam_*` ci-dessus.
    for table in [
        "login_throttles",
        "email_verifications",
        "sessions",
        "session_refresh_history",
        "password_reset_tokens",
        "global_role_assignments",
        "mfa_credentials",
        "mfa_recovery_codes",
        "mfa_challenges",
        "mfa_replacements",
        "permissions",
        "system_roles",
        "system_role_permissions",
        "saas_roles",
        "saas_role_permissions",
        "school_applications",
        "saas_settings",
        "saas_expenses",
        "saas_messages",
        "saas_message_schools",
    ] {
        for privilege in ["SELECT", "INSERT", "UPDATE", "DELETE"] {
            let accorde: bool = sqlx::query_scalar("SELECT has_table_privilege('app_rw', $1, $2)")
                .bind(table)
                .bind(privilege)
                .fetch_one(pool)
                .await?;
            assert!(
                !accorde,
                "app_rw ne doit pas avoir le privilège {privilege} sur {table}"
            );
        }
    }
    Ok(())
}

/// Garde-fou de la matrice d'isolation croisée (US-04-03, architecture § 6.6) :
/// chaque table métier de `public` doit être déclarée dans
/// `tenant_db::isolation::MODULES_EXPOSES` avec ses tests d'isolation. Une
/// nouvelle table métier non déclarée fait échouer ce test en CI, donc la
/// fusion.
async fn verifier_modules_isoles(pool: &PgPool) -> anyhow::Result<()> {
    let tables_metier: Vec<String> = sqlx::query_scalar(
        "SELECT c.relname
         FROM pg_class c
         JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public'
           AND c.relkind IN ('r', 'p')
         ORDER BY c.relname",
    )
    .fetch_all(pool)
    .await?;
    let tables_metier: Vec<String> = tables_metier
        .into_iter()
        .filter(|table| !TABLES_PLATEFORME.contains(&table.as_str()))
        .collect();
    assert!(
        !tables_metier.is_empty(),
        "au moins une table métier doit exister (tenant_memberships)"
    );

    for table in &tables_metier {
        let module = tenant_db::isolation::MODULES_EXPOSES
            .iter()
            .find(|module| module.table == table.as_str())
            .with_context(|| {
                format!(
                    "table métier « {table} » absente de MODULES_EXPOSES : déclarer le module \
                     et ses tests d'isolation croisée (docs/security/isolation-coverage.md)"
                )
            })?;
        assert!(
            !module.code.trim().is_empty() && !module.tests.trim().is_empty(),
            "le module {} doit renseigner un code et ses fichiers de tests d'isolation",
            module.code
        );
    }

    for module in tenant_db::isolation::MODULES_EXPOSES {
        assert!(
            tables_metier.iter().any(|table| table == module.table),
            "le module {} référence la table inconnue {}",
            module.code,
            module.table
        );
    }

    Ok(())
}

/// Garde-fou des clés et références intra-tenant (US-04-02, architecture
/// § 6.3) : chaque table métier expose une clé primaire ou unique
/// `(tenant_id, id)` cible des clés étrangères composites, et chaque clé
/// étrangère entre deux tables métier inclut `tenant_id` (aligné sur la
/// colonne `tenant_id` parente) et référence `(tenant_id, id)`. Les clés
/// étrangères vers une table de plateforme (`tenants`, `users`) sont exemptées :
/// leur cible n'appartient pas à un tenant. Une nouvelle relation métier qui
/// omettrait le tenant fait échouer ce test en CI.
async fn verifier_cles_intra_tenant(pool: &PgPool) -> anyhow::Result<()> {
    let tables_metier: Vec<String> = sqlx::query_scalar(
        "SELECT c.relname
         FROM pg_class c
         JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public'
           AND c.relkind IN ('r', 'p')
         ORDER BY c.relname",
    )
    .fetch_all(pool)
    .await?;
    let tables_metier: Vec<String> = tables_metier
        .into_iter()
        .filter(|table| !TABLES_PLATEFORME.contains(&table.as_str()))
        .collect();
    assert!(
        tables_metier
            .iter()
            .any(|table| table == "tenant_memberships"),
        "la table de jointure tenant_memberships doit être couverte par les clés intra-tenant"
    );

    for table in &tables_metier {
        let cles: Vec<(String, Vec<String>)> = sqlx::query_as(
            "SELECT con.conname::text,
                    ARRAY(
                        SELECT a.attname::text
                        FROM unnest(con.conkey) AS k(attnum)
                        JOIN pg_attribute a
                          ON a.attrelid = con.conrelid AND a.attnum = k.attnum
                        ORDER BY a.attname
                    )
             FROM pg_constraint con
             JOIN pg_class t ON t.oid = con.conrelid
             JOIN pg_namespace n ON n.oid = t.relnamespace
             WHERE n.nspname = 'public'
               AND t.relname = $1
               AND con.contype IN ('p', 'u')",
        )
        .bind(table)
        .fetch_all(pool)
        .await?;
        let cible_composite = cles.iter().any(|(_, colonnes)| {
            let mut triees = colonnes.clone();
            triees.sort();
            triees == ["id".to_string(), "tenant_id".to_string()]
        });
        assert!(
            cible_composite,
            "la table métier {table} doit porter une clé primaire ou unique (tenant_id, id) — clés trouvées : {cles:?}"
        );
    }

    type RelationEtrangere = (
        String,
        String,
        String,
        Vec<String>,
        Vec<String>,
        Vec<String>,
    );
    let relations: Vec<RelationEtrangere> = sqlx::query_as(
        "SELECT con.conname::text,
                ct.relname::text,
                pt.relname::text,
                ARRAY(
                    SELECT a.attname::text
                    FROM unnest(con.conkey) WITH ORDINALITY AS k(attnum, ord)
                    JOIN pg_attribute a
                      ON a.attrelid = con.conrelid AND a.attnum = k.attnum
                    ORDER BY k.ord
                ),
                ARRAY(
                    SELECT a.attname::text
                    FROM unnest(con.confkey) WITH ORDINALITY AS k(attnum, ord)
                    JOIN pg_attribute a
                      ON a.attrelid = con.confrelid AND a.attnum = k.attnum
                    ORDER BY k.ord
                ),
                ARRAY(
                    SELECT a.attname::text
                    FROM unnest(con.conkey, con.confkey) AS k(enfant, parent)
                    JOIN pg_attribute a
                      ON a.attrelid = con.conrelid AND a.attnum = k.enfant
                    JOIN pg_attribute p
                      ON p.attrelid = con.confrelid AND p.attnum = k.parent
                    WHERE p.attname NOT IN ('id', 'tenant_id') AND NOT a.attnotnull
                )
         FROM pg_constraint con
         JOIN pg_class ct ON ct.oid = con.conrelid
         JOIN pg_namespace cn ON cn.oid = ct.relnamespace
         JOIN pg_class pt ON pt.oid = con.confrelid
         JOIN pg_namespace pn ON pn.oid = pt.relnamespace
         WHERE con.contype = 'f'
           AND cn.nspname = 'public'
           AND pn.nspname = 'public'",
    )
    .fetch_all(pool)
    .await?;

    for (nom, enfant, parent, colonnes_enfant, colonnes_parent, facultatives) in &relations {
        if TABLES_PLATEFORME.contains(&enfant.as_str())
            || TABLES_PLATEFORME.contains(&parent.as_str())
        {
            continue;
        }
        assert_eq!(
            colonnes_enfant.len(),
            colonnes_parent.len(),
            "clé étrangère {nom} ({enfant} → {parent}) : nombre de colonnes incohérent"
        );
        let position_enfant = colonnes_enfant
            .iter()
            .position(|colonne| colonne == "tenant_id");
        let position_parent = colonnes_parent
            .iter()
            .position(|colonne| colonne == "tenant_id");
        assert!(
            position_enfant.is_some() && position_enfant == position_parent,
            "la clé étrangère {nom} ({enfant} → {parent}) doit inclure tenant_id aligné sur la colonne tenant_id parente (enfant {colonnes_enfant:?}, parent {colonnes_parent:?})"
        );
        // Une colonne de plus (l'année scolaire) resserre la clé, à condition
        // d'être obligatoire : vide, elle désactiverait tout le contrôle.
        assert!(
            colonnes_parent.iter().any(|colonne| colonne == "id") && facultatives.is_empty(),
            "la clé étrangère {nom} ({enfant} → {parent}) doit référencer (tenant_id, id), et ses \
             autres colonnes être obligatoires (facultatives : {facultatives:?})"
        );
    }

    Ok(())
}

/// Garde-fou de couverture RLS (US-04-01, architecture § 6.3) : toute table
/// métier (hors tables de plateforme explicitement autorisées) doit avoir
/// `tenant_id NOT NULL`, RLS activée ET forcée, et une politique échouant sans
/// contexte. Un nouveau module qui ajouterait une table sans RLS fait échouer
/// ce test en CI.
async fn verifier_couverture_rls(pool: &PgPool) -> anyhow::Result<()> {
    // Tables de plateforme : `tenants` (racine), `users` (compte global),
    // `login_throttles` (compteurs de connexion globaux, sans PII),
    // `email_verifications` (jetons de vérification hachés),
    // `password_reset_tokens` (jetons de réinitialisation hachés), `sessions`
    // (sessions scopées tenant, hachage du refresh seul) et la table technique
    // de SQLx. Elles ne sont jamais accordées à `app_rw` sans chemin
    // applicatif explicite (test d'intégration tenant-db).
    let tables_metier: Vec<String> = sqlx::query_scalar(
        "SELECT c.relname
         FROM pg_class c
         JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public'
           AND c.relkind IN ('r', 'p')
         ORDER BY c.relname",
    )
    .fetch_all(pool)
    .await?;
    let tables_metier: Vec<String> = tables_metier
        .into_iter()
        .filter(|table| !TABLES_PLATEFORME.contains(&table.as_str()))
        .collect();

    assert!(
        tables_metier
            .iter()
            .any(|table| table == "tenant_memberships"),
        "la table de jointure tenant_memberships doit être couverte par la RLS"
    );

    for table in &tables_metier {
        let nullable: Option<String> = sqlx::query_scalar(
            "SELECT is_nullable
             FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = $1 AND column_name = 'tenant_id'",
        )
        .bind(table)
        .fetch_optional(pool)
        .await?;
        assert_eq!(
            nullable.as_deref(),
            Some("NO"),
            "la table métier {table} doit avoir tenant_id NOT NULL"
        );

        let (rls_active, rls_forcee): (bool, bool) = sqlx::query_as(
            "SELECT c.relrowsecurity, c.relforcerowsecurity
             FROM pg_class c
             JOIN pg_namespace n ON n.oid = c.relnamespace
             WHERE n.nspname = 'public' AND c.relname = $1",
        )
        .bind(table)
        .fetch_one(pool)
        .await?;
        assert!(rls_active, "RLS non activée sur la table métier {table}");
        assert!(rls_forcee, "RLS non forcée sur la table métier {table}");

        // Le propriétaire des tables (migrations, sauvegardes, fonctions SECURITY
        // DEFINER) lit toutes les écoles, et lui seul (migration 0031).
        let ouverte_au_seul_proprietaire: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM pg_policy p
                 JOIN pg_class c ON c.oid = p.polrelid
                 WHERE c.oid = to_regclass('public.' || quote_ident($1))
                   AND p.polname = 'proprietaire'
                   AND p.polroles = ARRAY[c.relowner])",
        )
        .bind(table)
        .fetch_one(pool)
        .await?;
        assert!(
            ouverte_au_seul_proprietaire,
            "la table métier {table} doit passer par isoler_table (politique proprietaire)"
        );

        let politiques: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT policyname, qual, with_check
             FROM pg_policies
             WHERE schemaname = 'public' AND tablename = $1 AND policyname <> 'proprietaire'",
        )
        .bind(table)
        .fetch_all(pool)
        .await?;
        assert!(
            !politiques.is_empty(),
            "aucune politique RLS sur la table métier {table}"
        );
        for (nom, qual, with_check) in &politiques {
            assert!(
                qual.as_deref()
                    .is_some_and(|expr| expr.contains("app.tenant_id")),
                "la politique {nom} de {table} doit filtrer sur app.tenant_id"
            );
            assert!(
                with_check
                    .as_deref()
                    .is_some_and(|expr| expr.contains("app.tenant_id")),
                "la politique {nom} de {table} doit contrôler les écritures via app.tenant_id"
            );
        }
    }

    // Rôle applicatif : LOGIN, sans SUPERUSER/CREATEROLE/CREATEDB/BYPASSRLS,
    // et jamais propriétaire des tables métier.
    let role: Option<(bool, bool, bool, bool, bool)> = sqlx::query_as(
        "SELECT rolsuper, rolbypassrls, rolcreaterole, rolcreatedb, rolcanlogin
         FROM pg_roles
         WHERE rolname = 'app_rw'",
    )
    .fetch_optional(pool)
    .await?;
    let (superuser, bypass_rls, create_role, create_db, can_login) =
        role.ok_or_else(|| anyhow::anyhow!("rôle applicatif app_rw absent (migration 0002)"))?;
    assert!(can_login, "app_rw doit pouvoir se connecter (LOGIN)");
    assert!(!superuser, "app_rw ne doit pas être SUPERUSER");
    assert!(!bypass_rls, "app_rw ne doit pas avoir BYPASSRLS");
    assert!(!create_role, "app_rw ne doit pas avoir CREATEROLE");
    assert!(!create_db, "app_rw ne doit pas avoir CREATEDB");

    let proprietaire: String = sqlx::query_scalar(
        "SELECT tableowner
         FROM pg_tables
         WHERE schemaname = 'public' AND tablename = 'tenant_memberships'",
    )
    .fetch_one(pool)
    .await?;
    assert_ne!(
        proprietaire, "app_rw",
        "app_rw ne doit pas être propriétaire des tables métier"
    );

    Ok(())
}

/// Supprime la base et le compte d'essai, même après un échec.
struct ComptePareilARds {
    admin: PgPool,
    base: String,
    compte: String,
}

impl ComptePareilARds {
    /// Le compte maître d'Amazon RDS crée des bases et des rôles, mais n'est ni
    /// SUPERUSER ni BYPASSRLS et ne peut pas le devenir.
    async fn creer(admin: &PgPool, url: &str) -> anyhow::Result<(Self, PgConnectOptions)> {
        let suffixe = Uuid::new_v4().simple().to_string();
        let (base, compte) = (format!("rds_{suffixe}"), format!("maitre_{suffixe}"));
        let secret = Uuid::new_v4().simple().to_string();
        for ordre in [
            format!("CREATE ROLE {compte} LOGIN PASSWORD '{secret}' CREATEDB CREATEROLE"),
            format!("CREATE DATABASE {base}"),
            format!("ALTER DATABASE {base} OWNER TO {compte}"),
        ] {
            sqlx::raw_sql(AssertSqlSafe(ordre)).execute(admin).await?;
        }
        let options = PgConnectOptions::from_str(url)?
            .database(&base)
            .username(&compte)
            .password(&secret);
        let essai = Self {
            admin: admin.clone(),
            base,
            compte,
        };
        Ok((essai, options))
    }

    async fn supprimer(self) -> anyhow::Result<()> {
        for ordre in [
            format!("DROP DATABASE {} WITH (FORCE)", self.base),
            format!("DROP ROLE {}", self.compte),
        ] {
            sqlx::raw_sql(AssertSqlSafe(ordre))
                .execute(&self.admin)
                .await?;
        }
        Ok(())
    }
}

/// En CI et sur les postes, le propriétaire des tables est superutilisateur et
/// échappe à la RLS. Chez Amazon il y est soumis : migrations, connexion d'un
/// utilisateur et isolation sont rejouées avec un compte de mêmes droits.
#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn un_proprietaire_sans_privilege_migre_connecte_et_isole() -> anyhow::Result<()> {
    let url = std::env::var("DATABASE_URL").context("DATABASE_URL doit être défini")?;
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    // app_rw est commun à toutes les bases du serveur : il doit exister avant.
    worker::migrations::appliquer(&admin).await?;

    let (essai, options) = ComptePareilARds::creer(&admin, &url).await?;
    let resultat = eprouver_le_proprietaire(options, &url, &essai.base).await;
    essai.supprimer().await?;
    resultat
}

async fn eprouver_le_proprietaire(
    options: PgConnectOptions,
    url: &str,
    base: &str,
) -> anyhow::Result<()> {
    let proprietaire = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    worker::migrations::appliquer(&proprietaire)
        .await
        .context("migrations avec un propriétaire sans privilège")?;

    let (ecole_a, ecole_b, personne) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, 'x', 'active')",
    )
    .bind(personne)
    .bind(format!("{}@essai.cd", personne.simple()))
    .execute(&proprietaire)
    .await?;
    for ecole in [ecole_a, ecole_b] {
        sqlx::query(
            "INSERT INTO tenants (id, code, name, status) VALUES ($1, $2, 'Essai', 'active')",
        )
        .bind(ecole)
        .bind(format!("e{}", &ecole.simple().to_string()[..12]))
        .execute(&proprietaire)
        .await?;
        sqlx::query(
            "INSERT INTO tenant_memberships (id, tenant_id, user_id, status)
             VALUES (gen_random_uuid(), $1, $2, 'active')",
        )
        .bind(ecole)
        .bind(personne)
        .execute(&proprietaire)
        .await?;
    }

    // Une connexion de l'application, sans son mot de passe.
    let application = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(PgConnectOptions::from_str(url)?.database(base))
        .await?;
    sqlx::query("SET SESSION AUTHORIZATION app_rw")
        .execute(&application)
        .await?;
    let ecoles: i64 = sqlx::query_scalar("SELECT count(*) FROM iam_appartenances_utilisateur($1)")
        .bind(personne)
        .fetch_one(&application)
        .await
        .context("connexion d'un utilisateur")?;
    assert_eq!(ecoles, 2, "la connexion propose les deux écoles");

    // Les fonctions de compte lisent les rôles et les membres de chaque école : un
    // propriétaire soumis à la RLS doit les voir, sinon le second facteur ne serait
    // plus imposé à personne, sans aucune erreur.
    let second_facteur = "SELECT mfa_requis FROM iam_etat_mfa_utilisateur($1)";
    let impose: bool = sqlx::query_scalar(second_facteur)
        .bind(personne)
        .fetch_one(&application)
        .await?;
    assert!(!impose);
    sqlx::query(
        "INSERT INTO membership_role_assignments
             (id, tenant_id, membership_id, role_kind, role_code, assigned_by)
         SELECT gen_random_uuid(), tenant_id, id, 'system', 'COMPTABLE', user_id
         FROM tenant_memberships WHERE tenant_id = $1",
    )
    .bind(ecole_a)
    .execute(&proprietaire)
    .await?;
    let impose: bool = sqlx::query_scalar(second_facteur)
        .bind(personne)
        .fetch_one(&application)
        .await?;
    assert!(impose, "le rôle qui touche à l'argent est lu");
    let agent = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, status) VALUES ($1, $2, 'x', 'active')",
    )
    .bind(agent)
    .bind(format!("{}@essai.cd", agent.simple()))
    .execute(&proprietaire)
    .await?;
    sqlx::query(
        "INSERT INTO global_role_assignments (user_id, role_code) VALUES ($1, 'SUPER_ADMIN')",
    )
    .bind(agent)
    .execute(&proprietaire)
    .await?;
    let statut: String =
        sqlx::query_scalar("SELECT statut FROM iam_autoriser_remplacement_mfa($1, $2, $3, 60)")
            .bind(agent)
            .bind(format!("{}@essai.cd", personne.simple()))
            .bind("a".repeat(64))
            .fetch_one(&application)
            .await?;
    assert_eq!(statut, "sans_second_facteur", "et non « sans_acces »");

    let compter = "SELECT count(*) FROM tenant_memberships";
    let sans_contexte = sqlx::query_scalar::<_, i64>(compter)
        .fetch_one(&application)
        .await;
    assert!(sans_contexte.is_err(), "app_rw ne lit rien sans contexte");
    let mut tx = application.begin().await?;
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(ecole_a.to_string())
        .execute(&mut *tx)
        .await?;
    let visibles: i64 = sqlx::query_scalar(compter).fetch_one(&mut *tx).await?;
    assert_eq!(visibles, 1, "app_rw ne voit que l'école de son contexte");
    let ailleurs = sqlx::query("UPDATE tenant_memberships SET tenant_id = $1")
        .bind(ecole_b)
        .execute(&mut *tx)
        .await;
    assert!(ailleurs.is_err(), "app_rw n'écrit pas chez une autre école");
    drop(tx);
    Ok(())
}

/// La migration 2 a été rééditée : une base d'avant continue sans rien rejouer, et
/// toute autre différence reste refusée.
#[tokio::test]
#[ignore = "requiert PostgreSQL (DATABASE_URL) — exécuté en CI ou avec --include-ignored"]
async fn une_base_d_avant_la_reedition_reste_reconnue() -> anyhow::Result<()> {
    let url = std::env::var("DATABASE_URL").context("DATABASE_URL doit être défini")?;
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await?;
    let base = format!("reedition_{}", Uuid::new_v4().simple());
    sqlx::raw_sql(AssertSqlSafe(format!("CREATE DATABASE {base}")))
        .execute(&admin)
        .await?;
    let resultat = async {
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect_with(PgConnectOptions::from_str(&url)?.database(&base))
            .await?;
        worker::migrations::appliquer(&pool).await?;
        let empreinte = "UPDATE _sqlx_migrations SET checksum = decode($1, 'hex') WHERE version = 2";
        sqlx::query(empreinte)
            .bind("3969ffdd5c247267b8d83d9fa4ce4db4aaa2fd1970e8b536464bfe865ac61b2e98c9750ddba7350e99b667dff54ea7a9")
            .execute(&pool)
            .await?;
        worker::migrations::appliquer(&pool)
            .await
            .context("la première version de la migration 2 doit être reconnue")?;
        sqlx::query(empreinte).bind("00ff").execute(&pool).await?;
        assert!(
            worker::migrations::appliquer(&pool).await.is_err(),
            "une migration modifiée autrement doit être refusée"
        );
        anyhow::Ok(())
    }
    .await;
    sqlx::raw_sql(AssertSqlSafe(format!("DROP DATABASE {base} WITH (FORCE)")))
        .execute(&admin)
        .await?;
    resultat
}
