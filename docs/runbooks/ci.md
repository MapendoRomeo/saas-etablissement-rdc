# Runbook — Pipeline CI de qualité

> Stories : **EN-01-02** (pipeline), **EN-01-05** (secrets, dépendances, images),
> **EN-01-06** (sauvegarde et restauration), **US-04-03** (isolation croisée), **US-25-05**
> (règles d'alerte) ; architecture § 16.3.
> Workflow : [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml).

## 1. Déclencheurs et principes

Le pipeline est déclenché sur `push` vers `main`, sur `pull_request` vers `main`
et manuellement (`workflow_dispatch`). Les exécutions concurrentes d'une même PR
sont annulées au profit de la plus récente (`concurrency`).

- Permissions minimales : `contents: read` uniquement (aucune écriture depuis
  une PR).
- Aucun secret réel : les services de CI utilisent des identifiants **éphémères**
  définis dans le workflow, valables uniquement le temps du runner.
- Actions épinglées par SHA de commit, la version en commentaire ; Dependabot les met à jour.
- Jobs parallèles, sauf `navigateurs`, qui attend `e2e`.

## 2. Jobs et vérifications

| Job | Runner | Vérifications |
|---|---|---|
| `backend` | `ubuntu-latest` | Services éphémères PostgreSQL 17, Redis 7 et MinIO. `cargo fmt --all --check` ; `cargo clippy --workspace --all-targets -- -D warnings` ; `cargo test --workspace --all-targets -- --include-ignored`, essais avec la base compris. Artefact `isolation-report` (rapport d'exécution de l'isolation croisée, 14 jours) |
| `web` | `ubuntu-latest` | `npm ci` ; `npm run lint` ; `npm run typecheck` ; `npm test` (Vitest) ; `npm run build` |
| `e2e` | `ubuntu-latest` | PostgreSQL 17 éphémère ; compile `api`, `migrate` et `seed-demo` ; construit le site. `scripts/e2e/pile.sh` crée une base neuve, la migre, charge l'école de démonstration, lance l'API et le serveur de production du site, puis `npx playwright test` dans Chromium : connexion, périmètre d'un parent et d'un enseignant, appel, notes, encaissement, avoir, paie, import d'élèves, ouverture d'une école et demande d'inscription, plateforme, usage au clavier, accessibilité des pages (axe, WCAG 2.1 AA, clair et sombre), poids des pages (500 Ko de JavaScript au plus), tenue à 360 et 412 px, au zoom de 200 % et sur tablette. Traces des échecs gardées 7 jours |
| `navigateurs` | `ubuntu-latest` | Après `e2e`, dont il reprend l'API et le site construits : les écrans de quatre rôles, un appel complet, un reçu PDF, la recherche et l'apparence, dans Firefox, Safari (WebKit) et sur iPhone (`tests/e2e/90-navigateurs.spec.ts`). Pour Safari, `pile.sh` sert aussi le site en HTTPS avec un certificat jetable : il refuse un cookie `Secure` sur `http://localhost` |
| `android` | `ubuntu-latest` | JDK 21 Temurin, SDK `platforms;android-37.1`, `build-tools;36.0.0` ; `./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug` ; puis `:app:assembleRelease`, réduite par R8 et non signée |
| `ios` | `macos-15` | `xcodegen generate` ; simulateur `iPhone 16`, créé s'il manque ; `xcodebuild … build test` ; image de chaque écran, devant une école inventée, dans l'artefact `captures-iphone` (7 jours, même après un échec) ; version Release pour un vrai iPhone, non signée ; schéma `Accessibilite` : l'audit d'accessibilité du système, écran par écran |
| `secrets` | `ubuntu-latest` | Gitleaks sur l'historique Git complet (`fetch-depth: 0`) avec `.gitleaks.toml` ; échoue si un secret est détecté |
| `dependencies` | `ubuntu-latest` | `cargo audit` (RustSec) dans `backend/` ; `npm audit --audit-level=high --package-lock-only` dans `web/` |
| `images (api)`, `images (worker)`, `images (web)` | `ubuntu-latest` | `docker build` de l'image cible ; utilisateur non root (`Config.User` et `id -u` ≠ 0) ; scan Trivy (`CRITICAL,HIGH`, `ignore-unfixed`, `os,library`, bloquant) |
| `backup-restore` | `ubuntu-latest` | Syntaxe des scripts ; la [matrice des droits](../security/matrice-permissions.md) et la [documentation de l'API](../api/README.md) suivent le code. PostgreSQL 17 et MinIO éphémères : `scripts/db/essai-restauration.sh` (toutes les migrations, deux écoles remplies, sauvegarde chiffrée, refus d'une sauvegarde altérée, restauration dans une base neuve, comparaison du contenu, de la structure et des droits, cloisonnement vérifié avec `app_rw`, durées dans le résumé de l'exécution) ; sauvegarde et restauration du stockage objet avec manifeste et empreintes SHA-256 ; alerte SNS simulée |
| `infra` | `ubuntu-latest` | Terraform : format, mêmes fichiers en staging et en production, `validate`, essai du module avec un fournisseur simulé ; `promtool` sur les règles d'alerte et leurs essais. Aucun compte AWS |

Notes :

- Les essais avec la base sont marqués `#[ignore]` pour que `cargo test --workspace` reste
  exécutable sans elle ; la CI les joue grâce à `--include-ignored`.
- Des garde-fous arrêtent la CI quand le code et sa documentation divergent :

  | Ce qui doit suivre | Garde-fou |
  |---|---|
  | Chaque table d'école : RLS forcée, clés avec l'école, module déclaré | [`isolation-tests.md`](isolation-tests.md) § 2 |
  | Chaque action d'audit : déclarée, exercée par un essai, documentée | [`matrice-audit-actions-sensibles.md`](../security/matrice-audit-actions-sensibles.md) § 4 |
  | Chaque alerte : règle, procédure, mesure exposée | [`alertes.md`](alertes.md) § 1 |
  | Chaque table et colonne : exportée ou écartée de la copie d'une école | [`donnees-d-une-ecole.md`](donnees-d-une-ecole.md) § 4 |
  | Droits de chaque route, description de l'API | job `backup-restore` |

- Les caches sont gérés par `Swatinem/rust-cache`, `actions/setup-node` (npm) et
  `gradle/actions/setup-gradle`.
- Le job `secrets` n'a que `contents: read` et `pull-requests: read` ; commentaires de PR et
  dépôt d'artefacts de Gitleaks désactivés. En cas de détection :
  [`secrets-supply-chain.md`](secrets-supply-chain.md) § 4.

## 3. Blocage des PR (vérifications obligatoires)

Un fichier du dépôt ne peut pas imposer cette règle : la protection de la branche `main` se
règle dans GitHub (**Settings → Branches**). Elle exige que la branche soit à jour et que dix
statuts soient verts, administrateurs compris : `backend`, `web`, `android`, `ios`,
`secrets`, `dependencies`, `images (api)`, `images (worker)`, `images (web)` et
`backup-restore`.

**`e2e`, `navigateurs` et `infra` n'y sont pas encore** : la commande suivante les ajoute, avec
un jeton qui a le droit d'administration du dépôt.

```bash
gh api --method PUT 'repos/{owner}/{repo}/branches/main/protection' \
  -H "Accept: application/vnd.github+json" \
  --input - <<'JSON'
{
  "required_status_checks": {
    "strict": true,
    "contexts": ["backend", "web", "e2e", "navigateurs", "android", "ios", "secrets", "dependencies", "images (api)", "images (worker)", "images (web)", "backup-restore", "infra"]
  },
  "enforce_admins": true,
  "required_pull_request_reviews": null,
  "restrictions": null,
  "allow_force_pushes": false,
  "allow_deletions": false
}
JSON
```

- Pour exiger une relecture par un tiers, remplacer
  `"required_pull_request_reviews": null` par
  `{"required_approving_review_count": 1, "dismiss_stale_reviews": true}`
  (un propriétaire seul ne peut pas approuver sa propre PR).
- La protection demande un dépôt public ou un plan GitHub payant : la revoir si la
  visibilité du dépôt ou le plan change.

## 4. Reproduction locale

```bash
# Backend (sans base : unitaires seuls)
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
# avec PostgreSQL, Redis et MinIO (docker compose up -d, .env copié de .env.example) :
cargo test --workspace --all-targets -- --include-ignored

# Web
cd ../web
npm ci
npm run lint && npm run typecheck && npm test && npm run build

# Parcours de bout en bout : base jetable « e2e » recréée à chaque lancement
# (docker compose up -d, binaires et site déjà construits)
cd ../backend && cargo build -p api -p worker
cd ../web && npm run build && npx playwright install chromium
bash ../scripts/e2e/pile.sh npx playwright test --project=ordinateur --project=telephone
# un seul fichier : bash ../scripts/e2e/pile.sh npx playwright test 03-appel
# autres navigateurs : npx playwright install firefox webkit, puis
# bash ../scripts/e2e/pile.sh npx playwright test --project=firefox --project=safari --project=iphone

# Android (JAVA_HOME et ANDROID_HOME requis)
cd ../mobile/android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug

# iOS (macOS uniquement)
cd ../ios
xcodegen generate
xcodebuild -project SaasEtablissement.xcodeproj -scheme SaasEtablissement \
  -destination 'platform=iOS Simulator,name=iPhone 16' \
  CODE_SIGNING_ALLOWED=NO build test
```

Depuis la racine du dépôt :

```bash
# Droits et API : les documents suivent-ils le code ?
node scripts/securite/matrice-permissions.mjs --verifier
node scripts/api/openapi.mjs --verifier

# Secrets et dépendances ; images : secrets-supply-chain.md § 5
gitleaks detect --source . --config .gitleaks.toml --redact -v
(cd backend && cargo audit)
(cd web && npm audit --audit-level=high --package-lock-only)

# Sauvegarde et restauration (docker compose up -d) ; exercice complet : backup-restore.md § 5
for script in scripts/backup/*.sh scripts/db/*.sh scripts/charge/*.sh; do bash -n "$script"; done
(cd backend && cargo build -p worker) && bash scripts/db/essai-restauration.sh

# Infrastructure et alertes, sans compte AWS : infrastructure.md § 9
```

## 5. Limites connues

- **iPhone** : rien ne se vérifie hors de macOS ; la CI est le seul contrôle depuis Windows ou
  Linux.
- **Android** : aucun essai sur émulateur ni sur téléphone ; pas d'audit automatisé des
  dépendances.
- **Images** : ni signature (Sigstore/Cosign) ni inventaire des composants (SBOM).
- **Déploiement** : la CI ne parle jamais à AWS ; voir [`deploy-staging.md`](deploy-staging.md).
