# Runbook — Pipeline CI de qualité

> Stories : **EN-01-02** — Pipeline CI de qualité, complété par **EN-01-05**
> (scan de secrets, audit des dépendances, images non root et scan Trivy),
> **EN-01-06** (sauvegarde/restauration PostgreSQL et stockage objet testées) et
> **US-04-01** (garde-fou de couverture RLS et tests d'intégration du contexte
> tenant `TenantDb`), **US-04-02** (garde-fou des clés et références
> intra-tenant), **US-04-03** (suite d'isolation croisée et artefact de
> couverture), **US-02-01** (invitations, activation de compte, audit et page
> web `/activation`), **US-02-02** (connexion e-mail et mot de passe, page
> web `/connexion`, limitation progressive des tentatives), **US-02-03**
> (vérification d'e-mail à usage unique, page web `/verifier-email`, renvoi),
> **US-02-04** (sessions, jetons d'accès/ticket de sélection, choix et bascule
> d'établissement `/connexion/etablissement`, espace `/espace`, BFF cookies
> `HttpOnly`), **US-02-05** (rotation du jeton de rafraîchissement, détection
> de réutilisation, révocation de famille, rafraîchissement transparent BFF),
> **US-02-06** (liste des sessions et appareils, révocation d'une session ou
> de toutes les autres, page `/compte/sessions`) et **US-02-07**
> (réinitialisation de mot de passe oublié : demande générique, jeton à usage
> unique haché expirant en 60 min, révocation des sessions, pages
> `/mot-de-passe-oublie` et `/reinitialiser-mot-de-passe`), **US-02-08**
> (MFA TOTP : enrôlement avec QR code et clé manuelle, codes de secours
> affichés une seule fois, vérification à la connexion, MFA obligatoire pour
> les rôles sensibles, step-up, pages `/connexion/mfa` et `/mfa/configuration`)
> et **US-03-01** (catalogue de permissions et rôles système : 106 permissions
> `domaine.action` du PRD § 9.1, 12 rôles système de tenant et 2 rôles SaaS
> séparés, lecture seule via `GET /api/v1/roles` et `GET /api/v1/permissions`,
> page `/roles` et relais BFF `/api/roles`), **US-03-02** (rôles personnalisés
> d'établissement : migration 0013 `custom_roles`/`custom_role_permissions`,
> endpoints `/api/v1/roles/custom…`, pages `/roles/personnalises…` et relais
> BFF `/api/permissions` et `/api/roles/custom…`), **US-03-03** (portées des
> rôles : migration 0014 `custom_role_scopes`, filtrage serveur
> `?scope_type=&scope_id=`, audit `iam.role_scope_updated`, sélection de la
> portée dans l'éditeur web) (architecture § 16.3).
> Workflow : [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml).
> Dernière vérification locale : 2026-12-20.

## 1. Déclencheurs et principes

Le pipeline est déclenché sur `push` vers `main`, sur `pull_request` vers `main`
et manuellement (`workflow_dispatch`). Les exécutions concurrentes d'une même PR
sont annulées au profit de la plus récente (`concurrency`).

- Permissions minimales : `contents: read` uniquement (aucune écriture depuis
  une PR).
- Aucun secret réel : PostgreSQL de CI utilise des identifiants **éphémères**
  définis dans le workflow, valables uniquement le temps du runner.
- Jobs parallèles, sans dépendance croisée sauf `navigateurs`, qui attend `e2e` : `backend`, `web`, `e2e`, `android`,
  `ios` (EN-01-02) ; `secrets`, `dependencies`, `images (api|worker|web)`
  (EN-01-05) ; `backup-restore` (EN-01-06).

## 2. Jobs et vérifications

| Job (statut requis) | Runner | Vérifications |
|---|---|---|
| `backend` | `ubuntu-latest` | `cargo fmt --all --check` ; `cargo clippy --workspace --all-targets -- -D warnings` ; `cargo test --workspace --all-targets -- --include-ignored` (unitaires + tests d'intégration PostgreSQL des migrations, de la couverture RLS, des clés intra-tenant, du wrapper `TenantDb` et de l'isolation croisée, service `postgres:17-alpine`) ; publication de l'artefact `isolation-report` (rapport d'exécution US-04-03, `ISOLATION_REPORT_DIR`, conservation 14 jours) |
| `web` | `ubuntu-latest` | `npm ci` ; `npm run lint` ; `npm run typecheck` ; `npm test` (Vitest, dont politique de mot de passe, formulaires `/activation`, `/connexion`, `/verifier-email`, `/mot-de-passe-oublie`, `/reinitialiser-mot-de-passe`, `/connexion/mfa` et `/mfa/configuration`, sélection/bascule `/connexion/etablissement`, espace `/espace`, sessions/appareils `/compte/sessions` et dialogue de step-up, purge des caches locaux, états et relais BFF `POST /api/invitations/accept`, `POST /api/auth/login`, `POST /api/auth/verify-email`, `POST /api/auth/resend-verification`, `POST /api/auth/request-password-reset`, `POST /api/auth/reset-password`, `POST /api/auth/select-tenant`, `POST /api/auth/refresh`, `GET /api/auth/session`, `POST /api/auth/logout`, `GET /api/auth/sessions`, `POST /api/auth/sessions/revoke`, `POST /api/auth/sessions/revoke-others`, `GET /api/auth/mfa`, `POST /api/auth/mfa/enroll`, `POST /api/auth/mfa/confirm`, `POST /api/auth/mfa/verify`, `POST /api/auth/step-up`, `GET /api/roles`, `GET/POST /api/roles/custom`, `GET/PUT/DELETE /api/roles/custom/{id}`, `POST /api/roles/custom/{id}/activate` et `/deactivate`, `GET /api/permissions`, écrans `/roles`, `/roles/personnalises`, `/roles/personnalises/nouveau` et `/roles/personnalises/{id}`) ; `npm run build` (Next.js) |
| `e2e` | `ubuntu-latest` | PostgreSQL 17 éphémère ; compile `api`, `migrate` et `seed-demo` ; construit le site ; `scripts/e2e/pile.sh` crée une base neuve, la migre, charge l'école de démonstration, lance l'API et le serveur de production du site, puis `npx playwright test` : connexion, périmètre d'un parent et d'un enseignant, appel, notes, encaissement, accessibilité de toutes les pages (axe, WCAG 2.1 AA, clair et sombre), poids des pages et absence de débordement à 360 et 412 px. Les traces des échecs sont conservées 7 jours |
| `navigateurs` | `ubuntu-latest` | Après `e2e`, dont il reprend l'API et le site construits : les écrans de quatre rôles, un appel complet, un reçu PDF, la recherche et l'apparence, dans Firefox, Safari (WebKit) et sur iPhone (`tests/e2e/90-navigateurs.spec.ts`). Pour Safari, `pile.sh` sert aussi le site en HTTPS avec un certificat jetable : il refuse un cookie `Secure` sur `http://localhost` |
| `android` | `ubuntu-latest` | JDK 21 Temurin + SDK `platforms;android-37.1`, `build-tools;36.0.0` ; `./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug` ; puis `:app:assembleRelease`, réduite par R8 et non signée |
| `ios` | `macos-15` | `xcodegen generate` ; préparation du simulateur (redémarrage du service `CoreSimulator` et création d'un simulateur `iPhone 16` s'il n'apparaît pas dans `xcrun simctl list devices available`) ; `xcodebuild -project SaasEtablissement.xcodeproj -scheme SaasEtablissement -destination 'platform=iOS Simulator,name=iPhone 16' CODE_SIGNING_ALLOWED=NO build test` ; puis la version Release pour un vrai iPhone, non signée |
| `secrets` | `ubuntu-latest` | Gitleaks (`gitleaks/gitleaks-action@v3.0.0`) sur l'historique Git complet (`fetch-depth: 0`) avec `.gitleaks.toml` ; échoue si un secret est détecté |
| `dependencies` | `ubuntu-latest` | `cargo audit` (RustSec) dans `backend/` ; `npm audit --audit-level=high --package-lock-only` dans `web/` |
| `images (api)`, `images (worker)`, `images (web)` | `ubuntu-latest` | `docker build` de l'image cible ; vérification utilisateur non root (`Config.User` et `id -u` ≠ 0) ; scan Trivy (`CRITICAL,HIGH`, `ignore-unfixed`, `os,library`, bloquant) |
| `backup-restore` | `ubuntu-latest` | Services éphémères `postgres:17-alpine` et `bitnamilegacy/minio` ; compilation de `migrate` et `seed-demo`, puis `scripts/db/essai-restauration.sh` : toutes les migrations, deux écoles remplies, sauvegarde chiffrée, refus d'une sauvegarde altérée, restauration dans une base neuve, comparaison de tout le contenu, de la structure et des droits, cloisonnement vérifié avec `app_rw`, durées dans le résumé de l'exécution ; sauvegarde/restauration du stockage objet avec manifeste et comparaison des SHA-256 (`backup-storage.sh`, `restore-storage.sh`) ; alerte SNS simulée (`notify-failure.sh`) |

Notes :

- Les tests d'intégration backend
  (`backend/crates/worker/tests/migrations_integration.rs`,
  `backend/crates/tenant-db/tests/tenant_isolation_integration.rs`,
  `backend/crates/tenant-db/tests/intra_tenant_keys_integration.rs` et
  `backend/crates/tenant-db/tests/cross_tenant_isolation.rs`, complété par
  `backend/crates/socle/src/isolation_tests.rs`, `backend/crates/socle/src/iam_tests.rs`,
  `backend/crates/socle/src/auth_tests.rs`,
  `backend/crates/socle/src/email_verification_tests.rs`,
  `backend/crates/socle/src/auth_session_tests.rs`,
  `backend/crates/socle/src/auth_refresh_tests.rs`,
  `backend/crates/socle/src/auth_sessions_tests.rs`,
  `backend/crates/socle/src/password_reset_tests.rs`,
  `backend/crates/socle/src/mfa_tests.rs`,
  `backend/crates/socle/src/roles_tests.rs` et
  `backend/crates/socle/src/roles_personnalises_tests.rs` compilés en test) sont
  marqués `#[ignore]` pour que `cargo test --workspace` reste exécutable sans
  base locale ; la CI les joue grâce à `--include-ignored` avec `DATABASE_URL`
  pointant vers le service PostgreSQL éphémère. Ils vérifient que les
  migrations créent `tenants`, `users`, `tenant_memberships`,
  `tenant_invitations`, `audit_events`, `login_throttles`,
  `email_verifications`, `password_reset_tokens`, `sessions` (avec
  `ip_address`/`user_agent`), `session_refresh_history`,
  `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes`,
  `mfa_challenges`, `permissions`, `system_roles`, `system_role_permissions`,
  `saas_roles`, `saas_role_permissions`, `custom_roles`,
  `custom_role_permissions` et `custom_role_scopes`, restent
  idempotentes, couvrent toutes
  les tables métier par RLS forcée (`verifier_couverture_rls`) et par des
  clés/relations composites incluant le tenant (`verifier_cles_intra_tenant` :
  un nouveau module sans RLS ou une relation métier omettant le tenant fait
  échouer la CI), que les fonctions d'accès plateforme `iam_*` sont
  `SECURITY DEFINER` réservées à `app_rw` (trente-deux fonctions, aucun privilège
  direct sur `login_throttles`, `email_verifications`, `password_reset_tokens`,
  `sessions`, `session_refresh_history`, `global_role_assignments`,
  `mfa_credentials`, `mfa_recovery_codes`, `mfa_challenges`, `permissions`,
  `system_roles`, `system_role_permissions`, `saas_roles` ni
  `saas_role_permissions` — `verifier_fonctions_iam`), que le catalogue RBAC
  est en lecture seule (106 permissions, 12 rôles système de tenant, 2 rôles
  SaaS séparés déclarativement, `app_rw` sans privilège direct, endpoints en
  session `Bearer` sans exposition de `saas.*` ni de rôle SaaS), que les rôles
  personnalisés ne combinent que des permissions de tenant (refus `422` et
  contraintes déclaratives, audit des créations/modifications/bascules/
  suppressions, suppression d'un rôle utilisé contrôlée par `?confirmer=<code>`,
  isolation inter-tenant), que `TenantDb` isole
  les requêtes par tenant avec
  un contexte strictement transactionnel, que les clés étrangères composites
  rejettent les références inter-tenant (`23503`), que le parcours
  d'invitation/activation respecte la politique de mot de passe, l'unicité des
  appartenances actives, la non-énumération et l'audit append-only, que la
  connexion vérifie le mot de passe (hachage factice pour les adresses
  inconnues), refuse comptes désactivés et établissements suspendus, applique
  la limitation progressive (`429` + `Retry-After`) et audite succès et échecs,
  que la vérification d'e-mail émet un jeton haché à usage unique (24 h),
  l'invalide au renvoi suivant, répond de façon générique au renvoi et audite
  émission et vérification, et que les sessions émettent jetons d'accès et
  ticket de sélection, re-vérifient l'appartenance côté serveur (refus `403`
  d'un tenant non autorisé, ancienne session révoquée à la bascule, `logout`
  révoquant la session, audit `iam.session_created`/`iam.session_revoked`/
  `iam.tenant_switch_refused`), et que le rafraîchissement fait tourner le
  jeton de rafraîchissement (ancien hash archivé dans `session_refresh_history`,
  famille révoquée et audit `iam.session_revoked` `reason: "refresh_token_reuse"`
  à la réutilisation d'un ancien jeton, refus immédiat d'une session révoquée
  ou d'un compte désactivé), et que la liste des sessions ne montre que celles
  de l'utilisateur authentifié (appareil, agent, IP, drapeau de session
  courante), que la révocation ciblée ou de toutes les autres sessions prend
  effet immédiatement et est auditée (`reason: "user_revoked"` /
  `"user_revoked_others"`, `via: "account_sessions"`), les entêtes d'appareil
  étant bornés et les valeurs invalides ignorées, et que la réinitialisation de
  mot de passe émet un jeton haché à usage unique (60 min), répond de façon
  générique à la demande (sans énumération), invalide le jeton précédent au
  renvoi suivant, révoque toutes les sessions de l'utilisateur
  (`revoked_reason: "password_reset"`) et audite demande, réinitialisation et
  révocations par établissement, et que le MFA TOTP enrôle (secret chiffré
  AES-256-GCM au repos, `otpauth://` et clé manuelle, codes de secours hachés
  affichés une seule fois), vérifie code TOTP ou code de secours à la connexion
  avec défi à usage unique et anti-rejeu, impose l'enrôlement aux rôles
  sensibles sans MFA, limite les tentatives MFA et audite enrôlement,
  vérification et step-up — les endpoints MFA répondant `503 MFA_UNAVAILABLE`
  sans `AUTH_MFA_ENCRYPTION_KEY`
  (voir [`docs/runbooks/iam-auth.md`](iam-auth.md)), et que le journal d'audit
  complet (US-18-01) trace acteur, ressource, avant/après, horodatage, IP,
  appareil et `request_id`, masque secrets/e-mails/téléphones/jetons en base,
  expose les cinq index et refuse `UPDATE`/`DELETE`/`TRUNCATE` (`42501`) même
  pour le rôle propriétaire. Le garde-fou d'audit (US-18-02) vérifie dans
  `audit_matrice::tests` que toute action `iam.*`/`tenant.*`/`audit.*` écrite
  dans le code est déclarée dans `ACTIONS_AUDIT`, couverte par un test
  existant et référencée dans
  [`docs/security/matrice-audit-actions-sensibles.md`](../security/matrice-audit-actions-sensibles.md)
  (et que `journal_audit::ecrire_evenement` refuse une action non répertoriée
  à l'exécution). La suite d'isolation croisée (US-04-03)
  vérifie les vecteurs `identifiant`, `path`, `payload`, `cache`, `stockage`,
  `job`, `contexte_db` et `role_db` (0 ligne ou `404`/`403`/`401` sans données),
  le garde-fou `verifier_modules_isoles` impose que toute table métier soit
  déclarée dans `tenant_db::isolation::MODULES_EXPOSES`, et le rapport d'exécution
  est publié dans l'artefact `isolation-report`. Détails :
  [`docs/runbooks/multi-tenant-rls.md`](multi-tenant-rls.md),
  [`docs/runbooks/isolation-tests.md`](isolation-tests.md) et
  [`docs/security/isolation-coverage.md`](../security/isolation-coverage.md).
  Les garde-fous réseau (US-04-05) sont vérifiés hors ligne dans
  `backend/crates/socle/src/garde_fous_tests.rs` (en-têtes de sécurité, `429` +
  `Retry-After`, dimensions IP/utilisateur/tenant, `413`, `504`, échec ouvert,
  métriques) et contre le Redis 7 éphémère du job `backend` via
  `tenant-db/tests/rate_limit_integration.rs` et le test `#[ignore]`
  `le_limiteur_redis_applique_le_quota_et_emet_429_avec_retry_after` — voir
  [`docs/runbooks/garde-fous-reseau.md`](garde-fous-reseau.md).
- Android exécute un test unitaire de base des tokens du thème
  (`mobile/android/app/src/test/java/rdc/saasetablissement/app/ui/theme/ThemeTokensTest.kt`).
- iOS exécute `DesignTokensTests` sur simulateur, sans signature de code.
- Les caches sont gérés par `Swatinem/rust-cache`, `actions/setup-node`
  (cache npm), `gradle/actions/setup-gradle` et XcodeGen installé via Homebrew.
- Le job `secrets` n'a que `contents: read` et `pull-requests: read` ;
  commentaires de PR et upload d'artefacts Gitleaks désactivés. La configuration
  `.gitleaks.toml` n'autorise que le modèle `.env.example`. En cas de détection,
  révoquer/faire tourner le secret **avant** toute réécriture d'historique —
  procédure complète dans
  [`docs/runbooks/secrets-supply-chain.md`](secrets-supply-chain.md).
- `cargo-audit` est installé par `taiki-e/install-action@v2` (binaire
  précompilé, pas d'action Node 20 obsolète). Les versions des dépendances sont
  verrouillées (`Cargo.lock`, `package-lock.json`, wrapper Gradle avec somme
  SHA-256) et Dependabot (`.github/dependabot.yml`) ouvre des PR hebdomadaires
  pour `cargo`, `npm`, `gradle`, `github-actions` et `docker`.
- Détails des contrôles images (Dockerfiles non root UID/GID 10001, Trivy) :
  voir [`docs/runbooks/secrets-supply-chain.md`](secrets-supply-chain.md).
- Le job `backup-restore` utilise des identifiants éphémères (PostgreSQL, MinIO)
  définis dans le workflow et une clé de chiffrement tirée au sort à chaque essai.
  Les scripts testés sont
  documentés dans [`docs/runbooks/backup-restore.md`](backup-restore.md).

## 3. Blocage des PR (vérifications obligatoires)

Le workflow fournit les statuts requis `backend`, `web`, `android`, `ios`,
`secrets`, `dependencies`, `images (api)`, `images (worker)`, `images (web)` et
`backup-restore`.
Pour **bloquer la fusion** d'une PR si l'un échoue, la protection de la branche
`main` doit être activée dans les paramètres GitHub du dépôt (un fichier du
dépôt ne peut pas imposer cette règle à lui seul) :

1. **Settings → Branches → Add branch protection rule** (ou Ruleset) sur `main`.
2. Cocher **Require status checks to pass before merging**, puis sélectionner
   `backend`, `web`, `android`, `ios`, `secrets`, `dependencies`,
   `images (api)`, `images (worker)`, `images (web)` et `backup-restore` (les
   noms apparaissent après la première exécution du workflow sur GitHub).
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
    "contexts": ["backend", "web", "android", "ios", "secrets", "dependencies", "images (api)", "images (worker)", "images (web)", "backup-restore"]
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
> **État au 2026-12-19** : le workflow est livré, la première exécution sur
> GitHub Actions a été corrigée et les vérifications passent (voir story
> EN-01-02). L'activation de la protection de branche avait été refusée par
> l'API GitHub (`403`) le 2026-12-18 car le dépôt
> `MapendoRomeo/saas-etablissement-rdc` était **privé sur un plan GitHub
> gratuit** — la protection de branche exige un dépôt public ou un plan
> GitHub Pro/Team. Le 2026-12-19, le quota mensuel de minutes Actions du dépôt
> privé (2 000 min, job `ios` macOS décompté ×10) étant épuisé — jobs refusés
> avant démarrage —, le dépôt a été passé **public** : les runners standard
> redeviennent gratuits, la commande ci-dessus (mêmes dix statuts requis,
> `strict`, `enforce_admins`) a été appliquée avec succès et la protection de
> la branche `main` est active.

## 4. Reproduction locale

```bash
# Backend (sans base : unitaires seuls ; avec Docker lancé : --include-ignored)
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
# avec PostgreSQL local (docker compose up -d, .env chargé ou DATABASE_URL exporté) :
# (le test d'intégration tenant-db provisionne le mot de passe de test de app_rw)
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
cd ../mobile/ios
xcodegen generate
xcodebuild -project SaasEtablissement.xcodeproj -scheme SaasEtablissement \
  -destination 'platform=iOS Simulator,name=iPhone 16' \
  CODE_SIGNING_ALLOWED=NO build test

# Sécurité et chaîne d'approvisionnement (EN-01-05)
gitleaks detect --source . --config .gitleaks.toml --redact -v   # binaire Gitleaks v8.30.1+
(cd backend && cargo audit)
(cd web && npm audit --audit-level=high --package-lock-only)
# Images (démon Docker requis) : voir docs/runbooks/secrets-supply-chain.md § 5

# Sauvegarde/restauration (EN-01-06, Docker lancé : PostgreSQL 5433 + MinIO 9000)
for script in scripts/backup/*.sh scripts/db/*.sh scripts/charge/*.sh; do bash -n "$script"; done
(cd backend && cargo build -p worker) && bash scripts/db/essai-restauration.sh
# Exercice complet : voir docs/runbooks/backup-restore.md § 5 et § 11
```

## 5. Limites connues

- Le workflow a été exécuté sur GitHub Actions (PR #1, PR #2 et PR #3) : les
  jobs `backend`, `web`, `android`, `ios` et — depuis la PR #3 — `secrets`,
  `dependencies`, `images (api)`, `images (worker)` et `images (web)` sont
  verts ; le job `ios` n'est pas vérifiable sur le poste Windows actuel. Le job
  `backup-restore` (EN-01-06) est validé par la CI de la PR correspondante.
- Les tests d'intégration PostgreSQL (migrations et RLS/`TenantDb`) ont été
  exécutés en CI le 2026-12-18 ; ils n'ont pas été joués localement (démon
  Docker arrêté). Pour les jouer localement : `docker compose up -d`, charger
  `.env` puis lancer la commande `--include-ignored` ci-dessus.
- Non couverts à ce stade (stories ultérieures) : Redis dans les tests
  applicatifs, OpenAPI, SBOM et signature d'images
  (Sigstore/Cosign), audit automatisé des dépendances Android ; le déploiement
  staging est décrit dans [`docs/runbooks/deploy-staging.md`](deploy-staging.md),
  la chaîne secrets/images dans
  [`docs/runbooks/secrets-supply-chain.md`](secrets-supply-chain.md), la
  sauvegarde/restauration dans
  [`docs/runbooks/backup-restore.md`](backup-restore.md), l'isolation
  multi-tenant dans
  [`docs/runbooks/multi-tenant-rls.md`](multi-tenant-rls.md) et la suite
  d'isolation croisée dans
  [`docs/runbooks/isolation-tests.md`](isolation-tests.md). Les vecteurs
  `cache`, `stockage` et `job` valident les primitives `tenant_db::scope` via
  des doubles en mémoire (Redis, S3 et file de jobs non encore branchés).
- La protection de branche est un réglage GitHub hors dépôt : activée le
  2026-12-19 sur `main` (dix statuts requis, voir § 3) après le passage du
  dépôt en public ; elle reste à reconfigurer si la visibilité ou le plan du
  dépôt change.
