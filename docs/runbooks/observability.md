# Runbook — Observabilité de base et health checks

> Story : **EN-01-04** — Observabilité de base et health checks (sprint S1).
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
| Santé | `/health/live`, `/health/ready` (+ `/health/live/db` conservé) | `backend/crates/socle/src/health.rs` |
| État partagé | `AppState { pool, readiness, metrics }` | `backend/crates/socle/src/state.rs` |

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
{"timestamp":"...","level":"INFO","message":"http_request","request_id":"req_...","trace_id":"...","method":"GET","route":"/health/live","status":200,"duration_ms":0.42,"target":"api::observability"}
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
  `dimension` (`ip`, `user`, `tenant`), `retry_after_secondes` ;
- `rate_limit_unavailable` (`WARN`) : `request_id`, `trace_id`, `route`,
  `classe`, `error` (backend Redis indisponible, échec ouvert) ;
- `request_timeout` (`WARN`) : `request_id`, `trace_id`, `route`, `timeout_ms`.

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

## 4. Métriques HTTP (`GET /metrics`)

Format texte Prometheus 0.0.4 (`text/plain; version=0.0.4; charset=utf-8`).
Aucune requête `/metrics` n'est comptée (évite l'auto-inflation) et aucun label
à forte cardinalité n'est utilisé (pas d'URL brute).

| Métrique | Type | Labels | Usage |
|---|---|---|---|
| `http_requests_total` | compteur | `method`, `route`, `status` | débit par route et statut |
| `http_errors_total` | compteur | `method`, `route`, `status` | erreurs (statut ≥ 400) |
| `http_request_duration_seconds_bucket{le=...}` | histogramme | `method`, `route`, `le` | latence (bornes 5 ms → 5 s + `+Inf`) |
| `http_request_duration_seconds_sum` / `_count` | histogramme | `method`, `route` | moyenne et comptage |
| `rate_limit_exceeded_total` | compteur | `dimension` (`ip`, `user`, `tenant`), `route` | refus `429` par la limitation de débit (US-04-05) |
| `rate_limit_unavailable_total` | compteur | `classe` (`auth`, `export`, `api`) | impossibilité de joindre le backend de limitation (échec ouvert) |
| `request_timeouts_total` | compteur | `route` | requêtes interrompues par le délai maximal (`504`) |

Les refus `429` et `504` sont aussi comptés dans `http_requests_total` et
`http_errors_total` (statut ≥ 400) ; les métriques des garde-fous détaillent la
cause et la dimension. Voir [`garde-fous-reseau.md`](garde-fous-reseau.md).

Latence p95/p99 : `histogram_quantile(0.95, sum by (le, route) (rate(http_request_duration_seconds_bucket[5m])))`.

```bash
curl http://127.0.0.1:8081/metrics
```

## 5. Health checks

| Endpoint | Rôle | Contenu | Statut |
|---|---|---|---|
| `GET /health/live` | processus vivant (liveness) | `{"status":"ok"}` | 200 toujours si le serveur répond |
| `GET /health/ready` | prêt à recevoir du trafic | `status`, `checks: {database, migrations, redis, storage}`, `request_id`, `trace_id` | 200 si tous les contrôles configurés sont `ok` ou `not_configured` ; 503 si un contrôle échoue (`error`, `pending`) |
| `GET /health/live/db` | sonde technique locale S1 | `status`, `database` | 200 / 503 |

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

## 8. Limites connues au sprint S1

- **Métriques en mémoire** par processus : perdues au redémarrage et non
  agrégées entre instances ; l'export OpenTelemetry/CloudWatch est prévu avec
  les métriques métier (S2+).
- **Traces** : propagation W3C et corrélation par identifiants livrées ; pas
  encore d'exportateur OTel ni de spans internes.
- **Redis / stockage** : contrôles légers (PING RESP et connexion TCP) — pas
  encore de requête S3 authentifiée ni de vérification de bucket.
- **Logs** : sortie standard JSON ; collecte et rétention à configurer dans
  l'infrastructure AWS staging (EN-01-03/EN-01-05).
- **Alerting** : seuils et alertes CloudWatch à brancher lors du provisionnement
  staging.
