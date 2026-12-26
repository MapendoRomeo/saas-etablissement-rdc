# Runbook — Secrets, images sécurisées et chaîne d'approvisionnement

> Story : **EN-01-05** — Secrets externalisés et images sécurisées (sprint S1,
> architecture § 13.1, § 13.2, § 16.2, § 16.3).
> Aucun secret réel ne doit être présent dans le dépôt, les logs, les images ou
> les sorties CI. Dernière vérification locale : 2026-12-18.

## 1. Principes

| Règle | Mise en œuvre |
|---|---|
| Aucun secret dans le dépôt | `.env*` ignoré sauf `.env.example` (valeurs factices) ; Gitleaks en CI sur l'historique complet + configuration `.gitleaks.toml` |
| Secrets d'exécution gérés par l'environnement | AWS Secrets Manager injecté par les task definitions ECS (`secrets`, `valueFrom`) ; vérification bloquante `validate-secrets` dans le déploiement staging |
| Accès CI sans clé longue durée | GitHub Actions → AWS par OIDC (`STAGING_AWS_ROLE_ARN`) ; le seul secret GitHub est cet ARN de rôle |
| Aucun secret dans les logs | Logs JSON API et worker limités à des champs blancs (identifiants de corrélation, méthode, route, statut, durée) ; testé (`les_logs_json_excluent_secrets_et_pii`) ; `seed-demo` écrit le mot de passe dans un fichier local ignoré, jamais sur stdout |
| Images non root | Dockerfiles backend (`api`, `worker`) et web (`runner`) : UID/GID `10001:10001` ; vérifié en CI (configuration + `id -u` effectif) |
| Vulnérabilités des images | Build des trois images et scan Trivy (`CRITICAL,HIGH`, correctifs disponibles) en CI, bloquant |
| Dépendances verrouillées | `Cargo.lock` (build Docker `--locked`), `package-lock.json` (`npm ci`), Gradle wrapper avec `distributionSha256Sum` |
| Dépendances auditées | `cargo audit` (RustSec) et `npm audit --audit-level=high` en CI ; mises à jour Dependabot hebdomadaires (`.github/dependabot.yml`) |

## 2. Secrets par environnement

### 2.1 Développement local

- Copier `.env.example` vers `.env` (ignoré par Git) ; les valeurs
  (`saas_dev_password`, `saas_minio_dev_password`, etc.) sont **dédiées au poste
  local** et ne doivent jamais être réutilisées ailleurs.
- Le mot de passe du compte de démonstration créé par `seed-demo` est généré
  aléatoirement (ou fourni par `DEMO_ADMIN_PASSWORD`) puis écrit une seule fois
  dans `.demo-admin-password` (ou `DEMO_ADMIN_PASSWORD_FILE`), fichier ignoré
  par Git. Il n'est jamais affiché dans les journaux.
- Le rôle applicatif local `app_rw` (sans `BYPASSRLS`) est créé par
  `scripts/db/init-app-role.sql` ; l'API et le worker se connectent via
  `APP_DATABASE_URL` (mot de passe de développement local uniquement) — voir
  [`multi-tenant-rls.md`](multi-tenant-rls.md) § 2.1.

### 2.2 Intégration continue

- Le service PostgreSQL de CI utilise un identifiant **éphémère** propre au
  runner (`ci_postgres_password`) ; il ne donne accès à aucune ressource
  persistante.
- Aucun autre secret d'exécution n'est nécessaire en CI ; le jeton GitHub est
  fourni automatiquement et les permissions du workflow sont limitées
  (`contents: read`).

### 2.3 Staging et production (AWS)

Les secrets d'exécution sont stockés dans **AWS Secrets Manager** dans le compte
et la région `af-south-1` de l'environnement, puis injectés dans les conteneurs
par les task definitions ECS (bloc `secrets`). Ils ne transitent ni par GitHub
ni par les variables d'environnement des workflows.

| Variable injectée | Type | Contenu | Priorité |
|---|---|---|---|
| `APP_DATABASE_URL` | secret (`secret`) | Chaîne de connexion RDS PostgreSQL avec le rôle applicatif `app_rw` (sans `SUPERUSER`/`BYPASSRLS`, non propriétaire — US-04-01) | **Obligatoire** pour `api` et `worker` |
| `DATABASE_URL` | secret (`secret`) | Chaîne de connexion RDS PostgreSQL avec le rôle propriétaire (migrations, seed) | **Obligatoire** pour `operations` (`migrate`, `compte-plateforme`) ; **refusée** dans `api`, `web` et `worker` |
| `REDIS_URL` | en clair | Adresse d'ElastiCache dans le réseau privé. Elle ne contient aucun mot de passe : ElastiCache n'en propose pas sans TLS, que le client de l'API ne parle pas ([`infrastructure.md`](infrastructure.md) § 4) | Recommandé |
| `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | secret (`secret`) | Clé d'un compte IAM limité à un compartiment, dans `saas/<environnement>/s3`. L'application signe elle-même ses adresses et ne sait pas utiliser le jeton d'un rôle de tâche ; à changer chaque année | **Obligatoire** pour `api` et `worker` |
| `AUTH_JWT_SECRET` | secret (`secret`) | Secret HS256 de signature des jetons d'accès et tickets de sélection (US-02-04), **≥ 32 caractères aléatoires** ; **obligatoire** au démarrage de l'API (l'API refuse de démarrer s'il manque ou est trop court). Jamais dans le dépôt ni dans les journaux ; la valeur d'`.env.example` est factice et réservée au développement local. Rotation : mettre à jour le secret puis redéployer (les jetons émis avant rotation deviennent invalides — reconnexion) | **Obligatoire** pour `api` |
| `AUTH_MFA_ENCRYPTION_KEY` | secret (`secret`) | Clé de chiffrement AES-256-GCM des secrets TOTP au repos (US-02-08), **≥ 32 caractères aléatoires** ; dérivée en clé 32 octets par SHA-256 à domaine séparé (`saas-etablissement:mfa-encryption:v1:`). **Facultative** : absente ou vide, les endpoints MFA répondent `503 MFA_UNAVAILABLE` et la connexion d'un rôle sensible sans MFA ne peut pas se terminer ; à fournir en staging/production (Secrets Manager / OIDC), jamais dans le dépôt (la valeur d'`.env.example` est factice, développement local uniquement) ni dans les journaux. **Rotation non outillée** : changer la clé rendrait les secrets TOTP existants illisibles — prévoir une migration/re-enrôlement avant rotation | Recommandée (requise pour le MFA) pour `api` |
| `FCM_CREDENTIALS` | secret (`secret`) | Contenu du fichier JSON du compte de service Firebase, dans `saas/<environnement>/fcm-credentials`. Va avec `FCM_PROJECT_ID`, écrit en clair dans `api` et `worker` | Facultative, `worker` **seulement** |
| `APNS_PRIVATE_KEY` | secret (`secret`) | Contenu du fichier `.p8` d'Apple, dans `saas/<environnement>/apns-private-key`. Va avec `APNS_TOPIC`, écrit en clair dans `api` et `worker`, et avec `APNS_TEAM_ID` et `APNS_KEY_ID`, en clair dans `worker` | Facultative, `worker` **seulement** |
| `SMTP_USERNAME`, `SMTP_PASSWORD` | secret (`secret`) | Compte d'envoi des e-mails, dans `saas/<environnement>/smtp`. `SMTP_HOST`, `SMTP_PORT`, `SMTP_FROM`, `SMTP_TLS` et `WEB_PUBLIC_URL` sont en clair | Facultatif au démarrage ; sans lui, aucune invitation ni aucun mot de passe oublié ne part |

Exemple de task definition (extrait) :

```json
{
  "name": "api",
  "image": "<compte>.dkr.ecr.af-south-1.amazonaws.com/saas-staging/api:sha-<commit>",
  "environment": [
    { "name": "APP_ENVIRONMENT", "value": "staging" },
    { "name": "API_BIND_ADDR", "value": "0.0.0.0:8080" },
    { "name": "S3_REGION", "value": "af-south-1" },
    { "name": "S3_BUCKET", "value": "saas-staging" },
    { "name": "REDIS_URL", "value": "redis://<adresse interne>:6379" }
  ],
  "secrets": [
    {
      "name": "APP_DATABASE_URL",
      "valueFrom": "arn:aws:secretsmanager:af-south-1:<compte>:secret:saas/staging/app-database-url-<suffixe>"
    },
    {
      "name": "AUTH_JWT_SECRET",
      "valueFrom": "arn:aws:secretsmanager:af-south-1:<compte>:secret:saas/staging/auth-jwt-secret-<suffixe>"
    },
    {
      "name": "AUTH_MFA_ENCRYPTION_KEY",
      "valueFrom": "arn:aws:secretsmanager:af-south-1:<compte>:secret:saas/staging/auth-mfa-encryption-key-<suffixe>"
    }
  ]
}
```

Les services permanents ne reçoivent que `APP_DATABASE_URL` (rôle `app_rw`, vérifié au
démarrage de l'API et du worker). `DATABASE_URL`, le compte propriétaire, voit toutes les
écoles : seules deux tâches lancées à la demande l'ont, `operations`
(`/usr/local/bin/migrate` et `/usr/local/bin/compte-plateforme`) et `role-app`, qui règle
le mot de passe de `app_rw` ([`infrastructure.md`](infrastructure.md) § 3.4). Le
provisionnement de ce mot de passe et sa rotation sont décrits dans
[`multi-tenant-rls.md`](multi-tenant-rls.md) § 2.1.

- **Notifications des téléphones** : un groupe de réglages incomplet, ou un secret vide,
  empêche le worker de démarrer. Remplir le secret d'abord
  ([`infrastructure.md`](infrastructure.md) § 3.4) ; obtenir et changer les clés :
  [`notifications-push.md`](notifications-push.md) § 2, 3 et 7.
- Le rôle d'exécution ECS (`executionRoleArn`) doit disposer de
  `secretsmanager:GetSecretValue` sur les ARN de secrets utilisés (et
  `kms:Decrypt` si chiffrés par une clé KMS gérée par le client), limité à
  l'environnement concerné.
- Les IAM staging/production sont séparés (architecture § 16.5) : un rôle de
  tâche staging ne peut pas lire les secrets de production.
- **Rotation** : mettre à jour la valeur dans Secrets Manager (rotation
  automatique pour RDS/ElastiCache lorsque possible), puis redémarrer le service
  ECS (`force-new-deployment` ou nouveau déploiement) pour charger la nouvelle
  valeur. Toute fuite suspectée impose une rotation immédiate avant analyse.

### 2.4 Contrôle bloquant au déploiement (`validate-secrets`)

Le workflow `.github/workflows/deploy-staging.yml` exécute le job
`validate-secrets` avant `migrate` et `deploy`. Il lit les task definitions de
référence (`STAGING_API_TASK_DEFINITION`, `STAGING_WEB_TASK_DEFINITION`,
`STAGING_WORKER_TASK_DEFINITION`, `STAGING_OPERATIONS_TASK_DEFINITION`) et
**échoue** si :

- `api` ou `worker` ne reçoit pas `APP_DATABASE_URL` via un `valueFrom` désignant
  AWS Secrets Manager (`secretsmanager`), ou ;
- `operations` ne reçoit pas `DATABASE_URL` de la même façon, ou ;
- `api`, `web` ou `worker` reçoit `DATABASE_URL`, ou ;
- un conteneur définit en clair une variable d'environnement dont le nom
  évoque un secret (`secret`, `password`, `token`, `database_url`, `api_key`,
  `private_key`, `credential`).

Ainsi, une task definition mal configurée ne peut pas être déployée.

## 3. Logs sans secrets

- **API** : middleware `observability::observe` (logs JSON, champs liste
  blanche) ; aucune journalisation des en-têtes (`Authorization`, cookies), du
  corps, de la query string, de l'URL brute ni des PII.
- **Worker** : logs JSON `tracing-subscriber` ; aucun identifiant de connexion
  ni secret n'est journalisé.
- **Seed de démonstration** : le mot de passe généré est écrit dans
  `.demo-admin-password` (mode restreint `0600` sous Unix), jamais sur stdout.
- **Tests** : `backend/crates/api/src/main.rs` —
  `les_logs_json_excluent_secrets_et_pii` envoie un en-tête `Authorization`, une
  query string avec token/e-mail et un corps avec mot de passe, puis vérifie que
  l'événement JSON ne contient que les champs autorisés et aucune de ces valeurs.

## 4. Détection de secrets (Gitleaks)

- CI : job `secrets` (`gitleaks/gitleaks-action@v3.0.0`, historique Git complet,
  `fetch-depth: 0`). Configuration `.gitleaks.toml` : règles par défaut +
  autorisation du seul modèle `.env.example` (valeurs de développement
  factices). Commentaires de PR et upload d'artefacts désactivés pour rester en
  lecture seule.
- Local (binaire Gitleaks v8.30.1+) :

```bash
gitleaks detect --source . --config .gitleaks.toml --redact -v
```

- **En cas de détection** : considérer le secret comme compromis et le
  **révoquer/faire tourner immédiatement** avant toute réécriture d'historique ;
  nettoyer l'historique et la valeur concernée, puis vérifier à nouveau le job
  `secrets`.

## 5. Images non root et scan de vulnérabilités

- `backend/Dockerfile` : étapes finales `api` et `worker` sous
  `USER 10001:10001` (`appuser`/`appgroup`) ; `web/Dockerfile` : étape `runner`
  sous `USER 10001:10001` (`appuser`/`appgroup`).
- Durcissement au build : `apt-get upgrade` (Debian) et `apk upgrade` (Alpine)
  appliquent les correctifs de sécurité publiés après l'image de base ; l'étape
  `runner` web supprime `npm`, `corepack` et `yarn` (inutiles au serveur
  Next.js standalone et porteurs de dépendances tierces vulnérables).
- CI, job `images` (matrice `api`, `worker`, `web`) :
  1. `docker build` de la cible correspondante ;
  2. vérification de l'utilisateur : `Config.User` renseigné et différent de
     `root`/`0`, puis `id -u` exécuté dans l'image ≠ 0 ;
  3. scan **Trivy** (`aquasecurity/trivy-action@v0.36.0`) : vulnérabilités
     `CRITICAL` et `HIGH` corrigeables (`ignore-unfixed: true`), type
     `os,library`, **bloquant** (`exit-code: 1`).
- Reproduction locale (Docker démarré) :

```bash
docker build -f backend/Dockerfile --target api -t local/api . # contexte : backend/
docker image inspect --format '{{.Config.User}}' local/api
docker run --rm --entrypoint sh local/api -c 'id -u'
trivy image --severity CRITICAL,HIGH --ignore-unfixed --exit-code 1 local/api
```

## 6. Dépendances verrouillées et auditées

| Écosystème | Verrouillage | Audit CI | Veille |
|---|---|---|---|
| Rust (`backend/`) | `Cargo.lock` versionné ; build Docker `cargo build --locked` | job `dependencies` : `cargo audit` (RustSec) | Dependabot `cargo` hebdomadaire |
| Web (`web/`) | `package-lock.json` versionné ; `npm ci` | job `dependencies` : `npm audit --audit-level=high --package-lock-only` | Dependabot `npm` hebdomadaire |
| Android (`mobile/android/`) | Wrapper Gradle avec `distributionSha256Sum` ; versions centralisées dans le catalogue Gradle | Pas encore d'outil d'audit Android en CI | Dependabot `gradle` hebdomadaire |
| iOS (`mobile/ios/`) | Aucune dépendance tierce à ce stade (SwiftUI/Foundation) | — | Dependabot `github-actions`/écosystèmes suivis |
| Actions GitHub | Versions majeures épinglées ; Dependabot `github-actions` | Suivi des alertes GitHub | Mise à jour hebdomadaire via PR |
| Images Docker | Bases `rust:1.100-bookworm`, `debian:bookworm-slim`, `node:24-alpine` | Scan Trivy `images` | Dependabot `docker` hebdomadaire |

Reproduction locale :

```bash
cd backend && cargo audit
cd ../web && npm audit --audit-level=high --package-lock-only
```

Les alertes Dependabot et la mise à jour automatique nécessitent que
l'onglet *Security → Dependabot* du dépôt GitHub soit activé (réglage hors
dépôt, gratuit pour les dépôts privés).

## 7. Vérifications locales (2026-12-18)

- Gitleaks 8.30.1 : `detect` sur l'historique Git (11 commits) et avec
  `.gitleaks.toml` → aucun secret détecté.
- `seed-demo` : test unitaire d'écriture du fichier de mot de passe (1 test) ;
  aucun affichage du mot de passe.
- Logs JSON API : test `les_logs_json_excluent_secrets_et_pii` vert.
- Dépendances : `cargo audit` (RustSec, 1662 avis chargés, 212 crates
  analysées) et `npm audit --audit-level=high` exécutés localement ;
  0 vulnérabilité signalée.
- Images Docker : **non construites localement** (démon Docker arrêté) ; build,
  vérification non root et scan Trivy sont exécutés par le job CI `images`.

## 8. Limites connues

- SBOM et signature d'images (Sigstore/Cosign) de l'architecture § 16.3 ne sont
  pas encore en place ; à ajouter avant la promotion production.
- Pas encore d'audit automatisé des dépendances Android en CI (Dependabot et
  vérification du wrapper Gradle fournis) ; à compléter avec la
  vérification de dépendances Gradle (`--write-verification-metadata`) lors de
  l'ajout des bibliothèques métier.
- La vérification `validate-secrets` et le scan d'images n'ont pas encore été
  exécutés contre l'infrastructure AWS staging (non provisionnée) ; le premier
  passe sur la PR de la story valide le job CI `images`.
- Les actions GitHub sont épinglées par version majeure et non par SHA de
  commit ; l'épinglage par SHA complet est recommandé avant l'ouverture du
  dépôt.
