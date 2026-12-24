# Runbook — Garde-fous réseau et sécurité

> Story : **US-04-05** — Appliquer les garde-fous réseau et sécurité.
> Références : FR-API-006 ; architecture § 9.5 (limitation de débit, tailles
> maximales, timeouts, réponses `429` avec `Retry-After`) et § 13.1 (force
> brute, XSS / CSP stricte, déni de service).
> Aucune donnée personnelle ni secret n'est journalisé par ces contrôles (IP
> hachée SHA-256 dans les clés Redis, aucun jeton ni en-tête dans les logs).

## 1. Périmètre livré

| Contrôle | Implémentation | Emplacement |
|---|---|---|
| Limiteur Redis à fenêtre fixe | `INCR` + `EXPIRE` (60 s) + `TTL` pour `Retry-After` | `backend/crates/tenant-db/src/rate_limit.rs` |
| Middleware transversal | limitation, en-têtes, délai maximal | `backend/crates/socle/src/garde_fous.rs` |
| Limiteur mémoire (dév/tests) | compteur à fenêtre fixe par processus si `REDIS_URL` absent | `backend/crates/socle/src/garde_fous.rs` |
| Taille maximale de corps | `DefaultBodyLimit::max(API_MAX_BODY_BYTES)` → `413` | `backend/crates/api/src/main.rs` |
| Métriques des dépassements | `/metrics` (Prometheus texte) | `backend/crates/socle/src/metrics.rs` |
| Tests HTTP | 9 tests hors ligne + 1 test Redis (`#[ignore]` → CI) | `backend/crates/socle/src/garde_fous_tests.rs` |
| Tests Redis | 5 tests unitaires faux Redis + 1 test Redis réel | `backend/crates/tenant-db/src/rate_limit.rs`, `tests/rate_limit_integration.rs` |

L'ordre des couches (de l'intérieur vers l'extérieur) est : taille maximale de
corps → garde-fous → observabilité (`request_id` / `trace_id`, métriques,
journal JSON). Les refus `413`, `429` et `504` portent donc les identifiants de
corrélation, les en-têtes de sécurité et sont comptés dans les métriques HTTP.

## 2. Limitation de débit

### 2.1 Classes de routes et limites par défaut (fenêtre 60 s)

| Classe | Routes | IP / min | Utilisateur / min | Tenant / min |
|---|---|---|---|---|
| `auth` | `/api/v1/auth/*` (sauf `session`, `sessions`, `mfa`) et `/api/v1/invitations/accept` | `API_RATE_LIMIT_AUTH_PER_MINUTE` (30) | ×1 (30) | ×4 (120) |
| `export` | `/api/v1/audit/events/export` | ×6 (60) | `API_RATE_LIMIT_EXPORT_PER_MINUTE` (10) | ×3 (30) |
| `api` | toutes les autres routes API, y compris les URL inconnues (`other`) | `API_RATE_LIMIT_API_PER_MINUTE` (300) | ×1 (300) | ×2 (600) |

Routes **exemptées** : `/health/live`, `/health/live/db`, `/health/ready`,
`/version`, `/metrics` (sondes et supervision). Les lectures `GET
/api/v1/auth/session`, `GET /api/v1/auth/sessions` et `GET /api/v1/auth/mfa`
sont classées `api` (elles sont appelées à chaque page), les autres routes
`/api/v1/auth/*` (connexion, rafraîchissement, MFA, step-up, mot de passe,
vérification d'e-mail, déconnexion, bascule) sont classées `auth`.

### 2.2 Dimensions et clés Redis

Pour chaque requête classée, les dimensions suivantes sont vérifiées dans
l'ordre **IP**, **utilisateur**, **tenant** (premier refus gagnant) :

| Dimension | Clé Redis | Source |
|---|---|---|
| IP | `rl:ip:{sha256(ip)}:{classe}` | `x-forwarded-for` / `x-real-ip` validés (`iam::extraire_ip_client`), sinon `ConnectInfo<SocketAddr>` |
| Utilisateur | `rl:user:{user_id}:{classe}` | jeton `Bearer` vérifié en signature (`sub`), sans lecture en base |
| Tenant | `rl:tenant:{tenant_id}:{classe}` | jeton `Bearer` vérifié en signature (`tenant_id`) |

- L'adresse IP est **hachée SHA-256** : aucune IP brute n'est stockée dans Redis.
- Sans jeton d'accès valide, seule la dimension IP s'applique (le handler
  revalide ensuite la session en base).
- Les clés sont validées avant toute commande Redis : préfixe `rl:`,
  caractères `[A-Za-z0-9:_.-]`, longueur ≤ 192.
- Fenêtre fixe : au premier incrément (`INCR` = 1) la clé reçoit `EXPIRE 60` ;
  au-delà de la limite, `TTL` fournit le `Retry-After` (une expiration absente
  est reposée).

### 2.3 Réponse de dépassement

```http
HTTP/1.1 429 Too Many Requests
Retry-After: 42
Content-Type: application/json
x-request-id: req_019...
x-trace-id: 4bf92f3577b34da6a3ce929d0e0e4736
x-content-type-options: nosniff
x-frame-options: DENY
...

{"code":"TOO_MANY_REQUESTS","message":"Trop de requêtes. Réessayez dans quelques instants.","details":[],"request_id":"req_...","trace_id":"..."}
```

`Retry-After` est un nombre entier de secondes (1 à 60) jusqu'à la fin de la
fenêtre courante.

### 2.4 Observabilité des dépassements

- Métrique `rate_limit_exceeded_total{dimension="ip|user|tenant",route="<motif>"}`
  incrémentée à chaque refus (route issue du `MatchedPath`, jamais de l'URL brute).
- Log JSON niveau `WARN` `rate_limit_exceeded` : `request_id`, `trace_id`,
  `route`, `classe`, `dimension`, `retry_after_secondes` — **sans** IP ni jeton.
- **Échec ouvert** : si Redis est indisponible (connexion refusée, délai de 5 s
  dépassé, réponse invalide), la requête **passe** (Redis reste non autoritaire,
  ADR-005) et l'incident est observé :
  - métrique `rate_limit_unavailable_total{classe="auth|export|api"}` ;
  - log JSON niveau `WARN` `rate_limit_unavailable` : `request_id`, `trace_id`,
    `route`, `classe`, `error` (message Redis sans mot de passe).
- Sans `REDIS_URL`, l'API démarre avec un limiteur **en mémoire par processus**
  (journal de niveau `WARN` au démarrage) : développement local et tests
  uniquement, compteurs non partagés entre instances et perdus au redémarrage.

## 3. En-têtes de sécurité

Appliqués à **toutes** les réponses (succès, `4xx`, `5xx`, `429`, `504`, `413`,
404 de route inconnue, `/metrics` et sondes comprises) :

| En-tête | Valeur |
|---|---|
| `x-content-type-options` | `nosniff` |
| `x-frame-options` | `DENY` |
| `referrer-policy` | `no-referrer` |
| `content-security-policy` | `default-src 'none'; frame-ancestors 'none'; base-uri 'none'` |
| `permissions-policy` | `camera=(), microphone=(), geolocation=()` |
| `cache-control` | `no-store` |
| `strict-transport-security` | `max-age=31536000; includeSubDomains` — **uniquement** si la requête arrive en HTTPS (`x-forwarded-proto: https` posé par le terminateur TLS, ou schéma `https`) |

## 4. Délai maximal de traitement

- `API_REQUEST_TIMEOUT_SECONDS` (défaut **30 s**, bornes 1 à 300 s) : au-delà,
  la requête est interrompue et la réponse est
  `504 {"code":"REQUEST_TIMEOUT","message":"Le délai de traitement de la requête est dépassé.", ...}`
  avec `request_id` / `trace_id` et les en-têtes de sécurité.
- Observabilité : métrique `request_timeouts_total{route="<motif>"}` et log
  JSON niveau `WARN` `request_timeout` (`request_id`, `trace_id`, `route`,
  `timeout_ms`).
- La lecture du corps, l'exécution du handler et la requête PostgreSQL sont
  couvertes par le délai global de la requête.

## 5. Taille maximale de requête

- `API_MAX_BODY_BYTES` (défaut **1 048 576** = 1 Mio, bornes 1 à 10 485 760 = 10 Mio).
- Appliquée par `DefaultBodyLimit` d'Axum : un corps dépassant la limite obtient
  `413 Payload Too Large` (enveloppe d'erreur standard Axum) avec les en-têtes
  de sécurité et de corrélation.
- La limite de **lot de synchronisation** mobile (hors API HTTP actuelle) devra
  respecter la même borne lorsqu'elle sera livrée.

## 6. Configuration (environnement)

| Variable | Défaut | Bornes | Effet |
|---|---|---|---|
| `API_RATE_LIMIT_AUTH_PER_MINUTE` | 30 | 1 à 10 000 | base de la classe `auth` (IP = utilisateur = base, tenant = ×4) |
| `API_RATE_LIMIT_EXPORT_PER_MINUTE` | 10 | 1 à 10 000 | base de la classe `export` (utilisateur = base, IP = ×6, tenant = ×3) |
| `API_RATE_LIMIT_API_PER_MINUTE` | 300 | 1 à 100 000 | base de la classe `api` (IP = utilisateur = base, tenant = ×2) |
| `API_REQUEST_TIMEOUT_SECONDS` | 30 | 1 à 300 | délai maximal de traitement d'une requête |
| `API_MAX_BODY_BYTES` | 1048576 | 1 à 10485760 | taille maximale du corps de requête |
| `REDIS_URL` | (vide) | `redis://…` | active le limiteur Redis distribué ; vide → limiteur mémoire par processus (développement uniquement) |

Une valeur invalide (non numérique, hors bornes) fait échouer le démarrage de
l'API avec un message explicite, sans valeur secrète. Valeurs de développement
factices dans `.env.example` ; en staging/production, valeurs fournies par
l'environnement (Secrets Manager / OIDC, voir
[`secrets-supply-chain.md`](secrets-supply-chain.md)).

## 7. Vérification locale

```bash
cd backend
cargo fmt --all --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
# Avec Redis démarré (docker compose up -d) :
cargo test --workspace --all-targets --offline -- --include-ignored
```

```bash
# En-têtes de sécurité
curl -i http://127.0.0.1:8081/health/live
curl -i -H 'x-forwarded-proto: https' http://127.0.0.1:8081/health/live

# Refus 429 + Retry-After (limite auth abaissée : API_RATE_LIMIT_AUTH_PER_MINUTE=2)
for i in 1 2 3; do
  curl -s -o /dev/null -D - -X POST -H 'content-type: application/json' \
    -H 'x-forwarded-for: 203.0.113.9' -d '{}' \
    http://127.0.0.1:8081/api/v1/auth/login | grep -Ei 'HTTP/|retry-after'
done

# Métriques des garde-fous
curl -s http://127.0.0.1:8081/metrics | grep -E 'rate_limit_|request_timeouts_'
```

## 8. Limites connues

- **Fenêtre fixe** (et non glissante) : un client peut franchir deux fois la
  limite à cheval sur deux fenêtres ; suffisant pour le socle, à durcir
  (fenêtre glissante / jeton seau) si un abus ciblé est constaté.
- **IP de confiance** : `x-forwarded-for`/`x-real-ip` ne sont retenus que si
  l'adresse est un IP valide ; seule la chaîne la plus à droite est considérée
  par `iam::extraire_ip_client`. En production, l'API doit rester derrière le
  terminateur TLS/ALB qui écrase ces en-têtes ; sans proxy de confiance, seule
  `ConnectInfo` (adresse du pair TCP) est fiable.
- **Redis non autoritaire** : en cas d'indisponibilité Redis, la limitation de
  débit est suspendue (échec ouvert) ; l'alerte doit porter sur
  `rate_limit_unavailable_total`. Le limiteur Redis utilise le client RESP2
  minimal du socle (sans TLS `rediss://` ni pool).
- **Quotas globaux** : les limites sont globales par classe de route, pas
  encore ajustées par endpoint individuel ni par plan d'abonnement ; les
  tentatives de connexion disposent en plus de leur limitation progressive
  `login_throttles` (US-02-02).
- **Taille de lot de synchronisation mobile** : pas encore d'endpoint de
  synchronisation ; la limite `API_MAX_BODY_BYTES` s'appliquera à sa livraison
  avec une borne dédiée si nécessaire.
- **En-têtes de sécurité** : pas de `Cross-Origin-*` ni de CSP adaptée à des
  réponses HTML (l'API ne sert que du JSON ; le web Next.js a sa propre CSP
  dans `web/`). Les métriques restent en mémoire par processus (voir
  [`observability.md`](observability.md) § 8).
- **Proxys de confiance** : `x-forwarded-proto` est pris tel quel pour HSTS ;
  en production le terminateur TLS/ALB écrase cet en-tête.
