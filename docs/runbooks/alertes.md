# Runbook — Alertes d'exploitation

> Story : **US-25-05** — Exploiter la production avec alertes.
> Références : NFR-004, NFR-014 ; architecture § 14 ; mesures existantes :
> [`observability.md`](observability.md) ; qui prévenir :
> [`incidents.md`](incidents.md).
> **Aucun environnement n'est en service** : aucune alerte n'a encore servi.

## 1. État

- **Une seule alerte est branchée** : l'échec du workflow de sauvegarde
  ([§ 3.6](#36-sauvegardes)), à partir de la fusion sur `main`. Les autres sont définies
  ici, pas branchées : il n'y a ni staging, ni production, ni outil de surveillance.
- **Les seuils sont des valeurs de départ.** Ceux de la latence viennent de NFR-001,
  ceux des sauvegardes de NFR-005. Les autres sont des propositions, à régler après
  un mois de mesures réelles.
- **Aucun propriétaire n'est nommé.** Les rôles sont ceux du
  [plan de release § 4.1](../planning/mvp-release-plan.md) ; les noms se mettent dans
  l'outil d'astreinte, jamais ici : ce dépôt est public.
- **Aucune mesure n'a encore été lue en service.** Celles de la base, de la file, du worker
  et de la synchronisation (§ 4) ne sont vérifiées que par des essais.
- **Les règles sont prêtes à charger** dans Prometheus :
  [`infra/alertes/regles.yml`](../../infra/alertes/regles.yml), avec un
  [tableau de bord](../../infra/alertes/tableau-de-bord.json) (§ 6). Un test du serveur
  refuse tout écart entre ces règles, ce document et les mesures exposées.

## 2. Vue d'ensemble

Gravités : définies dans [`incidents.md`](incidents.md), § 2.
« Existe » : compteur HTTP, du limiteur, ou ligne de journal. « § 4 » : mesure
d'exploitation, décrite là.

| Domaine | Alerte | Seuil | Durée | Gravité | Propriétaire | Mesure |
|---|---|---|---|---|---|---|
| Disponibilité | `ServiceInjoignable` | sonde externe en échec, ou absente | 2 min | Critique | DevOps / SRE (à nommer) | à créer hors du code (§ 5) |
| Disponibilité | `DependanceEnPanne` | `/health/ready` répond 503, ou la base ne répond plus | 2 min | Critique | DevOps / SRE (à nommer) | existe |
| Erreurs | `ErreursServeur` | plus de 5 % de réponses 5xx | 5 min | Critique | Backend Rust (à nommer) | existe |
| Erreurs | `ErreursServeurDiffuses` | plus de 1 % de réponses 5xx | 30 min | Majeure | Backend Rust (à nommer) | existe |
| Latence | `LecturesLentes` | p95 au-dessus de 300 ms | 5 min | Majeure | Backend Rust (à nommer) | existe ; exacte grâce au § 4 |
| Latence | `EcrituresLentes` | p95 au-dessus de 800 ms | 5 min | Majeure | Backend Rust (à nommer) | existe ; exacte grâce au § 4 |
| Base | `ConnexionsSaturees` | plus de 80 % des connexions occupées | 5 min | Majeure | DevOps / SRE (à nommer) | § 4 |
| Base | `BaseLente` | plus de 100 ms pour répondre à une requête vide | 5 min | Majeure | DevOps / SRE (à nommer) | § 4 |
| Base | `EspaceBase` | moins de 20 % d'espace libre ; 10 % : Critique | 10 min | Majeure | DevOps / SRE (à nommer) | AWS (§ 5) |
| Base | `RequetesLentes` | plus de 20 requêtes SQL de plus d'une seconde | en 15 min | Mineure | Backend Rust (à nommer) | existe (journaux) |
| Files | `WorkerArrete` | aucun passage du worker depuis 3 min | 1 min | Majeure | DevOps / SRE (à nommer) | § 4 |
| Files | `FileEnRetard` | un événement attend depuis plus de 5 min | 5 min | Majeure | DevOps / SRE (à nommer) | § 4 |
| Files | `TraitementsEnEchec` | plus de 10 événements d'un même type en échec | 10 min | Majeure | DevOps / SRE (à nommer) | § 4 |
| Files | `TraitementBloque` | un événement n'aboutit pas depuis plus d'une heure | 10 min | Majeure | Backend Rust (à nommer) | § 4 |
| Files | `EvenementsAbandonnes` | un événement abandonné de plus en une heure | immédiat | Majeure | Backend Rust (à nommer) | § 4 ; existe dans les journaux |
| Files | `MesuresAbsentes` | l'API n'expose plus l'état de la file, ou plus rien n'appelle `/health/ready` | 10 min | Mineure | DevOps / SRE (à nommer) | § 4 |
| Sauvegardes | `SauvegardeEnEchec` | une exécution du workflow échoue | immédiat | Majeure | DevOps / SRE (à nommer) | existe, **branchée** |
| Sauvegardes | `SauvegardeAbsente` | aucune sauvegarde réussie depuis 30 h | immédiat | Critique | DevOps / SRE (à nommer) | AWS (§ 5) |
| Sauvegardes | `RepriseEnRetard` | dernier journal archivé vieux de plus de 15 min, ou aucun archivage | 10 min | Critique | DevOps / SRE (à nommer) | § 4, à recouper avec AWS |

Quatre alertes que la story ne demande pas. Trois viennent de NFR-014 et de l'architecture
§ 14.3 ; celle des e-mails de compte, de ce qu'ils ne passent pas par la file :

| Domaine | Alerte | Seuil | Durée | Gravité | Propriétaire | Mesure |
|---|---|---|---|---|---|---|
| Synchronisation | `SynchronisationRefusee` | plus de 5 % des saisies refusées | 15 min | Majeure | Backend Rust (à nommer) | § 4 |
| E-mails | `EmailsDeCompteRefuses` | plus de 3 e-mails de compte refusés | en 15 min | Majeure | DevOps / SRE (à nommer) | § 4 |
| Sécurité | `ConnexionsRefusees` | plus de 20 blocages d'adresse pour secrets faux | en 10 min | Majeure | Sécurité (à nommer) | existe |
| Sécurité | `LimiteurIndisponible` | la limitation de débit ne joint plus Redis | 5 min | Majeure | DevOps / SRE (à nommer) | existe |

## 3. Règles et procédures

Les expressions sont en PromQL, le langage du format exposé par `/metrics`. Trois
règles valent partout :

- Un compteur repart de zéro à chaque redémarrage de l'API : toujours passer par
  `rate()` ou `increase()`.
- Les mesures lues en base (`outbox_*`, `db_server_*`, `worker_*`, `db_wal_*`) sont les
  mêmes sur toutes les instances : prendre `max`, jamais `sum`.
- Chaque règle porte `gravite`, `proprietaire` et un lien vers sa procédure ici.

Avant toute procédure : ouvrir l'incident selon [`incidents.md`](incidents.md), § 4,
et regarder si un déploiement vient d'avoir lieu (`GET /version`). Si oui, et que le
service est dégradé, **revenir en arrière d'abord, chercher ensuite** :
[`deploy-staging.md`](deploy-staging.md), § 6.

### 3.1 Disponibilité

Objectif : 99,5 % (NFR-004), soit 3 h 39 min d'arrêt au plus sur un mois de 730 h.

#### ServiceInjoignable

Mesure : une sonde **hors d'AWS** demande chaque minute `GET /health/live` sur l'API
et la page d'accueil du site. Deux échecs de suite déclenchent l'alerte. `/metrics` ne
peut pas la remplacer : une API arrêtée n'expose plus rien. Une sonde absente compte
comme une panne : plus personne ne surveille.

```promql
probe_success{job="sonde-externe"} == 0
or
absent(probe_success{job="sonde-externe"})
```

1. Demander soi-même les deux adresses, depuis un autre réseau (téléphone).
2. Le site répond mais pas l'API, ou l'inverse : regarder le service concerné dans ECS
   (tâches en cours, derniers événements, code d'arrêt).
3. Aucune tâche ne tient : lire ses derniers journaux. Au démarrage, une variable
   absente ou invalide arrête le processus et le message la nomme.
4. Les tâches tournent mais rien ne répond : vérifier le répartiteur, le certificat et
   le DNS.
5. Rien d'anormal chez nous : consulter l'état de la région AWS, puis prévenir les
   écoles ([`incidents.md`](incidents.md), § 5).

#### DependanceEnPanne

```promql
sum(increase(http_requests_total{route="/health/ready",status="503"}[2m])) > 0
or min(db_up) == 0
```

`/health/ready` doit être appelée au moins toutes les 30 secondes (tâche
« sonde-dependances », § 5), sinon rien n'est compté : ni Redis, ni le stockage, ni les
migrations. `MesuresAbsentes` prévient si cette tâche manque. Le répartiteur, lui, surveille
`/health/live` : l'API sait servir sans Redis, et retirer toutes les instances pour une
panne de Redis couperait le service.

1. `curl -s https://<api>/health/ready` : le champ `checks` nomme la panne. Le journal
   `readiness_check_failed` la donne aussi, avec son heure de début. Tout y est `ok` : une
   seule instance de l'API a perdu la base ; ses journaux disent `base_injoignable` ou
   `base_muette`.
2. `database: error` : ouvrir RDS (état, bascule en cours, connexions). Base arrêtée ou
   perdue : [`backup-restore.md`](backup-restore.md), § 7.1.
3. `migrations: pending` : la version déployée attend une migration. Relancer la tâche
   `migrate`, ou revenir en arrière.
4. `redis: error` : la limitation de débit ne protège plus (`LimiteurIndisponible`).
   Vérifier ElastiCache, puis relancer le nœud.
5. `storage: error` : les documents déposés et les gros exports sont inaccessibles.
   Vérifier l'adresse `S3_ENDPOINT` et la sortie réseau.

### 3.2 Erreurs

#### ErreursServeur

```promql
sum(rate(http_requests_total{status=~"5..",route!~"/health/.*"}[5m]))
  / sum(rate(http_requests_total{route!~"/health/.*"}[5m])) > 0.05
and
sum(increase(http_requests_total{status=~"5..",route!~"/health/.*"}[5m])) >= 10
```

Les dix erreurs au minimum évitent de réveiller quelqu'un pour un échec isolé, la nuit.

1. Trouver la route :
   `topk(5, sum by (route, status) (increase(http_requests_total{status=~"5.."}[10m])))`.
2. `504` : la requête a dépassé `API_REQUEST_TIMEOUT_SECONDS` (30 s par défaut). Voir
   `request_timeouts_total` par route, puis `ConnexionsSaturees` et `RequetesLentes`.
3. `503` partout : suivre `DependanceEnPanne`.
4. `500` : chercher les lignes `ERROR` de cette route dans les journaux et suivre un
   `trace_id` ([`observability.md`](observability.md), § 6).
5. Une route d'argent est touchée (`/finance/`, `/payroll/`) : prévenir le comptable de
   ne pas ressaisir avant vérification. Les reprises d'une même demande ne créent pas de
   doublon, une nouvelle saisie si.
6. Le défaut vient de la version : retour arrière.

#### ErreursServeurDiffuses

Même expression sur `[30m]`, avec `> 0.01`. Un mois entier à ce rythme dépenserait deux
fois l'objectif de disponibilité.

1. Même recherche de route que ci-dessus.
2. Ouvrir une issue avec la route, l'heure, un `trace_id`, sans aucune donnée d'élève.
3. Corriger dans la version suivante ; retour arrière si le taux monte.

### 3.3 Latence

Budget NFR-001, hors exports et rapports. Les PDF et les téléchargements sont mis à
part pour la même raison.

#### LecturesLentes

```promql
histogram_quantile(0.95, sum by (le) (rate(http_request_duration_seconds_bucket{
  method="GET",
  route!~".*/pdf|.*/download|/api/v1/downloads/.*|.*/exports?|/api/v1/reports/.*|/health/.*|/version|other"
}[5m]))) > 0.3
and
sum(increase(http_request_duration_seconds_count{
  method="GET",
  route!~".*/pdf|.*/download|/api/v1/downloads/.*|.*/exports?|/api/v1/reports/.*|/health/.*|/version|other"
}[5m])) >= 100
```

Sous cent requêtes, un p95 ne veut rien dire.

#### EcrituresLentes

Même expression avec `method=~"POST|PUT|PATCH|DELETE"` et `> 0.8`.

Procédure commune :

1. Trouver la route :
   `topk(5, histogram_quantile(0.95, sum by (le, route) (rate(http_request_duration_seconds_bucket[5m]))))`.
2. Toutes les routes ralentissent : base ou machine. Regarder `ConnexionsSaturees`, puis
   le processeur de RDS et des tâches `api`.
3. Une seule route : chercher `slow statement` dans les journaux au même moment.
4. Heure de pointe (appel du matin, publication des bulletins, échéance de frais) :
   ajouter une instance `api`, après avoir vérifié que la base accepte
   `API_DB_MAX_CONNECTIONS` connexions de plus.
5. Pas de cause claire : rejouer `scripts/charge/pile.sh` hors production et comparer.

### 3.4 Base de données

#### ConnexionsSaturees

```promql
max(db_pool_connections{state="used"} / ignoring(state) db_pool_max_connections) > 0.8
or max(db_server_connections) / max(db_server_max_connections) > 0.8
```

La première ligne regarde la réserve d'une instance `api`, la seconde le serveur
PostgreSQL entier. Les journaux le confirment : le message `acquired connection, but time
to acquire exceeded slow threshold` sort quand une requête attend plus de deux secondes.

1. Compter les connexions, avec le rôle propriétaire :
   `SELECT usename, state, count(*) FROM pg_stat_activity GROUP BY 1, 2 ORDER BY 3 DESC;`
2. Des `idle in transaction` durent : une transaction n'est pas fermée. Noter la requête,
   redémarrer l'instance `api` concernée, ouvrir un défaut.
3. Des `active` durent : aller à `RequetesLentes`.
4. Simple affluence : relever `API_DB_MAX_CONNECTIONS` (200 au plus) sans que le total
   des instances dépasse `max_connections` de PostgreSQL.

#### BaseLente

```promql
max(db_probe_duration_seconds) > 0.1
```

La requête témoin ne lit rien : si elle traîne, c'est la machine ou le réseau, pas une
requête mal écrite.

1. Regarder le processeur, la mémoire et les crédits de RDS (`CPUUtilization`).
2. Chercher ce qui occupe la base, avec le rôle propriétaire :
   `SELECT pid, now() - query_start AS depuis, left(query, 80) FROM pg_stat_activity WHERE state = 'active' ORDER BY 2 DESC;`
3. Une requête tourne depuis plusieurs minutes : la noter, puis
   `SELECT pg_cancel_backend(<pid>);`.
4. Rien de tel, aux heures de pointe seulement : la base est trop petite. Passer à la
   classe d'instance supérieure, hors des heures d'école.

#### EspaceBase

Mesure AWS `FreeStorageSpace` (espace `AWS/RDS`), comparée à la taille allouée. Une base
pleine refuse toute écriture.

1. Agrandir le stockage RDS tout de suite, le plus souvent sans arrêt. Il ne pourra plus
   être réduit.
2. Chercher ce qui grossit :
   `SELECT relname, pg_size_pretty(pg_total_relation_size(oid)) FROM pg_class WHERE relkind = 'r' ORDER BY pg_total_relation_size(oid) DESC LIMIT 10;`
3. `outbox_events` en tête : la purge horaire ne passe plus, chercher
   `outbox_purge_impossible` dans les journaux du worker.
4. Ne jamais supprimer de lignes à la main dans une table métier ni dans `audit_events`.

#### RequetesLentes

Journaux : message `slow statement: execution time exceeded alert threshold`, émis au-delà
d'une seconde. Il contient la requête, jamais ses valeurs.

1. Regrouper les messages par requête (`summary`).
2. Lire le plan avec `EXPLAIN` sur une copie, pas en production.
3. Index absent ou liste sans limite : corriger dans la version suivante.

### 3.5 Files et tâches

La file est la table `outbox_events` : notifications par e-mail et vers les téléphones,
analyse des documents, gros exports, copie des données d'une école. Cette dernière compte
sous `event_type="other"`. Le worker relit la file toutes les deux secondes. Après huit
échecs, soit environ une heure, un événement est abandonné.

Le worker n'a pas de port HTTP : il note son passage en base toutes les quinze secondes, et
l'API expose l'âge du dernier.

#### WorkerArrete

```promql
max(worker_heartbeat_age_seconds) > 180
```

1. Le service `worker` tourne-t-il dans ECS ? Sinon le relancer.
2. Il redémarre en boucle : lire son dernier message. Une variable invalide l'arrête et il
   la nomme.
3. Il tourne sans noter son passage : chercher `outbox_reclamation_impossible` ou
   `battement_impossible`. C'est la base : voir `DependanceEnPanne`.
4. Une fois relancé, vérifier que `outbox_oldest_due_age_seconds` redescend.

#### FileEnRetard

```promql
max by (event_type) (outbox_oldest_due_age_seconds) > 300
```

1. `WorkerArrete` est partie aussi : commencer par elle.
2. Sinon le worker tourne mais ne suit pas. Regarder ce qui attend, avec le rôle
   propriétaire :
   `SELECT event_type, status, count(*), min(available_at) FROM outbox_events WHERE status IN ('pending','processing') GROUP BY 1, 2;`
3. Beaucoup d'événements du même type (annonce à toute une école) : ajouter une instance
   `worker`. Plusieurs peuvent tourner ensemble sans traiter deux fois le même.

#### TraitementsEnEchec

```promql
max by (event_type) (outbox_events{status="retrying"}) > 10
```

Un service extérieur refuse le travail. Chaque événement est repris pendant une heure
environ, puis abandonné : cette alerte laisse le temps d'agir avant.

1. Lire le motif dans les journaux du worker : `evenement_a_reprendre`.
2. `notification.created` : serveur `SMTP_*`, ou service de messages aux téléphones.
   `document.uploaded` : ClamAV ou stockage. `report.export_requested` et `other` : stockage.
3. La cause levée, les reprises aboutissent seules.
4. Le fournisseur reste en panne plus d'une heure : les e-mails de la période ne partiront
   pas. Prévenir les écoles ([`incidents.md`](incidents.md), § 4.3).

#### TraitementBloque

```promql
max by (event_type) (
  outbox_oldest_event_age_seconds{event_type!="document.upload_requested"}
) > 3600
```

`document.upload_requested` est exclu : il attend normalement jusqu'à 24 heures.

1. Lire le motif dans les journaux du worker : `evenement_reporte` (réglage absent) ou
   `evenement_a_reprendre` (échec).
2. `document.uploaded` : l'antivirus ou le stockage manque. Aucun document déposé ne
   s'ouvre tant que ce n'est pas réglé. Vérifier `CLAMAV_ADDR` et `S3_*`, puis le service
   ClamAV.
3. `notification.created` : vérifier `SMTP_*` et l'état du fournisseur d'e-mail.
4. `report.export_requested`, `other` : vérifier `S3_*`.
5. La cause levée, le worker reprend seul. Ne pas modifier la table à la main.

#### EvenementsAbandonnes

```promql
max by (event_type) (delta(outbox_events{status="dead"}[1h])) > 0
```

Le journal `evenement_abandonne` (niveau `ERROR`) donne le type, l'école (identifiant
technique) et le motif.

1. Lire le motif, corriger la cause.
2. `document.uploaded` : l'école relance l'analyse depuis l'écran du document.
3. `report.export_requested` : la personne redemande son export.
4. `notification.created` : l'e-mail ne partira pas ; la notification reste lisible dans
   le site et les applications. Un bulletin ou une échéance de frais est concerné :
   prévenir l'école.

La copie d'une école s'arrête d'elle-même après trois essais, sans déclencher cette alerte :
journal `copie_abandonnee`, et un e-mail à ses propriétaires
([`donnees-d-une-ecole.md`](donnees-d-une-ecole.md), § 5).

#### MesuresAbsentes

```promql
absent(outbox_oldest_due_age_seconds)
or
absent(probe_success{job="sonde-dependances"})
```

Sans ces mesures, les autres alertes sur la file se taisent, et `DependanceEnPanne` ne voit
plus que la base. Le résumé de l'alerte dit laquelle manque.

1. `db_up` vaut 0 : suivre `DependanceEnPanne`, cette alerte n'en est que la suite.
2. `db_up` vaut 1 : chercher `mesures_illisibles` ou `mesures_trop_lentes` dans les
   journaux de l'API. Le plus souvent, une migration manque.
3. Rien du tout : la collecte ne lit plus `/metrics`. Vérifier le réseau privé.
4. « Plus rien n'appelle /health/ready » : remettre la tâche « sonde-dependances » (§ 5).

Les tâches horaires n'ont pas de mesure. Leur liste et leurs journaux sont dans
[`observability.md`](observability.md) § 4.3 : une ligne `ERROR` de l'une d'elles deux heures
de suite se traite comme `TraitementBloque`.

### 3.6 Sauvegardes

#### SauvegardeEnEchec

**Branchée** dans `.github/workflows/backup.yml` ; GitHub ne planifie que la version de
`main`. Une exécution en échec :

- ouvre une issue GitHub « Sauvegarde staging en échec », ou complète celle qui est déjà
  ouverte. Cette voie n'utilise pas AWS : elle marche même quand les identifiants
  manquent ;
- publie aussi sur le sujet SNS, si AWS répond.

Les personnes d'astreinte doivent suivre les issues du dépôt (*Watch → Custom → Issues*),
sinon GitHub ne les prévient pas. Procédure : [`backup-restore.md`](backup-restore.md),
§ 6.

#### SauvegardeAbsente

Un workflow qui ne démarre pas n'échoue pas : il ne prévient personne. GitHub retarde
parfois ses tâches planifiées, peut en sauter, et les coupe après 60 jours sans activité
sur un dépôt public. Prévue à 01:17 UTC, la sauvegarde part couramment cinq à six heures et
demie plus tard. D'où un seuil de 30 heures, et non de 24.

La mesure doit donc venir d'AWS : `NumberOfBackupJobsCompleted` (espace `AWS/Backup`),
somme sur 30 heures inférieure à 1, **absence de donnée comptée comme une panne**. AWS
livre cette mesure sans garantie : vérifier la liste des tâches avant de conclure. Pour
le stockage, contrôler la date du dernier `storage-manifest.json`.

1. Ouvrir *Actions → Backup staging* : le workflow est-il désactivé, en attente, ou
   absent de la liste depuis la veille ?
2. Le réactiver, puis lancer *Run workflow*.
3. Encore un échec : sauvegarde manuelle ([`backup-restore.md`](backup-restore.md), § 6,
   étape 3).
4. Noter la période sans sauvegarde dans le journal, § 10 du même document.

#### RepriseEnRetard

```promql
max(db_wal_archive_age_seconds) > 900
or (max(db_server_connections) unless max(db_wal_archive_age_seconds))
```

La seconde ligne voit une base qui n'archive pas du tout : l'API vient de lire son état et
n'y a trouvé aucun archivage. Des mesures illisibles relèvent de `MesuresAbsentes`.

Le RPO de 15 minutes repose sur la restauration à un instant donné de RDS, qui envoie ses
journaux toutes les cinq minutes. La mesure vient de PostgreSQL et n'a jamais été essayée
sur RDS : la comparer à la valeur officielle, à l'installation puis à chaque alerte.

```bash
aws rds describe-db-instances --db-instance-identifier <instance> \
  --query 'DBInstances[0].LatestRestorableTime' --output text
```

1. Vérifier que les sauvegardes automatiques sont actives (`BackupRetentionPeriod` ≥ 7).
2. Regarder l'espace disque et l'état de l'instance.
3. Plus de 30 minutes : créer un instantané manuel et ouvrir un ticket AWS.
4. Tant que l'âge dépasse 15 minutes, un incident ferait perdre plus que promis : le dire
   au Product Owner.

### 3.7 Synchronisation, e-mails et sécurité

#### SynchronisationRefusee

```promql
sum(rate(sync_mutations_total{result="rejected"}[15m]))
  / sum(rate(sync_mutations_total[15m])) > 0.05
and sum(increase(sync_mutations_total[15m])) >= 20
```

Le plan de release vise 99 % de saisies synchronisées, hors conflits (§ 7.3).

1. Un seul type touché (`attendance.record` ou `mark.record`) : une période vient-elle
   d'être verrouillée, un module désactivé, un rôle retiré ?
2. Tous les types : version récente de l'application ou du serveur. Le téléphone garde
   chaque saisie refusée avec son motif ; demander une capture sans nom d'élève.
3. Ne pas faire désinstaller l'application : les saisies en attente seraient perdues.

#### EmailsDeCompteRefuses

```promql
sum(increase(account_emails_total{result="failed"}[15m])) > 3
```

Invitations, mots de passe oubliés et vérifications d'adresse partent de l'API, sans passer
par la file : un envoi refusé n'est pas réessayé.

Les notifications partent par le même serveur, mais du worker, qui les reprend pendant une
heure environ : une panne ou un mot de passe `SMTP_*` expiré (code 535) déclenche aussi
`TraitementsEnEchec`. Seule une adresse que le serveur refuse est close sans reprise :
journal `email_refuse`.

1. Vérifier `SMTP_*` et l'état du fournisseur.
2. Une fois rétabli, demander aux personnes de refaire leur demande, et aux écoles de
   renvoyer les invitations de la période.

#### ConnexionsRefusees

```promql
sum(increase(rate_limit_exceeded_total{dimension="ip_failures"}[10m])) > 20
```

1. Regarder les routes touchées (`route`) et si la hausse continue.
2. Vérifier `API_TRUSTED_PROXY_HOPS` : mal réglé, il fait passer toutes les écoles pour
   une seule adresse ([`garde-fous-reseau.md`](garde-fous-reseau.md), § 2.5).
3. Vérifier dans le journal d'audit les connexions réussies de la même période.
4. Un compte est entré anormalement : fermer ses sessions, faire changer le mot de passe,
   puis suivre « fuite suspectée » ([`incidents.md`](incidents.md), § 4.2).

#### LimiteurIndisponible

```promql
sum(increase(rate_limit_unavailable_total[5m])) > 0
```

Sans Redis, l'API laisse passer les demandes au lieu de les limiter. Même procédure que
`DependanceEnPanne`, étape 4.

## 4. Mesures d'exploitation

Les compteurs HTTP et ceux du limiteur sont décrits dans
[`observability.md`](observability.md) § 4.1. Les mesures suivantes servent d'abord aux
alertes. Fichiers : à partir de `backend/crates/`.

| Nom | Type | Étiquettes | Où elle est relevée |
|---|---|---|---|
| `http_request_duration_seconds` | histogramme | `method`, `route`, `le` | `socle/src/metrics.rs` : deux de ses bornes, **300** et **800** ms, sont les budgets de NFR-001. Sans elles, un p95 entre 250 et 500 ms serait deviné |
| `db_pool_connections` | jauge | `state` = `used`, `idle` | `socle/src/exploitation.rs`, à chaque lecture, sans requête |
| `db_pool_max_connections` | jauge | aucune | idem |
| `db_up` | jauge, 1 ou 0 | aucune | idem, requête témoin toutes les 15 secondes |
| `db_probe_duration_seconds` | jauge | aucune | idem ; durée de cette requête |
| `db_server_connections`, `db_server_max_connections` | jauges | aucune | idem ; serveur entier, tous programmes réunis |
| `db_wal_archive_age_seconds` | jauge | aucune | idem ; absente si la base n'archive pas |
| `outbox_events` | jauge | `event_type` ; `status` = `pending`, `retrying`, `processing`, `dead` | idem, par `outbox_mesurer()` (migration 0058) : `app_rw` ne lit pas la table, il ne reçoit que des totaux |
| `outbox_oldest_due_age_seconds` | jauge | `event_type` | idem ; retard du plus ancien événement prêt et non pris |
| `outbox_oldest_event_age_seconds` | jauge | `event_type` | idem ; âge du plus ancien événement ni traité ni abandonné |
| `worker_heartbeat_age_seconds` | jauge | aucune | idem ; écrit par `worker/src/boucle.rs`, infini si aucun worker n'a tourné |
| `sync_mutations_total` | compteur | `type` = `attendance.record`, `mark.record`, `other` ; `result` = `applied`, `duplicate`, `conflict`, `rejected` | `module-sync/src/push.rs`, une fois le lot validé |
| `account_emails_total` | compteur | `result` = `sent`, `failed` | `socle/src/metrics.rs`, autour de l'envoi |

`event_type` vaut `notification.created`, `document.upload_requested`, `document.uploaded`,
`report.export_requested` ou `other` (copie des données d'une école, et tout type inconnu).

À savoir en écrivant une règle :

- Les mesures lues en base **disparaissent** quand la base ne répond plus, au lieu de tomber
  à zéro : un 0 ferait croire que tout va bien. `MesuresAbsentes` couvre ce silence.
- `/metrics` n'interroge jamais la base : elle montre le dernier relevé, refait toutes les
  15 secondes par une tâche de l'API, avec sa propre connexion. Une réserve de connexions
  épuisée n'est donc pas prise pour une base en panne.
- Une série HTTP n'apparaît qu'à son premier événement, et `increase()` ne voit pas ce
  premier pas. Les compteurs de synchronisation, d'e-mails et d'indisponibilité du limiteur
  existent, eux, à zéro dès le démarrage.
- Les tâches horaires du worker n'ont pas de mesure : seulement leurs journaux
  ([`observability.md`](observability.md) § 4.3).

## 5. Mesures hors du code

| Mesure | Source | Sert à |
|---|---|---|
| Sonde externe sur l'API et le site | outil à choisir, hébergé hors d'AWS | `ServiceInjoignable` |
| Appel de `/health/ready` toutes les 30 secondes au plus | la même sonde, tâche « sonde-dependances » | `DependanceEnPanne` : rien d'autre ne l'appelle |
| `FreeStorageSpace`, `DatabaseConnections`, `CPUUtilization` | CloudWatch, `AWS/RDS` | `EspaceBase`, diagnostic |
| `NumberOfBackupJobsCompleted`, `NumberOfBackupJobsFailed` | CloudWatch, `AWS/Backup` | `SauvegardeAbsente` |
| `LatestRestorableTime` | API de RDS | recouper `RepriseEnRetard` |
| Filtres sur les journaux JSON | collecte à mettre en place | `RequetesLentes`, tâches horaires |

Les alarmes d'`infra/terraform/` partent par e-mail, sans Prometheus. Chacune a la gravité,
le propriétaire et la procédure d'une alerte du § 2. Leur nom commence par celui de
l'environnement :

| Alarme AWS | Alerte à suivre (§ 3) |
|---|---|
| `api-absente`, `site-absent`, `erreurs-repartiteur` | `ServiceInjoignable` |
| `erreurs-5xx` | `ErreursServeur` |
| `latence-api` | `EcrituresLentes` |
| `base-processeur` | `BaseLente` |
| `base-disque` | `EspaceBase` |
| `base-connexions` | `ConnexionsSaturees` |
| `worker-absent` | `WorkerArrete` |
| `limites-de-debit` | `LimiteurIndisponible` |
| `backup-job-failed` | `SauvegardeEnEchec` |

`/metrics` n'est pas authentifiée : elle se lit depuis le réseau privé et ne se publie
jamais sur le répartiteur ([`deploy-staging.md`](deploy-staging.md), § 5.1).

## 6. Tableaux de bord sans données personnelles

[`tableau-de-bord.json`](../../infra/alertes/tableau-de-bord.json) s'importe dans Grafana
(*Dashboards → New → Import*). La source Prometheus se choisit en haut de la page.

Aucune étiquette actuelle ne désigne une personne : méthode, motif de route
(`/api/v1/students/{id}`, jamais l'identifiant), statut, dimension, classe. Celles du § 4
non plus.

- N'ajouter **jamais** en étiquette : nom, e-mail, téléphone, adresse IP, identifiant
  d'élève, d'utilisateur ou d'école.
- Un problème propre à une école se cherche dans les journaux du worker, par son
  identifiant technique (`tenant_id`), pas dans un tableau de bord.
- Pas de requête SQL sur les tables métier dans un tableau de bord : seulement des
  mesures.

## 7. Ce qui reste, et qui le fait

| Reste à faire | Qui |
|---|---|
| Donner une mesure aux tâches horaires du worker, et son propre type à la copie d'une école | Backend Rust |
| Créer l'environnement, la collecte et la sonde externe, puis y charger `infra/alertes/` | DevOps / SRE, une fois le compte AWS ouvert |
| Poser `RequetesLentes`, `SauvegardeAbsente` et le palier à 10 % d'`EspaceBase` dans CloudWatch ; celui à 20 % est écrit dans `infra/terraform/` | DevOps / SRE |
| Nommer les propriétaires et choisir le canal ([`incidents.md`](incidents.md), § 1) | Product Owner |
| Provoquer chaque alerte une fois en staging et noter le résultat | DevOps / SRE et QA |
| Revoir les seuils après un mois de mesures | Responsable technique |
