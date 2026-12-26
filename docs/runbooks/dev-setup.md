# Runbook — Environnement de développement local

> Story : **EN-01-01** — Workspace et environnement local reproductible (sprint S1),
> complété par **US-04-01** (rôle applicatif `app_rw`, `APP_DATABASE_URL`, RLS et
> wrapper `TenantDb`), **US-04-02** (clés et références intra-tenant),
> **US-04-03** (suite de tests d'isolation croisée), **US-02-01** (comptes,
> invitations, appartenances et page web `/activation`), **US-02-02**
> (connexion e-mail et mot de passe, page web `/connexion`), **US-02-03**
> (vérification d'e-mail, page web `/verifier-email`, transport e-mail de
> développement), **US-02-04** (sessions, jetons d'accès et de sélection,
> choix/bascule d'établissement `/connexion/etablissement` et espace
> `/espace`), **US-02-05** (rotation du jeton de rafraîchissement, détection
> de réutilisation, révocation de famille et rafraîchissement transparent BFF)
> et **US-02-06** (liste des sessions et appareils, révocation d'une session
> ou de toutes les autres depuis `/compte/sessions`), **US-02-07**
> (réinitialisation de mot de passe oublié, pages `/mot-de-passe-oublie` et
> `/reinitialiser-mot-de-passe`) et **US-02-08** (MFA TOTP : activation avec
> QR code et clé manuelle, codes de secours, vérification `/connexion/mfa`,
> configuration `/mfa/configuration`, dialogue de step-up) et **US-03-01**
> (catalogue de permissions et rôles système : 106 permissions
> `domaine.action` du PRD § 9.1, 12 rôles système de tenant et 2 rôles SaaS
> séparés, endpoints `GET /api/v1/roles` et `GET /api/v1/permissions`, page
> `/roles` et relais BFF `/api/roles`) et **US-03-02** (rôles personnalisés
> d'établissement : tables métier `custom_roles`/`custom_role_permissions`
> en migration 0013, endpoints `/api/v1/roles/custom…`, pages
> `/roles/personnalises`, `/roles/personnalises/nouveau` et
> `/roles/personnalises/{id}` avec relais BFF `/api/permissions` et
> `/api/roles/custom…`) et **US-03-03** (portées des rôles personnalisés :
> table métier `custom_role_scopes` en migration 0014 sous RLS forcée, module
> de domaine `portee.rs`, filtrage serveur
> `GET /api/v1/roles/custom?scope_type=&scope_id=`, audit
> `iam.role_scope_updated`, sélection de la portée dans l'éditeur web) et
> **US-03-04** (anti-escalade de privilèges : module pur `iam::escalade`,
> contrôle permissions/portée en création et modification de rôle avec
> `403 PRIVILEGE_ESCALATION` et audit `iam.privilege_escalation_refused`,
> `attributable` dans `GET /api/v1/permissions`, permissions non détenues
> désactivées dans l'éditeur web) et **US-03-05** (cycle de vie des
> utilisateurs : migration `0015_iam_cycle_de_vie_membres.sql` avec quatre
> fonctions `SECURITY DEFINER`, endpoints `GET /api/v1/users`,
> `GET /api/v1/users/{user_id}`, `POST …/deactivate`, `POST …/archive`,
> `GET/POST /api/v1/users/{user_id}/sessions[/revoke]`, garde du dernier
> administrateur actif `409 LAST_ACTIVE_ADMIN`, création d'invitation par
> session `Bearer` avec `user.create` et e-mail d'invitation via
> `TransportEmail`, pages `/administration/utilisateurs`,
> `/administration/utilisateurs/inviter` et
> `/administration/utilisateurs/{id}` avec relais BFF `/api/users/**` et
> `POST /api/invitations`) — voir
> [`multi-tenant-rls.md`](multi-tenant-rls.md),
> [`isolation-tests.md`](isolation-tests.md),
> [`iam-auth.md`](iam-auth.md) et
> [`docs/security/roles-permissions.md`](../security/roles-permissions.md).
> Dernière vérification complète : 2026-12-20, Windows 11 (Git Bash), poste de développement.
> Aucun secret réel ne doit être présent dans ce dépôt ni dans les journaux :
> les valeurs de `.env.example` sont réservées au développement local.

## 1. Prérequis

| Outil | Version vérifiée | Rôle |
|---|---|---|
| Docker Desktop (Docker Compose v2) | services sains | PostgreSQL 17, Redis 7, MinIO (S3) |
| Rust (rustup, toolchain stable) | `stable` 1.100.1 | Backend `backend/` |
| Windows : MinGW-w64 (WinLibs) | GCC 16.2.0 | Éditeur de liens et DLL d'exécution des binaires Rust sur Windows (`x86_64-pc-windows-gnu`) |
| Node.js / npm | Node 24.19.0 / npm 11.17.0 | Application web `web/` (Next.js 16, React 19, Tailwind 4) |
| JDK | Temurin 21.0.13 | Build Android |
| Android SDK | `platform-tools`, `platforms;android-37.1`, `build-tools;36.0.0` | Build Android (Gradle 9.9.4 fourni par le wrapper) |
| macOS + Xcode + XcodeGen | — | Application iOS uniquement (non compilable sous Windows) |

### 1.1 Rust sur Windows (Git Bash)

Si Rust n'est pas installé : télécharger `rustup-init.exe` depuis <https://rustup.rs>
et choisir la toolchain `stable-x86_64-pc-windows-gnu`. Le compilateur GNU
nécessite MinGW-w64 (WinLibs) :

```bash
# Exemple d'installation WinLibs (adapter la version) puis, dans chaque terminal Git Bash :
export PATH="$HOME/.cargo/bin:$HOME/mingw64-winlibs/mingw64/bin:$PATH"
rustc --version && cargo --version
```

Sans MinGW dans le `PATH`, la liaison échoue (`dlltool`/`ld` introuvables). Les
binaires compilés (`api.exe`, `worker.exe`) nécessitent aussi les DLL MinGW
dans le `PATH` pour s'exécuter directement.

### 1.2 Node.js

Installer Node.js LTS (≥ 20 ; 24 vérifié). Vérifier avec `node --version`.

### 1.3 JDK et Android SDK (Windows ou Linux/macOS)

```bash
export JAVA_HOME="<chemin>/jdk-21"
export ANDROID_HOME="<chemin>/android-sdk"     # ou ANDROID_SDK_ROOT
export PATH="$JAVA_HOME/bin:$PATH"

sdkmanager --licenses
sdkmanager "platform-tools" "platforms;android-37.1" "build-tools;36.0.0"
```

Le wrapper Gradle (`mobile/android/gradlew`) télécharge Gradle 9.9.4 et les
dépendances au premier build.

### 1.4 iOS

Compilation possible uniquement sous macOS avec Xcode (16+) et XcodeGen — voir
`mobile/ios/README.md`. Aucune vérification de build n'est possible sous Windows.

## 2. Démarrage rapide

```bash
# 1) Configuration locale (le fichier .env n'est jamais commité)
cp .env.example .env

# 2) Services locaux : PostgreSQL (5433), Redis (6379), MinIO (9000 API / 9001 console)
docker compose up -d
docker compose ps            # attendre « healthy » sur les trois services
#    Le premier démarrage du volume crée le rôle applicatif app_rw
#    (scripts/db/init-app-role.sql, sans BYPASSRLS — US-04-01).
#    Pour un volume PostgreSQL déjà existant, une seule fois :
#      docker compose exec -T postgres psql -U saas -d saas_etablissement \
#        < scripts/db/init-app-role.sql
#    et ajouter APP_DATABASE_URL dans .env (ligne présente dans .env.example).

# 3) Backend Rust
cd backend
cargo build --workspace
cargo run -p worker --bin migrate          # applique les migrations SQL (idempotent)
cargo run -p worker --bin seed-demo        # crée le tenant « demo » et le compte admin
cargo run -p api                           # API sur http://127.0.0.1:8081
# dans un autre terminal :
curl http://127.0.0.1:8081/health/live
curl http://127.0.0.1:8081/health/ready
curl http://127.0.0.1:8081/metrics

# 4) Application web (autre terminal)
cd web
npm install
npm run dev                                # http://localhost:3000
```

Le premier lancement de `seed-demo` écrit le mot de passe généré du compte
`admin@demo.rdc` **une seule fois** dans le fichier local `.demo-admin-password`
(ignoré par Git, jamais affiché dans les journaux ; chemin surchargeable via
`DEMO_ADMIN_PASSWORD_FILE`, droits `0600` sous Unix). Pour le lire :
`cat .demo-admin-password`. Le relancer ne modifie rien : « Seed de
démonstration déjà présent ». Pour définir un mot de passe de démonstration,
positionner `DEMO_ADMIN_PASSWORD` dans l'environnement du terminal au moment du
premier seed uniquement.

## 3. Services locaux (Docker Compose)

Projet Compose : `saas-etablissement-dev` (`docker-compose.yml` à la racine).

| Service | Image | Port hôte | Identifiants de développement | Vérification |
|---|---|---|---|---|
| PostgreSQL | `postgres:17-alpine` | **5433** → 5432 | voir `.env` (`POSTGRES_*`) | `docker compose exec postgres pg_isready -U saas -d saas_etablissement` |
| Redis | `redis:7-alpine` | **6379** → 6379 | — | `docker compose exec redis redis-cli ping` → `PONG` |
| MinIO (S3) | `bitnamilegacy/minio:latest` | **9000** (API) / **9001** (console) | voir `.env` (`MINIO_*`) | console <http://localhost:9001>, API `http://localhost:9000/minio/health/live` |

Notes :

- Le port PostgreSQL est **5433** car 5432 est couramment occupé par un
  PostgreSQL local ; l'API par défaut écoute sur **127.0.0.1:8081** (port 8080
  souvent occupé). Les deux se règlent dans `.env` (`POSTGRES_PORT`, `API_BIND_ADDR`).
- Le bucket `saas-etablissement-dev` est créé au démarrage par
  `MINIO_DEFAULT_BUCKETS`.
- L'image MinIO officielle n'étant plus publiée sur Docker Hub,
  `bitnamilegacy/minio` est utilisée pour le poste de développement
  uniquement ; le code applicatif reste portable (S3-compatible).
- Les volumes sont nommés (`postgres_data`, `redis_data`, `minio_data`) :
  `docker compose down -v` **efface** les données locales.

## 4. Backend Rust (`backend/`)

Workspace Cargo : crates `kernel` (types partagés `TenantId`, `UserId`),
`tenant-db` (wrapper `TenantDb` à contexte tenant transactionnel et vérification
du rôle applicatif, US-04-01), `iam` (politique de mot de passe, Argon2id,
vérification avec hachage factice, jetons d'invitation hachés SHA-256, clé de
limitation de connexion, jeton de vérification d'e-mail haché SHA-256, jetons
de session HS256, jeton de rafraîchissement opaque haché et capture
d'appareil — US-02-01/US-02-02/US-02-03/US-02-04/US-02-05/US-02-06, jeton de
réinitialisation de mot de passe haché SHA-256 à usage unique — US-02-07,
TOTP/base32, codes de secours hachés SHA-256, chiffrement AES-256-GCM des
secrets TOTP, tickets MFA/enrôlement et jeton de step-up HS256 — US-02-08,
catalogue RBAC `rbac.rs` : 106 permissions `domaine.action`, rôles système de
tenant et rôles SaaS réservés — US-03-01 ; portées `portee.rs` : six types de
portée, couverture et refus hors portée — US-03-03 ; anti-escalade
`escalade.rs` : droits de l'acteur, écart et vérification d'attribution —
US-03-04), `api`
(serveur HTTP Axum) et `worker` (migrations, seed, processus d'arrière-plan).
Les autres crates métier (`module-*`) seront ajoutés au fil des stories.
Endpoints IAM d'US-02-01 à US-03-05 : `POST /api/v1/invitations` (session
`Bearer` + permission `user.create`, depuis US-03-05),
`POST /api/v1/invitations/accept`, `POST /api/v1/auth/login`,
`POST /api/v1/auth/verify-email`, `POST /api/v1/auth/resend-verification`,
`POST /api/v1/auth/request-password-reset`,
`POST /api/v1/auth/reset-password`,
`POST /api/v1/auth/select-tenant`, `POST /api/v1/auth/switch-tenant`,
`POST /api/v1/auth/refresh`, `GET /api/v1/auth/session`,
`POST /api/v1/auth/logout`, `GET /api/v1/auth/sessions`,
`DELETE /api/v1/auth/sessions/{session_id}`,
`POST /api/v1/auth/sessions/revoke-others`,
`GET /api/v1/auth/mfa`, `POST /api/v1/auth/mfa/enroll`,
`POST /api/v1/auth/mfa/confirm`, `POST /api/v1/auth/mfa/verify`,
`POST /api/v1/auth/step-up`, `GET /api/v1/roles`,
`GET /api/v1/permissions`, `GET /api/v1/roles/custom`,
`POST /api/v1/roles/custom`, `GET /api/v1/roles/custom/{role_id}`,
`PUT /api/v1/roles/custom/{role_id}`, `DELETE /api/v1/roles/custom/{role_id}`,
`POST /api/v1/roles/custom/{role_id}/activate`,
`POST /api/v1/roles/custom/{role_id}/deactivate`, `GET /api/v1/users`,
`GET /api/v1/users/{user_id}`, `POST /api/v1/users/{user_id}/deactivate`,
`POST /api/v1/users/{user_id}/archive`,
`GET /api/v1/users/{user_id}/sessions` et
`POST /api/v1/users/{user_id}/sessions/revoke` — voir
[`iam-auth.md`](iam-auth.md).
`POST /refresh` attend `{ "refresh_token": "<jeton opaque>" }` (sans
`Bearer`) et fait tourner les jetons ; `GET /session`, `GET /sessions`,
`DELETE /sessions/{id}`, `POST /sessions/revoke-others` et
`POST /switch-tenant`/`/logout` attendent `Authorization: Bearer <jeton
d'accès>` ; `AUTH_JWT_SECRET` (≥ 32 caractères, valeur factice de développement
dans `.env.example`) est requis au démarrage de l'API ; `AUTH_MFA_ENCRYPTION_KEY`
(≥ 32 caractères, facultative — valeur factice dans `.env.example`) chiffre les
secrets TOTP au repos : absente, les endpoints MFA répondent `503
MFA_UNAVAILABLE` (US-02-08).

| Commande (depuis `backend/`) | Effet |
|---|---|
| `cargo build --workspace` | Compile tous les binaires (chemins d'environnement locaux) |
| `cargo fmt --check` | Vérifie le formatage (CI) |
| `cargo clippy --workspace --all-targets -- -D warnings` | Analyse statique stricte (CI) |
| `cargo test --workspace` | Tests unitaires |
| `cargo test --workspace --all-targets -- --include-ignored` | Tests unitaires + tests d'intégration PostgreSQL, Redis et MinIO des migrations, de la RLS/`TenantDb`, des clés intra-tenant, de l'isolation croisée (base, cache, stockage, jobs), des invitations/activation, de la connexion IAM, de la vérification d'e-mail, des sessions/choix/bascule d'établissement, du rafraîchissement rotatif, des sessions/appareils, de la réinitialisation de mot de passe, du MFA TOTP, du catalogue de permissions et rôles système, des rôles personnalisés, du cycle de vie des membres et du journal d'audit complet (masquage, index, append-only déclencheur) (`DATABASE_URL`, `REDIS_URL` et `S3_*` requis ; services Docker démarrés) |
| `cargo run -p worker --bin migrate` | Applique `backend/migrations/*.sql` (suivi `_sqlx_migrations`) |
| `cargo run -p worker --bin seed-demo` | Seed démo idempotent (tenant, utilisateur Argon2id, appartenance) |
| `cargo run -p api` | API HTTP : `GET /health/live`, `GET /health/ready`, `GET /health/live/db`, `GET /version`, `GET /metrics` |
| `cargo run -p worker --bin worker` | Processus worker : e-mails des notifications, analyse des documents, échéances d'abonnement et purge horaires |

Variables lues depuis `.env` (chargé via `dotenvy`) : `DATABASE_URL` (rôle
propriétaire : `migrate`, `seed-demo`), `APP_DATABASE_URL` (rôle applicatif
`app_rw` sans `BYPASSRLS` : `api`, `worker`), `REDIS_URL` (cache et file de
jobs cloisonnés par tenant), `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`,
`S3_ACCESS_KEY_ID` et `S3_SECRET_ACCESS_KEY` (stockage objet privé, valeurs de
développement factices alignées sur MinIO de `docker-compose.yml` —
US-04-04), `API_BIND_ADDR`, `AUTH_JWT_SECRET` (secret HS256 des jetons d'accès et tickets
de sélection, **fourni uniquement par l'environnement**, ≥ 32 caractères ;
valeur factice de développement dans `.env.example`, secret réel en
staging/production via Secrets Manager/OIDC — US-02-04), `AUTH_MFA_ENCRYPTION_KEY`
(clé de chiffrement AES-256-GCM des secrets TOTP au repos, facultative, ≥ 32
caractères, fournie uniquement par l'environnement — valeur factice dans
`.env.example`, secret réel en staging/production via Secrets Manager/OIDC —
US-02-08), `WEB_PUBLIC_URL` (base
des liens dans les e-mails, défaut `http://localhost:3000`) et
`MAIL_OUTBOX_DIR` (transport e-mail fichier local de développement — dossier
ignoré par Git ; s'il est vide ou absent, aucun e-mail n'est écrit et
l'événement est journalisé sans jeton — US-02-03). Pour lire un e-mail de
vérification en local : consulter le fichier `.eml` créé dans
`MAIL_OUTBOX_DIR`, y copier le lien `/verifier-email?token=…` et l'ouvrir dans
le navigateur (le jeton est à usage unique).

## 5. Application web (`web/`)

Next.js 16 (App Router, Turbopack, React 19, TypeScript strict) + Tailwind CSS 4.
Référentiel de conception frontend : [`docs/ux/frontend-design-guidelines.md`](../ux/frontend-design-guidelines.md).
Les tokens du design system (couleurs, typographie, rayons, élévations, points
de rupture) sont la source unique dans `src/app/globals.css` (US-19-01) ; aucun
composant n'utilise de couleur, taille ou rayon codé en dur.

Composants et utilitaires des tranches `US-19-04.a` à `US-19-04.d` (Radix UI +
`cva` + `tailwind-merge` + TanStack Table v9 + Sonner) ; la matrice des états
par composant et le protocole de validation clavier / lecteur d'écran sont
dans [`docs/ux/design-system-states.md`](../ux/design-system-states.md) :

- `src/components/ui/` : `Button`, `Input`, `Textarea`, `Select`, `Checkbox`,
  `RadioGroup`, `Switch`, `Table` (primitives accessibles : `TableHeader`,
  `TableBody`, `TableFooter`, `TableRow`, `TableHead`, `TableCell`,
  `TableCaption`), `Dialog` et `AlertDialog` (overlay `neutral.950/40`, panneau
  `surface`/rayon `lg`/élévation 2, largeurs `sm`/`md`/`lg` via les tokens
  `--container-dialog-*`, titre/description associés, bouton « Fermer »,
  focus piégé et restauré), `Toaster` (Sonner : bas droite, fermeture
  manuelle, icônes de statut, libellés français) ;
- `src/components/patterns/` : `FormField` (label, aide, erreur associée via
  `aria-describedby`/`aria-invalid`, compteur), `FormErrorSummary` (résumé
  d'erreurs focusable en tête de formulaire, liens vers les champs),
  `StatusBadge` (icône + libellé +
  ton, UX-04), `DateField`, `MoneyField` (devise `USD`/`CDF`, équivalent),
  `GradeField` (note bornée, validation immédiate), `DataTable` (tri `aria-sort`,
  recherche et filtres de colonne réinitialisables, persistance de session
  optionnelle via `persistKey`, pagination, sélection multiple avec compteur et
  actions groupées, densité 44/36 px, mode lecture seule, vue cartes mobile via
  `renderMobileCard`), `ConfirmDialog` (titre à l'infinitif, portée et
  conséquences, variante `destructive`, chargement désactivant les boutons,
  erreur maintenue dans le dialogue, saisie exacte obligatoire pour les actions
  irréversibles via `confirmationText`), `EmptyState`, `ErrorState` (message
  persistant, référence `request_id` copiable, « Réessayer »), `SkeletonTable`
  et `SkeletonCards` (`role="status"`, `aria-busy`, `prefers-reduced-motion`) ;
- `src/lib/format.ts` : formats français des dates (`Africa/Kinshasa`), montants,
  pourcentages et notes, reconnaissance des nombres saisis avec `,` ou `.` ;
- `src/lib/utils.ts` : `cn()` (fusion des classes avec les tailles de texte du
  design system) ;
- `src/lib/password-policy.ts` : miroir client de la politique de mot de passe
  (12–128 caractères, lettre + chiffre, messages français identiques au
  backend) et indicateur de force indicatif (US-02-01) ;
- `src/lib/email.ts` : validation et normalisation d'e-mail côté client
  (miroir de `normalize_email`, US-02-02) ;
- `src/lib/api/iam.ts` : appel client `accepterInvitation` via le relais BFF ;
- `src/lib/api/auth.ts` : appels clients `connecter`, `verifierEmail`,
  `renvoyerVerificationEmail` (US-02-02, US-02-03), `selectionnerEtablissement`,
  `chargerSession` et `deconnecter` (US-02-04), `demanderReinitialisation` et
  `reinitialiserMotDePasse` (US-02-07), `chargerEtatMfa`, `demarrerEnrolementMfa`,
  `confirmerEnrolementMfa`, `verifierMfa` et `confirmerStepUp` (US-02-08) via
  les relais BFF ;
  `src/lib/api/sessions.ts` : `listerSessions`, `revoquerSession` et
  `revoquerAutresSessions` (US-02-06) ;
  `src/lib/api/roles.ts` : `listerRolesSysteme` (catalogue des rôles système de
  tenant, US-03-01), `listerPermissionsTenant`, `listerRolesPersonnalises`
  (filtre `FiltrePortee` facultatif), `lireRolePersonnalise`,
  `creerRolePersonnalise`, `modifierRolePersonnalise`,
  `basculerActivationRolePersonnalise` et `supprimerRolePersonnalise` (rôles
  personnalisés, portées et codes attribuables, US-03-02, US-03-03, US-03-04) ;
  `src/lib/api/utilisateurs.ts` : `listerUtilisateurs`, `lireUtilisateur`,
  `desactiverUtilisateur`, `archiverUtilisateur`,
  `listerSessionsUtilisateur`, `revoquerSessionsUtilisateur` et
  `creerInvitation` (cycle de vie des membres, US-03-05) ;
  `src/lib/roles/portee.ts` : types de portée, normalisation, tri et résumés
  humains partagés client/BFF (US-03-03) ;
- `src/lib/auth/` : `bff-session.ts` (cookies `saas_access`/`saas_refresh`
  `HttpOnly`/`SameSite=Lax`/`Secure` en production, jetons retirés des corps
  JSON, cookies rotatifs et purge en cas de refus — US-02-04/US-02-05 — ;
  `appel-api.ts` (seul appel de l'API, avec l'adresse et l'appareil du
  visiteur) ;
  `bff-sessions.ts` (assainissement des listes de sessions et compteurs de
  révocation — US-02-06), `bff-roles.ts` (assainissement du catalogue des rôles
  système — US-03-01), `bff-roles-personnalises.ts` (assainissement et relais
  des permissions de tenant et des rôles personnalisés, `?confirmer=`,
  identifiant non UUID → `404`, portées `scope`/`scopes` validées et filtre
  `?scope_type=&scope_id=` (`extraireFiltrePortee`), refus `502` de toute portée
  incohérente/inconnue, permission `saas.*` ou code attribuable invalide —
  US-03-02, US-03-03, US-03-04), `bff-utilisateurs.ts` (assainissement des
  listes et fiches d'utilisateurs et de sessions, relais de la désactivation,
  de l'archivage, de la révocation des sessions et de l'invitation — jeton
  `invitation_token` jamais relayé, corps d'invitation limité à
  `{ email, role_code, expires_in_hours }` — US-03-05), `selection.ts`
  (ticket de sélection court en
  `sessionStorage`, `saas.selection`), `mfa.ts` (défi MFA `saas.mfa.challenge`
  et ticket d'enrôlement `saas.mfa.enrollment` en `sessionStorage` avec purge à
  l'expiration — US-02-08) et `cache-local.ts`
  (`purgerCachesLocaux` : clés `saas.` et `tenant:` des deux stockages) —
  US-02-04 ;
- `src/lib/navigation.ts` : `naviguerVers` (navigation pleine page après
  connexion, choix, bascule ou déconnexion) ;
- `src/features/auth/` : `activation-form.tsx` (formulaire d'activation,
  UX-AUTH-07), `invitation-token.ts` (lecture des jetons `?token=…`),
  `login-form.tsx` (formulaire de connexion, UX-AUTH-01, US-02-02),
  `verification-email.tsx` (vérification d'e-mail et renvoi, UX-AUTH-06,
  US-02-03), `etablissement-selector.tsx` (choix et bascule d'établissement,
  UX-AUTH-02, US-02-04) et `espace-tenant.tsx` (espace de l'établissement
  courant, US-02-04), `mot-de-passe-oublie.tsx` (demande de lien, UX-AUTH-05,
  US-02-07), `reinitialisation-mot-de-passe.tsx` (définition du nouveau mot
  de passe, UX-AUTH-05, US-02-07), `verification-mfa.tsx` (vérification en deux
  étapes : code à 6 chiffres ou code de secours, UX-AUTH-04, US-02-08),
  `configuration-mfa.tsx` (activation du MFA : QR code et clé manuelle, saisie
  du code de confirmation, codes de secours affichés une seule fois,
  UX-AUTH-03, US-02-08) et `step-up-dialog.tsx` (dialogue de réauthentification
  pour action sensible : mot de passe, code TOTP ou code de secours,
  UX-AUTH-09, US-02-08) ;
  `src/features/compte/sessions-appareils.tsx` (liste et
  révocation des sessions, UX-AUTH-08, US-02-06) ;
  `src/features/roles/roles-systeme.tsx` (catalogue des rôles système de tenant
  en lecture seule, US-03-01), `roles-personnalises.tsx` (liste des rôles
  personnalisés avec portée, US-03-02, US-03-03) et
  `editeur-role-personnalise.tsx` (création et modification d'un rôle
  personnalisé avec section « Portée du rôle », permissions non détenues
  désactivées et refus `403 PRIVILEGE_ESCALATION` mappé, US-03-02, US-03-03,
  US-03-04) ;
  `src/features/utilisateurs/` : `messages-utilisateurs.ts`,
  `badge-statut-utilisateur.tsx`, `liste-utilisateurs.tsx` (membres et
  invitations en attente), `formulaire-invitation.tsx` et
  `fiche-utilisateur.tsx` (onglets Rôles/Sessions/Audit, désactivation,
  archivage contrôlé, révocation des sessions — US-03-05) ;
- `src/app/(auth)/activation/page.tsx` : page `/activation` ;
- `src/app/(auth)/connexion/page.tsx` : page `/connexion` ;
- `src/app/(auth)/connexion/etablissement/page.tsx` : page
  `/connexion/etablissement` (choix/bascule, US-02-04) ;
- `src/app/(auth)/connexion/mfa/page.tsx` : page `/connexion/mfa` (vérification
  en deux étapes, US-02-08) ;
- `src/app/(auth)/mfa/configuration/page.tsx` : page `/mfa/configuration`
  (activation du MFA TOTP et codes de secours, US-02-08) ;
- `src/app/(auth)/verifier-email/page.tsx` : page `/verifier-email` ;
- `src/app/(auth)/mot-de-passe-oublie/page.tsx` : page `/mot-de-passe-oublie`
  (demande de lien de réinitialisation, US-02-07) ;
- `src/app/(auth)/reinitialiser-mot-de-passe/page.tsx` : page
  `/reinitialiser-mot-de-passe` (jeton `?token=…`, US-02-07) ;
- `src/app/espace/page.tsx` : page `/espace` (établissement courant, US-02-04) ;
- `src/app/compte/sessions/page.tsx` : page `/compte/sessions` (sessions et
  appareils, US-02-06) ;
- `src/app/roles/page.tsx` : page `/roles` (catalogue des rôles système de
  tenant, US-03-01) ;
- `src/app/roles/personnalises/page.tsx`,
  `src/app/roles/personnalises/nouveau/page.tsx` et
  `src/app/roles/personnalises/[id]/page.tsx` : pages `/roles/personnalises`
  (liste), `/roles/personnalises/nouveau` (création) et
  `/roles/personnalises/{id}` (modification, `params` lus sous `<Suspense>`
  pour Next 16) des rôles personnalisés (US-03-02) ;
- `src/app/administration/utilisateurs/page.tsx`,
  `src/app/administration/utilisateurs/inviter/page.tsx` et
  `src/app/administration/utilisateurs/[id]/page.tsx` : pages
  `/administration/utilisateurs` (liste), `…/inviter` (formulaire
  d'invitation) et `…/{id}` (fiche membre, `params` lus sous `<Suspense>`
  pour Next 16) — US-03-05 ;
- `src/app/api/invitations/accept/route.ts` : relais BFF same-origin qui
  transmet `{ token, password }` à l'API interne (`API_URL`, défaut
  `http://127.0.0.1:8081`) sans journaliser le corps — voir
  [`iam-auth.md`](iam-auth.md) § 8 ;
- `src/app/api/auth/login/route.ts` : relais BFF same-origin qui transmet
  `{ email, password }` à `POST /api/v1/auth/login`, relaie `Retry-After` et,
  depuis US-02-04, retire les jetons du corps JSON et pose les cookies de
  session `HttpOnly` — voir [`iam-auth.md`](iam-auth.md) § 8.2 ;
- `src/app/api/auth/verify-email/route.ts` et
  `src/app/api/auth/resend-verification/route.ts` : relais BFF same-origin qui
  transmettent `{ token }` à `POST /api/v1/auth/verify-email` et `{ email }` à
  `POST /api/v1/auth/resend-verification` — voir [`iam-auth.md`](iam-auth.md)
  § 8.3 ;
- `src/app/api/auth/select-tenant/route.ts` : relais BFF same-origin qui
  transmet `{ selection_ticket, tenant_id }` à `POST /api/v1/auth/select-tenant`
  ou, si le cookie `saas_access` est présent, `{ tenant_id }` avec
  `Authorization: Bearer` à `POST /api/v1/auth/switch-tenant`, pose les nouveaux
  cookies et retire les jetons du corps — voir [`iam-auth.md`](iam-auth.md)
  § 8.4 ;
- `src/app/api/auth/refresh/route.ts` : relais BFF same-origin
  `POST /api/v1/auth/refresh` avec le cookie `saas_refresh` (rotation des
  cookies, purge sur refus, `503` sans purge si l'API est injoignable) — voir
  [`iam-auth.md`](iam-auth.md) § 8.6 (US-02-05) ;
- `src/app/api/auth/session/route.ts` : relais BFF same-origin
  `GET /api/v1/auth/session` avec le jeton d'accès du cookie, avec
  rafraîchissement transparent (`POST /api/v1/auth/refresh`) si le cookie
  d'accès a expiré ou est rejeté `401` et que `saas_refresh` est présent — voir
  [`iam-auth.md`](iam-auth.md) § 8.4 et § 8.6 ;
- `src/app/api/auth/logout/route.ts` : relais BFF same-origin
  `POST /api/v1/auth/logout` (au mieux) et effacement des cookies
  `saas_access`/`saas_refresh` — voir [`iam-auth.md`](iam-auth.md) § 8.4 ;
- `src/app/api/auth/sessions/route.ts`,
  `src/app/api/auth/sessions/revoke/route.ts` et
  `src/app/api/auth/sessions/revoke-others/route.ts` : relais BFF same-origin
  de la liste des sessions, de la révocation d'une session et de la révocation
  des autres sessions (US-02-06) — voir [`iam-auth.md`](iam-auth.md) § 8.7 ;
- `src/app/api/auth/request-password-reset/route.ts` et
  `src/app/api/auth/reset-password/route.ts` : relais BFF same-origin qui
  transmettent `{ email }` à `POST /api/v1/auth/request-password-reset` et
  `{ token, password }` à `POST /api/v1/auth/reset-password` — voir
  [`iam-auth.md`](iam-auth.md) § 8.8 (US-02-07) ;
- `src/app/api/auth/mfa/route.ts`, `src/app/api/auth/mfa/enroll/route.ts`,
  `src/app/api/auth/mfa/confirm/route.ts`, `src/app/api/auth/mfa/verify/route.ts`
  et `src/app/api/auth/step-up/route.ts` : relais BFF same-origin de l'état
  MFA, du démarrage et de la confirmation d'enrôlement, de la vérification MFA
  (pose des cookies de session, retrait des jetons du corps) et du step-up
  (cookie `saas_stepup` `HttpOnly`, `Path=/api`, 5 min) — voir
  [`iam-auth.md`](iam-auth.md) § 4.17 à § 4.21 et § 8.9 à § 8.11 (US-02-08) ;
- `src/app/api/roles/route.ts` : relais BFF same-origin `GET /api/v1/roles`
  avec le jeton d'accès du cookie (lecture seule du catalogue des rôles système
  de tenant) — voir [`iam-auth.md`](iam-auth.md) § 8.12 (US-03-01) ;
- `src/app/api/permissions/route.ts`, `src/app/api/roles/custom/route.ts`,
  `src/app/api/roles/custom/[id]/route.ts`,
  `src/app/api/roles/custom/[id]/activate/route.ts` et
  `src/app/api/roles/custom/[id]/deactivate/route.ts` : relais BFF same-origin
  du catalogue des permissions de tenant et des rôles personnalisés
  (`GET/POST`, `GET/PUT/DELETE` avec `?confirmer=`, activation, désactivation,
  filtre `?scope_type=&scope_id=` sur la liste) — voir
  [`iam-auth.md`](iam-auth.md) § 8.13 (US-03-02, US-03-03).

```bash
cd web
npm install
npm run dev         # serveur de développement http://localhost:3000
npm run lint        # ESLint (configuration plate Next.js)
npm run typecheck   # vérification TypeScript stricte
npm test            # tests unitaires et composants (Vitest + Testing Library)
npm run test:watch  # tests en mode veille
npm run build       # build de production
npm start           # sert le build
```

## 6. Application Android (`mobile/android/`)

```bash
cd mobile/android
./gradlew :app:assembleDebug        # APK → app/build/outputs/apk/debug/app-debug.apk
./gradlew :app:testDebugUnitTest    # tests unitaires JVM (tokens du thème)
./gradlew :app:lintDebug            # lint Android
```

Détails et prérequis : `mobile/android/README.md`. AGP 9.5.3, Kotlin 2.2.10
(plugin Compose), Compose BOM 2026.12.00, `compileSdk 37.1`, `targetSdk 37`,
`minSdk 26`.

## 7. Application iOS (`mobile/ios/`)

Projet XcodeGen (`project.yml`), SwiftUI, cible iOS 16+ — **compilation macOS
uniquement** (`xcodegen generate` puis `xcodebuild`). Voir `mobile/ios/README.md`.

## 8. Vérifications rapides (après installation)

```bash
docker compose ps                                   # 3 services healthy
docker compose exec redis redis-cli ping            # PONG
docker compose exec postgres psql -U saas -d saas_etablissement -c '\dt'   # tables attendues
cd backend && cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
cd web && npm run lint && npm run typecheck && npm test && npm run build
cd mobile/android && ./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
```

Même périmètre que la CI GitHub Actions (`EN-01-02`, `EN-01-05`) : voir
[`docs/runbooks/ci.md`](ci.md) pour les jobs (`backend`, `web`, `android`,
`ios`, `secrets`, `dependencies`, `images`) et la protection de branche à
activer. Sécurité et chaîne d'approvisionnement :
[`docs/runbooks/secrets-supply-chain.md`](secrets-supply-chain.md) (Gitleaks,
`cargo audit`, `npm audit`, images non root et Trivy, Dependabot).

Tables créées par les migrations initiales : `_sqlx_migrations`, `tenants`,
`users`, `tenant_memberships`. La migration `0002_tenant_rls.sql` (US-04-01)
crée le rôle `app_rw` (sans `BYPASSRLS`, non propriétaire), active et force la
RLS sur `tenant_memberships` avec la politique `tenant_isolation` ; la
migration `0003_intra_tenant_keys.sql` (US-04-02) remplace la clé primaire de
`tenant_memberships` par la clé composite `(tenant_id, id)`, cible des futures
clés étrangères intra-tenant — détails et vérifications dans
[`multi-tenant-rls.md`](multi-tenant-rls.md).

## 9. Dépannage

| Symptôme | Cause probable | Solution |
|---|---|---|
| `dlltool`/`ld` introuvable au build Rust | MinGW absent du `PATH` | Ajouter `~/mingw64-winlibs/mingw64/bin` au `PATH` |
| `api.exe` se ferme immédiatement (code 0xC0000135) | DLL MinGW absentes du `PATH` | Même `PATH` que ci-dessus avant de lancer le binaire |
| `os error 10048` au démarrage de l'API | Port déjà utilisé (instance précédente ou autre service) | `taskkill //IM api.exe //F` (Git Bash) ou changer `API_BIND_ADDR` |
| `connection refused` sur `DATABASE_URL` | Services Docker arrêtés ou port 5433 décalé | `docker compose up -d`, vérifier `POSTGRES_PORT` et `DATABASE_URL` |
| `APP_DATABASE_URL doit être défini` au démarrage de l'API | `.env` local créé avant US-04-01 | Ajouter la ligne `APP_DATABASE_URL` de `.env.example` dans `.env` |
| `password authentication failed for user "app_rw"` | Volume PostgreSQL local antérieur à US-04-01 (scripts d'init non rejoués) | `docker compose exec -T postgres psql -U saas -d saas_etablissement < scripts/db/init-app-role.sql` |
| Échec `sdkmanager` : chemin avec espace | Le script `.bat` ne gère pas les espaces via Git Bash | Utiliser le nom court 8.3 (`C:\Users\MAPEND~1\...`) ou `local.properties` |
| Build Android : « requires compileSdk 37.1 » | Plateforme mineure absente | `sdkmanager "platforms;android-37.1"` (le projet déclare `compileSdkMinor = 1`) |
| `seed-demo` ne montre pas de mot de passe | Comportement normal (le mot de passe n'est jamais journalisé) | Lire `.demo-admin-password` créé à la création du compte ; si le seed était déjà exécuté, le mot de passe n'est pas modifié |
| Worker bloqué en premier plan | Le binaire attend son arrêt (Ctrl+C) | Normal ; l'arrêter avec Ctrl+C ou `taskkill //IM worker.exe //F` |

## 10. Limites connues au sprint S1

- **iOS** : non compilé (Windows) ; vérification à faire sur un poste macOS.
- **Android** : un test unitaire des tokens du thème ; pas encore de test
  instrumenté ni d'émulateur configuré.
- **Web** : page d'accueil de démonstration des tokens du design system
  (`globals.css`, US-19-01), story `US-19-04` complète (tranches `.a` à `.d` :
  composants de base, tableaux, dialogues, toasts, états transverses,
  documentation des états et validation clavier/lecteur d'écran automatisée) et
  page `/activation` avec son relais BFF (US-02-01 : politique de mot de passe
  miroir, formulaire d'activation accessible, états succès/erreurs/panne),
  page `/connexion` avec son relais BFF (US-02-02 : validation e-mail miroir,
  messages génériques sans énumération, limitation progressive `Retry-After`),
  page `/verifier-email` avec ses relais BFF (US-02-03 : consommation unique
  du jeton, états succès/expiré/invalide, formulaire de renvoi générique) et
  pages `/connexion/etablissement` et `/espace` avec les relais BFF
  `select-tenant`/`session`/`logout` (US-02-04 : cookies `HttpOnly`, ticket de
  sélection court, confirmation explicite de bascule, purge des caches locaux
  avant chaque rechargement), relais `refresh`/rafraîchissement transparent
  (US-02-05 : rotation des jetons, purge sur refus), page `/compte/sessions`
  avec ses relais BFF (US-02-06 : liste des sessions, révocation ciblée et
  révocation des autres sessions) et pages `/mot-de-passe-oublie` et
  `/reinitialiser-mot-de-passe` avec leurs relais BFF `request-password-reset`
  et `reset-password` (US-02-07 : demande générique, jeton expiré/invalide,
  nouveau mot de passe), pages `/connexion/mfa` et `/mfa/configuration`,
  dialogue de step-up et relais BFF `mfa`/`mfa/enroll`/`mfa/confirm`/`mfa/verify`
  et `step-up` (US-02-08 : QR code et clé manuelle, codes de secours affichés
  une seule fois, vérification TOTP ou code de secours), page `/roles` avec son
  relais BFF (US-03-01 : catalogue des rôles système en lecture seule, accès
  depuis `/espace`), pages `/roles/personnalises`,
  `/roles/personnalises/nouveau` et `/roles/personnalises/{id}` avec leurs
  relais BFF `/api/permissions` et `/api/roles/custom…` (US-03-02 : liste,
  éditeur de permissions de tenant avec récapitulatif de portée, activation,
  désactivation, suppression contrôlée ; US-03-03 : section « Portée du rôle »
  avec les six types de cible et identifiant facultatif, badges de portée
  dans la liste, filtre de portée validé côté BFF ; US-03-04 : permissions non
  détenues désactivées avec indice, blocage local et mappage du refus serveur
  `PRIVILEGE_ESCALATION` ; US-03-05 : pages
  `/administration/utilisateurs`, `…/inviter` et `…/{id}` avec les 7 relais
  BFF `/api/users/**` et `POST /api/invitations` : liste des membres et
  invitations en attente, formulaire d'invitation, fiche avec désactivation,
  archivage contrôlé par e-mail, sessions et révocation ; US-03-06 : onglet
  « Rôles » de la fiche (attribution avec portée et retrait à effet immédiat,
  préremplissage `?role=`), relais BFF `/api/users/{id}/roles…` ; US-03-07 :
  page `/administration/audit` (journal d'audit en lecture seule, filtres
  action/période/cible, pagination serveur, panneau de détail, export CSV
  audité — filtres résultat/ressource/acteur, détail avant/après/IP/appareil
  et export enrichis depuis US-18-03) avec les relais BFF `/api/audit` et
  `/api/audit/export`, lien depuis
  l'onglet Audit de la fiche (`?cible=<user_id>`) ; US-05-01 : page
  `/plateforme/etablissements/nouveau` (formulaire de provisionnement d'un
  établissement et de son administrateur initial, jeton jamais affiché) avec le
  relais BFF `POST /api/platform/tenants` ; US-05-02 : page
  `/plateforme/etablissements` (liste des établissements et transitions
  motivées de cycle de vie, sessions révoquées affichées) avec les relais BFF
  `GET /api/platform/tenants` et
  `POST /api/platform/tenants/{tenantId}/{action}` ; tests Vitest —
  465 tests / 49 fichiers) ;
  pas
  d'autres écrans métier (stories ultérieures). La vérification manuelle
  NVDA/VoiceOver sur les écrans intégrés reste à faire lors de `US-19-05`. La
  pagination serveur et les totaux de page du `DataTable` seront branchés avec
  les écrans métier (le tri, les filtres et la pagination sont aujourd'hui côté
  client).
- **API** : endpoints de santé (`/health/live`, `/health/ready` avec contrôles
  PostgreSQL, migrations, Redis, stockage), `GET /version`, `GET /metrics`
  (Prometheus), identifiants `request_id`/`trace_id` et logs JSON (EN-01-04,
  voir [`docs/runbooks/observability.md`](observability.md)) ; endpoints IAM
  d'US-02-01 à US-03-07 (`POST /api/v1/invitations` — session `Bearer` +
  `user.create` depuis US-03-05, `POST /api/v1/invitations/accept`,
  `POST /api/v1/auth/login`,
  `POST /api/v1/auth/verify-email`, `POST /api/v1/auth/resend-verification`,
  `POST /api/v1/auth/request-password-reset`,
  `POST /api/v1/auth/reset-password`,
  `POST /api/v1/auth/select-tenant`, `POST /api/v1/auth/switch-tenant`,
  `POST /api/v1/auth/refresh`, `GET /api/v1/auth/session`,
  `POST /api/v1/auth/logout`, `GET /api/v1/auth/sessions`,
  `DELETE /api/v1/auth/sessions/{session_id}`,
  `POST /api/v1/auth/sessions/revoke-others`,
  `GET /api/v1/auth/mfa`, `POST /api/v1/auth/mfa/enroll`,
  `POST /api/v1/auth/mfa/confirm`, `POST /api/v1/auth/mfa/verify`,
  `POST /api/v1/auth/step-up`, `GET /api/v1/roles`,
  `GET /api/v1/permissions`, `/api/v1/roles/custom…` (US-03-02, US-03-03,
  US-03-04 : filtre `?scope_type=&scope_id=`, portées `scopes`, `attributable`
  et refus `403 PRIVILEGE_ESCALATION` audité), `/api/v1/users…`
  (US-03-05 : liste, fiche, désactivation, archivage, sessions et révocation)
  et, depuis US-03-06, `GET/POST /api/v1/users/{user_id}/roles`,
  `DELETE /api/v1/users/{user_id}/roles/{assignment_id}` et
  `GET/PUT /api/v1/tenant/education-levels`, ainsi que, depuis US-03-07,
  `GET /api/v1/audit/events` et `GET /api/v1/audit/events/export` (journal
  d'audit filtré/paginé et export CSV plafonné à 5 000 entrées, audité
  `audit.exported`) — voir
  [`iam-auth.md`](iam-auth.md)) ; plus aucun en-tête `x-tenant-id`/`x-user-id`
  (tous les endpoints d'administration exigent la session `Bearer`) ;
  connexion exclusivement avec le rôle
  applicatif `app_rw` vérifié au démarrage (US-04-01) ; session authentifiée
  par jeton d'accès `Bearer` vérifié en base, permissions contrôlées sur
  `/api/v1/invitations` (`user.create`), `/api/v1/users…` (`user.read`,
  `user.disable`, `user.session.revoke`, `role.assign`), le catalogue RBAC et
  les rôles personnalisés (`role.read`, `role.create`, `role.update`,
  `role.delete`), les niveaux d'enseignement (`tenant.settings.read`,
  `tenant.settings.update`) et le journal d'audit (`audit.read` pour la liste
  comme pour l'export — pas de permission `audit.export` distincte) — droits
  effectifs chargés à chaque requête par
  `charger_droits_acteur` (US-03-06 : propriétaire = 91 permissions de tenant
  en portée Établissement ; membre non propriétaire = union de ses rôles
  système applicables et de ses rôles personnalisés actifs, restreinte à la
  portée effective ; aucune attribution = aucune permission), les autres
  endpoints métier restant couverts par « session valide » seule ; métriques
  en mémoire et pas encore d'exportateur OpenTelemetry.
- **IAM (US-02-01, US-02-02, US-02-03, US-02-04, US-02-05, US-02-06, US-02-07, US-02-08, US-03-01, US-03-02, US-03-03, US-03-04, US-03-05, US-03-06)** : tables
  `tenant_invitations` et `audit_events` (migration 0004, RLS forcée, audit
  append-only), tables de plateforme `login_throttles` (migration 0005),
  `email_verifications` (migration 0006), `sessions` (migration 0007, colonnes
  `ip_address`/`user_agent` en migration 0009), `session_refresh_history`
  (migration 0008), `password_reset_tokens` (migration 0010),
  `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes` et
  `mfa_challenges` (migration 0011), `permissions`, `system_roles`,
  `system_role_permissions`, `saas_roles` et `saas_role_permissions`
  (migration 0012, catalogue RBAC en lecture seule), tables métier
  `custom_roles` et `custom_role_permissions` (migration 0013, RLS forcée,
  rôles personnalisés — US-03-02), `custom_role_scopes` (migration 0014,
  RLS forcée, portées des rôles — US-03-03), `tenant_education_levels`,
  `membership_role_assignments` et `membership_role_scopes` (migration 0016,
  RLS forcée, niveaux d'enseignement, attributions et portées des attributions
  — US-03-06), migration 0018 (US-05-01 : statut `configuration`,
  `establishment_type`, `country`, `domain` et
  `tenant_invitations.is_initial_admin`), migration 0019 (US-05-02 :
  `iam_lister_tenants_plateforme` et `iam_transitionner_tenant_plateforme`),
  aucun privilège
  direct pour
  `app_rw`, quarante fonctions plateforme `SECURITY DEFINER` `iam_*` (dont
  les quatre fonctions de cycle de vie des membres de la migration 0015 :
  `iam_lister_membres_tenant`, `iam_lire_membre`,
  `iam_lister_sessions_membre`, `iam_revoquer_sessions_membre`, les deux
  fonctions de provisionnement de la migration 0018 :
  `iam_permissions_globales_utilisateur`, `iam_creer_tenant_plateforme`, et les
  deux fonctions de cycle de vie de la migration 0019 :
  `iam_lister_tenants_plateforme`, `iam_transitionner_tenant_plateforme`), crate
  `iam` (Argon2id, hachage factice, jetons hachés SHA-256, clé de limitation
  SHA-256, jeton de vérification d'e-mail, jetons de session HS256 et ticket de
  sélection, jeton de rafraîchissement opaque haché rotatif et validation de
  format, capture d'appareil, jeton de réinitialisation de mot de passe haché
  SHA-256 expirant en 60 min, TOTP HMAC-SHA1/base32, codes de secours hachés,
  chiffrement AES-256-GCM des secrets TOTP, tickets MFA/enrôlement et jeton de
  step-up HS256, catalogue RBAC `rbac.rs` — US-03-01, portées `portee.rs` —
  US-03-03, anti-escalade `escalade.rs` — US-03-04), endpoints
  d'invitation/activation (US-03-06 : validation du rôle prévu à la création —
  existence, activité, applicabilité secondaire, anti-escalade — et attribution
  du rôle en portée Établissement à l'acceptation), de connexion,
  de vérification d'e-mail, de réinitialisation de mot de passe (demande et
  consommation), de sélection/bascule d'établissement, de
  rafraîchissement rotatif, de session courante, de déconnexion, de
  sessions/appareils (liste, révocation ciblée, révocation des autres), de
  MFA (état, enrôlement, confirmation, vérification, step-up), du catalogue
  RBAC (rôles système de tenant, permissions de tenant — gardés par
  `role.read`), des rôles personnalisés (`roles_personnalises.rs` : liste avec
  filtre de portée, création, détail, modification des portées,
  activation/désactivation, suppression contrôlée par code — gardés par
  `role.read`/`role.create`/`role.update`/`role.delete`), cycle de vie des
  membres (`utilisateurs.rs` : liste, fiche, désactivation, archivage avec
  garde du dernier administrateur actif `409 LAST_ACTIVE_ADMIN`, sessions du
  membre et révocation, création d'invitation par session `Bearer` +
  `user.create` avec e-mail via `TransportEmail` après commit), attributions
  de rôles (`attributions_roles.rs` : liste des rôles d'un membre, attribution
  avec portée et anti-escalade, retrait à effet immédiat, droits effectifs
  `charger_droits_acteur`), niveaux d'enseignement (`etablissement.rs` :
  `GET/PUT /api/v1/tenant/education-levels`, retrait du secondaire bloqué par
  `409 EDUCATION_LEVEL_IN_USE`) et journal d'audit (`audit.rs` : consultation
  filtrée et paginée par période, acteur, action, ressource et résultat,
  export CSV enrichi en pièce jointe, lecture seule, isolation par
  tenant, plafond 5 000 entrées, audit `audit.exported`) et provisionnement
  (`plateforme.rs` : `POST /api/v1/platform/tenants`, permission globale
  `saas.tenant.approve`, tenant créé en `configuration`, invitation initiale
  expirante `PROMOTEUR`, audit `tenant.provisioned` et
  `iam.invitation_created`), cycle de vie (`plateforme.rs` : `GET
  /api/v1/platform/tenants` et `POST
  /api/v1/platform/tenants/{id}/activate|suspend|reactivate|archive`,
  permissions globales `saas.tenant.read`/`approve`/`suspend`/`archive`,
  révocation des sessions actives, audit `tenant.activated`,
  `tenant.suspended`, `tenant.reactivated`, `tenant.archived`), pages
  web `/activation`, `/connexion`, `/verifier-email`,
  `/connexion/etablissement`, `/espace`, `/compte/sessions`,
  `/mot-de-passe-oublie`, `/reinitialiser-mot-de-passe`, `/connexion/mfa`,
  `/mfa/configuration`, `/roles`, `/roles/personnalises`,
  `/roles/personnalises/nouveau`, `/roles/personnalises/{id}`,
  `/administration/utilisateurs`, `/administration/utilisateurs/inviter` et
  `/administration/utilisateurs/{id}` (onglet Rôles fonctionnel — US-03-06 —
  avec filtre `?role=` préremplissant le dialogue d'attribution et onglet
  Audit renvoyant à `/administration/audit?cible=<user_id>` — US-03-07),
  `/administration/audit` (journal d'audit en lecture seule) et
  `/plateforme/etablissements/nouveau` (provisionnement d'un établissement et
  de son administrateur initial — US-05-01), `/plateforme/etablissements`
  (cycle de vie : suspension, réactivation, archivage — US-05-02) avec les relais
  BFF `/api/roles`, `/api/permissions`, `/api/roles/custom…`, `/api/users/**`
  (dont `/api/users/{id}/roles…`), `/api/invitations`, `/api/audit`,
  `/api/audit/export`, `/api/platform/tenants` et
  `/api/platform/tenants/{tenantId}/{action}`, port d'e-mail
  `TransportEmail` (journal par défaut sans envoi réel, transport fichier local
  `MAIL_OUTBOX_DIR` en développement ; vérification d'e-mail et invitation
  émises après commit) — voir
  [`docs/runbooks/iam-auth.md`](iam-auth.md) et
  [`docs/security/roles-permissions.md`](../security/roles-permissions.md).
  Limites : attributions et gating par permission `role.*`/`role.assign`/
  `tenant.settings.*` livrés (US-03-06) mais appliqués uniquement aux
  endpoints d'administration — les routes métier les brancheront en US-06+ ;
  aucun écran web ni relais BFF pour `GET/PUT /api/v1/tenant/education-levels`
  (secondaire activable seulement par API) ; la portée d'une attribution est
  enregistrée et restreint les droits effectifs mais n'est pas encore vérifiée
  contre une entité (`scope_id` libre) ni consommée par les routes métier ;
  provisionnement et cycle de vie (US-05-01, US-05-02) : la session de
  plateforme reste une session tenant portant une permission globale
  (back-office et sessions de plateforme dédiés : FR-SAAS-011) ; l'archivage
  est terminal et logique (aucune purge physique) ;
  archivage logique uniquement (aucune suppression physique, historique et
  audit conservés), pas de permission `user.archive` distincte ; journal
  d'audit (US-03-07, enrichi US-18-03) en lecture seule avec filtres
  période/acteur/action/ressource/résultat et cible, détail avant/après
  autorisé, IP et appareil, et export CSV enrichi synchrone plafonné à 5 000
  entrées, export soumis à `audit.read` (pas de permission `audit.export`
  dédiée) et audité `audit.exported`, filtres BFF limités à une liste
  blanche, `actor_email` nul pour un acteur qui n'est plus membre ; catalogue
  RBAC en lecture seule : matrice
  dérivée du PRD § 9.2/§ 9.3 en attente de la Phase 4,
  `academic.class_subject.manage` (cas d'usage hors PRD § 9.1) et
  `consent.manage`/`privacy.request.manage` (en attente QA-11) non seedés ;
  rôles personnalisés livrés avec US-03-02 et portées avec US-03-03 (`used_count`
  limité aux invitations `pending`/`accepted`, pas de catalogue des permissions
  à l'écran autonome ; anti-escalade US-03-04 livrée sur la composition des
  rôles, l'attribution et la création d'invitation avec droits effectifs issus
  des attributions, `403 PRIVILEGE_ESCALATION`, audit
  `iam.privilege_escalation_refused`), dialogue d'attribution limité à une
  cible par type pour une portée restreinte ; pas de fournisseur d'e-mail réel
  ni d'outbox (vérification et
  invitation via le port `TransportEmail`, fournisseur QA-04/US-16-02) ; jetons de rafraîchissement
  rotatifs avec détection de réutilisation, mais historique non purgé,
  rafraîchissement concurrent strict détectant la réutilisation comme une
  attaque ; ticket de sélection réutilisable 5 min ; jeton de réinitialisation
  de mot de passe transmis par le même port e-mail sans envoi réel en
  développement, sans limitation dédiée des demandes de réinitialisation
  (limiteur distribué/IP : US-04-05) et non purgé ; la vérification
  d'e-mail n'est pas encore bloquante à la connexion ; limitation des tentatives
  en PostgreSQL uniquement (limiteur distribué/IP : US-04-05) ; échecs et
  événements sans établissement actif journalisés sans ligne d'audit tenantée ;
- **IAM (US-02-01, US-02-02, US-02-03, US-02-04, US-02-05, US-02-06, US-02-07, US-02-08, US-03-01, US-03-02, US-03-03, US-03-04, US-03-05)** : tables
  `tenant_invitations` et `audit_events` (migration 0004, RLS forcée, audit
  append-only), tables de plateforme `login_throttles` (migration 0005),
  `email_verifications` (migration 0006), `sessions` (migration 0007, colonnes
  `ip_address`/`user_agent` en migration 0009), `session_refresh_history`
  (migration 0008), `password_reset_tokens` (migration 0010),
  `global_role_assignments`, `mfa_credentials`, `mfa_recovery_codes` et
  `mfa_challenges` (migration 0011), `permissions`, `system_roles`,
  `system_role_permissions`, `saas_roles` et `saas_role_permissions`
  (migration 0012, catalogue RBAC en lecture seule), tables métier
  `custom_roles` et `custom_role_permissions` (migration 0013, RLS forcée,
  rôles personnalisés — US-03-02) et `custom_role_scopes` (migration 0014,
  RLS forcée, portées des rôles — US-03-03), migration 0018 (US-05-01 : statut `configuration`,
  `establishment_type`, `country`, `domain` et
  `tenant_invitations.is_initial_admin`), aucun privilège
  direct pour
  `app_rw`, quarante fonctions plateforme `SECURITY DEFINER` `iam_*` (dont
  les quatre fonctions de cycle de vie des membres de la migration 0015 :
  `iam_lister_membres_tenant`, `iam_lire_membre`,
  `iam_lister_sessions_membre`, `iam_revoquer_sessions_membre`, les deux
  fonctions de provisionnement de la migration 0018 :
  `iam_permissions_globales_utilisateur`, `iam_creer_tenant_plateforme`, et les
  deux fonctions de cycle de vie de la migration 0019 :
  `iam_lister_tenants_plateforme`, `iam_transitionner_tenant_plateforme`), crate
  `iam` (Argon2id, hachage factice, jetons hachés SHA-256, clé de limitation
  SHA-256, jeton de vérification d'e-mail, jetons de session HS256 et ticket de
  sélection, jeton de rafraîchissement opaque haché rotatif et validation de
  format, capture d'appareil, jeton de réinitialisation de mot de passe haché
  SHA-256 expirant en 60 min, TOTP HMAC-SHA1/base32, codes de secours hachés,
  chiffrement AES-256-GCM des secrets TOTP, tickets MFA/enrôlement et jeton de
  step-up HS256, catalogue RBAC `rbac.rs` — US-03-01, portées `portee.rs` —
  US-03-03, anti-escalade `escalade.rs` — US-03-04), endpoints
  d'invitation/activation, de connexion,
  de vérification d'e-mail, de réinitialisation de mot de passe (demande et
  consommation), de sélection/bascule d'établissement, de
  rafraîchissement rotatif, de session courante, de déconnexion, de
  sessions/appareils (liste, révocation ciblée, révocation des autres), de
  MFA (état, enrôlement, confirmation, vérification, step-up), du catalogue
  RBAC (rôles système de tenant, permissions de tenant) et des rôles
  personnalisés (`roles_personnalises.rs` : liste avec filtre de portée,
  création, détail, modification des portées, activation/désactivation,
  suppression contrôlée par code), cycle de vie des membres
  (`utilisateurs.rs` : liste, fiche, désactivation, archivage avec garde du
  dernier administrateur actif `409 LAST_ACTIVE_ADMIN`, sessions du membre et
  révocation, création d'invitation par session `Bearer` + `user.create` avec
  e-mail via `TransportEmail` après commit), pages
  web `/activation`, `/connexion`, `/verifier-email`,
  `/connexion/etablissement`, `/espace`, `/compte/sessions`,
  `/mot-de-passe-oublie`, `/reinitialiser-mot-de-passe`, `/connexion/mfa`,
  `/mfa/configuration`, `/roles`, `/roles/personnalises`,
  `/roles/personnalises/nouveau`, `/roles/personnalises/{id}`,
  `/administration/utilisateurs`, `/administration/utilisateurs/inviter` et
  `/administration/utilisateurs/{id}` (relais BFF `/api/roles`,
  `/api/permissions`, `/api/roles/custom…`, `/api/users/**`,
  `/api/invitations`), port d'e-mail
  `TransportEmail` (journal par défaut sans envoi réel, transport fichier local
  `MAIL_OUTBOX_DIR` en développement ; vérification d'e-mail et invitation
  émises après commit) — voir
  [`docs/runbooks/iam-auth.md`](iam-auth.md) et
  [`docs/security/roles-permissions.md`](../security/roles-permissions.md).
  Limites : rôle prévu stocké
  mais pas encore attribué, attribution des rôles et contrôle d'accès par
  permission non branchés (catalogue livré en US-03-01 ; attribution et garde
  `role.read` : US-03-06 ; les endpoints `/api/v1/users…` et la création
  d'invitation contrôlent déjà `user.read`/`user.create`/`user.disable`/
  `user.session.revoke` avec droits dérivés de `is_owner`, donc seuls les
  propriétaires passent aujourd'hui) ; archivage logique uniquement (aucune
  suppression physique, historique et audit conservés), pas de permission
  `user.archive` distincte, onglets Rôles et Audit de la fiche informatifs
  (US-03-06/US-03-07) ; catalogue RBAC en lecture seule : matrice dérivée
  du PRD § 9.2/§ 9.3 en attente de la Phase 4, `academic.class_subject.manage`
  (cas d'usage hors PRD § 9.1) et `consent.manage`/`privacy.request.manage`
  (en attente QA-11) non seedés, rôles personnalisés livrés avec US-03-02 et
  portées avec US-03-03
  (écrans `/roles/personnalises…`, portée « Établissement » ou restreinte
  stockée/filtrée/auditée mais refus hors portée non encore branché sur des
  routes de ressources métier ni `scope_id` vérifié contre une entité — US-06+,
  éditeur limité à une cible par type,
  `used_count` limité aux invitations `pending`/`accepted`, pas encore
  d'attribution aux appartenances ni de catalogue des permissions à l'écran
  autonome ; anti-escalade US-03-04 livrée sur la composition des rôles
  (`403 PRIVILEGE_ESCALATION`, audit `iam.privilege_escalation_refused`,
  `attributable`) avec droits dérivés de `tenant_memberships.is_owner` tant
  que l'attribution des rôles n'existe pas — US-03-06 —, un membre non
  propriétaire ne détenant aucun droit), l'invitation ne valide que le format du code et
  refuse les deux codes SaaS réservés ; pas de fournisseur d'e-mail réel ni d'outbox (vérification et
  invitation via le port `TransportEmail`, fournisseur QA-04/US-16-02) ; jetons de rafraîchissement
  rotatifs avec détection de réutilisation, mais historique non purgé,
  rafraîchissement concurrent strict détectant la réutilisation comme une
  attaque ; ticket de sélection réutilisable 5 min ; jeton de réinitialisation
  de mot de passe transmis par le même port e-mail sans envoi réel en
  développement, sans limitation dédiée des demandes de réinitialisation
  (limiteur distribué/IP : US-04-05) et non purgé ; la vérification
  d'e-mail n'est pas encore bloquante à la connexion ; limitation des tentatives
  en PostgreSQL uniquement (limiteur distribué/IP : US-04-05) ; échecs et
  événements sans établissement actif journalisés sans ligne d'audit tenantée ;
  prérequis rôle de migration superutilisateur/`BYPASSRLS` en staging/prod
  (`multi-tenant-rls.md` § 2.2) ; `AUTH_JWT_SECRET` à provisionner via Secrets
  Manager/OIDC en staging/production ; MFA TOTP : `AUTH_MFA_ENCRYPTION_KEY`
  requise pour les endpoints MFA (`503 MFA_UNAVAILABLE` sinon, clé à
  provisionner via Secrets Manager/OIDC et rotation non outillée), step-up et
  `StepUpDialog` livrés mais non branchés à une action métier, pas encore
  d'endpoint de désactivation/régénération des codes de secours ni de
  récupération administrateur, rôles globaux sensibles (`global_role_assignments`)
  sans API d'attribution à ce stade, `mfa_required` imposé à la connexion (pas
  aux sessions existantes), fenêtre TOTP ±1 pas (30 s), limitation MFA
  partagée par utilisateur dans `login_throttles` (limiteur distribué/IP :
  US-04-05) ; colonnes d'audit étendues par US-18-01 ; matrice des actions
  sensibles et garde-fou CI livrés par US-18-02
  ([`docs/security/matrice-audit-actions-sensibles.md`](../security/matrice-audit-actions-sensibles.md)).
- **Isolation multi-tenant** (`US-04-01`, `US-04-02`, `US-04-03`, `US-04-04`) :
  rôle `app_rw` sans `BYPASSRLS`, RLS activée/forcée sur `tenant_memberships`,
  wrapper `TenantDb` (contexte `app.tenant_id` strictement transactionnel), clés
  primaires et étrangères composites `(tenant_id, id)` (garde-fous de couverture
  RLS, de clés intra-tenant et d'inventaire des modules exposés en CI, tests
  d'intégration RLS et rejet inter-tenant `23503`), suite d'isolation croisée
  bloquante (vecteurs `identifiant`, `path`, `payload`, `cache`, `stockage`,
  `job`, `contexte_db`, `role_db` ; rapport
  [`docs/security/isolation-coverage.md`](../security/isolation-coverage.md) et
  artefact CI `isolation-report`) et clients d'infrastructure réels
  (`tenant_db::cache::TenantCache` — clés Redis `t:{tenant_id}:…` à TTL
  obligatoire ; `tenant_db::storage::TenantStorage` — préfixe
  `tenants/{tenant_id}/…` en bucket privé et URLs présignées SigV4 ≤ 900 s ;
  `tenant_db::jobs` — payload porteur du tenant vérifié actif, file Redis
  `t:{tenant_id}:jobs:{file}` isolée) exercés contre Redis, MinIO et
  PostgreSQL en CI (`infrastructure_isolation.rs`) — voir
  [`docs/runbooks/multi-tenant-rls.md`](multi-tenant-rls.md) et
  [`docs/runbooks/isolation-tests.md`](isolation-tests.md). Limites : seules les
  tables existantes sont couvertes (les suivantes devront respecter les règles
  du runbook et être déclarées dans `MODULES_EXPOSES`, sous peine d'échec des
  garde-fous CI) ; les vecteurs HTTP génériques restent exercés sur un module de
  test représentatif (les endpoints métier réels sont couverts par leurs tests
  dédiés) ; clients Redis/S3 minimaux sans TLS (pas de `rediss://`), sans file
  de rebut pour les jobs et sans endpoint métier consommateur à ce stade (seul
  le worker vérifie leur configuration au démarrage) ; chiffrement au repos du
  bucket et `Content-Disposition: attachment` à provisionner avec AWS.
- **Garde-fous réseau et sécurité** (`US-04-05`) : limitation de débit par IP
  (hachée SHA-256), utilisateur et tenant sur les routes sensibles (classes
  `auth`, `export`, `api`, fenêtre fixe 60 s dans Redis via `REDIS_URL`, repli
  en mémoire du processus en développement, `429 TOO_MANY_REQUESTS` avec
  `Retry-After`, échec ouvert observé si Redis est indisponible), en-têtes de
  sécurité sur toutes les réponses (CSP stricte, `nosniff`, `DENY`,
  `no-referrer`, `Permissions-Policy`, `no-store`, HSTS en HTTPS), taille
  maximale de requête (`413`) et délai maximal de traitement
  (`504 REQUEST_TIMEOUT`), dépassements exposés par les métriques
  `rate_limit_exceeded_total`, `rate_limit_unavailable_total` et
  `request_timeouts_total` — voir
  [`docs/runbooks/garde-fous-reseau.md`](garde-fous-reseau.md). Limites :
  fenêtre fixe non glissante, quotas globaux par classe, pas de TLS Redis,
  `x-forwarded-*` à fournir par un proxy de confiance.
- **Docker** : MinIO via `bitnamilegacy/minio` (voir § 3). Images API, worker et
  web non root (UID/GID 10001), construites et scannées (Trivy) en CI ; non
  construites localement (démon Docker arrêté).
- **Sécurité et chaîne d'approvisionnement** (`EN-01-05`) : scan de secrets
  Gitleaks (`.gitleaks.toml`), audit `cargo audit`/`npm audit`, Dependabot,
  logs JSON sans secrets/PII, mot de passe `seed-demo` dans un fichier local
  ignoré, contrôle bloquant `validate-secrets` du déploiement staging — voir
  [`docs/runbooks/secrets-supply-chain.md`](secrets-supply-chain.md). Limites :
  SBOM et signature d'images pas encore en place, audit Android automatisé non
  encore branché.
- **Sauvegarde et restauration** (`EN-01-06`) : scripts
  `scripts/backup/*.sh` (PostgreSQL chiffré, stockage objet avec manifestes,
  alerte SNS), workflow quotidien `Backup staging`
  (`.github/workflows/backup.yml`), exercice complet de sauvegarde/restauration
  testé en CI (`backup-restore`), RPO ≤ 15 min et RTO ≤ 4 h documentés — voir
  [`docs/runbooks/backup-restore.md`](backup-restore.md). Limites :
  l'infrastructure AWS staging (PITR RDS, AWS Backup, versioning S3, SNS,
  EventBridge) reste à provisionner ; l'exercice réel sur AWS staging est à
  réaliser et consigner dès ce provisionnement.
- **CI** : workflow GitHub Actions livré (`EN-01-02`, `.github/workflows/ci.yml`,
  complété par `EN-01-05`) ; exécutions PR #1 et PR #2 vertes (jobs `backend`,
  `web`, `android`, `ios`). La protection de branche reste à activer (dépôt privé
  sur plan GitHub gratuit, API GitHub en 403 — voir
  [`docs/runbooks/ci.md`](ci.md) § 3).
- **Staging** : workflow de déploiement livré (`EN-01-03`,
  `.github/workflows/deploy-staging.yml`, Dockerfiles api/worker/web, endpoint
  `/version` et version affichée sur le web) ; l'infrastructure AWS staging et
  l'environnement GitHub `staging` restent à provisionner avant la première
  exécution réelle (voir [`docs/runbooks/deploy-staging.md`](deploy-staging.md)).
