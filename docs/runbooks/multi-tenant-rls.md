# Runbook — Isolation multi-tenant : RLS et contexte tenant

> Stories : **US-04-01** — Appliquer RLS et le contexte tenant (sprint S2,
> tranches `.a` à `.d`), **US-04-02** — Garantir les clés et références
> intra-tenant, **US-04-03** — Exécuter la suite de tests d'isolation croisée
> ([`isolation-tests.md`](isolation-tests.md)), **US-02-01** — Créer un
> compte et une appartenance au tenant (tables `tenant_invitations` et
> `audit_events`, chemins plateforme `SECURITY DEFINER` — voir
> [`iam-auth.md`](iam-auth.md)), **US-02-02** — Se connecter par e-mail et
> mot de passe (table de plateforme `login_throttles` et six fonctions
> `SECURITY DEFINER` supplémentaires, migration 0005), **US-02-03** —
> Vérifier l'e-mail et activer le compte (table de plateforme
> `email_verifications` et deux fonctions `SECURITY DEFINER` supplémentaires,
> migration 0006), **US-02-04** — Choisir et basculer d'établissement (table
> de plateforme `sessions` et quatre fonctions `SECURITY DEFINER`
> supplémentaires, migration 0007), **US-02-05** — Rafraîchir, révoquer et
> détecter la réutilisation (table de plateforme `session_refresh_history` et
> fonction `SECURITY DEFINER` `iam_rafraichir_session`, migration 0008) et
> **US-02-06** — Lister et révoquer ses appareils (colonnes
> `sessions.ip_address`/`user_agent`, fonctions `SECURITY DEFINER`
> `iam_lister_sessions` et `iam_revoquer_autres_sessions`, migration 0009) et
> **US-02-07** — Réinitialiser un mot de passe oublié (table de plateforme
> `password_reset_tokens` et deux fonctions `SECURITY DEFINER`
> `iam_preparer_reinitialisation_mot_de_passe` et
> `iam_consommer_reinitialisation_mot_de_passe`, migration 0010) et
> **US-02-08** — Configurer et utiliser le MFA TOTP (tables de plateforme
> `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes` et
> `mfa_challenges`, neuf fonctions `SECURITY DEFINER` supplémentaires,
> migration 0011) et **US-03-01** — Fournir le catalogue de permissions et
> les rôles système (tables de plateforme `permissions`, `system_roles`,
> `system_role_permissions`, `saas_roles` et `saas_role_permissions`, deux
> fonctions `SECURITY DEFINER` en lecture seule, migration 0012) et
> **US-03-02** — Créer et modifier un rôle personnalisé (tables métier
> `custom_roles` et `custom_role_permissions` sous RLS forcée avec clé
> étrangère composite intra-tenant, migration 0013) et **US-03-03** — Limiter
> un rôle à une portée (table métier `custom_role_scopes` sous RLS forcée,
> clé étrangère composite intra-tenant, unicité `NULLS NOT DISTINCT`,
> migration 0014, voir
> [`iam-auth.md`](iam-auth.md) § 2.10) et **US-04-04** — Isoler les caches,
> stockages et jobs par tenant (clients `tenant_db::cache`, `tenant_db::storage`
> et `tenant_db::jobs` : clés Redis `t:{tenant_id}:…` expirantes, objets S3
> `tenants/{tenant_id}/…` servis par URL présignée SigV4 ≤ 900 s, jobs portant
> et vérifiant le tenant, file Redis `t:{tenant_id}:jobs:{file}`).
> Références : architecture § 6.3 (RLS et rôles PostgreSQL), § 6.4 (caches,
> fichiers et jobs), § 6.6 (tests
> d'isolation obligatoires), `docs/planning/stories/01-foundation.md`.
> Aucun secret réel dans ce dépôt : les valeurs locales de `.env.example` et
> `scripts/db/init-app-role.sql` sont réservées au développement.

## 1. Principes appliqués

| Règle (architecture § 6.3) | Mise en œuvre | Preuve |
|---|---|---|
| `tenant_id NOT NULL` sur chaque table métier | `tenant_memberships.tenant_id` non nul (contrainte explicite dans la migration 0002) | Test de couverture `verifier_couverture_rls` |
| RLS activée **et forcée** | `ENABLE ROW LEVEL SECURITY` + `FORCE ROW LEVEL SECURITY` sur `tenant_memberships` | Catalogue `pg_class.relrowsecurity` / `relforcerowsecurity` |
| Contexte tenant dans la transaction, jamais en session | Wrapper `TenantDb` (`crate tenant-db`) : `set_config('app.tenant_id', $1, true)` + `set_config('app.user_id', $1, true)` (portée locale, paramètres liés) | Test d'intégration : `current_setting` vide après `COMMIT` sur la même connexion du pool |
| Une requête sans contexte échoue | Politique `tenant_isolation` : `current_setting('app.tenant_id')::uuid` **sans** `missing_ok` ; l'absence de contexte lève une erreur (ou `''::uuid` invalide), elle ne renvoie jamais de lignes | Test d'intégration : `SELECT` et `INSERT` sans contexte échouent |
| Le rôle applicatif n'a pas `BYPASSRLS` | Rôle `app_rw` : `LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS NOREPLICATION`, non propriétaire des tables | Migration 0002 + test catalogue + garde au démarrage `verify_application_role` |
| Toutes les tables sont couvertes, y compris les jointures | `tenant_memberships` (table de jointure tenant/utilisateur) couverte ; test énumérant **toutes** les tables de `public` | `verifier_couverture_rls` (CI, job `backend`) |
| Écritures inter-tenant rejetées | Politique `WITH CHECK` identique au `USING` | Test d'intégration : insertion et `UPDATE` inter-tenant → SQLSTATE `42501` |
| Tables de plateforme inaccessibles au rôle applicatif | `tenants`, `users`, `login_throttles`, `email_verifications`, `password_reset_tokens`, `sessions`, `session_refresh_history`, `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`, `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`, `saas_roles` et `saas_role_permissions` non accordées à `app_rw` ; les accès IAM passent par des fonctions `SECURITY DEFINER` explicites (`iam_trouver_utilisateur`, `iam_creer_utilisateur`, `iam_activer_utilisateur`, `iam_etat_tenant`, migration 0004 ; `iam_credentials_utilisateur`, `iam_appartenances_utilisateur`, `iam_marquer_connexion_utilisateur`, `iam_secondes_verrou_connexion`, `iam_enregistrer_echec_connexion`, `iam_reinitialiser_throttle_connexion`, migration 0005 ; `iam_preparer_verification_email`, `iam_consommer_verification_email`, migration 0006 ; `iam_autoriser_acces_tenant`, `iam_creer_session`, `iam_session_valide`, `iam_revoquer_session`, migration 0007 ; `iam_rafraichir_session`, migration 0008 ; `iam_lister_sessions`, `iam_revoquer_autres_sessions`, migration 0009 ; `iam_preparer_reinitialisation_mot_de_passe`, `iam_consommer_reinitialisation_mot_de_passe`, migration 0010 ; `iam_etat_mfa_utilisateur`, `iam_preparer_enrolement_mfa`, `iam_confirmer_enrolement_mfa`, `iam_charger_mfa_utilisateur`, `iam_consommer_step_mfa`, `iam_consommer_code_secours`, `iam_creer_defi_mfa`, `iam_defi_mfa_valide`, `iam_consommer_defi_mfa`, migration 0011 ; `iam_lister_permissions_tenant`, `iam_lister_roles_systeme`, migration 0012 ; `iam_empreinte_mot_de_passe`, migration 0054, qui recrée aussi `iam_etat_mfa_utilisateur`, `iam_preparer_reinitialisation_mot_de_passe` et `iam_preparer_verification_email` ; `iam_prouver_adresse_par_invitation`, migration 0055 ; `search_path` figé, `REVOKE ALL FROM PUBLIC` puis `GRANT EXECUTE TO app_rw`) — voir [`iam-auth.md`](iam-auth.md) § 3 | Test d'intégration : `SELECT ... FROM tenants`/`users`/`login_throttles`/`email_verifications`/`password_reset_tokens`/`sessions`/`session_refresh_history`/`global_role_assignments`/`mfa_credentials`/`mfa_recovery_codes`/`mfa_challenges`/`permissions`/`system_roles`/`system_role_permissions`/`saas_roles`/`saas_role_permissions` → `permission denied` ; garde-fou catalogue `verifier_fonctions_iam` (CI) |
| Clés primaires composites `(tenant_id, id)` | `tenant_memberships` porte la clé primaire `(tenant_id, id)` (migration 0003, US-04-02) — cible des futures clés étrangères intra-tenant | Garde-fou `verifier_cles_intra_tenant` (catalogue `pg_constraint`) + test de doublon (SQLSTATE `23505`) |
| Clés étrangères incluant le tenant | Règle `FOREIGN KEY (tenant_id, parent_id) REFERENCES parent (tenant_id, id)` pour toute relation entre deux tables métier ; exceptions documentées : `tenants` (racine) et `users` (compte global) | Garde-fou `verifier_cles_intra_tenant` en CI ; test d'intégration sur relation parent/enfant réelle (schéma `test_intra_tenant`) |
| Insertion inter-tenant rejetée par la base | Clé étrangère composite : `(tenant_b, membership_a)` n'existe pas → `23503`, même avec un rôle qui contourne la RLS | Test `intra_tenant_keys_integration` (rôle admin et rôle applicatif sous contexte B) ; `UPDATE` déplaçant une ligne vers un autre tenant → `23503` |

## 2. Rôles PostgreSQL et variables d'environnement

| Variable | Rôle PostgreSQL | Usage | Où |
|---|---|---|---|
| `DATABASE_URL` | Propriétaire des tables (migrations) | `migrate`, `compte-plateforme`, `seed-demo`, sauvegardes/restauration | Local `.env`, secret AWS Secrets Manager (tâches `operations` et `role-app` seulement), CI |
| `APP_DATABASE_URL` | `app_rw` (moindre privilège) | `api`, `worker` (runtime) | Local `.env`, secret AWS Secrets Manager (api + worker) |

- La migration `0002_tenant_rls.sql` crée `app_rw` si absent, et lui rend
  `NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS NOREPLICATION` s'il a trop de
  droits. Elle n'écrit **aucun mot de passe**.
- Privilèges accordés à `app_rw` : `USAGE` sur le schéma `public`,
  `SELECT/INSERT/UPDATE/DELETE` sur `tenant_memberships`, `SELECT/INSERT/UPDATE/DELETE`
  sur `tenant_invitations` (migration 0004), `SELECT/INSERT` **seulement** sur
  `audit_events` (append-only : `UPDATE`/`DELETE` refusés en `42501`),
  `SELECT/INSERT/UPDATE/DELETE` sur `custom_roles`, `custom_role_permissions`
  et `custom_role_scopes` (tables métier, migrations 0013 et 0014), `SELECT`
  sur `_sqlx_migrations` (sonde
  `/health/ready`) et `EXECUTE` sur les fonctions `iam_*` `SECURITY DEFINER`
  ([`iam-auth.md`](iam-auth.md) § 3). Rien sur
  `tenants`, `users`, `login_throttles`, `email_verifications`,
  `password_reset_tokens`, `sessions`, `session_refresh_history`,
  `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`,
  `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`,
  `saas_roles` ni `saas_role_permissions`.
- `api` et `worker` appellent `verify_application_role` au démarrage : si le
  rôle de `APP_DATABASE_URL` est `SUPERUSER`, `BYPASSRLS`, `CREATEROLE` ou
  `CREATEDB`, le processus refuse de démarrer.

### 2.1 Provisionner le mot de passe de `app_rw`

Le mot de passe ne transite jamais par une migration ni par le dépôt.

- **Développement local (nouveau volume)** : `docker compose up -d` exécute
  `scripts/db/init-app-role.sql` (monté dans
  `/docker-entrypoint-initdb.d/10-app-role.sql`) et définit le mot de passe de
  développement `app_rw_dev_password`, aligné sur `APP_DATABASE_URL` dans
  `.env.example`.
- **Développement local (volume existant)** : les scripts d'init ne sont pas
  rejoués ; exécuter une fois :
  ```bash
  docker compose exec -T postgres psql -U saas -d saas_etablissement \
    < scripts/db/init-app-role.sql
  ```
  Puis ajouter `APP_DATABASE_URL` dans `.env` (copier la ligne de `.env.example`).
- **Staging / production** : stocker la chaîne de connexion `app_rw` dans AWS
  Secrets Manager et l'injecter dans les définitions de tâche `api` et
  `worker` (bloc `secrets`, nom `APP_DATABASE_URL`). Le job `validate-secrets`
  du workflow `Deploy staging` refuse un déploiement si `APP_DATABASE_URL`
  manque ou n'est pas injectée via Secrets Manager, ou si un service reçoit
  `DATABASE_URL` : le rôle propriétaire ne va qu'à la tâche `operations`, qui
  exécute `migrate`.
- **Rotation** : mettre à jour le secret dans Secrets Manager puis exécuter,
  avec le rôle propriétaire et un mot de passe fourni hors ligne :
  ```sql
  ALTER ROLE app_rw WITH LOGIN PASSWORD '<nouveau_mot_de_passe>';
  ```
  (via `psql` interactif ou `\password app_rw`), redémarrer les services.
  Ne jamais coller le mot de passe dans un fichier suivi ou un journal.

### 2.2 Le propriétaire des tables voit toutes les écoles

`FORCE ROW LEVEL SECURITY` soumet aussi le propriétaire des tables à l'isolation. Or il
en a besoin : il ajoute les clés étrangères, il sauvegarde, et les fonctions `SECURITY
DEFINER` prennent ses droits (`iam_appartenances_utilisateur` cherche les écoles d'un
compte avant qu'une seule soit choisie). Un superutilisateur y échappe ; le compte maître
d'Amazon RDS n'en est pas un et ne peut pas le devenir.

La migration `0031` le dit donc en toutes lettres : chaque table a une politique
`proprietaire`, `USING (true)`, qui ne vise que le compte propriétaire de cette table.
`isoler_table` la pose pour toute nouvelle table. `app_rw` n'est pas propriétaire, et
`verify_application_role` refuse au démarrage de l'API tout compte qui crée des rôles ou
des bases, donc celui-là.

Deux conséquences pour les sauvegardes logiques :

- `pg_dump` se lance avec `--enable-row-security`, sinon il refuse. Une table sans cette
  politique fait échouer la sauvegarde ; elle ne donne jamais une copie partielle.
- La politique nomme un compte. Une restauration sous un autre compte la refait :
  `restore-postgres.sh` appelle `ouvrir_au_proprietaire` sur chaque table.

## 3. Wrapper `TenantDb` (`backend/crates/tenant-db`)

```rust
use kernel::{TenantId, UserId};
use tenant_db::TenantDb;

let tenant_db = TenantDb::new(pool.clone());
let mut tx = tenant_db.begin(tenant_id, Some(user_id)).await?;
// `&mut *tx` se comporte comme une connexion SQLx (PgConnection) dans la
// transaction où `app.tenant_id` / `app.user_id` sont positionnés localement.
let rows = sqlx::query("SELECT ... FROM tenant_memberships WHERE ...")
    .fetch_all(&mut *tx)
    .await?;
tx.commit().await?; // ou tx.rollback().await? — le contexte est alors réinitialisé
```

- `TenantDb::pool()` est réservé aux sondes techniques et aux tables de
  plateforme ; les requêtes métier passent par `TenantDb::begin`.
- `begin` utilise `set_config(..., is_local = true)` avec des paramètres liés
  (équivalent paramétré de `SET LOCAL`), jamais `SET` au niveau session.
- Si la transaction est abandonnée sans `commit`, SQLx déclenche le ROLLBACK
  et PostgreSQL réinitialise le contexte local.
- `TenantTx` expose aussi `tenant_id()` pour les journaux et validations.

Exemple d'usage opérationnel : `backend/crates/worker/src/seed.rs` crée
l'appartenance de démonstration via `TenantDb` (la table `tenant_memberships`
étant protégée par RLS).

### 3.1 Caches Redis, stockage objet et jobs (US-04-04)

Toutes les ressources non relationnelles sont préfixées par le tenant et
retrouvées via `tenant_db::scope` ; les clients exigent le `TenantId` en
paramètre et ne permettent pas de désigner un autre espace de noms.

| Ressource | Client (`backend/crates/tenant-db/src/`) | Préfixe / clé | Règles |
|---|---|---|---|
| Cache Redis | `cache::TenantCache` (RESP2 privé `redis.rs`) | `t:{tenant_id}:{clé}` (`scope::cache_key`) | Toute écriture exige `EX` avec TTL 1 s à 7 jours (`TTL_MAX_SECONDES`) ; clé invalide refusée avant toute commande ; `get`/`set`/`delete`/`ttl`/`invalider` cloisonnés par tenant ; invalidation explicite lors des changements de rôle, réglages ou année scolaire |
| Stockage objet | `storage::TenantStorage` (`storage::StorageConfig`) | `tenants/{tenant_id}/{chemin}` (`scope::storage_key`) | Bucket privé ; chemin relatif validé (ni absolu, ni `..`, ni `.`, ni segment vide, ni `\`, ni caractère de contrôle) ; accès uniquement par URL présignée SigV4 `GET`/`PUT` de 1 à 900 s (`MAX_PRESIGN_TTL_SECONDS`), jamais publique ; secret jamais dans l'URL ni dans `Debug` |
| Jobs | `jobs::{TenantJob, TenantQueue, verifier_tenant_actif, ouvrir_contexte_job}` | file `t:{tenant_id}:jobs:{file}` (`scope::cache_key`) | Payload JSON `{id, tenant_id, kind, payload}` ; `depuis_json` rejette tenant absent/invalide (`TenantInvalide`) ; `verifier_tenant_actif` n'accepte que `iam_etat_tenant = 'active'` ; `ouvrir_contexte_job` ouvre la transaction RLS du job **après** cette vérification ; la file refuse qu'un job soit publié ou tiré sous un autre tenant (`TenantIncoherent`) et porte un TTL 1 s à 7 jours ; un job ne scanne aucune donnée sans rôle plateforme explicite (aucune API de balayage global n'est exposée) |

Variables d'environnement : `REDIS_URL` (cache et file), `S3_ENDPOINT`,
`S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`
(stockage, bucket privé). Aucune valeur réelle n'est versionnée : `.env.example`
ne contient que des valeurs de développement locales alignées sur
`docker-compose.yml` ; le worker vérifie la configuration au démarrage
(`REDIS_URL`, `S3_*`) sans journaliser de secret. Voir
[`isolation-tests.md`](isolation-tests.md) pour l'exécution contre Redis et
MinIO réels et le rapport [`docs/security/isolation-coverage.md`](../security/isolation-coverage.md).

## 4. Couverture des tables (matrice)

| Table | Nature | `tenant_id` | RLS | Politique | Accès `app_rw` |
|---|---|---:|---|---|---|
| `tenant_memberships` | Table métier (jointure tenant/utilisateur) — clé primaire `(tenant_id, id)` | `NOT NULL` | activée + forcée | `tenant_isolation` (`USING` + `WITH CHECK` sur `app.tenant_id`) | `SELECT, INSERT, UPDATE, DELETE` |
| `tenant_invitations` | Table métier (invitations d'appartenance, migration 0004) — clé primaire `(tenant_id, id)` | `NOT NULL` | activée + forcée | `tenant_isolation` (`USING` + `WITH CHECK` sur `app.tenant_id`) | `SELECT, INSERT, UPDATE, DELETE` |
| `audit_events` | Table métier (journal d'audit append-only, migration 0004) — clé primaire `(tenant_id, id)` | `NOT NULL` | activée + forcée | `tenant_isolation` (`USING` + `WITH CHECK` sur `app.tenant_id`) | `SELECT, INSERT` (aucun `UPDATE`/`DELETE`) |
| `custom_roles` | Table métier (rôles personnalisés d'établissement, migration 0013) — clé primaire `(tenant_id, id)`, `UNIQUE (tenant_id, code)`, contraintes de format et de codes réservés | `NOT NULL` | activée + forcée | `tenant_isolation` (`USING` + `WITH CHECK` sur `app.tenant_id`) | `SELECT, INSERT, UPDATE, DELETE` |
| `custom_role_permissions` | Table métier (permissions d'un rôle personnalisé, migration 0013) — clé primaire `(tenant_id, id)`, FK composite `(tenant_id, role_id)` → `custom_roles (tenant_id, id)` `ON DELETE CASCADE`, FK composite `(permission_code, permission_global)` → `permissions (code, is_global)` avec `CHECK (permission_global = false)` | `NOT NULL` | activée + forcée | `tenant_isolation` (`USING` + `WITH CHECK` sur `app.tenant_id`) | `SELECT, INSERT, UPDATE, DELETE` |
| `custom_role_scopes` | Table métier (cibles de la portée restreinte d'un rôle personnalisé, migration 0014) — clé primaire `(tenant_id, id)`, `scope_type` `CHECK` dans `school`/`campus`/`education_level`/`grade`/`section`/`class`, `scope_id` UUID nullable, unicité `NULLS NOT DISTINCT (tenant_id, role_id, scope_type, scope_id)`, FK composite `(tenant_id, role_id)` → `custom_roles (tenant_id, id)` `ON DELETE CASCADE` | `NOT NULL` | activée + forcée | `tenant_isolation` (`USING` + `WITH CHECK` sur `app.tenant_id`) | `SELECT, INSERT, UPDATE, DELETE` |
| `tenants` | Table de plateforme (racine des tenants) | — (clé = tenant) | non | — | aucun privilège |
| `users` | Table de plateforme (compte global) | — | non | — | aucun privilège |
| `login_throttles` | Table de plateforme (compteurs de tentatives de connexion, migration 0005) — clé `key_hash` (SHA-256 de l'e-mail normalisé) | — | non | — | aucun privilège |
| `email_verifications` | Table de plateforme (jetons de vérification d'e-mail à usage unique, migration 0006) — clé `token_hash` (SHA-256 du jeton) | — | non | — | aucun privilège |
| `password_reset_tokens` | Table de plateforme (jetons de réinitialisation de mot de passe à usage unique, migration 0010) — clé `token_hash` (SHA-256 du jeton), `user_id`, `created_at`, `expires_at`, `consumed_at` | — | non | — | aucun privilège |
| `sessions` | Table de plateforme (sessions utilisateur scopées tenant, migrations 0007 et 0009) — clé `id`, `refresh_token_hash` `UNIQUE` (SHA-256 du jeton de rafraîchissement), `status` `active`/`revoked`, `version`, `ip_address` (`inet`), `user_agent` (borné à 512 caractères) | `tenant_id` (non nul, FK `tenants`) | non | — | aucun privilège |
| `session_refresh_history` | Table de plateforme (jetons de rafraîchissement consommés pour la détection de réutilisation, migration 0008) — clé `token_hash` (SHA-256 de l'ancien jeton), `session_id`, `user_id`, `tenant_id`, `consumed_at` | `tenant_id` (non nul, FK `tenants`) | non | — | aucun privilège |
| `global_role_assignments` | Table de plateforme (rôles globaux sensibles hors tenant, migration 0011) — clé `(user_id, role_code)` (`SUPER_ADMIN`, `SUPER_COMPTABLE`), `granted_by`, `granted_at` | — | non | — | aucun privilège |
| `mfa_credentials` | Table de plateforme (secret TOTP chiffré AES-256-GCM par utilisateur, migration 0011) — clé `user_id`, `secret_encrypted` (format `v1:<nonce>:<chiffré+tag>`, 32–1024 caractères), `enabled_at`, `last_used_step` (anti-rejeu) | — | non | — | aucun privilège |
| `mfa_recovery_codes` | Table de plateforme (codes de secours à usage unique, migration 0011) — clé `(user_id, code_hash)` (SHA-256 du code normalisé, 64 hexadécimaux), `used_at` | — | non | — | aucun privilège |
| `mfa_challenges` | Table de plateforme (défis de vérification MFA en cours, migration 0011) — clé `ticket_hash` (SHA-256 du ticket de vérification), `user_id`, `expires_at` (> `created_at`), `consumed_at`, index `(user_id, created_at DESC)` | — | non | — | aucun privilège |
| `permissions` | Table de plateforme (catalogue des 106 permissions du PRD § 9.1, migration 0012) — clé `code`, `domain` (= 1er segment du code), `description`, `is_global` (= domaine `saas`) | — | non | — | aucun privilège |
| `system_roles` | Table de plateforme (12 rôles système de tenant, migration 0012) — clé `code` (hors codes SaaS réservés), `name`, `description`, `secondary_only` | — | non | — | aucun privilège |
| `system_role_permissions` | Table de plateforme (matrice des rôles de tenant, migration 0012) — clé `(role_code, permission_code)`, `permission_global = false`, FK composite vers `permissions (code, is_global)` | — | non | — | aucun privilège |
| `saas_roles` | Table de plateforme (2 rôles SaaS globaux, migration 0012) — clé `code` (`SUPER_ADMIN`, `SUPER_COMPTABLE`), `name`, `description` | — | non | — | aucun privilège |
| `saas_role_permissions` | Table de plateforme (matrice des rôles SaaS, migration 0012) — clé `(role_code, permission_code)`, `permission_global = true`, FK composite vers `permissions (code, is_global)` | — | non | — | aucun privilège |
| `_sqlx_migrations` | Table technique SQLx | — | non | — | `SELECT` (sonde de readiness) |

Politique créée par la migration 0002 :

```sql
CREATE POLICY tenant_isolation ON tenant_memberships
    USING (tenant_id = current_setting('app.tenant_id')::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);
```

**Règle pour toute nouvelle table métier** (modules des sprints suivants) :

1. colonne `tenant_id uuid NOT NULL` ;
2. `SELECT isoler_table('<table>');` active et force la RLS, crée les politiques
   `tenant_isolation` (`USING` **et** `WITH CHECK` sur
   `current_setting('app.tenant_id')::uuid`, sans `missing_ok`) et `proprietaire` ;
3. la même fonction accorde lecture et écriture à `app_rw` ; avec `true` en second
   argument, lecture et ajout seulement ;
4. `REVOKE` des opérations que l'application ne fait jamais ;
5. si la table est réellement une table de plateforme, l'ajouter explicitement
   à l'allowlist `TABLES_PLATEFORME` du test de couverture avec justification
   (et aucun `GRANT` à `app_rw` sans chemin applicatif dédié) ;
6. `PRIMARY KEY (tenant_id, id)` (ou contrainte `UNIQUE (tenant_id, id)`) —
   cible obligatoire des clés étrangères intra-tenant ;
7. pour chaque référence vers une autre table métier :
   `FOREIGN KEY (tenant_id, <parent_id>) REFERENCES <parent> (tenant_id, id)`
   (jamais une clé étrangère simple sur `parent_id`). Les références vers les
   tables de plateforme `tenants` (racine) et `users` (compte global) restent
   simples par nature.

Le test `verifier_couverture_rls` échoue en CI dès qu'une table non
allowlistée n'a pas `tenant_id NOT NULL` + RLS forcée + politique sur
`app.tenant_id`, ou si `app_rw` devient superuser/`BYPASSRLS`/propriétaire.
Le garde-fou `verifier_cles_intra_tenant` échoue en CI si une table métier ne
porte pas de clé `(tenant_id, id)` ou si une clé étrangère entre deux tables
métier n'inclut pas `tenant_id` aligné sur la colonne parente et ne référence
pas `(tenant_id, id)`.

## 5. Vérifications automatisées (CI, job `backend`)

| Test | Fichier | Ce qu'il prouve |
|---|---|---|
| Migrations idempotentes + couverture RLS + clés intra-tenant | `backend/crates/worker/tests/migrations_integration.rs` | Tables créées (`tenant_invitations` et `audit_events` incluses depuis la migration 0004, `login_throttles` depuis la migration 0005, `email_verifications` depuis la migration 0006, `sessions` depuis la migration 0007 avec `ip_address`/`user_agent` depuis la migration 0009, `session_refresh_history` depuis la migration 0008, `password_reset_tokens` depuis la migration 0010, `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes` et `mfa_challenges` depuis la migration 0011, `permissions`, `system_roles`, `system_role_permissions`, `saas_roles`, `saas_role_permissions`, `custom_roles` et `custom_role_permissions` depuis la migration 0013, `custom_role_scopes` depuis la migration 0014), migrations 0002 à 0014 rejouables, couverture catalogue de toutes les tables métier (RLS + clés `(tenant_id, id)` + clés étrangères composites), attributs de `app_rw`, non-propriété des tables, garde-fou `verifier_modules_isoles` (toutes les tables métier dans `MODULES_EXPOSES`), garde-fou `verifier_fonctions_iam` (32 fonctions `SECURITY DEFINER` exécutables par `app_rw`, non par `PUBLIC`, aucun privilège direct de `app_rw` sur `login_throttles`, `email_verifications`, `password_reset_tokens`, `sessions`, `session_refresh_history`, `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`, `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`, `saas_roles` ni `saas_role_permissions`) |
| Invitations et activation (US-02-01) | `backend/crates/socle/src/iam_tests.rs` | Invitation créée/acceptée via `TenantDb`, audit écrit sous le contexte du tenant, jeton d'un autre tenant → `404` générique, non-énumération, compte existant avec deux appartenances actives, doublon d'appartenance `409`/`23505`, `app_rw` sans accès direct à `users`/`tenants`/`login_throttles` — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Connexion e-mail + mot de passe (US-02-02) | `backend/crates/socle/src/auth_tests.rs` | `app_rw` sans accès direct à `login_throttles` (`42501`) ; audit `iam.login_succeeded`/`iam.login_failed` écrit sous le contexte de chaque tenant actif via `TenantDb` ; filtrage des établissements suspendus ; limitation progressive (`429` + `Retry-After`) ; multi-appartenances → ticket de sélection sans session, mono-appartenance → session ouverte — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Vérification d'e-mail (US-02-03) | `backend/crates/socle/src/email_verification_tests.rs` | `app_rw` sans accès direct à `email_verifications` (`42501`) ; jeton haché (SHA-256) à usage unique avec expiration 24 h ; consommation et renvoi sans énumération ; accepter une invitation vérifie l'adresse ; audit `iam.email_verification_sent`/`iam.email_verified` sous le contexte de chaque tenant actif via `TenantDb` — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Sessions, choix et bascule d'établissement (US-02-04) | `backend/crates/socle/src/auth_session_tests.rs` | `app_rw` sans accès direct à `sessions` (`42501`) ; session scopée tenant (`version`, `refresh_token_hash` = SHA-256 du jeton opaque) ; `select-tenant`/`switch-tenant` re-vérifient l'appartenance en base (`iam_autoriser_acces_tenant`), refus `403` d'un tenant non autorisé même avec un `tenant_id` valide ; ancienne session révoquée à la bascule ; `logout` révoque la session ; audit `iam.session_created`/`iam.session_revoked`/`iam.tenant_switch_refused` écrit sous le contexte du tenant approprié via `TenantDb` — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Rafraîchissement rotatif (US-02-05) | `backend/crates/socle/src/auth_refresh_tests.rs` | `app_rw` sans accès direct à `session_refresh_history` (`42501`) ; rotation du jeton de rafraîchissement (hash courant remplacé, ancien hash archivé, `version` inchangée) ; réutilisation d'un ancien jeton → session `revoked` (`refresh_token_reuse`), famille révoquée, autre session intacte ; audit `iam.session_revoked` (`reason: "refresh_token_reuse"`) écrit sous le contexte du tenant de la session via `TenantDb`, sans doublon ni jeton brut — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Sessions et appareils (US-02-06) | `backend/crates/socle/src/auth_sessions_tests.rs` | `iam_lister_sessions` ne renvoie que les sessions actives de l'utilisateur authentifié (aucune session d'un autre utilisateur) avec appareil/agent/IP ; `iam_revoquer_session` (`user_revoked`) et `iam_revoquer_autres_sessions` (`user_revoked_others`) révoquent immédiatement (`version + 1`) et l'audit `iam.session_revoked` est écrit sous le contexte du tenant de la session révoquée via `TenantDb` — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Réinitialisation de mot de passe (US-02-07) | `backend/crates/socle/src/password_reset_tests.rs` | `app_rw` sans accès direct à `password_reset_tokens` (`42501`) ; jeton 64 hexadécimaux haché (SHA-256) à usage unique expirant en 60 minutes ; réponse 202 générique sans énumération ; nouveau jeton invalidant l'ancien, deux minutes au moins après lui ; consommation atomique puis révocation de toutes les sessions de l'utilisateur (`reason: "password_reset"`) ; tickets de connexion refusés dès que le mot de passe a changé ; audit `iam.password_reset_requested`/`iam.password_reset_completed` et `iam.session_revoked` sous le contexte de chaque tenant actif via `TenantDb` — voir [`iam-auth.md`](iam-auth.md) § 9 |
| MFA TOTP et step-up (US-02-08) | `backend/crates/socle/src/mfa_tests.rs` | `app_rw` sans accès direct à `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes` ni `mfa_challenges` (`42501`) ; enrôlement (QR/clé manuelle, codes de secours affichés une seule fois), vérification TOTP/code de secours avec anti-rejeu, rôles sensibles (propriétaire, promoteur, comptable, comptes de plateforme) sans MFA contraints à l'enrôlement, identité confirmée pour l'ajouter depuis une session, step-up mot de passe/TOTP/code de secours, limitation des tentatives ; audit `iam.mfa_enrollment_started`/`iam.mfa_enabled`/`iam.mfa_verified`/`iam.mfa_failed`/`iam.step_up_granted`/`iam.step_up_failed` sous le contexte de chaque tenant actif ou de la session via `TenantDb` — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Catalogue RBAC (US-03-01) | `backend/crates/socle/src/roles_tests.rs` (PostgreSQL, `#[ignore]` → CI) et `backend/crates/iam/src/rbac.rs` (unitaire) | Catalogue global en lecture seule sans donnée de tenant : `app_rw` sans aucun privilège direct sur les 5 tables (`42501`, lecture et écriture) ni fonction d'écriture ; seed conforme au PRD § 9.1 (106 permissions), matrice des rôles de tenant et SaaS, séparation déclarative SaaS/tenant par clés étrangères composites ; `GET /api/v1/roles` et `GET /api/v1/permissions` exigés en session `Bearer`, aucune permission `saas.*` ni rôle SaaS exposé, code SaaS refusé à l'invitation — voir [`roles-permissions.md`](../security/roles-permissions.md) et [`iam-auth.md`](iam-auth.md) § 9 |
| Rôles personnalisés et portées (US-03-02, US-03-03) | `backend/crates/socle/src/roles_personnalises_tests.rs` (PostgreSQL, `#[ignore]` → CI) | Toutes les requêtes passent par `TenantDb` (RLS forcée) ; un rôle d'un autre établissement est introuvable (`404 ROLE_NOT_FOUND` générique en GET/PUT/DELETE/activate/deactivate) et n'apparaît pas dans `GET /api/v1/roles/custom` ; contraintes déclaratives de séparation SaaS/tenant et de clés intra-tenant (`custom_role_permissions` → `custom_roles`, `custom_role_scopes` → `custom_roles`, cascade) vérifiées en base, y compris la clé étrangère composite inter-tenant de `custom_role_scopes` (`23503`), le `CHECK` des six types (`23514`) et l'unicité `NULLS NOT DISTINCT` (`23505`) ; `cross_tenant_isolation.rs` couvre la lecture/`UPDATE`/`DELETE` inter-tenant et l'insertion à `tenant_id` étranger sur `custom_role_scopes` — voir [`iam-auth.md`](iam-auth.md) § 9 |
| Comportement RLS et contexte transactionnel | `backend/crates/tenant-db/tests/tenant_isolation_integration.rs` | `verify_application_role` accepte `app_rw` et refuse le rôle admin ; tables de plateforme inaccessibles ; échec sans contexte ; filtrage par tenant ; insertion autorisée dans son tenant ; contexte vide après COMMIT sur la même connexion ; lecture/écriture inter-tenant rejetées (SQLSTATE `42501`) |
| Clés et références intra-tenant | `backend/crates/tenant-db/tests/intra_tenant_keys_integration.rs` | Relation parent/enfant réelle dans le schéma de test `test_intra_tenant` (clé primaire `(tenant_id, id)`, clé étrangère `(tenant_id, membership_id) → tenant_memberships (tenant_id, id)`) : référence intra-tenant acceptée ; référence croisée rejetée `23503` (rôle admin et rôle applicatif sous contexte B) ; `UPDATE` déplaçant vers un autre tenant rejeté `23503` ; doublon `(tenant_id, id)` rejeté `23505` |
| Isolation croisée (US-04-03) | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` et `backend/crates/socle/src/isolation_tests.rs` | Accès par identifiant, `path`, `payload`, `cache`, `stockage`, `job`, `contexte_db`, `role_db` : 0 ligne/0 ligne affectée ou `404`/`403`/`401` sans données ; garde-fou `verifier_modules_isoles` sur `MODULES_EXPOSES` ; rapport `docs/security/isolation-coverage.md` vérifié par test unitaire — voir [`isolation-tests.md`](isolation-tests.md) |
| Isolation des infrastructures (US-04-04) | `backend/crates/tenant-db/tests/infrastructure_isolation.rs` (Redis, MinIO, PostgreSQL réels, `#[ignore]` → CI) et tests unitaires `cache.rs`, `storage.rs`, `jobs.rs` | Cache Redis préfixé et expirant (TTL constaté, valeur A invisible de B, invalidation) ; stockage MinIO privé par préfixe tenant (présigné A/B isolés, non signé `403`, URL altérée `403`, dépôt B sans effet sur A) ; jobs : payload sans tenant/invalide rejeté, tenant archivé/inconnu rejeté avant lecture, contexte RLS du job C ne lit pas l'appartenance A, file Redis cloisonnée et payload forgé rejeté |
| Garde de démarrage | `tenant_db::verify_application_role` appelé par `api` et `worker` | Refus de démarrer avec un rôle SUPERUSER/BYPASSRLS/CREATEROLE/CREATEDB |

Commandes locales (services Docker démarrés, volume initialisé) :

```bash
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
# tests unitaires
cargo test --workspace --all-targets
# tests d'intégration PostgreSQL (migrations + RLS/TenantDb)
DATABASE_URL="postgres://saas:saas_dev_password@localhost:5433/saas_etablissement" \
  cargo test --workspace --all-targets -- --include-ignored
```

Contrôles SQL manuels utiles :

```sql
-- Tables métier sans RLS forcée (doit renvoyer 0 ligne) :
SELECT c.relname
FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p')
  AND c.relname NOT IN ('_sqlx_migrations', 'tenants', 'users', 'login_throttles', 'email_verifications', 'password_reset_tokens', 'sessions', 'session_refresh_history', 'global_role_assignments', 'mfa_credentials', 'mfa_recovery_codes', 'mfa_challenges', 'permissions', 'system_roles', 'system_role_permissions', 'saas_roles', 'saas_role_permissions')
  AND NOT (c.relrowsecurity AND c.relforcerowsecurity);

-- Politiques RLS :
SELECT tablename, policyname, qual, with_check FROM pg_policies
WHERE schemaname = 'public';

-- Attributs du rôle applicatif :
SELECT rolname, rolsuper, rolbypassrls, rolcreaterole, rolcreatedb, rolcanlogin
FROM pg_roles WHERE rolname IN ('app_rw', current_user);
```

## 6. Limites connues (US-04-01 / US-04-02 / US-04-03 / US-04-04)

- Tables métier existantes à ce stade : `tenant_memberships`, `tenant_invitations`,
  `audit_events` (migration 0004), `custom_roles` et `custom_role_permissions`
  (migration 0013), `custom_role_scopes` (migration 0014), toutes de clé
  primaire composite `(tenant_id, id)` sous RLS
  forcée. Les relations métier réelles sont les clés étrangères composites
  `custom_role_permissions (tenant_id, role_id)` et
  `custom_role_scopes (tenant_id, role_id)` → `custom_roles (tenant_id, id)`
  (`ON DELETE CASCADE`) ; les références des autres tables pointent vers les
  tables de plateforme `tenants`/`users` (le `scope_id` de `custom_role_scopes`
  n'a pas encore de FK — tables de structure scolaire : US-06). Le comportement des clés étrangères
  composites est prouvé dans le schéma de test isolé `test_intra_tenant`
  (créé et supprimé par le test) et sur cette relation réelle (SQLSTATE `23503`
  sur référence inter-tenant), et le garde-fou CI impose la règle à chaque
  nouvelle relation métier.
- Les tables des modules suivants devront appliquer les règles du § 4 (RLS et
  clés composites) ; les garde-fous CI les y contraindront.
- `tenants`, `users`, `login_throttles`, `email_verifications`,
  `password_reset_tokens`, `sessions`, `session_refresh_history`,
  `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`,
  `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`,
  `saas_roles` et `saas_role_permissions` restent des tables de plateforme sans RLS ; les
  chemins applicatifs explicites livrés par US-02-01 (migration 0004), US-02-02
  (migration 0005), US-02-03 (migration 0006), US-02-04 (migration 0007),
  US-02-05 (migration 0008), US-02-06 (migration 0009), US-02-07
  (migration 0010), US-02-08 (migration 0011) et US-03-01 (migration 0012) sont les trente-deux
  fonctions `iam_*`
  `SECURITY DEFINER` (voir [`iam-auth.md`](iam-auth.md) § 3) ; US-03-02
  (migration 0013) et US-03-03 (migration 0014) n'ajoutent aucune fonction
  plateforme (tables métier sous RLS uniquement). Les clés étrangères vers ces tables de plateforme restent
  simples par nature (`custom_role_permissions.permission_code` référence
  `permissions (code)` via la FK composite `(permission_code, permission_global)`).
- **Prérequis d'hébergement** : les fonctions `SECURITY DEFINER` lisant
  `tenant_memberships` (RLS forcée) nécessitent un rôle propriétaire
  superutilisateur ou `BYPASSRLS` (§ 2.2) ; en CI le rôle `saas` est
  superutilisateur, ce prérequis restera à vérifier lors du provisioning RDS
  de staging/production.
- `audit_events` est append-only au niveau des privilèges (`SELECT, INSERT`
  pour `app_rw`) ; l'immuabilité renforcée (déclencheurs, séparation du journal)
  relève d'US-18-01.
- La suite d'attaques croisées bloquante (par identifiant d'un autre tenant,
  path, payload, cache, stockage, jobs) est livrée par **US-04-03** : voir
  [`docs/runbooks/isolation-tests.md`](isolation-tests.md) et le rapport
  [`docs/security/isolation-coverage.md`](../security/isolation-coverage.md).
- Le provisionnement du secret `APP_DATABASE_URL` en staging dépend de
  l'infrastructure AWS (non encore déployée) ; le job `validate-secrets` est
  prêt et vérifie sa présence via Secrets Manager.
- La portée transactionnelle repose sur la discipline de code : seul
  `TenantDb::begin` doit être utilisé pour les tables métier (revue de code et
  tests d'intégration en garde-fou).
- US-04-04 fournit des clients d'infrastructure minimaux sans dépendance
  externe (RESP2 sur `tokio::net::TcpStream`, présignature SigV4 avec `ring`)
  couvrant les opérations du socle (`GET`/`SET EX`/`DEL`/`TTL`/`EXPIRE`/
  `LPUSH`/`RPOP`, `GET`/`PUT` path-style) ; ils sont prouvés contre Redis 7 et
  MinIO en CI. Limites : pas de TLS `rediss://` ni de `verify` de certificat
  côté clients (à ajouter pour un Redis/S3 managé hors VPC), pas de file de
  rebut (un payload de job invalide est consommé puis rejeté), aucun endpoint
  HTTP métier ne consomme encore ces clients (seul le worker vérifie leur
  configuration au démarrage). Le chiffrement au repos du bucket et les URL
  `Content-Disposition: attachment` relèvent du provisioning AWS (architecture
  § 9.6) et des endpoints fichiers à venir.
