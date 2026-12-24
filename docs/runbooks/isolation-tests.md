# Runbook — Suite de tests d'isolation croisée

> Story : **US-04-03** — Exécuter la suite de tests d'isolation croisée
> (sprint S2, tranches `.a` à `.d`), étendue par **US-02-01** aux tables
> `tenant_invitations` et `audit_events` (invitations et journal d'audit),
> par **US-02-02** à l'endpoint de connexion (table de plateforme
> `login_throttles`, sans privilège direct pour `app_rw`), par **US-02-03**
> aux endpoints de vérification d'e-mail (table de plateforme
> `email_verifications`, sans privilège direct pour `app_rw`), par
> **US-02-04** aux endpoints de sessions et de choix/bascule d'établissement
> (table de plateforme `sessions`, sans privilège direct pour `app_rw`,
> re-vérification d'appartenance côté serveur), par **US-02-05** à l'endpoint
> de rafraîchissement rotatif (table de plateforme `session_refresh_history`,
> sans privilège direct pour `app_rw`, audit de la révocation de famille dans
> le tenant de la session), par **US-02-06** aux endpoints de sessions et
> appareils (liste limitée aux sessions de l'utilisateur authentifié, aucune
> session d'un tiers visible ou révocable, audit dans le tenant de la session
> révoquée) et par **US-02-07** aux endpoints de réinitialisation de mot de
> passe (table de plateforme `password_reset_tokens`, sans privilège direct
> pour `app_rw`, jeton global propre au compte, réponse 202 générique sans
> énumération, audit tenanté par établissement actif) et par **US-02-08** aux
> endpoints MFA et à la connexion en deux étapes (tables de plateforme
> `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes` et
> `mfa_challenges`, sans privilège direct pour `app_rw`, secret TOTP chiffré
> au repos, codes de secours hachés, défi de vérification lié à l'utilisateur,
> audit tenanté par établissement actif) et par **US-03-01** au catalogue de
> permissions et rôles système (tables de plateforme `permissions`,
> `system_roles`, `system_role_permissions`, `saas_roles` et
> `saas_role_permissions`, sans privilège direct pour `app_rw`, catalogue
> global en lecture seule sans donnée de tenant, aucune permission `saas.*`
> exposée à un établissement), et par **US-03-02** aux rôles personnalisés
> d'établissement (tables métier sous RLS forcée `custom_roles` et
> `custom_role_permissions`, endpoints `/api/v1/roles/custom…` : un rôle d'un
> autre établissement est introuvable en `404 ROLE_NOT_FOUND` générique et
> absent de la liste), et par **US-03-03** aux portées des rôles
> (table métier sous RLS forcée `custom_role_scopes`, clé étrangère composite
> inter-tenant, unicité `NULLS NOT DISTINCT`, filtre serveur
> `?scope_type=&scope_id=` appliqué dans le contexte RLS du tenant), et par
> **US-04-04** aux vecteurs d'infrastructure réels : cache Redis
> (`tenant_db::cache::TenantCache`, clés `t:{tenant_id}:…` avec TTL
> obligatoire), stockage objet (`tenant_db::storage::TenantStorage`, préfixe
> `tenants/{tenant_id}/…`, bucket privé, URLs présignées SigV4 ≤ 900 s) et
> jobs (`tenant_db::jobs`, payload porteur et vérificateur du tenant, file
> Redis `t:{tenant_id}:jobs:{file}`).
> Références : architecture § 6.3, § 6.4, § 6.6 ; PRD § 10 ; story
> `docs/planning/stories/01-foundation.md`.
> Rapport de couverture consultable :
> [`docs/security/isolation-coverage.md`](../security/isolation-coverage.md).

## 1. Ce que la suite prouve

La suite bloque toute fuite entre tenants avant fusion. Elle couvre les huit
vecteurs de l'architecture § 6.6 :

| Code vecteur | Test | Preuve attendue |
|---|---|---|
| `identifiant` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` | `SELECT`/`UPDATE`/`DELETE` par identifiant d'une ligne d'un autre tenant (`tenant_memberships`, `tenant_invitations`, `audit_events`, `custom_roles`, `custom_role_permissions`, `custom_role_scopes`) sous le contexte A : 0 ligne lue, 0 ligne affectée (ou `42501` pour l'append-only), donnée du tenant B intacte (vérifiée côté admin) ; endpoints `/api/v1/roles/custom…` : rôle d'un autre tenant → `404 ROLE_NOT_FOUND` |
| `payload` | `cross_tenant_isolation.rs` + `backend/crates/socle/src/isolation_tests.rs` | Base : `INSERT`/`UPDATE` avec `tenant_id` forgé → SQLSTATE `42501` (y compris `tenant_invitations`, `audit_events`, `custom_roles`, `custom_role_permissions` et `custom_role_scopes`) ; clé étrangère composite inter-tenant de `custom_role_scopes` (rôle d'un autre tenant) → `23503` ; HTTP : `POST` avec `tenant_id` ≠ contexte → `403` `{"error":"forbidden"}`, aucune ligne créée ; jeton d'invitation d'un autre tenant → `404` `INVITATION_INVALID` sans données ; rôle personnalisé d'un autre tenant → `404 ROLE_NOT_FOUND` ; filtre de portée invalide → `422` sans données |
| `path` | `backend/crates/socle/src/isolation_tests.rs` + `backend/crates/socle/src/iam_tests.rs` | `GET /isolation-test/memberships/{id_autre_tenant}` → `404` `{"error":"not_found"}` sans données ; chemins forgés (traversée `..`, préfixe d'un autre tenant, segment vide) → `404`/`401` sans données ; requête sans tenant → `401` ; jeton d'invitation altéré (préfixe tenant A + secret du tenant B) → `404` générique sans mention du tenant ni de l'e-mail d'origine |
| `cache` | `backend/crates/tenant-db/src/cache.rs` (unitaire) + `backend/crates/tenant-db/tests/infrastructure_isolation.rs` (Redis réel, CI) | Clés Redis préfixées `t:{tenant_id}:` avec TTL obligatoire (`EX`, 1 s à 7 jours, valeur hors borne refusée sans commande) : sur Redis réel, le TTL constaté est entre 1 et 120 s, une lecture du tenant B sur la même clé logique ne retourne jamais la valeur du tenant A et l'invalidation explicite est effective |
| `stockage` | `backend/crates/tenant-db/src/storage.rs` (unitaire) + `backend/crates/tenant-db/tests/infrastructure_isolation.rs` (MinIO réel, CI) | Chemins objet préfixés `tenants/{tenant_id}/`, traversée `..`, chemin absolu et séparateur `\` refusés ; URLs présignées SigV4 `GET`/`PUT` de 1 à 900 s sur bucket privé : sur MinIO réel, dépôt + lecture présignés du tenant A, accès non signé → `403`, URL altérée (préfixe d'un autre tenant, signature inchangée) → `403`, objet A du tenant A lisible par A seul (`404`/`403` pour B), dépôt B sous le même chemin relatif sans effet sur l'objet de A, secret jamais dans l'URL |
| `job` | `backend/crates/tenant-db/src/jobs.rs` (unitaire) + `backend/crates/tenant-db/tests/infrastructure_isolation.rs` (Redis + PostgreSQL réels, CI) | Payload sans tenant ou invalide rejeté (`TenantJob::depuis_json`), tenant inconnu ou archivé rejeté avant toute lecture (`verifier_tenant_actif`, `ouvrir_contexte_job`), contexte RLS du job C ne lit pas l'appartenance A ; file Redis `t:{tenant_id}:jobs:{file}` expirante et cloisonnée (job A invisible de B, payload au tenant forgé rejeté `TenantIncoherent`) |
| `contexte_db` | `cross_tenant_isolation.rs` | Requête sans `SET LOCAL` sur `tenant_memberships`, `tenant_invitations`, `audit_events`, `custom_roles`, `custom_role_permissions`, `custom_role_scopes` → erreur PostgreSQL (aucune ligne) ; append-only : `UPDATE`/`DELETE` sur `audit_events` sous le propre contexte du tenant → SQLSTATE `42501`, lignes intactes |
| `role_db` | `cross_tenant_isolation.rs` | `verify_application_role` accepte `app_rw` (sans `BYPASSRLS`) et refuse le rôle admin/superutilisateur ; `app_rw` ne peut ni modifier ni supprimer une entrée d'audit (privilèges `SELECT, INSERT` uniquement) |

Les vecteurs HTTP sont exercés sur un **module de test représentatif**
(`/isolation-test/memberships`, compilé uniquement sous `#[cfg(test)]` dans
`backend/crates/socle/src/isolation_tests.rs`) adossé à la table métier réelle
`tenant_memberships` et au wrapper `TenantDb` ; il n'est jamais monté dans
`build_app` (voir § 5 limites).

## 2. Matrice et garde-fous CI

- **Inventaire** : `tenant_db::isolation::MODULES_EXPOSES` déclare chaque module
  exposé (code, table métier, fichiers de tests) ; `VECTEURS_ISOLATION` liste
  les huit vecteurs.
- **Garde-fou sur les tables** : `verifier_modules_isoles`
  (`backend/crates/worker/tests/migrations_integration.rs`) échoue si une table
  métier de `public` (hors allowlist `TABLES_PLATEFORME` : `_sqlx_migrations`,
  `tenants`, `users`, `login_throttles`, `email_verifications`,
  `password_reset_tokens`, `sessions`, `session_refresh_history`,
  `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`,
  `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`,
  `saas_roles`, `saas_role_permissions`)
  n'est pas déclarée dans `MODULES_EXPOSES`.
- **Garde-fou sur le rapport** : le test unitaire
  `tenant_db::isolation::tests::le_rapport_de_couverture_reference_chaque_module_et_vecteur`
  échoue si un module ou un vecteur n'est pas mentionné dans
  `docs/security/isolation-coverage.md`.
- **Blocage de la fusion** : le job `backend` exécute ces tests avec
  `--include-ignored` contre PostgreSQL 17 éphémère ; tout échec rend la PR
  rouge. Le statut `backend` est un statut requis déclaré dans
  [`docs/runbooks/ci.md`](ci.md) § 3 (protection de branche activée le
  2026-12-19 sur `main` avec les dix statuts requis).
- **Rapport d'exécution** : les tests d'isolation écrivent un compte rendu
  Markdown par vecteur (`cross-tenant-isolation-db.md`,
  `cross-tenant-isolation-http.md`, `cross-tenant-isolation-infra.md` pour
  Redis/MinIO/jobs) lorsque `ISOLATION_REPORT_DIR` est défini.
  En CI, le répertoire `${{ github.workspace }}/isolation-report` est publié
  dans l'artefact **`isolation-report`** du job `backend` (conservation 14
  jours) ; le rapport de couverture versionné reste consultable sans artefact
  dans `docs/security/isolation-coverage.md`.
- **Infrastructure CI** : le job `backend` démarre trois services éphémères —
  PostgreSQL 17, Redis 7 (`REDIS_URL`) et MinIO (`S3_ENDPOINT`,
  `S3_REGION`, `S3_BUCKET=saas-etablissement-dev`, `S3_ACCESS_KEY_ID`,
  `S3_SECRET_ACCESS_KEY`, bucket privé créé par `MINIO_DEFAULT_BUCKETS`).
  `infrastructure_isolation.rs` exerce les clients réels contre ces services ;
  les identifiants sont éphémères et propres au runner.

## 3. Exécution locale

```bash
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
# tests unitaires (dont scope, cache, stockage, jobs, inventaire et couverture)
cargo test --workspace --all-targets
# tests d'intégration PostgreSQL, Redis et MinIO (dont la suite d'isolation)
docker compose up -d   # depuis la racine du dépôt
DATABASE_URL="postgres://saas:saas_dev_password@localhost:5433/saas_etablissement" \
REDIS_URL="redis://localhost:6379" \
S3_ENDPOINT="http://localhost:9000" S3_REGION="us-east-1" \
S3_BUCKET="saas-etablissement-dev" \
S3_ACCESS_KEY_ID="saas_minio" S3_SECRET_ACCESS_KEY="saas_minio_dev_password" \
ISOLATION_REPORT_DIR="$PWD/../isolation-report" \
  cargo test --workspace --all-targets -- --include-ignored
```

Les tests unitaires de `cache.rs`, `storage.rs` et `jobs.rs` utilisent un faux
serveur Redis en mémoire et des signatures SigV4 recalculées : ils tournent
sans Docker ni réseau.

Sans `ISOLATION_REPORT_DIR`, les tests s'exécutent à l'identique mais n'écrivent
aucun fichier de rapport.

## 4. Ajouter un module exposé

1. Ajouter une entrée dans `MODULES_EXPOSES`
   (`backend/crates/tenant-db/src/isolation.rs`) avec sa table métier et ses
   fichiers de tests.
2. Ajouter ses tests d'accès par identifiant d'un autre tenant (base via
   `TenantDb`, HTTP via un routeur de test ou le module réel) couvrant `path`,
   `payload`, `cache`, `stockage` et `job` selon les vecteurs applicables.
3. Compléter `docs/security/isolation-coverage.md` (§ 1 et § 2) : le test
   unitaire et le garde-fou sur les tables échouent sinon.
4. Appliquer RLS et clés composites selon
   [`docs/runbooks/multi-tenant-rls.md`](multi-tenant-rls.md) § 4.

## 5. Limites connues

- Les seuls endpoints métier réels à ce stade sont ceux d'US-02-01, US-02-02,
  US-02-03, US-02-04, US-02-05, US-02-06, US-02-07, US-02-08, US-03-01,
  US-03-02 et US-03-03 (`POST /api/v1/invitations`,
  `POST /api/v1/invitations/accept`, `POST /api/v1/auth/login`,
  `POST /api/v1/auth/verify-email`, `POST /api/v1/auth/resend-verification`,
  `POST /api/v1/auth/request-password-reset`,
  `POST /api/v1/auth/reset-password`,
  `POST /api/v1/auth/select-tenant`, `POST /api/v1/auth/switch-tenant`,
  `POST /api/v1/auth/refresh`, `GET /api/v1/auth/session`,
  `POST /api/v1/auth/logout`, `GET /api/v1/auth/sessions`,
  `DELETE /api/v1/auth/sessions/{session_id}`,
  `POST /api/v1/auth/sessions/revoke-others`,
  `GET /api/v1/auth/mfa`, `POST /api/v1/auth/mfa/enroll`,
  `POST /api/v1/auth/mfa/confirm`, `POST /api/v1/auth/mfa/verify`,
  `POST /api/v1/auth/step-up`, `GET /api/v1/roles`, `GET /api/v1/permissions`
  et `/api/v1/roles/custom…`), couverts par
  `backend/crates/socle/src/iam_tests.rs`, `backend/crates/socle/src/auth_tests.rs`,
  `backend/crates/socle/src/email_verification_tests.rs`,
  `backend/crates/socle/src/auth_session_tests.rs`,
  `backend/crates/socle/src/auth_refresh_tests.rs`,
  `backend/crates/socle/src/auth_sessions_tests.rs`,
  `backend/crates/socle/src/password_reset_tests.rs`,
  `backend/crates/socle/src/mfa_tests.rs`,
  `backend/crates/socle/src/roles_tests.rs` et
  `backend/crates/socle/src/roles_personnalises_tests.rs` (pour la connexion : audit
  tenanté par établissement actif, filtrage des établissements suspendus,
  aucun privilège direct de `app_rw` sur `login_throttles` ; pour la
  vérification d'e-mail : jeton propre au compte global, réponse générique au
  renvoi, audit tenanté par établissement actif, aucun privilège direct de
  `app_rw` sur `email_verifications` ; pour les sessions : jeton d'accès scopé
  tenant vérifié en base, `select-tenant`/`switch-tenant` refusant en `403` un
  tenant non autorisé même avec un `tenant_id` valide, audit tenanté par
  établissement, aucun privilège direct de `app_rw` sur `sessions` ; pour le
  rafraîchissement : jeton opaque haché, rotation et historique sans privilège
  direct de `app_rw` sur `session_refresh_history`, audit dans le tenant de la
  session, aucune donnée d'un autre tenant ; pour les sessions et appareils :
  la liste ne renvoie que les sessions de l'utilisateur authentifié (la
  session d'un autre utilisateur est absente), la révocation ciblée sur la
  session d'un autre utilisateur reste sans effet, audit dans le tenant de la
  session révoquée ; pour la réinitialisation de mot de passe : jeton propre
  au compte global, réponse 202 générique sans énumération, aucune donnée
  d'un autre utilisateur ou tenant retournée, révocation de toutes les sessions
  de l'utilisateur, audit tenanté par établissement actif, aucun privilège
  direct de `app_rw` sur `password_reset_tokens` ; pour le MFA : défi de
  vérification lié à l'utilisateur et à l'expiration, secret TOTP chiffré au
  repos (AES-256-GCM), codes de secours hachés et à usage unique, aucune
  donnée d'un autre utilisateur retournée, audit tenanté par établissement
  actif, aucun privilège direct de `app_rw` sur `global_role_assignments`,
  `mfa_credentials`, `mfa_recovery_codes` ni `mfa_challenges` ; pour le
  catalogue RBAC : catalogue global en lecture seule, aucune donnée
  d'établissement, aucun rôle SaaS ni permission `saas.*` exposé, code SaaS
  refusé à l'invitation, aucun privilège direct de `app_rw` sur `permissions`,
  `system_roles`, `system_role_permissions`, `saas_roles` ni
  `saas_role_permissions` ; pour les rôles personnalisés : toutes les requêtes
  passent par `TenantDb`, un rôle d'un autre établissement est introuvable en
  GET/PUT/DELETE/activate/deactivate (`404 ROLE_NOT_FOUND` générique) et absent
  de `GET /api/v1/roles/custom`, clé étrangère composite intra-tenant et
  cascade `custom_role_permissions` → `custom_roles`, aucun rôle de l'autre
  établissement modifié ou supprimé ; pour les portées : table métier
  `custom_role_scopes` sous RLS forcée, clé étrangère composite inter-tenant
  refusée en `23503`, filtre serveur exécuté dans `TenantDb::begin` du tenant
  de la session, cascade à la suppression du rôle) ; les
  autres vecteurs HTTP `path` et `payload` sont exercés sur le module de test
  `isolation_tests.rs` (représentatif, jamais monté en production) ; chaque
  module métier exposé devra ajouter ses propres tests par identifiant d'un
  autre tenant (le garde-fou sur les tables et le rapport l'imposent).
- Les clients d'infrastructure sont branchés depuis US-04-04
  (`tenant_db::cache::TenantCache`, `tenant_db::storage::TenantStorage`,
  `tenant_db::jobs`) et couverts par des tests unitaires (faux Redis en
  mémoire, signatures recalculées) et par `infrastructure_isolation.rs` contre
  Redis, MinIO et PostgreSQL réels en CI. Limites connues à ce stade : la file
  de jobs n'a pas de file de rebut — un payload invalide ou au tenant forgé est
  consommé (`RPOP`) puis rejeté sans être rejoué ; les clients Redis/S3 sont
  des implémentations minimales maison (RESP2 sur `tokio::net::TcpStream`,
  présignature SigV4 `ring`) couvrant `GET`/`SET EX`/`DEL`/`TTL`/`EXPIRE`/
  `LPUSH`/`RPOP` et `GET`/`PUT` path-style, à remplacer par des SDK éprouvés
  lors du branchement des fonctionnalités métier (fichiers, notifications) ;
  aucun endpoint HTTP métier n'utilise encore ces clients, seul le worker les
  vérifie au démarrage (`REDIS_URL`, `S3_*`).
- La protection de branche GitHub, indisponible sur le dépôt privé en plan
  gratuit (API `403`), a été activée le 2026-12-19 sur `main` après le passage
  du dépôt en public (les dix statuts de la CI sont requis, poussées directes
  et suppressions bloquées) — voir `docs/runbooks/ci.md` § 3.
