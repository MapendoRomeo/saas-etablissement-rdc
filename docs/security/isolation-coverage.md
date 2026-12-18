# Rapport de couverture — Isolation croisée des tenants (US-04-03)

> Story : **US-04-03** — Exécuter la suite de tests d'isolation croisée (sprint
> S2, tranches `.a` à `.d`).
> Références : architecture § 6.3, § 6.4, § 6.6 ; PRD § 10 ; story
> `docs/planning/stories/01-foundation.md` ; runbook
> [`docs/runbooks/isolation-tests.md`](../runbooks/isolation-tests.md).
> Dernière mise à jour : 2026-12-18.

Ce rapport est **vérifié en CI** : le test unitaire
`tenant_db::isolation::tests::le_rapport_de_couverture_reference_chaque_module_et_vecteur`
échoue si un module de `MODULES_EXPOSES` ou un vecteur de `VECTEURS_ISOLATION`
n'est pas mentionné ici, et le garde-fou `verifier_modules_isoles`
(`backend/crates/worker/tests/migrations_integration.rs`) échoue si une table
métier de `public` n'est pas déclarée dans `MODULES_EXPOSES`.

## 1. Modules exposés

| Code module | Table métier | Tests d'isolation | État |
|---|---|---|---|
| `iam.appartenances` | `tenant_memberships` | `backend/crates/tenant-db/tests/cross_tenant_isolation.rs` (base, cache, stockage, job) ; `backend/crates/api/src/isolation_tests.rs` (HTTP : path, payload, 404/403) | Couvert |

Aucun autre module métier n'est exposé à ce stade (seuls les endpoints
techniques `/health/*`, `/version` et `/metrics` existent). Toute nouvelle table
métier fera échouer la CI tant qu'elle n'est pas déclarée et couverte.

## 2. Matrice vecteurs × modules

| Code vecteur | Libellé (architecture § 6.6) | `iam.appartenances` | Preuve |
|---|---|---|---|
| `identifiant` | Accès par identifiant d'un autre tenant | Couvert | `SELECT`/`UPDATE`/`DELETE` par identifiant d'un appartenance d'un autre tenant sous le contexte A : 0 ligne, `UPDATE`/`DELETE` 0 ligne affectée, donnée intacte |
| `path` | Accès par changement de paramètre ou de chemin | Couvert | HTTP : `GET /isolation-test/memberships/{id_autre_tenant}` → `404` `{"error":"not_found"}` sans données ; chemin forgé (`%2e%2e`, préfixe d'un autre tenant) → `404` sans données |
| `payload` | Ajout d'un `tenant_id` forgé dans un payload | Couvert | Base : `INSERT`/`UPDATE` avec `tenant_id` d'un autre tenant sous contexte A → SQLSTATE `42501` ; HTTP : `POST` avec `tenant_id` ≠ contexte → `403` `{"error":"forbidden"}`, aucune ligne créée |
| `cache` | Lecture via le mauvais cache Redis | Couvert | `cache_key` préfixe `t:{tenant_id}:` : une lecture du tenant B sur la même clé logique ne retourne pas la valeur du tenant A |
| `stockage` | Accès à une URL S3 signée d'un autre tenant | Couvert | `storage_key` préfixe `tenants/{tenant_id}/` : chemins distincts par tenant, traversée (`..`, absolu, `\`) refusée |
| `job` | Exécution d'un job avec un tenant forgé | Couvert | Payload sans tenant ou invalide rejeté (`job_tenant`) ; job dont le payload désigne le tenant B ne lit aucune donnée du tenant A |
| `contexte_db` | Oubli du contexte `SET LOCAL` | Couvert | Requête `SELECT`/`INSERT` sans contexte sur `tenant_memberships` → erreur PostgreSQL (aucune ligne) |
| `role_db` | Rôle DB applicatif sans politique RLS | Couvert | `verify_application_role` accepte `app_rw` (sans `BYPASSRLS`) et refuse le rôle admin/superutilisateur |

## 3. Assertions « sans données »

- Un accès inter-tenant ne retourne jamais de ligne : au niveau HTTP, réponse
  `404` (identifiant ou chemin) ou `403` (payload forgé) avec un corps
  générique (`{"error":"..."}`) ne contenant ni identifiant, ni utilisateur, ni
  statut de l'autre tenant.
- Au niveau base, la RLS et les clés composites renvoient 0 ligne ou une erreur
  (`42501`/`23503`) sans divulguer de donnée.

## 4. Exécution et blocage CI

- Les tests PostgreSQL sont marqués `#[ignore]` pour permettre
  `cargo test --workspace` sans base ; le job CI `backend` les exécute via
  `cargo test --workspace --all-targets -- --include-ignored` contre PostgreSQL
  17 éphémère. Un échec fait échouer le job `backend`.
- Le rapport d'exécution détaillé est écrit par les tests dans le répertoire
  désigné par la variable `ISOLATION_REPORT_DIR` (artefact CI
  `isolation-report` du job `backend`) ; en local, les mêmes fichiers sont
  produits dans le répertoire choisi.
- **Blocage de fusion** : le statut `backend` est un statut requis déclaré dans
  le runbook [`docs/runbooks/ci.md`](../runbooks/ci.md) § 3. La protection de
  branche GitHub reste indisponible sur le dépôt privé en plan gratuit (API
  `403`, voir `ci.md` § 3) ; tant que ce réglage n'est pas activé côté GitHub,
  la fusion manuelle d'une PR dont le job `backend` est rouge reste possible —
  limite consignée dans la story.

## 5. Ajouter un module à la matrice

1. Ajouter une entrée dans `MODULES_EXPOSES`
   (`backend/crates/tenant-db/src/isolation.rs`) avec sa table métier.
2. Ajouter ses tests d'accès par identifiant d'un autre tenant (base et HTTP)
   dans la suite d'isolation.
3. Compléter ce rapport (§ 1 et § 2) : le test unitaire et le garde-fou CI
   échouent sinon.
4. `GRANT` et politique RLS selon `docs/runbooks/multi-tenant-rls.md` § 4.
