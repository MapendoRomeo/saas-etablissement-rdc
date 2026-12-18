# Runbook — Pipeline CI de qualité

> Story : **EN-01-02** — Pipeline CI de qualité (sprint S1, architecture § 16.3).
> Workflow : [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml).
> Dernière vérification locale : 2026-12-18.

## 1. Déclencheurs et principes

Le pipeline est déclenché sur `push` vers `main`, sur `pull_request` vers `main`
et manuellement (`workflow_dispatch`). Les exécutions concurrentes d'une même PR
sont annulées au profit de la plus récente (`concurrency`).

- Permissions minimales : `contents: read` uniquement (aucune écriture depuis
  une PR).
- Aucun secret réel : PostgreSQL de CI utilise des identifiants **éphémères**
  définis dans le workflow, valables uniquement le temps du runner.
- Quatre jobs parallèles, sans dépendance croisée : `backend`, `web`, `android`,
  `ios`.

## 2. Jobs et vérifications

| Job (statut requis) | Runner | Vérifications |
|---|---|---|
| `backend` | `ubuntu-latest` | `cargo fmt --all --check` ; `cargo clippy --workspace --all-targets -- -D warnings` ; `cargo test --workspace --all-targets -- --include-ignored` (unitaires + test d'intégration PostgreSQL des migrations, service `postgres:17-alpine`) |
| `web` | `ubuntu-latest` | `npm ci` ; `npm run lint` ; `npm run typecheck` ; `npm test` (Vitest) ; `npm run build` (Next.js) |
| `android` | `ubuntu-latest` | JDK 21 Temurin + SDK `platforms;android-37.1`, `build-tools;36.0.0` ; `./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug` |
| `ios` | `macos-15` | `xcodegen generate` ; `xcodebuild -project SaasEtablissement.xcodeproj -scheme SaasEtablissement -destination 'platform=iOS Simulator,name=iPhone 16' CODE_SIGNING_ALLOWED=NO build test` |

Notes :

- Le test d'intégration backend
  (`backend/crates/worker/tests/migrations_integration.rs`) est marqué
  `#[ignore]` pour que `cargo test --workspace` reste exécutable sans base
  locale ; la CI le joue grâce à `--include-ignored` avec `DATABASE_URL` pointant
  vers le service PostgreSQL éphémère. Il vérifie que les migrations créent
  `tenants`, `users`, `tenant_memberships` et restent idempotentes.
- Android exécute un test unitaire de base des tokens du thème
  (`mobile/android/app/src/test/java/rdc/saasetablissement/app/ui/theme/ThemeTokensTest.kt`).
- iOS exécute `DesignTokensTests` sur simulateur, sans signature de code.
- Les caches sont gérés par `Swatinem/rust-cache`, `actions/setup-node`
  (cache npm), `gradle/actions/setup-gradle` et XcodeGen installé via Homebrew.

## 3. Blocage des PR (vérifications obligatoires)

Le workflow fournit les statuts requis `backend`, `web`, `android` et `ios`.
Pour **bloquer la fusion** d'une PR si l'un échoue, la protection de la branche
`main` doit être activée dans les paramètres GitHub du dépôt (un fichier du
dépôt ne peut pas imposer cette règle à lui seul) :

1. **Settings → Branches → Add branch protection rule** (ou Ruleset) sur `main`.
2. Cocher **Require status checks to pass before merging**, puis sélectionner
   `backend`, `web`, `android`, `ios` (les noms apparaissent après la première
   exécution du workflow sur GitHub).
3. Cocher **Require branches to be up to date before merging** et interdire
   les contournements (`Do not allow bypassing the above settings`).

Équivalent en ligne de commande (jeton avec droit d'administration du dépôt) :

```bash
gh api --method PUT \
  repos/MapendoRomeo/saas-etablissement-rdc/branches/main/protection \
  -H "Accept: application/vnd.github+json" \
  --input - <<'JSON'
{
  "required_status_checks": {
    "strict": true,
    "contexts": ["backend", "web", "android", "ios"]
  },
  "enforce_admins": true,
  "required_pull_request_reviews": null,
  "restrictions": null,
  "allow_force_pushes": false,
  "allow_deletions": false
}
JSON
```

> Pour exiger une relecture par un tiers, remplacer
> `"required_pull_request_reviews": null` par
> `{"required_approving_review_count": 1, "dismiss_stale_reviews": true}`
> (un propriétaire seul ne peut pas approuver sa propre PR).
>
> **État au 2026-12-18** : le workflow est livré, la première exécution sur
> GitHub Actions a été corrigée et les vérifications passent (voir story
> EN-01-02). L'activation de la protection de branche a été tentée le
> 2026-12-18 : l'API GitHub la refuse (`403`) car le dépôt
> `MapendoRomeo/saas-etablissement-rdc` est **privé sur un plan GitHub gratuit**
> — la protection de branche exige un dépôt public ou un plan GitHub Pro/Team.
> Le critère « une PR est bloquée si une vérification obligatoire échoue » reste
> donc conditionné à ce changement de visibilité/plan ou à l'application de la
> commande ci-dessus.

## 4. Reproduction locale

```bash
# Backend (sans base : unitaires seuls ; avec Docker lancé : --include-ignored)
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
# avec PostgreSQL local (docker compose up -d, .env chargé ou DATABASE_URL exporté) :
cargo test --workspace --all-targets -- --include-ignored

# Web
cd ../web
npm ci
npm run lint && npm run typecheck && npm test && npm run build

# Android (JAVA_HOME et ANDROID_HOME requis)
cd ../mobile/android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug

# iOS (macOS uniquement)
cd ../mobile/ios
xcodegen generate
xcodebuild -project SaasEtablissement.xcodeproj -scheme SaasEtablissement \
  -destination 'platform=iOS Simulator,name=iPhone 16' \
  CODE_SIGNING_ALLOWED=NO build test
```

## 5. Limites connues

- Le pipeline n'a pas encore été exécuté sur GitHub Actions (premier push à
  venir) ; le job `ios` n'est pas vérifiable sur le poste Windows actuel.
- Le test d'intégration PostgreSQL n'a pas été exécuté localement le 2026-12-18
  (démon Docker arrêté) : il est compilé et sera joué par la CI. Pour le jouer
  localement : `docker compose up -d`, charger `.env` puis lancer la commande
  `--include-ignored` ci-dessus.
- Non couverts à ce stade (stories ultérieures) : Redis/MinIO dans les tests,
  OpenAPI, tests E2E web, audit de dépendances, SBOM, scan d'images
  (`EN-01-04`, `EN-01-05`) ; le déploiement staging est décrit dans
  [`docs/runbooks/deploy-staging.md`](deploy-staging.md).
- La protection de branche est un réglage GitHub hors dépôt : voir § 3.
