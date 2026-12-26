# Runbook — Observabilité de base et health checks

> Stories : **EN-01-04** (observabilité de base), **US-25-05** (mesures d'exploitation).
> Référence : architecture § 14 (logs, traces, métriques, alertes, santé).
> Aucune donnée personnelle, aucun secret, aucun en-tête ni corps de requête
> n'est journalisé par l'observabilité.

## 1. Périmètre livré

| Sujet | Implémentation | Emplacement |
|---|---|---|
| Contexte de requête | `RequestContext { request_id, trace_id, ip, appareil }` (l'IP et l'appareil servent au seul journal d'audit, US-18-01, et ne sont jamais journalisés ici) | `backend/crates/socle/src/observability.rs` |
| Identifiants | `request_id` (`req_<uuidv7>`) et `trace_id` W3C (32 hex) | en-têtes `x-request-id`, `x-trace-id`, `traceparent` |
| Logs | JSON structuré (`tracing-subscriber` feature `json`, événement aplati) | `main.rs` + middleware `observe` |
| Métriques | Exposition Prometheus texte (`/metrics`) | `backend/crates/socle/src/metrics.rs` |
| Base, file du worker, battement | Relevé toutes les 15 secondes, montré par `/metrics` (US-25-05) | `backend/crates/socle/src/exploitation.rs`, migration `0058` |
| Santé | `/health/live`, `/health/ready` (+ `/health/live/db` conservé) | `backend/crates/socle/src/health.rs` |
| Tâches horaires du worker | Ménage, échéances et avis (§ 4.3) | `backend/crates/worker/src/boucle.rs` |
| État partagé | `AppState { tenant_db, readiness, metrics, mailer, auth, garde_fous }` | `backend/crates/socle/src/state.rs` |

## 2. Identifiants de corrélation

Chaque requête HTTP reçoit :

- un **`request_id`** : conservé depuis l'en-tête entrant `x-request-id` s'il est
  sûr (≤ 64 caractères `[A-Za-z0-9_.-]`), sinon généré (`req_<uuidv7>`) ;
- un **`trace_id`** : extrait d'un en-tête W3C `traceparent` version `00` valide
  (`00-<trace_id 32 hex>-<span_id 16 hex>-<flags 2 hex>`, identifiants non nuls),
  sinon généré aléatoirement (32 hex). Un nouvel identifiant de span et
  `traceparent` de réponse sont émis.

Les trois en-têtes `x-request-id`, `x-trace-id` et `traceparent` sont renvoyés
dans **toutes** les réponses, y compris les erreurs (4xx/5xx) et les 404.

```bash
curl -i http://127.0.0.1:8081/health/live
# x-request-id: req_019...
# x-trace-id: 4bf92f3577b34da6a3ce929d0e0e4736
# traceparent: 00-4bf92f3577b34da6a3ce929d0e0e4736-<span>-01

curl -i -H 'traceparent: 00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01' \
  http://127.0.0.1:8081/health/live
```

## 3. Logs structurés JSON

Le subscriber `tracing` émet une ligne JSON par événement (`flatten_event`,
`RUST_LOG` pour le filtre, `info` par défaut). Chaque requête produit :

```json
{"timestamp":"...","level":"INFO","message":"http_request","request_id":"req_...","trace_id":"...","method":"GET","route":"/health/live","status":200,"duration_ms":0.42,"target":"socle::observability"}
```

Champs journalisés : identifiants de corrélation, méthode, **motif de route**
(`MatchedPath`, ou `other` pour une URL inconnue), statut, durée. Ne sont
**jamais** journalisés : en-têtes (dont `Authorization`, cookies), corps de
requête, query string, URL brute, paramètres de connexion, secrets, PII.

Les échecs de readiness émettent `readiness_check_failed` avec `request_id`,
`trace_id` et le nom du contrôle (`database`, `migrations`, `redis`,
`storage`), sans détail de configuration.

Les garde-fous réseau (US-04-05) émettent, sans IP ni jeton :

- `rate_limit_exceeded` (`WARN`) : `request_id`, `trace_id`, `route`, `classe`,
  `dimension` (`ip`, `ip_failures`, `user`, `tenant`), `retry_after_secondes` ;
- `rate_limit_unavailable` (`WARN`) : `request_id`, `trace_id`, `route`,
  `classe`, `error` (backend Redis indisponible, échec ouvert) ;
- `request_timeout` (`WARN`) : `request_id`, `trace_id`, `route`, `timeout_ms`.

Le worker écrit une ligne par événement de la file, avec `event_id`, `tenant_id`,
`event_type` et la tentative ou le motif, jamais le contenu : `evenement_traite` et
`evenement_reporte` (`INFO`), `evenement_a_reprendre` (`WARN`), `evenement_abandonne`
(`ERROR`, après huit tentatives).

### Journal d'audit distinct des logs techniques (US-18-01)

Le **journal d'audit métier** est une table séparée (`audit_events`), sous RLS,
soumise à la permission `audit.read` et append-only (voir
[`docs/security/journal-audit.md`](../security/journal-audit.md)). Le middleware
`observe` calcule l'adresse IP cliente validée (`x-forwarded-for` de confiance,
puis `x-real-ip`, puis `ConnectInfo` du pair TCP) et le libellé d'appareil
(`iam::libelle_appareil` de l'agent utilisateur) et les place dans
`RequestContext` **uniquement** pour les entrées d'audit
(`audit_events.ip_address`, `audit_events.device`). Ces deux valeurs ne sont
**jamais** journalisées dans les logs techniques JSON décrits ci-dessus ; la
corrélation entre un événement d'audit et la ligne de log passe par
`request_id` / `trace_id`.

## 4. Mesures (`GET /metrics`)

Format texte Prometheus 0.0.4 (`text/plain; version=0.0.4; charset=utf-8`).
Aucune requête `/metrics` n'est comptée (évite l'auto-inflation) et aucun label
à forte cardinalité n'est utilisé (pas d'URL brute). Règles d'alerte, seuils et
procédures : [`alertes.md`](alertes.md).

### 4.1 Compteurs tenus par l'API

Une méthode HTTP inventée par un visiteur compte sous `OTHER`, une adresse inconnue
sous `other`, un type de saisie inconnu sous `other` : le nombre de séries reste borné.

| Métrique | Type | Labels | Usage |
|---|---|---|---|
| `http_requests_total` | compteur | `method`, `route`, `status` | débit par route et statut |
| `http_errors_total` | compteur | `method`, `route`, `status` | erreurs (statut ≥ 400) |
| `http_request_duration_seconds_bucket{le=...}` | histogramme | `method`, `route`, `le` | latence (bornes 5 ms → 5 s + `+Inf`, dont 300 et 800 ms, les budgets de NFR-001) |
| `http_request_duration_seconds_sum` / `_count` | histogramme | `method`, `route` | moyenne et comptage |
| `rate_limit_exceeded_total` | compteur | `dimension` (`ip`, `ip_failures`, `user`, `tenant`), `route` | refus `429` par la limitation de débit (US-04-05) |
| `rate_limit_unavailable_total` | compteur | `classe` (`auth`, `export`, `api`) | impossibilité de joindre le backend de limitation (échec ouvert) |
| `request_timeouts_total` | compteur | `route` | requêtes interrompues par le délai maximal (`504`) |
| `sync_mutations_total` | compteur | `type` (`attendance.record`, `mark.record`, `other`), `result` (`applied`, `duplicate`, `conflict`, `rejected`) | saisies hors ligne reçues, comptées une fois le lot validé |
| `account_emails_total` | compteur | `result` (`sent`, `failed`) | e-mails partis de l'API : invitation, vérification, mot de passe oublié. Ceux des notifications passent par la file |

Les refus `429` et `504` sont aussi comptés dans `http_requests_total` et
`http_errors_total` (statut ≥ 400) ; les métriques des garde-fous détaillent la
cause et la dimension. Voir [`garde-fous-reseau.md`](garde-fous-reseau.md).

Latence p95/p99 : `histogram_quantile(0.95, sum by (le, route) (rate(http_request_duration_seconds_bucket[5m])))`.

### 4.2 Base, file du worker et sauvegarde

`/metrics` n'interroge jamais la base. Une tâche de l'API refait un relevé toutes les
15 secondes et `/metrics` montre le dernier ; elle a sa propre connexion, en plus des
`API_DB_MAX_CONNECTIONS` de la réserve.

| Mesure (jauge) | Étiquettes | Sens |
|---|---|---|
| `db_pool_connections` | `state` (`used`, `idle`) | connexions ouvertes par cette instance, lues sans requête |
| `db_pool_max_connections` | | connexions que cette instance peut ouvrir |
| `db_up` | | la base répond (1) ou elle est en panne (0) |
| `db_probe_duration_seconds` | | temps de réponse d'une requête témoin vide |
| `db_server_connections`, `db_server_max_connections` | | serveur PostgreSQL entier, connexions réservées à l'administration déduites |
| `db_wal_archive_age_seconds` | | âge du dernier journal archivé, donc perte en cas de restauration ; absente si `archive_mode` est coupé |
| `outbox_events` | `event_type`, `status` (`pending`, `retrying`, `processing`, `dead`) | événements non traités : en attente, en échec et à reprendre, en cours, abandonnés |
| `outbox_oldest_due_age_seconds` | `event_type` | retard du plus ancien événement prêt et non pris |
| `outbox_oldest_event_age_seconds` | `event_type` | âge du plus ancien événement ni traité ni abandonné |
| `worker_heartbeat_age_seconds` | | temps depuis le dernier passage d'un worker sur la file ; `+Inf` s'il n'y en a jamais eu |

- `event_type` vaut `notification.created`, `document.upload_requested`,
  `document.uploaded`, `report.export_requested` ou `other`. Un nouveau type s'ajoute à
  `TYPES` (`exploitation.rs`), sinon il compte sous `other` : c'est le cas de la copie des
  données d'une école, `school.data_export_requested`.
- Une base en panne donne `db_up 0` au relevé suivant, donc en vingt secondes au plus. Les
  autres mesures lues en base disparaissent alors : un 0 ferait croire que tout va bien. Un
  relevé de plus d'une minute n'est plus montré.
- `app_rw` ne lit pas `outbox_events`. `outbox_mesurer()` et `worker_dernier_battement()`,
  des fonctions `SECURITY DEFINER` refusées à tout autre rôle, ne lui rendent que des totaux,
  toutes écoles réunies, sans école ni contenu.
- Le worker bat toutes les 15 secondes (`worker_battre()`), seulement s'il vient de lire la
  file : un processus vivant qui ne la lit plus compte comme arrêté.

```bash
curl http://127.0.0.1:8081/metrics
```

### 4.3 Tâches horaires du worker

À son démarrage puis toutes les heures, chaque worker fait ce qui suit, dans cet ordre. Tout
se rejoue sans effet : plusieurs workers ne se gênent pas. Une tâche en échec laisse passer
les suivantes et reprend l'heure d'après. **Aucune mesure ne la signale : seul le journal le
dit**, en `ERROR`.

| Ce qui est fait | S'il y a eu quelque chose à faire | En cas d'échec |
|---|---|---|
| Effacer les événements de la file traités depuis plus de 30 jours | `outbox_purge` | `outbox_purge_impossible` |
| Renouveler, facturer, relancer, suspendre ou clore les abonnements à échéance | `abonnements_echeances` (à chaque passage) | `abonnements_echeances_impossibles` |
| Prévenir les familles d'une échéance proche ou dépassée | `factures_en_retard_signalees` | `factures_en_retard_impossibles` ; `retards_non_signales` pour une seule école |
| Clore les affectations arrivées à leur fin, ouvrir celles dont le jour est venu | rien | `affectations_impossibles` ; `affectations_non_accordees` pour une seule école |
| Signaler les contrats qui se terminent dans les 60 jours sans contrat suivant | `contrats_a_terme_signales` | `contrats_a_terme_impossibles` ; `contrats_non_signales` pour une seule école |
| Retirer les téléphones dont la session est échue | `telephones_echus_retires` | `telephones_echus_impossibles` |
| Compter les messages aux téléphones sur 24 heures, par plateforme | `telephones_sur_un_jour` | `telephones_mesures_impossibles` |
| Effacer les demandes d'inscription d'école, 90 jours après la réponse de la plateforme | `demandes_ecole_effacees` | `demandes_ecole_impossibles` |
| Effacer les fichiers des gros exports, après 7 jours | `exports_echus_effaces` | `exports_echus_impossibles` |
| Effacer les fichiers des copies d'école, après 7 jours | `copies_echues_effacees` | `copies_echues_impossibles` |
| Effacer les fichiers des documents supprimés depuis `DOCUMENTS_CONSERVATION_JOURS` et des envois jamais confirmés depuis 24 heures, 200 de chaque par école et par passage | `documents_effaces` | `documents_menage_impossible` |

Les trois dernières attendent que le stockage (`S3_*`) soit réglé. Ce que chaque effacement
laisse : [`donnees-d-une-ecole.md`](donnees-d-une-ecole.md) § 6.

## 5. Health checks

| Endpoint | Rôle | Contenu | Statut |
|---|---|---|---|
| `GET /health/live` | processus vivant (liveness) | `{"status":"ok"}` | 200 toujours si le serveur répond |
| `GET /health/ready` | prêt à recevoir du trafic | `status`, `checks: {database, migrations, redis, storage}`, `request_id`, `trace_id` | 200 si tous les contrôles configurés sont `ok` ou `not_configured` ; 503 si un contrôle échoue (`error`, `pending`) |
| `GET /health/live/db` | sonde technique locale | `status`, `database` | 200 / 503 |

Contrôles de `/health/ready` (timeout 2 s chacun) :

- **database** : `SELECT 1` sur le pool PostgreSQL ;
- **migrations** : nombre de migrations appliquées avec succès dans
  `_sqlx_migrations` ≥ nombre de migrations embarquées (`pending` sinon) ;
- **redis** : `PING` RESP sur `REDIS_URL` (attendu `+PONG`) — `not_configured`
  si la variable est absente ;
- **storage** : connexion TCP à `S3_ENDPOINT` (port 80/443 par défaut) —
  `not_configured` si la variable est absente.

Les réponses ne contiennent ni chaîne de connexion, ni hôte, ni secret. Un
échec ne renvoie au client qu'un statut par contrôle et les identifiants de
corrélation ; le détail est dans les logs serveur via `trace_id`.

## 6. Relier une erreur serveur à une trace

1. Le client reçoit `x-request-id` et `x-trace-id` (et l'enveloppe d'erreur
   standard architecture § 9.2 inclut `request_id` / `trace_id` pour les
   handlers métier).
2. Toute réponse 5xx produit un log niveau `ERROR` `http_request` contenant
   `request_id`, `trace_id`, `method`, `route`, `status`, `duration_ms`.
3. Rechercher dans les logs :

```bash
# Exemple avec jq sur une sortie JSON du processus API
... | jq 'select(.trace_id == "4bf92f3577b34da6a3ce929d0e0e4736")'
... | jq 'select(.request_id == "req_...")'
```

4. `GET /health/ready` en 503 inclut dans son corps le `request_id` et le
   `trace_id` de la requête, identiques aux en-têtes de réponse et aux logs
   `readiness_check_failed`.

## 7. Vérification locale

```bash
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
# Avec les services Docker démarrés et migrate exécuté :
cargo test --workspace --all-targets -- --include-ignored
cargo run -p api
curl -i http://127.0.0.1:8081/health/live
curl -i http://127.0.0.1:8081/health/ready
curl http://127.0.0.1:8081/metrics
```

## 8. Limites connues

- **Compteurs en mémoire** par processus : perdus au redémarrage et non agrégés entre
  instances ; c'est à la collecte de les additionner. Les mesures lues en base sont les
  mêmes sur toutes les instances.
- **Traces** : propagation W3C et corrélation par identifiants livrées ; pas
  encore d'exportateur OTel ni de spans internes.
- **Redis / stockage** : contrôles légers (PING RESP et connexion TCP) — pas
  encore de requête S3 authentifiée ni de vérification de bucket.
- **Logs** : sortie standard JSON. Terraform les envoie à CloudWatch, `/saas/<environnement>/<service>`,
  gardés 30 jours en staging et 90 en production ; rien n'y est encore créé
  ([`infrastructure.md`](infrastructure.md)).
- **Tâches horaires** : leur échec n'a ni mesure ni alerte (§ 4.3).
- **Alertes** : règles et tableau de bord prêts (`infra/alertes/`), pas encore chargés :
  il n'y a ni environnement ni outil de surveillance ([`alertes.md`](alertes.md), § 1).
