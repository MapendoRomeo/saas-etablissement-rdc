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
| Taille maximale de corps | `DefaultBodyLimit::max(API_MAX_BODY_BYTES)` → `413` | `backend/crates/socle/src/lib.rs` |
| Métriques des dépassements | `/metrics` (Prometheus texte) | `backend/crates/socle/src/metrics.rs` |
| Adresse du visiteur | lue une fois par requête, `RequestContext::ip` | `backend/crates/socle/src/observability.rs`, `backend/crates/iam/src/appareil.rs` |
| Tests HTTP | hors ligne ; un avec PostgreSQL et un avec Redis (`#[ignore]` → CI) | `backend/crates/socle/src/garde_fous_tests.rs` |
| Tests Redis | contre un faux Redis, puis un vrai | `backend/crates/tenant-db/src/rate_limit.rs`, `tests/rate_limit_integration.rs` |

L'ordre des couches (de l'intérieur vers l'extérieur) est : taille maximale de
corps → garde-fous → observabilité (`request_id` / `trace_id`, métriques,
journal JSON). Les refus `413`, `429` et `504` portent donc les identifiants de
corrélation, les en-têtes de sécurité et sont comptés dans les métriques HTTP.

## 2. Limitation de débit

### 2.1 Classes de routes et limites par défaut (fenêtre 60 s)

Une école entière, ou les milliers d'abonnés d'un opérateur mobile, n'ont souvent
qu'une adresse publique. **Avec une session valide, on compte donc la personne et
son établissement, jamais l'adresse.** L'adresse n'est comptée que sans session.

| Classe | Routes | Adresse / min, sans session | Personne / min | Établissement / min |
|---|---|---|---|---|
| `auth` | `/api/v1/auth/*` (sauf `session`, `sessions`, `mfa`) et `/api/v1/invitations/accept` | `API_RATE_LIMIT_AUTH_IP_PER_MINUTE` (600) | `API_RATE_LIMIT_AUTH_PER_MINUTE` (30) | ×20 (600) |
| `export` | `/api/v1/audit/events/export`, `/api/v1/reports/{report}/export` et `/exports`, `/api/v1/finance/balances/export`, `/api/v1/report-cards/generate` et `/pdf` (une classe), `/api/v1/payroll/runs/{id}/calculate` et `/payslips/pdf` | ×6 (60) | `API_RATE_LIMIT_EXPORT_PER_MINUTE` (10) | ×3 (30) |
| `api` | toutes les autres routes API, y compris les URL inconnues (`other`) | `API_RATE_LIMIT_API_PER_MINUTE` (300) | ×1 (300) | ×20 (6 000) |

Routes **exemptées** : `/health/live`, `/health/live/db`, `/health/ready`,
`/version`, `/metrics` (sondes et supervision). Les lectures `GET
/api/v1/auth/session`, `GET /api/v1/auth/sessions` et `GET /api/v1/auth/mfa`
sont classées `api` (elles sont appelées à chaque page), les autres routes
`/api/v1/auth/*` (connexion, rafraîchissement, MFA, step-up, mot de passe,
vérification d'e-mail, déconnexion, bascule) sont classées `auth`.

**Secrets faux.** Sans session, un mot de passe, un second facteur, un jeton de
réinitialisation, d'invitation ou de remplacement du second facteur refusé compte en
plus contre une petite limite : `API_RATE_LIMIT_AUTH_PER_MINUTE` (30) échecs par minute
et par adresse. Une fois atteinte, les cinq routes qui reçoivent ces secrets
(`auth/login`, `auth/mfa/verify`, `auth/reset-password`, `auth/mfa/replacement`,
`invitations/accept`) répondent `429` à l'adresse jusqu'à la fin de la fenêtre ; les
autres, prolongation de session comprise, continuent. Une connexion réussie ne compte
pas : cent personnes d'une même école se connectent dans la même minute. Huit essais au
plus sont évalués à la fois pour une adresse, les suivants attendent leur tour. Le frein
propre à chaque compte (`login_throttles`, US-02-02) s'ajoute et ne change pas.

**Routes ouvertes à tous.** Sans compte, deux gestes ont en plus leur propre limite par
adresse, sur une heure :

| Route | Limite par adresse et par heure | Clé |
|---|---|---|
| `POST /api/v1/school-applications` | 5 | `demandes-ecole` |
| `POST /api/v1/school-applications/resend` | 5 | `suivi-ecole` |
| `GET /api/v1/report-card-verifications/{code}` | 120 | `verifier-bulletin` |

### 2.2 Dimensions et clés Redis

Avec une session, l'**utilisateur** puis le **tenant** sont vérifiés ; sans
session, l'**adresse**, puis ses échecs (premier refus gagnant) :

| Dimension | Clé Redis | Source |
|---|---|---|
| IP | `rl:ip:{sha256(ip)}:{classe}` | adresse du visiteur (§ 2.5) |
| Échecs | `rl:ip:{sha256(ip)}:auth-echecs` | même adresse ; lue avant l'essai, comptée après un refus |
| Route ouverte à tous | `rl:ip:{sha256(ip)}:{clé}` | même adresse ; fenêtre d'une heure |
| Utilisateur | `rl:user:{user_id}:{classe}` | jeton `Bearer` vérifié en signature (`sub`), sans lecture en base |
| Tenant | `rl:tenant:{tenant_id}:{classe}` | jeton `Bearer` vérifié en signature (`tenant_id`) |

Un lien de téléchargement signé (`GET /api/v1/downloads/{token}`) se compte comme la session
qui l'a demandé.

- L'adresse IP est **hachée SHA-256** : aucune IP brute n'est stockée dans Redis.
- Un jeton d'accès expiré ou mal signé vaut une absence de session (le handler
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

`Retry-After` est un nombre entier de secondes jusqu'à la fin de la fenêtre courante : 60 au
plus, 3 600 pour les routes ouvertes à tous.

### 2.4 Observabilité des dépassements

- Métrique `rate_limit_exceeded_total{dimension="ip|ip_failures|user|tenant",route="<motif>"}`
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

### 2.5 Adresse du visiteur

La même adresse sert aux limites, à la liste des appareils et au journal d'audit.
`API_TRUSTED_PROXY_HOPS` donne le nombre de mandataires de confiance devant l'API :

- `0` (défaut, développement) : l'adresse du pair TCP. Aucun en-tête n'est lu.
- `n` : la `n`-ième adresse de `X-Forwarded-For` **en partant de la droite**, celle
  qu'écrit le dernier mandataire de confiance. Si ce rang manque ou ne porte pas une
  adresse, celle du pair TCP.

`X-Real-IP` n'est jamais lu. Le site transmet `X-Forwarded-For` tel qu'il l'a reçu,
sans y ajouter son adresse, sur tous ses appels (`web/src/lib/auth/appel-api.ts`).

**Derrière un répartiteur AWS (ALB) : `API_TRUSTED_PROXY_HOPS=1`.** La valeur vaut
pour les deux chemins, car un seul répartiteur écrit l'adresse du visiteur :

| Chemin | Dernière adresse reçue par l'API |
|---|---|
| Téléphone → ALB → API | celle du téléphone |
| Navigateur → ALB → site → API | celle du navigateur |

Conditions :

- `API_URL` du site désigne l'adresse **interne** de l'API, sans repasser par un
  répartiteur : sinon la dernière adresse serait celle du site, pour tout le monde ;
- le nombre de mandataires est le même sur les deux chemins. Avec CloudFront devant
  les deux répartiteurs, la valeur est `2` ; devant un seul, elle ne convient plus ;
- les groupes de sécurité n'ouvrent le site qu'à son répartiteur, et l'API qu'au
  sien et au site ;
- sur l'ALB, garder `routing.http.xff_header_processing.mode` à `append` et
  `routing.http.xff_client_port.enabled` à `false`, leurs valeurs par défaut.

Vérification après un déploiement : se connecter depuis un téléphone puis depuis un
navigateur, et comparer l'adresse affichée dans « Sessions et appareils » à
l'adresse publique de chacun.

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
| `cache-control` | `no-store` ; seule exception, une réponse qui porte exactement `private, no-cache` la garde (logo, signature et photos des élèves : le navigateur les revérifie par `ETag` au lieu de les retélécharger) |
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
  `413`, au format d'erreur habituel (`PAYLOAD_TOO_LARGE`) sur les routes métier, avec
  les en-têtes de sécurité et de corrélation.
- Un envoi de saisies hors ligne (`POST /api/v1/sync/push`) suit la même borne, avec cent
  saisies au plus.

## 6. Configuration (environnement)

| Variable | Défaut | Bornes | Effet |
|---|---|---|---|
| `API_TRUSTED_PROXY_HOPS` | 0 | 0 à 10 | mandataires de confiance devant l'API (§ 2.5) ; `1` derrière un ALB |
| `API_RATE_LIMIT_AUTH_PER_MINUTE` | 30 | 1 à 10 000 | classe `auth` : secrets faux par adresse, demandes par personne (tenant = ×20) |
| `API_RATE_LIMIT_AUTH_IP_PER_MINUTE` | 600 | 1 à 100 000 | classe `auth` : demandes sans session par adresse, réussies comprises ; jamais moins que la précédente |
| `API_RATE_LIMIT_EXPORT_PER_MINUTE` | 10 | 1 à 10 000 | base de la classe `export` (utilisateur = base, IP = ×6, tenant = ×3) |
| `API_RATE_LIMIT_API_PER_MINUTE` | 300 | 1 à 100 000 | base de la classe `api` (IP = utilisateur = base, tenant = ×20) |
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

# Refus 429 + Retry-After au 3e échec (limite abaissée : API_RATE_LIMIT_AUTH_PER_MINUTE=2)
for i in 1 2 3; do
  curl -s -o /dev/null -D - -X POST -H 'content-type: application/json' \
    -d '{"email":"essai@exemple.cd","password":"au hasard"}' \
    http://127.0.0.1:8081/api/v1/auth/login | grep -Ei 'HTTP/|retry-after'
done

# Métriques des garde-fous
curl -s http://127.0.0.1:8081/metrics | grep -E 'rate_limit_|request_timeouts_'
```

## 8. Limites connues

- **Fenêtre fixe** (et non glissante) : un client peut franchir deux fois la
  limite à cheval sur deux fenêtres ; suffisant pour le socle, à durcir
  (fenêtre glissante / jeton seau) si un abus ciblé est constaté.
- **Adresse du visiteur** : elle ne vaut que ce que vaut le réseau devant l'API.
  Les conditions du § 2.5 se vérifient à chaque changement de répartiteur.
- **Limite par établissement** : 6 000 requêtes par minute (classe `api`) pour toutes
  les personnes d'une école réunies, soit vingt personnes à plein régime ou des
  centaines de familles le soir des bulletins. Elle empêche une école de prendre tout
  le service ; à surveiller par `rate_limit_exceeded_total{dimension="tenant"}`.
- **Redis non autoritaire** : en cas d'indisponibilité Redis, la limitation de
  débit est suspendue (échec ouvert) ; l'alerte doit porter sur
  `rate_limit_unavailable_total`. Le limiteur Redis utilise le client RESP2
  minimal du socle (sans TLS `rediss://` ni pool).
- **Quotas globaux** : hors des routes ouvertes à tous, les limites valent par classe de
  route, sans tenir compte de l'offre souscrite.
- **En-têtes de sécurité** : pas de `Cross-Origin-*` ni de CSP adaptée à des
  réponses HTML (l'API ne sert que du JSON ; le web Next.js a sa propre CSP
  dans `web/`). Les métriques restent en mémoire par processus (voir
  [`observability.md`](observability.md) § 8).
- **`x-forwarded-proto`** est pris tel quel : il ne sert qu'à poser HSTS dans la
  réponse. En production l'ALB écrase cet en-tête.
