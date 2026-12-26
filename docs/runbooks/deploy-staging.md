# Runbook — Déploiement staging et migrations

> Stories : **EN-01-03** — Déploiement staging et exécution des migrations,
> complété par **EN-01-05** (contrôle bloquant `validate-secrets`)
> (sprint S1, architecture § 16.3 à § 16.5).
> Workflow : [`.github/workflows/deploy-staging.yml`](../../.github/workflows/deploy-staging.yml).
> Dernière vérification locale : 2026-12-18.

## 1. Principes

- **Automatique après fusion** : le workflow se déclenche à la fin du workflow
  `CI` sur `main` (`workflow_run`, `types: [completed]`), uniquement si la CI
  est **verte**. Une PR ne déclenche jamais de déploiement.
- **Migrations avant l'application** : le job `migrate` exécute une tâche ECS
  Fargate dédiée (définition `operations`, image `worker`, commande surchargée
  `["/usr/local/bin/migrate"]`) avant que `deploy` ne mette à jour les services
  `api`, `web` et `worker`. Si la migration échoue, aucun service n'est mis à
  jour.
- **Sans destruction** : migrations SQLx forward-only, compatibles N-1
  (expand/contract, architecture § 16.4). Le rollback applicatif ne rejoue pas
  le schéma ; aucune donnée n'est supprimée.
- **Secrets hors dépôt** : accès AWS par OIDC (rôle éphémère, aucune clé
  longue durée) ; secrets d'exécution fournis aux tâches par AWS Secrets
  Manager ; identifiants de `.env` réservés au développement local.
- **Déclenchement manuel** : `Actions → Deploy staging → Run workflow` permet
  de redéployer `main` (`deploy`) ou de revenir en arrière (`rollback`).

## 2. Jobs du workflow

| Job | Rôle |
|---|---|
| `images (api, worker, web)` | Construit et pousse les images vers ECR (`sha-<commit>`) avec `GIT_SHA` en argument de build. Cibles : `backend/Dockerfile` (`api`, `worker`) et `web/Dockerfile` (`runner`, Next.js standalone). |
| `validate-secrets` | Lit les task definitions de référence `api`, `web`, `worker` et `operations` (`aws ecs describe-task-definition`) et **échoue** si `api` ou `worker` ne reçoit pas `APP_DATABASE_URL` depuis AWS Secrets Manager (`valueFrom`), si `operations` n'en reçoit pas `DATABASE_URL`, si un service reçoit `DATABASE_URL` (US-04-01 : rôle applicatif `app_rw` sans `BYPASSRLS` pour les services, rôle propriétaire pour la seule tâche `operations`), ou si une variable d'environnement en clair évoque un secret (`secret`, `password`, `token`, `database_url`, `api_key`, `private_key`, `credential`). Détails : [`secrets-supply-chain.md`](secrets-supply-chain.md) § 2.4 et [`multi-tenant-rls.md`](multi-tenant-rls.md). |
| `migrate` (`needs: [images, validate-secrets]`) | Enregistre une nouvelle révision de la task definition `operations` avec l'image `worker` du commit, puis lance une tâche ECS ponctuelle exécutant `/usr/local/bin/migrate`. Échoue si le code de sortie est non nul ou si les secrets sont mal configurés. |
| `deploy` | Enregistre les nouvelles révisions `api`, `web` et `worker`, met à jour les trois services ECS, attend `services-stable`, puis exécute les smoke tests. |
| `rollback` | Sur déclenchement manuel uniquement : pour chaque service, sélectionne la révision active la plus récente différente de la révision courante, met à jour le service et vérifie la santé. |

### Smoke tests post-déploiement

- `GET ${STAGING_API_URL}/health/live` → `status == "ok"` ;
- `GET ${STAGING_API_URL}/version` → `git_sha` égal au commit déployé et
  `version` non vide ;
- `GET ${STAGING_WEB_URL}` → HTTP 200.

## 3. Version déployée identifiable

- **API** : `GET /version` renvoie
  `{ "version": "0.1.0", "git_sha": "<sha>", "environment": "staging" }`.
  - `version` : `APP_VERSION` (défaut : version Cargo) ;
  - `git_sha` : `GIT_SHA` d'exécution, repli sur le `GIT_SHA` embarqué à la
    compilation de l'image ;
  - `environment` : `APP_ENVIRONMENT` (défaut : `development` ; `staging` est
    positionné dans les task definitions staging via Secrets Manager/variables
    d'environnement).
- **Web** : le pied de page affiche `Version <version> · <sha court>`
  (`NEXT_PUBLIC_APP_VERSION`, `NEXT_PUBLIC_GIT_SHA`, injectés par les
  `build-args` du `web/Dockerfile`).
- Les images sont taguées `sha-<commit>` dans ECR ; la task definition active
  d'un service ECS désigne donc l'image et la version déployées.

## 4. Prérequis d'infrastructure (AWS staging)

> Ces éléments sont décrits en Terraform, sans avoir encore été créés. Création,
> variables à reporter et coût : [`infrastructure.md`](infrastructure.md).

L'infrastructure AWS staging **n'est pas provisionnée dans ce dépôt à ce jour**
(elle relève de l'IaC Terraform, architecture § 16.5) ; le workflow est
prêt à s'exécuter dès qu'elle existe. Éléments attendus dans le compte AWS
staging (`af-south-1`) :

- cluster ECS Fargate et services `api`, `web`, `worker` (task definitions
  de référence existantes, avec variables/secrets injectés depuis AWS Secrets
  Manager), et task definition `operations`, sans service, pour `migrate` ;
- dépôts ECR `saas-staging/api`, `saas-staging/worker`, `saas-staging/web` ;
- sous-réseaux privés et groupe de sécurité permettant aux tâches Fargate
  d'atteindre RDS PostgreSQL (et le serveur SMTP/S3 selon les services) ;
- rôle IAM assumable via OIDC GitHub (trust limité au dépôt et à la branche
  `main`) autorisant `ecr:*` sur les dépôts ci-dessus, `ecs:RegisterTaskDefinition`,
  `ecs:DescribeTaskDefinition`, `ecs:RunTask`, `ecs:DescribeTasks`,
  `ecs:UpdateService`, `ecs:DescribeServices`, `ecs:ListTaskDefinitions`,
  `iam:PassRole` vers les rôles de tâche/exécution ;
- base RDS PostgreSQL avec suivi `_sqlx_migrations` (les migrations sont déjà
  testées en CI par `backend/crates/worker/tests/migrations_integration.rs`) ;
  sauvegardes automatiques/PITR, coffre AWS Backup, compartiment de sauvegarde
  S3, topic SNS d'alerte et rôle IAM de sauvegarde : voir la checklist
  [`docs/runbooks/backup-restore.md`](backup-restore.md) § 4 et les variables
  GitHub complémentaires § 4.

## 5. Configuration de l'environnement GitHub `staging`

Créer l'environnement `staging` (Settings → Environments), restreindre ses
branches de déploiement à `main`, puis renseigner :

**Variables (`vars.*`)**

| Variable | Description |
|---|---|
| `STAGING_ECR_REGISTRY` | Registre ECR, ex. `<compte>.dkr.ecr.af-south-1.amazonaws.com` |
| `STAGING_ECS_CLUSTER` | Nom du cluster ECS staging |
| `STAGING_API_SERVICE`, `STAGING_WEB_SERVICE`, `STAGING_WORKER_SERVICE` | Noms des services ECS |
| `STAGING_API_TASK_DEFINITION`, `STAGING_WEB_TASK_DEFINITION`, `STAGING_WORKER_TASK_DEFINITION`, `STAGING_OPERATIONS_TASK_DEFINITION` | Familles des task definitions de référence |
| `STAGING_API_CONTAINER_NAME`, `STAGING_WEB_CONTAINER_NAME`, `STAGING_WORKER_CONTAINER_NAME`, `STAGING_OPERATIONS_CONTAINER_NAME` | Noms de conteneurs (défaut `api`, `web`, `worker`, `operations`) |
| `STAGING_PRIVATE_SUBNETS` | Sous-réseaux privés séparés par des virgules |
| `STAGING_ECS_SECURITY_GROUPS` | Groupes de sécurité séparés par des virgules |
| `STAGING_API_URL`, `STAGING_WEB_URL` | URLs publiques staging (smoke tests) |

**Secret (`secrets.*`)**

| Secret | Description |
|---|---|
| `STAGING_AWS_ROLE_ARN` | ARN du rôle IAM assumé par OIDC (aucune clé AWS longue durée) |

Aucun autre secret n'est stocké dans GitHub ni dans le dépôt :
`APP_DATABASE_URL` (rôle applicatif `app_rw`), `DATABASE_URL` (rôle
propriétaire, tâche `operations`), `REDIS_URL`, clés S3/SMTP, etc. sont fournis aux
conteneurs par AWS Secrets Manager au travers du bloc `secrets` des task
definitions. Le job `validate-secrets` refuse le déploiement si `api` ou `worker`
ne reçoit pas `APP_DATABASE_URL` depuis Secrets Manager, si `operations` n'en
reçoit pas `DATABASE_URL`, si un service reçoit `DATABASE_URL`, ou si une task
definition contient un secret en clair. Procédure détaillée, exemple de
task definition, rôles IAM et rotation :
[`docs/runbooks/secrets-supply-chain.md`](secrets-supply-chain.md) ; rôles
PostgreSQL et provisionnement du mot de passe `app_rw` :
[`docs/runbooks/multi-tenant-rls.md`](multi-tenant-rls.md) § 2.1.

### 5.1 Réglages des services

Tous sont facultatifs : sans eux, le service démarre et la fonction correspondante
reste indisponible, visiblement. Une valeur présente mais invalide empêche le
démarrage.

| Variable | `api` | `worker` | Effet |
|---|:---:|:---:|---|
| `SMTP_HOST`, `SMTP_FROM`, `SMTP_USERNAME`, `SMTP_PASSWORD` | oui | oui | Invitations et mot de passe (`api`), notifications (`worker`). Sans `SMTP_HOST`, aucun e-mail ne part |
| `SMTP_PORT`, `SMTP_TLS`, `SMTP_TIMEOUT_SECONDS` | oui | oui | `starttls` sur 587 par défaut ; `none` n'est accepté que vers `localhost` |
| `WEB_PUBLIC_URL` | oui | oui | Base des liens envoyés par e-mail |
| `S3_*` | oui | oui | Dépôt et téléchargement par URL signée, lecture par l'analyse |
| `CLAMAV_ADDR` | | oui | `hôte:port` de clamd. Sans lui, un document déposé reste « en attente d'analyse » |
| `DOCUMENTS_CONSERVATION_JOURS` | | oui | Jours entre la suppression d'un document et l'effacement de son fichier : 30 par défaut, de 30 à 3650. Ce qu'il en reste ensuite : [`infrastructure.md`](infrastructure.md) § 4.1 |
| `WORKER_POLL_SECONDS` | | oui | Attente quand la file d'événements est vide (2 s) |
| `API_DB_MAX_CONNECTIONS` | oui | | Connexions PostgreSQL au plus, 20 par défaut ; à dimensionner avec le nombre d'instances |
| `API_TRUSTED_PROXY_HOPS` | oui | | **`1` derrière un répartiteur AWS**, pour le site comme pour les téléphones. Sans lui (`0`), l'API ne connaît que deux adresses, celle du répartiteur et celle du site : limites communes à tous, journal d'audit sans adresse utile |
| `API_RATE_LIMIT_AUTH_IP_PER_MINUTE` | oui | | Demandes sans session par adresse, 600 par défaut ; à relever si une grande école ou un opérateur mobile partage une seule adresse |

`API_TRUSTED_PROXY_HOPS=1` suppose que `API_URL`, sur le service `web`, désigne
l'adresse interne de l'API et non son répartiteur, et que les groupes de sécurité
n'ouvrent l'API qu'à son répartiteur et au site, et le site qu'au sien. Détail et
vérification : [`garde-fous-reseau.md`](garde-fous-reseau.md) § 2.5. La route
`/metrics` de l'API n'est pas authentifiée : ne la publiez pas sur le répartiteur.

`SMTP_USERNAME`, `SMTP_PASSWORD` et les clés S3 viennent de Secrets Manager, comme
les autres secrets. Le worker supporte plusieurs instances : un événement n'est
réclamé que par une seule à la fois.

## 6. Rollback (annulation de déploiement sans perte de données)

1. `Actions → Deploy staging → Run workflow`.
2. Branche `main`, `action: rollback`, puis `Run workflow`.
3. Le job `rollback` bascule `api`, `web` et `worker` vers la révision active
   précédente de leur task definition respective, attend `services-stable` et
   rejoue les smoke tests (`/health/live`, `/version`, page web).
4. Les migrations **ne sont pas annulées** : elles sont compatibles N-1 et non
   destructives. Un incident de données relève de la restauration PostgreSQL
   (`EN-01-06`, voir [`docs/runbooks/backup-restore.md`](backup-restore.md)),
   pas du rollback applicatif.

## 7. Vérifications locales

```bash
# Backend : version et tests (3 tests version + 3 tests kernel)
cd backend
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets

# Web : 83 tests Vitest, dont 2 pour formatBuildVersion
cd ../web
npm run lint && npm run typecheck && npm test && npm run build

# YAML des workflows et configuration Gitleaks
python -c "import yaml; [yaml.safe_load(open(p, encoding='utf-8')) for p in ['.github/workflows/ci.yml', '.github/workflows/deploy-staging.yml', '.github/dependabot.yml']]; print('YAML valide')"
python -c "import tomllib; tomllib.load(open('.gitleaks.toml','rb')); print('TOML valide')"
```

## 8. Limites connues

- **Workflow non exécuté sur AWS** : infrastructure staging non provisionnée et
  environnement GitHub `staging` non encore configuré ; les task definitions,
  rôles et sous-réseaux sont des prérequis ops décrits au § 4. Les task
  definitions devront injecter `APP_DATABASE_URL` (rôle `app_rw`, US-04-01)
  pour `api` et `worker`, et `DATABASE_URL` (rôle propriétaire) pour
  `operations` seulement.
- **Images Docker non construites localement** le 2026-12-18 (démon Docker
  arrêté) : les Dockerfiles sont fournis (multi-étapes, utilisateur non root
  UID 10001) et le build Next.js standalone web est vérifié localement via
  `npm run build`. Le job CI `images` (EN-01-05) construit l'image de chaque
  cible, vérifie l'utilisateur non root et exécute un scan Trivy bloquant.
- **Non couverts à ce stade** : signature d'images et SBOM (EN-01-05 couvre le
  scan de vulnérabilités, l'audit des dépendances, la détection de secrets et
  les images non root), promotion production avec approbation manuelle (sprints
  ultérieurs), Terraform staging (IaC à versionner). L'observabilité
  (`/health/live`, `/health/ready`, `/metrics`, logs JSON) est livrée par
  EN-01-04 ; collecte et alerting CloudWatch restent à configurer avec
  l'infrastructure.
- Le rollback choisit la révision active précédente du service ; un retour à un
  commit plus ancien encore s'effectue par un nouveau `workflow_dispatch` de
  type `deploy` sur le commit voulu ou par `aws ecs update-service` manuel
  documenté.
