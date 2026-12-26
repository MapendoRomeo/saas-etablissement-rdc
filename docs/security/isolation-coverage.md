# Rapport de couverture — Isolation croisée des tenants (US-04-03)

> Story : **US-04-03** — Exécuter la suite de tests d'isolation croisée (sprint
> S2, tranches `.a` à `.d`) ; étendue par **US-02-01** (tables
> `tenant_invitations` et `audit_events`), **US-02-02** (endpoint de
> connexion et table de plateforme `login_throttles`), **US-02-03**
> (endpoints de vérification d'e-mail et table de plateforme
> `email_verifications`), **US-02-04** (endpoints de sessions et de
> choix/bascule d'établissement et table de plateforme `sessions`),
> **US-02-05** (endpoint de rafraîchissement rotatif et table de plateforme
> `session_refresh_history`), **US-02-06** (endpoints de sessions et
> appareils : liste limitée à l'utilisateur authentifié, révocation ciblée ou
> de toutes les autres sessions, audit dans le tenant de la session révoquée)
> et **US-02-07** (endpoints de réinitialisation de mot de passe et table de
> plateforme `password_reset_tokens` : jeton global propre au compte, réponse
> générique sans énumération, révocation des sessions, audit tenanté) et
> **US-02-08** (endpoints MFA et connexion en deux étapes, tables de plateforme
> `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes` et
> `mfa_challenges` : secret TOTP chiffré au repos, codes de secours hachés,
> défi lié à l'utilisateur, audit tenanté par établissement actif) et
> **US-03-01** (endpoints du catalogue `GET /api/v1/roles` et
> `GET /api/v1/permissions`, tables de plateforme `permissions`,
> `system_roles`, `system_role_permissions`, `saas_roles` et
> `saas_role_permissions` : catalogue global en lecture seule sans donnée
> d'établissement, aucune permission `saas.*` ni rôle SaaS exposé, séparation
> déclarative SaaS / tenant) et **US-03-02** (endpoints des rôles personnalisés
> `GET`/`POST /api/v1/roles/custom`, `GET`/`PUT`/`DELETE /api/v1/roles/custom/{role_id}`,
> `POST /api/v1/roles/custom/{role_id}/activate` et `/deactivate`, tables
> métier `custom_roles` et `custom_role_permissions` : rôles composés par
> l'établissement sous RLS de tenant, permissions de tenant uniquement,
> suppression d'un rôle utilisé soumise à confirmation explicite, audit
> `iam.role_*`) et **US-03-03** (portées des rôles personnalisés : table métier
> `custom_role_scopes`, ciblage école, campus, niveau, grade, section ou classe,
> filtrage serveur de la liste `GET /api/v1/roles/custom?scope_type=&scope_id=`,
> refus hors portée via `iam::portee::autoriser`, audit
> `iam.role_scope_updated`) et **US-03-06** (niveaux d'enseignement activés
> `GET`/`PUT /api/v1/tenant/education-levels`, table métier
> `tenant_education_levels` ; attributions de rôles
> `GET`/`POST /api/v1/users/{user_id}/roles`,
> `DELETE /api/v1/users/{user_id}/roles/{assignment_id}`, tables métier
> `membership_role_assignments` et `membership_role_scopes` : rôle système ou
> personnalisé dans un périmètre, auteur et date enregistrés, retrait effectif
> immédiat sans attendre l'expiration du jeton, refus `422 ROLE_NOT_APPLICABLE`
> d'un rôle secondaire-only sans niveau `secondaire`, anti-escalade et audit
> `iam.role_assigned` / `iam.role_removed`) et **US-03-07** (consultation et
> export du journal d'audit : `GET /api/v1/audit/events` et
> `GET /api/v1/audit/events/export`, permission `audit.read`, transaction
> `TenantDb` sous RLS + filtre explicite `tenant_id`, aucun événement d'un
> autre établissement même via les filtres, lecture seule et export CSV
> plafonné à 5 000 entrées audité `audit.exported`) et **US-04-04** (clients
> réels d'infrastructure : cache Redis `tenant_db::cache::TenantCache` (clés
> `t:{tenant_id}:…` avec TTL obligatoire et invalidation explicite), stockage
> objet `tenant_db::storage::TenantStorage` (préfixe `tenants/{tenant_id}/…`,
> bucket privé, URLs présignées SigV4 ≤ 900 s), jobs
> `tenant_db::jobs::{TenantJob, verifier_tenant_actif, ouvrir_contexte_job,
> TenantQueue}` (payload porteur et vérificateur du tenant, file Redis
> `t:{tenant_id}:jobs:{file}` expirante, tenant inactif/invalide rejeté avant
> toute lecture ; test d'intégration `infrastructure_isolation.rs` contre
> Redis, MinIO et PostgreSQL réels en CI) et **US-18-01** (journal d'audit
> append-only complet : migration 0017 ajoutant `before_data`, `after_data`,
> `ip_address`, `device`, les index `(tenant_id, action, created_at DESC)` et
> `(tenant_id, request_id)`, et des déclencheurs refusant `UPDATE`, `DELETE`
> et `TRUNCATE` même pour le propriétaire ; écriture centralisée
> `journal_audit::ecrire_evenement` dans la transaction `TenantDb` sous RLS,
> masquage des données sensibles) et **US-18-02** (matrice des actions
> sensibles `audit_matrice::ACTIONS_AUDIT` : 36 actions V0, 6 catégories
> instrumentées et 5 catégories prévues, refus à l'exécution des actions non
> répertoriées, garde-fou CI action → test → rapport de couverture) et
> **US-05-01** (provisionnement d'un tenant et de son administrateur initial :
> `POST /api/v1/platform/tenants` et fonctions plateforme
> `iam_permissions_globales_utilisateur` et `iam_creer_tenant_plateforme` de la
> migration 0018, contrôle global `saas.tenant.approve`, tenant créé en
> `configuration`, invitation initiale `PROMOTEUR` expirante, aucune donnée
> métier d'un autre tenant lue ou écrite, audit `tenant.provisioned` et
> `iam.invitation_created`), **US-05-02** (cycle de vie d'un tenant :
> `GET /api/v1/platform/tenants` et transitions motivées
> `activate`/`suspend`/`reactivate`/`archive` via les fonctions plateforme
> `iam_lister_tenants_plateforme` et `iam_transitionner_tenant_plateforme` de
> la migration 0019, permissions globales `saas.tenant.read`,
> `saas.tenant.approve`, `saas.tenant.suspend`, `saas.tenant.archive`,
> suspension et archivage révoquant immédiatement les sessions actives du
> tenant (`tenant_suspended`/`tenant_archived`) et fermant connexions et
> opérations métier (`403 TENANT_INACTIVE`, `401 SESSION_INVALID`), aucune
> donnée supprimée, audit `tenant.activated`, `tenant.suspended`,
> `tenant.reactivated` et `tenant.archived`).
> Références : architecture § 6.3, § 6.4, § 6.6 ; PRD § 10 ; story
> `docs/planning/stories/01-foundation.md` ; runbooks
> [`docs/runbooks/isolation-tests.md`](../runbooks/isolation-tests.md) et
> [`docs/runbooks/iam-auth.md`](../runbooks/iam-auth.md).
> Dernière mise à jour : 2026-12-24.

Ce rapport est **vérifié en CI** : le test unitaire
`tenant_db::isolation::tests::le_rapport_de_couverture_reference_chaque_module_et_vecteur`
échoue si un module de `MODULES_EXPOSES` ou un vecteur de `VECTEURS_ISOLATION`
n'est pas mentionné ici, et le garde-fou `verifier_modules_isoles`
(`backend/crates/worker/tests/migrations_integration.rs`) échoue si une table
métier de `public` n'est pas déclarée dans `MODULES_EXPOSES`.

## 1. Modules exposés

| Code module | Table métier | Tests d'isolation | État |
|---|---|---|---|
| `iam.appartenances` | `tenant_memberships` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (base, cache, stockage, job) ; `backend/crates/socle/src/isolation_tests.rs` (HTTP : path, payload, 404/403) | Couvert |
| `iam.invitations` | `tenant_invitations` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte) ; `backend/crates/socle/src/iam_tests.rs` (HTTP : jeton d'un tenant, contextes, non-énumération) ; `backend/crates/socle/src/plateforme_tests.rs` (HTTP US-05-01 : invitation initiale auditée, sans jeton ni donnée d'un autre tenant) | Couvert |
| `audit.journal` | `audit_events` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte, append-only) ; `backend/crates/socle/src/iam_tests.rs` (écriture d'audit sous contexte) ; `backend/crates/socle/src/plateforme_tests.rs` (US-05-01 : audit transactionnel `tenant.provisioned` et invitation initiale, tenant en `configuration` isolé) ; `backend/crates/socle/src/audit_tests.rs` (HTTP US-03-07 : `GET /api/v1/audit/events` et `/export` filtrés par tenant et permission `audit.read`, aucun événement d'un autre établissement, export audité `audit.exported` ; US-18-01 : entrée complète IP/appareil/`request_id`/avant-après, masquage persistant, cinq index, `UPDATE`/`DELETE`/`TRUNCATE` refusés `42501` même pour admin ; US-18-02 : matrice des actions sensibles, garde-fou `audit_matrice::tests` action → test → rapport et refus d'une action non répertoriée) | Couvert |
| `iam.roles_personnalises` | `custom_roles` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte) ; `backend/crates/socle/src/roles_personnalises_tests.rs` (HTTP : liste, identifiant d'un autre tenant → `404 ROLE_NOT_FOUND`, code réservé, audit) | Couvert |
| `iam.permissions_roles_personnalises` | `custom_role_permissions` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte, cascade) ; `backend/crates/socle/src/roles_personnalises_tests.rs` (permissions de tenant uniquement, `saas.*` refusé et interdit en base) | Couvert |
| `iam.portees_roles_personnalises` | `custom_role_scopes` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte, cascade, clé étrangère composite inter-tenant) ; `backend/crates/socle/src/roles_personnalises_tests.rs` (portées des six types, filtrage serveur, audit `iam.role_scope_updated`, contraintes `CHECK`/unicité en base) | Couvert |
| `iam.niveaux_education` | `tenant_education_levels` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte) ; `backend/crates/socle/src/attributions_roles_tests.rs` (HTTP : lecture, remplacement validé, audit, `409 EDUCATION_LEVEL_IN_USE`) | Couvert |
| `iam.attributions_roles` | `membership_role_assignments` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte, cascade) ; `backend/crates/socle/src/attributions_roles_tests.rs` (HTTP : attribution, retrait effectif immédiat, anti-escalade, identifiant d'un autre tenant → `404`, audit) | Couvert |
| `iam.portees_attributions_roles` | `membership_role_scopes` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (identifiant, payload, contexte, cascade) ; `backend/crates/socle/src/attributions_roles_tests.rs` (portées d'attribution validées, couverture par le rôle personnalisé, audit `iam.role_assigned`) | Couvert |

Seuls les endpoints techniques (`/health/*`, `/version`, `/metrics`), les
endpoints IAM d'US-02-01, US-02-02, US-02-03, US-02-04, US-02-05, US-02-06,
US-02-07, US-02-08, US-03-01, US-03-02, US-03-03, US-03-06 et US-03-07 et
l'endpoint de provisionnement d'US-05-01 (`POST /api/v1/platform/tenants`)
existent à ce stade
(`POST /api/v1/invitations`, `POST /api/v1/invitations/accept`,
`POST /api/v1/auth/login`, `POST /api/v1/auth/verify-email`,
`POST /api/v1/auth/resend-verification`,
`POST /api/v1/auth/request-password-reset`,
`POST /api/v1/auth/reset-password`, `POST /api/v1/auth/select-tenant`,
`POST /api/v1/auth/switch-tenant`, `POST /api/v1/auth/refresh`,
`GET /api/v1/auth/session`, `POST /api/v1/auth/logout`,
`GET /api/v1/auth/sessions`, `DELETE /api/v1/auth/sessions/{session_id}`,
`POST /api/v1/auth/sessions/revoke-others`, `GET /api/v1/auth/mfa`,
`POST /api/v1/auth/mfa/enroll`, `POST /api/v1/auth/mfa/confirm`,
`POST /api/v1/auth/mfa/verify`, `POST /api/v1/auth/step-up`,
`GET /api/v1/roles`, `GET /api/v1/permissions`,
`GET /api/v1/roles/custom`, `POST /api/v1/roles/custom`,
`GET /api/v1/roles/custom/{role_id}`, `PUT /api/v1/roles/custom/{role_id}`,
`DELETE /api/v1/roles/custom/{role_id}`,
`POST /api/v1/roles/custom/{role_id}/activate`,
`POST /api/v1/roles/custom/{role_id}/deactivate`,
`GET /api/v1/users/{user_id}/roles`, `POST /api/v1/users/{user_id}/roles`,
`DELETE /api/v1/users/{user_id}/roles/{assignment_id}`,
`GET /api/v1/tenant/education-levels`,
`PUT /api/v1/tenant/education-levels`, `GET /api/v1/audit/events`,
`GET /api/v1/audit/events/export`, `POST /api/v1/platform/tenants`)
existent à ce stade.
Les tables `custom_roles` et `custom_role_permissions` (migration 0013) ainsi
que `custom_role_scopes` (migration 0014) sont
des tables métier rattachées au tenant (RLS `tenant_isolation`, `GRANT
SELECT, INSERT, UPDATE, DELETE` à `app_rw`) et non des tables de plateforme :
elles sont donc déclarées dans `MODULES_EXPOSES` et couvertes par la suite
d'isolation croisée. Il en va de même pour `tenant_education_levels`,
`membership_role_assignments` et `membership_role_scopes` (migration 0016,
US-03-06) : tables métier tenantées sous RLS forcée et `GRANT` à `app_rw`,
déclarées dans `MODULES_EXPOSES` (`iam.niveaux_education`,
`iam.attributions_roles`, `iam.portees_attributions_roles`) et couvertes par
la suite d'isolation croisée.
Les tables de plateforme `login_throttles` (migration 0005),
`email_verifications` (migration 0006), `sessions` (migrations 0007 et 0009),
`session_refresh_history` (migration 0008), `password_reset_tokens`
(migration 0010), `global_role_assignments`, `mfa_credentials`,
`mfa_recovery_codes` et `mfa_challenges` (migration 0011),
`permissions`, `system_roles`, `system_role_permissions`, `saas_roles` et
`saas_role_permissions` (migration 0012) n'ont aucun privilège
direct pour
`app_rw` (comme `users`/`tenants`) et n'entrent donc pas dans
`MODULES_EXPOSES`. Il en va de même de la file `outbox_events` (migration 0020) et
de `worker_heartbeat` (migration 0058) : pour `/metrics`, l'API n'en lit que des
totaux, toutes écoles réunies, sans école ni contenu, par `outbox_mesurer()` et
`worker_dernier_battement()`. Il en va encore de même de `school_applications`
(migration 0065, FR-SAAS-001 à 003) : une demande d'inscription est déposée sans compte,
avant qu'une école n'existe. Un visiteur n'en lit que l'état, par le hachage de son jeton
de suivi (`saas_suivre_demande`), et n'y ajoute qu'une réponse à une mise en attente
(`saas_repondre_demande`) ; la plateforme passe par `saas_demandes` et
`saas_trancher_demande`, qui revérifient `saas.tenant.read` et `saas.tenant.approve`, et
`saas_doublons_demandes` ne dit jamais qu'une adresse a un compte dans une école
(`demandes_tests.rs`). Il en va enfin de même de `saas_settings`, `saas_expenses`,
`saas_messages` et `saas_message_schools` (migration 0066, FR-SAAS-006, 007 et 010) : les
réglages, les dépenses et les messages de l'éditeur. Chaque fonction qui les lit ou les
écrit revérifie sa permission `saas.*` en base ; `saas_parametres()` seule se lit sans
droit, et ne rend que l'identité de l'éditeur, son adresse et des délais. Le tableau de
bord (`saas_vue_d_ensemble`) ne rend que des totaux et, d'une école, son nom et son
abonnement ; le journal de la plateforme (`saas_journal`) ne lit que les actes de la
plateforme, jamais ceux d'une école chez elle (`module-platform/tests/{pilotage,comptes}`).
Le provisionnement d'un tenant (US-05-01, migration 0018)
passe par `iam_creer_tenant_plateforme`, qui re-vérifie
`saas.tenant.approve` et écrit `tenants` dans la même transaction que
l'invitation initiale ; aucune donnée métier d'un autre établissement n'est
lue ou écrite par la plateforme, et `plateforme_tests` vérifie qu'aucune ligne
d'un autre tenant n'est accessible pendant l'opération. Toute nouvelle table
métier fera échouer la CI tant qu'elle n'est pas déclarée et couverte.

## 2. Matrice vecteurs × modules

| Code vecteur | Libellé (architecture § 6.6) | `iam.appartenances` | `iam.invitations` | `audit.journal` | `iam.roles_personnalises` | `iam.permissions_roles_personnalises` | `iam.portees_roles_personnalises` | `iam.niveaux_education` | `iam.attributions_roles` | `iam.portees_attributions_roles` | Preuve |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `identifiant` | Accès par identifiant d'un autre tenant | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | `SELECT`/`UPDATE`/`DELETE` par identifiant d'une ligne d'un autre tenant sous le contexte A : 0 ligne, `UPDATE`/`DELETE` 0 ligne affectée, donnée intacte (vérifiée côté admin) ; rôles personnalisés : lignes de `custom_roles`, `custom_role_permissions` et `custom_role_scopes` du tenant A invisibles depuis le contexte B ; niveaux d'enseignement, attributions de rôles et portées d'attribution du tenant B introuvables depuis le contexte A |
| `path` | Accès par changement de paramètre ou de chemin | Couvert | Couvert | Sans objet (aucune route par identifiant) | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | HTTP : `GET /isolation-test/memberships/{id_autre_tenant}` → `404` `{"error":"not_found"}` sans données ; chemin forgé (`%2e%2e`, préfixe d'un autre tenant) → `404` sans données ; jeton d'invitation d'un autre tenant → `404` `INVITATION_INVALID` générique ; rôle personnalisé d'un autre tenant (`GET`/`PUT`/`DELETE`/`activate`/`deactivate`) → `404 ROLE_NOT_FOUND` sans données ; membre ou attribution d'un autre tenant dans le chemin (`/users/{user_id}/roles`, `/users/{user_id}/roles/{assignment_id}`) → `404 USER_NOT_FOUND` / `404 ASSIGNMENT_NOT_FOUND` génériques ; filtre de portée invalide → `422` détaillé sans donnée |
| `payload` | Ajout d'un `tenant_id` forgé dans un payload | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Base : `INSERT`/`UPDATE` avec `tenant_id` d'un autre tenant sous contexte A → SQLSTATE `42501` ; HTTP : `POST` avec `tenant_id` ≠ contexte → `403` `{"error":"forbidden"}`, aucune ligne créée ; les endpoints de rôles personnalisés et d'attributions dérivent le tenant de la session, jamais du corps de requête ; portée dont le `role_id` appartient au tenant B refusée par la clé étrangère composite (`23503`) |
| `cache` | Lecture via le mauvais cache Redis | Couvert | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | `cache_key` préfixe `t:{tenant_id}:` ; `TenantCache` (US-04-04) : toute écriture porte `EX` (TTL 1 s à 7 j, 0 ou hors borne refusé sans commande), une lecture du tenant B sur la même clé logique ne retourne jamais la valeur du tenant A, invalidation et suppression cloisonnées (`cache.rs` unitaire sur faux Redis ; `infrastructure_isolation.rs` sur Redis réel en CI : TTL constaté, valeur A invisible de B) |
| `stockage` | Accès à une URL S3 signée d'un autre tenant | Couvert | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | `storage_key` préfixe `tenants/{tenant_id}/` : chemins distincts par tenant, traversée (`..`, absolu, `\`) refusée ; `TenantStorage` (US-04-04) : URL présignée SigV4 `GET`/`PUT` de 1 à 900 s, bucket privé ; en CI sur MinIO réel : dépôt/lecture A, accès non signé → `403`, URL altérée → `403`, objet A inaccessible au tenant B (`404`/`403`), dépôt B sous le même chemin relatif sans effet sur A |
| `job` | Exécution d'un job avec un tenant forgé | Couvert | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Sans objet | Payload sans tenant ou invalide rejeté (`job_tenant`, `TenantJob::depuis_json`) ; `verifier_tenant_actif` refuse tenant inconnu/archivé, `ouvrir_contexte_job` n'ouvre la transaction qu'après vérification ; `TenantQueue` (US-04-04) : file Redis `t:{tenant_id}:jobs:{file}` expirante, job d'un tenant invisible d'un autre, payload au tenant forgé rejeté (`TenantIncoherent`) ; en CI sur Redis + PostgreSQL réels : job du tenant C ne lit pas l'appartenance A sous RLS, tenant archivé rejeté avant toute lecture |
| `contexte_db` | Oubli du contexte `SET LOCAL` | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Requête `SELECT`/`INSERT` sans contexte sur les tables métier → erreur PostgreSQL (aucune ligne) |
| `role_db` | Rôle DB applicatif sans politique RLS | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | Couvert | `verify_application_role` accepte `app_rw` (sans `BYPASSRLS`) et refuse le rôle admin/superutilisateur ; `app_rw` n'a que `SELECT, INSERT` sur `audit_events` (append-only : `UPDATE`/`DELETE` refusés en SQLSTATE `42501`) |

## 3. Assertions « sans données »

- Un accès inter-tenant ne retourne jamais de ligne : au niveau HTTP, réponse
  `404` (identifiant ou chemin) ou `403` (payload forgé) avec un corps
  générique (`{"error":"..."}`) ne contenant ni identifiant, ni utilisateur, ni
  statut de l'autre tenant.
- Au niveau base, la RLS et les clés composites renvoient 0 ligne ou une erreur
  (`42501`/`23503`) sans divulguer de donnée.
- Le journal d'audit est append-only (FR-AUD-002) : `app_rw` ne détient que
  `SELECT` et `INSERT` sur `audit_events` ; toute tentative d'`UPDATE` ou de
  `DELETE` échoue en `42501` (vérifié par la suite d'isolation).
- Les chemins applicatifs vers les tables de plateforme (`users`, `tenants`,
  `login_throttles`, `email_verifications`, `sessions`,
  `session_refresh_history`, `password_reset_tokens`,
  `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`,
  `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`,
  `saas_roles`, `saas_role_permissions`) sont des fonctions
  `SECURITY DEFINER` explicites
  `iam_*` (migrations 0004 à 0012, 0015, 0016 et 0018) ;
  `app_rw` conserve zéro privilège direct sur ces tables (vérifié par
  `cross_tenant_isolation.rs`, `iam_tests.rs`, `auth_tests.rs`,
  `email_verification_tests.rs`, `auth_session_tests.rs`,
  `auth_refresh_tests.rs`, `auth_sessions_tests.rs`,
  `password_reset_tests.rs`, `mfa_tests.rs`, `roles_tests.rs` et le garde-fou
  catalogue `verifier_fonctions_iam`).
  Le jeton de vérification d'e-mail n'a pas
  de préfixe de tenant (compte global) et la consommation ne renvoie que le
  statut, l'identifiant et l'adresse de l'utilisateur visé — aucune donnée
  d'un autre tenant. Le jeton d'accès de session porte un `tenant_id` mais la
  session est revérifiée en base (`iam_session_valide` : session, compte,
  appartenance et établissement actifs) et `select-tenant`/`switch-tenant`
  re-vérifient l'appartenance (`iam_autoriser_acces_tenant`) : un tenant non
  autorisé est refusé en `403` même avec un identifiant valide. Le
  rafraîchissement rotatif ne renvoie que les données de la session et du
  tenant de l'utilisateur (`iam_rafraichir_session`), révoque la famille en cas
  de réutilisation d'un ancien hash et n'expose que des jetons de la session
  concernée. La liste des sessions (`iam_lister_sessions`) et les révocations
  (`iam_revoquer_session`, `iam_revoquer_autres_sessions`) reçoivent
  l'identifiant de l'utilisateur authentifié issu du jeton vérifié, jamais un
  identifiant fourni par le client : un utilisateur ne voit ni ne révoque les
  sessions d'un tiers.
  Le jeton de réinitialisation de mot de passe n'a pas de préfixe de tenant
  (compte global) et sa consommation ne renvoie que le statut, l'identifiant,
  l'adresse de l'utilisateur visé et les sessions révoquées de ce seul
  utilisateur — aucune donnée d'un autre tenant ; la réponse à la demande est
  générique (`202`) quelle que soit l'existence du compte.
  Le défi MFA et le ticket d'enrôlement portent l'identifiant de l'utilisateur
  et l'endpoint `verify`/`confirm` ne lit que les données de cet utilisateur
  (défi de vérification haché en base, lié à l'utilisateur, à usage unique et
  expirant) ; le secret TOTP est chiffré AES-256-GCM au repos et les codes de
  secours ne sont stockés que hachés (SHA-256) — aucune donnée d'un autre
  utilisateur ni d'un autre tenant n'est renvoyée.
  Le catalogue RBAC (`GET /api/v1/roles`, `GET /api/v1/permissions`) est
  global et en lecture seule : il ne contient aucune donnée d'établissement,
  n'expose jamais de rôle SaaS ni de permission `saas.*`, et exige une session
  `Bearer` valide (`401 SESSION_INVALID` sans jeton) ; `app_rw` n'a aucun
  privilège direct sur les cinq tables du catalogue et seules les fonctions de
  lecture `iam_lister_*` et de contrôle global
  `iam_permissions_globales_utilisateur` sont exposées ; la création
  d'invitation refuse les codes SaaS réservés (`422`). Le provisionnement
  (US-05-01) exige `saas.tenant.approve` et n'accède qu'au tenant créé :
  `iam_creer_tenant_plateforme` écrit le tenant en `configuration`, l'API crée
  l'invitation initiale dans le contexte `TenantDb` de ce seul tenant, et
  `plateforme_tests` vérifie qu'aucune donnée d'un autre établissement n'est
  lisible.
  Les rôles personnalisés (`/api/v1/roles/custom/*`, migration 0013) sont des
  tables métier du tenant : toutes les lectures et écritures passent par
  `TenantDb` (contexte `SET LOCAL app.tenant_id`) sous RLS `tenant_isolation`
  forcée ; un rôle ou une de ses permissions d'un autre tenant est introuvable
  (`404 ROLE_NOT_FOUND` générique, sans donnée), les identifiants fournis par
  le client ne sont jamais utilisés comme `tenant_id` (le tenant et l'acteur
  proviennent de la session vérifiée), et les permissions globales `saas.*`
  sont refusées à l'API (`422`) comme en base (contrainte `CHECK
  permission_global = false` et clé étrangère composite vers
  `permissions(code, is_global)`).
  Les portées des rôles personnalisés (`custom_role_scopes`, migration 0014)
  suivent le même régime : lecture et écriture exclusivement via `TenantDb`
  sous RLS `tenant_isolation` forcée, cascade à la suppression du rôle,
  clé étrangère composite `(tenant_id, role_id)` vers `custom_roles`, unicité
  `NULLS NOT DISTINCT` `(tenant_id, role_id, scope_type, scope_id)` et
  contrainte `CHECK` limitant `scope_type` aux six types autorisés ; le
  filtrage de liste (`?scope_type=&scope_id=`) et les portées renvoyées ne
  concernent que les rôles du tenant courant. `scope_id` désigne une entité
  de structure scolaire (US-06) et n'a pas encore de clé étrangère.
  Les niveaux d'enseignement, les attributions de rôles et leurs portées
  (`tenant_education_levels`, `membership_role_assignments`,
  `membership_role_scopes`, migration 0016, US-03-06) suivent le même régime :
  lecture et écriture exclusivement via `TenantDb` sous RLS `tenant_isolation`
  forcée ; clé étrangère composite `(tenant_id, membership_id)` vers
  `tenant_memberships` et `(tenant_id, custom_role_id)` vers `custom_roles`
  interdisant tout rattachement inter-tenant ; cascade à la suppression de
  l'appartenance ou du rôle personnalisé ; unicité `NULLS NOT DISTINCT` sur
  l'attribution et la portée ; `role_code` contrôlé par le catalogue de
  plateforme `system_roles` sans privilège direct pour `app_rw`. Les endpoints
  `/api/v1/users/{user_id}/roles*` dérivent le tenant et l'acteur de la
  session vérifiée, ne renvoient jamais de donnée d'un autre tenant
  (`404 USER_NOT_FOUND` / `404 ASSIGNMENT_NOT_FOUND` génériques) et
  recalculent les droits effectifs à chaque requête (`charger_droits_acteur`),
  si bien qu'un retrait est effectif immédiatement.
  La consultation et l'export du journal d'audit (`GET /api/v1/audit/events`,
  `GET /api/v1/audit/events/export`, US-03-07, US-18-03) s'exécutent dans une
  transaction `TenantDb` sous RLS `tenant_isolation` forcée **et** filtrent
  explicitement `tenant_id = $1` (tenant dérivé de la session vérifiée,
  jamais d'un paramètre) ; la permission `audit.read` est contrôlée avant
  toute lecture (`403 FORBIDDEN`), les filtres (`action`, `result`,
  `actor_user_id`, `resource_type`, `resource_id`, `target_user_id`, `from`,
  `to`) sont des paramètres liés et aucun événement d'un autre établissement
  n'est renvoyé, y compris via les filtres ou l'export (`audit_tests.rs`) ;
  `result` est dérivé du suffixe de l'action et filtré en SQL, le détail
  expose les valeurs avant/après déjà masquées (US-18-01), et l'export CSV
  enrichi reste protégé par `audit.read` et audité `audit.exported`. Depuis US-18-01,
  toute écriture d'audit passe par `journal_audit::ecrire_evenement` dans la
  même transaction `TenantDb` (RLS active) que la mutation métier ; l'entrée
  porte l'acteur, le tenant, l'action, la ressource, les valeurs avant/après
  masquées, l'horodatage, l'IP, l'appareil et le `request_id`, et la migration
  0017 ajoute des déclencheurs qui refusent `UPDATE`, `DELETE` et `TRUNCATE`
  en `42501`, y compris pour le rôle propriétaire (`audit_tests.rs`).
  Les caches, stockages et jobs (US-04-04) suivent le même régime : toute clé
  Redis passe par `scope::cache_key` (`t:{tenant_id}:…`) et toute écriture de
  cache porte un TTL borné (1 s à 7 jours) ; toute clé objet passe par
  `scope::storage_key` (`tenants/{tenant_id}/…`), le bucket reste privé et
  l'accès se fait par URL présignée SigV4 de 900 s maximum, jamais par une URL
  publique ni par un chemin fourni brut au client (validation stricte du chemin
  relatif) ; tout job transporte un `tenant_id` vérifié à la sérialisation et
  à la lecture (`TenantJob::depuis_json`), son tenant est contrôlé actif en
  base (`verifier_tenant_actif` : `iam_etat_tenant` = `active` uniquement)
  avant l'ouverture du contexte RLS (`ouvrir_contexte_job`), et la file Redis
  (`t:{tenant_id}:jobs:{file}`, expirante) refuse un payload dont le tenant
  diffère du tenant de la file. Les erreurs (`CacheError`, `StorageError`,
  `JobError`) n'incluent ni valeur de cache, ni secret, ni contenu de payload.

## 4. Exécution et blocage CI

- Les tests PostgreSQL, Redis et MinIO sont marqués `#[ignore]` pour permettre
  `cargo test --workspace` sans infrastructure ; le job CI `backend` les
  exécute via `cargo test --workspace --all-targets -- --include-ignored`
  contre des services éphémères PostgreSQL 17, Redis 7 et MinIO (bucket privé
  `saas-etablissement-dev`, variables `REDIS_URL` et `S3_*`). Un échec fait
  échouer le job `backend`.
- Le rapport d'exécution détaillé est écrit par les tests dans le répertoire
  désigné par la variable `ISOLATION_REPORT_DIR` (artefact CI
  `isolation-report` du job `backend` : `cross-tenant-isolation-db.md`,
  `cross-tenant-isolation-http.md` et `cross-tenant-isolation-infra.md`) ; en
  local, les mêmes fichiers sont produits dans le répertoire choisi.
- **Blocage de fusion** : le statut `backend` est un statut requis déclaré dans
  le runbook [`docs/runbooks/ci.md`](../runbooks/ci.md) § 3. La protection de
  branche GitHub, indisponible sur le dépôt privé en plan gratuit (API `403`),
  a été activée le 2026-12-19 sur `main` après le passage du dépôt en public
  (dix statuts requis, `strict`, `enforce_admins`) : une PR dont un job
  obligatoire échoue ne peut plus être fusionnée.

## 5. Ajouter un module à la matrice

1. Ajouter une entrée dans `MODULES_EXPOSES`
   (`backend/crates/tenant-db/src/isolation.rs`) avec sa table métier.
2. Ajouter ses tests d'accès par identifiant d'un autre tenant (base et HTTP)
   dans la suite d'isolation.
3. Compléter ce rapport (§ 1 et § 2) : le test unitaire et le garde-fou CI
   échouent sinon.
4. `GRANT` et politique RLS selon `docs/runbooks/multi-tenant-rls.md` § 4.

## Modules métier (migrations 0020 à 0028)

Chaque table ci-dessous porte `tenant_id NOT NULL`, la RLS forcée et la politique
`tenant_isolation` (fonction SQL `isoler_table`), des clés `(tenant_id, id)` et des
clés étrangères composites. Deux niveaux de preuve :

1. `isolation_modules_tests.rs` parcourt le **catalogue PostgreSQL** : sur un
   établissement rempli, aucune ligne d'aucune table n'est lisible, modifiable ou
   supprimable depuis un autre établissement, et toute lecture sans contexte échoue.
   Une table ajoutée plus tard est couverte sans modifier le test.
2. `tests/api.rs` de chaque module vérifie les identifiants d'un autre établissement
   à travers l'API (`404` ou liste vide).

| Module | Table | Tests |
|---|---|---|
| `transverse.idempotency_keys` | `idempotency_keys` | `isolation_modules_tests.rs` |
| `tenant.schools` | `schools` | `isolation_modules_tests.rs`, `module-tenant/tests/api.rs` |
| `tenant.campuses` | `campuses` | `isolation_modules_tests.rs`, `module-tenant/tests/api.rs` |
| `tenant.academic_years` | `academic_years` | `isolation_modules_tests.rs`, `module-tenant/tests/api.rs` |
| `tenant.academic_periods` | `academic_periods` | `isolation_modules_tests.rs`, `module-tenant/tests/api.rs` |
| `tenant.numbering_rules` | `numbering_rules` | `isolation_modules_tests.rs`, `module-tenant/tests/api.rs` |
| `tenant.document_sequences` | `document_sequences` | `isolation_modules_tests.rs`, `module-tenant/tests/api.rs` |
| `academic.cycles` | `cycles` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.grades` | `grades` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.sections` | `sections` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.grade_sections` | `grade_sections` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.classes` | `classes` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.class_settings` | `class_settings` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.subjects` | `subjects` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.subject_offerings` | `subject_offerings` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `academic.class_subjects` | `class_subjects` | `isolation_modules_tests.rs`, `module-academic/tests/api.rs` |
| `people.persons` | `persons` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `people.students` | `students` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `people.student_categories` | `student_categories` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `people.student_medical_info` | `student_medical_info` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `people.guardians` | `guardians` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `people.guardian_students` | `guardian_students` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `people.enrollments` | `enrollments` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `people.enrollment_class_history` | `enrollment_class_history` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `staff.employees` | `employees` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `staff.teachers` | `teachers` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `staff.contract_types` | `contract_types` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `staff.contracts` | `contracts` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `staff.salary_revisions` | `salary_revisions` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `staff.homeroom_assignments` | `homeroom_assignments` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `staff.teaching_assignments` | `teaching_assignments` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `staff.assignment_replacements` | `assignment_replacements` | `isolation_modules_tests.rs`, `module-staff/tests/api.rs` |
| `timetable.rooms` | `rooms` | `isolation_modules_tests.rs`, `module-timetable/tests/api.rs` |
| `timetable.time_slots` | `time_slots` | `isolation_modules_tests.rs`, `module-timetable/tests/api.rs` |
| `timetable.timetables` | `timetables` | `isolation_modules_tests.rs`, `module-timetable/tests/api.rs` |
| `timetable.timetable_settings` | `timetable_settings` | `isolation_modules_tests.rs`, `module-timetable/tests/api/heures.rs` |
| `timetable.timetable_entries` | `timetable_entries` | `isolation_modules_tests.rs`, `module-timetable/tests/api.rs` |
| `attendance.attendance_sessions` | `attendance_sessions` | `isolation_modules_tests.rs`, `module-attendance/tests/api.rs` |
| `attendance.attendance_records` | `attendance_records` | `isolation_modules_tests.rs`, `module-attendance/tests/api.rs` |
| `attendance.absence_justifications` | `absence_justifications` | `isolation_modules_tests.rs`, `module-attendance/tests/api.rs` |
| `assessment.evaluation_categories` | `evaluation_categories` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.assessment_schemes` | `assessment_schemes` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.category_weights` | `category_weights` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.appreciation_scales` | `appreciation_scales` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.decision_rules` | `decision_rules` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.category_period_maxima` | `category_period_maxima` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.evaluations` | `evaluations` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.marks` | `marks` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.mark_revisions` | `mark_revisions` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `assessment.subject_results` | `subject_results` | `isolation_modules_tests.rs`, `module-assessment/tests/api.rs` |
| `reportcard.report_card_templates` | `report_card_templates` | `isolation_modules_tests.rs`, `module-reportcard/tests/api.rs` |
| `reportcard.report_cards` | `report_cards` | `isolation_modules_tests.rs`, `module-reportcard/tests/api.rs` |
| `finance.exchange_rates` | `exchange_rates` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.fees` | `fees` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.fee_applicabilities` | `fee_applicabilities` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.fee_installments` | `fee_installments` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.discounts` | `discounts` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.invoices` | `invoices` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.invoice_lines` | `invoice_lines` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.invoice_installments` | `invoice_installments` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `cash.payment_methods` | `payment_methods` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.cash_registers` | `cash_registers` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.cash_register_cashiers` | `cash_register_cashiers` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.cash_sessions` | `cash_sessions` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.payments` | `payments` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.payment_allocations` | `payment_allocations` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.student_credits` | `student_credits` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.receipts` | `receipts` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.refunds` | `refunds` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.expense_categories` | `expense_categories` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `cash.expenses` | `expenses` | `isolation_modules_tests.rs`, `module-cash/tests/api.rs` |
| `payroll.salary_components` | `salary_components` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.contract_salary_components` | `contract_salary_components` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.employee_advances` | `employee_advances` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payroll_runs` | `payroll_runs` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payroll_items` | `payroll_items` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payroll_item_details` | `payroll_item_details` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payroll_payments` | `payroll_payments` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payslips` | `payslips` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `document.documents` | `documents` | `isolation_modules_tests.rs`, `module-document/tests/api.rs` |
| `notification.notifications` | `notifications` | `isolation_modules_tests.rs`, `module-notification/tests/api.rs` |
| `notification.notification_preferences` | `notification_preferences` | `isolation_modules_tests.rs`, `module-notification/tests/api.rs` |
| `reporting.export_jobs` | `export_jobs` | `isolation_modules_tests.rs`, `module-reporting/tests/api.rs` |
| `reporting.school_exports` | `school_exports` | `isolation_modules_tests.rs`, `module-reporting/tests/ecole.rs` |
| `reporting.school_export_files` | `school_export_files` | `isolation_modules_tests.rs`, `module-reporting/tests/ecole.rs` |
| `finance.invoice_line_discounts` | `invoice_line_discounts` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.credit_notes` | `credit_notes` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.fee_versions` | `fee_versions` | `isolation_modules_tests.rs`, `module-finance/tests/api.rs` |
| `finance.payment_plans` | `payment_plans` | `isolation_modules_tests.rs`, `module-finance/tests/api/echeanciers.rs` |
| `finance.payment_plan_installments` | `payment_plan_installments` | `isolation_modules_tests.rs`, `module-finance/tests/api/echeanciers.rs` |
| `finance.finance_settings` | `finance_settings` | `isolation_modules_tests.rs`, `module-finance/tests/api/reglages.rs` |
| `finance.invoice_reminders` | `invoice_reminders` | `isolation_modules_tests.rs`, `module-finance/tests/api/relances.rs` |
| `cash.refund_receipts` | `refund_receipts` | `isolation_modules_tests.rs`, `module-cash/tests/api/remboursements.rs` |
| `people.student_imports` | `student_imports` | `isolation_modules_tests.rs`, `module-people/tests/api/import.rs` |
| `people.student_import_rows` | `student_import_rows` | `isolation_modules_tests.rs`, `module-people/tests/api/import.rs` |
| `people.student_duplicate_dismissals` | `student_duplicate_dismissals` | `isolation_modules_tests.rs`, `module-people/tests/api/doublons.rs` |
| `people.student_photos` | `student_photos` | `isolation_modules_tests.rs`, `module-people/tests/api.rs` |
| `tenant.school_images` | `school_images` | `isolation_modules_tests.rs`, `module-tenant/tests/api.rs` |
| `payroll.payslip_payments` | `payslip_payments` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.employee_advance_repayments` | `employee_advance_repayments` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payroll_variables` | `payroll_variables` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payroll_run_inclusions` | `payroll_run_inclusions` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `payroll.payroll_run_exclusions` | `payroll_run_exclusions` | `isolation_modules_tests.rs`, `module-payroll/tests/api.rs` |
| `notification.announcements` | `announcements` | `isolation_modules_tests.rs`, `module-notification/tests/api.rs` |
| `notification.notification_deliveries` | `notification_deliveries` | `isolation_modules_tests.rs`, `module-notification/tests/api.rs` |
| `notification.device_tokens` | `device_tokens` | `isolation_modules_tests.rs`, `module-notification/tests/api/appareils.rs` |
| `notification.push_deliveries` | `push_deliveries` | `isolation_modules_tests.rs`, `module-notification/tests/api/telephones.rs` |
| `notification.deadline_notices` | `deadline_notices` | `isolation_modules_tests.rs`, `socle/src/notifier_tests.rs` |
