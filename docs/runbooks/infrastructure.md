# Runbook — Infrastructure AWS (Terraform)

> Références : architecture § 16.5 ; [`deploy-staging.md`](deploy-staging.md),
> [`backup-restore.md`](backup-restore.md), [`garde-fous-reseau.md`](garde-fous-reseau.md) § 2.5.
> Code : [`infra/terraform/`](../../infra/terraform/).
> **Rien n'a encore été créé sur AWS.** Le code est vérifié sans compte (§ 9) ; ce qui
> ne peut se vérifier qu'avec un compte est listé au § 10.

## 1. Ce qui est décrit

Un module, `modules/saas`, et deux environnements, `staging` et `production`, qui
l'appellent avec des valeurs différentes. Tout est dans la région `af-south-1`.

| Élément | Staging | Production |
|---|---|---|
| Réseau | 2 zones ; étages public, privé et données ; 1 sortie NAT | idem |
| Entrée | 1 répartiteur HTTPS pour le site et l'API, certificat ACM | idem, protégé contre la suppression |
| Conteneurs (Fargate) | `api`, `web`, `worker` : 0,25 vCPU et 0,5 Gio, 1 instance | `api` et `web` : 0,5 vCPU et 1 Gio, 2 instances ; `worker` et ClamAV : 1 vCPU et 4 Gio |
| PostgreSQL 17 | `db.t4g.micro`, 1 zone, retour sur 7 jours | `db.t4g.medium`, 2 zones, retour sur 14 jours, suppression interdite |
| Redis 7 | 1 nœud `cache.t4g.micro` | 2 nœuds `cache.t4g.small`, bascule automatique |
| Fichiers (S3) | privé, chiffré, versions gardées 7 jours | versions gardées 30 jours, effacement définitif interdit |
| AWS Backup (base et fichiers) | chaque jour 7 jours, chaque mois 35 jours | chaque jour 35 jours, chaque mois 1 an |
| Alertes | 10 alarmes, échec de sauvegarde, budget ; par e-mail | idem |
| Accès de GitHub | rôle sans clé, réservé à ce dépôt, à l'environnement `staging` et à `main` | idem pour `production`, sans accès aux fichiers |

Deux tâches ne tournent qu'à la demande, sans service. `operations`, avec l'image du
`worker`, sert au pipeline pour `migrate` et à la main pour `compte-plateforme` (§ 3.4).
`role-app` crée le compte PostgreSQL `app_rw` et change son mot de passe. Elles sont
seules à recevoir le compte propriétaire de la base, qui voit toutes les écoles : ni
`api`, ni `web`, ni `worker` ne l'ont, et le pipeline refuse de déployer s'ils l'ont.

**Aucun secret dans le code ni dans l'état Terraform.** Les mots de passe sont tirés au
hasard et écrits directement dans Secrets Manager.

## 2. Le compte propriétaire de la base

Le compte maître de RDS n'est ni `SUPERUSER` ni `BYPASSRLS`, et ne peut recevoir aucun des
deux. [AWS le décrit][maitre] comme `NOSUPERUSER CREATEDB CREATEROLE NOREPLICATION`, et
PostgreSQL ne laisse donner [`BYPASSRLS`][attribut] que par un rôle qui l'a. Or l'isolation
des écoles est forcée : elle s'applique aussi au propriétaire des tables. Sans règle pour lui,
les migrations, la connexion et la sauvegarde logique échoueraient, et rien ne le montrerait
sur un poste de développement, où le propriétaire est superutilisateur.

- La migration `0031` donne au propriétaire, et à lui seul, une politique nommée sur
  chaque table. L'isolation reste forcée pour tout autre compte
  ([`multi-tenant-rls.md`](multi-tenant-rls.md) § 2.2).
- La migration `0002` ne retire plus ses droits à `app_rw` que s'il en a trop.
- La CI rejoue avec un compte de mêmes droits les migrations, la connexion et l'isolation
  (`worker/tests/migrations_integration.rs`), puis la sauvegarde et la restauration
  (`scripts/db/essai-restauration.sh`).

Ces essais tournent sur un PostgreSQL 17 ordinaire ; la première migration sur un vrai RDS
reste à voir. La tâche `role-app` écrit dans son journal les deux attributs du compte
maître : `f` et `f` sont attendus.

[maitre]: https://docs.aws.amazon.com/AmazonRDS/latest/UserGuide/Appendix.PostgreSQL.CommonDBATasks.Roles.rds_superuser.html
[attribut]: https://www.postgresql.org/docs/17/sql-createrole.html

## 3. Créer un environnement

À faire depuis Linux, macOS ou AWS CloudShell, avec Terraform 1.17, l'AWS CLI, `jq` et
`gh`. Les exemples créent `staging` ; remplacer le nom pour `production`.

### 3.1 Une seule fois par compte AWS

L'architecture demande un compte par environnement. La région du Cap est désactivée dans
un compte neuf.

```bash
aws account enable-region --region-name af-south-1
aws account get-region-opt-status --region-name af-south-1   # attendre ENABLED
export AWS_REGION=af-south-1

# Compartiment de l'état : nom unique au monde, à noter.
ETAT="saas-etat-$(openssl rand -hex 4)"
aws s3api create-bucket --bucket "$ETAT" --create-bucket-configuration LocationConstraint=af-south-1
aws s3api put-bucket-versioning --bucket "$ETAT" --versioning-configuration Status=Enabled
aws s3api put-public-access-block --bucket "$ETAT" --public-access-block-configuration \
  BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true

aws backup update-region-settings --resource-type-opt-in-preference RDS=true,S3=true
```

S3 chiffre ce compartiment d'office et tient lui-même le verrou (`use_lockfile`) : deux
personnes ne peuvent pas appliquer en même temps.

### 3.2 Les valeurs privées

Dans `infra/terraform/staging/terraform.tfvars`, que Git ignore :

```hcl
compte_aws    = "<12 chiffres>"
domaine_site  = "staging.exemple.cd"
domaine_api   = "api.staging.exemple.cd"
zone_dns_id   = "<zone Route 53>" # ou null si le domaine est géré ailleurs
emails_alerte = ["<adresse d'astreinte>"]
github_sujet  = "<résultat de la commande ci-dessous>"

# Facultatifs. Dès qu'un réglage est donné, son secret doit être rempli (§ 3.4).
smtp            = { hote = "<serveur>", port = 587, expediteur = "École <no-reply@exemple.cd>" }
firebase_projet = "<identifiant du projet Firebase>"
apple           = { application = "rdc.saasetablissement.app", equipe = "<10 caractères>", cle_id = "<10 caractères>" }
```

À la première création, ces réglages peuvent être donnés tout de suite : rien ne démarre
avant le premier déploiement. Plus tard, remplir **d'abord** le secret, puis donner le
réglage, appliquer et déployer : un conteneur dont un secret est vide ne démarre pas.

Le sujet de GitHub :

```bash
gh api repos/{owner}/{repo}/actions/oidc/customization/sub --jq .sub_claim_prefix
```

Ce dépôt utilise le [nouveau format de GitHub][sujet], avec des numéros après chaque nom.
Écrire `repo:<propriétaire>/<dépôt>` de mémoire ferait refuser tous les déploiements.

[sujet]: https://docs.github.com/en/actions/reference/security/oidc

### 3.3 Créer

```bash
cd infra/terraform/staging
terraform init -backend-config="bucket=$ETAT"
terraform plan -out=creation.tfplan     # tout relire
terraform apply creation.tfplan         # une demi-heure environ, surtout la base
```

- **Domaine hors de Route 53** : l'application attend le certificat. Pendant ce temps,
  créer chez l'hébergeur du domaine les deux enregistrements affichés par la console
  Certificate Manager, puis, à la fin, ceux de `terraform output dns_a_creer`.
- Un premier `apply` peut s'arrêter sur un « service linked role » que le compte n'a pas
  encore : relancer la même commande.
- Les services restent sans instance et les trois alarmes « absent » se déclenchent :
  normal, il n'y a pas encore d'image.

### 3.4 Ce que Terraform ne fait pas

1. **Remplir les secrets.** Terraform crée quatre coquilles vides, `saas/staging/…` :

   | Secret | Contenu | Sans lui |
   |---|---|---|
   | `s3` | clé d'accès aux fichiers | `api` et `worker` ne démarrent pas |
   | `smtp` | `{"SMTP_USERNAME":"…","SMTP_PASSWORD":"…"}` | aucun e-mail, donc pas de premier accès (étape 7) |
   | `fcm-credentials` | fichier JSON du compte de service Firebase | rien vers les téléphones Android |
   | `apns-private-key` | fichier `.p8` d'Apple | rien vers les iPhone |

   ```bash
   # Obligatoire
   aws iam create-access-key --user-name "$(terraform output -raw compte_stockage)" --output json \
     | jq -c '{S3_ACCESS_KEY_ID: .AccessKey.AccessKeyId, S3_SECRET_ACCESS_KEY: .AccessKey.SecretAccessKey}' \
     | aws secretsmanager put-secret-value --secret-id saas/staging/s3 --secret-string file:///dev/stdin

   # Selon les besoins, depuis un dossier hors du dépôt ; effacer ensuite les fichiers
   aws secretsmanager put-secret-value --secret-id saas/staging/smtp --secret-string file://smtp.json
   aws secretsmanager put-secret-value --secret-id saas/staging/fcm-credentials --secret-string file://compte-de-service.json
   aws secretsmanager put-secret-value --secret-id saas/staging/apns-private-key --secret-string file://AuthKey_XXXXXXXXXX.p8
   ```

   Où obtenir les deux derniers : [`notifications-push.md`](notifications-push.md) § 2 et 3.
2. **Créer `app_rw`.** Lancer la commande affichée, puis lire son journal. Il doit dire
   « app_rw prêt, sans droit particulier », puis `f` et `f` pour le propriétaire (§ 2).

   ```bash
   terraform output -raw tache_role_app
   aws logs tail /saas/staging/role-app
   ```
3. **Reporter les variables et le secret dans GitHub.**

   ```bash
   terraform output -json github_variables | jq -r 'to_entries[] | "\(.key)=\(.value)"' > /tmp/variables.env
   gh variable set --env staging --env-file /tmp/variables.env
   terraform output -json github_secrets | jq -r '.STAGING_AWS_ROLE_ARN' | gh secret set STAGING_AWS_ROLE_ARN --env staging
   ```
4. **Confirmer l'abonnement aux alertes** : AWS envoie un lien à chaque adresse. Sans ce
   clic, aucune alerte n'arrive.
5. **Sur GitHub, limiter l'environnement `staging`** à la branche `main`.
6. **Déployer** : `Actions → Deploy staging → deploy`.
7. **Donner le premier accès à la plateforme**, après un déploiement réussi et avec un
   serveur d'e-mail. Dans la commande affichée, remplacer `ADRESSE`.

   ```bash
   terraform output -raw tache_compte_plateforme
   aws logs tail /saas/staging/operations    # « Accès donné. »
   ```

   Aucun mot de passe n'est créé ni affiché : la personne ouvre le site, choisit « Mot de
   passe oublié », suit le lien reçu, puis installe son second facteur.

   Les accès suivants se donnent et se retirent sur le site, *Plateforme → Comptes*, avec un
   motif et une identité confirmée. En nommer aussitôt deux : un second `SUPER_ADMIN`, car
   personne ne se débloque soi-même, et un `SUPER_COMPTABLE` pour la facturation. Personne n'y
   change ses propres accès, et le dernier `SUPER_ADMIN` ne se retire pas. Si plus personne ne
   peut entrer, la commande ci-dessus sert encore ; `"--retirer","ADRESSE"` à la place de
   `"ADRESSE","SUPER_ADMIN"` retire tout accès à la plateforme et ferme les sessions du compte.
8. **Essayer les notifications** sur un vrai téléphone, si elles sont réglées :
   [`notifications-push.md`](notifications-push.md) § 5.

## 4. Chemin d'une requête

| Chemin | Mandataires |
|---|---|
| Téléphone → répartiteur → API | 1 |
| Navigateur → répartiteur → site → API | 1 : le site appelle `http://api.saas-staging.internal:8080`, un nom interne qui mène droit aux instances |

D'où **`API_TRUSTED_PROXY_HOPS=1`** : la dernière adresse de `X-Forwarded-For` est celle
du visiteur sur les deux chemins. Trois réglages le garantissent, à ne pas changer
séparément : l'adresse interne de l'API, les groupes de sécurité (l'API n'est ouverte
qu'au répartiteur et au site, le site qu'au répartiteur) et le mode `append` du
répartiteur. ECS Service Connect ou CloudFront ajouteraient un mandataire.

`/metrics` n'est pas publiée. Un nom de domaine inconnu reçoit une réponse 404.

**Redis** est chiffré au repos mais pas en transit : le client de l'API n'accepte que
`redis://`, et ElastiCache n'offre pas de mot de passe sans TLS. Il ne contient que des
compteurs, dans un sous-réseau sans Internet, ouvert à l'API et au worker seulement.

**Fichiers** : le navigateur échange directement avec S3, par une adresse signée de quelques
minutes. La règle CORS du compartiment n'admet que le site : `PUT` pour déposer, `GET` pour
lire dans la visionneuse. Un stockage autre que S3 doit avoir la même règle. Sans `GET`,
l'aperçu échoue et il ne reste que le téléchargement ; sans `PUT`, rien ne se dépose depuis
le site. De son côté, la politique de contenu du site n'admet que l'adresse donnée par
`STORAGE_PUBLIC_URL`.

### 4.1 Ce que devient un fichier effacé

L'application efface un fichier en l'écrasant par un objet vide : elle ne signe pas
`DELETE`, et sa clé n'en a pas le droit. Elle efface :

- tout dépôt, dès qu'il est analysé (accepté, une copie nettoyée le remplace) ;
- un gros export ou la [copie des données d'une école](donnees-d-une-ecole.md), après
  7 jours ;
- un document supprimé, après 30 jours (`fichiers.suppression` dans `main.tf`,
  `DOCUMENTS_CONSERVATION_JOURS` pour le worker).

**Dès cet instant, l'application ne peut plus lire le contenu.** Un administrateur AWS peut
encore le retrouver, pendant ce temps compté depuis l'effacement, à quelques jours près :

| Où | Staging | Production |
|---|---|---|
| Compartiment, ancienne version (`fichiers.versions`) | 7 jours | 30 jours |
| AWS Backup, qui [emporte toutes les versions][versions] | jusqu'à 42 jours | jusqu'à 395 jours |

Le contenu d'un document supprimé a donc disparu de partout après 72 jours en staging, et
après **425 jours, soit 14 mois, en production**, où la sauvegarde mensuelle est gardée un an.
Sa fiche et le journal d'audit restent. Aller plus vite en production demande de lever la
protection du compartiment et d'effacer des sauvegardes entières. Ces durées attendent
l'avis juridique (Q29). Aucune réplication n'est en place.

[versions]: https://docs.aws.amazon.com/aws-backup/latest/devguide/s3-backups.html

## 5. Modifier

- **Un réglage** : changer `main.tf`, faire relire, `plan`, `apply`, puis lancer
  `Deploy staging → deploy`. Une définition de tâche modifiée ne sert qu'au déploiement
  suivant.
- **Toujours donner la version en service** (`-var image_en_service=sha-<commit>`, voir
  `GET /version`) dès qu'un déploiement a eu lieu. Le retour arrière choisit la
  définition de tâche la plus récente qui n'est pas la courante : sans cette valeur, ce
  serait celle de Terraform, dont l'image n'existe pas. Le service resterait en place,
  mais le retour arrière échouerait.
- **Mots de passe de la base** : `version_mots_de_passe = 2`, `apply`, tâche `role-app`,
  puis `aws ecs update-service --force-new-deployment` pour `api` et `worker`. Prévoir
  une courte coupure.
- **Clé des sessions** : `version_cle_sessions = 2`, même suite. Tout jeton d'accès signé avant
  est refusé ; chaque appareil en redemande un, sans nouvelle connexion. Changer la clé ne ferme
  donc pas les sessions : pour cela, les révoquer ([`incidents.md`](incidents.md), § 4.2). Une
  connexion commencée est à refaire, et une école mise en attente ensuite doit se faire
  renvoyer le lien de suivi de sa demande.
- **`auth-mfa-encryption-key` ne se change pas** : les seconds facteurs seraient perdus.

## 6. Détruire

Staging : `terraform destroy`. **Base, fichiers et sauvegardes disparaissent, sans retour.**

Production : passer `protection` à `false` dans `main.tf`, appliquer, puis détruire. Un
dernier instantané de la base reste. Les copies de fichiers sont verrouillées 35 jours et
bloquent la destruction de leur compartiment jusque-là.

Dans les deux cas, supprimer ensuite à la main le compartiment de l'état.

## 7. Coût mensuel estimé

En dollars, hors taxes, 730 heures, sans engagement ni offre gratuite, pour un usage
faible (staging : 5 Go de fichiers ; production : 50 Go).

| Ressource | Prix unitaire | Staging | Production | Publié le |
|---|---|---:|---:|---|
| Sortie NAT et son trafic | 0,057 /h et 0,057 /Go | 41,90 | 42,75 | 24/12/2026 |
| Adresses IPv4 (3) | 0,005 /h | 10,95 | 10,95 | 14/12/2026 |
| Répartiteur | 0,03 /h et 0,0095 /unité | 22,59 | 28,83 | 10/12/2026 |
| Fargate | 0,0546 /vCPU/h et 0,006 /Gio/h | 36,46 | 154,61 | 10/12/2026 |
| PostgreSQL | 0,021 ; 0,164 (2 zones) /h | 15,33 | 119,72 | 18/12/2026 |
| Disque PostgreSQL | 0,151 ; 0,302 (2 zones) /Go | 3,02 | 15,10 | 18/12/2026 |
| Redis | 0,020 ; 0,041 /nœud/h | 14,60 | 59,86 | 24/12/2026 |
| Secrets (10) | 0,40 /secret | 4,00 | 4,00 | 10/12/2026 |
| Clé de chiffrement | 1,00 /clé | 1,00 | 1,00 | 10/12/2026 |
| Alarmes (10) et 1 mesure | 0,10 et 0,30 | 1,30 | 1,30 | 17/12/2026 |
| Journaux (1 Go ; 10 Go) | 0,678 /Go reçu | 0,68 | 6,78 | 17/12/2026 |
| Fichiers S3 et copies | 0,0274 /Go | 0,27 | 1,37 | 14/12/2026 |
| AWS Backup, fichiers | 0,06 /Go | 0,30 | 3,00 | 25/12/2026 |
| Instantanés de la base | 0,113 /Go au-delà de l'offre incluse | 0,00 | 5,65 | 18/12/2026 |
| Images (5 Go) | 0,10 /Go | 0,50 | 0,50 | 10/12/2026 |
| Zones DNS (2) | 0,50 /zone | 1,00 | 1,00 | 10/12/2026 |
| **Total** | | **≈ 154** | **≈ 456** | |

Source : listes de prix publiques d'AWS pour `af-south-1`, lues le 25 décembre 2026
(`https://pricing.us-east-1.amazonaws.com/offers/v1.0/aws/<service>/current/af-south-1/index.csv`) ;
la dernière colonne est leur date de publication. Quantités de trafic, de journaux et de
fichiers : hypothèses, à corriger avec la première facture. Le trafic sortant vers
Internet et l'envoi d'e-mails ne sont pas comptés.

Pour changer la note : ClamAV en staging, + 25 ; seconde sortie NAT en production, + 45 ;
arrêter staging la nuit n'est pas prévu.

## 8. Ce qui reste manuel

- Ouvrir les comptes AWS, protéger leur compte racine par un second facteur, créer un
  accès d'administration nominatif.
- Acheter le domaine et, avec Route 53, créer sa zone.
- Choisir un fournisseur d'e-mail et prouver le domaine auprès de lui. Avec Amazon SES,
  demander aussi la sortie du mode d'essai, qui n'écrit qu'aux adresses vérifiées.
- Ouvrir les comptes Firebase et Apple pour prévenir les téléphones
  ([`notifications-push.md`](notifications-push.md) § 2 et 3).
- La production n'a pas encore de workflow de déploiement. Ses sorties portent les mêmes
  noms, avec `PRODUCTION_`.

## 9. Contrôler sans compte AWS

Le travail `infra` de la CI fait la même chose à chaque proposition de changement :

```bash
cd infra/terraform
terraform fmt -check -recursive
for env in staging production; do
  terraform -chdir=$env init -backend=false && terraform -chdir=$env validate
done
terraform -chdir=modules/saas init -backend=false && terraform -chdir=modules/saas test

cd ../alertes                               # outil de Prometheus
promtool check rules regles.yml && promtool test rules essais.yml
```

`terraform test` simule AWS et vérifie les points qui comptent : noms attendus par les
workflows, base et fichiers privés, aucun secret en clair, compte propriétaire absent des
services, droits sur les fichiers, chemin interne de l'API, réglages des téléphones au bon
service, accès de GitHub limité.

## 10. Limites et choix à connaître

- **Jamais appliqué.** Restent à voir sur un vrai compte : les droits exacts de chaque
  rôle, la disponibilité de chaque taille au Cap, les délais, les alarmes et une
  restauration.
- **Clé d'accès durable pour S3** : l'application signe elle-même ses adresses et ne sait
  pas utiliser le jeton d'un rôle ECS. Clé limitée à un compartiment ; à changer chaque année.
- **Fichiers effacés** : encore dans les sauvegardes de production jusqu'à 14 mois après la
  suppression d'un document (§ 4.1). La règle qui retire les objets vides vise tout
  `tenants/`, car S3 n'accepte pas de joker au milieu d'un préfixe ; elle couvre
  `tenants/*/exports/`.
- **Certificat de la base non vérifié** : la connexion est chiffrée (`sslmode=require`),
  mais l'image n'a pas l'autorité de RDS pour `verify-full`.
- **Deux instances du site en production** : chacune garde en mémoire le dernier échange de
  jeton de session. Le répartiteur doit donc renvoyer un même visiteur à la même instance,
  règle que `repartiteur.tf` ne pose pas encore. D'ici là, une seule instance de `web` : avec
  deux, des personnes seraient déconnectées sans raison.
- **Journaux publics** : le dépôt est public, donc les journaux d'Actions aussi. Ils
  montreront le numéro du compte AWS (`aws sts get-caller-identity`).
- **Alarmes** : `EspaceBase` est posée à 20 % d'espace libre. Son palier à 10 %,
  `SauvegardeAbsente` et `RequetesLentes` ne le sont pas ([`alertes.md`](alertes.md) § 5),
  et rien ne collecte encore `/metrics` : les règles d'`infra/alertes/` attendent un
  Prometheus.
- **Sortie vers Internet** : un groupe de sécurité filtre des adresses, pas des noms. Le
  port 443 est donc ouvert vers tout Internet, pour Google et Apple comme pour AWS.
- **Pas inclus**, demandé par l'architecture § 16.5 : AWS WAF, CloudFront, copie des
  sauvegardes vers `eu-west-1` ou un compte séparé, rotation automatique des secrets,
  ajout automatique d'instances.
