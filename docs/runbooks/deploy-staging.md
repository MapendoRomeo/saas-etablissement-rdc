# Runbook — Déploiement staging et migrations

> Stories : **EN-01-03** (déploiement et migrations), complétée par **EN-01-05** (contrôle
> bloquant `validate-secrets`) ; architecture § 16.3 à § 16.5.
> Workflow : [`.github/workflows/deploy-staging.yml`](../../.github/workflows/deploy-staging.yml).
> **Jamais exécuté sur AWS** : Terraform décrit l'infrastructure, qui n'est pas encore créée
> ([`infrastructure.md`](infrastructure.md)).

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
  - `environment` : `APP_ENVIRONMENT`, posé par Terraform (défaut : `development`).
- **Web** : le bas du menu du compte affiche `Version <version> · <sha court>`
  (`NEXT_PUBLIC_APP_VERSION`, `NEXT_PUBLIC_GIT_SHA`, tirés des arguments
  `APP_VERSION` et `GIT_SHA` de `web/Dockerfile`).
- Les images sont taguées `sha-<commit>` dans ECR ; la task definition active
  d'un service ECS désigne donc l'image et la version déployées.

## 4. Prérequis d'infrastructure (AWS staging)

Terraform décrit tout ce qui suit, sans l'avoir encore créé. Création, variables à reporter
et coût : [`infrastructure.md`](infrastructure.md). Éléments attendus dans le compte AWS
staging (`af-south-1`) :

- cluster ECS Fargate et services `api`, `web`, `worker` (task definitions
  de référence existantes, avec variables/secrets injectés depuis AWS Secrets
  Manager), et task definition `operations`, sans service, pour `migrate` ;
- dépôts ECR `saas-staging/api`, `saas-staging/worker`, `saas-staging/web` ;
- sous-réseaux privés et groupe de sécurité permettant aux tâches Fargate
  d'atteindre RDS PostgreSQL (et le serveur SMTP/S3 selon les services) ;
- rôle IAM assumable via OIDC GitHub (confiance limitée au dépôt, à l'environnement
  `staging` et à la branche `main`) : pousser les images dans les dépôts ci-dessus,
  enregistrer les task definitions, lancer la seule tâche `operations`, mettre à jour et
  suivre les trois services, `iam:PassRole` vers leurs rôles d'exécution, publier une alerte ;
- base RDS PostgreSQL avec suivi `_sqlx_migrations` (les migrations sont déjà
  testées en CI par `backend/crates/worker/tests/migrations_integration.rs`) ;
  sauvegardes automatiques/PITR, coffre AWS Backup, compartiment de sauvegarde
  S3, topic SNS d'alerte et rôle IAM de sauvegarde : voir la checklist
  [`docs/runbooks/backup-restore.md`](backup-restore.md) § 4 et les variables
  GitHub complémentaires § 4.

## 5. Configuration de l'environnement GitHub `staging`

Créer l'environnement `staging` (Settings → Environments), restreindre ses
branches de déploiement à `main`, puis renseigner ce que `terraform output` donne
([`infrastructure.md`](infrastructure.md) § 3.4) :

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
propriétaire, tâche `operations`), `AUTH_JWT_SECRET`, `AUTH_MFA_ENCRYPTION_KEY`, les clés
de S3 et de SMTP, `FCM_CREDENTIALS` et `APNS_PRIVATE_KEY` sont fournis aux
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
reste indisponible, visiblement. Une valeur présente mais invalide empêche
l'API ou le worker de démarrer. Terraform pose ceux qui comptent
(`infra/terraform/modules/saas/conteneurs.tf`) ; la liste entière, avec les valeurs de
développement, est dans [`.env.example`](../../.env.example).

| Variable | `api` | `worker` | Effet |
|---|:---:|:---:|---|
| `SMTP_HOST`, `SMTP_FROM`, `SMTP_USERNAME`, `SMTP_PASSWORD` | oui | oui | Invitations et mot de passe (`api`), notifications (`worker`). Sans `SMTP_HOST`, aucun e-mail ne part |
| `SMTP_PORT`, `SMTP_TLS`, `SMTP_TIMEOUT_SECONDS` | oui | oui | `starttls` sur 587 par défaut ; `none` n'est accepté que vers `localhost` |
| `WEB_PUBLIC_URL` | oui | oui | Adresse publique du site : liens envoyés par e-mail, code QR des bulletins (`api`). Sans elle, `http://localhost:3000` |
| `S3_*` | oui | oui | Dépôt et téléchargement par URL signée, lecture par l'analyse, gros exports et copie d'une école |
| `FCM_PROJECT_ID`, `APNS_TOPIC` | oui | oui | Notifications des téléphones Android et iPhone. Sans eux, le canal est annoncé indisponible |
| `FCM_CREDENTIALS`, `APNS_TEAM_ID`, `APNS_KEY_ID`, `APNS_PRIVATE_KEY` | | oui | De quoi envoyer. Un groupe commencé doit être complet ([`notifications-push.md`](notifications-push.md)) |
| `CLAMAV_ADDR` | | oui | `hôte:port` de clamd. Sans lui, un document déposé reste « en attente d'analyse » |
| `DOCUMENTS_CONSERVATION_JOURS` | | oui | Jours entre la suppression d'un document et l'effacement de son fichier : 30 par défaut, de 30 à 3650. Ce qu'il en reste ensuite : [`infrastructure.md`](infrastructure.md) § 4.1 |
| `WORKER_POLL_SECONDS` | | oui | Attente quand la file d'événements est vide : 2 s par défaut, de 1 à 60 |
| `RUST_LOG` | oui | oui | Détail du journal, `info` par défaut |
| `APP_ENVIRONMENT` | oui | | Environnement annoncé par `GET /version` |
| `API_DB_MAX_CONNECTIONS` | oui | | Connexions PostgreSQL au plus, 20 par défaut ; à dimensionner avec le nombre d'instances |
| `API_TRUSTED_PROXY_HOPS` | oui | | **`1` derrière un répartiteur AWS**, pour le site comme pour les téléphones. Sans lui (`0`), l'API ne connaît que deux adresses, celle du répartiteur et celle du site : limites communes à tous, journal d'audit sans adresse utile |
| `API_RATE_LIMIT_AUTH_IP_PER_MINUTE` | oui | | Demandes sans session par adresse, 600 par défaut ; à relever si une grande école ou un opérateur mobile partage une seule adresse |

Le service `web` en lit deux, sans erreur s'ils manquent :

| Variable | Effet |
|---|---|
| `API_URL` | Adresse interne de l'API. Sans elle, `http://127.0.0.1:8081` : hors d'un poste de développement, personne ne se connecte |
| `STORAGE_PUBLIC_URL` | Adresse du stockage, ajoutée à la politique de contenu. Sans elle, le navigateur refuse de déposer un document et d'en montrer l'aperçu |

`API_TRUSTED_PROXY_HOPS=1` suppose que `API_URL` désigne
l'adresse interne de l'API et non son répartiteur, et que les groupes de sécurité
n'ouvrent l'API qu'à son répartiteur et au site, et le site qu'au sien. Détail et
vérification : [`garde-fous-reseau.md`](garde-fous-reseau.md) § 2.5. La route
`/metrics` de l'API n'est pas authentifiée : ne la publiez pas sur le répartiteur.

Le worker supporte plusieurs instances : un événement n'est réclamé que par une seule à la
fois, et ses tâches horaires se rejouent sans effet ([`observability.md`](observability.md)
§ 4.3).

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

Les contrôles de la CI se rejouent sur un poste : [`ci.md`](ci.md). Reste propre au
déploiement la lecture des workflows et de la configuration de Gitleaks :

```bash
python -c "import yaml; [yaml.safe_load(open(p, encoding='utf-8')) for p in ['.github/workflows/ci.yml', '.github/workflows/deploy-staging.yml', '.github/dependabot.yml']]; print('YAML valide')"
python -c "import tomllib; tomllib.load(open('.gitleaks.toml','rb')); print('TOML valide')"
```

## 8. Limites connues

- **Jamais exécuté sur AWS** : ni l'infrastructure ni l'environnement GitHub `staging`
  n'existent encore.
- **Images** : le job CI `images` construit chaque cible, vérifie l'utilisateur non root
  (UID 10001) et exécute un scan Trivy bloquant. Elles ne sont ni signées ni accompagnées
  d'un inventaire de leurs composants (SBOM).
- **Production** : aucun workflow ne la déploie encore ([`infrastructure.md`](infrastructure.md)
  § 8).
- Une définition de tâche ne change qu'au déploiement suivant : un réglage modifié dans
  Terraform attend `deploy`.
- Le rollback choisit la révision active précédente du service ; un retour à un
  commit plus ancien encore s'effectue par un nouveau `workflow_dispatch` de
  type `deploy` sur le commit voulu ou par `aws ecs update-service` manuel
  documenté.
