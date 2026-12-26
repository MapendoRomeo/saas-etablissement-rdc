# Runbook — IAM : comptes, invitations, connexion et appartenances

> Stories : **US-02-01** — Créer un compte et une appartenance au tenant,
> **US-02-02** — Se connecter par e-mail et mot de passe, **US-02-03** —
> Vérifier l'e-mail et activer le compte, **US-02-04** — Choisir et basculer
> d'établissement, **US-02-05** — Rafraîchir, révoquer et détecter la
> réutilisation, **US-02-06** — Lister et révoquer ses appareils et
> **US-02-07** — Réinitialiser un mot de passe oublié, **US-02-08** —
> Configurer et utiliser le MFA TOTP, **US-03-01** — Fournir le catalogue de
> permissions et les rôles système, **US-03-02** — Créer et modifier un rôle
> personnalisé, **US-03-03** — Limiter un rôle à une portée, **US-03-04** —
> Empêcher l'escalade de privilèges, **US-03-05** — Inviter, désactiver et
> archiver un utilisateur, **US-03-06** — Attribuer et retirer un rôle avec
> effet immédiat, **US-03-07** — Auditer et consulter les changements
> d'accès, **US-05-01** — Provisionner un tenant et son administrateur initial
> et **US-05-02** — Suspendre, réactiver et archiver un tenant (sprint
> S2/S3, profil BE/Web).
> Références : architecture § 7.2 (Argon2id, jeton haché, JWT d'accès court,
> refresh token opaque 256 bits haché au repos, rotation à chaque usage,
> détection de réutilisation et révocation de toute la famille), § 7.3
> (portées contextuelles des rôles, anti-escalade), § 7.4 (MFA
> TOTP, codes de secours, step-up), § 13.2, § 13.4 ; PRD FR-AUTH-001,
> FR-AUTH-002, FR-AUTH-003, FR-AUTH-004, FR-AUTH-005, FR-AUTH-006,
> FR-AUTH-008, FR-AUTH-009, FR-IAM-001, FR-IAM-002, FR-IAM-003, FR-IAM-004,
> FR-IAM-006, FR-IAM-007, FR-IAM-008, FR-IAM-009, FR-IAM-012, FR-IAM-013,
> FR-IAM-014, FR-TNT-002, FR-SAAS-001..005, FR-SAAS-011, FR-AUD-001..004,
> PRD § 9 (permissions et rôles) ;
> UX-AUTH-01, UX-AUTH-02, UX-AUTH-03, UX-AUTH-04, UX-AUTH-05, UX-AUTH-06,
> UX-AUTH-07, UX-AUTH-08, UX-AUTH-09, UX-IAM-06, UX-IAM-07, UX-PLAT-01,
> UX-PLT-04 ;
> `docs/planning/stories/01-foundation.md` et
> `docs/planning/stories/02-academic.md`.
> Matrice des rôles et permissions :
> [`docs/security/roles-permissions.md`](../security/roles-permissions.md).
> Isolation multi-tenant : [`multi-tenant-rls.md`](multi-tenant-rls.md),
> [`isolation-tests.md`](isolation-tests.md),
> [`docs/security/isolation-coverage.md`](../security/isolation-coverage.md).
> Aucun secret réel dans ce dépôt ni dans les journaux : les valeurs locales de
> `.env.example` sont réservées au développement.

## 1. Périmètre livré

- **Modèle** : `users` (compte global, table de plateforme, colonne
  `email_verified_at`) + `tenant_memberships` (appartenance d'un utilisateur à
  un établissement, table métier sous RLS, migration 0002/0003) +
  `tenant_invitations` et `audit_events` (tables métier sous RLS, migration
  `0004_iam_invitations_audit.sql`) + `login_throttles` (compteurs de
  tentatives de connexion, table de plateforme, migration
  `0005_iam_login_throttle.sql`) + `email_verifications` (jetons de
  vérification d'e-mail à usage unique, table de plateforme, migration
  `0006_iam_email_verification.sql`) + `sessions` (sessions serveur scopées
  tenant, jetons d'accès et de rafraîchissement, table de plateforme, migration
  `0007_iam_sessions.sql`, colonnes `ip_address` et `user_agent` ajoutées par
  la migration `0009_iam_sessions_appareils.sql`) + `session_refresh_history`
  (historique des jetons de rafraîchissement consommés pour la détection de
  réutilisation, table de plateforme, migration
  `0008_iam_refresh_rotation.sql`) + `password_reset_tokens` (jetons de
  réinitialisation de mot de passe à usage unique, table de plateforme,
  migration `0010_iam_password_reset.sql`) + MFA TOTP (`global_role_assignments`,
  `mfa_credentials`, `mfa_recovery_codes`, `mfa_challenges` — tables de
  plateforme, migration `0011_iam_mfa_totp.sql`) + catalogue des permissions et
  rôles système (`permissions`, `system_roles`, `system_role_permissions`,
  `saas_roles`, `saas_role_permissions` — tables de plateforme, migration
  `0012_iam_permissions_roles.sql`) + rôles personnalisés d'établissement
  (`custom_roles`, `custom_role_permissions` — tables métier sous RLS,
  migration `0013_iam_roles_personnalises.sql`) + portées contextuelles des
  rôles personnalisés (`custom_role_scopes` — table métier sous RLS, migration
  `0014_iam_portees_roles.sql`) + niveaux d'enseignement activés et attributions
  de rôles (`tenant_education_levels`, `membership_role_assignments`,
  `membership_role_scopes` — tables métier sous RLS, migration
  `0016_iam_attributions_roles.sql`, US-03-06) + provisionnement
  d'établissement (migration `0018_plateforme_provisionnement_tenant.sql`,
  US-05-01 : statut `configuration`, colonnes `establishment_type`, `country`
  et `domain` sur `tenants`, `is_initial_admin` sur `tenant_invitations`,
  fonctions `iam_permissions_globales_utilisateur` et
  `iam_creer_tenant_plateforme`) + cycle de vie d'un établissement (migration
  `0019_plateforme_cycle_de_vie_tenant.sql`, US-05-02 : fonctions
  `iam_lister_tenants_plateforme` et `iam_transitionner_tenant_plateforme`,
  suspension/réactivation/archivage motivés et révocation des sessions
  actives). Un utilisateur global
  peut donc avoir **plusieurs appartenances actives** (une par établissement).
- **Crate `iam`** (`backend/crates/iam`) : politique de mot de passe,
  hachage/vérification Argon2id (avec hachage factice de temporisation),
  normalisation d'e-mail, validation du code de rôle prévu, génération de jeton
  d'invitation et hachage SHA-256, clé de limitation de connexion
  (`login_throttle_key`, SHA-256 de l'e-mail normalisé), génération de jeton de
  vérification d'e-mail (secret opaque + hash SHA-256, 24 h), génération de
  jeton de réinitialisation de mot de passe (secret opaque + hash SHA-256,
  60 min), jetons d'accès
  JWT HS256 (`backend/crates/iam/src/session.rs` : `sub`, `sid`, `tenant_id`,
  `ver`, `jti`, `iat`, `exp`, type `access`, 15 min), tickets de sélection
  courts (`typ: tenant_selection`, 5 min), jetons de rafraîchissement opaques
  (64 hex, 30 jours, hachés SHA-256 au repos) et validation du format d'un
  jeton de rafraîchissement (`est_format_jeton_de_rafraichissement_valide`),
  ainsi que la capture de l'appareil (`backend/crates/iam/src/appareil.rs` :
  normalisation bornée de l'agent `User-Agent` à 512 caractères, lecture de
  l'adresse attestée par le dernier mandataire de confiance et libellé
  lisible `Navigateur · Système`) ; MFA TOTP (`backend/crates/iam/src/mfa.rs` :
  secret TOTP 160 bits encodé base32, code à 6 chiffres / période 30 s
  (RFC 6238) avec fenêtre ±1 pas, 10 codes de secours à usage unique (6 octets
  aléatoires, normalisés sans tirets ni casse, hachés SHA-256), chiffrement du
  secret au repos AES-256-GCM `v1:<nonce>:<chiffré>` avec clé dérivée SHA-256
  de `AUTH_MFA_ENCRYPTION_KEY`, URI `otpauth://totp/…`) et types de jetons
  courts dans `backend/crates/iam/src/session.rs` (ticket de défi MFA `typ:
  mfa_challenge`, ticket d'enrôlement `typ: mfa_enrollment`, jeton de step-up
  `typ: step_up` lié à `sub`/`sid`/`tenant_id`, 5 min, lien de téléchargement
  `typ: download`, 5 min, lié à `sub`/`sid`/`tenant_id` et à un seul PDF, qui
  n'ouvre aucune session) ; catalogue RBAC
  (`backend/crates/iam/src/rbac.rs` : les 106 permissions du PRD § 9.1
  (`PERMISSIONS_PRD`), préfixe `saas.` réservé aux permissions globales,
  rôles SaaS réservés (`SUPER_ADMIN`, `SUPER_COMPTABLE`), rôles système de
  tenant (`ROLES_SYSTEME`), validation stricte du format `domaine.action` et
  séparation totale SaaS / tenant) ; portées contextuelles
  (`backend/crates/iam/src/portee.rs`, US-03-03 : `TypePortee` pour les six
  types `school`, `campus`, `education_level`, `grade`, `section`, `class`,
  `RessourcePortee`, couverture d'une cible par une portée, autorisation
  `autoriser` distinguant permission manquante et ressource hors portée),
  anti-escalade (`backend/crates/iam/src/escalade.rs`, US-03-04 :
  `verifier_attribution`, couverture d'une attribution par la portée de
  l'acteur, `EcartEscalade`).
- **API** (`backend/crates/socle/src/iam.rs`, `auth.rs`,
  `email_verification.rs`, `password_reset.rs`, `mfa.rs`, `session.rs` et
  `roles.rs`) : `POST /api/v1/invitations` (créer
  une invitation), `POST /api/v1/invitations/accept` (activer l'invitation, ce
  qui vérifie aussi l'adresse), `POST /api/v1/auth/login` (connexion
  e-mail + mot de passe), `POST /api/v1/auth/verify-email` (consommer le jeton
  de vérification), `POST /api/v1/auth/resend-verification` (renvoyer l'e-mail
  de vérification, réponse générique), `POST /api/v1/auth/select-tenant`
  (échanger un ticket de sélection contre une session scopée),
  `POST /api/v1/auth/switch-tenant` (basculer d'établissement),
  `POST /api/v1/auth/refresh` (rotation du jeton de rafraîchissement, détection
  de réutilisation et révocation de la famille), `GET /api/v1/auth/session`
  (contexte vérifié côté serveur), `POST /api/v1/auth/logout` (révocation
  idempotente), `GET /api/v1/auth/sessions` (lister ses sessions actives),
  `DELETE /api/v1/auth/sessions/{session_id}` (révoquer une session),
  `POST /api/v1/auth/sessions/revoke-others` (révoquer toutes les autres
  sessions), `POST /api/v1/auth/request-password-reset` (demander un lien de
  réinitialisation, réponse générique), `POST /api/v1/auth/reset-password`
  (définir un nouveau mot de passe, révoque toutes les sessions),
  `GET /api/v1/auth/mfa` (état MFA de l'utilisateur connecté),
  `POST /api/v1/auth/mfa/enroll` (démarrage d'enrôlement TOTP),
  `POST /api/v1/auth/mfa/confirm` (confirmation et codes de secours),
  `POST /api/v1/auth/mfa/verify` (second facteur à la connexion),
  `POST /api/v1/auth/step-up` (réauthentification pour action sensible),
  `GET /api/v1/roles` (rôles système de tenant avec leurs permissions,
  lecture seule), `GET /api/v1/permissions` (catalogue des permissions de
  tenant, lecture seule) et les rôles personnalisés
  (`backend/crates/socle/src/roles_personnalises.rs` : `GET/POST
  /api/v1/roles/custom` avec filtre `?scope_type=&scope_id=`, `GET/PUT/DELETE
  /api/v1/roles/custom/{role_id}`, `POST
  /api/v1/roles/custom/{role_id}/activate` et `/deactivate`, portées
  `scope`/`scopes` en lecture et écriture), le cycle de vie des membres
  (`backend/crates/socle/src/utilisateurs.rs`, US-03-05 : `GET /api/v1/users`,
  `GET /api/v1/users/{user_id}`, `POST /api/v1/users/{user_id}/deactivate`,
  `POST /api/v1/users/{user_id}/archive`,
  `GET /api/v1/users/{user_id}/sessions` et
  `POST /api/v1/users/{user_id}/sessions/revoke`, permissions `user.read`,
  `user.create`, `user.disable`, `user.session.revoke`), les attributions de
  rôles (`backend/crates/socle/src/attributions_roles.rs`, US-03-06 : `GET/POST
  /api/v1/users/{user_id}/roles`, `DELETE
  /api/v1/users/{user_id}/roles/{assignment_id}`, permissions `user.read` et
  `role.assign`, résolution des droits effectifs par `charger_droits_acteur`,
  anti-escalade à l'attribution) et les niveaux d'enseignement activés
  (`backend/crates/socle/src/etablissement.rs`, US-03-06 : `GET/PUT
  /api/v1/tenant/education-levels`, permissions `tenant.settings.read` et
  `tenant.settings.update`, refus `409 EDUCATION_LEVEL_IN_USE` de retirer
  `secondaire` lorsqu'un rôle secondaire-only est attribué) et la consultation
  du journal d'audit (`backend/crates/socle/src/audit.rs`, US-03-07 : `GET
  /api/v1/audit/events` et `GET /api/v1/audit/events/export`, permission
  `audit.read`, lecture seule, isolation par tenant, export CSV plafonné à
  5 000 entrées et audité `audit.exported`) et le provisionnement
  (`backend/crates/socle/src/plateforme.rs`, US-05-01 :
  `POST /api/v1/platform/tenants`, session `Bearer` portant la permission
  globale `saas.tenant.approve`, tenant créé en `configuration`, invitation
  initiale `PROMOTEUR` expirante, audit `tenant.provisioned` et
  `iam.invitation_created`) et le cycle de vie d'un établissement
  (`backend/crates/socle/src/plateforme.rs`, US-05-02 : `GET
  /api/v1/platform/tenants` et `POST
  /api/v1/platform/tenants/{id}/activate|suspend|reactivate|archive`, motif
  obligatoire, révocation des sessions actives et audit `tenant.activated`,
  `tenant.suspended`, `tenant.reactivated`, `tenant.archived`) ; les endpoints du
  catalogue RBAC et des rôles personnalisés sont désormais gardés par les
  permissions `role.read`, `role.create`, `role.update` et `role.delete`
  (US-03-06) ; la création
  d'invitation `POST /api/v1/invitations` exigeant désormais une session
  Bearer + permission `user.create` et envoyant l'e-mail d'activation — la
  connexion `POST /api/v1/auth/login` renvoie désormais un ticket de défi MFA
  (`mfa_required`) ou un ticket d'enrôlement obligatoire
  (`mfa_enrollment_required`) pour les rôles sensibles, et la création
  d'invitation refuse les codes de rôle réservés à la plateforme SaaS. Secret de
  signature `AUTH_JWT_SECRET` dans `AppState.auth`
  (`backend/crates/socle/src/state.rs`, fourni uniquement par l'environnement ;
  `.env.example` ne porte qu'une valeur factice de développement) ; clé
  facultative `AUTH_MFA_ENCRYPTION_KEY` (≥ 32 caractères, dérivée en clé
  AES-256-GCM, absente → `503 MFA_UNAVAILABLE` sur les endpoints MFA). **Port
  d'e-mail** : `backend/crates/socle/src/mail.rs` (`TransportEmail` dans
  `AppState.mailer` — journal par défaut sans envoi réel, transport fichier
  local via `MAIL_OUTBOX_DIR`, capture en tests).
- **Web** (`web/`) : page `/activation` (UX-AUTH-07) et relais BFF
  same-origin `POST /api/invitations/accept` → API interne
  `POST /api/v1/invitations/accept` ; page `/connexion` (UX-AUTH-01) et relais
  BFF same-origin `POST /api/auth/login` → API interne
  `POST /api/v1/auth/login` ; page `/verifier-email` (UX-AUTH-06) et relais
  BFF same-origin `POST /api/auth/verify-email` et
  `POST /api/auth/resend-verification` → API interne ; page
  `/connexion/etablissement` (UX-AUTH-02, choix et bascule), page `/espace`
  (établissement courant) et relais BFF same-origin
  `POST /api/auth/select-tenant` → `POST /api/v1/auth/select-tenant` ou
  `POST /api/v1/auth/switch-tenant`, `POST /api/auth/refresh` →
  `POST /api/v1/auth/refresh`, `GET /api/auth/session` →
  `GET /api/v1/auth/session` (avec rafraîchissement transparent via
  `/api/v1/auth/refresh` si nécessaire) et `POST /api/auth/logout` →
  `POST /api/v1/auth/logout` ; page `/compte/sessions` (UX-AUTH-08, sessions et
  appareils : `DataTable` et cartes sous 768 px) et relais BFF same-origin
  `GET /api/auth/sessions` → `GET /api/v1/auth/sessions`,
  `POST /api/auth/sessions/revoke` → `DELETE /api/v1/auth/sessions/{id}` et
  `POST /api/auth/sessions/revoke-others` →
  `POST /api/v1/auth/sessions/revoke-others` ; pages `/mot-de-passe-oublie` et
  `/reinitialiser-mot-de-passe` (UX-AUTH-05, demande générique et nouveau mot
  de passe) avec les relais BFF same-origin
  `POST /api/auth/request-password-reset` →
  `POST /api/v1/auth/request-password-reset` et `POST /api/auth/reset-password`
  → `POST /api/v1/auth/reset-password` (le lien « Mot de passe oublié ? » est
  affiché sur `/connexion`) ; page `/connexion/mfa` (UX-AUTH-04, vérification du
  second facteur à la connexion), page `/mfa/configuration` (UX-AUTH-03,
  enrôlement TOTP : QR code, clé manuelle, codes de secours), dialogue
  `StepUpDialog` (UX-AUTH-09, réauthentification pour action sensible) et
  relais BFF same-origin `GET /api/auth/mfa`,
  `POST /api/auth/mfa/enroll`, `POST /api/auth/mfa/confirm`,
  `POST /api/auth/mfa/verify` et `POST /api/auth/step-up` (jeton de step-up
  conservé dans le cookie `HttpOnly` `saas_stepup`, jamais exposé au
  JavaScript) ; page `/roles` (catalogue des rôles système de l'établissement
  et de leurs permissions, lecture seule, ouverte depuis `/espace`) et relais
  BFF same-origin `GET /api/roles` → `GET /api/v1/roles` ; écrans des rôles
  personnalisés (liste, création, modification) avec sélection de la portée
  (école, campus, niveau, grade, section, classe) et filtre de portée relayé
  par le BFF (US-03-03) ; écrans d'administration des utilisateurs
  `/administration/utilisateurs` (liste filtrable, invitations en attente),
  `/administration/utilisateurs/inviter` (formulaire d'invitation, aperçu,
  lien jamais affiché) et `/administration/utilisateurs/[id]` (fiche,
  désactivation, archivage confirmé par saisie de l'e-mail, sessions et
  révocation, onglet Rôles avec attribution et retrait effectifs
  immédiatement, paramètre `?role=` ouvrant le dialogue d'attribution
  prérempli) avec les relais BFF same-origin `GET /api/users`,
  `GET /api/users/{id}`, `POST /api/users/{id}/deactivate`,
  `POST /api/users/{id}/archive`, `GET /api/users/{id}/sessions`,
  `POST /api/users/{id}/sessions/revoke`, `GET/POST /api/users/{id}/roles`,
  `DELETE /api/users/{id}/roles/{assignmentId}` et `POST /api/invitations` (le
  lien d'activation ne part que par e-mail) (US-03-05,
  US-03-06) ; page `/administration/audit` (journal d'audit de
  l'établissement en lecture seule, accessible aussi depuis l'onglet Audit de
  la fiche utilisateur via `/administration/audit?cible=<user_id>`) avec les
  relais BFF same-origin `GET /api/audit` → `GET /api/v1/audit/events` et
  `GET /api/audit/export` → `GET /api/v1/audit/events/export` (US-03-07) ;
  page `/plateforme/etablissements/nouveau` (provisionnement d'un
  établissement et de son administrateur initial, jeton jamais affiché) avec
  le relais BFF same-origin `POST /api/platform/tenants` → `POST
  /api/v1/platform/tenants` (US-05-01) ; page `/plateforme/etablissements`
  (liste des établissements et transitions motivées de cycle de vie) avec les
  relais BFF same-origin `GET /api/platform/tenants` et `POST
  /api/platform/tenants/{tenantId}/{action}` (US-05-02).
  Les jetons sont posés en cookies
  `HttpOnly` `SameSite=Lax` par le BFF et retirés du corps JSON : le JavaScript
  navigateur ne les voit jamais.

## 2. Tables et contraintes (migrations 0004 à 0019)

### 2.1 `tenant_invitations` (table métier, RLS activée + forcée)

| Colonne | Rôle |
|---|---|
| `id`, `tenant_id` | clé primaire composite `(tenant_id, id)` ; `tenant_id` non nul, FK vers `tenants(id)` ; RLS `tenant_isolation` sur `app.tenant_id` |
| `email` | adresse normalisée (minuscules, sans espaces) — contrainte `CHECK` de format |
| `role_code` | rôle prévu à l'activation (format `^[A-Z][A-Z0-9_]{1,63}$`) — stocké sur l'invitation uniquement (voir § 10) |
| `token_hash` | SHA-256 hexadécimal (64 caractères) du jeton brut — **unique** ; le jeton brut n'est jamais stocké |
| `status` | `pending`, `accepted`, `revoked`, `expired` (contraintes de cohérence avec `accepted_at` / `revoked_at`) |
| `invited_by` | utilisateur à l'origine de l'invitation (`users.id`) |
| `expires_at` | expiration (`> created_at`), par défaut `now() + 72 h` |
| `accepted_at`, `accepted_by`, `revoked_at`, `created_at`, `updated_at`, `version` | traçabilité et concurrence optimiste |

Index notables :

- `tenant_invitations_token_hash_unique (token_hash)` — recherche par hachage
  lors de l'acceptation ;
- `tenant_invitations_pending_email_unique (tenant_id, email) WHERE status =
  'pending'` — au plus une invitation en attente par e-mail et par tenant
  (une nouvelle invitation révoque la précédente dans la même transaction).

Privilèges `app_rw` : `SELECT, INSERT, UPDATE, DELETE`.

### 2.2 `audit_events` (table métier, RLS activée + forcée, **append-only**)

| Colonne | Rôle |
|---|---|
| `id`, `tenant_id` | clé primaire composite `(tenant_id, id)` ; FK vers `tenants(id)` |
| `actor_user_id` | utilisateur à l'origine de l'action (nullable pour une action système) |
| `action` | nom qualifié `domaine.evenement` (`iam.invitation_created`, `iam.invitation_accepted`…) |
| `resource_type`, `resource_id` | cible (`tenant_invitation`, identifiant de l'invitation) |
| `metadata` | `jsonb` non sensible (jamais de mot de passe, jeton ni e-mail complet) |
| `before_data`, `after_data` (0017, US-18-01) | valeurs avant/après (objets JSON, données sensibles masquées à l'écriture) |
| `ip_address` (`inet`), `device` (`text`, 128 max) (0017, US-18-01) | IP cliente validée et libellé d'appareil, repris du `RequestContext` de la requête |
| `request_id` | corrélation avec les logs techniques (`request_id` de l'API) |
| `created_at` | horodatage serveur |

Index : `(tenant_id, created_at)`, `(tenant_id, resource_type, resource_id)`,
`(tenant_id, actor_user_id)` ; depuis US-18-01 :
`(tenant_id, action, created_at DESC)` et `(tenant_id, request_id) WHERE
request_id IS NOT NULL`.

**Append-only au niveau base** : `app_rw` ne détient que `SELECT, INSERT` sur
`audit_events` ; tout `UPDATE`/`DELETE` échoue en `42501` (vérifié par la suite
d'isolation croisée sous le propre contexte du tenant). Depuis US-18-01
(migration 0017), des déclencheurs refusent aussi `UPDATE`, `DELETE` et
`TRUNCATE` (`42501`) pour tout rôle, y compris le propriétaire de la table.
L'écriture est centralisée dans `journal_audit::ecrire_evenement` (masquage
récursif des secrets, e-mails, téléphones et jetons). Détails :
[`docs/security/journal-audit.md`](../security/journal-audit.md).

### 2.3 `login_throttles` (table de plateforme, migration 0005)

| Colonne | Rôle |
|---|---|
| `key_hash` | clé primaire : SHA-256 hexadécimal (64 caractères, contrainte `CHECK`) de `"login:" + e-mail normalisé` — **jamais l'e-mail en clair** (aucune PII) |
| `failed_attempts` | nombre d'échecs consécutifs (`≥ 0`) |
| `locked_until` | fin du verrou courant (NULL hors verrou) |
| `last_attempt_at` | date du dernier échec ; au-delà d'une heure sans échec, le compteur repart de zéro |
| `created_at`, `updated_at` | traçabilité |

Table de plateforme (comme `users` et `tenants`) : aucune donnée de tenant,
`REVOKE ALL … FROM PUBLIC` et `REVOKE ALL … FROM app_rw`. Elle n'est atteinte
que par les fonctions `iam_*_connexion` ci-dessous.

### 2.4 `email_verifications` (table de plateforme, migration 0006, US-02-03)

| Colonne | Rôle |
|---|---|
| `token_hash` | clé primaire : SHA-256 hexadécimal (64 caractères, contrainte `CHECK ^[0-9a-f]{64}$`) du jeton brut — **jamais le jeton en clair** |
| `user_id` | compte global visé (`users.id`, `ON DELETE CASCADE`) |
| `expires_at` | expiration (`> created_at`), fixée à `now() + 24 h` par l'API |
| `consumed_at` | date de consommation ou d'invalidation (NULL = jeton encore actif) |
| `created_at` | date d'émission |

Index : `email_verifications_user_idx (user_id, created_at DESC)`.

Table de plateforme : aucune donnée de tenant, `REVOKE ALL … FROM PUBLIC` et
`REVOKE ALL … FROM app_rw`. Elle n'est atteinte que par les fonctions
`iam_preparer_verification_email` et `iam_consommer_verification_email`.
**Un seul jeton actif par utilisateur** : l'émission d'un nouveau jeton pose
`consumed_at = now()` sur les jetons non consommés précédents (le lien ancien
devient immédiatement inutilisable). Un jeton émis depuis moins de deux minutes
reste le bon : une nouvelle demande n'en prépare pas d'autre (migration 0054).

### 2.5 `sessions` (table de plateforme, migrations 0007 et 0009, US-02-04, US-02-06)

| Colonne | Rôle |
|---|---|
| `id` | clé primaire (UUIDv7) |
| `user_id` | compte global (`users.id`, `ON DELETE CASCADE`) |
| `tenant_id` | établissement de la session (`tenants.id`) |
| `membership_id` | appartenance active au moment de l'ouverture |
| `refresh_token_hash` | SHA-256 hexadécimal (64 caractères, **unique**) du jeton de rafraîchissement — **jamais le jeton en clair** |
| `expires_at`, `refresh_expires_at` | échéances (`refresh_expires_at > created_at` et `expires_at >= refresh_expires_at`) ; l'API pose les deux à `now() + 30 jours` (TTL de rafraîchissement) |
| `status` | `active` ou `revoked` (cohérence avec `revoked_at`) |
| `revoked_at`, `revoked_reason` | révocation (`logout`, `tenant_switch`, `user_revoked`, `user_revoked_others`, `refresh_token_reuse`…) — format `^[a-z][a-z0-9_]{1,63}$` |
| `ip_address` | adresse IP de l'appareil à l'ouverture (`inet`, migration 0009), celle du visiteur selon [`garde-fous-reseau.md`](garde-fous-reseau.md) § 2.5 ; `NULL` si inconnue |
| `user_agent` | agent `User-Agent` normalisé à 512 caractères maximum (`CHECK sessions_user_agent_longueur_check`, migration 0009) ; `NULL` si absent |
| `created_at`, `last_activity_at` | traçabilité (`last_activity_at` est mis à jour à chaque rafraîchissement réussi ; pas à chaque requête) |
| `version` | version de session (défaut 1, incrémentée à la révocation) confrontée au claim `ver` du JWT d'accès |

Index : `sessions_user_idx (user_id, created_at DESC)`,
`sessions_tenant_idx (tenant_id)`, `sessions_membership_idx (membership_id)`.

Table de plateforme : aucune donnée métier de tenant, `REVOKE ALL … FROM
PUBLIC` et `REVOKE ALL … FROM app_rw`. Elle n'est atteinte que par les
fonctions `iam_*` de session ci-dessous (`iam_rafraichir_session` de la
migration 0008, `iam_lister_sessions` et `iam_revoquer_autres_sessions` de la
migration 0009).

### 2.6 `session_refresh_history` (table de plateforme, migration 0008, US-02-05)

| Colonne | Rôle |
|---|---|
| `token_hash` | clé primaire : SHA-256 hexadécimal (64 caractères, `CHECK ^[0-9a-f]{64}$`) de l'ancien jeton de rafraîchissement consommé — **jamais le jeton en clair** |
| `session_id` | session à laquelle appartenait le jeton (`sessions.id`, `ON DELETE CASCADE`) — la « famille » est la session : tous les jetons successifs d'une même connexion |
| `user_id`, `tenant_id` | utilisateur et établissement de la session |
| `consumed_at` | date de consommation du jeton (`now()`) |

Index : `session_refresh_history_session_idx (session_id, consumed_at DESC)`.

Table de plateforme : aucune donnée métier de tenant, `REVOKE ALL … FROM
PUBLIC` et `REVOKE ALL … FROM app_rw`. Elle n'est atteinte que par
`iam_rafraichir_session`. Aucun rétro-remplissage n'est nécessaire : les
sessions ouvertes avant la migration 0008 conservent uniquement leur jeton
courant (le premier rafraîchissement les fait entrer dans le mécanisme).

### 2.7 `password_reset_tokens` (table de plateforme, migration 0010, US-02-07)

| Colonne | Rôle |
|---|---|
| `token_hash` | clé primaire : SHA-256 hexadécimal (64 caractères, contrainte `CHECK ^[0-9a-f]{64}$`) du jeton brut — **jamais le jeton en clair** |
| `user_id` | compte global visé (`users.id`, `ON DELETE CASCADE`) |
| `expires_at` | expiration (`> created_at`), fixée à `now() + 60 min` par l'API (`PASSWORD_RESET_EXPIRATION_MINUTES`) |
| `consumed_at` | date de consommation ou d'invalidation (NULL = jeton encore actif) |
| `created_at` | date d'émission |

Index : `password_reset_tokens_user_idx (user_id, created_at DESC)`.

Table de plateforme : aucune donnée de tenant, `REVOKE ALL … FROM PUBLIC` et
`REVOKE ALL … FROM app_rw`. Elle n'est atteinte que par les fonctions
`iam_preparer_reinitialisation_mot_de_passe` et
`iam_consommer_reinitialisation_mot_de_passe`. **Un seul jeton actif par
utilisateur** : l'émission d'un nouveau jeton pose `consumed_at = now()` sur
les jetons non consommés précédents, et une réinitialisation réussie invalide
les autres jetons non consommés du compte. Un jeton émis depuis moins de deux
minutes reste le bon : une nouvelle demande n'en prépare pas d'autre
(migration 0054).

### 2.8 MFA TOTP (tables de plateforme, migration 0011, US-02-08)

Quatre tables de plateforme : aucune donnée métier de tenant,
`REVOKE ALL … FROM PUBLIC` et `REVOKE ALL … FROM app_rw`. Elles ne sont
atteintes que par les fonctions `iam_*` de la migration 0011.

| Table | Colonnes | Rôle |
|---|---|---|
| `global_role_assignments` | `user_id` (FK `users.id`, `ON DELETE CASCADE`), `role_code` (`CHECK IN ('SUPER_ADMIN', 'SUPER_COMPTABLE')`), `granted_by`, `granted_at` — clé primaire `(user_id, role_code)` | rôles SaaS globaux (hors tenant) qui rendent le MFA **obligatoire** ; l'octroi de ces rôles relève de l'administration SaaS (US-03-xx) |
| `mfa_credentials` | `user_id` (clé primaire, FK `users.id`, `ON DELETE CASCADE`), `secret_encrypted` (`CHECK` longueur 32–1024), `enabled_at` (NULL tant que l'enrôlement n'est pas confirmé), `last_used_step` (`CHECK` NULL ou ≥ 0), `created_at`, `updated_at` | secret TOTP chiffré AES-256-GCM (`v1:<nonce>:<chiffré>`), jamais en clair ni journalisé ; `last_used_step` (compteur de pas de 30 s) empêche le rejeu d'un code déjà accepté |
| `mfa_recovery_codes` | `user_id` (FK `users.id`, `ON DELETE CASCADE`), `code_hash` (`CHECK ^[0-9a-f]{64}$`), `used_at`, `created_at` — clé primaire `(user_id, code_hash)` | 10 codes de secours à usage unique (hash SHA-256 seul en base, le code brut n'est affiché qu'une fois à la confirmation) |
| `mfa_challenges` | `ticket_hash` (clé primaire, `CHECK ^[0-9a-f]{64}$`), `user_id` (FK `users.id`, `ON DELETE CASCADE`), `expires_at` (`CHECK > created_at`), `consumed_at`, `created_at` | défis de connexion MFA à usage unique : seul `SHA-256(ticket)` est stocké, expiration à `now() + 300 s` (TTL `MFA_CHALLENGE_TTL_SECONDS`) |

Index : `mfa_challenges_user_idx (user_id, created_at DESC)`.

**MFA requis** (`mfa_requis`) : l'utilisateur détient un rôle global
`SUPER_ADMIN` ou `SUPER_COMPTABLE` (`global_role_assignments`) **ou** est membre
actif d'au moins un établissement actif, comme propriétaire
(`tenant_memberships.is_owner`) ou avec le rôle `COMPTABLE` ou `PROMOTEUR`
(`membership_role_assignments`, migration 0054). Un utilisateur à rôle sensible
sans MFA actif reçoit à la connexion un ticket d'enrôlement **obligatoire** au
lieu d'une session (§ 4.3, § 4.18). Les sessions déjà ouvertes ne sont pas
coupées : la règle vaut à la connexion suivante.

**MFA éprouvé** (`mfa_eprouve`, migration 0054) : une connexion s'est faite avec
le second facteur depuis son activation. C'est à partir de là qu'un code peut, à
lui seul, confirmer une identité (§ 4.21) ; avant, c'est le mot de passe.

### 2.9 Catalogue des permissions et rôles système (tables de plateforme, migration 0012, US-03-01)

Cinq tables de plateforme : aucune donnée métier de tenant,
`REVOKE ALL … FROM PUBLIC` et `REVOKE ALL … FROM app_rw`. Elles ne sont
atteintes que par les fonctions `iam_lister_*` de la migration 0012.

| Table | Colonnes | Rôle |
|---|---|---|
| `permissions` | `code` (clé primaire), `domain`, `description`, `is_global` — `CHECK (is_global = (split_part(code, '.', 1) = 'saas'))`, `CHECK (domain = split_part(code, '.', 1))` | catalogue des **106 permissions uniques** du PRD § 9.1 : 91 permissions de tenant et 15 permissions globales `saas.*` ; nommage `domaine.action` |
| `system_roles` | `code` (clé primaire, `CHECK` format `^[A-Z][A-Z0-9_]{1,63}$` et `code NOT IN ('SUPER_ADMIN', 'SUPER_COMPTABLE')` — un code `saas.*` est de toute façon impossible au format), `name`, `description`, `secondary_only` | les **12 rôles système de tenant** fournis prêts à l'emploi : `PROMOTEUR` (91 permissions, soit toutes les permissions de tenant), `DIRECTEUR` (74), `PREFET_ETUDES` (35), `COMPTABLE` (32), `DIRECTEUR_ETUDES` (21), `ENSEIGNANT` (16), `DIRECTEUR_DISCIPLINES` (13), `PARENT` (12), `BIBLIOTHECAIRE` (11), `ELEVE` (10), `SURVEILLANT` (7), `PERSONNEL` (0) ; `secondary_only` marque les quatre rôles réservés au secondaire |
| `system_role_permissions` | `role_code`, `permission_code`, `permission_global` (toujours `false`) — clé primaire `(role_code, permission_code)` | permissions d'un rôle système de tenant ; **FK composite** `(permission_code, permission_global) REFERENCES permissions (code, is_global)` + `CHECK (permission_global = false)` : un rôle de tenant ne peut référencer aucune permission `saas.*` (séparation déclarative) |
| `saas_roles` | `code` (clé primaire), `name`, `description` | rôles de plateforme **totalement séparés** des rôles de tenant : `SUPER_ADMIN` et `SUPER_COMPTABLE` — codes réservés, refusés à la création d'invitation et jamais exposés par le catalogue de tenant |
| `saas_role_permissions` | `role_code` (FK `saas_roles.code`), `permission_code`, `permission_global` (toujours `true`) — clé primaire `(role_code, permission_code)` | permissions d'un rôle SaaS ; FK composite `(permission_code, permission_global) REFERENCES permissions (code, is_global)` + `CHECK (permission_global = true)` : un rôle SaaS ne peut référencer qu'une permission `saas.*` |

La table `global_role_assignments` (migration 0011) reçoit une FK
`role_code → saas_roles (code)` : seuls les rôles SaaS de plateforme sont
attribuables globalement. Les rôles système de tenant ne sont pas modifiables
par un établissement (aucune API d'écriture ; tables de plateforme sans
privilège `app_rw`). La matrice complète rôle × permission et les règles de
séparation sont dans
[`docs/security/roles-permissions.md`](../security/roles-permissions.md).

### 2.10 Rôles personnalisés et portées (tables métier sous RLS, migrations 0013 et 0014, US-03-02, US-03-03)

Contrairement au catalogue système (tables de plateforme), les rôles composés
par un établissement sont des **tables métier** : `tenant_id`, clé primaire
`(tenant_id, id)`, RLS `ENABLE` + `FORCE` (politique `tenant_isolation` sur
`current_setting('app.tenant_id')::uuid`), `GRANT SELECT, INSERT, UPDATE,
DELETE … TO app_rw`. Elles sont accédées via `TenantDb::begin` (contexte RLS du
tenant de la session), jamais par fonction `SECURITY DEFINER`.

| Table | Colonnes | Rôle |
|---|---|---|
| `custom_roles` | `id` (UUIDv7), `tenant_id`, `code` (unique par tenant, `CHECK` format `^[A-Z][A-Z0-9_]{1,63}$`), `name` (1–100), `description` (1–300), `active` (défaut `true`), `created_by`, `updated_by`, `created_at`, `updated_at`, `version` | rôle personnalisé d'un établissement ; `CHECK` de refus des 12 codes de rôles système de tenant et des 2 codes SaaS réservés (`SUPER_ADMIN`, `SUPER_COMPTABLE`, FR-IAM-012) |
| `custom_role_permissions` | `id`, `tenant_id`, `role_id`, `permission_code`, `permission_global` (toujours `false`), `created_at` ; unique `(tenant_id, role_id, permission_code)` | permissions d'un rôle personnalisé ; FK composite `(tenant_id, role_id) → custom_roles (tenant_id, id) ON DELETE CASCADE` et FK composite `(permission_code, permission_global) → permissions (code, is_global)` + `CHECK (permission_global = false)` : **aucune permission `saas.*` possible** dans un rôle d'établissement |
| `custom_role_scopes` (migration 0014) | `id`, `tenant_id`, `role_id`, `scope_type` (`CHECK` dans `school`, `campus`, `education_level`, `grade`, `section`, `class`), `scope_id` (UUID nullable), `created_at` ; unique `NULLS NOT DISTINCT` `(tenant_id, role_id, scope_type, scope_id)` | cibles de la portée restreinte d'un rôle personnalisé (FR-IAM-008, FR-IAM-014) ; FK composite `(tenant_id, role_id) → custom_roles (tenant_id, id) ON DELETE CASCADE` ; `scope_id` nul couvre tout le type, renseigné il désigne une entité précise (sans FK tant que les tables de structure scolaire n'existent pas — US-06) ; aucune ligne = portée « Établissement » (`scope: "tenant"`) |

Un rôle personnalisé sans ligne `custom_role_scopes` porte la portée par défaut
« Établissement » (le tenant, `scope: "tenant"`, `scopes: []`). Les portées
contextuelles sont livrées par **US-03-03** (édition, filtrage serveur, audit
`iam.role_scope_updated`), l'anti-escalade par **US-03-04** (contrôle serveur
des permissions et de la portée attribuées, `403 PRIVILEGE_ESCALATION`, audit
`iam.privilege_escalation_refused`), l'attribution aux utilisateurs par
**US-03-06** (§ 2.11, `membership_role_assignments` et
`membership_role_scopes`) et les tables de structure scolaire référencées par
`scope_id` par US-06. Les droits de l'acteur sont résolus dans la transaction
tenant par `charger_droits_acteur` : `tenant_memberships.is_owner = true`
donne les 91 permissions de tenant en portée « Établissement » ; un membre non
propriétaire actif détient l'union des permissions de ses attributions
(US-03-06) — rôles système applicables (un rôle `secondary_only` est ignoré si
l'établissement n'a pas le niveau `secondaire` activé) et rôles personnalisés
actifs —, chacune restreinte à la portée effective issue de l'intersection
entre la portée du rôle et celle de l'attribution. Un membre non propriétaire
sans attribution ne détient aucune permission.
Les garde-fous CI couvrent ces trois tables : `migrations_integration.rs`
(tables attendues), `cross_tenant_isolation.rs` (RLS, clés intra-tenant,
payload forgé `42501`, clé étrangère composite inter-tenant), les tests
`roles_personnalises_tests.rs` (portées des six types, filtrage serveur,
audit, contraintes `CHECK`/unicité en base) et
`docs/security/isolation-coverage.md`.

### 2.11 Niveaux d'enseignement et attributions de rôles (tables métier sous RLS, migration 0016, US-03-06)

Comme les rôles personnalisés, ces trois tables sont des **tables métier** :
`tenant_id`, clés intra-tenant `PRIMARY KEY (tenant_id, id)`, RLS `ENABLE` +
`FORCE` (politique `tenant_isolation`), `GRANT SELECT, INSERT, UPDATE, DELETE …
TO app_rw`. Aucune table de plateforme ni fonction `SECURITY DEFINER` n'est
ajoutée. Elles sont déclarées dans `MODULES_EXPOSES`
(`iam.niveaux_education`, `iam.attributions_roles`,
`iam.portees_attributions_roles`, `docs/security/isolation-coverage.md`).

| Table | Colonnes | Rôle |
|---|---|---|
| `tenant_education_levels` | `id` (UUIDv7), `tenant_id`, `level_code` (`CHECK` dans `maternelle`, `primaire`, `secondaire`), `created_at` ; clé primaire `(tenant_id, id)` ; unicité `(tenant_id, level_code)` | niveaux activés par l'établissement (FR-TNT-002) ; représentation minimale en attendant les entités scolaires (US-06-04) ; le niveau `secondaire` conditionne l'attribution des rôles système `secondary_only` (FR-IAM-007, BR-IAM-04) ; **aucune ligne par défaut** : un établissement sans niveau configuré refuse les rôles secondaire-only (échec fermé) |
| `membership_role_assignments` | `id` (UUIDv7), `tenant_id`, `membership_id`, `role_kind` (`CHECK` `system` ou `custom`), `role_code` (nullable, rôle système), `custom_role_id` (nullable, rôle personnalisé), `assigned_by` (FK `users`), `assigned_at` ; clé primaire `(tenant_id, id)` ; `CHECK` de cohérence (`system` ⇔ `role_code` non nul et `custom_role_id` nul ; `custom` ⇔ l'inverse) ; unicité `(tenant_id, membership_id, role_kind, role_code, custom_role_id)` | rôle attribué à une appartenance, avec **auteur** (`assigned_by`) et **date** (`assigned_at`) (FR-IAM-003, FR-IAM-009) ; FK composite `(tenant_id, membership_id) → tenant_memberships (tenant_id, id) ON DELETE CASCADE` et `(tenant_id, custom_role_id) → custom_roles (tenant_id, id) ON DELETE CASCADE` (aucun rattachement inter-tenant ; la suppression d'une appartenance ou d'un rôle personnalisé supprime ses attributions) ; `role_code` référencé au catalogue `system_roles` (contrôle référentiel par le propriétaire de la table) |
| `membership_role_scopes` | `id`, `tenant_id`, `assignment_id`, `scope_type` (`CHECK` dans les six types `school`, `campus`, `education_level`, `grade`, `section`, `class`), `scope_id` (UUID nullable), `created_at` ; unique `NULLS NOT DISTINCT` `(tenant_id, assignment_id, scope_type, scope_id)` ; FK composite `(tenant_id, assignment_id) → membership_role_assignments (tenant_id, id) ON DELETE CASCADE` | portée de l'attribution (identique en forme à `custom_role_scopes`) ; aucune ligne = portée « Établissement » ; `scope_id` nul couvre tout le type — les entités ciblées n'ont pas encore de table (US-06) et `scope_id` n'est pas vérifié contre une entité existante |

Les droits effectifs ne sont **jamais** portés par le jeton : ils sont relus en
base à chaque requête par `charger_droits_acteur`, si bien qu'un retrait, la
désactivation ou la suppression d'un rôle personnalisé prennent effet à la
requête suivante sans attendre l'expiration du jeton (FR-IAM-009, BR-IAM-06).

## 3. Chemins plateforme explicites (`SECURITY DEFINER`)

`app_rw` n'a **aucun privilège direct** sur les tables de plateforme `users`,
`tenants`, `login_throttles`, `email_verifications`, `password_reset_tokens`,
`sessions`, `session_refresh_history` ainsi que `global_role_assignments`,
`mfa_credentials`, `mfa_recovery_codes` et `mfa_challenges`, ni sur
`permissions`, `system_roles`, `system_role_permissions`, `saas_roles` et
`saas_role_permissions` (invariant vérifié
par les tests). Les seuls accès
IAM passent par des fonctions `SECURITY DEFINER`, avec
`search_path = public, pg_temp`, `REVOKE ALL … FROM PUBLIC` puis
`GRANT EXECUTE … TO app_rw` : quatre fonctions créées par la
migration 0004

| Fonction | Rôle |
|---|---|
| `iam_trouver_utilisateur(p_email text)` | retrouve un compte global par e-mail normalisé (`user_id`, `statut`) |
| `iam_creer_utilisateur(p_id uuid, p_email text, p_password_hash text)` | crée un compte global actif (hash Argon2id fourni par l'API) |
| `iam_activer_utilisateur(p_id uuid, p_password_hash text)` | passe un compte `invited` à `active` avec le nouveau hash ; renvoie `false` si le compte n'était pas `invited` |
| `iam_etat_tenant(p_tenant_id uuid)` | lit le statut de l'établissement (`active`, `suspended`…) |

et six fonctions créées par la migration 0005 pour la connexion :

| Fonction | Rôle |
|---|---|
| `iam_credentials_utilisateur(p_email text)` | lit le compte global par e-mail normalisé : `(user_id, statut, password_hash)` — le hachage Argon2id n'est vérifié que côté API, jamais renvoyé au client |
| `iam_appartenances_utilisateur(p_user_id uuid)` | appartenances `active` de l'utilisateur avec `(membership_id, tenant_id, tenant_nom, statut_tenant)` triées par nom d'établissement (chemin plateforme explicite de la connexion, y compris tenants suspendus — filtrés par l'API) |
| `iam_marquer_connexion_utilisateur(p_user_id uuid)` | met à jour `users.last_login_at`, `updated_at` et `version` d'un compte `active` |
| `iam_secondes_verrou_connexion(p_key_hash text)` | renvoie les secondes restantes de verrou (`0` si libre) |
| `iam_enregistrer_echec_connexion(p_key_hash text)` | incrémente le compteur (réinitialisé après 1 h sans échec), pose `locked_until` à partir du 5e échec et renvoie `(tentatives, verrou_secondes)` |
| `iam_reinitialiser_throttle_connexion(p_key_hash text)` | supprime la ligne de compteur (appelée après un succès) |

et deux fonctions créées par la migration 0006 pour la vérification d'e-mail :

| Fonction | Rôle |
|---|---|
| `iam_preparer_verification_email(p_user_id uuid, p_token_hash text, p_expiration_heures integer)` | si le compte est `active`, que `email_verified_at IS NULL`, que `p_expiration_heures >= 1` et qu'aucun jeton non consommé n'a moins de deux minutes (migration 0054) : invalide les jetons non consommés précédents, insère le nouveau jeton avec `expires_at = now() + p_expiration_heures` et renvoie `true` ; sinon `false` sans rien écrire |
| `iam_consommer_verification_email(p_token_hash text)` | verrouille la ligne du jeton (`FOR UPDATE OF ev`), renvoie `(statut, user_id, email)` : `invalide` si inconnu, déjà consommé ou compte non `active` (aucun état modifié) ; sinon marque le jeton consommé puis renvoie `expire` s'il était échu, ou met à jour `users.email_verified_at` (idempotent via `COALESCE`), `updated_at` et `version` puis renvoie `verifie` |

et quatre fonctions créées par la migration 0007 pour les sessions (US-02-04) :

| Fonction | Rôle |
|---|---|
| `iam_autoriser_acces_tenant(p_user_id uuid, p_tenant_id uuid)` | re-vérifie côté serveur qu'un utilisateur `active` détient une appartenance `active` dans un établissement `active` ; renvoie `(membership_id, tenant_nom, email)` ou aucune ligne (sélection et bascule d'établissement, UX-AUTH-02) |
| `iam_creer_session(p_session_id uuid, p_user_id uuid, p_tenant_id uuid, p_membership_id uuid, p_refresh_token_hash text, p_duree_secondes integer, p_adresse_ip text, p_agent text)` | crée une session `active` (`version = 1`) uniquement si la durée est ≥ 1 et que compte, appartenance et établissement sont tous `active` (sinon `false` sans écriture) ; échéances posées à `now() + p_duree_secondes` ; enregistre `ip_address` (convertie en `inet` si valide, sinon `NULL`) et `user_agent` (borné à 512 caractères, `NULL` si vide) — signature à 8 arguments depuis la migration 0009 (US-02-06) |
| `iam_session_valide(p_session_id uuid, p_user_id uuid, p_tenant_id uuid, p_version bigint)` | valide un jeton d'accès à chaque requête protégée : session `active` non expirée, `version` inchangée, compte actif, établissement actif et appartenance toujours active (jointure `tenant_memberships`) ; renvoie `(membership_id, tenant_nom, email)` ou aucune ligne — toute révocation d'appartenance ou suspension est donc refusée immédiatement, sans attendre l'expiration du jeton (FR-AUTH-008) |
| `iam_revoquer_session(p_session_id uuid, p_user_id uuid, p_raison text)` | passe une session `active` à `revoked` (`revoked_at = now()`, `revoked_reason`, `version + 1`) et renvoie `(tenant_id, membership_id)` ; idempotente (aucune ligne si la session est déjà révoquée ou inconnue) |

et une fonction créée par la migration 0008 pour la rotation (US-02-05) :

| Fonction | Rôle |
|---|---|
| `iam_rafraichir_session(p_ancien_hash text, p_nouveau_hash text)` | verrouille la session dont `refresh_token_hash = p_ancien_hash` (`FOR UPDATE`) et renvoie `(resultat, famille_revoquee, session_id, user_id, tenant_id, membership_id, tenant_nom, email, version, refresh_expires_in)` : `invalide` si jeton nul, mal formé, identique au nouveau ou inconnu (aucune écriture) ; si la session est trouvée : `invalide` sans écriture si elle n'est plus `active`, expirée (`expires_at` ou `refresh_expires_at`), ou si compte, établissement ou appartenance ne sont plus actifs — sinon enregistre l'ancien hash dans `session_refresh_history`, remplace `refresh_token_hash` par `p_nouveau_hash`, met à jour `last_activity_at` (la `version` de session n'est **pas** incrémentée) et renvoie `ok` ; si l'ancien hash figure dans `session_refresh_history` : **réutilisation détectée** → passe la session à `revoked` (`revoked_reason = 'refresh_token_reuse'`, `revoked_at = now()`, `version + 1`) si elle était encore active et renvoie `reutilisation` avec `famille_revoquee = true` (sinon `false` sans nouvelle écriture) |

et deux fonctions créées par la migration 0009 pour les appareils (US-02-06) :

| Fonction | Rôle |
|---|---|
| `iam_lister_sessions(p_user_id uuid, p_session_courante uuid)` | renvoie les sessions **actives et non expirées** de l'utilisateur (jointure `tenants`, `tenant_memberships` et `users` : établissement, appartenance et compte `active`), triées par dernière activité décroissante : `(session_id, tenant_id, tenant_nom, membership_id, creee_le, derniere_activite_le, expire_le, adresse_ip, agent, est_courante)` — horodatages texte UTC ISO 8601, `host(ip_address)`, `est_courante` positionné sur la session qui porte le jeton appelant ; `p_user_id` est le `sub` du jeton vérifié, depuis lequel la session courante est confiée à la fonction (seules les sessions de l'utilisateur connecté sont lisibles) |
| `iam_revoquer_autres_sessions(p_user_id uuid, p_session_courante uuid, p_raison text)` | révoque en une requête **toutes les sessions actives non expirées** de l'utilisateur sauf `p_session_courante` (`status = 'revoked'`, `revoked_at = now()`, `revoked_reason = p_raison`, `version + 1`) et renvoie `(session_id, tenant_id, membership_id)` pour chacune ; garde-fou : utilisateur ou session courante nuls, raison absente ou hors format → aucune ligne ; `p_raison` doit respecter `^[a-z][a-z0-9_]{1,63}$` |

et deux fonctions créées par la migration 0010 pour la réinitialisation de mot
de passe (US-02-07) :

| Fonction | Rôle |
|---|---|
| `iam_preparer_reinitialisation_mot_de_passe(p_user_id uuid, p_token_hash text, p_expiration_minutes integer)` | si le compte est `active`, que `p_expiration_minutes >= 1` et qu'aucun jeton non consommé n'a moins de deux minutes (migration 0054) : invalide les jetons non consommés précédents (`consumed_at = now()`), insère le nouveau jeton avec `expires_at = now() + p_expiration_minutes` et renvoie `true` ; sinon `false` sans rien écrire |
| `iam_consommer_reinitialisation_mot_de_passe(p_token_hash text, p_password_hash text)` | verrouille la ligne du jeton (`FOR UPDATE OF prt`), renvoie `(statut, user_id, email, sessions_revoquees)` : `invalide` si jeton inconnu, déjà consommé, hash vide ou compte non `active` (aucune écriture) ; sinon marque le jeton consommé puis renvoie `expire` s'il était échu (mot de passe inchangé), ou remplace `users.password_hash` (`updated_at`, `version + 1`), invalide les autres jetons non consommés du compte et révoque **toutes les sessions actives de l'utilisateur** (`status = 'revoked'`, `revoked_at = now()`, `revoked_reason = 'password_reset'`, `version + 1`) ; `sessions_revoquees` est un tableau JSON `{ session_id, tenant_id, membership_id }` trié par identifiant et renvoie `reinitialise` |

et neuf fonctions créées par la migration 0011 pour le MFA TOTP (US-02-08) :

| Fonction | Rôle |
|---|---|
| `iam_etat_mfa_utilisateur(p_user_id uuid)` | pour un compte `active` : `(email, mfa_active, mfa_requis, mfa_eprouve, codes_secours_restants)` — `mfa_active` = `users.mfa_enabled` et `enabled_at` renseigné ; `mfa_requis` et `mfa_eprouve` : § 2.8 (fonction recréée par la migration 0054) ; aucune ligne pour un compte inconnu ou non actif |
| `iam_preparer_enrolement_mfa(p_user_id uuid, p_secret_chiffre text)` | si le compte est `active` et `mfa_enabled = false` : enregistre ou réécrit le secret TOTP chiffré (`mfa_credentials`, `enabled_at IS NULL`, un seul enrôlement en attente par compte) et renvoie `true` ; sinon `false` sans écriture |
| `iam_confirmer_enrolement_mfa(p_user_id uuid, p_step bigint, p_codes_secours text[])` | valide 1 à 20 hashes SHA-256 distincts, verrouille le compte (`active`, `mfa_enabled = false`), passe `enabled_at = now()`, `last_used_step = p_step`, remplace les codes de secours du compte par `p_codes_secours`, passe `users.mfa_enabled = true` (`version + 1`) et renvoie `true` ; sinon `false` |
| `iam_charger_mfa_utilisateur(p_user_id uuid)` | pour la vérification : `(secret_chiffre, actif, dernier_step, codes_restants)` d'un compte `active` ; aucune ligne si aucun enrôlement |
| `iam_consommer_step_mfa(p_user_id uuid, p_step bigint)` | anti-rejeu atomique : enregistre `last_used_step = p_step` uniquement si `enabled_at` est renseigné et que `last_used_step` est nul ou strictement antérieur ; renvoie `true` si le pas est consommé, `false` pour un rejeu ou un pas antérieur |
| `iam_consommer_code_secours(p_user_id uuid, p_code_hash text)` | marque `used_at = now()` sur un code de secours non utilisé d'un compte à MFA actif ; renvoie `true` si le code a été consommé (usage unique) |
| `iam_creer_defi_mfa(p_ticket_hash text, p_user_id uuid, p_duree_secondes integer)` | supprime les défis échus ou consommés du compte puis insère le défi (`expires_at = now() + p_duree_secondes`, durée bornée 30–3600 s, hash 64 hex) pour un compte `active` ; renvoie `true` |
| `iam_defi_mfa_valide(p_ticket_hash text, p_user_id uuid)` | `true` si le défi existe pour cet utilisateur, n'est pas consommé, n'est pas échu et que le compte est `active` |
| `iam_consommer_defi_mfa(p_ticket_hash text, p_user_id uuid)` | marque `consumed_at = now()` sur le défi valide (usage unique) ; renvoie `true` si le défi a été consommé |

et deux fonctions créées par la migration 0012 pour le catalogue RBAC
(US-03-01) :

| Fonction | Rôle |
|---|---|
| `iam_lister_permissions_tenant()` | renvoie `(code, domain, description)` des **91 permissions de tenant** (`NOT is_global`), triées par code — lecture seule, les permissions `saas.*` ne sont jamais exposées à un établissement |
| `iam_lister_roles_systeme()` | renvoie `(role_code, role_name, role_description, secondary_only, permission_code)` des **12 rôles système de tenant** et de leurs permissions (`LEFT JOIN` : `PERSONNEL` figure sans permission), triés par code de rôle puis de permission — lecture seule |

et quatre fonctions créées par la migration 0015 pour le cycle de vie des
membres (US-03-05) :

| Fonction | Rôle |
|---|---|
| `iam_lister_membres_tenant(p_tenant_id uuid)` | renvoie les membres de l'établissement (jointure `tenant_memberships`, `users`) : `(user_id, membership_id, email, statut_appartenance, est_proprietaire, derniere_connexion_le, rejoindre_le, invite_par, cree_le, mis_a_jour_le)` — horodatages texte UTC ISO 8601 (`to_char … 'YYYY-MM-DD"T"HH24:MI:SS"Z"'`), triés par e-mail puis identifiant |
| `iam_lire_membre(p_tenant_id uuid, p_user_id uuid)` | même forme pour un membre précis de l'établissement (`membership_id`, e-mail, statut d'appartenance, `is_owner`, dernière connexion, adhésion, inviteur, dates) ; aucune ligne si l'utilisateur n'appartient pas à ce tenant (isolation inter-tenant) |
| `iam_lister_sessions_membre(p_tenant_id uuid, p_user_id uuid, p_membership_id uuid)` | sessions **actives et non expirées** du membre dans cet établissement : `(session_id, est_courante, appareil, agent, adresse_ip, creee_le, derniere_activite_le, expire_le)` — `host(ip_address)`, dates ISO 8601 UTC, aucun jeton ni hachage ; garde-fou : appartenance incohérente ou absente → aucune ligne |
| `iam_revoquer_sessions_membre(p_tenant_id uuid, p_user_id uuid, p_membership_id uuid, p_raison text)` | révoque en une requête toutes les sessions actives du membre dans cet établissement (`status = 'revoked'`, `revoked_at = now()`, `revoked_reason = p_raison`, `version + 1`) et renvoie `(session_id)` pour chacune ; `p_raison` doit respecter `^[a-z][a-z0-9_]{1,63}$` (`member_deactivated`, `member_archived`, `admin_revoked`) ; garde-fou : appartenance incohérente ou absente → aucune ligne |

et deux fonctions créées par la migration 0018 pour le provisionnement d'un
établissement (US-05-01) :

| Fonction | Rôle |
|---|---|
| `iam_permissions_globales_utilisateur(p_user_id uuid)` | renvoie `(permission_code)` des permissions globales (`saas.*`) d'un compte `active` via `global_role_assignments` et `saas_role_permissions` — lecture seule, utilisée pour contrôler `saas.tenant.approve` |
| `iam_creer_tenant_plateforme(p_tenant_id uuid, p_code text, p_name text, p_establishment_type text, p_country text, p_domain text, p_actor_user_id uuid)` | re-vérifie en base que `p_actor_user_id` est un compte `active` portant `saas.tenant.approve` ; si oui, insère le tenant avec les valeurs normalisées (`lower(btrim(…))`, `upper(btrim(country))`, statut `configuration`) et renvoie `true`, sinon `false` sans écriture |

et deux fonctions créées par la migration 0019 pour le cycle de vie d'un
établissement (US-05-02) :

| Fonction | Rôle |
|---|---|
| `iam_lister_tenants_plateforme(p_actor_user_id uuid)` | renvoie `(tenant_id, code, name, status, establishment_type, country, domain, activated_at, suspended_at, archived_at, created_at, updated_at)` des tenants, triés par création décroissante, uniquement si `p_actor_user_id` est un compte `active` portant `saas.tenant.read` (sinon aucune ligne) |
| `iam_transitionner_tenant_plateforme(p_tenant_id uuid, p_transition text, p_motif text, p_actor_user_id uuid)` | verrouille le tenant (`FOR UPDATE`), vérifie en base la permission globale requise (`saas.tenant.approve` pour `activate`, `saas.tenant.suspend` pour `suspend`/`reactivate`, `saas.tenant.archive` pour `archive`) et un motif de 5 à 500 caractères, applique la matrice de transitions (`configuration|pending → active`, `active|past_due → suspended`, `suspended → active`, tout état non archivé `→ archived` terminal), renseigne les dates correspondantes, révoque dans la même transaction les sessions actives (`tenant_suspended` ou `tenant_archived`) et renvoie `(resultat, tenant_id, tenant_code, tenant_name, establishment_type, country, domain, statut_avant, statut_apres, sessions_revoquees, motif, activated_at, suspended_at, archived_at, created_at, updated_at)` — `resultat ∈ {ok, permission_refusee, motif_invalide, introuvable, transition_refusee, transition_invalide}` |

et deux fonctions créées par les migrations 0054 et 0055 pour les comptes
(US-02-01, US-02-07, US-02-08) :

| Fonction | Rôle |
|---|---|
| `iam_empreinte_mot_de_passe(p_user_id uuid)` | empreinte courte (16 caractères hexadécimaux) du mot de passe haché, comparée à celle que portent les tickets de connexion (§ 5.3) ; ne rend jamais le haché |
| `iam_prouver_adresse_par_invitation(p_token_hash text, p_password_hash text)` | tire le compte d'une invitation encore valable de l'établissement courant (aucune ligne sinon) et renvoie `(premiere_preuve, sessions_fermees, second_facteur_retire)` ; à la première preuve de l'adresse, renseigne `email_verified_at`, pose le mot de passe choisi, retire le second facteur, consomme les liens en cours et révoque les sessions (`revoked_reason = 'address_verified'`) ; un compte déjà vérifié ne change en rien |

Le garde-fou CI `verifier_fonctions_iam`
(`backend/crates/worker/tests/migrations_integration.rs`) vérifie au catalogue
que ces fonctions sont `SECURITY DEFINER`, exécutables par `app_rw` et
**non** exécutables par `PUBLIC`, et que `app_rw` n'a aucun privilège direct
(`SELECT`, `INSERT`, `UPDATE`, `DELETE`) sur `login_throttles`,
`email_verifications`, `password_reset_tokens`, `sessions`,
`session_refresh_history`, `global_role_assignments`, `mfa_credentials`,
`mfa_recovery_codes`, `mfa_challenges`, `permissions`, `system_roles`,
`system_role_permissions`, `saas_roles` et `saas_role_permissions`. Toute nouvelle
fonction `SECURITY DEFINER`
doit suivre le même modèle (privilège minimal, `search_path` figé, test
catalogue) et être justifiée dans ce runbook.

## 4. Endpoints API

### 4.1 `POST /api/v1/invitations` — créer une invitation (US-02-01, US-03-05, US-03-06)

- **Contexte appelant** : session Bearer valide (`Authorization: Bearer`) et
  permission `user.create` (US-03-05 ; les en-têtes `x-tenant-id` /
  `x-user-id` de l'interim US-02-01 ne sont plus acceptés). Le tenant cible est
  celui de la session ; `valider_bearer` → `iam_session_valide` garantit déjà
  compte, établissement et appartenance actifs.
- **Corps** : `{ "email": "…", "role_code": "ENSEIGNANT", "expires_in_hours":
  72 }` (`expires_in_hours` facultatif, entier de 1 à 720, défaut 72).
- **Rôle prévu (US-03-06, FR-IAM-007)** : `role_code` doit correspondre à un
  rôle système **ou** à un rôle personnalisé du tenant (`422 VALIDATION_ERROR`,
  `role_code : Ce code ne correspond à aucun rôle système ni à un rôle
  personnalisé de l'établissement.`), être actif (`role_code : Ce rôle
  personnalisé est désactivé et ne peut pas être attribué.`) et applicable —
  un rôle système `secondary_only` est refusé si l'établissement n'a pas le
  niveau `secondaire` activé (`role_code : Ce rôle est réservé au secondaire,
  or l'établissement n'a pas de niveau secondaire activé.`, § 4.37) — et ne
  pas dépasser les droits de l'acteur (anti-escalade US-03-04/06 :
  `charger_droits_acteur` + `iam::verifier_attribution` sur les permissions du
  rôle en portée Établissement → `403 PRIVILEGE_ESCALATION`, message fixe,
  `details` génériques `role_code : Ce rôle contient des permissions que vous
  ne détenez pas.` / `role_code : Ce rôle est de portée Établissement, au-delà
  de la portée qui vous est attribuée.`, audit `iam.privilege_escalation_refused`
  sur `tenant_invitation` avec `resource_id` nul, `email_masked`, `role_code`,
  `role_name`, `permissions_not_held`, `scope_exceeded`).
- **Réponses** :
  - `201 Created` :
    `{ "invitation": { "id", "tenant_id", "email", "role_code", "expires_at", "status": "pending" }, "invitation_email_sent": true | false }`.
    La réponse ne porte pas le lien : il ne part que par e-mail
    (`{WEB_PUBLIC_URL}/activation?token=…`), après le commit, via le port
    `TransportEmail`. Le jeton brut n'est ni journalisé ni stocké en clair ;
    `invitation_email_sent` vaut `false` si l'envoi a échoué (avertissement
    journalisé sans jeton, invitation conservée).
  - `401 SESSION_INVALID` : session absente, invalide ou expirée.
  - `403 FORBIDDEN` : permission `user.create` non détenue (réponse identique
    quel que soit l'e-mail ciblé — aucune énumération).
  - `403 PRIVILEGE_ESCALATION` : rôle prévu au-delà des droits de l'acteur
    (US-03-06, voir ci-dessus).
  - `422 VALIDATION_ERROR` : e-mail, `role_code` ou `expires_in_hours`
    invalide (`details` en français) ; depuis US-03-01, un code de rôle réservé
    à la plateforme SaaS (`SUPER_ADMIN`, `SUPER_COMPTABLE`) est refusé
    (`role_code : Ce code de rôle est réservé à la plateforme SaaS.`,
    FR-IAM-012) ; depuis US-03-06, code inconnu, rôle personnalisé désactivé
    ou rôle secondaire-only sans niveau `secondaire` activé (voir ci-dessus).
- **Effet de bord** : une invitation `pending` antérieure pour le même couple
  (tenant, e-mail) est passée à `revoked` (avec `revoked_at`) dans la même
  transaction ; l'ancien jeton devient inutilisable.
- **Audit** : `iam.invitation_created` (acteur = utilisateur de la session,
  ressource = invitation, métadonnées `email_masked`, `role_code`,
  `expires_at`, `request_id`). L'e-mail est **masqué** (`a***@domaine`) et le
  jeton n'apparaît jamais dans l'audit ni dans l'e-mail journalisé.

### 4.2 `POST /api/v1/invitations/accept` — activer une invitation (US-02-01, US-03-06)

- **Corps** : `{ "token": "<jeton brut>", "password": "<mot de passe>" }`.
- **Traitement** :
  1. le préfixe `tenant_id` du jeton ouvre le contexte RLS du tenant ;
  2. l'invitation est cherchée par `token_hash = SHA-256(token)` avec
     `FOR UPDATE` ; un jeton d'un autre tenant ou altéré ne trouve rien ;
  3. invitation absente / déjà `accepted` ou `revoked` → `404` générique ;
     expirée → passage à `expired` puis `404` générique ;
  4. mot de passe validé (§ 6) puis haché en Argon2id ;
  5. établissement non actif → `403 TENANT_INACTIVE` ;
  6. compte existant :
     - `active` → l'appartenance est créée/réactivée (`account_created:
       false`) ; le mot de passe ne change pas si l'adresse était déjà vérifiée
       (étape 11) ;
     - `invited` → activé avec le nouveau hash (`account_created: true`) ;
     - `disabled`/`locked` → `403 ACCOUNT_DISABLED` ;
     - absent → compte créé actif avec le hash Argon2id (`account_created: true`) ;
  7. appartenance existante déjà `active` dans ce tenant →
     `409 MEMBERSHIP_ALREADY_ACTIVE` (l'index unique partiel sur
     `tenant_memberships` interdit par ailleurs deux appartenances actives
     identiques — SQLSTATE `23505`, vérifié par test) ;
  8. appartenance réactivée ou créée (`is_owner = false`, `invited_by` repris de
     l'invitation) ; **attribution du rôle prévu** (US-03-06) : le `role_code`
     de l'invitation est résolu (rôle système ou rôle personnalisé du tenant) ;
     s'il est encore actif et applicable (rôle `secondary_only` avec niveau
     `secondaire` activé), une ligne `membership_role_assignments` est créée
     en portée Établissement (aucune ligne de portée), auteur = inviteur
     (`invited_by`) ou, à défaut, le nouvel utilisateur ; si le rôle n'est plus
     résolvable ou applicable à l'acceptation (rôle personnalisé supprimé ou
     désactivé, secondaire désactivé), l'activation reste valide et aucune
     attribution n'est créée (`role_assigned: false`) ; une attribution déjà
     présente (réactivation d'une appartenance) n'est pas dupliquée ;
  9. invitation marquée `accepted` (`accepted_at`, `accepted_by`) ;
  10. audit `iam.invitation_accepted` (acteur = utilisateur activé, métadonnées
      `user_id`, `membership_id`, `role_code`, `account_created`,
      `password_set`, `sessions_revoked`, `mfa_removed`, `role_assigned`,
      `role_assignment_id`, `is_initial_admin`) ;
  11. **adresse vérifiée** (US-02-03) : le lien ne part que par e-mail, l'ouvrir
      vaut donc vérification, sans second message
      (`iam_prouver_adresse_par_invitation`, migration 0055, dans la même
      transaction). À la première preuve, le compte repart sur le mot de passe
      choisi ici, sans second facteur, session ni lien antérieurs
      (`password_set: true`) ; un compte déjà vérifié ne change en rien
      (`password_set: false`). Après le `commit`, chaque établissement actif du
      compte reçoit `iam.email_verified` (`method: "invitation"`) ; un échec de
      cette écriture va au journal technique
      (`iam_invitation_email_verified_audit_failed`) sans annuler l'activation.
- **Réponses** :
  - `200 OK` : `{ "user_id", "tenant_id", "membership_id", "role_code", "role_assigned", "account_created", "password_set" }`
  - `404 INVITATION_INVALID` : même message générique que l'invitation
    n'existe pas, soit expirée, soit déjà utilisée, soit révoquée, soit d'un
    autre tenant (aucune distinction).
  - `422 VALIDATION_ERROR` : jeton ou mot de passe absent.
  - `422 PASSWORD_POLICY_VIOLATION` : `details` = messages français de la
    politique (tous listés).
  - `403 TENANT_INACTIVE`, `403 ACCOUNT_DISABLED`, `409 MEMBERSHIP_ALREADY_ACTIVE`.
- **Audit** : voir § 7.

### 4.3 `POST /api/v1/auth/login` — connexion e-mail + mot de passe (US-02-02)

- **Corps** : `{ "email": "…", "password": "…" }`. Adresse normalisée
  (minuscules, sans espaces) puis validée par `normalize_email` ; mot de passe
  non vide, borné à 1 024 caractères (garde-fou de coût de hachage).
- **Traitement** (`backend/crates/socle/src/auth.rs`) :
  1. validation → `422 VALIDATION_ERROR` avec `details` `"email : …"`,
     `"password : …"` (aucun hachage n'est effectué sur une saisie invalide) ;
  2. clé de limitation = `login_throttle_key(email normalisé)` (SHA-256, jamais
     l'adresse en clair) ; verrou en cours lu par
     `iam_secondes_verrou_connexion` → `429 TOO_MANY_ATTEMPTS` immédiat (sans
     vérifier le mot de passe ni modifier le compteur) + audit
     `rate_limited` ;
  3. `iam_credentials_utilisateur(email)` ; le mot de passe est vérifié par
     `verify_password_or_dummy` : si l'adresse est inconnue (ou le hash
     absent/mal formé), un **hachage factice** Argon2id est vérifié pour
     égaliser le temps de réponse, puis l'échec est traité comme un mot de
     passe erroné ;
  4. échec (`INVALID_CREDENTIALS`, `ACCOUNT_DISABLED`, `TENANT_INACTIVE`,
     `NO_ACTIVE_MEMBERSHIP` — ou verrou atteint au comptage) → compteur
     incrémenté par `iam_enregistrer_echec_connexion` puis audit + réponse
     (§ 5) ;
  5. compte `active` + mot de passe correct → `iam_appartenances_utilisateur`
     (appartenances `active` uniquement, triées par nom d'établissement) ;
     aucune appartenance active : `403 NO_ACTIVE_MEMBERSHIP` si la liste est
     vide, sinon `403 TENANT_INACTIVE` si toutes les appartenances portent un
     établissement suspendu ;
  5 bis. **état MFA** (US-02-08) via `iam_etat_mfa_utilisateur` :
     - **MFA actif** → aucun jeton de session n'est encore émis : création
       d'un défi en base (`iam_creer_defi_mfa(SHA-256(mfa_ticket), user_id,
       300)`, `typ: mfa_challenge`, `sub` = utilisateur, `jti`, 5 min ;
       `SHA-256` du ticket complet seul en base), journal
       `iam_mfa_challenge_issued` (sans ticket), réponse
       `200 { "mfa_required": true, "mfa_ticket", "mfa_expires_in": 300,
       "user_id", "email" }` — l'utilisateur confirme ensuite via
       `POST /api/v1/auth/mfa/verify` (§ 4.20), qui appelle
       `finaliser_connexion` (étapes 6 à 8 ci-dessous, `mfa` = `totp` ou
       `recovery_code`) ;
     - **MFA requis mais non actif** (rôle sensible, § 2.8) → aucun jeton de
       session n'est émis : signature d'un **ticket d'enrôlement obligatoire**
       (JWT HS256 `typ: mfa_enrollment`, `sub`, `jti`, 10 min, sans ligne en
       base), journal `iam_mfa_enrollment_required`, réponse
       `200 { "mfa_enrollment_required": true, "mfa_enrollment_ticket",
       "mfa_enrollment_expires_in": 600, "user_id", "email" }` — l'utilisateur
       active son MFA via `POST /api/v1/auth/mfa/enroll` puis `confirm`
       (§ 4.18, § 4.19), `confirm` en mode ticket appelle
       `finaliser_connexion` (`mfa: "totp"`) ;
     - sinon → étape 6 ;
  6. succès (`finaliser_connexion`, partagée avec les suites MFA) →
     `iam_marquer_connexion_utilisateur` (`last_login_at`), audit
     `iam.login_succeeded` dans chaque tenant actif (métadonnée `mfa`
     présente si la connexion a conclu un MFA : `totp` ou `recovery_code`),
     compteur supprimé par `iam_reinitialiser_throttle_connexion` ;
  7. **plusieurs appartenances actives** → aucun jeton de session n'est émis :
     signature d'un **ticket de sélection** court (5 min, `typ:
     tenant_selection`, `sub` = utilisateur, `jti`), journal
     `iam_tenant_selection_required`, réponse `selection_required: true`
     (UX-AUTH-02) — l'utilisateur choisit ensuite son établissement via
     `POST /api/v1/auth/select-tenant` (§ 4.6) ;
  8. **une seule appartenance active** → ouverture directe du tenant
     (`creer_session`, § 5.3) : jeton de rafraîchissement opaque (hash SHA-256
     stocké par `iam_creer_session`) et jeton d'accès JWT HS256 (`ver: 1`) ;
     l'appareil (`User-Agent`, adresse du visiteur, § 5.4) est enregistré sur
     la ligne `sessions` ; audit
     `iam.session_created` (`method: "password"`, `ip_address`, `device`,
     `mfa` si applicable), réponse `selection_required: false` avec les
     jetons.

  Les trois tickets (second facteur, enrôlement, sélection) ne valent que pour
  le mot de passe qui les a obtenus : dès que le compte en a un autre, ils sont
  refusés comme un ticket échu (§ 5.3).
- **Réponses** :
  - `200 OK` (plusieurs appartenances) :
    `{ "selection_required": true, "selection_ticket", "selection_expires_in": 300, "user_id", "email", "memberships": [ { "membership_id", "tenant_id", "tenant_name" } ] }`
    — uniquement les établissements actifs ; **aucun** `access_token` ni
    `refresh_token`, aucune ligne `sessions` créée.
  - `200 OK` (une seule appartenance — même forme que `select-tenant` et
    `switch-tenant`) :
    `{ "selection_required": false, "access_token", "refresh_token", "token_type": "Bearer", "expires_in": 900, "refresh_expires_in": 2592000, "user_id", "email", "tenant": { "membership_id", "tenant_id", "tenant_name" }, "memberships": [ { "membership_id", "tenant_id", "tenant_name" } ] }`
    — uniquement les établissements actifs.
  - `200 OK` (MFA actif — US-02-08) :
    `{ "mfa_required": true, "mfa_ticket", "mfa_expires_in": 300, "user_id", "email" }`
    — aucun jeton de session ni ligne `sessions`, pas encore d'audit de succès.
  - `200 OK` (MFA obligatoire non encore activé — rôle sensible) :
    `{ "mfa_enrollment_required": true, "mfa_enrollment_ticket", "mfa_enrollment_expires_in": 600, "user_id", "email" }`
    — aucun jeton de session ni ligne `sessions` ; l'enrôlement est terminé
    avant tout accès (§ 4.18–4.19).
  - `403 TENANT_NOT_AUTHORIZED` : échec inattendu de `iam_creer_session`
    (appartenance ou établissement devenu inactif entre la lecture et la
    création).
  - `422 VALIDATION_ERROR` : e-mail ou mot de passe absent/invalide.
  - `401 INVALID_CREDENTIALS` : message unique « Adresse e-mail ou mot de passe
    incorrect. » pour une adresse inconnue comme pour un mot de passe erroné
    (aucune énumération).
  - `403 ACCOUNT_DISABLED` : mot de passe correct mais compte
    `disabled`/`locked`/`invited`.
  - `403 NO_ACTIVE_MEMBERSHIP` / `403 TENANT_INACTIVE` : mot de passe correct,
    aucune appartenance active ou uniquement des établissements suspendus.
  - `429 TOO_MANY_ATTEMPTS` : en-tête `Retry-After` (secondes, ≥ 1) — renvoyé
    au 5e échec consécutif puis à chaque tentative pendant un verrou ou après
    un échec de compte verrouillé (§ 5).
- **Audit** : voir § 7.

### 4.4 `POST /api/v1/auth/verify-email` — vérifier l'adresse e-mail (US-02-03)

- **Corps** : `{ "token": "<jeton brut>" }` (64 caractères hexadécimaux ;
  le jeton n'est jamais journalisé).
- **Traitement** (`backend/crates/socle/src/email_verification.rs`) :
  1. jeton absent ou vide → `422 VALIDATION_ERROR` ;
  2. `token_hash = SHA-256(token)` puis
     `iam_consommer_verification_email(token_hash)` : la ligne est verrouillée,
     le jeton est marqué consommé (usage unique — un rejeu renvoie `invalide`) ;
  3. statut `verifie` : `users.email_verified_at` renseigné (idempotent),
     audit `iam.email_verified` dans chaque établissement **actif** de
     l'utilisateur → `200 OK` ;
  4. statut `expire` : `410 GONE` ;
  5. statut `invalide` (inconnu, déjà utilisé, invalidé ou compte non actif) :
     `404 NOT_FOUND`.
- **Réponses** :
  - `200 OK` : `{ "verified": true }`.
  - `422 VALIDATION_ERROR` : jeton absent.
  - `404 EMAIL_VERIFICATION_TOKEN_INVALID` : « Ce lien de vérification est
    invalide ou a déjà été utilisé. » (même réponse pour inconnu, rejoué,
    invalidé par un renvoi ou compte désactivé).
  - `410 EMAIL_VERIFICATION_TOKEN_EXPIRED` : « Ce lien de vérification a
    expiré. Demandez un nouvel e-mail de vérification. »
- **Audit** : `iam.email_verified` (acteur = utilisateur vérifié, ressource =
  `user`, métadonnées `user_id`, `email_masked`, `method: "token"`).

### 4.5 `POST /api/v1/auth/resend-verification` — renvoyer l'e-mail de vérification

- **Corps** : `{ "email": "…" }` (normalisé puis validé par `normalize_email`).
- **Traitement** :
  1. adresse invalide → `422 VALIDATION_ERROR` (`details` en français) ;
  2. `iam_trouver_utilisateur(email)` ; compte inconnu ou non `active` →
     journal structuré `iam_email_verification_renvoi_sans_compte` (sans PII) et
     même réponse générique, **sans** émission ;
  3. compte `active` : nouveau jeton (24 h) par
     `iam_preparer_verification_email` — les jetons non consommés précédents
     sont invalidés ; rien n'est réémis si `email_verified_at` est déjà
     renseigné, ni dans les deux minutes qui suivent un envoi (le premier lien
     reste alors valable) — envoi via `TransportEmail`, audit
     `iam.email_verification_sent` avec `reason: "resend"`.

  Le message part après la réponse, comme pour § 4.14.
- **Réponses** :
  - `202 ACCEPTED` :
    `{ "message": "Si un compte non vérifié correspond à cette adresse, un e-mail de vérification a été envoyé." }`
    — **identique**, et rendue après le même délai (400 ms), pour un compte
    inconnu, déjà vérifié, désactivé ou éligible (aucune énumération).
  - `422 VALIDATION_ERROR` : adresse e-mail invalide.
- **Note transport** : sans transport réel configuré (`MAIL_OUTBOX_DIR`
  absent), le jeton est créé puis l'envoi échoue côté port (journal
  `iam_email_verification_send_failed`, aucun jeton ni e-mail complet dans les
  logs) ; la réponse générique reste inchangée (voir § 10).

### 4.6 `POST /api/v1/auth/select-tenant` — choisir un établissement (US-02-04)

- **Corps** : `{ "selection_ticket": "<ticket>", "tenant_id": "<uuid>" }`.
- **Traitement** (`backend/crates/socle/src/session.rs`) :
  1. validation : `selection_ticket` non vide et `tenant_id` UUID valide → sinon
     `422 VALIDATION_ERROR` (`details` `selection_ticket : …`, `tenant_id : …`) ;
  2. vérification du ticket : signature HS256, type `tenant_selection`,
     expiration (5 min) → sinon `401 SELECTION_TICKET_INVALID` (« Votre sélection
     a expiré. Reconnectez-vous. ») ; un jeton d'accès n'est pas accepté comme
     ticket et réciproquement ; même refus si le compte n'a plus le mot de passe
     qui a obtenu le ticket (§ 5.3) ;
  3. **re-vérification d'appartenance côté serveur** par
     `iam_autoriser_acces_tenant(sub, tenant_id)` : compte `active`, appartenance
     `active` dans ce tenant et établissement `active` — sinon
     `403 TENANT_NOT_AUTHORIZED` (« Vous n'êtes pas autorisé à accéder à cet
     établissement. »), **même avec un `tenant_id` valide** (journal
     `iam_tenant_access_denied`) ;
  4. création de la session scopée sur le tenant choisi (`creer_session`,
     § 5.3) avec capture de l'appareil (§ 5.4), audit `iam.session_created`
     (`method: "tenant_selection"`, `selection_ticket_jti`, `ip_address`,
     `device`) ;
  5. réponse : même forme que la connexion « une seule appartenance »
     (`selection_required: false` + jetons + `tenant` + `memberships` actifs).
- **Réponses** : `200 OK` (voir § 4.3), `422 VALIDATION_ERROR`,
  `401 SELECTION_TICKET_INVALID`, `403 TENANT_NOT_AUTHORIZED`.
- **Audit** : `iam.session_created` (§ 7).

### 4.7 `POST /api/v1/auth/switch-tenant` — basculer d'établissement (US-02-04)

- **Authentification** : en-tête `Authorization: Bearer <jeton d'accès>`
  (session vérifiée par `valider_bearer`, § 5.3) ; absent, invalide, expiré ou
  session révoquée → `401 SESSION_INVALID` (« Votre session n'est pas valide.
  Connectez-vous à nouveau. »).
- **Corps** : `{ "tenant_id": "<uuid>" }`.
- **Traitement** :
  1. `tenant_id` absent ou non UUID → `422 VALIDATION_ERROR` ;
  2. cible identique au tenant courant → `422 VALIDATION_ERROR` (« Vous
     travaillez déjà dans cet établissement. ») ;
  3. `iam_autoriser_acces_tenant(user_id, tenant_id)` : cible non autorisée →
     audit `iam.tenant_switch_refused` dans le tenant **courant**
     (`target_tenant_id`, `reason: "tenant_not_authorized"`), journal
     `iam_tenant_access_denied` puis `403 TENANT_NOT_AUTHORIZED` — la session
     courante reste active ;
  4. l'ancienne session est **révoquée avant** toute création :
     `iam_revoquer_session(session_id, user_id, 'tenant_switch')` (statut
     `revoked`, version + 1) — si la session n'est plus active,
     `401 SESSION_INVALID` ; journal `iam_session_revoked` et audit
     `iam.session_revoked` dans l'ancien tenant (`reason: "tenant_switch"`) ;
  5. nouvelle session créée dans le tenant cible (`creer_session`) avec
     capture de l'appareil (§ 5.4), audit `iam.session_created` dans le
     nouveau tenant (`method: "tenant_switch"`, `previous_tenant_id`,
     `previous_session_id`, `ip_address`, `device`) ;
  6. réponse : nouvelles paires de jetons scopées sur le tenant cible, même
     forme que § 4.3 ; l'ancien jeton d'accès est désormais refusé
     (`version` ≠ 1 et session `revoked`).
- **Réponses** : `200 OK`, `401 SESSION_INVALID`, `403 TENANT_NOT_AUTHORIZED`,
  `422 VALIDATION_ERROR`.
- **Effet de bord** : l'ancienne session est fermée côté serveur ; en cas
  d'échec de la création de la nouvelle session, l'utilisateur doit se
  reconnecter (aucune session concurrente dans deux établissements).

### 4.8 `GET /api/v1/auth/session` — contexte de la session courante (US-02-04)

- **Authentification** : `Authorization: Bearer <jeton d'accès>`.
- **Traitement** : `valider_bearer` vérifie signature/type/expiration du JWT
  puis appelle `iam_session_valide(sid, sub, tenant_id, ver)` : session
  `active`, version inchangée, non expirée, compte actif, établissement actif
  et **appartenance toujours active** (jointure `tenant_memberships`). Toute
  anomalie → `401 SESSION_INVALID` générique. Les appartenances actives sont
  ensuite relues (`iam_appartenances_utilisateur`).
- **Réponse** : `200 OK`
  `{ "user_id", "email", "tenant": { "membership_id", "tenant_id", "tenant_name" }, "memberships": [ { "membership_id", "tenant_id", "tenant_name" } ] }`.
- **Effet** : aucune écriture ; une révocation d'appartenance ou une
  désactivation de compte ou d'établissement est ainsi refusée immédiatement,
  sans attendre l'expiration du jeton d'accès (FR-AUTH-008).

### 4.9 `POST /api/v1/auth/logout` — se déconnecter (US-02-04)

- **Authentification** : `Authorization: Bearer <jeton d'accès>` facultatif.
- **Traitement** : sans jeton, jeton illisible, signature invalide ou expiré →
  `204 No Content` immédiat (idempotent). Sinon `iam_revoquer_session(sid, sub, 'logout')` :
  si la session était active, passage à `revoked` (`version + 1`), journal
  `iam_session_revoked`, audit `iam.session_revoked` (`reason: "logout"`) dans
  le tenant de la session ; un échec d'audit est journalisé
  (`iam_session_revocation_audit_failed`) sans empêcher le `204`. Une session
  déjà révoquée reste `204` sans second audit.
- **Réponse** : `204 No Content` (aucun corps).
- **Note** : la rotation des jetons de rafraîchissement et la détection de
  réutilisation sont livrées par `POST /api/v1/auth/refresh` (§ 4.10, US-02-05) ;
  la liste des appareils et la révocation d'une session ou de toutes les autres
  sont livrées par § 4.11 à § 4.13 (US-02-06).

### 4.10 `POST /api/v1/auth/refresh` — rafraîchir la session (US-02-05)

- **Corps** : `{ "refresh_token": "<jeton opaque>" }`.
- **Traitement** (`backend/crates/socle/src/session.rs`, `rafraichir_session`) :
  1. jeton manquant ou vide → `422 VALIDATION_ERROR` (« Le jeton de
     rafraîchissement est obligatoire. ») ;
  2. format invalide (≠ 64 caractères hexadécimaux minuscules, vérifié par
     `est_format_jeton_de_rafraichissement_valide` avant toute requête en base)
     → `401 SESSION_INVALID` générique ;
  3. `ancien_hash = SHA-256(refresh_token)`, nouveau jeton opaque généré ;
     génération du nouveau hash puis appel atomique
     `iam_rafraichir_session(ancien_hash, nouveau_hash)` ;
  4. `resultat = 'ok'` : nouveau jeton d'accès JWT signé avec la `version` de
     session renvoyée par la base et `exp = now + 900 s`, journal
     `iam_session_refreshed`, appartenances actives relues, réponse `200` de
     même forme que la connexion mono-appartenance (jetons, `tenant`,
     `memberships`, `selection_required: false`, `refresh_expires_in` = secondes
     restantes avant l'échéance absolue) ; le client remplace ses deux jetons ;
  5. `resultat = 'reutilisation'` : journal d'avertissement
     `iam_refresh_token_reuse_detected` (`user_id`, `session_id`,
     `famille_revoquee`) ; si la famille vient d'être révoquée, audit
     `iam.session_revoked` (`reason: "refresh_token_reuse"`) dans le tenant de
     la session — un échec d'audit est journalisé
     (`iam_session_revocation_audit_failed`) sans empêcher le refus — puis
     `401 SESSION_INVALID` générique ;
  6. `resultat = 'invalide'` (jeton inconnu, session révoquée/expirée, compte
     désactivé, appartenance ou établissement inactif) → `401 SESSION_INVALID`
     générique, aucune écriture.
- **Réponses** :
  - `200 OK` :
    `{ "selection_required": false, "access_token", "refresh_token", "token_type": "Bearer", "expires_in": 900, "refresh_expires_in", "user_id", "email", "tenant": { … }, "memberships": [ … ] }`
  - `422 VALIDATION_ERROR` : `refresh_token` absent, vide ou non chaîne.
  - `401 SESSION_INVALID` : message générique « Votre session n'est pas valide.
    Connectez-vous à nouveau. » pour toute autre cause (même réponse pour un
    jeton inconnu, révoqué, échu, réutilisé ou un compte désactivé).
- **Effet de bord** : le jeton présenté est consommé (rotation) ; seule sa
  taille et son hash sont manipulés côté serveur, jamais le jeton brut dans les
  logs ou l'audit. La **famille** est la session : tous les jetons successifs
  d'une même connexion. Un jeton réutilisé révoque la session et rend
  immédiatement caducs tous ses jetons d'accès (`iam_session_valide` exige
  `status = 'active'`). Les autres sessions du même utilisateur (autres
  appareils) ne sont pas affectées.

### 4.11 `GET /api/v1/auth/sessions` — lister ses sessions et appareils (US-02-06)

- **Authentification** : `Authorization: Bearer <jeton d'accès>`.
- **Traitement** (`backend/crates/socle/src/session.rs`, `lister_sessions`) :
  `valider_bearer` vérifie le jeton puis appelle
  `iam_lister_sessions(sub, sid)` : seules les sessions actives non expirées de
  l'utilisateur **authentifié** dont l'établissement, l'appartenance et le
  compte sont actifs sont renvoyées (la session courante est marquée
  `est_courante`, comparée au `sid` du jeton). Aucun paramètre d'utilisateur ni
  de session n'est accepté dans la requête : l'écran ne peut pas demander les
  sessions d'un tiers.
- **Réponse** : `200 OK`
  `{ "sessions": [ { "id", "current": true|false, "device": "Chrome · Windows", "agent": "<User-Agent ou null>", "ip_address": "<IP ou null>", "created_at", "last_activity_at", "expires_at", "tenant": { "membership_id", "tenant_id", "tenant_name" } } ] }`
  trié par dernière activité décroissante. `device` est le libellé lisible
  calculé côté API (§ 5.4). Aucun jeton ni hash n'est renvoyé.
- **Erreurs** : `401 SESSION_INVALID` générique (jeton absent, invalide ou
  session révoquée/expirée).
- **Effet** : aucune écriture.

### 4.12 `DELETE /api/v1/auth/sessions/{session_id}` — révoquer une session (US-02-06)

- **Authentification** : `Authorization: Bearer <jeton d'accès>`.
- **Traitement** (`backend/crates/socle/src/session.rs`,
  `revoquer_session_utilisateur`) : `valider_bearer` puis
  `iam_revoquer_session(session_id, sub, 'user_revoked')` — l'utilisateur
  passé à la fonction est toujours le `sub` du jeton vérifié, jamais un
  identifiant fourni par le client. Si la session était active : journal
  `iam_session_revoked` et audit `iam.session_revoked`
  (`reason: "user_revoked"`, `via: "account_sessions"`,
  `current_session_id`) dans le tenant de la session révoquée ; un échec
  d'audit est journalisé (`iam_session_revocation_audit_failed`) sans annuler
  la révocation.
- **Réponses** :
  - `204 No Content` : session révoquée (y compris si elle était déjà révoquée
    ou inconnue, pour rester idempotent et ne pas révéler l'existence de
    sessions d'autres utilisateurs) ;
  - `404 SESSION_NOT_FOUND` (« La session demandée est introuvable. ») :
    `session_id` qui n'est pas un UUID valide ;
  - `401 SESSION_INVALID` : jeton absent, invalide ou session révoquée/expirée.
- **Effet** : la révocation prend effet **immédiatement** — `status =
  'revoked'`, `version + 1` — donc le JWT d'accès de la session révoquée est
  refusé dès la requête suivante (`iam_session_valide`) et son jeton de
  rafraîchissement est refusé par `iam_rafraichir_session`. Révoquer sa propre
  session courante révoque aussi la session qui porte la requête (le client
  est ensuite ramené à la connexion).

### 4.13 `POST /api/v1/auth/sessions/revoke-others` — révoquer toutes les autres sessions (US-02-06)

- **Authentification** : `Authorization: Bearer <jeton d'accès>`.
- **Traitement** (`backend/crates/socle/src/session.rs`,
  `revoquer_autres_sessions`) : `valider_bearer` puis
  `iam_revoquer_autres_sessions(sub, sid, 'user_revoked_others')` : toutes les
  sessions actives non expirées de l'utilisateur **sauf la session courante**
  sont révoquées (`status = 'revoked'`, `version + 1`) ; pour chacune, journal
  `iam_session_revoked` et audit `iam.session_revoked`
  (`reason: "user_revoked_others"`, `via: "account_sessions"`,
  `current_session_id`) dans le tenant de la session révoquée ; un échec
  d'audit est journalisé sans annuler la révocation.
- **Réponse** : `200 OK` `{ "revoked_count": <entier ≥ 0> }` — nombre de
  sessions révoquées (idempotent : `0` si aucune autre session active).
- **Erreurs** : `401 SESSION_INVALID`.
- **Effet** : la session courante reste active ; les autres appareils devront
  se reconnecter immédiatement.

### 4.14 `POST /api/v1/auth/request-password-reset` — demander un lien de réinitialisation (US-02-07)

- **Corps** : `{ "email": "…" }`.
- **Traitement** (`backend/crates/socle/src/password_reset.rs`,
  `demander_reinitialisation`) :
  1. corps manquant, non JSON, e-mail non chaîne ou format invalide →
     `422 VALIDATION_ERROR` ;
  2. e-mail normalisé, recherche du compte via `iam_trouver_utilisateur` ;
  3. compte **inconnu ou non `active`** : aucun jeton, aucun e-mail, pas de
     ligne d'audit (journal structuré `iam_password_reset_demande_sans_compte`) ;
  4. compte `active` : jeton opaque de 64 caractères hexadécimaux (deux UUIDv4,
     `generate_password_reset_token`, crate `iam`), seul `SHA-256(jeton)` est
     transmis à `iam_preparer_reinitialisation_mot_de_passe(user_id, hash, 60)`
     (invalide les jetons antérieurs non consommés, insère le nouveau avec
     expiration à 60 min ; dans les deux minutes qui suivent un envoi, ne prépare
     rien et laisse valable le lien déjà parti), envoi de l'e-mail
     (`construire_message_reinitialisation`,
     lien `${WEB_PUBLIC_URL}/reinitialiser-mot-de-passe?token=<jeton>`, sujet
     « Réinitialisez votre mot de passe »), puis audit
     `iam.password_reset_requested` dans chaque établissement actif de
     l'utilisateur (`user_id`, `email_masked`, `reason: "forgot_password"`).
     Un échec d'émission ou d'audit est journalisé
     (`iam_password_reset_emission_failed`, `iam_password_reset_audit_failed`,
     sans jeton) sans modifier la réponse.

  L'émission se fait **après la réponse**, dans une tâche de l'API (`ENVOIS`,
  `backend/crates/socle/src/mail.rs`) : 32 à la fois au plus. À l'arrêt, sur
  `SIGTERM` comme au clavier, l'API attend la fin des envois, vingt secondes au
  plus. Elle ne passe pas par la file en base, car le lien porte un jeton que
  rien ne garde en clair.
- **Réponse** : `202 Accepted`
  `{ "message": "Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé." }`
  — **identique**, et rendue après le même délai (400 ms, `DELAI_REPONSE`), pour
  un compte existant, désactivé ou inconnu (aucune énumération).
  `422 VALIDATION_ERROR` pour une saisie invalide.
- **Effet de bord** : l'émission d'un nouveau lien rend inutilisable tout lien
  antérieur non consommé. Si la messagerie refuse un message, une nouvelle
  demande n'en envoie un autre qu'après deux minutes. Aucun jeton brut n'est
  journalisé ni audité.

### 4.15 `POST /api/v1/auth/reset-password` — définir un nouveau mot de passe (US-02-07)

- **Corps** : `{ "token": "<jeton brut>", "password": "<nouveau mot de passe>" }`.
- **Traitement** (`backend/crates/socle/src/password_reset.rs`, `reinitialiser`) :
  1. `token` ou `password` absent, vide ou non chaîne → `422 VALIDATION_ERROR` ;
  2. politique de mot de passe (`validate_password`) →
     `422 PASSWORD_POLICY_VIOLATION` avec toutes les violations en `details` ;
  3. hachage Argon2id du nouveau mot de passe puis appel atomique
     `iam_consommer_reinitialisation_mot_de_passe(SHA-256(token), hash)` ;
  4. `statut = 'invalide'` (jeton inconnu, déjà consommé, mal formé ou compte
     non `active`) → `404 PASSWORD_RESET_TOKEN_INVALID` (« Ce lien de
     réinitialisation est invalide ou a déjà été utilisé. »), aucune écriture ;
  5. `statut = 'expire'` (jeton échu, marqué consommé) →
     `410 PASSWORD_RESET_TOKEN_EXPIRED` (« Ce lien de réinitialisation a expiré.
     Demandez un nouveau lien. »), mot de passe inchangé ;
  6. `statut = 'reinitialise'` : le mot de passe est remplacé
     (`users.password_hash`, `version + 1`), les autres jetons non consommés du
     compte sont invalidés et **toutes les sessions actives de l'utilisateur,
     tous établissements confondus**, sont révoquées
     (`revoked_reason = 'password_reset'`, `version + 1`) dans la même
     transaction ; audit `iam.password_reset_completed` dans chaque
     établissement actif (`user_id`, `email_masked`, `method: "token"`,
     `sessions_revoked`) — un échec d'audit renvoie `500` — puis, pour chaque
     session révoquée, journal `iam_session_revoked` et audit
     `iam.session_revoked` (`user_id`, `session_id`, `membership_id`,
     `reason: "password_reset"`, `via: "password_reset"`) dans le tenant de la
     session révoquée (un échec d'audit est journalisé
     `iam_session_revocation_audit_failed` sans annuler la réinitialisation).
- **Réponse** : `200 OK` `{ "reset": true }` (un rejeu du même jeton renvoie
  `404 PASSWORD_RESET_TOKEN_INVALID`).
- **Erreurs** : `404 PASSWORD_RESET_TOKEN_INVALID`,
  `410 PASSWORD_RESET_TOKEN_EXPIRED`, `422 VALIDATION_ERROR`,
  `422 PASSWORD_POLICY_VIOLATION`.
- **Effet de bord** : les jetons d'accès et de rafraîchissement de toutes les
  sessions révoquées sont refusés dès la requête suivante
  (`iam_session_valide`/`iam_rafraichir_session`), comme les tickets d'une
  connexion commencée avec l'ancien mot de passe (§ 5.3) ; l'utilisateur doit se
  reconnecter avec son nouveau mot de passe.

### 4.16 Format des erreurs

Toutes les erreurs suivent `{ "code", "message", "details", "request_id",
"trace_id" }` ; le frontend ne s'appuie que sur `code` (et `details` pour les
erreurs de validation ou la politique de mot de passe) et n'affiche jamais
`message` brut.

### 4.17 `GET /api/v1/auth/mfa` — état MFA du compte connecté (US-02-08)

- **En-tête** : `Authorization: Bearer <jeton d'accès>` (session vérifiée par
  `iam_session_valide`), sinon `401 SESSION_INVALID`.
- **Traitement** (`backend/crates/socle/src/mfa.rs`, `etat_mfa`) :
  `iam_etat_mfa_utilisateur(user_id)` → `(email, mfa_active, mfa_requis,
  mfa_eprouve, codes_secours_restants)` ; compte inconnu ou non actif → `401
  SESSION_INVALID`.
- **Réponse** : `200 OK`
  `{ "mfa_enabled": false, "mfa_required": false, "recovery_codes_remaining": 0 }`
  — `mfa_required` est vrai pour un rôle global `SUPER_ADMIN`/`SUPER_COMPTABLE`
  et pour le propriétaire, le promoteur ou le comptable d'un établissement actif
  (§ 2.8).

### 4.18 `POST /api/v1/auth/mfa/enroll` — démarrer l'enrôlement TOTP (US-02-08)

- **Identité** (`resoudre_identite_enrolement`) : soit `Authorization: Bearer`
  (session authentifiée, origine `session`, depuis `/mfa/configuration`) **avec**
  `X-Step-Up-Token` (§ 4.21) — un second facteur engage le compte bien après
  cette session, l'ajouter demande donc de confirmer son identité, sinon
  `401 STEP_UP_REQUIRED` —, soit
  `{ "enrollment_ticket": "<ticket>" }` (ticket d'enrôlement délivré par la
  connexion à un rôle sensible, origine `login`) — aucun des deux → `422
  VALIDATION_ERROR` (`details` « enrollment_ticket : Une session authentifiée
  ou un ticket d'enrôlement est obligatoire. ») ; ticket invalide, échu ou
  obtenu avec un mot de passe que le compte n'a plus (§ 5.3) →
  `401 MFA_ENROLLMENT_TICKET_INVALID`.
- **Traitement** : `MFA_ALREADY_ENABLED` (`409`) si le MFA est déjà actif ;
  clé `AUTH_MFA_ENCRYPTION_KEY` absente → `503 MFA_UNAVAILABLE` (journal
  `iam_mfa_key_missing`) ; génération d'un secret TOTP (20 octets aléatoires,
  base32), chiffrement AES-256-GCM, `iam_preparer_enrolement_mfa` (réécrit
  l'enrôlement en attente tant qu'il n'est pas confirmé), audit
  `iam.mfa_enrollment_started` dans chaque établissement actif (un échec
  d'audit est journalisé `iam_mfa_enrollment_audit_failed` sans bloquer).
- **Réponse** : `200 OK`
  `{ "manual_key": "<clé base32>", "otpauth_uri": "otpauth://totp/…", "issuer": "Saas Etablissement RDC", "account_name": "<email>" }`
  — le secret n'est jamais journalisé ; le QR code est produit côté client à
  partir de `otpauth_uri`.
- **Erreurs** : `401 SESSION_INVALID` / `STEP_UP_REQUIRED` /
  `MFA_ENROLLMENT_TICKET_INVALID`, `409 MFA_ALREADY_ENABLED`,
  `422 VALIDATION_ERROR`, `503 MFA_UNAVAILABLE`.

### 4.19 `POST /api/v1/auth/mfa/confirm` — confirmer l'enrôlement et obtenir les codes de secours (US-02-08)

- **Identité** : même résolution que § 4.18 (session `Bearer` avec
  `X-Step-Up-Token`, ou `enrollment_ticket`).
- **Corps** : `{ "code": "<6 chiffres>" }` (obligatoire, sinon `422
  VALIDATION_ERROR` « code : Le code à 6 chiffres est obligatoire. »).
- **Traitement** :
  1. clé de limitation `cle_throttle_mfa(user_id)` = SHA-256 de
     `"mfa:{user_id}"` ; verrou en cours → audit `iam.mfa_failed`
     (`method: "totp"`, `context` = origine `session` ou `login`, `reason:
     "rate_limited"`) → `429 TOO_MANY_ATTEMPTS` + `Retry-After` ;
  2. `iam_charger_mfa_utilisateur` : aucun enrôlement → `404
     MFA_ENROLLMENT_NOT_FOUND` ; déjà actif → `409 MFA_ALREADY_ENABLED` ;
  3. vérification TOTP (période 30 s, fenêtre ±1 pas, horloge serveur) ;
     code mal formé ou invalide → compteur d'échec + audit `iam.mfa_failed`
     (`method: "totp"`, `context: "enrollment"`, `reason: "invalid_code"`) →
     `401 MFA_CODE_INVALID` (« Code de vérification invalide ou expiré. »)
     ou `429` si verrou atteint ;
  4. génération de 10 codes de secours (6 octets aléatoires, affichés
     `XXXXX-XXXXX`), hachés SHA-256, `iam_confirmer_enrolement_mfa(user_id,
     step, hashes)` (active `enabled_at`, `last_used_step`, remplace les
     codes de secours, `users.mfa_enabled = true`, `version + 1`) ; refus →
     `409 MFA_ENROLLMENT_FAILED` ;
  5. compteur réinitialisé ; audit `iam.mfa_enabled` (`user_id`,
     `email_masked`, `method: "totp"`, `recovery_codes_generated: 10`,
     `context`) un échec d'audit est journalisé `iam_mfa_enabled_audit_failed`
     et les codes sont tout de même renvoyés ;
  6. **origine `login`** : poursuite de la connexion par `finaliser_connexion`
     (`mfa: "totp"`, étapes 6 à 8 de § 4.3) — la réponse est fusionnée avec
     `{ enabled, recovery_codes }`.
- **Réponse** : `200 OK`
  `{ "enabled": true, "recovery_codes": ["XXXXX-XXXXX", …] }` (depuis une
  session) ou `{ "enabled": true, "recovery_codes": […], "selection_required": false, "access_token", "refresh_token", … }` / `{ …, "selection_required": true, "selection_ticket", … }`
  depuis un ticket d'enrôlement. **Les codes de secours ne sont affichés
  qu'une fois** : aucun endpoint ne permet de les relire (seul leur nombre
  restant est exposé par § 4.17).
- **Erreurs** : `401 MFA_CODE_INVALID` / `MFA_ENROLLMENT_TICKET_INVALID` /
  `SESSION_INVALID` / `STEP_UP_REQUIRED`, `404 MFA_ENROLLMENT_NOT_FOUND`, `409 MFA_ALREADY_ENABLED`
  / `MFA_ENROLLMENT_FAILED`, `422 VALIDATION_ERROR`, `429 TOO_MANY_ATTEMPTS`,
  `503 MFA_UNAVAILABLE`.

### 4.20 `POST /api/v1/auth/mfa/verify` — vérifier le second facteur d'une connexion (US-02-08)

- **Corps** : `{ "mfa_ticket": "<ticket>", "code": "123456" }` **ou**
  `{ "mfa_ticket": "<ticket>", "recovery_code": "XXXXX-XXXXX" }` — exactement
  l'un des deux (`code` et `recovery_code` absents ou tous deux fournis → `422
  VALIDATION_ERROR` « code : Indiquez soit un code à 6 chiffres, soit un code
  de secours. ») ; `mfa_ticket` absent → `422 VALIDATION_ERROR` « mfa_ticket :
  Le ticket de vérification est obligatoire. ».
- **Traitement** :
  1. vérification du ticket (`typ: mfa_challenge`, signature, expiration
     5 min) puis `iam_defi_mfa_valide(SHA-256(ticket), user_id)` : ticket
     invalide, expiré, déjà consommé ou inconnu → `401 MFA_TICKET_INVALID`
     (« Votre vérification a expiré. Recommencez la connexion. ») ; état MFA
     inactif, ou mot de passe changé depuis l'émission du ticket (§ 5.3) → même
     refus, sans consommer de code ;
  2. verrou de `cle_throttle_mfa(user_id)` → audit `iam.mfa_failed`
     (`reason: "rate_limited"`) → `429 TOO_MANY_ATTEMPTS` + `Retry-After` ;
  3. **code de secours** : normalisation (sans tirets ni casse), SHA-256,
     `iam_consommer_code_secours(user_id, hash)` (usage unique ; un code déjà
     utilisé ou inconnu → `invalid_code`) ;
  4. **code TOTP** : format 6 chiffres, déchiffrement du secret, vérification
     ±1 pas puis `iam_consommer_step_mfa(user_id, step)` — un pas déjà
     consommé (rejeu) → `reason: "replay"` ;
  5. échec → compteur d'échec + audit `iam.mfa_failed` (`method: "totp"` ou
     `"recovery_code"`, `context: "login"`, `reason: "invalid_code"` ou
     `"replay"`) → `401 MFA_CODE_INVALID` ou `429` si verrou atteint ;
  6. `iam_consommer_defi_mfa(SHA-256(ticket), user_id)` (défi à usage unique,
     un second essai simultané est refusé même avec un code valide) ;
  7. compteur réinitialisé ; audit `iam.mfa_verified` (`user_id`,
     `email_masked`, `method`, `context: "login"`) dans chaque établissement
     actif — un échec d'audit renvoie `500` sans ouvrir de session ;
  8. `finaliser_connexion` (`mfa` = `totp` ou `recovery_code`) : mêmes
     réponses que la connexion — `selection_required: true` (plusieurs
     établissements) ou session ouverte (`access_token`, `refresh_token`,
     `tenant`, `memberships`), audit `iam.login_succeeded` avec `mfa` et
     `iam.session_created`.
- **Erreurs** : `401 MFA_CODE_INVALID` / `MFA_TICKET_INVALID`,
  `422 VALIDATION_ERROR`, `429 TOO_MANY_ATTEMPTS`, `503 MFA_UNAVAILABLE`.

### 4.21 `POST /api/v1/auth/step-up` — réauthentification pour action sensible (US-02-08, UX-AUTH-09)

- **En-tête** : `Authorization: Bearer <jeton d'accès>` (session vérifiée),
  sinon `401 SESSION_INVALID`.
- **Corps** : exactement **un** moyen parmi `{ "password": "…" }`,
  `{ "code": "123456" }`, `{ "recovery_code": "XXXXX-XXXXX" }` (sinon `422
  VALIDATION_ERROR` « Indiquez un seul moyen : password, code ou recovery_code. ») ;
  `action` facultatif (libellé d'action pour l'audit, 64 caractères maximum,
  sinon `422 VALIDATION_ERROR` « action : L'action ne doit pas dépasser 64
  caractères. », ex. « factures.annuler »).
- **Traitement** (`mfa.rs`, `step_up`) :
  1. clé de limitation `cle_throttle_mfa(user_id)` (partagée avec la
     vérification MFA) — verrou en cours → audit `iam.step_up_failed`
     (`reason: "rate_limited"`) dans le tenant de la session → `429
     TOO_MANY_ATTEMPTS` + `Retry-After` ;
  2. `code` ou `recovery_code` alors que le MFA n'est pas actif sur le
     compte → `409 MFA_NOT_ENABLED` (« L'authentification multifacteur n'est
     pas active sur ce compte. Confirmez avec votre mot de passe. ») ; MFA actif
     mais qu'aucune connexion n'a encore demandé (§ 2.8) → `409
     MFA_FIRST_LOGIN_REQUIRED` : c'est le mot de passe qui confirme ;
  3. `password` : `iam_credentials_utilisateur(email de la session)` +
     `verify_password_or_dummy` (hachage factice pour une adresse absente),
     vérification que l'`user_id` et le statut `active` correspondent à la
     session ; `code` : format + TOTP ±1 pas + `iam_consommer_step_mfa`
     (anti-rejeu) ; `recovery_code` : `iam_consommer_code_secours` (usage
     unique) ;
  4. échec → compteur d'échec + audit `iam.step_up_failed` (`user_id`,
     `session_id`, `method`, `action`, `reason` = `invalid_password`,
     `invalid_code`, `replay` ou `mfa_not_enabled`) dans le tenant de la
     session → `429` si verrou atteint, sinon `401 STEP_UP_FAILED`
     (« Réauthentification refusée. ») ;
  5. succès → compteur réinitialisé, émission d'un **jeton de step-up**
     (`typ: step_up`, `sub`, `sid`, `tenant_id`, `jti`, `iat`, `exp`,
     HS256, 5 min — `STEP_UP_TTL_SECONDS`), audit `iam.step_up_granted`
     (`user_id`, `session_id`, `method`, `action`) dans le tenant de la
     session, journal `iam_step_up_granted`.
- **Réponse** : `200 OK` `{ "step_up_token": "<jeton>", "expires_in": 300 }`
  — le BFF place le jeton dans le cookie `HttpOnly` `saas_stepup` (§ 8.11) ;
  jamais exposé au JavaScript.
- **Validation côté endpoint sensible** : le garde partagé
  `valider_jeton_step_up` (`mfa.rs`, appelé par les modules métier à travers
  `exiger_confirmation`) lit l'en-tête `X-Step-Up-Token`, vérifie signature,
  type `step_up`,
  expiration et liaison exacte `sub`/`sid`/`tenant_id` avec la session de la
  requête ; absent, invalide ou d'une autre session/établissement → `401
  STEP_UP_REQUIRED` (« Cette action nécessite une confirmation de votre
  identité. »). Les actions qui l'exigent sont listées dans
  [`contrats-modules.md`](../architecture/contrats-modules.md) § 2,
  « Identité confirmée ».
- **Erreurs** : `401 STEP_UP_FAILED` / `SESSION_INVALID`, `409
  MFA_NOT_ENABLED` / `MFA_FIRST_LOGIN_REQUIRED`, `422 VALIDATION_ERROR`, `429 TOO_MANY_ATTEMPTS`, `503
  MFA_UNAVAILABLE`.

### 4.22 `GET /api/v1/roles` — rôles système de tenant (US-03-01, US-03-06)

- **Authentification** : session vérifiée (`Authorization: Bearer`, garde
  `valider_bearer`) — `401 SESSION_INVALID` si le jeton est absent, invalide
  ou la session révoquée/expirée — et permission `role.read` (US-03-06) :
  droits résolus par `charger_droits_acteur` dans la transaction tenant, sinon
  `403 FORBIDDEN` (« Vous n'avez pas la permission requise pour gérer les
  rôles de cet établissement. »).
- **Traitement** (`roles.rs`, `lister_roles_systeme`) : lecture de
  `iam_lister_roles_systeme()` (fonction `SECURITY DEFINER`, tables de
  plateforme) ; regroupement des lignes par `role_code` en une entrée par rôle
  avec la liste ordonnée de ses permissions. Aucune donnée d'établissement,
  lecture seule : aucun endpoint d'écriture n'existe pour un rôle système (les
  rôles système sont non modifiables par un tenant, FR-IAM-004).
- **Réponse** : `200 OK` `{ "roles": [ { "code", "name", "description",
  "secondary_only", "permissions": ["domaine.action", …] } ] }` — les **12
  rôles système de tenant** (`PERSONNEL` a `permissions: []`), les rôles SaaS
  (`SUPER_ADMIN`, `SUPER_COMPTABLE`) sont **absents** et aucune permission
  `saas.*` n'apparaît (FR-IAM-012).
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN` (permission `role.read`
  absente), `500 INTERNAL_ERROR` (jamais de détail base au client).

### 4.23 `GET /api/v1/permissions` — catalogue des permissions de tenant (US-03-01, US-03-04, US-03-06)

- **Authentification** : session vérifiée (`Authorization: Bearer`, garde
  `valider_bearer`) — `401 SESSION_INVALID` sinon — et permission `role.read`
  (US-03-06), même refus `403 FORBIDDEN` que § 4.22.
- **Traitement** (`roles.rs`, `lister_permissions_tenant`) : lecture de
  `iam_lister_permissions_tenant()` (`WHERE NOT is_global`, `ORDER BY code`)
  — **91 permissions de tenant** nommées `domaine.action` ; les 15 permissions
  globales `saas.*` ne sont jamais exposées à un établissement (FR-IAM-012).
  Les droits de l'acteur sont ensuite chargés (`charger_droits_acteur`) dans
  une transaction tenant (`TenantDb::begin`) : `attributable` liste les codes
  que l'acteur détient et peut donc attribuer à un rôle (US-03-04).
- **Réponse** : `200 OK` `{ "permissions": [ { "code", "domain",
  "description" } ], "attributable": ["domaine.action", …] }` — `attributable`
  est trié, sous-ensemble du catalogue (91 codes pour un propriétaire ; pour
  un membre non propriétaire, union des permissions de ses rôles attribués et
  applicables — vide sans attribution — US-03-06).
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN` (permission `role.read`
  absente), `500 INTERNAL_ERROR`.

### 4.24 `GET /api/v1/roles/custom` — rôles personnalisés de l'établissement (US-03-02, US-03-03, US-03-06)

- **Authentification** : session vérifiée (`Authorization: Bearer`, garde
  `valider_bearer`) — `401 SESSION_INVALID` sinon — et permission `role.read`
  (US-03-06 ; `403 FORBIDDEN` sinon) ; le tenant vient de la
  session (`TenantDb::begin`, RLS forcée).
- **Filtre de portée** (US-03-03, appliqué **côté serveur**) :
  `?scope_type=<type>` et `?scope_id=<uuid>` facultatifs. `scope_type` doit
  être l'un des six types (`school`, `campus`, `education_level`, `grade`,
  `section`, `class`) ; `scope_id` n'est accepté qu'avec `scope_type` et doit
  être un UUID valide — sinon `422 VALIDATION_ERROR` (`scope_type : Le type de
  portée est obligatoire pour filtrer par identifiant.`, `scope_type : Le type
  de portée « … » est invalide (school, campus, education_level, grade,
  section ou class).`, `scope_id : L'identifiant de portée n'est pas un
  identifiant valide.`). Un rôle à portée « Établissement » (`scope: "tenant"`) est
  toujours retourné ; un rôle restreint n'est retourné que si l'une de ses
  cibles couvre la cible demandée : même `scope_type` et identifiant identique,
  ou cible de portée sans identifiant (couvre tout le type), ou filtre demandé
  sans identifiant (`scope_type` seul).
- **Traitement** (`roles_personnalises.rs`, `lister_roles_personnalises`) :
  rôles de `custom_roles` triés par nom avec leurs permissions
  `custom_role_permissions` (triées), leurs portées `custom_role_scopes`
  (triées par type puis identifiant), `used`/`used_count` = nombre
  d'invitations du tenant au statut `pending` ou `accepted` portant le code du
  rôle (les invitations révoquées ou expirées ne comptent pas).
- **Réponse** : `200 OK` `{ "roles": [ { "id", "code", "name", "description",
  "active", "scope": "tenant" | "restricted", "scopes": [ { "type":
  "campus", "id": "…" | null }, … ], "permissions": ["domaine.action", …],
  "used", "used_count", "created_at", "updated_at" } ] }` — `scopes` est
  trié dans l'ordre `school`, `campus`, `education_level`, `grade`, `section`,
  `class` ; `scope` vaut `"tenant"` si et seulement si `scopes` est vide.
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN` (permission `role.read`
  absente), `422 VALIDATION_ERROR` (filtre invalide),
  `500 INTERNAL_ERROR`.

### 4.25 `POST /api/v1/roles/custom` — créer un rôle personnalisé (US-03-02, US-03-03, US-03-06)

- **Permission** : `role.create` (US-03-06) — vérifiée dans la transaction
  tenant après la validation de forme de la requête (`422`) et avant toute
  lecture ou écriture ; refus `403 FORBIDDEN` (« Vous n'avez pas la permission
  requise pour gérer les rôles de cet établissement. »).
- **Corps** : `{ "code": "SURVEILLANT_ADJOINT", "name": "…", "description":
  "…", "permissions": ["attendance.read", "student.read"], "scopes": [
  { "type": "campus", "id": "…" }, { "type": "grade", "id": null } ] }` —
  `scopes` est facultatif (absent ou `[]` = portée « Établissement »).
- **Validation** (`422 VALIDATION_ERROR`, `details` préfixés `code : `,
  `name : `, `description : `, `permissions : `, `scopes : `) : code
  obligatoire au format `^[A-Z][A-Z0-9_]{1,63}$` et non réservé (ni rôle
  système de tenant, ni `SUPER_ADMIN`/`SUPER_COMPTABLE`), nom 1–100,
  description 1–300, permissions non vides, sans doublon, toutes connues du
  catalogue de tenant (`permissions :
  La permission … est inconnue du catalogue des permissions de l'établissement.`)
  — toute permission `saas.*` est refusée (`permissions : La permission … est
  globale à la plateforme SaaS et ne peut pas être ajoutée à un rôle
  d'établissement.`) ; le nom (comparaison insensible à la casse) ne peut pas
  reprendre le libellé d'un rôle système (`name : Ce nom est réservé à un rôle
  système.`) ; `scopes` (US-03-03) doit être une liste d'au plus 50 objets
  `{ "type", "id" }` sans autre clé, `type` parmi les six types de portée
  (`tenant` et tout type inconnu refusés), `id` nul/absent/chaîne vide ou UUID
  valide, sans doublon `(type, id)` — messages `scopes : La portée doit être
  une liste de cibles { type, id }.`, `scopes : Une portée ne doit pas
  dépasser 50 cibles.`, `scopes : Chaque portée doit préciser un type et un
  identifiant facultatif.`, `scopes : Chaque portée n'accepte que les champs
  type et id.`, `scopes : Chaque portée doit préciser un type (school, campus,
  education_level, grade, section ou class).`, `scopes : Le type de portée
  « tenant » n'est pas autorisé ; laissez la liste vide pour une portée
  Établissement.`, `scopes : Le type de portée « … » est invalide (…)`,
  `scopes : L'identifiant de la portée <type> n'est pas un identifiant
  valide.`, `scopes : La portée <type> ou <type> (<id>) figure plusieurs
  fois.`.
- **Anti-escalade (US-03-04)** : après la validation du catalogue, les droits
  de l'acteur sont chargés (`charger_droits_acteur`) et comparés par
  `iam::verifier_attribution` aux permissions et à la portée demandées. Si
  l'acteur ne détient pas une permission ou si la portée demandée dépasse la
  sienne → `403 PRIVILEGE_ESCALATION` (message fixe « Vous ne pouvez attribuer
  que des droits que vous détenez, dans une portée au moins égale. »,
  `details` génériques `permissions : Un rôle ne peut contenir que des
  permissions que vous détenez.` et/ou `scopes : La portée demandée ne peut
  pas dépasser la portée qui vous est attribuée.` — aucun code de permission
  ni de cible dans la réponse), aucune écriture de rôle, mais un audit
  `iam.privilege_escalation_refused` est écrit et commité.
- **Réponses** : `201 Created` `{ "role": { … } }` (même forme qu'en § 4.24) ;
  `403 FORBIDDEN` (`role.create` absent, US-03-06) ; `403
  PRIVILEGE_ESCALATION` (US-03-04) ; `409 ROLE_CODE_TAKEN` si le code
  existe déjà dans l'établissement (« Un rôle personnalisé de l'établissement
  utilise déjà ce code. ») ; `422 VALIDATION_ERROR` ; `401 SESSION_INVALID`.
- **Audit** : `iam.role_created` (ressource `custom_role`, métadonnées `code`,
  `name`, `permissions`, `permission_count`, `scopes`, `scope_count`) ;
  `iam.privilege_escalation_refused` en cas de refus anti-escalade (ressource
  `custom_role`, `resource_id` nul en création, métadonnées `code`, `name`,
  `permissions`, `permissions_not_held`, `scopes`, `scope_exceeded`).

### 4.26 `GET /api/v1/roles/custom/{role_id}` — détail d'un rôle personnalisé (US-03-02, US-03-03, US-03-06)

- **Permission** : `role.read` (`403 FORBIDDEN` sinon, US-03-06).
- **Réponse** : `200 OK` `{ "role": { … } }` (portée `scope` et `scopes`
  incluses). Un identifiant inconnu ou d'un
  autre établissement → `404 ROLE_NOT_FOUND` générique (« Le rôle personnalisé
  demandé est introuvable. ») — aucune fuite inter-tenant.

### 4.27 `PUT /api/v1/roles/custom/{role_id}` — modifier un rôle personnalisé (US-03-02, US-03-03, US-03-06)

- **Permission** : `role.update` (`403 FORBIDDEN` sinon, US-03-06), vérifiée
  avant toute lecture ou écriture après validation de forme de la requête.
- **Corps** : `{ "name", "description", "permissions", "scopes" }` — le
  **code** est immuable : un `code` différent du code existant est refusé (`422
  VALIDATION_ERROR`, `code : Le code d'un rôle n'est pas modifiable.`).
  `scopes` relève de la même validation qu'en § 4.25 ; **absent, il réinitialise
  la portée à « Établissement »** (`scopes: []`, remplacement complet).
- **Effet** : remplacement des permissions (ajout/retrait) et de la portée
  (`custom_role_scopes` remplacé si l'ensemble des cibles change — les
  identifiants conservés sont réécrits à l'identique), `updated_at`,
  `updated_by`, `version + 1`.
- **Anti-escalade (US-03-04)** : même contrôle qu'en § 4.25 avant toute
  écriture → `403 PRIVILEGE_ESCALATION` (message et `details` génériques
  identiques, corps sans code de permission), rôle inchangé, audit
  `iam.privilege_escalation_refused` avec `resource_id` = identifiant du rôle.
- **Réponses** : `200 OK` `{ "role": { … } }`, `403 FORBIDDEN` (`role.update`
  absent, US-03-06), `403 PRIVILEGE_ESCALATION`
  (US-03-04), `404 ROLE_NOT_FOUND`, `422 VALIDATION_ERROR`, `401
  SESSION_INVALID`.
- **Audit** : `iam.role_updated` (métadonnées `code`, `name`, `permissions`,
  `permission_count`, `permissions_added`, `permissions_removed`, `scopes`,
  `scope_count`) ; **en plus**, lorsque l'ensemble des cibles de portée change,
  un événement dédié `iam.role_scope_updated` est écrit (métadonnées `code`,
  `name`, `previous_scopes`, `scopes`, `scopes_added`, `scopes_removed`,
  `scope_count`) — aucune ligne `iam.role_scope_updated` si la portée est
  inchangée ; `iam.privilege_escalation_refused` en cas de refus anti-escalade.

### 4.28 `POST /api/v1/roles/custom/{role_id}/activate` et `/deactivate` — cycle de vie (US-03-02, US-03-06)

- **Permission** : `role.update` (`403 FORBIDDEN` sinon, US-03-06).
- **Traitement** : bascule idempotente de `active` (`true` / `false`,
  `updated_at`, `updated_by`, `version + 1`). Un rôle **utilisé peut toujours
  être désactivé** (ses accès sont suspendus ; rien n'est supprimé). Si l'état
  demandé est déjà l'état courant, rien n'est écrit ni audité.
- **Réponses** : `200 OK` `{ "role": { … } }`, `403 FORBIDDEN`, `404
  ROLE_NOT_FOUND`, `401 SESSION_INVALID`.
- **Audit** : `iam.role_activated` / `iam.role_deactivated` (métadonnées
  `code`, `name`, `scopes`, `scope_count`).

### 4.29 `DELETE /api/v1/roles/custom/{role_id}` — supprimer un rôle personnalisé (US-03-02, US-03-06)

- **Permission** : `role.delete` (`403 FORBIDDEN` sinon, US-03-06).
- **Contrôle d'usage** : sans paramètre, un rôle utilisé (`used_count > 0`)
  n'est **pas supprimé** → `409 ROLE_IN_USE` (« Ce rôle personnalisé est
  utilisé : désactivez-le ou confirmez explicitement sa suppression. »,
  `details` avec le nombre d'invitations ou utilisateurs). La suppression
  explicite exige `?confirmer=<CODE>` où
  `<CODE>` est **exactement** le code du rôle (`409 ROLE_IN_USE` si la
  confirmation est absente, vide ou différente).
- **Effet** : suppression de `custom_roles` et, par `ON DELETE CASCADE`, de
  ses lignes `custom_role_permissions`, `custom_role_scopes` et des
  attributions `membership_role_assignments` / `membership_role_scopes` qui
  le référencent (US-03-06 : les droits correspondants tombent à la requête
  suivante).
- **Réponses** : `204 No Content` ; `403 FORBIDDEN` ; `404 ROLE_NOT_FOUND` ;
  `409 ROLE_IN_USE` ; `401 SESSION_INVALID`.
- **Audit** : `iam.role_deleted` (métadonnées `code`, `name`, `was_used`,
  `used_count`, `scopes`, `scope_count`).

**Précisions communes (US-03-02, US-03-03, US-03-04, US-03-06)** : les endpoints
`/api/v1/roles/custom…` exigent désormais les permissions `role.read`,
`role.create`, `role.update` et `role.delete` (US-03-06), résolues par
`charger_droits_acteur` — un propriétaire les détient toutes ; un membre non
propriétaire doit les détenir par l'un de ses rôles attribués (applicables et
actifs). La validation de forme de la requête (`422`) précède la vérification
de permission ; le refus de permission est `403 FORBIDDEN` (« Vous n'avez pas
la permission requise pour gérer les rôles de cet établissement. »). L'anti-escalade
(US-03-04) s'applique en création et en modification : les droits de l'acteur
sont résolus par `charger_droits_acteur` depuis les attributions de rôles
(US-03-06) — le propriétaire détient les 91 permissions de tenant en portée
Établissement ; un membre non propriétaire détient l'union de ses rôles avec
la portée effective de chaque attribution, ce qui rend le cas « acteur
restreint » atteignable par l'API.
**Portée** : le filtrage serveur de § 4.24 restreint les **rôles** retournés,
et `iam::portee::autoriser` pose la sémantique de refus d'une ressource hors
portée (US-03-03), mais son application aux routes de ressources métier
(élèves, notes, présences…) interviendra avec les tables de structure scolaire
et les ressources concernées (US-06+) ; `scope_id` n'est pas encore vérifié
contre une entité existante (aucune table de structure scolaire à ce stade).

### 4.30 `GET /api/v1/users` et `GET /api/v1/invitations` — membres et invitations en attente (US-03-05)

- **Contexte** : session Bearer + permission `user.read` (droits résolus par
  `charger_droits_acteur` : propriétaire = les 91 permissions de tenant ;
  membre non propriétaire = union de ses rôles attribués — US-03-06.)
- **Réponse `200`** :
  `{ "items": [{ "id", "membership_id", "email", "display_name", "status", "is_owner", "last_login_at", "joined_at", "invited_by", "created_at", "updated_at" }], "page", "page_size", "total" }`.
  Les invitations en attente se lisent par `GET /api/v1/invitations`, même
  enveloppe : `{ "id", "email", "role_code", "expires_at", "created_at" }`.
  `status` vaut `invited`, `active`, `suspended` ou `archived` (l'appartenance
  `revoked` est présentée `archived`) ; les invitations sont `pending` et non
  échues, sans aucun jeton ni hachage.
- **Erreurs** : `401 SESSION_INVALID` ; `403 FORBIDDEN` (permission absente).

### 4.31 `GET /api/v1/users/{user_id}` — fiche d'un membre (US-03-05)

- **Contexte** : session Bearer + permission `user.read`.
- **Réponse `200`** : `{ "user": { …même forme que § 4.30 } }`.
- **Erreurs** : `404 USER_NOT_FOUND` (uuid inconnu, malformé ou appartenance
  d'un autre établissement — réponse identique) ; `403 FORBIDDEN` ;
  `401 SESSION_INVALID`.

### 4.32 `POST /api/v1/users/{user_id}/deactivate` et `/archive` — désactivation et archivage logique (US-03-05)

- **Contexte** : session Bearer + permission `user.disable` (aucune permission
  `user.archive` distincte dans le catalogue 0012 : l'archivage exige
  `user.disable`).
- **Traitement** (transaction tenant, verrous `FOR UPDATE`) :
  - `verrouiller_membre` verrouille les appartenances actives du tenant et,
    pour un propriétaire actif, tous les propriétaires actifs triés par
    identifiant ; la désactivation ou l'archivage d'un propriétaire actif qui
    est le **seul propriétaire actif** de l'établissement (soi-même compris)
    est refusé en `409 LAST_ACTIVE_ADMIN` sans aucune écriture ;
  - **déactivation** : `tenant_memberships.status` `active` → `suspended`
    (`version + 1`) ; toutes les sessions actives du membre dans ce tenant sont
    révoquées (`revoked_reason = 'member_deactivated'`) ; la désactivation
    prend effet immédiatement (`iam_session_valide` refuse toute session
    révoquée ou appartenance non active) ; refusée en `409 USER_STATE_INVALID`
    si l'appartenance est déjà `suspended` ou `archived` ;
  - **archivage** : `tenant_memberships.status` → `revoked` (présenté
    `archived`, `version + 1`, ligne conservée — aucune suppression physique) ;
    sessions actives révoquées (`revoked_reason = 'member_archived'`) ; refusé
    en `409 USER_STATE_INVALID` si le compte est déjà archivé ; un compte
    `invited`, `active` ou `suspended` peut être archivé.
- **Réponse `200`** :
  `{ "user": { …statut mis à jour }, "sessions_revoked": <entier ≥ 0> }`.
- **Erreurs** : `404 USER_NOT_FOUND` (uuid inconnu, malformé ou d'un autre
  établissement) ; `403 FORBIDDEN` ; `409 LAST_ACTIVE_ADMIN` ;
  `409 USER_STATE_INVALID` ; `401 SESSION_INVALID`.
- **Audit** (même transaction, `resource_type = 'tenant_membership'`,
  `resource_id` = appartenance) : `iam.user_deactivated` /
  `iam.user_archived` (métadonnées `user_id`, `email_masked`,
  `sessions_revoked`, `self`, `previous_status`) — l'historique, les sessions
  révoquées et l'audit sont conservés.

### 4.33 `GET /api/v1/users/{user_id}/sessions` et `POST …/sessions/revoke` — sessions d'un membre (US-03-05)

- **Contexte** : session Bearer + permission `user.read` (lecture) ou
  `user.session.revoke` (révocation) ; `404 USER_NOT_FOUND` pour un uuid
  inconnu, malformé ou d'un autre établissement.
- **Lecture `200`** : `{ "sessions": [{ "id", "current", "device", "agent", "ip_address", "created_at", "last_activity_at", "expires_at" }] }`
  — sessions actives et non expirées du membre dans cet établissement, sans
  jeton ni hachage (`current` signale la session de l'appelant le cas
  échéant).
- **Révocation `200`** : `{ "sessions_revoked": <entier ≥ 0> }` — toutes les
  sessions actives du membre dans ce tenant sont révoquées immédiatement
  (`revoked_reason = 'admin_revoked'`).
- **Audit** : `iam.user_sessions_revoked` sur `tenant_membership`
  (métadonnées `user_id`, `email_masked`, `sessions_revoked`, `self`), écrit
  même lorsque le compteur vaut `0`.

### 4.34 `GET /api/v1/users/{user_id}/roles` — rôles attribués à un membre (US-03-06, UX-IAM-06)

- **Contexte** : session Bearer + permission `user.read` (même refus
  `403 FORBIDDEN` et même message que § 4.30) ; identifiant de membre non UUID
  → `404 USER_NOT_FOUND` sans appel base ; membre inconnu ou d'un autre
  établissement → `404 USER_NOT_FOUND` générique.
- **Traitement** (`attributions_roles.rs`, `lister_roles_membre`) : lecture des
  attributions `membership_role_assignments` du membre (triées par
  `assigned_at`, `id`) avec leurs portées `membership_role_scopes`, du
  catalogue des rôles système et des rôles personnalisés du tenant ; pour
  chaque attribution, la **portée effective** est l'intersection de la portée
  du rôle personnalisé et de celle de l'attribution (`portees_effectives`),
  `scope` vaut `"tenant"` si aucune cible effective n'est retenue (portée
  Établissement), `"restricted"` sinon.
- **Réponse** : `200 OK` `{ "user_id", "membership_id", "is_owner", "roles": [
  { "id" (identifiant d'attribution), "kind": "system" | "custom", "role_code",
  "role_name", "custom_role_id" (nul pour un rôle système, UUID pour un rôle
  personnalisé), "secondary_only", "active", "scope": "tenant" | "restricted",
  "scopes": [ { "type", "id" } ], "permissions": ["domaine.action", …],
  "assigned_by", "assigned_at" } ] }` — `roles` est vide possible (membre sans
  attribution) ; `is_owner` reflète l'appartenance (les rôles attribués ne
  modifient jamais `is_owner`).
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `404 USER_NOT_FOUND`,
  `500 INTERNAL_ERROR`.

### 4.35 `POST /api/v1/users/{user_id}/roles` — attribuer un rôle à un membre (US-03-06, UX-IAM-06)

- **Contexte** : session Bearer + permission `role.assign` (`403 FORBIDDEN`,
  « Vous n'avez pas la permission requise pour gérer les rôles de cet
  établissement. ») ; identifiant de membre non UUID → `404 USER_NOT_FOUND`
  avant le contrôle de permission. La validation de forme (`422`) précède le
  contrôle de permission.
- **Corps** : `{ "role_code": "SURVEILLANT", "scopes": [ { "type": "grade", "id":
  null } ] }` **ou** `{ "custom_role_id": "<uuid>", "scopes": […] }` — exactement
  un des deux champs de rôle ; `scopes` est facultatif (absent ou vide = portée
  Établissement) et suit la même validation que les portées des rôles
  personnalisés (§ 4.25, `details` préfixés `scopes : `). Erreurs de forme
  (`422 VALIDATION_ERROR`, message « Les données de l'attribution de rôle sont
  invalides. ») : `role_code` non chaîne, code SaaS réservé (`role_code : Ce
  code de rôle est réservé à la plateforme SaaS.`), code au format invalide,
  `custom_role_id` non UUID, les deux fournis (`role : Fournissez soit
  role_code, soit custom_role_id, pas les deux.`) ou aucun (`role : Indiquez
  soit un code de rôle système (role_code), soit un identifiant de rôle
  personnalisé (custom_role_id).`).
- **Règles vérifiées** (`attribuer_role_membre`, transaction tenant) : cible
  membre actif de l'établissement — `404 USER_NOT_FOUND` pour un inconnu ou un
  membre d'un autre établissement, `409 USER_STATE_INVALID` (« Un rôle ne peut
  être attribué qu'à un membre actif de l'établissement. ») pour un membre
  invité, désactivé ou archivé ; rôle système existant ou rôle personnalisé du
  tenant — `404 ROLE_NOT_FOUND` (« Le rôle demandé est introuvable dans cet
  établissement. »), `409 ROLE_INACTIVE` (« Ce rôle personnalisé est désactivé
  et ne peut pas être attribué. »), `409 ROLE_ALREADY_ASSIGNED` (« Ce rôle est
  déjà attribué à ce membre. ») ; applicabilité — un rôle système
  `secondary_only` est refusé `422 ROLE_NOT_APPLICABLE` (« Ce rôle est réservé
  au secondaire, or l'établissement n'a pas de niveau secondaire activé. ») si
  l'établissement n'a pas le niveau `secondaire` activé (§ 4.37, FR-IAM-007,
  BR-IAM-04) ; cohérence de portée — une portée d'attribution qui dépasse celle
  du rôle personnalisé ou ne correspond à aucune de ses cibles est refusée
  `422 VALIDATION_ERROR` (`scopes : La portée demandée dépasse celle du rôle
  personnalisé.`, `scopes : La portée demandée ne correspond à aucune cible du
  rôle.`).
- **Anti-escalade** (FR-IAM-006, BR-IAM-07) : les droits de l'acteur sont
  résolus par `charger_droits_acteur` et comparés par `iam::verifier_attribution`
  aux permissions du rôle et à la portée attribuée. Refus → audit
  `iam.privilege_escalation_refused` (resource `tenant_membership`,
  `resource_id` = appartenance cible, métadonnées `user_id`, `email_masked`,
  `role_kind`, `role_code`, `role_name`, `custom_role_id`, `permissions`,
  `permissions_not_held`, `scopes`, `scope_exceeded`) écrit et commité, puis
  `403 PRIVILEGE_ESCALATION` avec le message fixe « Vous ne pouvez attribuer
  que des droits que vous détenez, dans une portée au moins égale. » et
  `details` génériques (`permissions : Un rôle ne peut contenir que des
  permissions que vous détenez.` et/ou `scopes : La portée demandée ne peut pas
  dépasser la portée qui vous est attribuée.`) — aucun code de permission ni
  de cible dans la réponse.
- **Réponse** : `201 Created` `{ "assignment": { "id", "kind", "role_code",
  "role_name", "custom_role_id", "secondary_only", "active", "scope",
  "scopes" (portée effective retenue), "permissions", "assigned_by",
  "assigned_at" } }`.
- **Audit** (`iam.role_assigned`, même transaction, ressource
  `tenant_membership`, `resource_id` = appartenance cible, métadonnées
  `assignment_id`, `user_id`, `email_masked`, `role_kind`, `role_code`,
  `role_name`, `custom_role_id`, `scope`, `scopes`, `assigned_by`, `self`).
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `403
  PRIVILEGE_ESCALATION`, `404 USER_NOT_FOUND`, `404 ROLE_NOT_FOUND`, `409
  USER_STATE_INVALID`, `409 ROLE_INACTIVE`, `409 ROLE_ALREADY_ASSIGNED`, `422
  VALIDATION_ERROR`, `422 ROLE_NOT_APPLICABLE`, `500 INTERNAL_ERROR`.

### 4.36 `DELETE /api/v1/users/{user_id}/roles/{assignment_id}` — retirer un rôle à un membre (US-03-06, UX-IAM-06)

- **Contexte** : session Bearer + permission `role.assign` ; identifiant de
  membre non UUID → `404 USER_NOT_FOUND` ; identifiant d'attribution non UUID →
  `404 ASSIGNMENT_NOT_FOUND` (« Cette attribution de rôle est introuvable dans
  cet établissement. ») ; membre inconnu ou d'un autre établissement → `404
  USER_NOT_FOUND` ; attribution inconnue, déjà retirée ou d'un autre membre /
  autre établissement → `404 ASSIGNMENT_NOT_FOUND` (même réponse, aucune fuite
  inter-tenant).
- **Effet** : suppression de la ligne `membership_role_assignments` (cascade
  sur `membership_role_scopes`). Le **retrait est effectif immédiatement** : les
  permissions ne sont jamais portées par le jeton, elles sont relues en base à
  chaque requête par `charger_droits_acteur` ; le jeton de session en cours du
  membre ne donne plus aucun droit issu du rôle retiré sans attendre son
  expiration (FR-IAM-009, BR-IAM-06). La session du membre reste toutefois
  valide jusqu'à son expiration ou sa révocation explicite
  (`user.session.revoke`).
- **Réponse** : `204 No Content`.
- **Audit** (`iam.role_removed`, même transaction, ressource
  `tenant_membership`, `resource_id` = appartenance cible, métadonnées
  `assignment_id`, `user_id`, `email_masked`, `role_kind`, `role_code`,
  `role_name`, `custom_role_id`, `permissions`, `scope`, `scopes`,
  `assigned_by`, `assigned_at` (de l'attribution retirée), `removed_by`,
  `self`).
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `404 USER_NOT_FOUND`,
  `404 ASSIGNMENT_NOT_FOUND`, `500 INTERNAL_ERROR`.

### 4.37 `GET /api/v1/tenant/education-levels` et `PUT …` — niveaux d'enseignement activés (US-03-06, FR-TNT-002)

- **Contexte** : session Bearer + permission `tenant.settings.read` (lecture) ou
  `tenant.settings.update` (écriture) (`403 FORBIDDEN` sinon, « Vous n'avez pas
  la permission requise pour gérer les paramètres de cet établissement. ») ;
  transaction tenant (`tenant_education_levels` sous RLS).
- **Lecture** : `200 OK` `{ "levels": ["maternelle", "primaire", "secondaire"] }`
  — sous-ensemble (éventuellement vide) des trois niveaux, trié dans l'ordre
  canonique `maternelle`, `primaire`, `secondaire`. Aucune ligne par défaut :
  un établissement sans ligne renvoie `{ "levels": [] }` et ses rôles
  secondaire-only sont refusés à l'attribution (échec fermé).
- **Écriture** : corps `{ "levels": ["primaire", "secondaire"] }` — remplace
  l'ensemble des niveaux activés ; validation `422 VALIDATION_ERROR` (« Les
  niveaux d'enseignement sont invalides. », `details` préfixés `levels : `) :
  liste obligatoire, non vide, chaînes uniquement, codes connus
  (`levels : Le niveau « … » est invalide (maternelle, primaire ou secondaire).`),
  sans doublon (`levels : Le niveau « … » figure plusieurs fois.`) — la
  validation précède le contrôle de permission. Si l'ensemble demandé est
  identique à l'ensemble courant, rien n'est écrit ni audité (`200`). Retirer
  `secondaire` alors qu'au moins un membre détient un rôle système
  `secondary_only` est refusé `409 EDUCATION_LEVEL_IN_USE` (« Impossible de
  désactiver le secondaire : un rôle réservé au secondaire est attribué à un
  membre. ») sans écriture.
- **Réponse** : `200 OK` `{ "levels": […] }` (niveaux enregistrés, triés).
- **Audit** : `tenant.education_levels_updated` (ressource `tenant`,
  `resource_id` = établissement, métadonnées `previous_levels`, `levels`) —
  uniquement lorsque l'ensemble change réellement.
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `409
  EDUCATION_LEVEL_IN_USE`, `422 VALIDATION_ERROR`, `500 INTERNAL_ERROR`.

### 4.38 `GET /api/v1/audit/events` — consulter le journal d'audit (US-03-07, US-18-03, FR-AUD-001..004, UX-IAM-07)

- **Contexte** : session Bearer + permission `audit.read`
  (`403 FORBIDDEN`, « Vous n'avez pas la permission requise pour consulter le
  journal d'audit de cet établissement. ») ; transaction tenant (`audit_events`
  sous RLS + filtre explicite `tenant_id = $1`).
- **Filtres facultatifs** (paramètres de requête, validés avant le contrôle de
  permission ; toute valeur invalide → `422 VALIDATION_ERROR`, « Les filtres du
  journal d'audit sont invalides. », `details` préfixés par le nom du
  paramètre) :
  - `action` : code d'action (`iam.role_assigned`, `audit.exported`… ; au moins
    deux segments en minuscules, chiffres et `_`) ;
  - `result` : `success`, `failure` ou `refused` (toute autre valeur refusée).
    Le résultat est dérivé du code d'action par une règle déterministe
    (`_refused` → `refused`, `_failed` → `failure`, sinon `success`), appliquée
    à l'identique en SQL ;
  - `actor_user_id`, `resource_id`, `target_user_id` : UUID (la cible
    `target_user_id` filtre `metadata->>'user_id'`) ;
  - `resource_type` : code de type de ressource (`tenant_membership`,
    `audit_journal`… ; au moins un segment) ;
  - `from`, `to` : dates calendaires `AAAA-MM-JJ` inclusives en UTC (`to`
    couvre la journée entière ; `from > to` refusé) ;
  - `page` (défaut 1, ≥ 1) et `page_size` (défaut 20, 1 à 100).
- **Réponse** : `200 OK`, du plus récent au plus ancien
  (`created_at DESC, id DESC`) :
  `{ "events": [ { id, created_at, actor_user_id, actor_email, action,
  result, resource_type, resource_id, request_id, ip_address, device,
  before_data, after_data, metadata } ], "pagination": { page,
  page_size, total, total_pages } }`. `actor_email` est résolu via
  `iam_lire_membre` dans le tenant (nul si l'acteur n'est plus membre ou si
  l'événement est système) ; `metadata` est l'objet JSON de l'événement
  (rôle, portée, `email_masked`…) ; `ip_address`, `device`,
  `before_data` et `after_data` proviennent de l'entrée d'audit (masquée à
  l'écriture par US-18-01) ; `result` est le résultat dérivé ; `total_pages`
  vaut `0` si `total` est nul.
- **Lecture seule** : aucune méthode d'écriture (`POST`/`PUT`/`PATCH`/
  `DELETE`) n'est exposée ; `app_rw` ne dispose que de `SELECT` et `INSERT` sur
  `audit_events` (migration 0004), toute altération échoue en `42501`.
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `422
  VALIDATION_ERROR`, `500 INTERNAL_ERROR`.

### 4.39 `GET /api/v1/audit/events/export` — exporter le journal d'audit en CSV (US-03-07, FR-AUD-004)

- **Contexte** : mêmes filtres, même validation et même garde `audit.read` que
  `GET /api/v1/audit/events` (la pagination est ignorée : l'export porte sur
  toutes les entrées filtrées, du plus récent au plus ancien).
- **Plafond** : plus de 5 000 entrées filtrées → `422 EXPORT_TOO_LARGE`
  (« L'export est limité à 5 000 entrées ; affinez les filtres. »), aucune
  écriture d'audit.
- **Réponse** : `200 OK`, `Content-Type: text/csv; charset=utf-8`,
  `Content-Disposition: attachment; filename="journal-audit.csv"`,
  `Cache-Control: no-store` ; corps = BOM UTF-8, en-tête
  `date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees`
  puis une ligne par événement (acteur = e-mail résolu, identifiant ou
  « Système » ; `resultat` = résultat dérivé ; cible = `metadata.email_masked`
  ou `metadata.user_id` ; rôle = `role_name` ou `role_code` ; portée = `scope`
  ou `scopes` JSON ; `ip_address`/`appareil` = champs de l'événement ;
  `avant`/`apres` = JSON compact ; `metadonnees` = JSON brut). Champs échappés
  RFC 4180 et formules tableur neutralisées par préfixe `'` (`=`, `+`, `-`,
  `@`, tabulation, retour chariot).
- **Audit** : chaque export réussi écrit `audit.exported` dans la même
  transaction (ressource `audit_journal`, `resource_id` nul, métadonnées
  `{ format: "csv", rows, filters: { action, result, actor_user_id,
  resource_type, resource_id, target_user_id, from, to } }`), ce qui fait
  apparaître l'export dans le journal lui-même.
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `422
  VALIDATION_ERROR`, `422 EXPORT_TOO_LARGE`, `500 INTERNAL_ERROR`.

### 4.40 `POST /api/v1/platform/tenants` — provisionner un établissement et son administrateur initial (US-05-01, FR-SAAS-001..003, FR-SAAS-011, UX-PLAT-01)

- **Contexte appelant** : session `Bearer` valide et permission globale
  `saas.tenant.approve` chargée en base via
  `iam_permissions_globales_utilisateur(uuid)` ; sans session `401
  SESSION_INVALID`, sans permission `403 FORBIDDEN`. La session reste une
  session d'établissement (voir § 10).
- **Corps** : `{ "name": "…", "establishment_type": "maternelle" |
  "primaire" | "secondaire" | "mixte", "country": "CD", "domain":
  "ecole-exemple.cd", "initial_admin_email": "…", "expires_in_hours": 72 }`
  (`expires_in_hours` facultatif, entier de 1 à 720, défaut 72). Le nom fait
  2 à 200 caractères ; le pays est un code ISO alpha-2 (normalisé en
  majuscules) ; le domaine est normalisé en minuscules, sans point final et
  validé ; les champs inconnus sont ignorés. Une saisie invalide renvoie
  `422 VALIDATION_ERROR`.
- **Traitement** : `iam_creer_tenant_plateforme` (re-contrôle
  `saas.tenant.approve` en base) crée le tenant en statut `configuration` avec
  `establishment_type`, `country`, `domain` et un code unique dérivé du nom ;
  l'API crée ensuite l'invitation initiale `role_code = "PROMOTEUR"`,
  `status = "pending"`, `is_initial_admin = true`, jeton haché SHA-256 et
  expiration demandée, dans le `TenantDb` du seul tenant créé ; un domaine déjà
  pris renvoie `409 DOMAIN_ALREADY_USED`.
- **Réponse `201 Created`** :
  `{ "tenant": { "id", "code", "name", "status": "configuration",
  "establishment_type", "country", "domain" }, "invitation": { "id",
  "tenant_id", "email", "role_code": "PROMOTEUR", "expires_at", "status":
  "pending", "is_initial_admin": true }, "invitation_email_sent": true |
  false }`. La réponse ne porte pas le lien : il ne part que par e-mail.
- **Audit et e-mail** : dans la même transaction, `tenant.provisioned`
  (`ConfigurationSensible`, ressource `tenant`, `resource_id` = tenant,
  `after_data` `{ code, name, status: "configuration", establishment_type,
  country, domain }` et métadonnées `establishment_type`, `country`, `domain`,
  `initial_admin_email_masked`, `initial_admin_role_code`,
  `invitation_expires_at`) et `iam.invitation_created` (`resource_type =
  tenant_invitation`, métadonnées `email_masked`, `role_code`, `expires_at`,
  `is_initial_admin: true`, sans jeton ni hachage) ; l'e-mail d'invitation part
  après commit (`invitation_email_sent` reflète l'issue de l'envoi sans annuler
  la création).
- **Acceptation** : l'invitation d'administrateur initial est acceptée par le
  parcours d'invitation habituel ; le tenant en `configuration` est accepté et
  l'appartenance créée ou réactivée porte `is_owner = true`.
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `409
  DOMAIN_ALREADY_USED`, `422 VALIDATION_ERROR`, `500 INTERNAL_ERROR`.

### 4.41 `GET /api/v1/platform/tenants` et `POST /api/v1/platform/tenants/{id}/activate|suspend|reactivate|archive` — cycle de vie d'un établissement (US-05-02, FR-SAAS-004, FR-SAAS-005, UX-PLT-04)

- **Contexte appelant** : session `Bearer` valide et permission globale
  contrôlée en base (`saas.tenant.read` pour la liste ; `saas.tenant.approve`
  pour `activate`, `saas.tenant.suspend` pour `suspend`/`reactivate`,
  `saas.tenant.archive` pour `archive`). Sans session `401 SESSION_INVALID`,
  sans permission `403 FORBIDDEN` (la liste renvoie `403` via
  `iam_permissions_globales_utilisateur` ; la fonction de liste ne renvoie
  aucune ligne sans permission).
- **Liste** : `GET /api/v1/platform/tenants` renvoie `200 { "items": [ {
  "id", "code", "name", "status", "establishment_type", "country", "domain",
  "activated_at", "suspended_at", "archived_at", "created_at",
  "updated_at" } ], "page", "page_size", "total" }`, dates ISO 8601 UTC, triés
  par création décroissante.
- **Corps d'une transition** : `{ "reason": "…" }` ; le motif est obligatoire,
  espaces de bord retirés, 5 à 500 caractères (`422 VALIDATION_ERROR` sinon).
  Un identifiant non UUID ou inconnu renvoie `404 TENANT_NOT_FOUND`.
- **Traitement** : `iam_transitionner_tenant_plateforme` re-vérifie la
  permission en base, verrouille le tenant, applique la matrice et révoque dans
  la même transaction les sessions actives lors d'une suspension
  (`revoked_reason = 'tenant_suspended'`) ou d'un archivage
  (`revoked_reason = 'tenant_archived'`). L'activation renseigne `activated_at`
  (première activation conservée) et efface `suspended_at`/`archived_at` ; la
  réactivation efface `suspended_at` ; l'archivage renseigne `archived_at` et
  est terminal. Une transition hors matrice renvoie `409 TENANT_STATE_INVALID`.
  Une session ou une opération métier d'un tenant suspendu ou archivé est
  refusée (`401 SESSION_INVALID` pour les jetons existants, `403
  TENANT_INACTIVE` à la connexion) ; la réactivation restaure l'accès sans
  perte de données (les anciennes sessions restent révoquées) ; l'archivage
  interdit les écritures et conserve les données.
- **Réponse `200`** : `{ "tenant": { … }, "previous_status": "…",
  "sessions_revoked": n }`.
- **Audit** : dans la même transaction, `tenant.activated`,
  `tenant.suspended`, `tenant.reactivated` ou `tenant.archived`
  (`resource_type = "tenant"`, `resource_id` = tenant, `before_data` `{ status:
  before }`, `after_data` `{ status: after }`, métadonnées `{ transition,
  previous_status, new_status, reason, sessions_revoked }`).
- **Erreurs** : `401 SESSION_INVALID`, `403 FORBIDDEN`, `404
  TENANT_NOT_FOUND`, `409 TENANT_STATE_INVALID`, `422 VALIDATION_ERROR`, `500
  INTERNAL_ERROR`.

## 5. Jetons d'invitation et non-énumération

- **Format** : `{tenant_id}.{secret}` où `secret` = 64 caractères hexadécimaux
  issus de deux UUIDv4 (≈ 244 bits d'entropie).
- **Au repos** : seul `SHA-256(jeton)` en hexadécimal est stocké
  (`tenant_invitations.token_hash`). Le jeton brut n'est jamais écrit en base,
  ni journalisé, ni inclus dans l'audit ; l'API le renvoie une seule fois au
  créateur de l'invitation.
- **Expiration** : 72 h par défaut, bornée 1–720 h ; l'acceptation d'une
  invitation expirée la passe au statut `expired`.
- **Non-énumération** :
  - création : le refus d'un appelant non membre actif (`403 FORBIDDEN`) est
    identique pour un e-mail existant ou inconnu ; la réponse `201` a la même
    forme pour un compte existant ou non (aucune trace du `user_id` existant) ;
  - acceptation : seul le détenteur du jeton (transmis à l'adresse invitée)
    obtient un résultat ; l'invitation invalide renvoie toujours le même `404`
    générique ;
  - les métadonnées d'audit masquent l'e-mail (`a***@domaine`).
- **Isolation** : le jeton d'un autre tenant ou un jeton altéré (préfixe d'un
  tenant valide + secret inconnu) renvoie `404 INVITATION_INVALID` sans exposer
  le tenant ni l'e-mail d'origine ; le contexte RLS du tenant préfixé empêche
  toute lecture hors tenant.

### 5.1 Jetons de vérification d'e-mail (US-02-03)

- **Format** : 64 caractères hexadécimaux issus de deux UUIDv4
  (`generate_email_verification_token`, `backend/crates/iam/src/email_verification.rs`)
  — ≈ 244 bits d'entropie, sans préfixe de tenant (la vérification d'e-mail est
  propre au compte global).
- **Au repos** : seul `SHA-256(jeton)` est stocké (`email_verifications.token_hash`) ;
  le jeton brut n'apparaît que dans l'e-mail, jamais en base, dans les logs ni
  dans l'audit.
- **Usage unique** : consommé par `iam_consommer_verification_email` (mise à
  jour atomique sous verrou `FOR UPDATE`), y compris lorsque le jeton est échu
  ou invalide ; toute relecture renvoie `404` générique.
- **Expiration** : 24 h (`EMAIL_VERIFICATION_EXPIRATION_HOURS`) → `410` sans
  modification de `email_verified_at`.
- **Invalidation** : un renvoi remplace tout jeton non consommé antérieur, sauf
  dans les deux minutes qui suivent un envoi, où le premier lien reste le bon ;
  un compte non `active` ne peut ni recevoir ni consommer de jeton
  (`iam_preparer_verification_email` renvoie `false`,
  `iam_consommer_verification_email` renvoie `invalide`).
- **Non-énumération** : la demande de renvoi renvoie toujours `202` avec le
  même message, après le même délai, que le compte existe, soit vérifié,
  désactivé ou inconnu ; les métadonnées d'audit masquent l'e-mail
  (`a***@domaine`).
- **Invitation** : ouvrir le lien d'une invitation vérifie aussi l'adresse
  (§ 4.2) ; les liens de vérification en cours sont alors consommés.

### 5.2 Limitation des tentatives de connexion (US-02-02)

- **Clé** : `login_throttle_key(email)` = SHA-256 hexadécimal de
  `"login:" + e-mail normalisé` (`backend/crates/iam/src/login.rs`) ; la clé
  est identique pour une adresse existante ou inconnue (même coût, même
  comportement), et l'adresse en clair n'est pas stockée.
- **Barème progressif** (calculé en base par `iam_enregistrer_echec_connexion`,
  horloge serveur) :

  | Échec consécutif | Réponse | Verrou (`Retry-After`) |
  |---|---|---|
  | 1 à 4 | `401 INVALID_CREDENTIALS` | aucun |
  | 5 | `429 TOO_MANY_ATTEMPTS` | 5 s |
  | 6 | `429 TOO_MANY_ATTEMPTS` | 10 s |
  | 7 | `429 TOO_MANY_ATTEMPTS` | 20 s |
  | … | `429 TOO_MANY_ATTEMPTS` | doublement, plafonné à **300 s** |

  Pendant un verrou, toute tentative (même avec le bon mot de passe) reçoit
  `429` + `Retry-After` sans vérifier le mot de passe ; le compteur
  `failed_attempts` plafonne à 1 000.
- **Remise à zéro** : un succès supprime la ligne (`iam_reinitialiser_throttle_connexion`) ;
  une heure sans échec réinitialise le compteur au prochain échec.
- **Choix de conception** : l'état de limitation vit dans PostgreSQL
  (`login_throttles`) et non dans un cache — suffisant pour un premier lot et
  partagé entre instances API ; un limiteur distribué (Redis, limitation par
  IP en plus de l'e-mail) relève d'**US-04-05**. Les tentatives pour une
  adresse inconnue sont comptées de la même façon (pas d'oracle de limitation)
  et ne produisent pas de ligne d'audit (aucun tenant à cibler) mais un
  événement structuré `tracing::warn!` `iam_login_failed_sans_tenant` sans
  e-mail ni mot de passe.

### 5.3 Jetons de session et de sélection (US-02-04, US-02-05)

- **Jeton d'accès** : JWT **HS256** signé avec `AUTH_JWT_SECRET` (variable
  d'environnement uniquement, ≥ 32 caractères après `trim`, refus au démarrage
  si absent ou trop court — jamais dans le dépôt ni dans les journaux).
  Champs : `typ: "access"`, `sub` (utilisateur), `sid` (session), `tenant_id`,
  `ver` (version de la session, 1 à la création), `jti`, `iat`, `exp`.
  Durée de vie **15 min** (`ACCESS_TOKEN_TTL_SECONDS = 900`),
  `backend/crates/iam/src/session.rs`.
- **Vérification de session** : chaque requête authentifiée vérifie signature,
  type et expiration du JWT puis appelle `iam_session_valide(sid, sub,
  tenant_id, ver)` : session `active`, version inchangée, non expirée, compte
  `active`, établissement `active` et **appartenance `active`** à cet
  instant. Le tenant ne vient jamais uniquement du jeton : une révocation ou
  désactivation est opposée immédiatement (FR-AUTH-008). Toute anomalie renvoie
  `401 SESSION_INVALID` sans détail.
- **Ticket de sélection** : JWT HS256 même secret, `typ: "tenant_selection"`,
  `sub`, `cred`, `jti`, `iat`, `exp`, durée **5 min**
  (`SELECTION_TICKET_TTL_SECONDS = 300`). Émis seulement à la connexion quand
  l'utilisateur a plusieurs appartenances actives ; il ne donne accès à aucune
  ressource et n'est échangé que par `POST /api/v1/auth/select-tenant`, avec
  **re-vérification d'appartenance** en base. Les deux types de jetons ne sont
  pas interchangeables. Non stocké en base ; **réutilisable pendant sa durée
  de vie** (limitation, § 10).
- **Tickets et mot de passe** : le ticket de sélection et les deux tickets du
  second facteur (§ 5.6) portent dans `cred` une empreinte courte du mot de
  passe haché qui les a obtenus (`iam::empreinte_mot_de_passe`, SHA-256 tronqué
  à 16 caractères ; le haché n'y figure jamais). À l'usage, l'API la compare à
  celle du compte (`iam_empreinte_mot_de_passe`, migration 0054) : un ticket ne
  vaut plus rien dès que le mot de passe a changé, par réinitialisation ou à la
  première preuve de l'adresse, et reçoit la réponse d'un ticket échu. Choisir de
  nouveau le même mot de passe compte comme un changement.
- **Jeton de rafraîchissement** : opaque, 64 caractères hexadécimaux aléatoires
  (256 bits, `generate_refresh_token`), seule l'empreinte `SHA-256` est stockée
  (`sessions.refresh_token_hash`, contrainte `UNIQUE` et format hex 64),
  expiration **30 jours** (`REFRESH_TOKEN_TTL_SECONDS = 2592000`), échéance
  absolue non prolongée par la rotation. Émis et déposé dans le cookie
  HttpOnly du BFF (§ 8.4). **Rotation à chaque usage** (`POST /api/v1/auth/refresh`,
  § 4.10) : chaque rafraîchissement réussi remplace le hash courant par celui
  du nouveau jeton et archive l'ancien hash dans `session_refresh_history`
  (sans incrémenter la `version` de session : les jetons d'accès déjà émis
  restent valides au plus 15 min). **Détection de réutilisation** : un jeton
  déjà consommé (présent dans l'historique) révoque toute la famille — la
  session passe à `revoked` (`revoked_reason = 'refresh_token_reuse'`,
  `version + 1`), ce qui invalide immédiatement les jetons d'accès associés ;
  les autres sessions de l'utilisateur restent actives. **Révocation
  immédiate** : une session révoquée (déconnexion, bascule, réutilisation) ou
  un compte désactivé, une appartenance ou un établissement inactif entraînent
  `401 SESSION_INVALID` au rafraîchissement comme à chaque requête protégée ;
  aucun jeton n'est émis dans ces cas.
- **Côté navigateur** : les deux jetons ne sont **jamais** exposés au
  JavaScript applicatif — le BFF les place dans des cookies `HttpOnly`,
  `SameSite=Lax`, `Secure` en production (`NODE_ENV === "production"`), et
  retire les jetons du corps JSON (§ 8.4). Aucun jeton n'est journalisé.

### 5.4 Appareils et agents (US-02-06)

- **Capture** : à la création d'une session (connexion mono-appartenance,
  `select-tenant`, `switch-tenant`), l'API enregistre l'adresse du visiteur
  (`RequestContext::ip`, [`garde-fous-reseau.md`](garde-fous-reseau.md) § 2.5) et
  l'agent (`agent_depuis_entetes`, `backend/crates/socle/src/session.rs`). Une
  valeur invalide ou absente est ignorée (`NULL`).
- **Normalisation de l'agent** (`normaliser_agent`) : caractères de contrôle
  remplacés par un espace, espaces compactés, borné à 512 caractères
  (`LONGUEUR_MAX_AGENT`, même borne que la contrainte
  `sessions_user_agent_longueur_check`), `NULL` si vide.
- **Libellé lisible** (`libelle_appareil`) : `Navigateur · Système` (ex.
  « Chrome · Windows », « Safari · iOS », « Firefox · Linux ») déduit de
  l'agent ; « Appareil inconnu » sans agent ; « Client HTTP » pour `curl`,
  Python ou OkHttp. C'est une heuristique d'affichage, pas une identification
  certaine — l'agent brut reste visible dans l'écran.
- **Stockage** : `sessions.ip_address` (`inet`, `host()` à la lecture) et
  `sessions.user_agent` ; l'IP et le libellé d'appareil sont aussi ajoutés
  aux métadonnées de l'audit `iam.session_created` (§ 7). Aucune de ces
  valeurs n'est journalisée en clair dans les logs techniques.

### 5.5 Jetons de réinitialisation de mot de passe (US-02-07)

- **Format** : 64 caractères hexadécimaux issus de deux UUIDv4
  (`generate_password_reset_token`, `backend/crates/iam/src/password_reset.rs`)
  — ≈ 244 bits d'entropie, sans préfixe de tenant (compte global).
- **Au repos** : seul `SHA-256(jeton)` est stocké
  (`password_reset_tokens.token_hash`) ; le jeton brut n'apparaît que dans
  l'e-mail, jamais en base, dans les logs ni dans l'audit.
- **Usage unique** : consommé par `iam_consommer_reinitialisation_mot_de_passe`
  (verrou `FOR UPDATE`, mise à jour atomique) ; un rejeu renvoie `404`
  générique.
- **Expiration** : 60 minutes (`PASSWORD_RESET_EXPIRATION_MINUTES`) → `410`
  sans modification du mot de passe.
- **Invalidation** : une nouvelle demande remplace tout jeton non consommé
  antérieur, sauf dans les deux minutes qui suivent un envoi, où le premier lien
  reste le bon ; une réinitialisation réussie invalide les autres jetons du
  compte ; un compte non `active` ne peut ni recevoir ni consommer de jeton.
- **Non-énumération** : la demande renvoie toujours `202` avec le même message,
  après le même délai, que le compte existe, soit désactivé ou inconnu ; les
  métadonnées d'audit masquent l'e-mail (`a***@domaine`).
- **Révocation des sessions** : toutes les sessions actives de l'utilisateur
  (tous établissements confondus) sont révoquées avec
  `revoked_reason = 'password_reset'` et auditées dans leur tenant respectif.
  Les tickets d'une connexion commencée avec l'ancien mot de passe ne valent plus
  rien (§ 5.3).

### 5.6 MFA TOTP, codes de secours et step-up (US-02-08)

- **TOTP** (`backend/crates/iam/src/mfa.rs`, RFC 6238) : HMAC-SHA1, période
  30 s (`MFA_TOTP_PERIOD_SECONDS`), 6 chiffres (`MFA_TOTP_DIGITS`), fenêtre de
  tolérance ±1 pas (`MFA_TOTP_WINDOW`, horloge serveur), secret aléatoire de
  20 octets (160 bits, `MFA_TOTP_SECRET_BYTES`) encodé en base32. L'URI
  `otpauth://totp/{issuer}:{account}?secret=…&issuer=…&algorithm=SHA1&digits=6&period=30`
  (`construire_uri_otpauth`, émetteur `Saas Etablissement RDC`, compte = e-mail
  percent-encodé) sert au QR code (produit côté client par
  `qrcode-generator`) et à la clé manuelle. La comparaison est à temps
  constant (`egalite_constante`).
- **Anti-rejeu** : un code TOTP accepté enregistre son pas de 30 s dans
  `mfa_credentials.last_used_step` via `iam_consommer_step_mfa` — un rejeu du
  même code (ou d'un pas antérieur) est refusé (`reason: "replay"`), pour la
  connexion comme pour le step-up.
- **Secret au repos** : chiffré AES-256-GCM (`ring`, nonce aléatoire 96 bits,
  format `v1:<nonce_hex>:<chiffré+tag_hex>`) par `chiffrer_secret` ; la clé
  32 octets est dérivée par `deriver_cle_mfa` = SHA-256 à domaine séparé
  (`"saas-etablissement:mfa-encryption:v1:"` + valeur de
  `AUTH_MFA_ENCRYPTION_KEY`, ≥ 32 caractères). Le secret TOTP en clair
  n'apparaît qu'une fois dans la réponse `enroll` (§ 4.18) ; ni le secret, ni
  les codes TOTP, ni les codes de secours ne sont journalisés. Sans
  `AUTH_MFA_ENCRYPTION_KEY`, les endpoints MFA répondent `503 MFA_UNAVAILABLE`
  (`iam_mfa_key_missing`) ; la connexion sans MFA reste possible.
- **Codes de secours** : 10 codes (`MFA_RECOVERY_CODE_COUNT`) de 6 octets
  aléatoires encodés base32 (`XXXXX-XXXXX`, `MFA_RECOVERY_CODE_LENGTH` = 10) ;
  normalisation tolérante (minuscules, tirets et espaces ignorés —
  `normaliser_code_secours`), hachage SHA-256 (`hacher_code_secours`), seul le
  hash est stocké (`mfa_recovery_codes.code_hash`) ; consommation atomique à
  usage unique (`iam_consommer_code_secours`). Renvoyés en clair **une seule
  fois** à la confirmation de l'enrôlement (§ 4.19) ; seul leur nombre restant
  est consultable (§ 4.17).
- **Tickets MFA et défis** : `mfa_ticket` = JWT HS256 `typ: mfa_challenge`
  (`sub`, `cred`, `jti`, `iat`, `exp`, 5 min — `MFA_CHALLENGE_TTL_SECONDS`) ; un défi
  `mfa_challenges` (hash SHA-256 du ticket complet, `expires_at`, usage
  unique) est créé par `iam_creer_defi_mfa` à la connexion et consommé par
  `iam_consommer_defi_mfa` à la vérification ; `iam_defi_mfa_valide` exige
  ticket non consommé, non échu et compte `active`. Un ticket rejoué, d'un
  autre utilisateur ou obtenu avec un mot de passe changé depuis (§ 5.3) →
  `401 MFA_TICKET_INVALID`.
- **Ticket d'enrôlement** : JWT HS256 `typ: mfa_enrollment` (`sub`, `cred`, `jti`,
  `iat`, `exp`, 10 min — `MFA_ENROLLMENT_TTL_SECONDS`), **sans** ligne en
  base, délivré à la connexion d'un rôle sensible sans MFA actif ; il
  n'ouvre que `enroll`/`confirm` (§ 4.18–4.19) et ne peut pas être utilisé
  comme ticket de sélection ni comme jeton d'accès (types distincts). Même règle
  du mot de passe (§ 5.3).
- **Jeton de step-up** : JWT HS256 `typ: step_up` (`sub`, `sid`, `tenant_id`,
  `jti`, `iat`, `exp`, 5 min — `STEP_UP_TTL_SECONDS`) émis par § 4.21 et
  validé par `valider_jeton_step_up` (en-tête `X-Step-Up-Token`) avec liaison
  exacte à l'utilisateur, la session et l'établissement de la requête ; toute
  autre combinaison ou expiration → `401 STEP_UP_REQUIRED`. Le jeton ne
  survit pas à la révocation de la session : l'endpoint sensible vérifie la
  session (`iam_session_valide`) avant le jeton de step-up. Un code (à six
  chiffres ou de secours) ne l'obtient qu'après une connexion qui l'a demandé
  (§ 2.8) ; le mot de passe, toujours.
- **Limitation** : clé `hash_token("mfa:{user_id}")` (SHA-256, sans e-mail ni
  code), partagée entre `confirm`, `verify` et `step-up`, même barème
  progressif que la connexion (§ 5.2) ; un échec MFA ou step-up alimente le
  même verrou (`429 TOO_MANY_ATTEMPTS` + `Retry-After`).

## 6. Politique de mot de passe

- 12 à 128 caractères (comptage Unicode), au moins une lettre et au moins un
  chiffre (`backend/crates/iam/src/password.rs`). La validation renvoie
  **toutes** les violations, en français.
- Hachage **Argon2id** via `Argon2::default().hash_password(...)` (crate
  `argon2` 0.6 : sel aléatoire par getrandom, paramètres par défaut
  m = 19 456 Kio, t = 2, p = 1, sortie 32 octets — recommandation OWASP, à
  recalibrer avec le matériel cible lors de la mise en production). Le hachage
  PHC (`$argon2id$…`) est seul stocké dans `users.password_hash`.
- L'activation d'un **compte existant** ne modifie jamais le hash existant :
  vérifié par test (le mot de passe fourni à l'acceptation est ignoré et le
  hash reste identique).
- À la **connexion**, la vérification passe par
  `verify_password_or_dummy` (`backend/crates/iam/src/password.rs`) : un hash
  absent ou mal formé déclenche la vérification d'un hachage factice
  Argon2id (`HACHAGE_FACTICE`, `LazyLock`) et renvoie `false`, pour que le
  temps de réponse d'une adresse inconnue reste comparable à celui d'une
  adresse connue.
- Le frontend applique un miroir exact des règles
  (`web/src/lib/password-policy.ts`, mêmes messages français) pour un retour
  immédiat ; la validation serveur reste l'autorité.

## 7. Journal d'audit (US-02-01, US-02-02, US-02-03, US-02-04, US-02-05, US-02-06, US-02-07, US-02-08, US-03-05, US-03-06, US-03-07, US-18-01, US-18-02)

Depuis **US-18-01**, toutes les entrées passent par le writer central
`journal_audit::ecrire_evenement` : elles portent en plus `before_data` et
`after_data` pour les changements d'état (attribution/retrait de rôle, rôle
personnalisé, transition de membre, invitation, niveaux d'enseignement),
`ip_address` et `device` issus du `RequestContext`, et un masquage récursif
des données sensibles avant insertion. Depuis **US-18-02**, chaque code
d'action est déclaré dans la matrice `audit_matrice::ACTIONS_AUDIT`
(`backend/crates/socle/src/audit_matrice.rs`) et référencé par une constante
`ACTION_*` dans le code d'écriture ; `ecrire_evenement` refuse toute action
non répertoriée, et les tests `audit_matrice::tests` échouent en CI si une
action du code n'est pas déclarée, documentée ou couverte par un test. Voir
[`docs/security/journal-audit.md`](../security/journal-audit.md) pour le
tableau complet avant/après et
[`docs/security/matrice-audit-actions-sensibles.md`](../security/matrice-audit-actions-sensibles.md)
pour la matrice des actions sensibles, les catégories futures et les limites.

| Action | Acteur | Ressource | Métadonnées |
|---|---|---|---|
| `iam.invitation_created` | appelant (inviteur) | `tenant_invitation` (id) | `email_masked`, `role_code`, `expires_at` (+ `request_id` de la requête) |
| `iam.invitation_accepted` | utilisateur activé | `tenant_invitation` (id) | `user_id`, `membership_id`, `role_code`, `account_created`, `password_set`, `sessions_revoked`, `mfa_removed`, `role_assigned`, `role_assignment_id` (US-03-06), `is_initial_admin` (+ `request_id`) |
| `iam.login_succeeded` (US-02-02, US-02-08) | utilisateur connecté | `user` (user_id) | `user_id`, `membership_id`, `email_masked`, `method: "password"`, `mfa` = `totp` \| `recovery_code` si la connexion a conclu un MFA (absent sinon) (+ `request_id`) — une ligne par **établissement actif** accessible ; écrite par `finaliser_connexion` après la vérification MFA ou la confirmation d'enrôlement |
| `iam.login_failed` (US-02-02) | utilisateur visé (si compte existant) | `user` (user_id) | `user_id`, `email_masked`, `reason` = `invalid_credentials`, `account_disabled`, `tenant_inactive`, `no_active_membership` ou `rate_limited` (+ `request_id`) |
| `iam.email_verification_sent` (US-02-03) | utilisateur visé | `user` (user_id) | `user_id`, `email_masked`, `reason: "resend"` (+ `request_id`) — une ligne par **établissement actif** de l'utilisateur |
| `iam.email_verified` (US-02-03) | utilisateur vérifié | `user` (user_id) | `user_id`, `email_masked`, `method` = `token` \| `invitation` (avec, pour une invitation, `sessions_revoked` et `mfa_removed`) (+ `request_id`) — une ligne par **établissement actif** de l'utilisateur |
| `iam.password_reset_requested` (US-02-07) | utilisateur visé | `user` (user_id) | `user_id`, `email_masked`, `reason: "forgot_password"` (+ `request_id`) — une ligne par **établissement actif** de l'utilisateur |
| `iam.password_reset_completed` (US-02-07) | utilisateur | `user` (user_id) | `user_id`, `email_masked`, `method: "token"`, `sessions_revoked` (nombre de sessions révoquées) (+ `request_id`) — une ligne par **établissement actif** de l'utilisateur |
| `iam.session_created` (US-02-04, US-02-06, US-02-08) | utilisateur authentifié | `user` (user_id) | `user_id`, `membership_id`, `session_id`, `method` = `password` \| `tenant_selection` \| `tenant_switch`, `selection_ticket_jti` (sélection) ou `previous_tenant_id` + `previous_session_id` (bascule), `mfa` = `totp` \| `recovery_code` si la connexion a passé un MFA (absent sinon), `ip_address`, `device` (libellé lisible) (+ `request_id`) — écrite dans le **tenant nouvellement ouvert** |
| `iam.session_revoked` (US-02-04, US-02-05, US-02-06, US-02-07) | utilisateur | `user` (user_id) | `user_id`, `session_id`, `membership_id`, `reason` = `logout`, `tenant_switch`, `refresh_token_reuse`, `password_reset`, `user_revoked` (révocation ciblée) ou `user_revoked_others` (toutes les autres) ; pour les révocations depuis `/compte/sessions` : `via: "account_sessions"` et `current_session_id` ; pour la réinitialisation de mot de passe : `via: "password_reset"` ; (+ `request_id`) — écrite dans le tenant de la **session révoquée** ; un échec d'audit est journalisé `iam_session_revocation_audit_failed` (`tracing::error!`) sans annuler la révocation ; pour `refresh_token_reuse`, aucun doublon n'est écrit si la famille était déjà révoquée (réutilisation répétée ou jeton inconnu) |
| `iam.tenant_switch_refused` (US-02-04) | utilisateur | `user` (user_id) | `user_id`, `session_id`, `target_tenant_id`, `reason: "tenant_not_authorized"` (+ `request_id`) — écrite dans le tenant **courant**, la session restant active |
| `iam.mfa_enrollment_started` (US-02-08) | utilisateur (session ou ticket d'enrôlement) | `user` (user_id) | `user_id`, `email_masked`, `context` = `session` \| `login` (+ `request_id`) — une ligne par établissement actif ; un échec est journalisé `iam_mfa_enrollment_audit_failed` sans bloquer |
| `iam.mfa_enabled` (US-02-08) | utilisateur | `user` (user_id) | `user_id`, `email_masked`, `method: "totp"`, `recovery_codes_generated: 10`, `context` = `session` \| `login` (+ `request_id`) — une ligne par établissement actif ; un échec est journalisé `iam_mfa_enabled_audit_failed` et les codes de secours sont tout de même renvoyés |
| `iam.mfa_verified` (US-02-08) | utilisateur vérifié | `user` (user_id) | `user_id`, `email_masked`, `method` = `totp` \| `recovery_code`, `context: "login"` (+ `request_id`) — une ligne par établissement actif ; un échec d'audit renvoie `500` sans ouvrir de session ; jamais de code, de ticket ni de secret |
| `iam.mfa_failed` (US-02-08) | utilisateur visé | `user` (user_id) | `user_id`, `email_masked`, `method` = `totp` \| `recovery_code` \| `password`, `context` = `login` \| `session` \| `enrollment`, `reason` = `invalid_code` \| `replay` \| `rate_limited` (+ `request_id`) — une ligne par établissement actif |
| `iam.step_up_granted` (US-02-08) | utilisateur | `user` (user_id) | `user_id`, `session_id`, `method` = `password` \| `totp` \| `recovery_code`, `action` (libellé optionnel, ex. `factures.annuler`) (+ `request_id`) — écrite dans le **tenant de la session** ; jamais de mot de passe, de code ni de jeton |
| `iam.step_up_failed` (US-02-08) | utilisateur | `user` (user_id) | `user_id`, `session_id`, `method`, `action`, `reason` = `invalid_password` \| `invalid_code` \| `replay` \| `mfa_not_enabled` \| `rate_limited` (+ `request_id`) — écrite dans le **tenant de la session** |

Aucun mot de passe, jeton brut, hachage de jeton ou e-mail complet n'est écrit
dans `metadata`. La journalisation est dans la même transaction que l'action
métier pour les actions tenantées ; les événements de vérification d'e-mail
et de réinitialisation de mot de passe sont émis **hors transaction** (après
le commit de l'acceptation, de la consommation ou de la réinitialisation,
aucun appel externe dans une transaction — architecture § 4.3) et un
utilisateur sans établissement actif n'écrit qu'un journal structuré
(`iam_audit_sans_tenant`, `tracing::warn!`). Les événements
`pending → revoked` (remplacement) et `pending → expired` sont des transitions
d'état de l'invitation non auditées séparément à ce stade (l'acceptation et la
création le sont) ; la matrice **US-18-02** recense les actions instrumentées
et les catégories futures (notes, paiements, remboursements, salaires,
publications).

Précisions US-02-02 :

- `audit_events.tenant_id` étant non nul et sous RLS, un échec de connexion
  est audité dans **chaque** tenant où l'utilisateur détient une appartenance
  `active` (le tenant de l'appartenance suspendue d'un utilisateur par ailleurs
  actif ne reçoit pas de ligne) ; une tentative sur une adresse **inconnue** ou
  un compte sans appartenance active n'a aucun tenant cible : elle n'écrit pas
  dans `audit_events` et n'émet qu'un événement de journal structuré
  `iam_login_failed_sans_tenant` (`tracing::warn!`, sans PII). Un journal
  d'audit plateforme reste à prévoir.
- L'échec est journalisé avant la réponse ; pour le verrou (`rate_limited`),
  l'audit est écrit sans modifier le compteur.
- Un succès est audité dans chaque établissement **actif** de l'utilisateur
  (le tenant suspendu filtré n'est pas audité) et réinitialise le compteur de
  limitation.

Précisions US-03-02 et US-03-03 (rôles personnalisés, écrits dans la même
transaction que l'action, dans le tenant de la session, ressource
`custom_role`) :

| Action | Acteur | Métadonnées |
|---|---|---|
| `iam.role_created` (US-03-02, US-03-03) | utilisateur de la session | `code`, `name`, `permissions`, `permission_count`, `scopes`, `scope_count` |
| `iam.role_updated` (US-03-02, US-03-03) | utilisateur de la session | `code`, `name`, `permissions`, `permission_count`, `permissions_added`, `permissions_removed`, `scopes`, `scopes_added`, `scopes_removed`, `scope_count` |
| `iam.role_scope_updated` (US-03-03) | utilisateur de la session | `code`, `name`, `previous_scopes`, `scopes`, `scopes_added`, `scopes_removed`, `scope_count` — uniquement lorsque l'ensemble des cibles de portée change |
| `iam.role_activated` / `iam.role_deactivated` (US-03-02) | utilisateur de la session | `code`, `name`, `scopes`, `scope_count` |
| `iam.role_deleted` (US-03-02) | utilisateur de la session | `code`, `name`, `was_used`, `used_count`, `scopes`, `scope_count` |
| `iam.privilege_escalation_refused` (US-03-04) | utilisateur de la session | `code`, `name`, `permissions`, `permissions_not_held`, `scopes`, `scope_exceeded` — `resource_id` nul en création, identifiant du rôle en modification ; écrit et commité même si l'opération est refusée (`403 PRIVILEGE_ESCALATION`) ; sur la création d'invitation (US-03-06), ressource `tenant_invitation` avec `resource_id` nul et métadonnées `email_masked`, `role_code`, `role_name`, `permissions_not_held`, `scope_exceeded` |

Les portées sont auditées sous forme de liste `[{ "type", "id" }]` (triée,
`id` nul ou UUID) : aucune donnée sensible, uniquement des types et
identifiants techniques.

Précisions US-03-05 (cycle de vie des membres, écrits dans la même transaction
que l'action, dans le tenant de la session, ressource
`tenant_membership`, `resource_id` = identifiant de l'appartenance) :

| Action | Acteur | Métadonnées |
|---|---|---|
| `iam.user_deactivated` | utilisateur de la session | `user_id`, `email_masked`, `sessions_revoked`, `self` (l'acteur désactive son propre compte), `previous_status` |
| `iam.user_archived` | utilisateur de la session | `user_id`, `email_masked`, `sessions_revoked`, `self`, `previous_status` |
| `iam.user_sessions_revoked` (révocation depuis `POST /api/v1/users/{user_id}/sessions/revoke`) | utilisateur de la session | `user_id`, `email_masked`, `sessions_revoked`, `self` — écrit même lorsque `sessions_revoked` vaut `0` |

Aucune ligne d'audit n'est supprimée par l'archivage logique : l'historique du
membre et son audit restent consultables dans le tenant.

Précisions US-03-06 (attributions de rôles, écrites dans la même transaction
que l'action, dans le tenant de la session, ressource `tenant_membership`,
`resource_id` = appartenance cible) :

| Action | Acteur | Métadonnées |
|---|---|---|
| `iam.role_assigned` | utilisateur de la session | `assignment_id`, `user_id`, `email_masked`, `role_kind`, `role_code`, `role_name`, `custom_role_id`, `scope`, `scopes`, `assigned_by`, `self` |
| `iam.role_removed` | utilisateur de la session | `assignment_id`, `user_id`, `email_masked`, `role_kind`, `role_code`, `role_name`, `custom_role_id`, `permissions`, `scope`, `scopes`, `assigned_by`, `assigned_at`, `removed_by`, `self` |
| `iam.privilege_escalation_refused` (attribution) | utilisateur de la session | `user_id`, `email_masked`, `role_kind`, `role_code`, `role_name`, `custom_role_id`, `permissions`, `permissions_not_held`, `scopes`, `scope_exceeded`, `operation` = `assign` \| `remove` — écrit et commité alors que l'attribution ou le retrait est refusé (`403 PRIVILEGE_ESCALATION`) |

Les niveaux d'enseignement activés (`PUT /api/v1/tenant/education-levels`)
émettent `tenant.education_levels_updated` (ressource `tenant`, `resource_id` =
établissement, métadonnées `previous_levels`, `levels`), uniquement lorsque
l'ensemble change réellement.

Précisions US-03-07 (consultation et export du journal d'audit) :

| Action | Acteur | Ressource | Métadonnées |
|---|---|---|---|
| `audit.exported` | utilisateur de la session (permission `audit.read`) | `audit_journal` (`resource_id` nul) | `format: "csv"`, `rows` (nombre de lignes exportées), `filters: { action, result, actor_user_id, resource_type, resource_id, target_user_id, from, to }` (valeurs nulles pour les filtres absents) |

- L'export est écrit dans la **même transaction** que la lecture ; le CSV ne
  contient aucune donnée que l'appelant ne peut déjà lire avec `audit.read`, et
  `audit.exported` n'écrit ni le contenu exporté ni de filtre sensible.
- La consultation (`GET /api/v1/audit/events`) n'écrit pas de ligne d'audit
  (consultation en lecture seule, FR-AUD-002) ; seules les tentatives refusées
  par la permission restent sans trace (le `403 FORBIDDEN` standard).
- `audit_events` reste **append-only** : aucun endpoint de modification ou de
  suppression, `GRANT SELECT, INSERT` uniquement pour `app_rw` (migration
  0004, testé en isolation croisée).

## 8. Frontend web

### 8.1 Activation (UX-AUTH-07 — `/activation`)

- **Route** : `web/src/app/(auth)/activation/page.tsx` (composant serveur fin,
  titre `Activer votre invitation`, contenu dynamique sous `<Suspense>`).
  Jeton lu depuis `?token=…` (`web/src/features/auth/invitation-token.ts`),
  jamais stocké ni journalisé. Jeton absent → état vide « Lien d'activation
  incomplet ».
- **Formulaire client** : `web/src/features/auth/activation-form.tsx` —
  `FormField` (libellé, aide = règles, erreur liée), bascule
  « Afficher / Masquer le mot de passe », indicateur de force indicatif
  (`Faible`, `Moyenne`, `Forte`), `FormErrorSummary` focusable, bouton avec
  état de chargement « Activation en cours… » (aucune double soumission),
  `ErrorState` avec « Réessayer » et référence copiable en cas de panne.
  Styles : tokens uniquement (`globals.css`), cible tactile ≥ 44 px, focus
  visible.
- **Appels** : `web/src/lib/api/iam.ts` (`accepterInvitation`) appelle le relais
  same-origin `POST /api/invitations/accept`
  (`web/src/app/api/invitations/accept/route.ts`), qui transmet uniquement
  `{ token, password }` à l'API interne `POST /api/v1/invitations/accept`
  (`API_URL`, défaut `http://127.0.0.1:8081`), sans journaliser le corps, avec
  `Cache-Control: no-store`. Le BFF refuse corps non JSON (`400`), corps
  > 8 Kio (`413`), API injoignable (`503`, `SERVICE_UNAVAILABLE`) et réponse
  non JSON (`502`).
- **Messages** (jamais de message serveur brut à l'écran) :

| Situation | Message affiché |
|---|---|
| `password_set: true` | « Votre compte est activé. » — peut se connecter avec son e-mail et le mot de passe défini |
| `password_set: false` | « Votre accès à cet établissement est activé. » — compte existant conservé, mot de passe inchangé : celui qui vient d'être saisi n'est pas retenu |
| `INVITATION_INVALID` (404) | « Cette invitation n'est pas valide. » — demander une nouvelle invitation |
| `PASSWORD_POLICY_VIOLATION` (422) | violations listées dans le résumé et sous le champ ; formulaire conservé |
| `VALIDATION_ERROR` (422) | erreur de saisie sur le champ mot de passe |
| `ACCOUNT_DISABLED` (403) | « Ce compte est désactivé. » — contacter l'établissement |
| `TENANT_INACTIVE` (403) | « Cet établissement n'est pas actif. » — contacter l'établissement |
| `MEMBERSHIP_ALREADY_ACTIVE` (409) | « Vous êtes déjà membre actif de cet établissement. » |
| réseau / 5xx / code inconnu | « L'action n'a pas pu aboutir. » + « Réessayer » + référence `request_id` si fournie |

### 8.2 Connexion (UX-AUTH-01 — `/connexion`, US-02-02)

- **Route** : `web/src/app/(auth)/connexion/page.tsx` (composant serveur fin,
  carte centrée, une seule colonne sur mobile, titre `Bienvenue`, mention
  « Accès parent : demandez votre invitation à l'école. »). Le lien
  « Mot de passe oublié ? » mène au parcours de réinitialisation
  (US-02-07, UX-AUTH-05 — § 8.8).
- **Formulaire client** : `web/src/features/auth/login-form.tsx` — champs
  adresse e-mail (`type="email"`, `autoComplete="email"`) et mot de passe
  (`autoComplete="current-password"`, bascule « Afficher / Masquer le mot de
  passe », lien « Mot de passe oublié ? » vers `/mot-de-passe-oublie`),
  validation client miroir de `normalize_email`
  (`web/src/lib/email.ts`), `FormErrorSummary` focusable, bouton « Se connecter »
  avec état de chargement « Connexion en cours… » (aucune double soumission),
  `ErrorState` avec « Réessayer » et référence copiable en cas de panne.
  Styles : tokens uniquement (`globals.css`), focus visible.
- **Appels** : `web/src/lib/api/auth.ts` (`connecter`) appelle le relais
  same-origin `POST /api/auth/login` (`web/src/app/api/auth/login/route.ts`),
  qui transmet uniquement `{ email, password }` à l'API interne
  `POST /api/v1/auth/login` (`API_URL`, défaut `http://127.0.0.1:8081`), sans
  journaliser le corps, avec `Cache-Control: no-store` ; il relaie le statut,
  le corps JSON et l'en-tête `Retry-After`, et refuse corps non JSON (`400`),
  corps > 8 Kio (`413`), API injoignable (`503 SERVICE_UNAVAILABLE`), réponse
  non JSON (`502`). Depuis US-02-04, le BFF (`traiterReponseAuthentification`,
  `web/src/lib/auth/bff-session.ts`) retire les jetons du corps JSON :
  - réponse **multi-appartenances** (`selection_required: true`) : le ticket
    de sélection court est renvoyé au navigateur, enregistré en
    `sessionStorage` (`saas.selection`, avec `expire_le`) puis navigation vers
    `/connexion/etablissement` ; aucun cookie de session n'est posé ;
  - réponse **session ouverte** (`selection_required: false`) : `saas_access`
    (`Path=/`, `HttpOnly`, `SameSite=Lax`, `Secure` en production,
    `Max-Age = expires_in`) et `saas_refresh` (`Path=/api/auth`, mêmes
    attributs, `Max-Age = refresh_expires_in`) sont posés en `Set-Cookie`, le
    corps JSON est limité à `{ selection_required: false, user_id, email,
    tenant, memberships }`, puis navigation vers `/espace` ;
  - réponse **MFA requis** (`mfa_required: true`, US-02-08) : le ticket de
    défi court (5 min) est renvoyé au navigateur, enregistré en
    `sessionStorage` (`saas.mfa.challenge`, avec `expire_le`) puis navigation
    vers `/connexion/mfa` (§ 8.9) ; aucun cookie de session n'est posé ;
  - réponse **enrôlement MFA obligatoire** (`mfa_enrollment_required: true`,
    rôle sensible) : le ticket d'enrôlement court (10 min) est enregistré en
    `sessionStorage` (`saas.mfa.enrollment`, avec `expire_le`) puis navigation
    vers `/mfa/configuration` (§ 8.10) ; aucun cookie de session n'est posé.
- **Purge des caches locaux** : avant chaque navigation pleine page (connexion,
  choix, bascule, déconnexion), `purgerCachesLocaux`
  (`web/src/lib/auth/cache-local.ts`) supprime de `localStorage` et
  `sessionStorage` toutes les clés préfixées `saas.` ou `tenant:` ; les autres
  clés de l'application hôte sont conservées.
- **Messages** (jamais de message serveur brut à l'écran) :

| Situation | Message affiché |
|---|---|
| `200` | « Connexion réussie. » — une seule appartenance : session ouverte, purge des caches puis `/espace` ; plusieurs appartenances : ticket court en `sessionStorage`, purge puis `/connexion/etablissement` ; le mot de passe est effacé de l'état |
| `INVALID_CREDENTIALS` (401) | « Adresse e-mail ou mot de passe incorrect. » — formulaire et adresse conservés |
| `TOO_MANY_ATTEMPTS` (429) | « Trop de tentatives de connexion. Réessayez dans quelques instants. » + délai `Retry-After` en secondes lorsqu'il est fourni |
| `ACCOUNT_DISABLED` (403) | « Ce compte est désactivé. » — « Contactez votre établissement pour réactiver votre accès. » + « Revenir au formulaire » (adresse conservée, mot de passe effacé) |
| `TENANT_INACTIVE` (403) | « Cet établissement n'est pas actif. » — contacter l'établissement |
| `NO_ACTIVE_MEMBERSHIP` (403) | « Aucun établissement actif n'est associé à ce compte. » — contacter l'établissement |
| `VALIDATION_ERROR` (422) | erreurs éventuellement mappées par champ (préfixes `email :`, `password :`) ou message générique « Vérifiez les champs saisis et réessayez. » |
| réseau / 5xx / code inconnu | « L'action n'a pas pu aboutir. » + « Réessayer » + référence `request_id` si fournie |

### 8.3 Vérification d'e-mail (UX-AUTH-06 — `/verifier-email`, US-02-03)

- **Route** : `web/src/app/(auth)/verifier-email/page.tsx` (composant serveur
  fin, titre `Vérifier votre adresse e-mail`, contenu dynamique sous
  `<Suspense>`). Jeton lu depuis `?token=…`
  (`extraireJetonVerification`, `web/src/features/auth/invitation-token.ts`),
  jamais stocké ni journalisé.
- **Composant client** : `web/src/features/auth/verification-email.tsx` —
  consomme le jeton **une seule fois** au montage (garde `useRef`, y compris
  en mode StrictMode) et ne le rejoue pas automatiquement après une panne
  (`ErrorState` + « Réessayer »). États :
  - vérification en cours (`role="status"`, « Vérification de votre adresse
    e-mail… ») ;
  - succès (`role="status"`, « Votre adresse e-mail est vérifiée. ») + bouton
    « Se connecter » vers `/connexion` ;
  - lien expiré (`410`) ou invalide (`404`, `422` ou jeton absent dans l'URL) :
    carte `role="alert"` (« Ce lien de vérification a expiré. » / « Ce lien de
    vérification n'est pas valide. ») **et formulaire de renvoi** (champ
    « Adresse e-mail », validation client miroir `validateEmail`, bouton
    « Renvoyer l'e-mail » avec état de chargement, aucune double soumission,
    `FormErrorSummary` focusable, `ErrorState` + « Réessayer » en cas de
    panne) ;
  - renvoi accepté : confirmation générique `role="status"` « E-mail de
    vérification renvoyé. » — jamais de fuite sur l'existence du compte.
  Styles : tokens uniquement (`globals.css`), une colonne, focus visible.
- **Appels** : `web/src/lib/api/auth.ts` (`verifierEmail`,
  `renvoyerVerificationEmail`) appelle les relais same-origin
  `POST /api/auth/verify-email` (`web/src/app/api/auth/verify-email/route.ts`)
  et `POST /api/auth/resend-verification`
  (`web/src/app/api/auth/resend-verification/route.ts`), qui ne relaient que
  `{ token }` ou `{ email }` à l'API interne (`API_URL`, défaut
  `http://127.0.0.1:8081`), sans journaliser le corps, avec
  `Cache-Control: no-store`, et refusent corps non JSON (`400`), corps > 8 Kio
  (`413`), API injoignable (`503 SERVICE_UNAVAILABLE`) et réponse non JSON
  (`502`).

| Situation | Message affiché |
|---|---|
| `200 { verified: true }` | « Votre adresse e-mail est vérifiée. » + « Se connecter » |
| `EMAIL_VERIFICATION_TOKEN_EXPIRED` (410) | « Ce lien de vérification a expiré. » + formulaire de renvoi |
| `EMAIL_VERIFICATION_TOKEN_INVALID` (404), `VALIDATION_ERROR` (422), jeton absent | « Ce lien de vérification n'est pas valide. » + formulaire de renvoi |
| `202` au renvoi | « E-mail de vérification renvoyé. » (message générique) |
| `422 VALIDATION_ERROR` au renvoi | erreur sur le champ e-mail (message client ou `details` serveur) |
| réseau / 5xx / code inconnu | « L'action n'a pas pu aboutir. » + « Réessayer » + référence `request_id` si fournie |

### 8.4 Choix et bascule d'établissement (UX-AUTH-02 — `/connexion/etablissement`, US-02-04)

- **Route** : `web/src/app/(auth)/connexion/etablissement/page.tsx` (composant
  serveur fin, titre `Choisissez votre établissement`, une colonne, cartes
  pleine largeur). **Composant client** :
  `web/src/features/auth/etablissement-selector.tsx`.
- **Deux modes** déterminés au montage (rendu initial identique serveur/client :
  « Chargement de votre espace… », puis lecture après montage pour éviter toute
  divergence d'hydratation) :
  - **sélection** : un ticket en `sessionStorage` (`saas.selection`, non expiré
    et bien formé — `web/src/lib/auth/selection.ts`) est présent ; chaque carte
    est un bouton « Choisir cet établissement » ;
  - **bascule** : aucune sélection valide ; la session courante est lue via
    `GET /api/auth/session` ; la carte de l'établissement courant est
    désactivée (`aria-current="true"`, badge « Établissement actuel ») et les
    autres proposent « Basculer vers cet établissement », ce qui ouvre un
    `ConfirmDialog` (titre « Changer d'établissement ? », confirmation
    explicite, UX § 5.4 / B.11) avant tout appel.
- **Cartes** : `<ul aria-label="Établissements accessibles">`, une carte par
  appartenance (`nom`, libellé d'action ou « Ouverture en cours… », `aria-busy`
  pendant l'appel) ; `role="status"` pendant le chargement initial.
  « Se déconnecter » (bouton secondaire, chargement « Déconnexion… ») est
  toujours disponible.
- **Appels** : `web/src/lib/api/auth.ts` (`selectionnerEtablissement`,
  `chargerSession`, `deconnecter`) vers les relais BFF same-origin, tous en
  `Cache-Control: no-store` et sans journalisation :
  - `POST /api/auth/select-tenant` (`web/src/app/api/auth/select-tenant/route.ts`) :
    si le cookie `saas_access` est présent, transmet `{ tenant_id }` à
    `POST /api/v1/auth/switch-tenant` avec `Authorization: Bearer` ; sinon
    transmet `{ selection_ticket, tenant_id }` à `POST /api/v1/auth/select-tenant`.
    Ni cookie ni ticket → `401 SESSION_INVALID` immédiat ; corps invalide
    `400` ; API injoignable `503` ; réponse non JSON `502` ; sur `200`, pose
    les nouveaux cookies `saas_access`/`saas_refresh` et retire les jetons du
    corps (`{ selection_required: false, user_id, email, tenant, memberships }`) ;
    les erreurs API (`403 TENANT_NOT_AUTHORIZED`, `401 SELECTION_TICKET_INVALID`,
    `401 SESSION_INVALID`, `422 VALIDATION_ERROR`) sont relayées sans cookie ;
  - `GET /api/auth/session` (`web/src/app/api/auth/session/route.ts`) : sans
    cookie `saas_access` ni `saas_refresh` → `401 SESSION_INVALID` ; sinon
    appelle `GET /api/v1/auth/session` avec `Bearer` et renvoie
    `{ user_id, email, tenant, memberships }` (champs superflus et jetons
    éliminés). Depuis **US-02-05**, si le cookie d'accès est absent (cookie
    expiré après 15 min) ou rejeté par l'API (`401`) et qu'un cookie
    `saas_refresh` est présent, le BFF effectue un **rafraîchissement
    transparent** : appel `POST /api/v1/auth/refresh`, pose des cookies
    rotatifs, relecture de la session avec le nouvel accès ; les cookies
    rotatifs sont joints même si cette relecture échoue ensuite (l'ancien
    jeton consommé ne doit jamais être rejoué) ; un refus du rafraîchissement
    renvoie `401 SESSION_INVALID` générique et purge les cookies ; une API
    injoignable renvoie `503 SERVICE_UNAVAILABLE` sans purger (voir § 8.6) ;
  - `POST /api/auth/logout` (`web/src/app/api/auth/logout/route.ts`) : appelle
    au mieux `POST /api/v1/auth/logout` avec le jeton du cookie, puis renvoie
    toujours `200 { deconnecte: true }` avec les cookies `saas_access` et
    `saas_refresh` effacés (`Max-Age=0`) — même si l'API est injoignable.
- **Succès d'un choix ou d'une bascule** : la réponse 200 du BFF a posé les
  cookies ; le composant **purge les caches locaux** puis navigue en pleine
  page vers `/espace` (rechargement complet, aucune donnée de l'ancien
  établissement conservée en mémoire).
- **Messages** (jamais de message serveur brut à l'écran) :

| Situation | Message affiché |
|---|---|
| choix/bascule `200` | purge des caches puis navigation vers `/espace` |
| `TENANT_NOT_AUTHORIZED` (403) | bannière `role="alert"` « Vous n'êtes pas autorisé à accéder à cet établissement. » — on reste sur l'écran ; en bascule la session courante est conservée |
| `SELECTION_TICKET_INVALID` (401) | sélection effacée ; « Votre sélection a expiré. » + « Se reconnecter » (→ `/connexion`) |
| `SESSION_INVALID` (401) | « Votre session n'est pas valide. » + « Se reconnecter » (→ `/connexion`) |
| `VALIDATION_ERROR` (422) | bannière « Vérifiez l'établissement choisi et réessayez. » |
| session expirée ou absente au chargement | « Votre session n'est pas valide. » + « Se reconnecter » |
| réseau / 5xx / code inconnu | `ErrorState` « L'action n'a pas pu aboutir. » + « Réessayer » (rejoue l'action) + référence `request_id` si fournie |
| « Se déconnecter » | appel BFF, purge des caches puis navigation vers `/connexion` (même si l'API est injoignable) |

### 8.5 Espace de l'établissement (UX-AUTH-02 / B.11 — `/espace`, US-02-04)

- **Route** : `web/src/app/espace/page.tsx` (composant serveur fin, titre `Votre
  espace`). **Composant client** : `web/src/features/auth/espace-tenant.tsx`.
- **Contenu** : au montage, `GET /api/auth/session` (garde `useRef`) ; en cas
  de succès, carte « Établissement actuel » (`tenant_name`), mention « Connecté
  en tant que {email} », note indiquant que les modules de gestion arriveront
  dans les prochaines mises à jour, bouton « Changer
  d'établissement » (→ `/connexion/etablissement`, bascule en mode session),
  bouton « Authentification multifacteur » (→ `/mfa/configuration`, US-02-08),
  bouton secondaire « Rôles et permissions » (→ `/roles`, US-03-01)
  et bouton secondaire « Se déconnecter » (appel BFF + purge + `/connexion`).
- **États** : `role="status"` « Chargement de votre espace… » ; `401
  SESSION_INVALID` → alerte « Votre session n'est pas valide. » + « Se
  connecter » (→ `/connexion`) ; panne → `ErrorState` + « Réessayer ».

### 8.6 Rafraîchissement de session (US-02-05)

- **Route BFF** : `POST /api/auth/refresh`
  (`web/src/app/api/auth/refresh/route.ts`) lit le cookie `HttpOnly`
  `saas_refresh` et relaie `{ refresh_token }` à `POST /api/v1/auth/refresh`
  (API interne `API_URL`, `Cache-Control: no-store`, aucun jeton journalisé).
  Sur `200`, `traiterReponseAuthentification`
  (`web/src/lib/auth/bff-session.ts`) pose les nouveaux cookies
  `saas_access`/`saas_refresh` (rotation des jetons) et renvoie un corps
  assaini `{ selection_required: false, user_id, email, tenant, memberships }`
  sans aucun jeton. Sur `401` (jeton consommé, famille révoquée, session
  révoquée, compte désactivé), réponse `401 SESSION_INVALID` générique et purge
  des cookies (`Max-Age=0`, `reponseSessionInvalideAvecPurge`). API injoignable
  → `503 SERVICE_UNAVAILABLE` générique sans purge (les cookies sont
  conservés). Sans cookie `saas_refresh` → `401 SESSION_INVALID` + purge, sans
  appel API. Une réponse `200` inexploitable purifie également pour forcer la
  reconnexion (l'ancien jeton est déjà consommé).
- **Rafraîchissement transparent** : `GET /api/auth/session` enchaîne
  automatiquement `POST /api/v1/auth/refresh` puis `GET /api/v1/auth/session`
  quand le cookie d'accès a expiré (absent) ou lorsqu'il est rejeté en `401`
  alors que le cookie `saas_refresh` est présent. L'utilisateur n'a donc pas à
  se reconnecter toutes les 15 minutes tant que la session et le jeton de
  rafraîchissement (30 jours glissants non prolongés) restent valides.
- **Limites BFF** : les autres relais (`/api/auth/select-tenant` en bascule,
  `/api/auth/logout`) n'utilisent pas encore ce rafraîchissement transparent —
  en cas d'accès expiré depuis plus de 15 min, une bascule renvoie `401
  SESSION_INVALID` et invite à se reconnecter (recharger `/espace` déclenche
  le rafraîchissement). Un rafraîchissement concurrent depuis deux onglets
  peut présenter deux fois le même jeton : le second déclenche la détection de
  réutilisation (voir § 10).

### 8.7 Sessions et appareils (UX-AUTH-08 — `/compte/sessions`, US-02-06)

- **Capture d'appareil par le BFF** : `appelerApi`
  (`web/src/lib/auth/appel-api.ts`), seul appel du site vers l'API, joint
  `User-Agent` et `X-Forwarded-For` de la requête du navigateur à chaque appel.
  Aucune autre donnée du visiteur n'est transmise.
- **Routes BFF** (toutes same-origin, `Cache-Control: no-store`, jeton lu dans
  le cookie `HttpOnly` `saas_access`, sans journalisation) :
  - `GET /api/auth/sessions` (`web/src/app/api/auth/sessions/route.ts`) →
    `GET /api/v1/auth/sessions` avec `Authorization: Bearer` ; `200` relayé
    après assainissement strict (`traiterReponseListeSessions`,
    `web/src/lib/auth/bff-sessions.ts` : uniquement
    `{ sessions: [ { id, current, device, agent, ip_address, created_at,
    last_activity_at, expires_at, tenant } ] }`, tout champ inattendu éliminé,
    toute entrée malformée → `502`) ; `401` de l'API →
    `401 SESSION_INVALID` générique + purge des cookies ; API injoignable →
    `503 SERVICE_UNAVAILABLE` générique ; corps non JSON → `502` ; sans cookie
    → `401 SESSION_INVALID` sans appel ;
  - `POST /api/auth/sessions/revoke`
    (`web/src/app/api/auth/sessions/revoke/route.ts`) : corps `{ session_id }`
    validé (non JSON → `400`, > 8 Kio → `413`, identifiant vide → `422
    VALIDATION_ERROR` avec `details`), puis `DELETE
    /api/v1/auth/sessions/{session_id}` avec `Bearer` ; `204` relayé tel quel ;
    `401` de l'API → purge + `401 SESSION_INVALID` ; `5xx` upstream → `503`
    générique ; erreurs métier (`404 SESSION_NOT_FOUND`…) relayées ; sans
    cookie → `401 SESSION_INVALID` sans appel ;
  - `POST /api/auth/sessions/revoke-others`
    (`web/src/app/api/auth/sessions/revoke-others/route.ts`) → `POST
    /api/v1/auth/sessions/revoke-others` avec `Bearer` ; `200` relayé
    assaini en `{ revoked_count }` (entier ≥ 0, sinon `502`) ; mêmes règles
    `401`/`503`/sans cookie. Ces routes ne font **pas** de rafraîchissement
    transparent : le composant vérifie d'abord la session via
    `GET /api/auth/session` (qui rafraîchit si nécessaire).
- **Route et composant** : `web/src/app/compte/sessions/page.tsx` (composant
  serveur fin, titre « Sessions et appareils ») +
  `web/src/features/compte/sessions-appareils.tsx`. Appels client dans
  `web/src/lib/api/sessions.ts` (`listerSessions`, `revoquerSession`,
  `revoquerAutresSessions`). Au montage (garde `useRef`) :
  `chargerSession()` puis `listerSessions()`.
- **Affichage** : mention « Connecté en tant que {email} » et établissement
  courant ; bouton secondaire « Retour à mon espace » (→ `/espace`) ; bouton
  destructif « Révoquer toutes les autres sessions » (désactivé quand aucune
  autre session n'est active) ; `DataTable` `caption="Sessions et appareils"`
  (colonnes Date, Appareil avec badge « Session actuelle », Établissement,
  Agent, Adresse IP, Dernière activité ; dates formatées en
  `Africa/Kinshasa`) avec **cartes sous 768 px** (`renderMobileCard`) et sans
  recherche ; chaque ligne non courante propose « Révoquer » ; la session
  courante n'est pas révocable depuis cet écran (la déconnexion s'en charge).
  Tous les champs viennent du BFF : l'écran ne filtre ni ne demande aucune
  session tierce. Styles : tokens uniquement, cible tactile ≥ 44 px, focus
  visible.
- **Confirmations** (`ConfirmDialog`, variante destructive) : « Révoquer cette
  session » (appareil et IP, conséquence « Cet appareil devra se reconnecter »)
  et « Révoquer toutes les autres sessions » (précise que la session actuelle
  reste active). Après succès : fermeture, message de succès `role="status"`
  (« Session révoquée. L'appareil devra se reconnecter. » ; « 1 session
  révoquée. … » ; « N sessions révoquées. … » ; « Aucune autre session à
  révoquer. ») et rechargement de la liste. En cas d'échec, le dialogue reste
  ouvert avec un message générique (jamais le message serveur brut).
- **États** : `role="status"` « Chargement de vos sessions… » ; `401
  SESSION_INVALID` (chargement ou action) → alerte « Votre session n'est pas
  valide. » + « Se connecter » (→ `/connexion`) ; panne → `ErrorState` +
  « Réessayer » + référence `request_id`.

### 8.8 Mot de passe oublié et réinitialisation (UX-AUTH-05 — `/mot-de-passe-oublie` et `/reinitialiser-mot-de-passe`, US-02-07)

- **Routes** : `web/src/app/(auth)/mot-de-passe-oublie/page.tsx` (composant
  serveur fin, titre « Mot de passe oublié », une colonne, lien « Retour à la
  connexion ») et `web/src/app/(auth)/reinitialiser-mot-de-passe/page.tsx`
  (titre « Réinitialiser votre mot de passe », contenu dynamique sous
  `<Suspense>`). Le jeton est lu depuis `?token=…`
  (`extraireJetonReinitialisation`, `web/src/features/auth/invitation-token.ts`),
  jamais affiché ni journalisé.
- **Demande** (`web/src/features/auth/mot-de-passe-oublie.tsx`,
  `MotDePasseOublieForm`) : champ « Adresse e-mail » (`type="email"`,
  `autoComplete="email"`, validation client miroir `validateEmail`),
  `FormErrorSummary` focusable, bouton « Envoyer le lien » avec état de
  chargement « Envoi en cours… » (aucune double soumission), `ErrorState` +
  « Réessayer » en cas de panne ; succès : carte `role="status"` « Demande
  envoyée. » avec le message générique (« Si un compte correspond à cette
  adresse, un e-mail de réinitialisation a été envoyé. Le lien qu'il contient
  est valable 60 minutes et ne peut être utilisé qu'une seule fois. ») et
  bouton « Retour à la connexion ».
- **Réinitialisation** (`web/src/features/auth/reinitialisation-mot-de-passe.tsx`,
  `ReinitialisationMotDePasse`) : champ « Nouveau mot de passe »
  (`autoComplete="new-password"`, aide `PASSWORD_RULES_HELP`, bascule
  « Afficher / Masquer le mot de passe », indicateur de force indicatif
  `Faible`/`Moyenne`/`Forte`), validation client miroir `validatePassword`,
  bouton « Définir le mot de passe » avec état de chargement « Enregistrement
  en cours… ». États terminaux : succès (`role="status"`, « Votre mot de passe
  est réinitialisé. » + « Se connecter » → `/connexion`), lien expiré
  (`410 PASSWORD_RESET_TOKEN_EXPIRED`, « Ce lien de réinitialisation a
  expiré. »), lien invalide (`404`, jeton absent : « Ce lien de réinitialisation
  n'est pas valide. ») ; les états d'erreur proposent « Demander un nouveau
  lien » (→ `/mot-de-passe-oublie`) et « Retour à la connexion ».
- **Appels** : `web/src/lib/api/auth.ts` (`demanderReinitialisationMotDePasse`,
  `reinitialiserMotDePasse`) vers les relais BFF same-origin
  `POST /api/auth/request-password-reset`
  (`web/src/app/api/auth/request-password-reset/route.ts`) et
  `POST /api/auth/reset-password`
  (`web/src/app/api/auth/reset-password/route.ts`), qui ne relaient que
  `{ email }` ou `{ token, password }` à l'API interne (`API_URL`, défaut
  `http://127.0.0.1:8081`), sans journaliser le corps, avec
  `Cache-Control: no-store`, et refusent corps non JSON (`400`), corps > 8 Kio
  (`413`), API injoignable (`503 SERVICE_UNAVAILABLE`) et réponse non JSON
  (`502`).
- **Lien de connexion** : le formulaire `/connexion` affiche « Mot de passe
  oublié ? » (→ `/mot-de-passe-oublie`).

| Situation | Message affiché |
|---|---|
| `202` à la demande | « Demande envoyée. » (message générique, jamais de fuite d'existence) |
| `200 { reset: true }` | « Votre mot de passe est réinitialisé. » + « Se connecter » (toutes les sessions ont été déconnectées) |
| `PASSWORD_RESET_TOKEN_EXPIRED` (410) | « Ce lien de réinitialisation a expiré. » + « Demander un nouveau lien » |
| `PASSWORD_RESET_TOKEN_INVALID` (404), `VALIDATION_ERROR` (422), jeton absent | « Ce lien de réinitialisation n'est pas valide. » + « Demander un nouveau lien » |
| `PASSWORD_POLICY_VIOLATION` (422) | violations listées dans le résumé et sous le champ ; formulaire et saisie conservés |
| `VALIDATION_ERROR` (422) à la demande ou à la réinitialisation | erreur sur le champ concerné |
| réseau / 5xx / code inconnu | « L'action n'a pas pu aboutir. » + « Réessayer » + référence `request_id` si fournie |

### 8.9 Vérification du second facteur (UX-AUTH-04 — `/connexion/mfa`, US-02-08)

- **Route** : `web/src/app/(auth)/connexion/mfa/page.tsx` (composant serveur
  fin, titre « Vérification en deux étapes », carte centrée). **Composant
  client** : `web/src/features/auth/verification-mfa.tsx`.
- **Ticket** : le défi court émis par la connexion est lu dans
  `sessionStorage` (`lireDefiMfa`, `web/src/lib/auth/mfa.ts`, clé
  `saas.mfa.challenge`, expiré ou mal formé → effacé). Sans défi valide :
  carte « Votre vérification a expiré. » + « Se reconnecter » (→ `/connexion`),
  aucun appel.
- **Saisie** : mode « Code à 6 chiffres » par défaut (`inputMode="numeric"`,
  `autoComplete="one-time-code"`, max 6) ou « Code de secours »
  (`XXXXX-XXXXX`, max 11) via les boutons « Utiliser un code de secours » /
  « Utiliser un code à 6 chiffres » ; validation client miroir (code non vide,
  6 chiffres pour le TOTP), `FormErrorSummary` focusable, bouton « Vérifier »
  avec état de chargement « Vérification en cours… » (aucune double
  soumission), `ErrorState` + « Réessayer ».
- **Appels** : `verifierMfa` (`web/src/lib/api/auth.ts`) →
  `POST /api/auth/mfa/verify` (`web/src/app/api/auth/mfa/verify/route.ts`) qui
  ne relaie que `{ mfa_ticket, code }` ou `{ mfa_ticket, recovery_code }` à
  `POST /api/v1/auth/mfa/verify`, traite la réponse comme une authentification
  (cookies `HttpOnly` `saas_access`/`saas_refresh` et corps assaini, ou ticket
  de sélection), relaie `Retry-After`, et refuse corps non JSON (`400`),
  corps > 8 Kio (`413`), API injoignable (`503`), réponse non JSON (`502`).
- **Succès** : purge des caches locaux (`purgerCachesLocaux`) et suppression
  du défi ; une seule appartenance → navigation pleine page vers `/espace` ;
  `selection_required: true` → ticket de sélection enregistré
  (`enregistrerSelection`) et navigation vers `/connexion/etablissement`.
- **Messages** (jamais de message serveur brut) :

| Situation | Message affiché |
|---|---|
| `MFA_CODE_INVALID` (401) | bannière `role="alert"` « Code de vérification invalide ou expiré. » — saisie conservée |
| `MFA_TICKET_INVALID` (401) | défi effacé ; carte « Votre vérification a expiré. » + « Se reconnecter » (→ `/connexion`) |
| `TOO_MANY_ATTEMPTS` (429) | « Trop de tentatives de vérification. Réessayez dans quelques instants. » + délai `Retry-After` (secondes) |
| `VALIDATION_ERROR` (422) | « Vérifiez le code saisi et réessayez. » |
| réseau / 5xx / code inconnu | `ErrorState` + « Réessayer » + référence `request_id` si fournie |
| « Annuler » | défi effacé, retour à `/connexion` |

### 8.10 Configuration de l'authentification multifacteur (UX-AUTH-03 — `/mfa/configuration`, US-02-08)

- **Route** : `web/src/app/(auth)/mfa/configuration/page.tsx` (composant serveur
  fin, titre « Authentification multifacteur »). **Composant client** :
  `web/src/features/auth/configuration-mfa.tsx`. Accessible depuis `/espace`
  (bouton « Authentification multifacteur », session) ou automatiquement à la
  connexion d'un rôle sensible sans MFA (ticket d'enrôlement en
  `sessionStorage`, clé `saas.mfa.enrollment`).
- **Parcours** :
  1. **initialisation** : sans ticket d'enrôlement, lecture de l'état par
     `GET /api/auth/mfa` (`chargerEtatMfa`) ; MFA déjà actif → écran « L'authentification
     multifacteur est déjà active sur ce compte. » + « Retour à l'espace » ;
     session invalide → « Votre session n'est pas valide. » + « Se reconnecter » ;
     avec ticket, aucun appel d'état : ouverture directe de l'introduction ;
  2. **intro** : compte affiché, explication (application TOTP compatible) et
     bouton « Configurer l'authentification multifacteur » (état de chargement
     « Préparation de l'enrôlement… ») → `POST /api/auth/mfa/enroll`
     (`demarrerEnrolementMfa` : `{}` avec cookie de session, ou
     `{ enrollment_ticket }`). Depuis une session, `STEP_UP_REQUIRED` ouvre la
     confirmation d'identité par le mot de passe (§ 8.11), puis l'étape reprend ;
     de même à l'étape 3 si la confirmation a expiré entre-temps ;
  3. **enrôlement** : « 1. Scannez le code QR » — QR code SVG généré côté
     client avec `qrcode-generator` à partir de `otpauth_uri` (`role="img"`,
     `aria-label` « Code QR d'enrôlement pour {email} ») — et clé manuelle
     Base32 (`manual_key`) pour la saisie manuelle ; « 2. Confirmez avec un
     code à 6 chiffres » : champ « Code à 6 chiffres », bouton « Activer
     l'authentification multifacteur » → `POST /api/auth/mfa/confirm`
     (`confirmerEnrolementMfa` : `{ code }` avec cookie, ou
     `{ enrollment_ticket, code }`) ;
  4. **codes de secours** (affichés **une seule fois**) : `role="status"`
     « Authentification multifacteur activée. », avertissement « Ces codes ne
     seront plus affichés après avoir quitté cet écran. Chaque code ne peut
     être utilisé qu'une seule fois. », liste `aria-label="Codes de secours"`
     des 10 codes, bouton « Télécharger les codes de secours »
     (`codes-secours.txt` généré côté navigateur) et bouton « J'ai enregistré
     mes codes — continuer » ;
  5. **continuer** : depuis la session → `/espace` ; depuis un ticket
     d'enrôlement → purge des caches, ticket effacé, puis `/espace` (session
     ouverte) ou ticket de sélection enregistré + `/connexion/etablissement`.
- **Erreurs** : `MFA_CODE_INVALID` → erreur de champ « Code de vérification
  invalide ou expiré. » ; `TOO_MANY_ATTEMPTS` → bannière avec délai
  `Retry-After` ; `MFA_ALREADY_ENABLED` → écran « déjà active » ;
  `MFA_ENROLLMENT_TICKET_INVALID` ou `SESSION_INVALID` → écran « Votre session
  d'enrôlement a expiré. » / « Votre session n'est pas valide. » + « Se
  reconnecter » (stockage effacé) ; panne → `ErrorState` + « Réessayer » et
  référence `request_id`. Le code saisi et la clé manuelle ne sont jamais
  journalisés ni conservés.
- **Relais BFF** : `GET /api/auth/mfa`
  (`web/src/app/api/auth/mfa/route.ts`, cookie `saas_access` → `Bearer`, corps
  assaini `{ mfa_enabled, mfa_required, recovery_codes_remaining }`),
  `POST /api/auth/mfa/enroll`
  (`web/src/app/api/auth/mfa/enroll/route.ts`, `{ enrollment_ticket }` d'abord,
  sinon cookie → `Bearer` + `X-Step-Up-Token` + `{}`, réponse assainie `{ manual_key, otpauth_uri,
  issuer, account_name }`), `POST /api/auth/mfa/confirm`
  (`web/src/app/api/auth/mfa/confirm/route.ts`, `{ enrollment_ticket, code }`
  d'abord, sinon cookie → `Bearer` + `X-Step-Up-Token` + `{ code }`, réponse `{ enabled, recovery_codes }`
  conservée et, en mode ticket, session/ticket de sélection comme
  `verify`). Tous : `Cache-Control: no-store`, corps non JSON `400`, corps >
  8 Kio `413`, sans cookie ni ticket `401 SESSION_INVALID` sans appel, API
  injoignable `503`, réponse non JSON `502`, `Retry-After` relayé, aucun
  jeton ni code journalisé.

### 8.11 Dialogue de step-up pour action sensible (UX-AUTH-09, US-02-08)

- **Relais BFF** : `POST /api/auth/step-up`
  (`web/src/app/api/auth/step-up/route.ts`) lit le cookie `HttpOnly`
  `saas_access` (sinon `401 SESSION_INVALID` sans appel), ne relaie que les
  chaînes `password`, `code`, `recovery_code` et `action` (un seul moyen
  exigé par l'API), appelle `POST /api/v1/auth/step-up` en `Bearer`. Sur
  `200`, le jeton de step-up (`step_up_token`, 5 min) est posé dans le cookie
  `HttpOnly` **`saas_stepup`** (`Path=/api`, `Max-Age = expires_in`,
  `SameSite=Lax`, `Secure` en production) et retiré du corps : la réponse est
  `{ verified: true, expires_in }`. Le token n'est jamais exposé au
  JavaScript ; les relais des actions sensibles convertissent ce cookie en
  en-tête `X-Step-Up-Token` pour l'API. Erreurs `STEP_UP_FAILED` (401),
  `MFA_NOT_ENABLED` et `MFA_FIRST_LOGIN_REQUIRED` (409), `TOO_MANY_ATTEMPTS` (429 + `Retry-After`),
  `VALIDATION_ERROR` (422) relayées sans cookie ; API injoignable `503`,
  réponse non JSON `502`, corps invalide `400`/`413`.
- **Composant** : `web/src/features/auth/step-up-dialog.tsx`
  (`StepUpDialog`), dialogue modal réutilisable (`Dialog`/`DialogContent`,
  monté à la demande par les écrans métier) : titre par défaut « Confirmer
  votre identité », description par défaut, props `titre`, `description`,
  `action` (libellé d'action transmis à l'audit), `motDePasseSeul` (ne propose
  pas de code) et `onVerified` (appelé après succès, le dialogue est fermé par le
  parent). Champ « Mot de passe » par
  défaut (`autoComplete="current-password"`), bascule « Utiliser un code
  d'authentification » (champ « Code à 6 chiffres », `inputMode="numeric"`,
  `autoComplete="one-time-code"`) puis « Utiliser un code de secours »
  (`XXXXX-XXXXX`), retours « Utiliser mon mot de passe », boutons « Annuler »
  et « Confirmer » (chargement « Vérification… », aucune double soumission,
  fermeture bloquée pendant l'envoi). Chaque ouverture repart sur le mot de
  passe et vide la saisie (`DialogContent` démonté par Radix à la fermeture).
- **Appel** : `demanderStepUp` (`web/src/lib/api/auth.ts`) →
  `POST /api/auth/step-up` ; succès → `onVerified()`.
- **Messages** (jamais de message serveur brut) :

| Situation | Message affiché |
|---|---|
| `STEP_UP_FAILED` (401) | bannière « Réauthentification refusée. » / « Vérifiez les informations saisies et réessayez. » |
| `MFA_NOT_ENABLED` (409) | bascule sur « Mot de passe » ; bannière « L'authentification multifacteur n'est pas active sur ce compte. » / « Confirmez avec votre mot de passe. » |
| `MFA_FIRST_LOGIN_REQUIRED` (409) | bascule sur « Mot de passe » ; bannière « Le code d'authentification servira ici après votre prochaine connexion. » / « Confirmez avec votre mot de passe. » |
| `TOO_MANY_ATTEMPTS` (429) | bannière « Trop de tentatives de vérification. Réessayez dans quelques instants. » + délai `Retry-After` |
| `VALIDATION_ERROR` (422) | bannière « Vérifiez les informations saisies et réessayez. » |
| réseau / 5xx / code inconnu | `ErrorState` + « Réessayer » + référence `request_id` si fournie |

- **Portée** : les écrans des actions listées dans
  [`contrats-modules.md`](../architecture/contrats-modules.md) § 2, « Identité
  confirmée », dont l'ajout d'un second facteur (§ 8.10).

### 8.12 Catalogue des rôles système (FR-IAM-004 — `/roles`, US-03-01)

- **Route** : `web/src/app/roles/page.tsx` (composant serveur fin, titre
  `Rôles système`, accroche « Administration »). **Composant client** :
  `web/src/features/roles/roles-systeme.tsx` (`RolesSysteme`), accessible
  depuis `/espace` par le bouton « Rôles et permissions ».
- **Relais BFF** : `GET /api/roles` (`web/src/app/api/roles/route.ts`) lit le
  cookie `HttpOnly` `saas_access` (sinon `401 SESSION_INVALID` sans appel),
  appelle `GET /api/v1/roles` avec `Authorization: Bearer` (`cache: no-store`,
  délai 10 s) et assainit la réponse (`web/src/lib/auth/bff-roles.ts`,
  `traiterReponseRolesSysteme`) : seuls `code`, `name`, `description`,
  `secondary_only` et `permissions` (tableau de chaînes non vides, aucune
  commençant par `saas.`, code hors rôles SaaS réservés) sont conservés ; tout
  rôle SaaS ou permission `saas.*` dans la réponse amont est rejeté en `502`
  générique. `401` de l'API → `401 SESSION_INVALID` + purge des cookies ; panne
  amont (`≥ 500`, réponse non JSON, réseau) → `503 SERVICE_UNAVAILABLE`
  (« Le catalogue des rôles est momentanément indisponible. ») sans fuite du
  corps brut.
- **Écran** (`listerRolesSysteme`, `web/src/lib/api/roles.ts`) : `role="status"`
  « Chargement des rôles système… » ; en cas de succès, phrase de synthèse
  « {n} rôles système sont fournis prêts à l'emploi. Leurs permissions ne sont
  pas modifiables par l'établissement. » puis une carte `article` par rôle
  (nom `h2`, code `<code>`, badge `StatusBadge` `info` « Secondaire uniquement »
  si `secondary_only`, description, et soit « Aucune permission implicite. »
  pour `PERSONNEL`, soit un bloc repliable `<details>` « Permissions ({n}) »
  listant chaque permission en `<code>`) ; boutons « Rôles personnalisés »
  (→ `/roles/personnalises`, US-03-02) et « Retour à mon espace »
  (→ `/espace`).
- **États** : `401 SESSION_INVALID` → alerte « Votre session n'est pas valide. »
  + « Se connecter » (→ `/connexion`) ; panne → `ErrorState` + « Réessayer » +
  référence `request_id` si fournie.
- **Limite** : l'écran est en lecture seule (aucune édition d'un rôle système) ;
  le catalogue des permissions de tenant (`GET /api/v1/permissions`) n'a pas
  d'écran dédié (il est consommé par l'éditeur de rôles personnalisés,
  § 8.13).

### 8.13 Rôles personnalisés et portées (FR-IAM-005, FR-IAM-006, FR-IAM-008 — `/roles/personnalises`, US-03-02, US-03-03, US-03-04)

- **Routes** : `web/src/app/roles/personnalises/page.tsx` (liste, titre
  `Rôles personnalisés`), `web/src/app/roles/personnalises/nouveau/page.tsx`
  (création) et `web/src/app/roles/personnalises/[id]/page.tsx` (modification,
  composant serveur synchrone avec `<Suspense>` autour de la lecture de
  `params` — Cache Components Next 16). Accès par le bouton « Rôles
  personnalisés » de `/roles` (et depuis les écrans via « Retour aux rôles
  personnalisés » / « Retour à mon espace »).
- **Module partagé** (`web/src/lib/roles/portee.ts`, US-03-03) : types
  `TypePortee` (six types : `school`, `campus`, `education_level`, `grade`,
  `section`, `class`), `PorteeRole`, libellés français (`École`, `Campus`,
  `Niveau`, `Grade`, `Section`, `Classe`), validation UUID, tri canonique,
  normalisation `normaliserPortees` (rejet des doublons/type inconnu/UUID
  invalide). `PorteeNommee` et `ChoixCible`
  (`web/src/features/roles/cibles.tsx`) nomment et font choisir les cibles :
  « Établissement » si vide, sinon leur nom, jamais leur identifiant.
- **Relais BFF** (`web/src/lib/auth/bff-roles-personnalises.ts` :
  `relayerVersApi`, `assainirRolePersonnalise`, `extraireSaisieRole`,
  `extraireFiltrePortee`, `traiterReponseRolePersonnalise`) :
  - `GET /api/permissions` (`web/src/app/api/permissions/route.ts`) → catalogue
    des 91 permissions de tenant, assaini (`code`, `domain`, `description`) et
    `attributable` (US-03-04 : codes détenus par l'acteur, chacun présent dans
    le catalogue, sans doublon ni préfixe `saas.*`), `502` si une permission
    `saas.*` ou un code attribuable invalide apparaît dans la réponse amont,
    `503` « Le catalogue des permissions est momentanément indisponible. » en
    cas de panne ;
  - `GET/POST /api/roles/custom` (`web/src/app/api/roles/custom/route.ts`) →
    liste assainie (`id`, `code`, `name`, `description`, `active`,
    `scope: "tenant" | "restricted"`, `scopes` triés, `permissions`, `used`,
    `used_count`, `created_at`, `updated_at`) ; filtre
    `?scope_type=&scope_id=` validé par `extraireFiltrePortee` (`400
    VALIDATION_ERROR` sans appel si le type est inconnu, l'identifiant non UUID
    ou l'identifiant sans type) puis relayé à l'API ; création relayant `code`,
    `name`, `description`, `permissions`, `scopes` uniquement (`201`
    conservé) ;
  - `GET/PUT/DELETE /api/roles/custom/{id}` et
    `POST /api/roles/custom/{id}/activate` | `/deactivate`
    (`web/src/app/api/roles/custom/[id]/route.ts`,
    `.../[id]/activate/route.ts`, `.../[id]/deactivate/route.ts`) : identifiant
    non UUID → `404 ROLE_NOT_FOUND` sans appel API, `DELETE` relayant
    `?confirmer=<code>` si fourni, `204` sans corps avec `Cache-Control:
    no-store`, `409 ROLE_IN_USE` relayé, `404` amont relayé ;
  - sécurité commune : cookie `HttpOnly` `saas_access` (sinon `401` sans appel),
    `401` amont → purge des cookies, `≥ 500` ou réseau → `503`, réponse non
    JSON → `502`, corps > 32 768 octets → `413`, JSON invalide → `400`, rôle
    amont à portée incohérente (`tenant` avec cibles ou `restricted` sans
    cible), portée inconnue/dupliquée/UUID invalide, portant une permission
    `saas.*`, un code réservé SaaS ou des dates/compteurs incohérents → `502` ;
    saisie sortante aux `scopes` mal formés → `400` sans appel.
- **Module client** (`web/src/lib/api/roles.ts`) : `RolePersonnalise` expose
  `scope` et `scopes` (vérifie la cohérence `scope: "tenant"` ⇔ `scopes`
  vide) ; `listerRolesPersonnalises(filtre?)` ajoute
  `?scope_type=&scope_id=` ; `creerRolePersonnalise` / `modifierRolePersonnalise`
  transmettent toujours `scopes` (une modification sans `scopes` réinitialise
  la portée à « Établissement », remplacement complet côté API) ;
  `listerPermissionsTenant` exige `attributable` (tableau de codes uniques du
  catalogue, sinon `INTERNAL_ERROR`) et renvoie `attribuables` (US-03-04).
- **Écran liste** (`web/src/features/roles/roles-personnalises.tsx`,
  `listerRolesPersonnalises`) : `role="status"` « Chargement des rôles
  personnalisés… » ; phrase de synthèse (« {n} rôle(s) personnalisé(s) :
  permissions de tenant uniquement, portée Établissement ou restreinte. » ou
  « Aucun rôle personnalisé n'est encore défini pour votre établissement. ») ;
  bouton primaire « Créer un rôle » (→ `/roles/personnalises/nouveau`) ; une
  carte `article` par rôle (nom `h2`, code `<code>`, badges `StatusBadge` Actif
  `success` / Désactivé `neutral`, badge de portée « Établissement » ou
  cibles restreintes (`Campus (<uuid>)`, `Grade`…), « Utilisé (N) » `warning` /
  « Non utilisé » `neutral`, description, liste « Permissions sélectionnées (N)
  — portée : {portée} » en `<code>`, bouton « Ouvrir » →
  `/roles/personnalises/{id}`) ; état vide `EmptyState` « Aucun rôle
  personnalisé » ; boutons « Voir les rôles système » (→ `/roles`) et « Retour
  à mon espace » (→ `/espace`).
- **Éditeur** (`web/src/features/roles/editeur-role-personnalise.tsx`,
  `EditeurRolePersonnalise roleId?`) : création si `roleId` absent, sinon
  chargement du catalogue puis du rôle. Champs `FormField` « Nom du rôle »
  (obligatoire, 100 caractères max), « Code du rôle » (obligatoire en création,
  normalisé en majuscules, `readOnly` en modification avec l'aide « Le code
  d'un rôle personnalisé n'est pas modifiable. »), « Description »
  (obligatoire, 300 caractères max) ; section « Portée du rôle » (US-03-03) :
  badge « Portée : {portée} », fieldset `role-scopes` « Types de portée
  (aucune sélection = Établissement) » avec une case à cocher par type et,
  pour chaque type coché, un champ facultatif « Identifiant <type>
  (facultatif) » (UUID de l'entité ciblée, aide « Laisser vide pour couvrir
  tout le type. »), erreur locale si l'identifiant n'est pas un UUID ; la
  portée est envoyée triée dans l'ordre canonique (`id` vide → `null`) ;
  matrice des permissions de tenant groupée
  par domaine, avec filtre de recherche (« Rechercher une permission ») ;
  anti-escalade (US-03-04) : les cases des permissions non détenues
  (`attributable`) sont désactivées avec l'indice « Vous ne détenez pas cette
  permission : elle ne peut pas être sélectionnée. » (ou, si la permission
  figure déjà dans le rôle, l'avertissement « Cette permission figure dans le
  rôle mais vous ne la détenez pas : retirez-la pour pouvoir enregistrer. »),
  la sélection reste possible pour une permission détenue, la validation
  locale refuse l'enregistrement tant qu'une permission non détenue est
  sélectionnée, et l'encart de portée précise qu'une portée attribuée ne peut
  pas dépasser celle de l'acteur (une portée restreinte n'accorde pas la
  portée Établissement) ; zone fieldset `role-permissions` sur laquelle les
  erreurs de permissions sont rattachées ; récapitulatif permanent
  `data-slot="permissions-selectionnees"` « Permissions sélectionnées (N) »
  avec badge « Portée : {portée} » et chaque permission affichée avec sa
  description ; validation locale (nom/code/description obligatoires, format
  `^[A-Z][A-Z0-9_]{1,63}$`, au moins une permission détenue, identifiants de
  portée UUID) et résumé d'erreurs
  `FormErrorSummary` (item « Portée du rôle », focus ramené au
  résumé après une soumission refusée uniquement) ; erreurs serveur mappées sur
  les champs (`VALIDATION_ERROR` par préfixe `name :`, `code :`,
  `description :`, `permissions :`, `scopes :` ; `ROLE_CODE_TAKEN` → erreur du champ code ;
  `403 PRIVILEGE_ESCALATION` → messages « Vous ne pouvez attribuer que des
  permissions que vous détenez. » / « La portée demandée ne peut pas dépasser
  la portée qui vous est attribuée. » selon les `details`, repli sur un
  message général avec référence sans exposer le corps brut ; `ROLE_NOT_FOUND`
  → état « Rôle personnalisé introuvable » ; `SESSION_INVALID`
  → alerte de session expirée). En modification : section « Cycle de vie du
  rôle » avec bouton « Désactiver le rôle » / « Activer le rôle » et bouton
  destructif « Supprimer le rôle » ouvrant un `ConfirmDialog` (sans saisie pour
  un rôle non utilisé ; avec saisie **exacte** du code — `confirmationText` —
  pour un rôle utilisé, le bouton restant désactivé sinon ; `409 ROLE_IN_USE`
  affiché dans le dialogue sans le fermer). Succès affiché en `role="status"`
  (`data-slot="succes-role"`) : « Le rôle personnalisé a été enregistré. »,
  « Le rôle personnalisé est désactivé. », « Le rôle personnalisé est
  activé. » ; après création ou suppression → navigation
  (`/roles/personnalises/{id}` ou `/roles/personnalises`).
- **États** : `401 SESSION_INVALID` → alerte « Votre session n'est pas
  valide. » + « Se connecter » (→ `/connexion`) ; panne → `ErrorState` +
  « Réessayer » + référence si fournie ; rôle inexistant ou hors établissement
  → état « Rôle personnalisé introuvable » + « Retour aux rôles
  personnalisés ».
- **Limite** : l'API exige désormais les permissions `role.read`, `role.create`,
  `role.update` et `role.delete` (US-03-06), mais les écrans des rôles
  personnalisés n'ont pas encore d'état dédié « Accès non autorisé » : un
  refus `403 FORBIDDEN` relayé par le BFF s'affiche comme une panne générique
  avec référence ; l'anti-escalade
  (US-03-04) désactive les permissions non détenues et bloque le refus serveur,
  et les droits de l'acteur sont désormais résolus depuis les attributions de
  rôles (US-03-06 : un membre non propriétaire sans attribution ne détient
  aucun droit) ; l'éditeur n'offre
  qu'**une cible facultative par type** (l'API accepte jusqu'à 50 cibles,
  dont plusieurs du même type) et l'écran liste n'expose pas encore de
  contrôle de filtre de portée (`listerRolesPersonnalises(filtre)` et le
  relais BFF `?scope_type=&scope_id=` sont prêts côté client/serveur) ; la
  vérification d'existence de `scope_id` attend les tables de structure
  scolaire (US-06).

### 8.14 Utilisateurs (UX-IAM-01, UX-IAM-02, UX-IAM-03, UX-IAM-06 — `/administration/utilisateurs`, `/administration/utilisateurs/inviter`, `/administration/utilisateurs/[id]`, US-03-05, US-03-06)

- **Routes** : `web/src/app/administration/utilisateurs/page.tsx` (liste),
  `…/inviter/page.tsx` (formulaire d'invitation) et `…/[id]/page.tsx` (fiche
  membre, `params: Promise<{ id: string }>` et `searchParams` résolus dans un
  composant enveloppé de `<Suspense>` — motif Next 16 ; `?role=<code>` ouvre
  la fiche sur l'onglet Rôles avec le dialogue d'attribution prérempli).
- **Relais BFF** (`web/src/lib/auth/bff-utilisateurs.ts`) : 8 routes
  `web/src/app/api/users/**` (liste, fiche, désactivation, archivage,
  sessions, révocation des sessions, `GET/POST /api/users/[id]/roles`,
  `DELETE /api/users/[id]/roles/[assignmentId]`) et `POST /api/invitations`.
  Le cookie
  `saas_access` est converti en `Authorization: Bearer` ; sans cookie →
  `401` sans appel ; `401` amont → purge du cookie ; panne → `503` générique ;
  réponse inexploitable → `502`. Les listes et fiches sont **assainies**
  (aucun jeton, hachage ni champ inconnu) ; la réponse de `POST /api/invitations`
  ne relaie **jamais** `invitation_token` (l'e-mail est envoyé par l'API après
  commit, `invitation_email_sent` est relayé) ; corps d'invitation limité à
  `{ email, role_code, expires_in_hours }` ; identifiant non UUID → `404`
  `USER_NOT_FOUND` sans appel ; `409 LAST_ACTIVE_ADMIN` relayé sans purge.
  **Rôles attribués (US-03-06)** : la réponse `GET /api/users/{id}/roles` est
  assainie (`assainirRoleAttribution` : rejette toute permission `saas.*` et
  tout code de rôle SaaS réservé, vérifie `custom_role_id` nul pour un rôle
  système, cohérence `scope`/`scopes`, champs inconnus éliminés ; réponse
  incohérente → `502`) ; le corps `POST` est limité à 16 384 caractères (`413`
  « La requête est trop volumineuse. »), doit être un objet JSON strict (`400`
  « La requête n'est pas un document JSON valide. ») ne portant que
  `role_code` **ou** `custom_role_id` (pas les deux, `400`) et des `scopes`
  `{ type, id }` validés (`type` parmi les six, `id` nul ou UUID) — tout
  champ supplémentaire est ignoré sans être relayé ; identifiants non UUID →
  `404 USER_NOT_FOUND` / `404 ASSIGNMENT_NOT_FOUND` sans appel ; les erreurs
  métier (`403 PRIVILEGE_ESCALATION`, `403 FORBIDDEN`, `404`, `409`, `422`)
  sont relayées sans purge ; panne amont → `503` générique
  (« La gestion des rôles du membre est momentanément indisponible. » sans
  fuite du corps brut).
- **Client** : `web/src/lib/api/utilisateurs.ts` (types et appels, dont
  `listerRolesUtilisateur`, `attribuerRoleUtilisateur`,
  `retirerRoleUtilisateur`), `web/src/lib/roles/portee.ts` (libellés des
  types de portée), `web/src/features/roles/cibles.tsx` (`PorteeNommee`,
  `ChoixCible`),
  `web/src/features/utilisateurs/messages-utilisateurs.ts` (messages sans
  exposer le corps brut du serveur), `badge-statut-utilisateur.tsx`
  (`StatusBadge` : Invité / Actif / Désactivé / Archivé), `liste-utilisateurs.tsx`,
  `formulaire-invitation.tsx`, `fiche-utilisateur.tsx`,
  `dialogue-attribution-role.tsx`.
- **Liste (UX-IAM-01)** : `DataTable` des membres (e-mail, statut, rôle,
  dernière connexion, actions) avec filtre de statut et carte mobile ; section
  « Invitations en attente » (e-mail, code de rôle, expiration — jamais de
  jeton) avec état vide ; bouton « Inviter un utilisateur » →
  `/administration/utilisateurs/inviter` ; « Ouvrir la fiche » →
  `/administration/utilisateurs/{id}` ; états session expirée (`401` →
  `/connexion`), accès non autorisé (`403 FORBIDDEN`) et panne réessayable.
- **Invitation (UX-IAM-02)** : formulaire e-mail + rôle (rôles système et rôles
  personnalisés **actifs** du tenant ; les inactifs sont exclus ; repli si le
  catalogue des rôles personnalisés est indisponible `503`) + durée
  d'expiration (heures), validation client, aperçu du rôle choisi, succès
  (avertissement si `invitation_email_sent: false` : invitation en attente mais
  e-mail non envoyé), aucune valeur de jeton affichée, `422` mappé par champ,
  `401` → session expirée ; après succès le formulaire est réinitialisé et
  navigation possible vers la liste.
- **Fiche (UX-IAM-03)** : en-tête (e-mail, badge de statut, badge
  « Propriétaire » pour le propriétaire, membre depuis, dernière connexion,
  créé le) ; onglets `role="tab"` Rôles / Sessions / Audit (Sessions par
  défaut). Onglet Sessions : `DataTable` (appareil, badge « Session actuelle »,
  agent, IP, créée le, dernière activité, expire le) + bouton « Révoquer toutes
  les sessions ». Onglet Rôles (US-03-06, chargé à la première ouverture de
  l'onglet par `GET /api/users/{id}/roles`, messages d'état « Chargement des
  rôles du membre… », « Accès non autorisé » sur `403`, `ErrorState` réessayable
  sur panne, session expirée ramenée à la connexion) : liste `ul`
  `aria-label="Rôles attribués au membre"` de cartes `article`
  `data-slot="role-attribution"` (nom du rôle, `<code>` du code, badges
  « Rôle système »/« Rôle personnalisé », « Secondaire uniquement », « Rôle
  désactivé », portée effective `PorteeNommee` — « Établissement » ou cibles par leur nom —,
  portée, attribué le, auteur ; bouton destructif « Retirer le rôle » par
  carte ouvrant un `ConfirmDialog` « Retirer ce rôle » qui rappelle l'effet
  immédiat et l'audit, `DELETE` puis rechargement silencieux et message
  `role="status"` « Rôle « … » retiré. Le retrait est effectif
  immédiatement. ») ; état vide « Aucun rôle attribué » ; note propriétaire
  (il détient l'ensemble des permissions en plus des rôles attribués) ; bouton
  « Attribuer un rôle » ouvrant le dialogue `DialogueAttributionRole`
  (`web/src/features/utilisateurs/dialogue-attribution-role.tsx`, `Dialog`
  plein écran mobile) : choix du rôle système ou personnalisé actif (chargé
  via `/api/roles` et `/api/roles/custom`), portée — « Établissement » ou
  portée restreinte par type de cible (identifiant UUID facultatif) — ou, pour
  un rôle personnalisé restreint, cases à cocher des cibles couvertes dans la
  limite de la portée du rôle, avertissement « Secondaire uniquement »
  lorsqu'un rôle `secondary_only` est choisi, aperçu du bénéficiaire, du rôle
  et de la portée annoncée, validation locale, erreurs serveur traduites par
  `messageErreurAttributionRole` (`PRIVILEGE_ESCALATION`, `ROLE_NOT_APPLICABLE`,
  `ROLE_ALREADY_ASSIGNED`, `ROLE_INACTIVE`, `USER_STATE_INVALID`,
  `ROLE_NOT_FOUND`, `VALIDATION_ERROR`…, sans corps brut), succès en
  `role="status"` « Rôle « … » attribué. L'attribution prend effet
  immédiatement. » puis rechargement silencieux ; `?role=<code>` présélectionne
  le rôle dont le code correspond (système ou personnalisé) ; le bouton est
  désactivé pour un membre non
  actif ; onglet Audit : description de l'historique complet des changements
  d'accès et bouton « Consulter le journal d'audit » →
  `/administration/audit?cible=<user_id>` (journal filtré sur ce membre,
  **US-03-07**). Actions : « Désactiver le compte » (désactivé si
  déjà désactivé ou archivé) et « Archiver le compte » (désactivé si déjà
  archivé), chacune derrière un `ConfirmDialog` ; l'archivage exige la saisie
  **exacte** de l'e-mail du compte (`confirmationText`). `409 LAST_ACTIVE_ADMIN`
  affiché dans le dialogue sans le fermer ; succès en `role="status"` :
  « Compte désactivé. N sessions ont été révoquées immédiatement. »,
  « Compte archivé. L'historique et l'audit sont conservés. » ; révocation des
  sessions avec message « Sessions révoquées. … » et rechargement de la liste ;
  `401` pendant une action → session expirée ; `404 USER_NOT_FOUND` → état
  « Utilisateur introuvable » + retour à la liste. Le dialogue de révocation
  des sessions est distinct de celui des sessions de `/compte/sessions`
  (autrui).
- **Limites** : les endpoints utilisateurs et d'attribution exigent les
  permissions `user.read`, `user.create`, `user.disable`,
  `user.session.revoke` et `role.assign` (résolues par `charger_droits_acteur`
  depuis US-03-06 : un propriétaire les détient toutes, un membre non
  propriétaire seulement par ses rôles attribués) ; l'onglet Audit renvoie au
  journal d'audit `/administration/audit?cible=<user_id>` (US-03-07) ;
  l'établissement n'a pas encore d'écran pour
  configurer ses niveaux d'enseignement (`GET/PUT
  /api/v1/tenant/education-levels` n'a pas de BFF ni d'écran web dédié : un
  administrateur ne peut pas encore activer le secondaire depuis l'interface,
  ce qui condamne en pratique l'attribution des rôles secondaire-only aux
  appels API) ; le dialogue d'attribution n'offre qu'une cible facultative par
  type pour une portée restreinte sur un rôle système ; le filtre de rôle de la
  liste ne distingue que propriétaire / membre pour l'instant.

### 8.15 Journal d'audit (UX-IAM-07 — `/administration/audit`, US-03-07, US-18-03)

- **Route** : `web/src/app/administration/audit/page.tsx` (composant serveur
  Next 16, `searchParams` résolus en `Promise` ; paramètre `?cible=<uuid>` lu
  dans un composant enveloppé de `<Suspense>` et transmis à `JournalAudit` —
  un identifiant non UUID est ignoré).
- **Relais BFF** (`web/src/lib/auth/bff-audit.ts`) : `GET /api/audit` →
  `GET /api/v1/audit/events` et `GET /api/audit/export` →
  `GET /api/v1/audit/events/export`, mêmes garde-fous que les autres relais
  (cookie `saas_access` → `Authorization: Bearer`, sans cookie → `401` sans
  appel, `401` amont → purge des cookies, panne amont → `503`
  `SERVICE_UNAVAILABLE` générique sans fuite du corps brut, réponse
  inexploitable → `502`). **Liste blanche stricte** des paramètres transmis :
  `action`, `result`, `actor_user_id`, `resource_type`, `resource_id`,
  `target_user_id`, `from`, `to`, `page`, `page_size` (les clés inconnues ou
  les valeurs de plus de 128 caractères sont ignorées ; aucune donnée
  sensible — ni e-mail, ni recherche plein texte — ne transite dans les
  filtres). La liste est **assainie** (`assainirEvenementAudit` : champs `id`,
  `created_at`, `action`, `resource_type` obligatoires non vides,
  `result` limité à `success`/`failure`/`refused`, `actor_user_id`/
  `resource_id`/`request_id`/`ip_address`/`device` chaînes ou nuls,
  `actor_email` chaîne ou nul, `before_data`/`after_data` objets JSON stricts
  ou nuls, `metadata` objet JSON strict ; pagination entière `page ≥ 1`,
  `page_size ≥ 1`, `total ≥ 0`, `total_pages ≥ 0`), tout champ supplémentaire
  est éliminé. L'export n'est relayé que si le corps `200` commence par
  l'en-tête CSV enrichi attendu (BOM UTF-8 compris), avec
  `Content-Type: text/csv; charset=utf-8`,
  `Content-Disposition: attachment; filename="journal-audit.csv"` et
  `Cache-Control: no-store` ; `403 FORBIDDEN`, `422 VALIDATION_ERROR` et `422
  EXPORT_TOO_LARGE` sont relayés tels quels.
- **Client** : `web/src/lib/api/audit.ts` (`listerEvenementsAudit`,
  `exporterEvenementsAudit`, `construireParametresAudit`, `EchecAppel` sans
  exception, `TAILLE_PAGE_AUDIT = 20`, `ENTETE_EXPORT_AUDIT` enrichi),
  `web/src/features/audit/actions-audit.ts` (libellés français des actions,
  résultats et types de ressource audités, repli sur le code brut pour une
  action inconnue), `web/src/features/audit/messages-audit.ts` (messages sans
  corps brut), `web/src/features/audit/journal-audit.tsx`.
- **Écran** : en-tête « Administration › Journal d'audit », bouton « Retour à
  mon espace », section « Filtres » (`Select` d'action, de résultat et de type
  de ressource, champs « Acteur (identifiant) » et « Ressource (identifiant) »
  validés en UUID, `DateField` « Du » / « Au » bornés l'un par l'autre,
  validation locale `fin ≥ début`, boutons « Appliquer les filtres »,
  « Réinitialiser » et « Exporter en CSV »), puce « Membre ciblé : `<uuid>` »
  avec « Retirer ce filtre » lorsque `?cible=<uuid>` est présent ; mention
  « Journal en lecture seule : aucune entrée ne peut être modifiée ni
  supprimée. Chaque export CSV est lui-même enregistré dans le journal. » ;
  `DataTable` (Date « le … à … » en `Africa/Kinshasa`, Acteur, Action avec
  libellé + `<code>` du code brut, Résultat via `StatusBadge`, Cible, Rôle /
  portée, Request ID ; cartes en lecture seule sous 768 px ; bouton « Détail »
  par ligne ouvrant un dialogue `Dialog` « Détail de l'événement » avec date,
  acteur, action, résultat, type et identifiant de ressource, cible, rôle,
  portée, Adresse IP, Appareil, Request ID, sections « Valeurs avant » /
  « Valeurs après » (JSON qui ne contient que les valeurs autorisées, déjà
  masquées à l'écriture) et métadonnées JSON en `<pre>` ; aucune action de
  création, modification ou suppression) ; pagination serveur étiquetée
  `aria-label="Pagination du journal d'audit"` (Précédent / « Page X sur Y » /
  Suivant, affichée si `total_pages > 1`). Export : téléchargement d'un Blob
  `journal-audit.csv` (nom issu du `Content-Disposition` si présent), bandeau
  `role="status"` « Export CSV généré (N entrées). », puis rechargement de la
  liste pour faire apparaître l'entrée `audit.exported` ; erreurs d'export en
  bandeau `role="alert"` (dont « L'export est limité à 5 000 entrées ; affinez
  les filtres avant de réessayer. ») sans jamais afficher le message brut du
  serveur. États : chargement (`role="status"` « Chargement du journal
  d'audit… »), session expirée (`401` → alerte + « Se connecter » vers
  `/connexion`), accès non autorisé (`403 FORBIDDEN` → alerte « Accès non
  autorisé » invitant à contacter l'administrateur), panne réessayable
  (`ErrorState` avec `requestId` et « Réessayer »).
- **Navigation** : l'onglet Audit de la fiche utilisateur
  (`fiche-utilisateur.tsx`) ouvre `/administration/audit?cible=<user_id>`,
  préfiltré sur `target_user_id`.
- **Limites** : la permission requise est `audit.read` (le catalogue 0012 ne
  contient pas de permission `audit.export` distincte : l'export exige la même
  permission que la consultation) ; les filtres exposés à l'écran couvrent
  période, acteur, action, type de ressource, identifiant de ressource,
  résultat et membre ciblé (`?cible=`) — le relais BFF accepte aussi
  `page_size` pour les appels directs ; l'écran affiche l'IP, l'appareil et
  les valeurs avant/après autorisées ; `result` est dérivé du suffixe de
  l'action (pas de colonne dédiée) ; l'export est synchrone et plafonné à
  5 000 entrées ; un acteur qui n'est plus membre apparaît par son identifiant
  (`actor_email` nul, acteur « Système » si aucun acteur).

### 8.16 Provisionnement d'un établissement (UX-PLAT-01 — `/plateforme/etablissements/nouveau`, US-05-01)

- **Route et composants** : `web/src/app/plateforme/etablissements/nouveau/page.tsx`
  (composant serveur Next 16, titre « Créer un établissement ») et
  `web/src/features/plateforme/formulaire-provisionnement.tsx`
  (`FormulaireProvisionnement`, composant client).
- **Relais BFF** (`web/src/lib/auth/bff-plateforme.ts` et
  `web/src/app/api/platform/tenants/route.ts`) : `POST /api/platform/tenants`
  → `POST /api/v1/platform/tenants`, cookie `saas_access` →
  `Authorization: Bearer`, sans cookie `401` sans appel, purge des cookies sur
  `401` amont, `Cache-Control: no-store`, liste blanche de la saisie (`name`,
  `establishment_type`, `country`, `domain`, `initial_admin_email`,
  `expires_in_hours` ; corps invalide `400`, trop volumineux `413`), erreurs
  métier `403`/`409`/`422` relayées, panne amont `503` générique sans fuite du
  corps brut, réponse `201` assainie et **`invitation_token` retiré** (jamais
  renvoyé au navigateur), réponse inexploitable `502` (`status` autre que
  `configuration`, `is_initial_admin` non vrai, type inconnu).
- **Client** : `web/src/lib/api/plateforme.ts` (`creerTenant` sans exception),
  `web/src/features/plateforme/messages-plateforme.ts` (traduction des codes
  stables sans message brut).
- **Écran** : champs « Nom de l'établissement », « Type d'établissement »
  (Maternelle, Primaire, Secondaire, Mixte), « Pays » (ISO alpha-2, deux
  caractères, normalisé en majuscules), « Domaine », « Adresse e-mail de
  l'administrateur initial » et « Durée de validité de l'invitation » (24 h,
  72 h par défaut, 168 h) ; validation locale sans appel API sur saisie
  invalide ; section « Aperçu du provisionnement » ; succès
  `role="status"` « Établissement créé en configuration » avec nom, code,
  domaine et invitation (date d'expiration, adresse) — le jeton n'est jamais
  affiché et une note indique qu'il est transmis uniquement par e-mail ; si
  l'e-mail n'a pas pu être envoyé, alerte `role="alert"` sans annuler la
  création ; bouton « Créer un autre établissement » ; `403` → alerte « Accès
  non autorisé » ; `401` → alerte de session expirée et « Se connecter »
  vers `/connexion`.
- **Limites** : la page n'est pas reliée à la navigation de l'espace
  établissement (accès réservé à la plateforme) ; la session appelante reste
  une session tenant portant `saas.tenant.approve` (FR-SAAS-011) ; le jeton
  n'étant pas renvoyé au navigateur, la transmission repose entièrement sur
  l'e-mail (`invitation_email_sent: false` signale l'échec sans réémission
  automatique).

### 8.17 Cycle de vie d'un établissement (UX-PLT-04 — `/plateforme/etablissements`, US-05-02)

- **Route et composants** : `web/src/app/plateforme/etablissements/page.tsx`
  (composant serveur Next 16, titre « Établissements de la plateforme ») et
  `web/src/features/plateforme/liste-etablissements.tsx`
  (`ListeEtablissements` et `CarteEtablissement`, composants clients).
- **Relais BFF** (`web/src/lib/auth/bff-plateforme.ts`,
  `web/src/app/api/platform/tenants/route.ts` et
  `web/src/app/api/platform/tenants/[tenantId]/[action]/route.ts`) :
  `GET /api/platform/tenants` → `GET /api/v1/platform/tenants` et
  `POST /api/platform/tenants/{tenantId}/{action}` →
  `POST /api/v1/platform/tenants/{id}/{action}` ; identifiant UUID et action en
  liste blanche (`activate`, `suspend`, `reactivate`, `archive`) sinon `404
  TENANT_NOT_FOUND`; saisie `{reason}` assainie (corps invalide `400`, motif
  hors 5–500 caractères `400`, trop volumineux `413`) ; cookie `saas_access` →
  `Authorization: Bearer`, sans cookie `401` sans appel, purge des cookies sur
  `401` amont, `Cache-Control: no-store`, erreurs métier relayées, panne amont
  `503` générique sans fuite du corps brut, réponse `200` inexploitable `502`.
- **Client** : `web/src/lib/api/plateforme.ts` (`listerTenants`,
  `changerStatutTenant`, sans exception),
  `web/src/features/plateforme/messages-plateforme.ts` (libellés de statut et
  traduction des codes stables sans message brut).
- **Écran** : chargement de la liste, compteur d'établissements et bouton
  « Créer un établissement » vers `/plateforme/etablissements/nouveau` ; chaque
  carte affiche nom, code, domaine, badge de statut et dates ; actions
  disponibles par statut (Activer/Archiver en `configuration`/`pending`,
  Suspendre/Archiver en `active`/`past_due`, Réactiver/Archiver en `suspended`,
  aucune en `archived` avec mention « écritures interdites et données
  conservées ») ; formulaire avec sélection de transition et motif obligatoire
  (validation locale 5 à 500 caractères avant tout appel) ; succès
  `role="status"` avec nouveau statut et nombre de sessions révoquées ; erreurs
  métier `role="alert"` traduites ; `403` → « Accès non autorisé » ; `401` →
  alerte de session expirée et « Se connecter » vers `/connexion` ; panne →
  « Liste indisponible » avec « Réessayer ».
- **Limites** : la page n'est pas reliée à la navigation de l'espace
  établissement (accès réservé à la plateforme) ; la session appelante reste
  une session tenant portant une permission globale (FR-SAAS-011) ; pas de
  restauration d'un établissement archivé ni de purge de données dans cet
  écran ; le motif est conservé uniquement dans l'audit.

## 9. Vérifications (tests)

Backend (sans Docker : unitaires ; avec PostgreSQL : `--include-ignored`) :

```bash
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
DATABASE_URL="postgres://saas:saas_dev_password@localhost:5433/saas_etablissement" \
  cargo test --workspace --all-targets -- --include-ignored
```

| Test | Fichier | Ce qu'il prouve |
|---|---|---|
| Politique de mot de passe (5), invitations/jetons (4), clé de limitation (2), jeton de vérification d'e-mail (1), vérification avec hachage factice (1), empreinte du mot de passe haché (1) | `backend/crates/iam/src/{password,invitation,login,email_verification}.rs` | longueur 12–128, lettre + chiffre, Argon2id (`$argon2id$`, sels distincts, vérification), normalisation e-mail, format `role_code`, jeton préfixé tenant + SHA-256, jeton mal formé rejeté, clé `login_throttle_key` = SHA-256 de `login:<email>` (64 hex, sans e-mail en clair, déterministe et distincte selon l'adresse), jeton de vérification opaque (64 hex, hash SHA-256 distinct du brut, distinct à chaque émission), `verify_password_or_dummy` ne renvoie jamais `true` sans hash Argon2id valide, l'empreinte suit le haché sans le contenir |
| Jetons de session et de sélection (unitaire) | `backend/crates/iam/src/session.rs`, `backend/crates/socle/src/session_tests.rs` | jeton d'accès HS256 (champs `typ: "access"`, `sub`, `sid`, `tenant_id`, `ver`, `jti`, `iat`, `exp`), ticket de sélection (`typ: "tenant_selection"`, `sub`, `jti`, `exp`), tickets MFA (`typ: "mfa_challenge"`, `typ: "mfa_enrollment"`) et jeton de step-up (`typ: "step_up"`, `sub`, `sid`, `tenant_id`) signés/vérifiés et **cloisonnés** (aucun type interchangeable avec accès, sélection ou l'autre), altération/expiration rejetées, ticket sans empreinte du mot de passe refusé, jeton de rafraîchissement opaque 64 hex + hash SHA-256 distinct du brut, validation du format (64 hex minuscules uniquement), configuration `AuthConfig` (secret ≥ 32 caractères, secret trop court refusé, `AUTH_MFA_ENCRYPTION_KEY` facultative mais ≥ 32 caractères si fournie) ; `POST /api/v1/auth/refresh` : corps manquant/vide/non chaîne `422`, format invalide (longueur, majuscules, non hex, JWT) `401` avant toute base, format valide atteint la base |
| MFA TOTP (unitaire, US-02-08) | `backend/crates/iam/src/mfa.rs` | base32 (encode/decode réciproques), vecteurs de test RFC 6238 (SHA1), vérification ±1 pas et refus d'un code invalide ou expiré, secret 160 bits et 10 codes de secours aléatoires `XXXXX-XXXXX`, normalisation (casse/tirets/espaces) et hachage SHA-256, URI `otpauth://` complète et encodée (`issuer`, `algorithm=SHA1`, `digits=6`, `period=30`), chiffrement AES-256-GCM authentifié (nonce aléatoire, mauvaise clé refusée, format `v1:`), clé dérivée exigeant ≥ 32 caractères |
| Requêtes MFA invalides et jeton de step-up (unitaire HTTP) | `backend/crates/socle/src/mfa_tests.rs` | sans jeton de session, `GET /auth/mfa` et `POST /auth/step-up` → `401 SESSION_INVALID` avant toute base ; validation `422` de `step-up` (moyens multiples, `action` trop longue), `step-up` sans cookie/validation, `valider_jeton_step_up` accepte un jeton signé de même `sub`/`sid`/`tenant_id` et refuse jeton absent, d'une autre session, d'un autre utilisateur, d'un autre établissement, mal signé ou expiré (`401 STEP_UP_REQUIRED`) |
| MFA TOTP : enrôlement, connexion, rôles sensibles, limitation et step-up (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/mfa_tests.rs` | `app_rw` sans accès direct aux 4 tables MFA (`42501`) ; `enroll` → secret chiffré en base (`v1:`, jamais en clair), `manual_key`/`otpauth_uri`/`issuer`/`account_name`, audit `iam.mfa_enrollment_started` ; `confirm` → `enabled_at`/`last_used_step`, 10 codes de secours hachés (le clair n'est jamais stocké), `iam.mfa_enabled`, codes renvoyés une seule fois, rejeu du même code refusé (`replay`), `MFA_CODE_INVALID` sur code invalide, `MFA_ALREADY_ENABLED`, `MFA_ENROLLMENT_NOT_FOUND` ; connexion → `mfa_required` + `mfa_ticket` sans session, `verify` par code TOTP ou code de secours (consomme le défi, pas de second essai), code de secours usé refusé, ticket expiré/inconnu `MFA_TICKET_INVALID`, `iam.login_succeeded`/`iam.session_created` avec `mfa`, audit `iam.mfa_verified` ; rôle sensible (`SUPER_ADMIN` ou propriétaire) sans MFA → `mfa_enrollment_required`, `enroll`/`confirm` par ticket puis session scopée ou sélection, pas d'accès sans MFA ; limitation progressive partagée `confirm`/`verify`/`step-up` (429 + `Retry-After`, audit `rate_limited`), `AUTH_MFA_ENCRYPTION_KEY` absente → `503 MFA_UNAVAILABLE` ; `step-up` accepté par mot de passe, code TOTP ou code de secours, mauvais mot de passe `STEP_UP_FAILED`, `MFA_NOT_ENABLED` sans MFA, jeton émis valable 5 min lié à la session, audits `iam.step_up_granted`/`iam.step_up_failed` (sans mot de passe ni code) ; depuis une session, ajouter un second facteur demande une identité confirmée ; comptable et promoteur l'activent à leur prochaine connexion ; un code ne confirme une identité qu'après une connexion qui l'a demandé (`MFA_FIRST_LOGIN_REQUIRED`) |
| Rafraîchissement rotatif et réutilisation (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/auth_refresh_tests.rs` | `app_rw` sans accès direct à `session_refresh_history` (`42501`) ; rotation `refresh1 → refresh2` (`200`, mêmes champs que la session ouverte, nouveaux jetons distincts, `refresh_expires_in` restant, hash courant = SHA-256(refresh2), `version = 1`, ancien hash dans l'historique, audit sans jeton ni e-mail) ; seconde rotation et historique ordonné ; réutilisation d'un ancien jeton `401` générique → session `revoked` (`revoked_reason = 'refresh_token_reuse'`, `version + 1`, hash courant inchangé), jeton d'accès associé et jeton courant refusés immédiatement, **autre session (autre famille) non affectée**, audit unique `iam.session_revoked` (`reason: "refresh_token_reuse"`) ; réutilisation répétée ou jeton inconnu → `401` sans nouvel audit ; session déconnectée, compte désactivé, appartenance ou établissement inactif → `401` immédiat au rafraîchissement comme sur `/session`, aucune écriture ni jeton émis |
| Invitation et activation de bout en bout (HTTP + PostgreSQL) | `backend/crates/socle/src/iam_tests.rs` | absence d'en-têtes `401` ; appelant non membre `403` ; tenant suspendu `403 TENANT_INACTIVE` ; validation `422` ; création `201` (e-mail normalisé, `token_hash = SHA-256(jeton)`, `invited_by`, audit avec e-mail masqué et sans jeton) ; mot de passe faible `422` sans création de compte ; acceptation `200` (`account_created: true`, hash Argon2id vérifiable, appartenance active, audit, rejeu `404`) ; non-énumération à la création pour compte existant/inconnu ; acceptation par un compte existant (`account_created: false`, hash inchangé, **deux appartenances actives** dans deux tenants) ; doublon d'appartenance active `409` et `23505` en base ; ré-invitation qui révoque l'ancienne invitation ; invitation expirée `404` + statut `expired` ; jeton altéré `404` sans fuite ; compte désactivé `403` sans modification du hash ; `app_rw` sans privilège direct sur `users`/`tenants`/`login_throttles` (`42501`) |
| Connexion e-mail + mot de passe (HTTP + PostgreSQL) | `backend/crates/socle/src/auth_tests.rs` | `app_rw` sans accès direct à `login_throttles` (`42501`) ; validation `422` ; adresse inconnue et mot de passe erroné → **même** `401 INVALID_CREDENTIALS` (même code et même message) ; audit `iam.login_failed` avec `email_masked` sans e-mail en clair ni mot de passe ; compte `disabled` (mot de passe erroné → `401`, correct → `403 ACCOUNT_DISABLED`) sans mise à jour de `last_login_at` ; établissement suspendu seul → `403 TENANT_INACTIVE` ; compte sans appartenance → `403 NO_ACTIVE_MEMBERSHIP` sans ligne d'audit ; succès multi-établissements `200` (seuls les établissements **actifs**, triés par nom, aucun hash ni jeton dans la réponse), `iam.login_succeeded` dans chaque tenant actif et pas dans le suspendu, `last_login_at` renseigné, compteur supprimé ; barème : 4 échecs → `401` sans verrou, 5e → `429` + `Retry-After` 1–5 s, bon mot de passe pendant le verrou → `429` audité `rate_limited` sans incrément, 6e échec → `Retry-After` 6–10 s, 7e → 11–20 s, succès après déverrouillage ; adresse inconnue limitée de la même façon (clé hachée, sans e-mail en clair) ; compteur réinitialisé après 1 h sans échec |
| Vérification d'e-mail (HTTP + PostgreSQL) | `backend/crates/socle/src/email_verification_tests.rs` | `app_rw` sans accès direct à `email_verifications` (`42501`) ; accepter une invitation vérifie l'adresse sans second message ; une demande envoie le lien (capture en mémoire du port `TransportEmail`, un message vers l'adresse normalisée, lien `/verifier-email?token=` avec jeton de 64 hex) ; en base seul `token_hash = SHA-256(jeton)` est stocké, non consommé, expiration à 24 h (± 1 h), `email_verified_at IS NULL` ; audit `iam.email_verification_sent` (`reason: "resend"`, `email_masked`, sans jeton ni e-mail en clair) ; jeton absent `422`, jeton inconnu `404 EMAIL_VERIFICATION_TOKEN_INVALID`, jeton valide `200 { verified: true }` (compte vérifié + jeton consommé + audit `iam.email_verified`), rejeu `404` ; jeton échu `410 EMAIL_VERIFICATION_TOKEN_EXPIRED` sans vérification, rejeu `404` ; renvoi sur adresse normalisée `202` + nouvel e-mail + audit `reason: "resend"` ; un second renvoi invalide le jeton précédent (`404`) et le nouveau vérifie ; adresse inconnue, compte déjà vérifié ou désactivé → `202` au même message et **aucun** nouvel e-mail ; adresses invalides `422` ; acceptation par un compte existant déjà vérifié → `account_created: false`, `password_set: false`, aucun e-mail |
| Sessions, choix et bascule (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/auth_session_tests.rs` | `app_rw` sans accès direct à `sessions` (`42501`) ; connexion multi-appartenances → `selection_required: true`, ticket court, aucun jeton de session, aucune ligne `sessions` ; connexion mono-appartenance → session ouverte (`access_token`, `refresh_token`), ligne `sessions` (`status active`, `version = 1`, `refresh_token_hash = SHA-256(refresh)`), audit `iam.session_created` (`method: "password"`) ; `select-tenant` avec ticket valide → session scopée sur le tenant choisi, audit `method: "tenant_selection"` + `selection_ticket_jti` ; `select-tenant` vers un tenant non autorisé → `403 TENANT_NOT_AUTHORIZED` même avec un `tenant_id` valide et un ticket valide, aucune session créée ; ticket expiré/invalide ou jeton d'accès utilisé comme ticket → `401 SELECTION_TICKET_INVALID` ; `GET /session` avec le jeton d'accès → contexte du tenant ; `switch-tenant` → ancienne session `revoked` (`revoked_reason: "tenant_switch"`, version + 1) et nouvelle session dans le tenant cible, ancien jeton refusé en `401 SESSION_INVALID`, audit `iam.session_revoked` dans l'ancien tenant et `iam.session_created` (`method: "tenant_switch"`, `previous_tenant_id`, `previous_session_id`) dans le nouveau ; bascule vers le même tenant `422` ; bascule non autorisée `403` + audit `iam.tenant_switch_refused` dans le tenant courant, session courante toujours active ; `logout` → `204`, session `revoked` (`reason: "logout"`), audit `iam.session_revoked`, rejeu `204` sans second audit, jeton refusé ensuite ; appartenance ou compte ou établissement désactivé → jeton refusé immédiatement (`401 SESSION_INVALID`) sans attendre l'expiration ; `verifier_fonctions_iam` couvre les quatre fonctions de session et `iam_rafraichir_session` |
| Rafraîchissement rotatif (web, BFF) | `web/tests/unit/refresh-proxy.test.ts` | `POST /api/auth/refresh` : rotation des cookies `saas_access`/`saas_refresh` (`Max-Age` issus de la réponse), corps assaini sans jeton, sans cookie → `401` + purge sans appel API, `401` de l'API → `401` générique + purge, API injoignable → `503` sans purge, réponse `200` inexploitable → reconnexion forcée + purge ; `GET /api/auth/session` : rafraîchissement transparent quand l'accès est absent (cookie expiré) ou rejeté `401` (enchaînement refresh → session avec le nouvel accès), refus du rafraîchissement → `401` + purge, échec de la relecture après rotation → les cookies rotatifs sont quand même posés, API injoignable → `503` sans purge |
| Appareil et agent (unitaire, US-02-06) | `backend/crates/iam/src/appareil.rs` | normalisation de l'agent (caractères de contrôle supprimés, espaces compactés, borne 512 caractères, vide → `None`), adresse lue au rang du dernier mandataire de confiance, libellé `Navigateur · Système` (Chrome/Windows, Safari/iOS, Firefox/Linux, client HTTP, appareil inconnu) |
| Sessions et appareils (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/auth_sessions_tests.rs` | liste : deux utilisateurs — seules les sessions actives de l'utilisateur authentifié sont renvoyées (celle d'un autre utilisateur absente), appareil, agent, IP (`host(ip_address)`), dates et drapeau `current` conformes au jeton porteur, aucun jeton ni hash dans la réponse, aucune fuite inter-utilisateurs ; révocation ciblée : `204`, session `revoked` (`reason: user_revoked`, `version + 1`), jeton d'accès de la session révoquée et son rafraîchissement refusés immédiatement, liste réduite, audit unique `iam.session_revoked` (`via: account_sessions`) sans jeton ni e-mail, idempotence, tentative sur la session d'un autre utilisateur `204` sans effet, UUID malformé `404 SESSION_NOT_FOUND` ; révocation des autres : `200 { revoked_count: 1 }`, `revoked_reason: user_revoked_others`, session courante toujours valide, audit avec `current_session_id`, second appel `0` ; révocation de sa propre session courante → jeton refusé ensuite ; nouvelle connexion → seule la nouvelle session listée ; entêtes bornés (agent de 1 000 caractères tronqué à 512, `device: "Chrome"`), adresse invalide ignorée (`ip_address` nul), agent absent → « Appareil inconnu », `X-Real-IP` jamais retenu |
| Sessions et appareils (web, BFF) | `web/tests/unit/sessions-proxy.test.ts` | `GET /api/auth/sessions` : liste assainie (champs superflus et hash éliminés), `Authorization: Bearer` issu du cookie, sans cookie → `401` sans appel, `401` de l'API → purge, panne → `503` générique, réponse inexploitable → `502` ; `POST /api/auth/sessions/revoke` : `DELETE` relayé avec `Bearer`, `204`, corps invalide/`session_id` vide → `400`/`422` sans appel, sans cookie → `401`, `401` de l'API → purge, `404 SESSION_NOT_FOUND` relayé ; `POST /api/auth/sessions/revoke-others` : `{ revoked_count }` assaini, sans cookie → `401`, `401` de l'API → purge, compteur inexploitable → `502` |
| Sessions et appareils (web, écran) | `web/tests/unit/sessions-appareils.test.tsx` | liste de l'utilisateur uniquement (2 lignes, aucune session tierce), date/appareil/agent/IP/dernière activité et badge « Session actuelle » (une seule ligne révocable), révocation d'une session après confirmation (corps `{ session_id }`, succès, rechargement, liste à jour, bouton global désactivé), révocation de toutes les autres après confirmation (compteur et message), échec de révocation → dialogue conservé, message générique sans fuite, annulation, révocation globale désactivée sans autre session, session invalide → « Se connecter », liste refusée `401` → session invalide, panne → référence + « Réessayer », retour à `/espace` |
| Jeton de réinitialisation de mot de passe (unitaire, US-02-07) | `backend/crates/iam/src/password_reset.rs` | jeton opaque de 64 hexadécimaux distinct du hash SHA-256 et distinct à chaque émission ; expiration courte (60 min, inférieure à celle du jeton de vérification d'e-mail) |
| Réinitialisation de mot de passe (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/password_reset_tests.rs` | `app_rw` sans accès direct à `password_reset_tokens` (`42501`) ; demande `202` générique et sans énumération (adresse inconnue, compte désactivé) ; e-mail capturé avec lien `/reinitialiser-mot-de-passe?token=` (jeton de 64 hex) ; en base seul `token_hash = SHA-256(jeton)` est stocké, expiration 60 min (± 5 min) ; audit `iam.password_reset_requested` (`email_masked`, `reason: "forgot_password"`) ; validation `422`, jeton inconnu `404`, mot de passe faible `422` sans consommer le jeton ; réinitialisation `200 { reset: true }` (hash Argon2id vérifiable, session révoquée `revoked_reason = 'password_reset'`, audits `iam.password_reset_completed` et `iam.session_revoked` avec `via: "password_reset"`), rejeu `404` ; nouvelle demande invalidant le jeton précédent ; jeton échu `410` sans modification du mot de passe puis `404` au rejeu ; deux établissements actifs et un suspendu → les deux sessions actives révoquées et auditées dans leur tenant (`sessions_revoked: 2`), aucune ligne dans le tenant suspendu, session déjà révoquée non touchée ; même réponse et même délai pour toute adresse, message envoyé après elle ; demandes rapprochées : un seul message, premier lien valable ; tickets d'une connexion commencée avec l'ancien mot de passe refusés (choix d'établissement, enrôlement, second facteur), sans consommer de code |
| Réinitialisation de mot de passe (web, écran) | `web/tests/unit/reinitialisation-mot-de-passe.test.tsx` | extraction du jeton, demande : validation client, e-mail normalisé, confirmation générique, erreur de validation serveur, panne + réessayer ; réinitialisation : jeton absent → lien invalide sans appel, validation client (résumé + champ), bascule d'affichage + force, succès `{ reset: true }` + lien de connexion, `410` expiré, `404` invalide, `PASSWORD_POLICY_VIOLATION` conservant la saisie, panne + réessayer sans perte de saisie |
| Réinitialisation de mot de passe (web, BFF) | `web/tests/unit/reinitialisation-mot-de-passe-proxy.test.ts` | `POST /api/auth/request-password-reset` : relais de `{ email }` seul, `no-store`, corps invalide/trop volumineux, `503`/`502` génériques ; `POST /api/auth/reset-password` : relais de `{ token, password }` seul, erreurs métier relayées, corps invalide/trop volumineux, `503`/`502` génériques |
| MFA TOTP (web, BFF, US-02-08) | `web/tests/unit/mfa-proxy.test.ts` | connexion : relais de `mfa_required`/`mfa_enrollment_required` assainis, sans jeton ni cookie, `no-store` ; `POST /api/auth/mfa/verify` : relais `{ mfa_ticket, code }`/`{ mfa_ticket, recovery_code }`, cookies `saas_access`/`saas_refresh` posés et jetons retirés, corps limité aux champs connus, sélection relayée sans cookie, `429`+`Retry-After` et `401 MFA_CODE_INVALID` relayés, `503` sur panne, `400` sur JSON invalide ; `GET /api/auth/mfa` : cookie → `Bearer`, état assaini, sans cookie `401` sans appel ; `POST /api/auth/mfa/enroll` : cookie → `Bearer`+`{}`, ticket → `{ enrollment_ticket }` sans `Authorization`, champs assainis, sans cookie ni ticket `401` sans appel ; `POST /api/auth/mfa/confirm` : ticket → cookies + `recovery_codes` + `selection_required`, cookie → `{ code }`+`Bearer`, erreurs relayées ; `POST /api/auth/step-up` : `200` → cookie `saas_stepup` (`HttpOnly`, `Path=/api`, `Max-Age=300`) et corps `{ verified, expires_in }` sans jeton, sans cookie `401` sans appel, `STEP_UP_FAILED`/`429` relayés sans cookie |
| MFA TOTP (web, écran, US-02-08) | `web/tests/unit/mfa.test.tsx` | tickets en `sessionStorage` (aller-retour, expiration/corruption purgées, défi et enrôlement) ; `VerificationMfa` : défi expiré sans appel, validation client (vide, non 6 chiffres), vérification TOTP → `/espace` + purge, sélection → `/connexion/etablissement`, bascule code de secours, `MFA_CODE_INVALID` conservé, `MFA_TICKET_INVALID` → expiration + purge, `429`+`Retry-After`, panne + réessayer, annulation ; `ConfigurationMfa` : mode session (état → intro → QR `role="img"` + clé manuelle → validation → confirmation → 10 codes de secours + avertissement → continuer → `/espace`), déjà active, session invalide, mode ticket (sans GET d'état, session ou sélection à la fin), `MFA_CODE_INVALID`/`429`/`MFA_ENROLLMENT_TICKET_INVALID`, panne + réessayer ; `StepUpDialog` : mot de passe, code TOTP, code de secours, `onVerified`, fermeture, erreurs `STEP_UP_FAILED`, `MFA_NOT_ENABLED` (retour mot de passe), `429`+`Retry-After`, panne + réessayer ; `LoginForm` : orientation `mfa_required` → `/connexion/mfa` et `mfa_enrollment_required` → `/mfa/configuration` |
| Transport e-mail (unitaire) | `backend/crates/socle/src/mail.rs` | transport fichier local écrit un fichier lisible (`À:`, `Sujet:`, corps) ; transport journal renvoie une erreur sans envoi ni fuite du destinataire complet ; masquage `a***@domaine` |
| Isolation croisée | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` | `tenant_invitations` et `audit_events` couvertes (identifiant, payload forgé `42501`, `contexte_db`, append-only `UPDATE`/`DELETE` → `42501` sous son propre contexte, lignes intactes côté admin) ; `custom_roles`, `custom_role_permissions` et `custom_role_scopes` couvertes (présence dans `MODULES_EXPOSES`, lecture/`UPDATE`/`DELETE` d'une ligne d'un autre tenant invisibles ou en échec sous RLS, insertion avec `tenant_id` étranger refusée, clé intra-tenant refusée, clé étrangère composite inter-tenant refusée) ; depuis US-03-06, `tenant_education_levels`, `membership_role_assignments` et `membership_role_scopes` couvertes de la même façon (modules `iam.niveaux_education`, `iam.attributions_roles`, `iam.portees_attributions_roles` : lecture d'une ligne d'un autre tenant invisible, `UPDATE`/`DELETE` sans effet, insertion avec `tenant_id` ou clé étrangère d'un autre tenant refusée, cascade depuis l'appartenance ou le rôle personnalisé limitée au tenant) |
| Rôles personnalisés (unitaire HTTP + PostgreSQL, `#[ignore]` → CI, US-03-02, US-03-03, US-03-04) | `backend/crates/socle/src/roles_personnalises_tests.rs` | **session requise** sur les 7 endpoints (`401 SESSION_INVALID` sans jeton, avant toute base) ; **permissions de tenant uniquement** : refus `422` des permissions `saas.*`, inconnues, dupliquées, vides et non chaîne, des codes réservés système/SaaS, des noms de rôle système (insensible à la casse), création `201` assainie (`scope: "tenant"`), `409 ROLE_CODE_TAKEN` sur doublon de code, modification avec code immuable (`422`) et remplacement des permissions, contraintes déclaratives vérifiées en base (FK composite `(permission_code, permission_global)` refusant une permission `saas.*`, `CHECK (permission_global = false)`, unicité `(tenant_id, role_id, permission_code)`, formats de code/nom/description) ; **audit** `iam.role_created`, `iam.role_updated` (`permissions_added`/`permissions_removed`), `iam.role_activated`, `iam.role_deactivated`, `iam.role_deleted` (`was_used`, `used_count`), bascule idempotente sans nouvel audit ; **rôle utilisé** : `used_count` compte les invitations `pending`/`accepted` (révoquées et expirées ignorées), désactivation possible, `DELETE` sans `?confirmer=` → `409 ROLE_IN_USE` (rôle conservé), avec code inexact → `409`, avec code exact → `204` + cascade `custom_role_permissions` ; **isolation inter-tenant** : `404 ROLE_NOT_FOUND` générique pour un rôle d'un autre établissement en GET/PUT/DELETE/activate/deactivate, aucun rôle d'un autre tenant dans `GET /api/v1/roles/custom` ; **portées (US-03-03)** : création des six types (certains avec identifiant, d'autres `null`), JSON `scope: "restricted"` et `scopes` triés dans l'ordre canonique, lignes `custom_role_scopes` en base, détail exposant les portées ; **filtrage serveur** `?scope_type&scope_id` (portée « Établissement » toujours retournée, rôle restreint retourné si la cible couvre la cible demandée — type identique et identifiant identique ou portée de type sans identifiant, taille de liste vérifiée par cible), `422` sur filtre invalide (`tenant`, UUID invalide, `scope_id` sans `scope_type`) ; `PUT` remplace les portées (puis filtre suit la nouvelle portée), `PUT` sans `scopes` réinitialise à « Établissement » ; **10 portées invalides** refusées en `422` sans création (type interdit, inconnu, vide, UUID invalide, doublon, clé supplémentaire, plus de 50 cibles) ; **audit des portées** : `iam.role_scope_updated` émis uniquement quand l'ensemble des cibles change (métadonnées `previous_scopes`, `scopes`, `scopes_added`, `scopes_removed`, `scope_count`), `iam.role_updated` porte `scopes`/`scope_count` même sans changement de portée, `iam.role_created`/`iam.role_deleted` portent `scopes`/`scope_count`, suppression d'un rôle restreint → cascade `custom_role_scopes` ; **contraintes en base** : `CHECK` sur les six types (`scope_type = 'matiere'` → `23514`), unicité `NULLS NOT DISTINCT` (`23505`), clé étrangère composite inter-tenant (`23503`) ; **anti-escalade (US-03-04)** : propriétaire (`is_owner = true`) — `GET /api/v1/permissions` renvoie 91 permissions et `attributable` égal au catalogue trié sans `saas.*`, création `201` d'un rôle restreint (campus précis) avec permissions détenues ; membre non propriétaire — `attributable` vide, `POST` d'un rôle avec `student.read` → `403 PRIVILEGE_ESCALATION` (message exact, `details` `permissions : …` sans code de permission dans le corps, aucun rôle créé), `PUT` d'un rôle existant ajoutant une permission non détenue → `403 PRIVILEGE_ESCALATION`, rôle inchangé, deux lignes d'audit `iam.privilege_escalation_refused` par le membre (création : `resource_id` nul, `permissions_not_held` = permission refusée, `scopes` vide, `scope_exceeded` faux ; modification : `resource_id` du rôle, `permissions` et `permissions_not_held` complets) |
| Portées des rôles (unitaire, US-03-03) | `backend/crates/iam/src/portee.rs` | 7 tests : les six types de portée qui se lisent et s'affichent (`TypePortee::parse`/`as_str`/`libelle_fr`), une portée vide couvre toute ressource du tenant (portée « Établissement »), une portée sans identifiant couvre toutes les entités de son type, une portée sur entité ne couvre que cette entité, plusieurs portées étendent la couverture par union, une ressource hors portée est refusée même avec la permission (`autoriser` → `HorsPortee`, permission manquante → `PermissionManquante`), le filtrage des listes respecte la portée (`portee_couvre_cible`) |
| Anti-escalade (unitaire, US-03-04) | `backend/crates/iam/src/escalade.rs` | 5 tests : un acteur ne peut attribuer que des permissions qu'il détient (écart trié et dédoublonné), une portée Établissement n'est attribuable que par un acteur Établissement, la portée attribuée ne peut pas dépasser celle de l'acteur (même entité précise autorisée ; autre entité, tout le type ou autre type refusés ; couverture par union de cibles ; une seule cible hors portée suffit à refuser), le refus peut cumuler permissions manquantes et portée dépassée, un acteur sans permission ne peut rien attribuer (sauf demande vide) |
| Catalogue RBAC : rôles système et permissions (unitaire, US-03-01) | `backend/crates/iam/src/rbac.rs` | les 106 permissions du PRD § 9.1 sont présentes, uniques, triées et bien formées (91 de tenant + 15 `saas.*`) ; format `domaine.action` strict (segments `[a-z][a-z0-9_]*`, ≥ 2 segments, ≤ 100 caractères, rejet des majuscules, espaces, préfixe/suffixe point, segment vide) ; séparation totale : les 12 rôles système de tenant ne sont jamais des rôles SaaS réservés, `est_role_saas_reserve` n'accepte que `SUPER_ADMIN`/`SUPER_COMPTABLE`, `est_permission_saas` vrai pour toutes les permissions `saas.*` et seulement elles |
| Catalogue RBAC (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/roles_tests.rs` | `app_rw` sans accès direct aux 5 tables du catalogue (`42501`) ; `GET /api/v1/roles` sans session `401 SESSION_INVALID` ; liste des **12 rôles système de tenant** (codes, noms, descriptions, `secondary_only` pour exactement 4 rôles du secondaire, comptes de permissions par rôle conformes à la matrice, `PERSONNEL` avec `permissions: []`, aucun rôle SaaS `SUPER_ADMIN`/`SUPER_COMPTABLE`, aucune permission `saas.*`), cohérence avec `PERMISSIONS_PRD` ; `GET /api/v1/permissions` sans session `401`, catalogue des **91 permissions de tenant** triées, `domain` = premier segment du code, aucune permission `saas.*`, aucune doublon, `attributable` vide pour un membre sans permission (US-03-04) ; `POST /api/v1/invitations` avec `role_code` SaaS (`SUPER_ADMIN`, `SUPER_COMPTABLE`) → `422 VALIDATION_ERROR` sans création d'invitation (et un code de tenant valide reste accepté en `201`) ; contraintes déclaratives : un rôle système de tenant ne peut pas référencer une permission `saas.*` (FK composite + `CHECK`), un rôle SaaS ne peut pas référencer une permission de tenant, `system_roles` refuse un code réservé (`SUPER_ADMIN`/`SUPER_COMPTABLE`, code `23514`), format `permissions` et cohérence `domain`/`is_global` vérifiés (`23514`/`23503`), seules les deux fonctions de lecture `iam_lister_*` exposées au catalogue pour le préfixe `iam_…permission…`/`iam_…roles…` |
| Cycle de vie des membres : liste, fiche, désactivation, archivage, sessions (HTTP + PostgreSQL, `#[ignore]` → CI, US-03-05) | `backend/crates/socle/src/utilisateurs_tests.rs` | `app_rw` sans accès direct aux tables IAM ; les endpoints exigent une session `Bearer` (`401 SESSION_INVALID` sans jeton, avant toute base) ; propriétaire : `GET /api/v1/users` liste membres et invitations `pending` non échues sans jeton ni hachage, `GET /api/v1/users/{id}` renvoie la fiche, uuid inconnu/malformé/autre tenant → `404 USER_NOT_FOUND` identique ; membre non propriétaire → `403 FORBIDDEN` sur tous les endpoints (`user.read`, `user.disable`, `user.session.revoke`) ; désactivation : `suspended`, sessions révoquées (`revoked_reason = 'member_deactivated'`), `sessions_revoked` compté, audit `iam.user_deactivated` (`email_masked`, `previous_status`, `self`), jeton d'accès de la session visée refusé immédiatement, seconde désactivation → `409 USER_STATE_INVALID` ; archivage : `revoked` présenté `archived`, sessions révoquées (`member_archived`), audit `iam.user_archived`, ligne conservée (historique/audit non supprimés), archivage d'un compte déjà archivé → `409 USER_STATE_INVALID` ; garde du dernier administrateur : propriétaire unique ne peut ni se désactiver ni s'archiver (`409 LAST_ACTIVE_ADMIN`, aucun changement d'état ni de session) ; avec un second propriétaire actif, tentative sur l'un d'eux → `200` ; sessions d'un membre : liste assainie (`current`, appareil, agent, IP), révocation `200 { sessions_revoked }` + audit `iam.user_sessions_revoked`, révocation répétée → `0` ; `iam_lister_membres_tenant`, `iam_lire_membre`, `iam_lister_sessions_membre` et `iam_revoquer_sessions_membre` couvertes |
| Cycle de vie des membres (web, BFF) | `web/tests/unit/utilisateurs-proxy.test.ts` | 41 tests — liste et invitations assainies (sans jeton), `Bearer` issu du cookie, sans cookie `401` sans appel, purge sur `401`, panne `503` générique, `403 FORBIDDEN` relayé, réponse inexploitable `502` ; fiche : UUID valide relayé et assaini, UUID invalide `404 USER_NOT_FOUND` sans appel, `404` amont relayé ; désactivation/archivage : relais du corps `{ user, sessions_revoked }`, `409 LAST_ACTIVE_ADMIN` relayé sans purge, UUID invalide `404` sans appel, compteur inexploitable `502` ; sessions : liste assainie, UUID invalide, révocation relayée (compteur seul), `403` relayé, `401` purge ; invitations : liste blanche `{ email, role_code, expires_in_hours }` (trim, `is_owner`/`tenant_id` retirés), `invitation_token` retiré de la réponse, `invitation_email_sent: false` conservé, corps invalides `400`/`400`/`400`/`413` sans appel, sans cookie `401`, `422` relayé, panne `503` avec message dédié, `201` sans `invitation` → `502` ; **rôles attribués (US-03-06)** : `GET`/`POST /api/users/{id}/roles` et `DELETE /api/users/{id}/roles/{assignmentId}` — liste assainie avec `Bearer` et `Cache-Control: no-store`, rejet `502` d'une permission `saas.*`, d'un code de rôle SaaS réservé ou d'une incohérence `scope`/`scopes`/`custom_role_id`, UUID d'utilisateur ou d'attribution invalide `404` sans appel, sans cookie `401` sans appel, purge sur `401` amont, corps `POST` limité à la liste blanche `role_code` ou `custom_role_id` + `scopes` (métadonnées et `assigned_by` ignorés), corps invalides (12 cas, dont `> 16 384` caractères `413`) `400`/`413` sans appel, erreurs métier `403`/`422`/`409` relayées sans purge, `404` relayé, panne amont `500` → `503` générique sans fuite du corps brut, `DELETE` `204` corps vide avec `Cache-Control: no-store`, `502` sur enveloppe inexploitable |
| Cycle de vie des membres (web, écrans) | `web/tests/unit/utilisateurs.test.tsx` | 27 tests — `ListeUtilisateurs` : affichage membres + invitations en attente sans jeton, navigation vers `/administration/utilisateurs/inviter` et la fiche, filtre de statut « Désactivé », état vide des invitations, session expirée → `/connexion`, `403` « Accès non autorisé » puis panne réessayable ; `FormulaireInvitation` : rôles système + personnalisés actifs (inactif exclu), aperçu, corps `POST` `{ email, role_code, expires_in_hours }`, jeton jamais affiché, réinitialisation et navigation, alerte `invitation_email_sent: false`, validation client, `422` mappé sans message brut, catalogue personnalisé `503` → encore utilisable, `401` → session expirée ; `FicheUtilisateur` : en-tête et onglets (Sessions par défaut), navigation retour, désactivation après confirmation (« Compte désactivé. 2 sessions ont été révoquées immédiatement. ») et bouton ensuite désactivé, `409 LAST_ACTIVE_ADMIN` conservant le dialogue, archivage exigeant la saisie exacte de l'e-mail (« Compte archivé. L'historique et l'audit sont conservés. »), révocation de toutes les sessions (succès, rechargement, appels attendus), `401` pendant une action → session expirée, `404 USER_NOT_FOUND` + retour, `403` puis panne réessayable ; **rôles (US-03-06)** : onglet Rôles chargeant `GET /api/users/{id}/roles` à la première ouverture (badges système/personnalisé/secondaire/désactivé, portée, date, auteur), retrait d'un rôle via `ConfirmDialog` puis `DELETE` et rechargement silencieux, attribution d'un rôle personnalisé restreint dans la portée sélectionnée (cases à cocher, validation locale « Sélectionnez au moins une cible couverte par le rôle. », corps `POST` `{ custom_role_id, scopes }`), attribution d'un rôle système en portée restreinte saisie (validation UUID locale, corps `{ role_code, scopes }`), `403 PRIVILEGE_ESCALATION` traduit sans message brut et dialogue maintenu ouvert, `422 ROLE_NOT_APPLICABLE` avec avertissement secondaire, session expirée pendant l'attribution (`401` → « Votre session n'est pas valide. » + « Se connecter »), `403` sur l'onglet Rôles et panne `503` réessayable, note propriétaire et état vide, membre suspendu (« Rôle désactivé », bouton d'attribution désactivé), `?role=SURVEILLANT` ouvrant la fiche sur l'onglet Rôles avec le dialogue prérempli et l'avertissement secondaire |
| Migrations et fonctions | `backend/crates/worker/tests/migrations_integration.rs` | tables `tenant_invitations`/`audit_events` créées et couvertes par RLS + clés composites ; `login_throttles`, `email_verifications`, `password_reset_tokens`, `sessions` (dont colonnes `ip_address`/`user_agent` de la migration 0009), `session_refresh_history`, `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`, `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`, `saas_roles` et `saas_role_permissions`, `custom_roles` et `custom_role_permissions`, `custom_role_scopes` (migration 0014), `tenant_education_levels`, `membership_role_assignments` et `membership_role_scopes` (migration 0016, US-03-06), migration 0018 (US-05-01 : statut `configuration`, colonnes `establishment_type`, `country`, `domain`, `is_initial_admin`) présentes et couvertes par les garde-fous RLS, clés intra-tenant et `MODULES_EXPOSES` ; `verifier_fonctions_iam` : **40** fonctions `SECURITY DEFINER` exécutables par `app_rw` et pas par `PUBLIC` (dont `iam_creer_session` à 8 arguments, `iam_lister_sessions`, `iam_revoquer_autres_sessions`, `iam_preparer_reinitialisation_mot_de_passe`, `iam_consommer_reinitialisation_mot_de_passe`, les neuf fonctions `iam_*` MFA, `iam_lister_permissions_tenant`/`iam_lister_roles_systeme`, les quatre fonctions de cycle de vie des membres de la migration 0015 : `iam_lister_membres_tenant`, `iam_lire_membre`, `iam_lister_sessions_membre`, `iam_revoquer_sessions_membre`, les deux fonctions de provisionnement de la migration 0018 : `iam_permissions_globales_utilisateur`, `iam_creer_tenant_plateforme`, et les deux fonctions de cycle de vie de la migration 0019 (US-05-02) : `iam_lister_tenants_plateforme`, `iam_transitionner_tenant_plateforme`), aucun privilège direct de `app_rw` sur `login_throttles`, `email_verifications`, `password_reset_tokens`, `sessions`, `session_refresh_history`, `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`, `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`, `saas_roles` ni `saas_role_permissions` ; `verifier_modules_isoles` : toutes les tables métier (`tenant_memberships`, `tenant_invitations`, `audit_events`, `custom_roles`, `custom_role_permissions`, `custom_role_scopes`, `tenant_education_levels`, `membership_role_assignments`, `membership_role_scopes`) déclarées dans `MODULES_EXPOSES` |
| Journal d'audit : routes protégées et lecture seule (unitaire HTTP) | `backend/crates/socle/src/audit_tests.rs` (1 test non ignoré) | sans jeton `401 SESSION_INVALID` sur `GET /api/v1/audit/events` et `GET /api/v1/audit/events/export` ; aucune méthode `POST`/`PUT`/`PATCH`/`DELETE` acceptée sur les routes d'audit (`405`/`404`, AC3 lecture seule) ; codes d'action/de ressource validés selon la contrainte SQL et dates calendaires strictes (`audit.rs` tests unitaires) |
| Journal d'audit : filtrage tenant et permission, export audité, plafond et append-only (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/audit_tests.rs` (3 tests PostgreSQL) | `403 FORBIDDEN` pour un membre sans `audit.read`, `200` pour le propriétaire et pour un membre portant `DIRECTEUR` (permission `audit.read`) ; attribution et retrait exposés avec acteur (identifiant + e-mail résolu), cible, rôle, portée, date et `result` (AC1) ; isolation multi-tenant : aucun événement d'un autre établissement, y compris via filtres et filtre `result` (AC2) ; filtres action, résultat, acteur, ressource, cible et période, pagination (`page`, `page_size`, `total`, `total_pages`), `422 VALIDATION_ERROR` des filtres invalides (`result` strictement `success`/`failure`/`refused`, sans export audité) ; détail avant/après/IP/appareil et `result` (US-18-03) ; export CSV enrichi (`200` avec `BOM`, en-tête `resultat`/`ip_address`/`appareil`/`avant`/`apres`, échappement RFC 4180, neutralisation des formules), filtres respectés, `403` sans permission, `422 EXPORT_TOO_LARGE` au-delà de 5 000 entrées sans ligne `audit.exported`, audit `audit.exported` (une ligne par export réussi, `rows` et `filters` dont `result`, aucun contenu exporté) ; `app_rw` ne peut ni `UPDATE` ni `DELETE` `audit_events` (`42501`) |
| Attributions de rôles, gating par permission et niveaux d'enseignement (HTTP + PostgreSQL, `#[ignore]` → CI) | `backend/crates/socle/src/attributions_roles_tests.rs` (4 tests) | attribution d'un rôle système avec portée, liste des rôles attribués (type, code, nom, portée effective, permissions, auteur, date), **retrait effectif immédiat** — le jeton d'accès émis avant le retrait est refusé `403 FORBIDDEN` sur un endpoint à permission dès la requête suivante, sans attendre son expiration —, audits `iam.role_assigned` / `iam.role_removed` (sans e-mail en clair, avec `email_masked`, `assigned_by`, `removed_by`, `self`) ; gating `role.read`/`role.create`/`role.update`/`role.delete` des endpoints `/api/v1/roles`, `/api/v1/permissions`, `/api/v1/roles/custom…` (membre sans rôle → `403 FORBIDDEN`, membre avec rôle personnalisé portant `role.read`/`role.create`/`role.update` → autorisé, propriétaire → autorisé partout) ; règles d'attribution (`404 USER_NOT_FOUND` pour un membre inconnu ou d'un autre établissement, `409 USER_STATE_INVALID` membre non actif, `404 ROLE_NOT_FOUND`, `409 ROLE_INACTIVE`, `409 ROLE_ALREADY_ASSIGNED`, `422 VALIDATION_ERROR` saisie invalide/portée hors rôle personnalisé, `422 ROLE_NOT_APPLICABLE` rôle secondaire-only sans niveau secondaire puis acceptation après activation `PUT /api/v1/tenant/education-levels`, anti-escalade `403 PRIVILEGE_ESCALATION` d'un acteur aux droits restreints par un rôle personnalisé, audit `iam.privilege_escalation_refused`) et retrait (`404 ASSIGNMENT_NOT_FOUND` pour une attribution inconnue ou d'un autre établissement) ; niveaux d'enseignement (`GET` vide par défaut, `PUT` validé et trié dans l'ordre canonique, audit `tenant.education_levels_updated` avec `previous_levels`/`levels`, `409 EDUCATION_LEVEL_IN_USE` si un rôle secondaire-only est attribué, `403 FORBIDDEN` sans `tenant.settings.read`/`tenant.settings.update`) ; les tests `roles_tests.rs`/`roles_personnalises_tests.rs`/`utilisateurs_tests.rs` existants adaptés au gating `role.*` (jetons de propriétaire) |
| Cycle de vie d'un établissement (HTTP + PostgreSQL, `#[ignore]` → CI, US-05-02) | `backend/crates/socle/src/plateforme_tests.rs` (1 test PostgreSQL) | `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` : liste réservée à `saas.tenant.read`, activation motivée `configuration → active`, connexion et opérations métier d'un membre actif, suspension motivée avec révocation de toutes les sessions actives (`tenant_suspended`) et blocage connexion/rafraîchissement/opérations (`401 SESSION_INVALID`, `403 TENANT_INACTIVE`), réactivation sans perte de données ni rétablissement des anciennes sessions, archivage terminal avec révocation (`tenant_archived`) et interdiction des écritures, refus `403`/`404`/`409`/`422`, audit `tenant.activated`, `tenant.suspended`, `tenant.reactivated`, `tenant.archived` avec statut avant/après, motif et sessions révoquées, aucune fuite d'audit vers un autre tenant |
| Provisionnement d'un établissement et de son administrateur initial (unitaire + HTTP + PostgreSQL, `#[ignore]` → CI, US-05-01) | `backend/crates/socle/src/plateforme.rs`, `backend/crates/socle/src/plateforme_tests.rs` (1 test PostgreSQL) | normalisation et validation du domaine (minuscules, point final retiré, format) et génération de code unique sans accents ; `provisionnement_tenant_et_administrateur_initial_audites_et_isoles` : `401` sans session, `403` sans `saas.tenant.approve` (propriétaire ou rôle global sans cette permission), `422` champs manquants ou invalides, création `201` d'un tenant `configuration` avec `establishment_type`/`country`/`domain`, invitation `PROMOTEUR` `pending` `is_initial_admin: true` expirante, domaine dupliqué `409 DOMAIN_ALREADY_USED` sans tenant partiel, aucune donnée d'un autre tenant accessible, audit `tenant.provisioned` et `iam.invitation_created` (e-mail masqué, sans jeton ni hachage), e-mail d'activation, acceptation de l'invitation initiale avec `is_owner = true`, invitation ordinaire reste non propriétaire |

Web :

```bash
cd web
npm run lint && npm run typecheck && npm test && npm run build
```

Nouveaux tests : `tests/unit/password-policy.test.ts`,
`tests/unit/activation.test.tsx` (validation client, succès nouveau compte /
compte existant, double soumission, erreurs métier, panne + réessayer,
référence), `tests/unit/activation-proxy.test.ts` (relais BFF) ;
`tests/unit/email.test.ts` (validation et normalisation d'e-mail, miroir
backend), `tests/unit/connexion.test.tsx` (validation client, bascule
d'affichage du mot de passe, succès avec e-mail normalisé et liste
d'établissements, double soumission, messages génériques sans énumération,
`Retry-After`, compte désactivé + retour au formulaire, établissement inactif /
absence d'appartenance, `VALIDATION_ERROR` par champ, panne réseau + réessayer,
référence), `tests/unit/connexion-proxy.test.ts` (relais BFF, propagation de
`Retry-After`, corps invalide/trop volumineux, 503/502 génériques) ;
`tests/unit/verification-email.test.tsx` (extraction du jeton, consommation
unique au montage, succès + lien de connexion, lien expiré / invalide / absent
avec formulaire de renvoi, panne + réessayer sans rejeu automatique, validation
et normalisation de l'adresse au renvoi, confirmation générique, erreur de
validation serveur, reprise après panne du renvoi),
`tests/unit/verification-email-proxy.test.ts` (relais BFF des deux routes,
champs uniques, passthrough, corps invalide/trop volumineux, 503 générique) ;
`tests/unit/activation.test.tsx` complété (mention de l'e-mail de vérification
envoyé). US-02-04 : `tests/unit/connexion.test.tsx` complété (connexion mono →
purge des caches et `/espace` ; connexion multi → ticket en `sessionStorage`,
purge et `/connexion/etablissement`), `tests/unit/connexion-proxy.test.ts`
complété (réponse mono : jetons retirés du corps et posés en cookies
`HttpOnly`/`SameSite=Lax` sans `Secure` en test ; multi : ticket relayé sans
cookie ; réponse malformée → `502`), `tests/unit/selection-etablissement.test.tsx`
(échange du ticket, `403` sans quitter l'écran, ticket expiré → reconnexion,
panne + réessayer, bascule avec confirmation explicite et corps réduit à
`{ tenant_id }`, annulation sans appel, refus conservant la session, session
invalide, déconnexion + purge, panne de chargement + réessayer),
`tests/unit/selection-proxy.test.ts` (routes BFF `select-tenant` ticket vs
cookie `Bearer`, `session`), `tests/unit/session-locale.test.ts` (selection.ts :
enregistrement, lecture, expiration, corruption ; purge `saas.`/`tenant:` des
deux stockages en conservant les autres clés), `tests/unit/espace.test.tsx`
(contexte courant, changement d'établissement, session invalide, panne +
réessayer, déconnexion + purge). US-02-05 :
`tests/unit/refresh-proxy.test.ts` (route BFF de rafraîchissement rotatif et
rafraîchissement transparent de la session). US-02-06 :
`tests/unit/sessions-proxy.test.ts` (routes BFF des sessions, révocation,
révocation des autres sessions) et `tests/unit/sessions-appareils.test.tsx`
(écran `/compte/sessions`). US-02-07 :
`tests/unit/reinitialisation-mot-de-passe.test.tsx` (demande générique,
validation client, succès, lien expiré/invalide, politique, panne + réessayer,
jeton absent) et `tests/unit/reinitialisation-mot-de-passe-proxy.test.ts`
(relais BFF des deux routes) ; `tests/unit/connexion.test.tsx` complété (lien
« Mot de passe oublié ? »). US-02-08 :
`tests/unit/mfa.test.tsx` (27 tests — tickets en `sessionStorage`,
`VerificationMfa`, `ConfigurationMfa` en modes session et ticket,
`StepUpDialog`, orientation de `LoginForm`),
`tests/unit/mfa-proxy.test.ts` (17 tests — relais BFF des cinq routes MFA,
cookie `saas_stepup` du step-up) et `tests/unit/espace.test.tsx` complété
(bouton « Authentification multifacteur » → `/mfa/configuration`). US-03-01 :
`tests/unit/roles-systeme.test.tsx` (3 tests — rendu des rôles système, badge
« Secondaire uniquement », `PERSONNEL` sans permission implicite, bloc
repliable des permissions, retour à `/espace` ; session invalide → `/connexion`
; panne `503` + « Réessayer »), `tests/unit/roles-proxy.test.ts` (7 tests —
relais BFF assaini avec `Bearer`, refus sans cookie, purge sur `401`, panne
`500`/réseau → `503` générique, rejet d'un rôle SaaS / d'une permission
`saas.*` / de permissions non tableau / d'un nom vide → `502`, réponse non
JSON → `502`) et `tests/unit/espace.test.tsx` complété (bouton « Rôles et
permissions » → `/roles`). US-03-02 :
`tests/unit/roles-personnalises-proxy.test.ts` (17 tests — relais BFF du
catalogue des permissions, de la liste et de la création assainies, de la
modification, du détail, de l'activation/désactivation, de la suppression avec
et sans `?confirmer=`, refus `409 ROLE_IN_USE` relayé, `204` sans corps et
`no-store`, identifiant non UUID `404` sans appel, corps invalide `400` / trop
volumineux `413`, purge sur `401`, `503` générique sur panne, rejet `502` d'un
rôle à portée incohérente ou SaaS, d'une permission `saas.*`, d'un code SaaS
réservé ou de compteurs incohérents), `tests/unit/roles-personnalises.test.tsx`
(5 tests —
liste avec badges et permissions, portée restreinte affichée, états vide /
session expirée / panne
réessayable, navigations vers la création, l'ouverture d'un rôle, `/roles` et
`/espace`) et `tests/unit/editeur-role-personnalise.test.tsx` (12 tests —
création : validation locale, code normalisé en majuscules, récapitulatif des
permissions avec portée, corps `POST` attendu, `409 ROLE_CODE_TAKEN`, mappage
`422` sur les champs, session expirée ; modification : code `readonly`, corps
`PUT` sans `code`, succès, désactivation/réactivation, suppression simple,
suppression contrôlée d'un rôle utilisé avec saisie exacte du code et
`409 ROLE_IN_USE` affiché sans fermer le dialogue, rôle introuvable ; US-03-03 :
sélection des cibles de portée, validation locale des UUID, corps `POST`/`PUT`
avec `scopes` triés, chargement d'une portée restreinte et retour à
« Établissement » en décochant, mappage d'une erreur `scopes :` du serveur).
US-03-03 : `tests/unit/portee-roles.test.ts` (4 tests — six types de portée et
validation `estTypePortee`, identifiants UUID, normalisation/tri/rejet des
portées mal formées, tri sans mutation), `tests/unit/roles-cibles.test.tsx`
(cibles nommées et choisies par leur nom), `tests/unit/roles-personnalises-proxy.test.ts` complété (3 tests —
assainissement d'une portée restreinte triée et relais des portées au `PUT`,
validation puis relais du filtre `?scope_type=&scope_id=`, filtre invalide
`400` sans appel, rejet `400` des portées de saisie invalides) et
`tests/unit/roles-personnalises.test.tsx` complété (affichage d'une portée
restreinte `Campus (<uuid>), Grade`).
US-03-04 : `tests/unit/roles-personnalises-proxy.test.ts` complété (1 test —
`attributable` relayé et rejet `502` d'un `attributable` absent, hors
catalogue, en doublon, `saas.*` ou vide) et
`tests/unit/editeur-role-personnalise.test.tsx` complété (3 tests —
permissions non détenues désactivées et non sélectionnables, blocage local puis
enregistrement après retrait d'une permission non détenue déjà présente dans le
rôle, mappage du refus serveur `403 PRIVILEGE_ESCALATION` sur `permissions` /
`scopes` et repli générique avec référence).
US-03-05 : `tests/unit/utilisateurs-proxy.test.ts` (relais BFF des
routes `utilisateurs`/`invitations`, assainissement sans jeton, purge sur
`401`, `404`/`409`/`422` relayés, corps invalides, `503`/`502`) et
`tests/unit/utilisateurs.test.tsx` (liste, formulaire d'invitation
et fiche utilisateur : validation, confirmation de désactivation/archivage,
garde du dernier administrateur, révocation des sessions, états session
expirée / introuvable / interdit / panne).
US-03-06 : `tests/unit/utilisateurs-proxy.test.ts` complété (12 tests —
`GET`/`POST /api/users/{id}/roles` et `DELETE /api/users/{id}/roles/{assignmentId}` :
assainissement sans permission `saas.*` ni rôle SaaS réservé, liste blanche du
corps `POST`, corps invalides `400`/`413`, erreurs métier et `404` relayées,
panne `503` générique, purge sur `401`, `204` sans corps) et
`tests/unit/utilisateurs.test.tsx` complété (9 tests — onglet Rôles :
chargement, affichage, retrait confirmé avec rechargement, attribution d'un
rôle personnalisé restreint et d'un rôle système en portée restreinte,
`PRIVILEGE_ESCALATION`, `ROLE_NOT_APPLICABLE`, session expirée,
`403`/panne réessayable, propriétaire/sans rôle/membre suspendu, `?role=`).
`web/vitest.config.mts` fixe `testTimeout` à 15 s (tests Radix lourds proches
de 5 s sous charge parallèle).
US-03-07 : `tests/unit/audit-proxy.test.ts` (13 tests — `GET /api/audit` :
liste assainie et liste blanche des filtres, refus sans cookie, purge `401`,
`403`/`422` relayés, panne `500` → `503` générique, liste inexploitable
`502` ; `GET /api/audit/export` : CSV relayé en pièce jointe `no-store` avec
`Bearer` et filtres autorisés, refus sans cookie, purge `401`, `403`/`422
EXPORT_TOO_LARGE` relayés, corps sans en-tête CSV ou JSON → `502`, panne
`503` avec message dédié), `tests/unit/journal-audit.test.tsx` (9 tests —
affichage lecture seule des événements avec action inconnue brute, acteur
« Système », rôle · portée, pagination serveur Précédent/Suivant, filtres
action et période bornée avec plage inversée refusée localement,
réinitialisation, filtre `cibleInitiale` + retrait, cible non UUID ignorée,
dialogue de détail avec métadonnées JSON, export CSV réussi avec revoke du
Blob et rechargement (`audit.exported`), `422 EXPORT_TOO_LARGE` sans
téléchargement ni message brut, session expirée → `/connexion`, `403` « Accès
non autorisé », panne `503` avec `request_id` et « Réessayer ») et
`tests/unit/utilisateurs.test.tsx` complété (l'onglet Audit navigue vers
`/administration/audit?cible=<id>`).
US-05-01 : `tests/unit/plateforme-proxy.test.ts` (8 tests — liste blanche de
la saisie et retrait de `invitation_token`, `expires_in_hours` absent omis,
corps invalides `400`/`413` sans appel API, refus sans cookie, purge `401`,
relais `403`/`409 DOMAIN_ALREADY_USED`/`422`, panne `500` → `503` générique,
réponses `201` inattendues ou incomplètes `502`) et
`tests/unit/plateforme.test.tsx` (6 tests — saisie, aperçu, succès avec jeton
jamais affiché ni transmis, réinitialisation, alerte e-mail non envoyé,
validation locale bloquante, `DOMAIN_ALREADY_USED` traduit sans message brut,
`403` accès refusé, `401` session expirée vers `/connexion`).
US-05-02 : `tests/unit/plateforme-cycle-vie-proxy.test.ts` (7 tests —
liste assainie, retrait des champs internes, refus sans cookie, purge `401`,
`403` relayé, panne `500` → `503` générique, réponses mal formées `502`,
transition motivée assainie, UUID/action/motif invalides refusés sans appel
API, erreurs métier `403`/`404`/`409`/`422` et compteur négatif `502`) et
`tests/unit/plateforme-cycle-vie.test.tsx` (5 tests — liste et suspension
motivée avec sessions révoquées, validation locale du motif, refus métier
traduit sans message brut, accès refusé et session expirée vers `/connexion`,
établissement archivé sans transition).
Total web : **49 fichiers / 465 tests**.

## 10. Limites connues (US-02-01, US-02-02, US-02-03, US-02-04, US-02-05, US-02-06, US-02-07, US-02-08, US-03-01, US-03-02, US-03-03, US-03-04, US-03-05, US-03-06, US-03-07, US-05-01, US-05-02)

- **Cycle de vie d'un établissement (US-05-02)** : l'archivage est terminal
  et purement logique (aucune suppression physique ni anonymisation ; la purge
  selon la politique de rétention reste à traiter) ; les sessions de
  l'administrateur de plateforme restent des sessions tenant portant une
  permission globale (back-office et sessions de plateforme dédiés
  FR-SAAS-011) ; la révocation des sessions est immédiate en base mais un jeton
  d'accès déjà émis n'est rejeté qu'à la requête suivante (pas de liste de
  révocation en cache) ; la réactivation ne rétablit pas les sessions
  révoquées (l'utilisateur se reconnecte) ; aucune transition n'est possible
  depuis `archived` ; le motif est uniquement journalisé dans l'audit.
- **Provisionnement d'un établissement (US-05-01)** : le tenant est créé au
  statut `configuration`, alors que FR-SAAS-003 et certains libellés de
  référence mentionnent encore `pending_activation` — alignement à réaliser
  avec US-05-02 ; l'administrateur de plateforme utilise une session tenant
  valide portant la permission globale `saas.tenant.approve` (le back-office
  et des sessions de plateforme dédiées relèvent de FR-SAAS-011) ;
  l'unicité du domaine est applicative et SQL (minuscules, sans point final),
  sans normalisation DNS ni punycode ; le jeton d'activation n'est jamais
  renvoyé au navigateur et un échec d'envoi d'e-mail laisse le tenant et
  l'invitation créés (`invitation_email_sent: false`) ; aucune annulation ni
  suppression de provisionnement n'est proposée (cycle de vie US-05-02) ; le
  provisionnement n'a pas de limitation de débit dédiée au-delà du garde-fou
  global des routes sensibles (US-04-05).
- **Contexte appelant intermédiaire** : les en-têtes `x-tenant-id` et `x-user-id`
  **non signés** ont été retirés de `POST /api/v1/invitations` (US-03-05) ; tous
  les endpoints d'administration (rôles, invitations, utilisateurs) et les
  endpoints `select-tenant`/`switch-tenant`/`session`/`logout`, la MFA et les
  sessions utilisent la session vérifiée (ticket ou `Bearer`). Les endpoints
  d'acceptation, de connexion, de vérification d'e-mail et `select-tenant`
  (porteur du ticket) sont publics par nature.
- **Journal d'audit des changements d'accès (US-03-07)** : la consultation et
  l'export reposent sur la permission `audit.read` — le catalogue 0012 n'a pas
  de permission `audit.export` distincte ; l'export CSV est **synchrone** et
  plafonné à 5 000 entrées (au-delà `422 EXPORT_TOO_LARGE`, aucun export
  partiel ni asynchrone) ; les filtres exposés couvrent `action`, `result`,
  `actor_user_id`, `resource_type`, `resource_id`, `target_user_id`, `from`,
  `to`, `page`, `page_size` — l'écran propose période, acteur, action, type
  de ressource, identifiant de ressource, résultat et membre ciblé ;
  `audit_events` porte l'adresse IP, l'appareil et les valeurs avant/après
  structurées depuis US-18-01, affichées et exportées depuis US-18-03
  (valeurs déjà masquées à l'écriture) ; la matrice de couverture des
  actions est livrée par US-18-02
  ([`docs/security/matrice-audit-actions-sensibles.md`](../security/matrice-audit-actions-sensibles.md)) ;
  l'e-mail de
  l'acteur est résolu via `iam_lire_membre` et reste nul si l'acteur n'est
  plus membre de l'établissement (affiché par son identifiant ou
  « Système ») ; un `403 FORBIDDEN` dû à `audit.read` n'est pas audité ; le
  rendu web recharge la liste après un export réussi pour faire apparaître
  l'entrée `audit.exported` ; les tests PostgreSQL `audit_tests.rs`
  (2 scénarios `#[ignore]`) sont exécutés en CI.
- **Attributions de rôles (US-03-06)** : une attribution est supprimée
  physiquement (aucune historique d'attribution conservé au-delà du journal
  d'audit `iam.role_assigned`/`iam.role_removed`) ; le retrait d'un rôle prend
  effet immédiatement sur les **permissions**, mais la session du membre reste
  valide jusqu'à son expiration ou sa révocation explicite
  (`user.session.revoke`) ; `is_owner` n'est jamais modifié par une
  attribution ou un retrait (le propriétaire reste géré par l'appartenance) ;
  la **portée** d'une attribution est enregistrée et contrôlée (cohérence avec
  le rôle personnalisé, anti-escalade) mais n'est pas encore consommée par des
  routes de ressources métier (US-06+) ni vérifiée contre une entité existante
  (`scope_id` est un UUID libre tant que les tables de structure scolaire
  n'existent pas) ; les **niveaux d'enseignement** (`GET/PUT
  /api/v1/tenant/education-levels`) n'ont ni relais BFF ni écran web dédié (un
  administrateur ne peut pas encore activer le secondaire depuis l'interface,
  ce qui condamne en pratique l'attribution des rôles secondaire-only aux
  appels API) ; le dialogue d'attribution web n'offre qu'une cible facultative
  par type pour une portée restreinte sur un rôle système ; les invitations
  n'attribuent que le rôle prévu en portée Établissement (pas de portée
  restreinte à l'acceptation) et l'attribution à l'acceptation est
  silencieusement omise si le rôle n'est plus actif ou applicable
  (`role_assigned: false`) ; un membre non propriétaire détient les permissions
  de ses rôles attribués, mais les autres écrans d'administration des rôles et
  des rôles personnalisés n'ont pas encore d'état dédié « Accès non autorisé »
  sur `403 role.*` ; les tests PostgreSQL `attributions_roles_tests.rs`,
  `roles_tests.rs`, `roles_personnalises_tests.rs`, `utilisateurs_tests.rs`,
  `iam_tests.rs`, `migrations_integration.rs` et `cross_tenant_isolation.rs`
  n'ont pas été exécutés localement (Docker arrêté) et le sont en CI.
- **Transport d'e-mail non branché à un fournisseur réel (US-02-03)** : aucun
  fournisseur SMTP/API n'est encore choisi (QA-04 ouvert) et aucune dépendance
  SMTP n'est ajoutée à ce lot. Le port `TransportEmail`
  (`backend/crates/socle/src/mail.rs`, dans `AppState.mailer`) est une abstraction
  synchrone : par défaut `TransportJournal` **n'envoie rien** (journal
  `iam_email_non_envoye_transport_non_configure` avec destinataire masqué, et
  l'émission renvoie `false`), en développement `TransportFichier` écrit les
  messages dans le répertoire `MAIL_OUTBOX_DIR` (dossier ignoré par Git,
  en-têtes `À:`/`Sujet:` et lien `/verifier-email?token=…` construit avec
  `WEB_PUBLIC_URL`, défaut `http://localhost:3000`), et les tests utilisent une
  capture en mémoire. Les liens de compte partent **après la réponse** (§ 4.14),
  l'invitation après le `commit` de sa création (architecture § 4.3) ; l'envoi réel asynchrone/outbox (architecture § 5.5,
  ADR-004) et la livraison via le module notifications relèvent d'**US-16-02**
  (et du choix de fournisseur QA-04). Un échec d'envoi est journalisé sans jeton
  ni adresse. Depuis **US-03-05**, l'e-mail d'**invitation**
  (lien `{WEB_PUBLIC_URL}/activation?token=…`) est émis via le même port
  `TransportEmail` **après le commit** de la création ; un échec d'envoi laisse
  l'invitation `pending` et renvoie `invitation_email_sent: false` ; le jeton
  brut n'apparaît ni dans la réponse de l'API ni dans le relais BFF, n'est
  jamais journalisé et n'est jamais écrit dans l'audit.
- **Cycle de vie des utilisateurs (US-03-05)** : l'archivage est **logique**
  (`tenant_memberships.status = 'revoked'`, présenté `archived`) — aucune
  suppression physique ni anonymisation, l'historique et l'audit sont conservés
  (FR-IAM-015). Il n'existe pas de permission `user.archive` distincte dans le
  catalogue 0012 : désactivation et archivage exigent `user.disable`. Depuis
  **US-03-06**, un membre non propriétaire détient les permissions de ses rôles
  attribués (`charger_droits_acteur`) : les endpoints utilisateurs lui répondent
  selon ses droits (`user.read`, `user.disable`…), l'onglet « Rôles » de la
  fiche permet d'attribuer et de retirer des rôles, et le filtre de rôle de la
  liste ne distingue toujours que propriétaire et membre (pas de filtre par
  rôle attribué). L'onglet « Audit » de la fiche ouvre le journal d'audit
  filtré sur le membre (`/administration/audit?cible=<user_id>`, US-03-07).
  Le champ `users.status` global n'est pas modifié
  par la désactivation ou l'archivage d'une appartenance (le compte peut rester
  actif dans un autre établissement). Les tests PostgreSQL de
  `utilisateurs_tests.rs` sont `#[ignore]` localement sans Docker et exécutés
  en CI.
- **Sessions (US-02-04, US-02-05)** : les jetons de rafraîchissement sont
  opaques, hachés au repos, **rotatifs à chaque usage** ; l'échéance absolue
  (30 jours) n'est pas prolongée par la rotation, donc une session s'éteint au
  plus tard 30 jours après la connexion initiale. La **famille** est la
  session : la réutilisation d'un ancien jeton révoque tous les jetons de cette
  session (y compris les accès en cours via `version + 1`) sans toucher aux
  autres appareils. **Limites connues** : (1) la détection de réutilisation est
  stricte — deux rafraîchissements **strictement concurrents** avec le même
  jeton (deux onglets) font échouer le second et déclenchent la révocation de
  famille ; le BFF ne sérialise pas encore les rafraîchissements ; (2)
  `session_refresh_history` n'est pas encore purgée (rétention à définir avec
  le ménage des sessions, US-18) ; (3) côté BFF, le rafraîchissement
  transparent n'est branché que sur `GET /api/auth/session` : une bascule ou
  une déconnexion après expiration du cookie d'accès (15 min) exige un
  rechargement de `/espace` (déclenchant le rafraîchissement) ou une
  reconnexion ; (4) le **ticket de sélection** reste un JWT **réutilisable
  pendant ses 5 minutes** (chaque usage re-vérifie en base l'appartenance et le
  mot de passe) —
  sa consommation à usage unique reste à faire. La bascule révoque l'ancienne
  session **avant** de créer la nouvelle (aucune session concurrente dans deux
  établissements) : en cas d'échec de la création, l'utilisateur doit se
  reconnecter. La vérification d'existence de session étant en base
  (`iam_session_valide` à chaque requête authentifiée), une révocation est
  opposée immédiatement ; les endpoints du catalogue RBAC et des rôles
  personnalisés exigent une session valide **et** la permission correspondante
  (`role.read`, `role.create`, `role.update`, `role.delete`), chargée à chaque
  requête via `charger_droits_acteur` (**US-03-06**). Les cartes de sélection
  n'affichent que le **nom** de l'établissement : le rôle applicatif vit
  désormais sur `membership_role_assignments` (US-03-06) mais n'est pas exposé
  dans `select-tenant`/`switch-tenant` ni sur les cartes, et il n'y a toujours
  ni ville ni date de dernière ouverture (`tenants` sans ville ;
  `last_login_at` est par utilisateur, pas par établissement). Le parcours
  mobile (Keychain/Keystore) reste à venir. `AUTH_JWT_SECRET` doit être
  provisionné par l'environnement en staging/production (Secrets Manager /
  OIDC, runbook `secrets-supply-chain.md`) ; la valeur d'`.env.example` est
  factice et réservée au développement local.
- **Sessions et appareils (US-02-06)** : la liste couvre **toutes les
  sessions actives** de l'utilisateur connecté, tous établissements confondus
  (l'écran affiche l'établissement de chaque session), et uniquement elles (pas
  d'historique des sessions révoquées ou expirées) ; `last_activity_at` n'est
  pas mis à jour à chaque requête mais à la création et à chaque
  rafraîchissement réussi (`iam_rafraichir_session`) — une session laissée
  inactive apparaît donc avec l'heure de son dernier jeton de
  rafraîchissement. L'adresse vaut ce que valent `API_TRUSTED_PROXY_HOPS` et le
  réseau devant l'API ([`garde-fous-reseau.md`](garde-fous-reseau.md) § 2.5). Le
  libellé
  `device` est une heuristique d'affichage (§ 5.4). La session courante n'est
  pas révocable depuis `/compte/sessions` (la déconnexion s'en charge ; l'API
  accepte néanmoins `DELETE` sur sa propre session). Les routes BFF de
  révocation ne font pas de rafraîchissement transparent ; l'écran recharge la
  session via `GET /api/auth/session` avant la liste. La révocation inactive
  immédiatement les jetons d'accès et de rafraîchissement de la session visée
  (`iam_session_valide` à chaque requête), sans liste de révocation distribuée
  (aucun cache de jetons). Enfin, les sessions créées avant la migration 0009
  n'ont ni `ip_address` ni `user_agent` (affichés « — » et « Appareil
  inconnu »).
- **Réinitialisation de mot de passe (US-02-07)** : le transport d'e-mail est
  le même que pour la vérification (`TransportJournal` par défaut n'envoie
  rien, `TransportFichier` en développement, livraison réelle en US-16-02) ;
  la demande n'est pas encore soumise à une limitation de débit dédiée
  (US-04-05 : limiteur distribué par IP, identifiant et tenant) et la
  temporisation de la réponse générique suit le chemin existant (recherche du
  compte puis émission) ; l'audit `iam.password_reset_requested` et
  `iam.password_reset_completed` dépend d'un établissement actif de
  l'utilisateur (sinon journal structuré `iam_audit_sans_tenant`, en attendant
  l'audit plateforme (non encore livré)) ; un échec d'audit de
  `iam.password_reset_completed` renvoie `500` alors que le mot de passe a déjà
  été changé et les sessions révoquées (le jeton est consommé ; l'utilisateur
  peut se reconnecter avec son nouveau mot de passe ou redemander un lien) ;
  les jetons de réinitialisation expirés ou consommés ne sont pas encore
  purgés (rétention à définir avec le ménage des sessions, US-18) ; l'e-mail
  de réinitialisation n'est envoyé qu'aux comptes `active`.
- **Limitation de connexion** : compteur et verrous en PostgreSQL
  (`login_throttles`), par e-mail normalisé haché uniquement (pas encore de
  limitation par IP ni de limiteur distribué Redis ni de capture CAPTCHA —
  **US-04-05**) ; un redémarrage ne réinitialise pas les verrous (horloge
  serveur), mais tous les nœuds API doivent partager la même base.
- **Audit des échecs sans tenant** : une tentative sur une adresse inconnue ou
  sur un compte sans appartenance active n'écrit pas dans `audit_events`
  (table tenantée, `tenant_id` non nul) et n'émet qu'un journal structuré
  `iam_login_failed_sans_tenant` ; un journal d'audit plateforme reste à
  prévoir.
- **Audit complet et matrice** : depuis US-18-01, `audit_events` porte aussi
  l'avant/après structuré, l'IP et l'appareil ; la matrice US-18-02
  (`docs/security/matrice-audit-actions-sensibles.md`) recense les actions
  couvertes et les catégories futures (notes, paiements, remboursements,
  salaires, publications) ; les transitions d'invitation `pending → revoked`
  et `pending → expired` ne sont toujours pas auditées séparément.
- **Prérequis d'hébergement (rôles `SECURITY DEFINER`)** : les fonctions
  `iam_*` lisent des tables de plateforme et `tenant_memberships` (RLS forcée)
  sous l'identité de leur propriétaire. En CI et en local le rôle de migration
  (`saas`) est superutilisateur, ce qui contourne la RLS ; **en staging et en
  production, le rôle qui exécute les migrations (propriétaire des fonctions)
  doit disposer de `BYPASSRLS` ou être superutilisateur**, sinon
  `iam_appartenances_utilisateur` ne verrait aucune appartenance. À vérifier
  au provisioning RDS (runbook `multi-tenant-rls.md` § 2.2).
- **Vérification d'e-mail (US-02-03)** : la vérification n'est pas encore un
  prérequis bloquant de la connexion (le compte reste utilisable avant
  vérification) et le gating par permission livré en **US-03-06** ne l'exige
  pas non plus (aucune permission ni garde-fou d'écran ne l'impose) ;
  l'audit des événements de vérification dépend d'un établissement actif de
  l'utilisateur (sinon journal structuré
  `iam_audit_sans_tenant`), en attendant l'audit plateforme (non encore
  livré). Le jeton de vérification n'a pas de préfixe de tenant
  (compte global). Deux minutes au moins séparent deux liens de même sorte
  envoyés au même compte, en plus des limites de débit
  ([`garde-fous-reseau.md`](garde-fous-reseau.md) § 2).
- **MFA TOTP et step-up (US-02-08)** : la confirmation d'identité protège les
  actions listées dans [`contrats-modules.md`](../architecture/contrats-modules.md)
  § 2 ; le cookie `saas_stepup` n'est posé que par `POST /api/auth/step-up`, et
  les relais de ces actions le transmettent en en-tête. **Pas d'endpoint de
  désactivation du MFA ni de régénération des codes de secours** : un compte
  activé conserve son secret et ses codes jusqu'à une évolution dédiée (les
  codes restants sont visibles via `GET /api/v1/auth/mfa`, un code usé est
  définitivement consommé) ; le particulier qui perd son application et tous
  ses codes dépend d'un support administrateur (aucun parcours de secours
  self-service). **Rôles sensibles** : `global_role_assignments` n'a pas
  encore d'API d'octroi (administration SaaS, US-03-xx) ; dans un établissement,
  le propriétaire, le promoteur et le comptable (§ 2.8) ; le
  contrôle « MFA obligatoire » s'applique à la connexion (ticket d'enrôlement
  bloquant) et non encore aux sessions déjà ouvertes avant l'octroi d'un rôle
  sensible — le gating par permission d'US-03-06 est chargé à chaque requête
  sur les endpoints d'administration, mais il ne réévalue pas l'exigence MFA
  pour une session ouverte. **Fenêtre TOTP**
  ±1 pas (90 s) et horloge serveur : un téléphone fortement décalé peut être
  refusé (recaler l'heure) ; pas de code par e-mail/SMS en repli. **Clé de
  chiffrement** : `AUTH_MFA_ENCRYPTION_KEY` est facultative — sans elle les
  endpoints MFA répondent `503 MFA_UNAVAILABLE` et la connexion d'un rôle
  sensible sans MFA ne peut pas se terminer (le ticket d'enrôlement échoue dès
  `enroll`) ; en staging/production la clé doit être provisionnée par
  l'environnement (Secrets Manager / OIDC, runbook `secrets-supply-chain.md`)
  et sa rotation n'est pas encore outillée (changer la clé rendrait les
  secrets chiffrés illisibles). **Rétention** : les défis `mfa_challenges`
  échus/consommés sont purgés par `iam_creer_defi_mfa` au compte concerné à
  chaque nouvelle connexion ; les lignes des comptes inactifs ne sont pas
  purgées (rétention à définir avec le ménage US-18) ; **limitation** :
  la clé `mfa:{user_id}` est partagée entre les trois endpoints MFA/step-up
  et stockée dans `login_throttles` (même base partagée, pas de limiteur
  distribué par IP : US-04-05) ; **audit** : les événements MFA sont écrits
  dans chaque établissement actif de l'utilisateur et `step_up_*` dans le
  tenant de la session (un compte sans établissement actif n'écrit qu'un
  journal structuré, audit plateforme en US-18-01/02) ; **web** : le QR code
  est généré côté client par `qrcode-generator` (aucun appel externe), la
  configuration n'expose pas encore la liste des codes restants à l'écran
  `/mfa/configuration` (déjà active = écran informatif) ; `saas_stepup` est
  limité à `Path=/api` et 5 minutes ; le rafraîchissement transparent
  (`GET /api/auth/session`) ne couvre pas encore les routes MFA si le cookie
  d'accès a expiré (l'écran affiche « session invalide » et propose de se
  reconnecter).
- **Catalogue de permissions et rôles système (US-03-01)** : le catalogue
  livré est un **lecture seule** — aucune API ni écran ne modifie un rôle
  système (les tables sont de plateforme, sans privilège `app_rw`, et seules
  deux fonctions `iam_lister_*` existent) ; depuis **US-03-06**, les rôles
  système sont attribués aux appartenances (`membership_role_assignments`) et
  `GET /api/v1/roles` et `GET /api/v1/permissions` exigent la permission
  `role.read` (évaluée dans la transaction tenant via `charger_droits_acteur`,
  `403 FORBIDDEN` sinon), mais le contrôle par permission n'est appliqué qu'aux
  endpoints d'administration des rôles et des utilisateurs — les futures routes
  métier (élèves, notes…) le brancheront en US-06+ ; la **matrice rôle ×
  permission** a été dérivée du PRD § 9.2/§ 9.3 (rôles système et séparation
  des tâches) faute de matrice rôle × permission exhaustive figée en Phase 2
  (à réconcilier avec la revue PO/UX) ; la permission
  `academic.class_subject.manage` citée dans des cas d'usage n'apparaît pas
  dans le PRD § 9.1 et n'est donc pas seedée ; `consent.manage` et
  `privacy.request.manage` ne sont pas seedées (arbitrage QA-11 en attente) ;
  depuis **US-03-06**, la création d'invitation vérifie que `role_code`
  correspond à un rôle système ou personnalisé existant et actif, applicable
  (secondaire activé pour un rôle `secondary_only`) et n'ouvre pas d'escalade
  (en plus du refus des deux codes SaaS réservés) ; l'écran `/roles` n'affiche
  que les rôles système (les rôles personnalisés ont leur propre écran
  `/roles/personnalises`, § 8.13 ; pas de catalogue des permissions à l'écran).
- **Rôles personnalisés (US-03-02, US-03-03)** : depuis **US-03-06**, les
  permissions `role.read`/`role.create`/`role.update`/`role.delete` sont
  vérifiées sur `GET/POST /api/v1/roles/custom`, `GET/PUT/DELETE
  /api/v1/roles/custom/{id}` et `activate`/`deactivate` (`403 FORBIDDEN`
  sinon) ; l'anti-escalade d'**US-03-04** s'applique en création et en
  modification ; `used_count`/`used` comptent toujours les invitations du
  tenant au statut `pending` ou `accepted` portant le code du rôle (les
  invitations révoquées ou expirées ne comptent pas, et les attributions
  `membership_role_assignments` ne sont pas comptées) — un rôle supprimé
  entraîne néanmoins la suppression en cascade de ses attributions ; **pas
  d'avertissement de doublon de nom** (seul le code est unique par
  établissement) ; le **code est immuable** après création ; un rôle
  personnalisé désactivé est désormais ignoré par `charger_droits_acteur`,
  refusé à l'attribution (`ROLE_INACTIVE`) et omis silencieusement à
  l'acceptation d'invitation ; les tests PostgreSQL
  `roles_personnalises_tests.rs` et les garde-fous de migration n'ont pas été
  exécutés localement (Docker arrêté) et le sont en CI.
- **Anti-escalade (US-03-04)** : depuis **US-03-06**, les droits de l'acteur
  sont chargés par `charger_droits_acteur` (propriétaire = 91 permissions de
  tenant en portée Établissement ; membre non propriétaire = union de ses
  rôles système applicables et de ses rôles personnalisés actifs, restreinte à
  la portée effective) ; le contrôle couvre la composition des rôles
  personnalisés (`POST`/`PUT /api/v1/roles/custom`), l'attribution de rôle à un
  utilisateur (`POST /api/v1/users/{user_id}/roles`) et la création
  d'invitation (`POST /api/v1/invitations`) ; un acteur restreint (portée
  réduite) est désormais atteignable par API via une attribution restreinte et
  couvert par les tests PostgreSQL `attributions_roles_tests.rs` ; les tests
  PostgreSQL `roles_personnalises_tests.rs` (dont les scénarios d'escalade),
  `attributions_roles_tests.rs` et `cross_tenant_isolation.rs` n'ont pas été
  exécutés localement (Docker arrêté) et le sont en CI.
- **Portées des rôles (US-03-03)** : la **sémantique de refus hors portée**
  (`iam::portee::autoriser` — `PermissionManquante` / `HorsPortee`) est livrée
  comme domaine pur avec ses tests unitaires, mais n'est **pas encore branchée**
  sur des routes de ressources métier (élèves, notes, présences…) : aucune table
  de structure scolaire n'existe à ce stade (US-06), ce branchement suivra avec
  les routes concernées ; le **filtrage serveur** livré porte sur la liste des
  rôles personnalisés (`GET /api/v1/roles/custom?scope_type=&scope_id=`), un
  rôle restreint n'étant retourné que si une de ses cibles couvre la cible
  demandée ; `scope_id` n'est **pas vérifié** contre une entité existante ni
  contre le tenant au-delà du stockage, faute de tables de structure scolaire
  (US-06) — un identifiant arbitraire bien formé (UUID) est accepté et rend
  simplement la portée inopérante tant que les entités n'existent pas ;
  l'éditeur web n'offre qu'**une cible facultative par type** (l'API accepte
  jusqu'à 50 cibles dont plusieurs du même type) et l'écran liste n'expose pas
  encore de contrôle de filtre de portée (le client `listerRolesPersonnalises`
  et le relais BFF sont prêts) ; depuis **US-03-06**, une attribution porte sa
  propre portée (`membership_role_scopes`) et `charger_droits_acteur` restreint
  les droits effectifs à la portée du rôle **et** de l'attribution (une
  attribution sans portée vaut Établissement), mais aucun rôle restreint n'a
  encore d'effet d'exécution sur les données visibles tant que les routes
  métier ne consomment pas la portée (US-06+) ; les tests PostgreSQL
  `roles_personnalises_tests.rs` (dont portées et filtrage),
  `attributions_roles_tests.rs` et `cross_tenant_isolation.rs` (dont
  `custom_role_scopes`, `membership_role_scopes`) n'ont pas été exécutés
  localement (Docker arrêté) et le sont en CI.
- **Abus et sessions** : limitation de débit distribuée (IP, endpoints
  publics, dont `select-tenant`, `logout` et les endpoints MFA) à venir avec
  **US-04-05** ; la limitation anti-force brute existante reste en PostgreSQL
  par identifiant haché (connexion, MFA/step-up) ; la session de l'utilisateur
  (jeton d'accès 15 min + jeton opaque 30 jours haché) est vérifiée en base à
  chaque requête ; paramètres Argon2id par défaut à calibrer sur le matériel
  cible avant mise en production.
- **Branche protégée** : la protection de branche GitHub est active sur `main`
  depuis le passage du dépôt en public le 2026-12-19 (dix statuts requis) —
  voir `ci.md` § 3.
