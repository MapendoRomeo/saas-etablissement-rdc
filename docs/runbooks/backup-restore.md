# Runbook — Sauvegarde et restauration

> Stories : **EN-01-06** — Sauvegarde et restauration initiales (sprint S1,
> architecture § 8.6, § 16.6) ; **US-25-03** — Valider sauvegarde, restauration et
> reprise. Ce qui est prouvé et ce qui ne l'est pas : § 12.
> Workflow : [`.github/workflows/backup.yml`](../../.github/workflows/backup.yml).
> Scripts : [`scripts/backup/`](../../scripts/backup/) ; essai complet et droits :
> [`scripts/db/`](../../scripts/db/).
> Dernière vérification locale : 2026-12-25.

## 1. Objectifs et cibles

| Indicateur | Cible MVP | Moyen |
|---|---|---|
| **RPO** (perte de données maximale) | **≤ 15 minutes** | PITR PostgreSQL (sauvegardes automatiques RDS + journaux WAL continus) ; sauvegarde quotidienne complète en secours ; stockage objet versionné |
| **RTO** (durée maximale de rétablissement) | **≤ 4 heures** | Restauration RDS vers un point dans le temps ou un snapshot + restauration du stockage objet + bascule de la configuration + vérifications |
| Fréquence | Snapshot quotidien + PITR continu ; copie du stockage quotidienne | Workflow `Backup staging` (cron `17 1 * * *` UTC ≈ 02:17 Africa/Kinshasa) + plan AWS Backup |
| Rétention | Quotidien 35 jours, mensuel 12 mois (politique à valider avec le PO) | Règles de cycle de vie AWS Backup / S3 (à appliquer au provisionnement) |
| Chiffrement | Au repos et en transit | KMS côté RDS/S3/AWS Backup ; dumps logiques chiffrés AES-256-CBC/PBKDF2 avec `BACKUP_ENCRYPTION_KEY` |
| Exercice de restauration | **Trimestriel** (architecture § 16.6) | Procédure § 9, résultats consignés § 10 |

## 2. Architecture de sauvegarde

| Ressource | Mécanisme principal | Mécanisme de secours / export |
|---|---|---|
| PostgreSQL (RDS staging/production) | Sauvegardes automatiques RDS + **PITR** (rétention ≥ 7 jours, fenêtre de sauvegarde hors pointe) ; **snapshot quotidien** AWS Backup vers le coffre `saas-<env>-backup` | `scripts/backup/backup-postgres.sh` : dump logique `pg_dump` format custom, **chiffré**, avec manifeste SHA-256 |
| Stockage objet (S3/MinIO) | **Versioning** activé + suppression protégée (Object Lock / politique de refus de suppression) ; copie quotidienne vers le compartiment de sauvegarde via `scripts/backup/backup-storage.sh` + manifeste du nombre d'objets | Restauration d'une version antérieure ou synchronisation depuis le compartiment de sauvegarde (`restore-storage.sh`) |
| Secrets et configuration | AWS Secrets Manager (versionné, rotation) ; configuration IaC versionnée dans Git | Procédures `secrets-supply-chain.md` |
| Base de données logique (exercice / export ponctuel) | `backup-postgres.sh` + `restore-postgres.sh` | Testés en CI (`backup-restore`) |

Principes :

- **Aucun secret dans Git ni dans les logs** : la clé `BACKUP_ENCRYPTION_KEY`
  provient de l'environnement (AWS Secrets Manager ou secret GitHub
  d'environnement), jamais d'un fichier commité ni d'un argument de commande
  visible dans les processus.
- **Sauvegardes chiffrées** : RDS et S3 utilisent des clés KMS dédiées par
  environnement ; les dumps logiques sont chiffrés côté client avant sortie.
- **Sauvegardes testées** : un exercice de restauration complète est réalisé
  trimestriellement ; les scripts sont exercés à chaque CI par le job
  `backup-restore` (PostgreSQL 17 + MinIO éphémères : schéma actuel et deux
  écoles remplies, altération détectée, restauration, comparaison de tout le
  contenu, des droits et du cloisonnement, § 11).
- **Sans destruction** : la restauration a lieu vers des ressources isolées
  avant bascule ; aucune sauvegarde n'est écrasée pendant un incident.

## 3. Planification

- **Workflow GitHub** `.github/workflows/backup.yml` :
  - déclenchement quotidien `schedule` (`17 1 * * *`, UTC) et manuel
    (`workflow_dispatch`) ;
  - job `backup` (environnement GitHub `staging`) : accès AWS par **OIDC**
    (rôle éphémère), snapshot RDS via **AWS Backup** (`start-backup-job` puis
    suivi jusqu'à `COMPLETED`), copie du stockage objet vers
    `s3://<STAGING_BACKUP_BUCKET>/daily/<horodatage>/objects` et dépôt du
    manifeste `storage-manifest.json` dans le même préfixe ;
  - job `notify-failure` : si `backup` n'est pas vert, publie une **alerte
    SNS** (`STAGING_BACKUP_ALERT_TOPIC_ARN`, § 6) ;
  - job `notify-issue` : dans le même cas, ouvre ou complète une **issue
    GitHub**, sans passer par AWS (§ 6).
- **Plan AWS Backup natif** (recommandé en complément pour déclencher même si
  GitHub Actions est indisponible) : règle quotidienne sur l'instance RDS,
  copie éventuelle inter-région (`eu-west-1` pour la reprise, architecture
  § 16.5), rétention et alerte d'échec via EventBridge (§ 6).
- **PITR** : activé sur l'instance RDS (`BackupRetentionPeriod` ≥ 7, dépend des
  journaux transactionnels RDS) ; c'est lui qui garantit le RPO ≤ 15 min, la
  copie quotidienne n'étant qu'un filet de sécurité.

## 4. Prérequis d'infrastructure (AWS staging)

L'infrastructure AWS staging **n'est pas provisionnée dans ce dépôt à ce jour**
(IaC Terraform à versionner, architecture § 16.5). À prévoir au provisionnement :

- **RDS PostgreSQL** : sauvegardes automatiques activées avec PITR
  (`--backup-retention-period 7` minimum), fenêtre de sauvegarde hors pointe,
  chiffrement KMS, suppression protégée (`--deletion-protection`).
- **Coffre AWS Backup** `saas-staging-backup` et rôle IAM
  `saas-staging-backup-role` (politique gérée `AWSBackupServiceRolePolicyForBackup`
  ou politique minimale `rds:CreateDBSnapshot`, `rds:DescribeDBSnapshots`,
  `rds:DeleteDBSnapshot`, `rds:CopyDBSnapshot`, `kms:Decrypt`, `kms:Encrypt`,
  `kms:GenerateDataKey` sur la clé RDS).
- **Stockage objet** :
  - compartiment applicatif `saas-staging` : **versioning** activé,
    suppression de versions/objets verrouillée (Object Lock ou politique de
    compartiment refusant `s3:DeleteBucket` et `s3:DeleteObjectVersion`),
    chiffrement SSE-KMS ;
  - compartiment de sauvegarde `saas-staging-backup` : versioning + Object Lock
    (mode governance/compliance selon politique), chiffrement SSE-KMS, cycle de
    vie (expiration quotidienne 35 jours, transition/archivage mensuel 12 mois),
    politique de compartiment empêchant toute suppression avant l'échéance ;
  - option reprise : réplication vers `eu-west-1` (usage DR uniquement).
- **Alerte** : topic SNS `saas-staging-backup-alerts` avec abonnement e-mail
  ou outil d'astreinte ; règle EventBridge sur les échecs AWS Backup (§ 6).
- **Rôle IAM OIDC GitHub** additionnel pour le workflow : en plus des
  permissions du déploiement (`deploy-staging.md` § 4) :
  `backup:StartBackupJob`, `backup:DescribeBackupJob`,
  `s3:ListBucket`/`s3:GetObject` sur `saas-staging/*`,
  `s3:ListBucket`/`s3:PutObject` sur `saas-staging-backup/*`,
  `s3:ListBucket`/`s3:GetObject` sur `saas-staging-backup/*` (vérifications),
  `sns:Publish` sur le topic d'alerte.
- **Variables de l'environnement GitHub `staging`** (en plus de celles de
  `deploy-staging.md` § 5) :

| Variable (`vars.*`) | Rôle |
|---|---|
| `STAGING_RDS_INSTANCE_ARN` | ARN de l'instance RDS PostgreSQL à sauvegarder |
| `STAGING_BACKUP_VAULT` | Nom du coffre AWS Backup (ex. `saas-staging-backup`) |
| `STAGING_BACKUP_ROLE_ARN` | ARN du rôle IAM utilisé par AWS Backup |
| `STAGING_S3_BUCKET` | Compartiment applicatif source (ex. `saas-staging`) |
| `STAGING_BACKUP_BUCKET` | Compartiment de sauvegarde (ex. `saas-staging-backup`) |
| `STAGING_BACKUP_ALERT_TOPIC_ARN` | ARN du topic SNS d'alerte d'échec |
| `STAGING_AWS_REGION` | Région AWS (défaut `af-south-1`) |

Le seul secret GitHub reste `STAGING_AWS_ROLE_ARN` (aucun identifiant AWS
longue durée, aucun mot de passe de base dans GitHub).

## 5. Scripts de sauvegarde et restauration

Tous les scripts échouent proprement (`set -euo pipefail`), n'affichent jamais
les mots de passe et produisent des manifestes JSON d'intégrité.

| Script | Rôle |
|---|---|
| `backup-postgres.sh` | `pg_dump --format=custom`, chiffrement AES-256-CBC/PBKDF2 (200 000 itérations), manifeste SHA-256/taille |
| `restore-postgres.sh` | Vérifie le SHA-256 du manifeste, déchiffre, `pg_restore --clean --if-exists --exit-on-error` |
| `backup-storage.sh` | `aws s3 sync` source → compartiment de sauvegarde + manifeste (`object_count`) |
| `restore-storage.sh` | Vérifie le manifeste (`object_count`), synchronise sauvegarde → destination (`RESTORE_DELETE_EXTRA=1` pour une restauration stricte) |
| `notify-failure.sh` | Publie l'alerte sur le topic SNS ; échoue si le topic n'est pas configuré |
| `scripts/db/retablir-droits.sh` | Rend ses droits à une base restaurée depuis une sauvegarde d'avant le 25 décembre 2026 (§ 7.2) |
| `scripts/db/essai-restauration.sh` | Essai complet sur des bases jetables `r_…` : migrations, écoles, sauvegarde, restauration, comparaison (§ 11) |

Exemples :

```bash
# Sauvegarde logique chiffrée PostgreSQL (clé lue depuis l'environnement)
DATABASE_URL="postgres://..." \
BACKUP_ENCRYPTION_KEY="..." \
BACKUP_DIR="./backups" \
bash scripts/backup/backup-postgres.sh

# Restauration dans une base isolée
DATABASE_URL="postgres://.../saas_restore_drill" \
BACKUP_ENCRYPTION_KEY="..." \
bash scripts/backup/restore-postgres.sh ./backups/postgres-<horodatage>.dump.enc

# Sauvegarde du stockage objet (AWS S3 ou MinIO avec S3_ENDPOINT_URL)
BACKUP_MANIFEST_DIR="./backup-manifests" \
bash scripts/backup/backup-storage.sh \
  s3://saas-staging s3://saas-staging-backup/daily/20261218T011700Z/objects

# Restauration du stockage vers un compartiment isolé
BACKUP_MANIFEST_FILE="./backup-manifests/storage-<horodatage>.manifest.json" \
bash scripts/backup/restore-storage.sh \
  s3://saas-staging-backup/daily/20261218T011700Z/objects \
  s3://saas-staging-restore
```

Prérequis : clients PostgreSQL (`pg_dump`/`pg_restore` de la **même version
majeure** que le serveur, 17), `openssl`, AWS CLI v2 (`aws`) et, pour les tests
locaux MinIO, `S3_ENDPOINT_URL=http://localhost:9000`. Le rôle qui sauvegarde
passe outre la RLS (superutilisateur ou `BYPASSRLS`) : avec un autre rôle,
`pg_dump` s'arrête à la première table cloisonnée au lieu d'écrire une sauvegarde
incomplète.

## 6. Alerting en cas d'échec de sauvegarde

Trois voies complémentaires. Les deux premières partent si `backup` échoue :
snapshot AWS Backup `FAILED`/`ABORTED`/`EXPIRED`, délai dépassé, copie S3 en
erreur, variable ou identifiant manquant.

1. **Issue GitHub** (job `notify-issue`) : ouvre « Sauvegarde staging en échec »,
   ou complète celle qui est déjà ouverte. Elle n'utilise ni AWS ni
   l'environnement `staging`. Du 19 au 25 décembre 2026, sept sauvegardes sur sept
   ont échoué faute d'identifiants AWS ; l'alerte SNS, qui en a besoin aussi, n'est
   jamais partie. L'issue est publique : elle ne contient que le résultat et le lien
   de l'exécution. L'astreinte s'y abonne par *Watch → Custom → Issues* ; sans cela,
   GitHub ne prévient que la dernière personne à avoir modifié l'horaire du workflow.
2. **SNS** (job `notify-failure`) : publie le résultat et l'URL du run via
   `scripts/backup/notify-failure.sh`.
3. **Côté AWS (recommandé, indépendant de GitHub)** : règle EventBridge sur
   les changements d'état des jobs AWS Backup et alarme sur échec :

```bash
aws events put-rule \
  --name saas-staging-backup-job-failed \
  --event-pattern '{"source":["aws.backup"],"detail-type":["Backup Job State Change"],"detail":{"state":["FAILED","ABORTED","EXPIRED"]}}'

aws events put-targets \
  --rule saas-staging-backup-job-failed \
  --targets 'Id=1,Arn=arn:aws:sns:af-south-1:<compte>:saas-staging-backup-alerts'

aws sns subscribe \
  --topic-arn arn:aws:sns:af-south-1:<compte>:saas-staging-backup-alerts \
  --protocol email \
  --notification-endpoint <adresse-astreinte>
```

Aucune de ces voies ne voit une sauvegarde qui n'a **pas démarré** : workflow
désactivé ou exécution sautée par GitHub. C'est le rôle de l'alerte
`SauvegardeAbsente` ([`alertes.md`](alertes.md), § 3.6), à créer avec
l'infrastructure.

Conduite à tenir sur alerte :

1. ouvrir le run en échec (ou le tableau de bord AWS Backup) et identifier la
   cause (quota, permissions IAM/KMS, réseau, disque, secret expiré) ;
2. relancer manuellement `Actions → Backup staging → Run workflow` après
   correction ;
3. si l'échec se répète ou dépasse la fenêtre RPO, déclencher une sauvegarde
   manuelle (`backup-postgres.sh` depuis un accès autorisé ou snapshot RDS
   manuel) et vérifier l'intégrité du dernier snapshot disponible ;
4. consigner l'incident et le suivi dans le journal d'exploitation, puis fermer
   l'issue après une sauvegarde réussie.

## 7. Restauration PostgreSQL

### 7.1 Restauration PITR / snapshot RDS (incident de production ou staging)

1. **Choisir le point de restauration** : dernier instant sain avant
   l'incident (PITR, résolution à la seconde) ou snapshot AWS Backup/RDS
   identifié.
2. **Restaurer vers une nouvelle instance isolée** (ne jamais écraser
   l'instance en service) :
   - console RDS → *Automated backups* / *Snapshots* → *Restore to point in
     time* (ou *Restore snapshot*), ou CLI :

```bash
aws rds restore-db-instance-to-point-in-time \
  --source-db-instance-identifier saas-staging-db \
  --target-db-instance-identifier saas-staging-db-restore \
  --restore-time 2026-12-18T02:00:00Z \
  --db-instance-class db.t4g.small \
  --db-subnet-group-name <groupe-sous-reseaux> \
  --vpc-security-group-ids <sg> \
  --no-publicly-accessible \
  --deletion-protection
```

   Pour un snapshot : `aws rds restore-db-instance-from-db-snapshot
   --db-instance-identifier saas-staging-db-restore --db-snapshot-identifier
   <snapshot> ...` (mêmes paramètres réseau).
3. **Vérifier la restauration** : attendre `available`, puis contrôler :

```bash
psql "$RESTORE_DATABASE_URL" -c "SELECT count(*) FROM _sqlx_migrations;"
psql "$RESTORE_DATABASE_URL" -c "SELECT count(*) FROM tenants;"
psql "$RESTORE_DATABASE_URL" -c "SELECT max(created_at) FROM tenants;"
```

   Comparer les compteurs avec les journaux/métriques applicatifs et vérifier
   les migrations attendues.
4. **Basculer la configuration** : mettre à jour les secrets `APP_DATABASE_URL`
   (lu par `api` et `worker`) et `DATABASE_URL` (lu par `operations`)
   dans AWS Secrets Manager vers la nouvelle instance (ou promouvoir
   l'instance restaurée), puis redémarrer les services ECS `api` et `worker`
   (`aws ecs update-service --cluster ... --service ... --force-new-deployment`).
5. **Vérifier le service** : `GET /health/ready` (PostgreSQL, migrations,
   Redis, stockage), `GET /version`, smoke tests, logs JSON sans erreur.
6. **Après stabilisation** : replanifier les sauvegardes sur la ressource
   définitive, supprimer l'instance temporaire après rétention de sécurité,
   consigner RPO/RTO réels (§ 10).

### 7.2 Restauration logique (export/restauration ponctuelle, exercice)

```bash
# 1. Base cible vierge ; le rôle app_rw existe déjà ou se crée ici
psql "postgres://.../postgres" -c 'CREATE DATABASE saas_restore_drill;'
psql "postgres://.../postgres" -f scripts/db/init-app-role.sql

# 2. Données, structure et droits
DATABASE_URL="postgres://.../saas_restore_drill" \
BACKUP_ENCRYPTION_KEY="..." \
bash scripts/backup/restore-postgres.sh ./backups/postgres-<horodatage>.dump.enc

# 3. Sauvegarde d'avant le 25 décembre 2026 seulement : elle n'a pas ses droits
psql "postgres://.../postgres" -c 'CREATE DATABASE saas_reference;'
DATABASE_URL="postgres://.../saas_reference" migrate
DATABASE_URL="postgres://.../saas_restore_drill" \
REFERENCE_URL="postgres://.../saas_reference" \
bash scripts/db/retablir-droits.sh
psql "postgres://.../postgres" -c 'DROP DATABASE saas_reference;'

# 4. Plus aucune migration à appliquer, puis comparaison si l'origine existe encore
DATABASE_URL="postgres://.../saas_restore_drill" migrate
for base in saas_etablissement saas_restore_drill; do
  psql "postgres://.../$base" -f scripts/db/inventaire-base.sql | LC_ALL=C sort > "$base.txt"
done
diff saas_etablissement.txt saas_restore_drill.txt
```

**Quand faire l'étape 3.** Seulement pour une sauvegarde faite avant le 25 décembre
2026. Ces sauvegardes étaient prises sans droits : la base restaurée avait perdu
les 454 droits de `app_rw`, l'API n'y lisait plus rien, et 127 fonctions réservées
y étaient exécutables par n'importe quel rôle. Le contenu était intact : seul un
contrôle avec le rôle de l'API le montrait. Les sauvegardes suivantes emportent les
droits, et `scripts/db/essai-restauration.sh` vérifie qu'ils reviennent tous. Une
restauration RDS (§ 7.1) copie l'instance entière, droits compris.

L'inventaire de l'étape 4 donne une ligne par objet : nombre de lignes et
empreinte de chaque table, colonnes, contraintes, index, déclencheurs, fonctions,
politiques RLS et droits. `diff` ne doit rien afficher. Si l'origine est perdue,
comparer les compteurs aux dernières mesures connues.

La restauration logique ne remplace pas le PITR (elle ne contient que l'état
au moment du dump) ; elle sert aux exercices, aux copies isolées et aux
exports.

## 8. Restauration du stockage objet

1. **Identifier le point de restauration** : version S3 à restaurer (versioning)
   ou préfixe quotidien `s3://<STAGING_BACKUP_BUCKET>/daily/<horodatage>/objects`
   et son manifeste `storage-manifest.json`.
2. **Restaurer vers un compartiment/prefix isolé** :

```bash
BACKUP_MANIFEST_FILE=./storage-manifest.json \
bash scripts/backup/restore-storage.sh \
  s3://saas-staging-backup/daily/20261218T011700Z/objects \
  s3://saas-staging-restore
```

   Le script vérifie d'abord que le nombre d'objets de la sauvegarde correspond
   au manifeste.
3. **Vérifier l'intégrité** : nombre d'objets, tailles, comparaison des
   empreintes SHA-256 des fichiers téléchargés avec les références/versions
   source ; contrôle par l'application (téléchargement d'un échantillon de
   documents, URL signées).
4. **Basculer** : mettre à jour la variable/configuration du compartiment
   applicatif (`S3_BUCKET` ou bascule de compartiment/version) et redémarrer
   les services concernés ; conserver la version/le préfixe restauré en
   lecture seule le temps de la validation.
5. Pour une restauration en place des objets supprimés, restaurer depuis les
   versions S3 (`s3api list-object-versions` + `copy-object` ou
   `restore-storage.sh` avec `RESTORE_DELETE_EXTRA=1` vers le compartiment
   cible après sauvegarde de l'état courant).

## 9. Exercice de restauration complet en staging

Objectif : démontrer la procédure, mesurer RPO/RTO réels et former
l'astreinte. Fréquence : **trimestrielle** (architecture § 16.6) et après tout
changement majeur d'infrastructure. À réaliser dans l'environnement staging,
avec des ressources **isolées** (suffixe `-restore`), jamais sur les ressources
actives.

1. **Préparation** : noter l'heure de début (`T0`), le dernier snapshot/point
   PITR disponible, l'identifiant du dernier run `Backup staging` vert, le
   préfixe de sauvegarde du stockage et son manifeste.
2. **Restauration base** : restaurer l'instance RDS vers un nouveau point dans
   le temps ou le snapshot (§ 7.1) sous le nom `saas-staging-db-restore`,
   dans le même VPC (sous-réseaux privés, groupe de sécurité restreint).
3. **Restauration stockage** : restaurer la sauvegarde du jour vers un
   compartiment isolé `saas-staging-restore` (§ 8) ; vérifier le manifeste et
   un échantillon de documents.
4. **Validation applicative** : si nécessaire, lancer une révision ECS
   temporaire pointant vers la base et le compartiment restaurés (ou une
   vérification SQL/S3 suffisante) ; exécuter :
   - `SELECT count(*) FROM _sqlx_migrations;` et compteurs des tables clés ;
   - `GET /health/ready` → `status: ok` sur une instance de validation ;
   - comparaison d'un échantillon de fichiers et des primes/empreintes.
5. **Mesure** : noter l'heure de fin de validation (`T1`) ; calculer
   `RTO = T1 − T0` et `RPO = horodatage du dernier événement écrit avant
   l'incident ou l'exercice − horodatage du dernier événement présent dans la
   restauration` (ou âge de la dernière sauvegarde disponible). Consigner dans le
   tableau § 10.
6. **Nettoyage** : supprimer les ressources temporaires (`-restore`) après
   consignation ; vérifier qu'aucune ressource active n'a été modifiée.
7. **Écarts** : mettre à jour ce runbook si une étape manque, échoue ou dépasse
   le RTO ; ouvrir une story corrective si nécessaire.

### 9.1 Calendrier proposé

À valider par le Product Owner. Aucun exercice n'a encore eu lieu.

| Exercice | Date | Pourquoi cette date |
|---|---|---|
| 1 | **mercredi 24 mars 2027 au plus tard** ; plus tôt si staging existe : dans les dix jours ouvrés après sa première sauvegarde réussie | la porte G0 exige une restauration démontrée, et aucune ne peut l'être sans staging |
| 2 | mercredi 23 juin 2027 | avant le pilote du 19 juillet, qui porte sur des données réelles |
| 3 | mercredi 22 septembre 2027 | deux semaines après l'ouverture générale du 6 septembre |
| 4 | mercredi 8 décembre 2027 | avant la version `1.1.0` du 17 décembre |

Commencer à 10 h, heure de Kinshasa (09:00 UTC) : la sauvegarde du jour est finie, et
les quatre heures du RTO tiennent dans la journée. Si staging n'existe pas le 24 mars,
noter le report au § 10 et le signaler au Product Owner : G0 reste fermée.

Trois rôles à nommer avant chaque exercice : l'**opérateur**, qui restaure avec ce seul
document ; l'**observateur**, qui tient le relevé et l'heure ; le **valideur**, qui
contrôle les données. L'opérateur change à chaque fois.

### 9.2 Relevé à remplir

À copier dans le journal d'exploitation, qui n'est pas public. Seul le résumé va au
§ 10 : ni nom, ni ARN, ni numéro de compte, ni adresse dans ce dépôt.

Pendant l'heure qui précède `T0`, faire travailler staging (connexions, appels,
paiements d'essai). Sans écritures récentes, le RPO mesuré ne veut rien dire.

```text
EXERCICE DE RESTAURATION N° ___          Date : ____-__-__
Opérateur (rôle) : ____________  Observateur (rôle) : ____________  Valideur (rôle) : ____________
Scénario : [ ] base perdue  [ ] stockage perdu  [ ] les deux  [ ] retour à un instant choisi

POINT DE DÉPART
Version déployée (GET /version) ............................. __________
Dernière sauvegarde réussie (exécution GitHub, heure UTC) .... __________
Dernier instant restaurable à T0 (LatestRestorableTime) ...... __________
A. Dernier événement écrit avant T0 (requête 1) .............. __________
Objets annoncés par le manifeste du stockage ................. __________

DÉROULEMENT (heures UTC)                                Début    Fin      Écart au runbook
T0  Incident déclaré ................................. ______
1.  Restauration de la base demandée ................. ______   ______   ______________
2.  Instance disponible, contrôles SQL (§ 7.1, 3) .... ______   ______   ______________
3.  Stockage restauré, manifeste vérifié (§ 8) ....... ______   ______   ______________
4.  Configuration basculée, services relancés ........ ______   ______   ______________
5.  Contrôles applicatifs ............................ ______   ______   ______________
T1  Service rendu, déclaré par le valideur ........... ______

CONTRÔLES                                               Oui  Non
Toutes les migrations sont là ; migrate ne trouve rien . [ ]  [ ]
GET /health/ready répond ok ............................ [ ]  [ ]
Une école ne voit que ses données, avec app_rw ......... [ ]  [ ]
Un reçu, un bulletin et un document s'ouvrent .......... [ ]  [ ]
Objets restaurés = manifeste ........................... [ ]  [ ]
Aucune ressource en service n'a été touchée ............ [ ]  [ ]
Ressources « -restore » supprimées ..................... [ ]  [ ]

MESURES
B. Dernier événement présent après restauration (requête 1) .. __________
RPO = A − B = ______ min   (cible : 15 min au plus)   [ ] tenu  [ ] dépassé
RTO = T1 − T0 = ______ h   (cible : 4 h au plus)      [ ] tenu  [ ] dépassé
Taille de la base : ______ Gio      Objets : ______      Taille : ______ Gio

ÉCARTS ET SUITES          Ce qui a manqué, échoué ou pris du retard | Action | Qui (rôle) | Échéance
1. ____________________________________________________________________________________________
2. ____________________________________________________________________________________________
Décision du valideur : [ ] exercice réussi  [ ] à refaire avant le ____-__-__
```

Requête 1, avec un rôle qui passe outre la RLS (§ 5) :
`SELECT max(created_at) FROM audit_events;`

## 10. Journal des exercices et incidents (RPO/RTO mesurés)

| Date | Type (exercice/incident) | Point de restauration | Dernier événement restauré | Durée restauration (RTO) | RPO constaté | Opérateur | Écarts / actions |
|---|---|---|---|---|---|---|---|
| _Premier exercice proposé : 24 mars 2027 au plus tard (§ 9.1), si staging existe_ | | | | | | | |

Essais hors staging : ils prouvent la procédure logique, pas le RPO ni le RTO.

| Date | Où | Base | Sauvegarde | Restauration | Droits | Résultat |
|---|---|---|---|---|---|---|
| 2026-12-25, trois passes | Poste de développement, PostgreSQL 18, machine très chargée | 2 écoles, jusqu'à 126 tables, 26 223 lignes et 50 migrations | 10,5 à 14,4 s (2 Mio) | 13,4 à 28,1 s | 3,8 à 12,4 s | Contenu, structure, RLS et droits identiques ; cloisonnement tenu |
| À chaque CI | Runner GitHub, PostgreSQL 17 | 2 écoles, schéma actuel | dans le résumé de l'exécution | idem | idem | idem |

Cibles à respecter : **RPO ≤ 15 min**, **RTO ≤ 4 h**. Tout dépassement déclenche
une analyse et une action corrective avant la mise en production.

## 11. Vérifications locales et CI

```bash
# Syntaxe des scripts, un par un (`bash -n a b` ne lit que le premier)
for script in scripts/backup/*.sh scripts/db/*.sh; do bash -n "$script"; done

# Essai complet de restauration (Docker démarré, PostgreSQL 5433), sur trois bases
# jetables qu'il supprime. RESTAURATION_ECOLES=20 mesure un volume plus grand.
(cd backend && cargo build -p worker)
bash scripts/db/essai-restauration.sh

# Stockage objet : voir les exemples § 5 contre MinIO 9000
# (docker compose up -d, S3_ENDPOINT_URL=http://localhost:9000).

# Workflows YAML
python -c "import yaml; [yaml.safe_load(open(p, encoding='utf-8')) for p in ['.github/workflows/ci.yml', '.github/workflows/backup.yml']]; print('YAML valide')"
```

Job CI **`backup-restore`** (`.github/workflows/ci.yml`), sur des services éphémères
PostgreSQL 17 et MinIO :

1. `essai-restauration.sh` applique toutes les migrations avec l'outil `migrate`,
   remplit deux écoles de démonstration, sauvegarde, restaure dans une base neuve
   et rétablit les droits. Il échoue si la sauvegarde se lit sans la clé, si une
   sauvegarde altérée est acceptée, si une seule table n'a pas les mêmes lignes et
   la même empreinte, si une contrainte, un index, un déclencheur, une fonction,
   une politique RLS ou un droit diffère, si `migrate` trouve encore du travail, si
   une école ne voit pas exactement ses lignes avec le rôle `app_rw`, ou si elle
   peut écrire chez l'autre. Les durées s'affichent dans le résumé de l'exécution.
2. Il sauvegarde puis restaure 1 001 objets avec le vrai client AWS, et compare leurs
   empreintes SHA-256. Il en faut plus de 1 000 : le stockage répond par pages de 1 000, et
   jusqu'au 25 décembre 2026 le manifeste d'une sauvegarde plus grosse était faux, donc sa
   restauration refusée.
3. Il vérifie la publication de l'alerte SNS avec un client AWS simulé. L'alerte par
   issue GitHub, elle, n'a été essayée qu'une fois, sur un poste, avec un client simulé :
   sa première vraie exécution viendra après la fusion sur `main`.

## 12. Ce qui est prouvé, ce qui ne l'est pas

| Exigence (US-25-03) | État | Preuve ou manque |
|---|---|---|
| Restauration complète sur un environnement isolé | **Prouvée** en base jetable | § 11, à chaque CI ; jamais faite sur staging |
| Données cohérentes et isolées par école | **Prouvée** | même contenu dans chaque table ; chaque école ne lit que ses lignes et n'écrit pas chez l'autre, avec le rôle de l'API |
| RPO ≤ 15 min | **Non prouvé** | dépend du PITR de RDS, non provisionné ; une sauvegarde logique perd tout ce qui la suit |
| RTO ≤ 4 h | **Non prouvé** | la durée de restauration est mesurée sur deux écoles seulement ; restent le vrai volume, la création de l'instance, le stockage et la bascule |
| Procédure documentée | Faite | § 7 à § 9 |
| Responsables | **À désigner** | trois rôles décrits au § 9.1, personne n'est nommé ; astreinte : [`incidents.md`](incidents.md), § 1 |
| Exercice planifié et tracé | **Proposé**, pas encore validé ni fait | dates au § 9.1, relevé au § 9.2, journal au § 10 |

Autres limites :

- **Infrastructure AWS staging non provisionnée** : PITR RDS, plan AWS Backup,
  versioning/Object Lock S3, topic SNS, règle EventBridge et rôles IAM restent
  à créer au provisionnement (checklist § 4) ; le workflow `Backup staging` ne
  peut pas encore s'exécuter contre AWS.
- **RPO ≤ 15 min** repose sur le PITR RDS une fois activé ; la copie
  quotidienne seule (workflow) ne suffit pas pour ce RPO.
- **Rétention** (35 jours quotidien / 12 mois mensuel) et coût associé à
  valider avec le PO ; la copie inter-région (`eu-west-1`) reste optionnelle
  et non configurée.
- **Sauvegarde logique automatisée** : le workflow staging utilise AWS Backup
  pour PostgreSQL (snapshot) ; la sauvegarde logique chiffrée par script est
  disponible pour les exercices/exports et testée en CI, mais pas encore
  planifiée en ECS (accès réseau privé RDS) — à ajouter si un export logique
  quotidien est requis.
- La copie des données d'une seule école (NFR-020), remise à son propriétaire, n'est pas
  une sauvegarde : voir [les données d'une école](donnees-d-une-ecole.md).
