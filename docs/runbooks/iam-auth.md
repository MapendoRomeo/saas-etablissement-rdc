# Runbook — IAM : comptes, invitations et appartenances

> Story : **US-02-01** — Créer un compte et une appartenance au tenant
> (sprint S2, profil BE/Web).
> Références : architecture § 7.2 (Argon2id, jeton haché), § 13.2, § 13.4 ;
> PRD FR-IAM-001, FR-IAM-002 ; UX-AUTH-07 ;
> `docs/planning/stories/01-foundation.md`.
> Isolation multi-tenant : [`multi-tenant-rls.md`](multi-tenant-rls.md),
> [`isolation-tests.md`](isolation-tests.md),
> [`docs/security/isolation-coverage.md`](../security/isolation-coverage.md).
> Aucun secret réel dans ce dépôt ni dans les journaux : les valeurs locales de
> `.env.example` sont réservées au développement.

## 1. Périmètre livré

- **Modèle** : `users` (compte global, table de plateforme) +
  `tenant_memberships` (appartenance d'un utilisateur à un établissement, table
  métier sous RLS, migration 0002/0003) + `tenant_invitations` et `audit_events`
  (tables métier sous RLS, migration `0004_iam_invitations_audit.sql`). Un
  utilisateur global peut donc avoir **plusieurs appartenances actives**
  (une par établissement).
- **Crate `iam`** (`backend/crates/iam`) : politique de mot de passe,
  hachage/vérification Argon2id, normalisation d'e-mail, validation du code de
  rôle prévu, génération de jeton d'invitation et hachage SHA-256.
- **API** (`backend/crates/api/src/iam.rs`) :
  `POST /api/v1/invitations` (créer une invitation) et
  `POST /api/v1/invitations/accept` (activer l'invitation).
- **Web** (`web/`) : page `/activation` (UX-AUTH-07) et relais BFF
  same-origin `POST /api/invitations/accept` → API interne
  `POST /api/v1/invitations/accept`.

## 2. Tables et contraintes (migration 0004)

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
| `request_id` | corrélation avec les logs techniques (`request_id` de l'API) |
| `created_at` | horodatage serveur |

Index : `(tenant_id, created_at)`, `(tenant_id, resource_type, resource_id)`,
`(tenant_id, actor_user_id)`.

**Append-only au niveau base** : `app_rw` ne détient que `SELECT, INSERT` sur
`audit_events` ; tout `UPDATE`/`DELETE` échoue en `42501` (vérifié par la suite
d'isolation croisée sous le propre contexte du tenant). Les colonnes détaillées
(avant/après, IP, appareil…) et la séparation complète du journal relèvent
d'**US-18-01**.

## 3. Chemins plateforme explicites (`SECURITY DEFINER`)

`app_rw` n'a **aucun privilège direct** sur les tables de plateforme `users` et
`tenants` (invariant vérifié par les tests). Les seuls accès IAM passent par
quatre fonctions `SECURITY DEFINER` créées par la migration 0004, avec
`search_path = public, pg_temp`, `REVOKE ALL … FROM PUBLIC` puis
`GRANT EXECUTE … TO app_rw` :

| Fonction | Rôle |
|---|---|
| `iam_trouver_utilisateur(p_email text)` | retrouve un compte global par e-mail normalisé (`user_id`, `statut`) |
| `iam_creer_utilisateur(p_id uuid, p_email text, p_password_hash text)` | crée un compte global actif (hash Argon2id fourni par l'API) |
| `iam_activer_utilisateur(p_id uuid, p_password_hash text)` | passe un compte `invited` à `active` avec le nouveau hash ; renvoie `false` si le compte n'était pas `invited` |
| `iam_etat_tenant(p_tenant_id uuid)` | lit le statut de l'établissement (`active`, `suspended`…) |

Le garde-fou CI `verifier_fonctions_iam`
(`backend/crates/worker/tests/migrations_integration.rs`) vérifie au catalogue
que ces quatre fonctions sont `SECURITY DEFINER`, exécutables par `app_rw` et
**non** exécutables par `PUBLIC`. Toute nouvelle fonction `SECURITY DEFINER`
doit suivre le même modèle (privilège minimal, `search_path` figé, test
catalogue) et être justifiée dans ce runbook.

## 4. Endpoints API

### 4.1 `POST /api/v1/invitations` — créer une invitation

- **Contexte appelant (interim, voir § 10)** : en-têtes `x-tenant-id` et
  `x-user-id` (UUID). L'API vérifie que l'utilisateur a une appartenance
  `active` dans ce tenant, puis que l'établissement est `active` via
  `iam_etat_tenant`.
- **Corps** : `{ "email": "…", "role_code": "ENSEIGNANT", "expires_in_hours":
  72 }` (`expires_in_hours` facultatif, entier de 1 à 720, défaut 72).
- **Réponses** :
  - `201 Created` :
    `{ "invitation": { "id", "tenant_id", "email", "role_code", "expires_at", "status": "pending" }, "invitation_token": "<jeton brut>" }`.
    Le jeton brut n'est renvoyé **qu'une fois** ; il n'est ni journalisé ni
    stocké en clair.
  - `401 UNAUTHENTICATED` : en-têtes de contexte absents ou invalides.
  - `403 FORBIDDEN` : appelant non membre actif du tenant (réponse identique
    quel que soit l'e-mail ciblé — aucune énumération).
  - `403 TENANT_INACTIVE` : établissement non actif.
  - `422 VALIDATION_ERROR` : e-mail, `role_code` ou `expires_in_hours`
    invalide (`details` en français).
- **Effet de bord** : une invitation `pending` antérieure pour le même couple
  (tenant, e-mail) est passée à `revoked` (avec `revoked_at`) dans la même
  transaction ; l'ancien jeton devient inutilisable.
- **Audit** : `iam.invitation_created` (acteur = appelant, ressource =
  invitation, métadonnées `email_masked`, `role_code`, `expires_at`,
  `request_id`). L'e-mail est **masqué** (`a***@domaine`) et le jeton n'apparaît
  jamais dans l'audit.

### 4.2 `POST /api/v1/invitations/accept` — activer une invitation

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
     - `active` → l'appartenance est créée/réactivée **sans modifier le mot de
       passe** (`account_created: false`) ;
     - `invited` → activé avec le nouveau hash (`account_created: true`) ;
     - `disabled`/`locked` → `403 ACCOUNT_DISABLED` ;
     - absent → compte créé actif avec le hash Argon2id (`account_created: true`) ;
  7. appartenance existante déjà `active` dans ce tenant →
     `409 MEMBERSHIP_ALREADY_ACTIVE` (l'index unique partiel sur
     `tenant_memberships` interdit par ailleurs deux appartenances actives
     identiques — SQLSTATE `23505`, vérifié par test) ;
  8. appartenance réactivée ou créée (`is_owner = false`, `invited_by` repris de
     l'invitation) ;
  9. invitation marquée `accepted` (`accepted_at`, `accepted_by`) ;
  10. audit `iam.invitation_accepted` (acteur = utilisateur activé, métadonnées
      `user_id`, `membership_id`, `role_code`, `account_created`).
- **Réponses** :
  - `200 OK` : `{ "user_id", "tenant_id", "membership_id", "role_code", "account_created" }`
  - `404 INVITATION_INVALID` : même message générique que l'invitation
    n'existe pas, soit expirée, soit déjà utilisée, soit révoquée, soit d'un
    autre tenant (aucune distinction).
  - `422 VALIDATION_ERROR` : jeton ou mot de passe absent.
  - `422 PASSWORD_POLICY_VIOLATION` : `details` = messages français de la
    politique (tous listés).
  - `403 TENANT_INACTIVE`, `403 ACCOUNT_DISABLED`, `409 MEMBERSHIP_ALREADY_ACTIVE`.
- **Audit** : voir § 7.

### 4.3 Format des erreurs

Toutes les erreurs suivent `{ "code", "message", "details", "request_id",
"trace_id" }` ; le frontend ne s'appuie que sur `code` (et `details` pour la
politique de mot de passe) et n'affiche jamais `message` brut.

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
- Le frontend applique un miroir exact des règles
  (`web/src/lib/password-policy.ts`, mêmes messages français) pour un retour
  immédiat ; la validation serveur reste l'autorité.

## 7. Journal d'audit (US-02-01)

| Action | Acteur | Ressource | Métadonnées |
|---|---|---|---|
| `iam.invitation_created` | appelant (inviteur) | `tenant_invitation` (id) | `email_masked`, `role_code`, `expires_at` (+ `request_id` de la requête) |
| `iam.invitation_accepted` | utilisateur activé | `tenant_invitation` (id) | `user_id`, `membership_id`, `role_code`, `account_created` (+ `request_id`) |

Aucun mot de passe, jeton brut, hachage de jeton ou e-mail complet n'est écrit
dans `metadata`. La journalisation est dans la même transaction que l'action
métier (pas d'action sans trace ni trace sans action). Les événements
`pending → revoked` (remplacement) et `pending → expired` sont des transitions
d'état de l'invitation non auditées séparément à ce stade (l'acceptation et la
création le sont) — à compléter avec la matrice d'audit d'**US-18-02**.

## 8. Frontend web (UX-AUTH-07 — `/activation`)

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
| `account_created: true` | « Votre compte est activé. » — peut se connecter avec son e-mail et le mot de passe défini |
| `account_created: false` | « Votre accès à cet établissement est activé. » — compte existant conservé, mot de passe inchangé |
| `INVITATION_INVALID` (404) | « Cette invitation n'est pas valide. » — demander une nouvelle invitation |
| `PASSWORD_POLICY_VIOLATION` (422) | violations listées dans le résumé et sous le champ ; formulaire conservé |
| `VALIDATION_ERROR` (422) | erreur de saisie sur le champ mot de passe |
| `ACCOUNT_DISABLED` (403) | « Ce compte est désactivé. » — contacter l'établissement |
| `TENANT_INACTIVE` (403) | « Cet établissement n'est pas actif. » — contacter l'établissement |
| `MEMBERSHIP_ALREADY_ACTIVE` (409) | « Vous êtes déjà membre actif de cet établissement. » |
| réseau / 5xx / code inconnu | « L'action n'a pas pu aboutir. » + « Réessayer » + référence `request_id` si fournie |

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
| Politique de mot de passe (5) et invitations/jetons (4) | `backend/crates/iam/src/{password,invitation}.rs` | longueur 12–128, lettre + chiffre, Argon2id (`$argon2id$`, sels distincts, vérification), normalisation e-mail, format `role_code`, jeton préfixé tenant + SHA-256, jeton mal formé rejeté |
| Invitation et activation de bout en bout (HTTP + PostgreSQL) | `backend/crates/api/src/iam_tests.rs` | absence d'en-têtes `401` ; appelant non membre `403` ; tenant suspendu `403 TENANT_INACTIVE` ; validation `422` ; création `201` (e-mail normalisé, `token_hash = SHA-256(jeton)`, `invited_by`, audit avec e-mail masqué et sans jeton) ; mot de passe faible `422` sans création de compte ; acceptation `200` (`account_created: true`, hash Argon2id vérifiable, appartenance active, audit, rejeu `404`) ; non-énumération à la création pour compte existant/inconnu ; acceptation par un compte existant (`account_created: false`, hash inchangé, **deux appartenances actives** dans deux tenants) ; doublon d'appartenance active `409` et `23505` en base ; ré-invitation qui révoque l'ancienne invitation ; invitation expirée `404` + statut `expired` ; jeton altéré `404` sans fuite ; compte désactivé `403` sans modification du hash ; `app_rw` sans privilège direct sur `users`/`tenants` (`42501`) |
| Isolation croisée | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` | `tenant_invitations` et `audit_events` couvertes (identifiant, payload forgé `42501`, `contexte_db`, append-only `UPDATE`/`DELETE` → `42501` sous son propre contexte, lignes intactes côté admin) |
| Migrations et fonctions | `backend/crates/worker/tests/migrations_integration.rs` | tables `tenant_invitations`/`audit_events` créées et couvertes par RLS + clés composites ; `verifier_fonctions_iam` : 4 fonctions `SECURITY DEFINER` exécutables par `app_rw` et pas par `PUBLIC` ; `verifier_modules_isoles` : les deux tables déclarées dans `MODULES_EXPOSES` |

Web :

```bash
cd web
npm run lint && npm run typecheck && npm test && npm run build
```

Nouveaux tests : `tests/unit/password-policy.test.ts`,
`tests/unit/activation.test.tsx` (validation client, succès nouveau compte /
compte existant, double soumission, erreurs métier, panne + réessayer,
référence), `tests/unit/activation-proxy.test.ts` (relais BFF).

## 10. Limites connues (US-02-01)

- **Contexte appelant intermédiaire** : la création d'invitation s'appuie sur
  les en-têtes `x-tenant-id` et `x-user-id` **non signés** ; l'API vérifie en
  base l'appartenance active de l'utilisateur à ce tenant et l'état actif de
  l'établissement, mais ces en-têtes ne sont pas une session. Ils seront
  remplacés par la session authentifiée d'**US-02-02**/**US-02-05** et par les
  contrôles de permission du module rôles (**US-03-01**). L'endpoint
  d'acceptation est public par nature (jeton d'invitation).
- **Rôle prévu non appliqué** : `role_code` est stocké et validé sur
  l'invitation (et repris dans l'audit), mais aucune attribution de rôle n'est
  encore effectuée sur l'appartenance : le catalogue des rôles et permissions
  arrive avec **US-03-01**.
- **Pas d'envoi d'e-mail** : le jeton brut est renvoyé une seule fois dans la
  réponse `201` de création pour permettre la transmission manuelle du lien
  `…/activation?token=…` en attendant le module de notifications. Il ne doit
  jamais être journalisé ni collé dans un ticket.
- **Pas de page de connexion** : le succès d'activation invite l'utilisateur à
  se connecter, sans lien cliquable vers `/connexion` (livrée par US-02-02).
- **Audit minimal** : `audit_events` ne porte que les colonnes de base
  (acteur, action, ressource, métadonnées, `request_id`, date) ; avant/après,
  IP et appareil relèvent d'US-18-01, et les transitions `revoked`/`expired`
  seront couvertes par la matrice US-18-02.
- **Abus et sessions** : pas encore de limitation de débit (US-04-05), ni MFA,
  ni session ; paramètres Argon2id par défaut à calibrer sur le matériel cible
  avant mise en production.
- **Branche protégée** : la protection de branche GitHub reste indisponible
  sur le dépôt privé en plan gratuit (API `403`) — voir `ci.md` § 3.
