# Journal d'audit métier — entrées complètes, masquage et append-only (US-18-01)

> Story : **US-18-01** — Enregistrer un audit append-only (FR-AUD-001,
> FR-AUD-002, FR-AUD-007, architecture § 13.3 et § 13.4).
> Étendu par **US-18-02** (matrice des actions sensibles), **US-18-03**
> (filtres, détail et export enrichis), **US-05-01** (provisionnement de
> tenant : `tenant.provisioned` et `iam.invitation_created` avec
> `is_initial_admin`) et **US-05-02** (cycle de vie : `tenant.activated`,
> `tenant.suspended`, `tenant.reactivated`, `tenant.archived`).
> Ce document décrit le modèle, l'écriture centralisée, le masquage, les
> garanties d'immuabilité, l'indexation et la séparation avec les logs
> techniques. Les entrées sont stockées dans la table métier `audit_events`.

## 1. Modèle d'une entrée

| Colonne | Type | Contenu |
|---|---|---|
| `id` | `uuid` (UUIDv7) | Identifiant de l'entrée |
| `tenant_id` | `uuid NOT NULL` | Établissement de l'événement (clé primaire composite `(tenant_id, id)`, RLS activée et forcée) |
| `actor_user_id` | `uuid` nullable | Acteur à l'origine de l'action (`NULL` pour une action système) |
| `action` | `text` | Code `domaine.action` (contrainte `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$`) |
| `resource_type` | `text` | Type de ressource (`tenant_membership`, `custom_role`, `tenant_invitation`, `user`, `tenant`, `audit_journal`…) |
| `resource_id` | `uuid` nullable | Identifiant de la ressource concernée |
| `before_data` | `jsonb` nullable | Valeurs avant modification (objet JSON), `NULL` sans changement d'état |
| `after_data` | `jsonb` nullable | Valeurs après modification (objet JSON), `NULL` sans changement d'état |
| `metadata` | `jsonb NOT NULL` | Métadonnées complémentaires (cible, rôle, portée, compteurs…) |
| `ip_address` | `inet` nullable | Adresse du visiteur : celle qu'atteste le dernier mandataire de confiance, à défaut pair TCP |
| `device` | `text` nullable | Libellé d'appareil dérivé de l'agent utilisateur (ex. « Chrome · Windows », « Appareil inconnu »), borné à 128 caractères |
| `request_id` | `text` nullable | Identifiant de corrélation de la requête (`req_<uuidv7>` ou en-tête `x-request-id` sûr) |
| `created_at` | `timestamptz NOT NULL` | Horodatage posé par la base (`now()`) |

Les colonnes `before_data` et `after_data` sont ajoutées par la migration
`backend/migrations/0017_audit_journal_complet.sql` avec des contraintes de
type (`jsonb_typeof(...) = 'object'` ou `NULL`) et une bornage de `device`
(1 à 128 caractères).

## 2. Écriture centralisée et contexte de requête

- Le middleware `observe` (`backend/crates/socle/src/observability.rs`) enrichit
  `RequestContext` avec l'adresse IP cliente (`adresse_du_visiteur`,
  [`garde-fous-reseau.md`](../runbooks/garde-fous-reseau.md) § 2.5) et le
  libellé d'appareil dérivé de l'agent utilisateur (`iam::libelle_appareil`).
  Les logs techniques JSON **ne** reprennent ni l'IP ni l'appareil.
- Toute écriture d'audit passe par `journal_audit::ecrire_evenement`
  (`backend/crates/socle/src/journal_audit.rs`) : `ContexteAudit::depuis_requete`
  construit le bornage `tenant_id`, `actor_user_id`, `request_id`, `ip` et
  `appareil` depuis le `RequestContext` ; `EntreeAudit` décrit l'action, la
  ressource, les valeurs avant/après et les métadonnées. Depuis US-18-02,
  `ecrire_evenement` refuse (`sqlx::Error::Protocol`) toute action absente de
  la matrice `audit_matrice::ACTIONS_AUDIT` (voir
  [`docs/security/matrice-audit-actions-sensibles.md`](matrice-audit-actions-sensibles.md)).
- Les écritures sont faites dans la même transaction `TenantDb` que la
  mutation métier (RLS active, rien n'est journalisé si la transaction échoue).
  Les anciens helpers locaux d'écriture d'audit (authentification, invitations,
  attributions de rôles, rôles personnalisés, cycle de vie des membres, niveaux
  d'enseignement, export du journal) délèguent tous à ce writer unique.

### Événements avec valeurs avant/après

| Action | `before_data` | `after_data` |
|---|---|---|
| `iam.invitation_created` | `null` | `{ status: "pending", role_code, expires_at }` (+ `is_initial_admin` pour l'administrateur initial, US-05-01) |
| `iam.invitation_accepted` | `{ status: "pending" }` | `{ status: "accepted", role_code, user_id, membership_id, account_created, role_assigned, is_initial_admin }` |
| `iam.role_assigned` | `null` | `{ assigned: true, assignment_id, role_kind, role_code, role_name, custom_role_id, scope, scopes, assigned_by }` |
| `iam.role_removed` | `{ assigned: true, assignment_id, role_kind, role_code, role_name, custom_role_id, scope, scopes, assigned_by, assigned_at }` | `{ assigned: false }` |
| `iam.role_created` | `null` | `{ code, name, permissions, scopes, active: true }` |
| `iam.role_updated` | `{ code, name, permissions, scopes }` | `{ code, name, permissions, scopes }` |
| `iam.role_scope_updated` | `{ scopes }` | `{ scopes }` |
| `iam.role_activated` / `iam.role_deactivated` | `{ active }` | `{ active }` |
| `iam.role_deleted` | `{ code, name, permissions, scopes }` | `null` |
| `iam.user_deactivated` / `iam.user_archived` | `{ status }` | `{ status }` |
| `tenant.education_levels_updated` | `{ levels }` | `{ levels }` |
| `tenant.provisioned` | `null` | `{ code, name, status: "configuration", establishment_type, country, domain }` (US-05-01) |
| `tenant.activated` | `{ status: "configuration" \| "pending" }` | `{ status: "active" }` + `metadata` `{ transition, previous_status, new_status, reason, sessions_revoked }` (US-05-02) |
| `tenant.suspended` | `{ status: "active" \| "past_due" }` | `{ status: "suspended" }` + `metadata` `{ transition, previous_status, new_status, reason, sessions_revoked }` (US-05-02) |
| `tenant.reactivated` | `{ status: "suspended" }` | `{ status: "active" }` + `metadata` `{ transition, previous_status, new_status, reason, sessions_revoked }` (US-05-02) |
| `tenant.archived` | `{ status }` (tout état non archivé) | `{ status: "archived" }` + `metadata` `{ transition, previous_status, new_status, reason, sessions_revoked }` (US-05-02) |

Les événements sans changement d'état (connexion, échec d'authentification,
session, MFA, mot de passe, `iam.privilege_escalation_refused`,
`iam.user_sessions_revoked`, `audit.exported`) portent `before_data` et
`after_data` à `NULL` ; leurs détails restent dans `metadata`.

Métadonnées propres aux comptes :

| Action | `metadata`, en plus de l'utilisateur visé |
|---|---|
| `iam.invitation_accepted` | `password_set` (le mot de passe saisi est devenu celui du compte), `sessions_revoked`, `mfa_removed` |
| `iam.email_verified` | `method` = `token` (lien de vérification) ou `invitation` ; avec `invitation`, aussi `sessions_revoked` et `mfa_removed` |
| `iam.privilege_escalation_refused` | sur le rôle d'un membre, `operation` = `assign` ou `remove` |

## 3. Masquage des données sensibles

`journal_audit::assainir_json` s'applique avant insertion à `metadata`,
`before_data` et `after_data` (parcours récursif des objets et tableaux, borné
à 32 niveaux ; au-delà, toute valeur non nulle devient `[masqué]`) :

- **Clés secrètes** remplacées par `[masqué]` : toute clé contenant
  `password`, `passwd`, `mot_de_passe`, `secret`, `token`, `jeton`,
  `authorization`, `cookie`, `api_key`, `apikey`, `private_key`, `credential`
  ou `signature`, ainsi que les clés exactes `pin`, `code_pin`, `cvv`, `cvc`,
  `card_number`, `numero_carte`, `iban`, `totp`, `recovery_codes`,
  `backup_codes` (les compteurs comme `recovery_codes_generated` restent
  lisibles) ;
- **E-mails** (clés `email`, `e_mail`, `mail`, `courriel`, `adresse_email` ou
  suffixe `_email`) masqués avec la règle du journal (`a***@domaine`), sauf
  les clés déjà marquées `*_masked`/`masked_*` (ex. `email_masked` n'est
  jamais re-masqué) ;
- **Téléphones** (clés `phone`, `telephone`, `tel`, `mobile`, `whatsapp` ou
  suffixes `_phone`/`_telephone`) réduits aux deux derniers chiffres
  (`••••56`), `[masqué]` si moins de quatre chiffres ;
- **Chaînes ressemblant à un jeton** (`Bearer …`, `Basic …`, JWT `eyJ…` à
  trois segments, clé d'accès AWS `AKIA…`/`ASIA…`) remplacées par `[masqué]` ;
- l'IP est revalidée (`IpAddr`) et les valeurs non-IP sont ignorées ;
- l'appareil est nettoyé (caractères de contrôle, espaces compactés) et borné
  à 128 caractères.

Les valeurs d'origine ne sont jamais modifiées en mémoire.

## 4. Immuabilité (append-only)

- **Privilèges** (migration 0004) : `app_rw` ne dispose que de `SELECT` et
  `INSERT` sur `audit_events` ; tout `UPDATE`/`DELETE` échoue en `42501`.
- **Déclencheurs** (migration 0017) : `audit_events_refuser_alteration()`
  élève `insufficient_privilege` (`42501`) sur `BEFORE UPDATE OR DELETE` (par
  ligne) et `BEFORE TRUNCATE` (par instruction). Même le rôle propriétaire
  (`DATABASE_URL`) ne peut donc plus modifier, supprimer ou tronquer une
  entrée par requête SQL ordinaire.
- **API** : aucun endpoint d'écriture n'existe sur `/api/v1/audit/events`
  (lecture seule, US-03-07).

Limite : un superutilisateur PostgreSQL peut, par principe, désactiver un
déclencheur ou restaurer un dump ; la garantie applicative cible les rôles
`app_rw` et propriétaire normal.

## 5. Indexation

| Index | Colonnes | Usage |
|---|---|---|
| `audit_events_tenant_created_idx` | `(tenant_id, created_at)` | Liste chronologique par établissement (déjà en 0004) |
| `audit_events_actor_idx` | `(tenant_id, actor_user_id)` | Filtre acteur (déjà en 0004) |
| `audit_events_resource_idx` | `(tenant_id, resource_type, resource_id)` | Filtre ressource (déjà en 0004) |
| `audit_events_tenant_action_created_idx` (0017) | `(tenant_id, action, created_at DESC)` | Filtre action trié du plus récent au plus ancien |
| `audit_events_tenant_request_idx` (0017) | `(tenant_id, request_id) WHERE request_id IS NOT NULL` | Corrélation par `request_id` |

## 6. Séparation avec les logs techniques

- Le **journal d'audit** est une table dédiée (`audit_events`), sous RLS,
  consultable uniquement via `GET /api/v1/audit/events` (permission
  `audit.read`) et son export CSV.
- Les **logs techniques** sont des lignes JSON `tracing` (voir
  `docs/runbooks/observability.md`) : identifiants de corrélation, méthode,
  motif de route, statut, durée, événements de garde-fous. Ils n'incluent ni
  IP, ni appareil, ni contenu de requête, ni PII, ni secret.
- La corrélation entre les deux passe par `request_id` et `trace_id` ; l'IP et
  l'appareil ne vivent que dans `audit_events`.

## 7. Exposition en lecture

Depuis US-18-01, chaque événement renvoyé par `GET /api/v1/audit/events`
expose en plus `ip_address` (texte sans préfixe de longueur via
`host(ip_address)`), `device`, `before_data` et `after_data` (objets JSON ou
`null`). Depuis US-18-03, chaque événement expose aussi `result`
(`success`, `failure` ou `refused`), dérivé du code d'action par une règle
déterministe unique : suffixe `_refused` → `refused`, suffixe `_failed` →
`failure`, sinon `success` ; le filtre `result` de la liste et de l'export
applique la même règle en SQL et refuse toute autre valeur (`422
VALIDATION_ERROR`, aucun export audité). L'écran web et le relais BFF
relaient les filtres période, acteur, action, ressource et résultat, le
détail affiche les valeurs avant/après autorisées (déjà masquées à
l'écriture), l'IP et l'appareil, et le CSV exporte les colonnes
`resultat`, `ip_address`, `appareil`, `avant` et `apres` en plus de
l'en-tête enrichi.

## 7 bis. Fichier CSV exporté (US-18-03)

En-tête :
`date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees`.
Les valeurs `avant` et `apres` sont sérialisées en JSON compact puis
échappées RFC 4180 ; les formules tableur sont neutralisées par préfixe `'`.
L'export reste plafonné à 5 000 entrées, soumis à `audit.read` et audité
`audit.exported` (métadonnées `filters.result` comprise).

## 8. Tests

- Unitaires (`journal_audit::tests`) : masquage des clés secrètes, e-mails,
  téléphones, jetons dans les chaînes, récursivité et borne de profondeur,
  conservation des champs utiles (`email_masked`, `role_code`, compteurs),
  construction du contexte et nettoyage/bornage de l'appareil.
- PostgreSQL (`backend/crates/socle/src/audit_tests.rs`,
  `journal_d_audit_complet_masque_indexe_et_append_only_renforce`,
  `#[ignore]` exécuté en CI) : requête HTTP réelle avec `x-forwarded-for`,
  `User-Agent` et `x-request-id` → entrée exposée avec acteur, ressource,
  avant/après, horodatage, IP, appareil et `request_id` ; masquage persistant
  en base des secrets/e-mails/téléphones dans `metadata`/`before_data`/
  `after_data` ; présence des cinq index ; refus `42501` d'`UPDATE`, `DELETE`
  et `TRUNCATE` même pour le rôle admin ; entrée intacte après tentatives ;
  scénario `filtres_resultat_detail_avant_apres_et_export_enrichi` (US-18-03) :
  classement `success`/`failure`/`refused`, filtres `result` combinés à
  acteur/ressource/période, détail avant/après/IP/appareil, refus `422`
  sans export audité, CSV enrichi et absence de fuite inter-tenant.
- Matrice et garde-fou CI (`audit_matrice::tests`, 6 tests unitaires) :
  toutes les actions du code sont répertoriées, chaque action déclarée est
  couverte par un test existant et citée dans
  `docs/security/matrice-audit-actions-sensibles.md`, une action non
  répertoriée est refusée par `verifier_action`.

## 9. Limites connues

- Le partitionnement mensuel de `audit_events` (architecture § 8.5, candidat
  dès le MVP) n'est pas encore implémenté ; la table reste une table unique
  indexée par tenant et date.
- Les événements sans changement d'état conservent `before_data`/`after_data`
  à `NULL` (information dans `metadata`).
- L'adresse vaut ce que valent `API_TRUSTED_PROXY_HOPS` et le réseau devant
  l'API (conditions au § 2.5 de
  [`garde-fous-reseau.md`](../runbooks/garde-fous-reseau.md)).
- La matrice des actions sensibles est livrée par US-18-02
  ([`docs/security/matrice-audit-actions-sensibles.md`](matrice-audit-actions-sensibles.md)) :
  les actions V0 disponibles sont instrumentées et couvertes par un test, les
  catégories notes, paiements, remboursements, salaires et publications sont
  déclarées « Prévue » et le garde-fou CI imposera leur audit à mesure de leur
  livraison (preuve transverse finale à G5) ; l'enrichissement des
  filtres/UI/export est livré par US-18-03.
- `result` est dérivé du suffixe de l'action et n'est pas une colonne
  persistée : un code inconnu sans suffixe `_refused`/`_failed` est classé
  `success` (les actions non répertoriées restent refusées à l'écriture par
  la matrice US-18-02).
