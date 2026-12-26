# Architecture — Phase 4

| Élément | Valeur |
|---|---|
| Statut | **Validée (Phase 11, PO, 2026-10-18)** — architecture de référence du MVP ; voir [validation Phase 11](../planning/validation-phase-11.md) |
| Version | 0.2 |
| Date | 2026-10-17 |
| Portée | Architecture système, backend, données, API, multi-tenancy, offline, sécurité, déploiement |
| Hors portée | Code de production, DDL définitif, maquettes UX (Phase 5), backlog détaillé (Phases 6–9) |
| Stack actée | Rust, Axum, Tokio, SQLx, PostgreSQL, Redis, JWT, Argon2id, S3-compatible, Docker, GitHub Actions ; Next.js ; Kotlin/Compose ; Swift/SwiftUI ; monolithe modulaire |

> **Règle BMAD** : aucun code de production n'est écrit pendant cette phase. Les
> extraits SQL, arborescences et séquences ci-dessous sont **conceptuels** et servent
> à valider les décisions, pas à être exécutés.

**Documents de référence**

- [`docs/business/product-brief.md`](../business/product-brief.md)
- [`docs/requirements/prd.md`](../requirements/prd.md)
- [`docs/requirements/use-cases.md`](../requirements/use-cases.md)
- [`docs/model/domain-model.md`](../model/domain-model.md)
- [`docs/ux/report-card-design-proposal.md`](../ux/report-card-design-proposal.md)

---

## 1. Objectifs et périmètre

L'architecture doit rendre réalisables les exigences du PRD avec un **monolithe
modulaire Rust**, fortement isolé par tenant, exploitable en RDC, sur web et mobile
natif, avec un mode hors ligne limité aux présences et aux notes.

### 1.1 Objectifs

1. **Isolation multi-tenant vérifiable**, pas seulement déclarative : RLS, clés
   composites, tests croisés obligatoires.
2. **Frontières de modules explicites**, pour permettre une extraction future sans
   réécrire le domaine.
3. **Sécurité serveur autoritaire** : permissions, tenant, montants, notes et
   décisions sont validés côté serveur.
4. **Offline fiable** pour les usages terrain, sans compromettre l'isolation ni
   l'intégrité financière.
5. **Exploitabilité** : observabilité, migrations versionnées, sauvegardes testées,
   CI/CD reproductible.
6. **Évolutivité progressive** : commencer simplement, sans microservices, mais sans
   verrouiller l'évolution.

### 1.2 Contraintes structurantes

- Français uniquement ; fuseau d'affichage `Africa/Kinshasa` ; stockage UTC.
- USD et CDF avec taux historisé et snapshoté.
- Android et iOS développés séparément, en natif ; pas de Flutter ni React Native.
- Monolithe modulaire au MVP ; pas de microservices.
- Paiements, paie et opérations financières **jamais hors ligne**.
- Audit append-only et isolation tenant non négociables.
- **Hébergement retenu (Q6 résolu par délégation PO)** : AWS `af-south-1`
  (Le Cap), multi-zone, services managés et stockage S3. Le code reste portable
  (Terraform, PostgreSQL standard, S3-compatible) pour permettre un changement de
  fournisseur si la conformité l'exige.

---

## 2. Décisions héritées

| Sujet | Décision |
|---|---|
| Tenancy | Un tenant = un établissement au MVP ; campus optionnels ; multi-écoles en P2/P3 |
| Identité | `User` global, `Person` tenant-scopée, `TenantMembership`, rôles et portées |
| Autorisation | Permissions atomiques, rôles système/personnalisés, `UserRoleScope`, vérification serveur |
| Académique | `EducationLevel → Cycle → Grade → Section → Class` ; `ClassSubject` obligatoires/optionnels |
| Bulletins | Format `RDC-REF-V1` versionné, adaptatif, une décimale, ex æquo alphabétique |
| Finance | Montants en unité mineure, devise d'origine, taux snapshoté, aucune conversion rétroactive |
| Offline | File côté client, idempotence, arbitrage serveur, présences et notes uniquement |
| Auth | E-mail + mot de passe au MVP ; MFA TOTP pour rôles sensibles |
| API | REST JSON `/api/v1`, OpenAPI générée, erreurs stables |
| Stockage | S3-compatible, préfixes par tenant, URLs pré-signées |

---

## 3. Principes d'architecture

| ID | Principe | Conséquence |
|---|---|---|
| A-01 | **Le serveur est autoritaire** | Toute décision métier, permission, tenant, montant ou note est vérifiée côté serveur |
| A-02 | **Isolation par défaut** | Aucune requête métier sans contexte de tenant ; RLS activée et forcée |
| A-03 | **Monolithe modulaire** | Un déploiement, des frontières fortes, des événements internes |
| A-04 | **Base de données relationnelle comme source de vérité** | PostgreSQL ; Redis n'est jamais autoritaire |
| A-05 | **Transactions courtes et explicites** | Une commande = une unité de travail ; pas de transaction ouverte sur un appel réseau |
| A-06 | **Immuabilité des documents émis** | Bulletins publiés, factures, paiements, paies : snapshot + avenant/contre-écriture |
| A-07 | **Idempotence par conception** | Mutations financières, synchronisations et jobs rejouables sans doublon |
| A-08 | **Asynchrone pour les tâches lentes** | PDF, exports, notifications, imports : file durable + worker |
| A-09 | **Pas de logique métier dans les contrôleurs** | HTTP mince ; application et domaine testables sans Axum |
| A-10 | **Pas de dépendance croisée aux tables** | Un module expose une API applicative ou des événements, jamais ses tables |
| A-11 | **Sécurité par défaut** | Moindre privilège, secrets externalisés, uploads scannés, logs sans PII |
| A-12 | **Compatibilité mobile durable** | API versionnée, rétrocompatible sur N-1 ; pas de rupture silencieuse |
| A-13 | **Observabilité dès le MVP** | `request_id`, traces, métriques, audit distinct des logs |
| A-14 | **Évolutivité sans sur-ingénierie** | Un déploiement au MVP ; extraction de services seulement si un besoin mesuré l'exige |

---

## 4. Vue système

### 4.1 Contexte

```mermaid
flowchart LR
  U[Utilisateurs<br/>direction, enseignants, parents, comptables] --> W[Web Next.js]
  U --> A[Android Kotlin]
  U --> I[iOS SwiftUI]
  W --> API[API Rust / Axum]
  A --> API
  I --> API
  API --> PG[(PostgreSQL)]
  API --> RD[(Redis)]
  API --> S3[(Stockage S3)]
  WK[Worker Rust] --> PG
  WK --> RD
  WK --> S3
  WK --> MAIL[Fournisseur e-mail]
  WK --> PUSH[FCM / APNs]
  WK --> PDF[Moteur PDF]
  API --> OTEL[Traces / métriques / logs]
  WK --> OTEL
```

### 4.2 Conteneurs

| Conteneur | Responsabilité | Déploiement |
|---|---|---|
| `web` | Interface web, BFF d'authentification, rendu Next.js | Conteneur Node |
| `api` | API REST, autorisation, orchestration applicative | Conteneur Rust, sans état, réplicable |
| `worker` | Outbox, jobs, PDF, exports, notifications, imports | Conteneur Rust séparé, même image ou image dédiée |
| `postgres` | Source de vérité, RLS, transactions | Service managé recommandé |
| `redis` | Cache, rate limiting, verrous d'optimisation | Service managé |
| `s3` | Documents, PDF, exports, pièces jointes | S3-compatible, bucket privé |
| `mail` / `push` | E-mail transactionnel, notifications mobiles | Fournisseurs externes |
| `clamav` | Analyse antivirus des uploads | Conteneur worker ou sidecar |
| `otel` | Traces, métriques, logs | Collecteur externe |

### 4.3 Chaîne de traitement d'une requête

```mermaid
sequenceDiagram
  participant C as Client
  participant P as Proxy / TLS
  participant M as Middleware Axum
  participant A as Application
  participant T as TenantDb
  participant D as PostgreSQL

  C->>P: HTTPS + Bearer / cookie
  P->>M: requête
  M->>M: request_id, rate limit, JWT, session, tenant
  M->>A: ActorContext + TenantContext
  A->>A: permission + portée + règles métier
  A->>T: commande/requête
  T->>D: BEGIN
  T->>D: SET LOCAL app.tenant_id / app.user_id
  T->>D: SQL paramétré (RLS appliquée)
  D-->>T: résultat filtré
  T->>D: COMMIT
  A-->>M: résultat ou erreur normalisée
  M-->>C: JSON + request_id
```

**Règles**

- Le middleware ne fait qu'authentifier et construire le contexte ; les permissions
  fines sont vérifiées dans la couche applicative, avec la ressource concernée.
- Aucune requête métier ne sort du wrapper `TenantDb` : il ouvre la transaction,
  positionne le contexte RLS et garantit sa réinitialisation.
- Les appels externes (e-mail, S3, PDF) sont interdits à l'intérieur d'une
  transaction ouverte.

---

## 5. Monolithe modulaire

### 5.1 Organisation cible du dépôt

```text
backend/
├── Cargo.toml                 # workspace Rust
├── crates/
│   ├── kernel/                # TenantId, UserId, Money, Erreurs, Clock
│   ├── module-platform/       # abonnements SaaS, plans, facturation plateforme
│   ├── module-tenant/         # tenants, écoles, campus, paramètres
│   ├── module-iam/            # utilisateurs, membres, rôles, permissions, sessions
│   ├── module-academic/       # niveaux, cycles, grades, sections, classes, cours
│   ├── module-people/         # élèves, parents, employés, enseignants
│   ├── module-enrollment/     # inscriptions, historique de classe
│   ├── module-attendance/     # sessions, présences, justificatifs
│   ├── module-assessment/     # évaluations, notes, corrections, résultats
│   ├── module-reportcard/     # templates, bulletins, publication, avenants
│   ├── module-timetable/      # emplois du temps, remplacements
│   ├── module-finance/        # frais, factures, paiements, dépenses, taux
│   ├── module-payroll/        # contrats, paie, paiements de salaires
│   ├── module-library/        # ouvrages, exemplaires, prêts
│   ├── module-notification/   # templates, notifications, préférences
│   ├── module-document/       # métadonnées, uploads, accès aux fichiers
│   ├── module-reporting/      # vues de lecture, exports, rapports
│   ├── module-audit/          # journal append-only
│   ├── module-sync/           # push/pull offline, changement de version
│   ├── api/                   # composition root HTTP (Axum)
│   └── worker/                # composition root des jobs
├── migrations/                # SQLx, forward-only
└── tests/                     # intégration, isolation, contrats
```

Chaque module contient conceptuellement :

```text
module-xxx/
├── domain/          # entités, value objects, invariants, événements
├── application/     # commandes, requêtes, ports, politiques
├── infrastructure/  # SQLx, Redis, S3, providers
└── http/            # routes et DTO propres au module
```

Les binaires `api` et `worker` sont les **racines de composition** : eux seuls
assemblent les modules et injectent les adaptateurs.

### 5.2 Règles de dépendance

1. `kernel` ne dépend d'aucun module métier.
2. Un module ne dépend jamais de l'infrastructure d'un autre module.
3. Un module ne lit ni n'écrit les tables d'un autre module.
4. Les appels synchrones entre modules passent par des **interfaces applicatives
   publiques** (query/command ports), pas par les repositories internes.
5. Les effets asynchrones passent par des **événements de domaine** et l'outbox.
6. `notification`, `audit` et `reporting` sont des consommateurs ; ils ne créent pas
   de dépendance cyclique.
7. `reporting` peut lire des vues en lecture seule explicitement possédées et
   documentées ; aucune écriture, RLS conservée.
8. Le noyau partagé ne contient que des types techniques et des value objects
   stables (`Money`, `TenantId`, `Decimal`), jamais des règles métier d'un module.

### 5.3 Modules et responsabilités

| Module | Responsabilités | Agrégats principaux | Événements publiés |
|---|---|---|---|
| `platform` | Plans, modules souscrits, abonnements, factures SaaS, paiements plateforme | `SubscriptionPlan`, `Subscription`, `SaasInvoice` | `SubscriptionSuspended`, `SaasPaymentRecorded` |
| `tenant` | Tenant, école, campus, année scolaire, paramètres, identité visuelle | `Tenant`, `School`, `Campus`, `AcademicYear` | `TenantSuspended`, `AcademicYearClosed` |
| `iam` | Utilisateurs, membres, invitations, rôles, permissions, sessions, MFA | `User`, `TenantMembership`, `Role`, `Session` | `RoleAssigned`, `SessionRevoked` |
| `academic` | Niveaux, cycles, grades, sections, classes, matières, offres, cours de classe | `Class`, `SubjectOffering`, `ClassSubject` | `ClassSubjectChanged` |
| `people` | Élèves, parents, employés, enseignants, contrats administratifs | `Student`, `Guardian`, `Employee`, `Teacher` | `StudentCreated`, `StaffHired` |
| `enrollment` | Inscription annuelle, affectation de classe, historique | `Enrollment` | `StudentEnrolled`, `StudentTransferred` |
| `attendance` | Sessions, présences, retards, justificatifs | `AttendanceSession`, `AttendanceRecord` | `AttendanceRecorded`, `AbsenceJustified` |
| `assessment` | Évaluations, notes, corrections, catégories, schémas, résultats | `Evaluation`, `Note`, `SubjectResult` | `NotePublished`, `NoteCorrected` |
| `reportcard` | Templates, génération, publication, avenants, classement | `ReportCard`, `ReportCardTemplate` | `ReportCardPublished`, `ReportCardAmended` |
| `timetable` | Créneaux, emplois du temps, conflits, remplacements | `Timetable`, `Substitution` | `TimetablePublished` |
| `finance` | Frais, factures, échéances, paiements, dépenses, taux, caisses | `Invoice`, `Payment`, `ExchangeRate` | `InvoiceIssued`, `PaymentRecorded` |
| `payroll` | Contrats, composants, avances, cycles, paies, paiements | `PayrollRun`, `Payslip` | `PayrollApproved`, `PayrollPaid` |
| `library` | Ouvrages, exemplaires, prêts, retours | `Book`, `Loan` | `LoanCreated`, `LoanReturned` |
| `notification` | Templates, notifications in-app, e-mail, push, préférences | `Notification`, `NotificationTemplate` | `NotificationSent` |
| `document` | Uploads, métadonnées, accès signé, analyse antivirus | `Document` | `DocumentScanned` |
| `reporting` | Rapports, exports, vues de lecture, jobs d'export | `ExportJob` | `ExportCompleted` |
| `audit` | Journal append-only, consultation, export | `AuditLog` | — |
| `sync` | Push/pull offline, idempotence, conflits | `SyncChange` (conceptuel) | `SyncConflictDetected` |

### 5.4 Dépendances entre modules

```mermaid
flowchart TD
  K[kernel]
  T[tenant]
  IAM[iam]
  ACA[academic]
  PEO[people]
  ENR[enrollment]
  ATT[attendance]
  ASM[assessment]
  RCP[reportcard]
  TTB[timetable]
  FIN[finance]
  PAY[payroll]
  LIB[library]
  NOT[notification]
  DOC[document]
  RPT[reporting]
  AUD[audit]
  SYN[sync]
  PLT[platform]

  K --> T
  T --> IAM
  T --> ACA
  T --> PEO
  ACA --> ENR
  PEO --> ENR
  ENR --> ATT
  ACA --> TTB
  PEO --> TTB
  ENR --> ASM
  ACA --> ASM
  ASM --> RCP
  ACA --> RCP
  ENR --> FIN
  PEO --> PAY
  ENR --> LIB
  IAM -. événements .-> NOT
  NOT -. consomme .-> ENR
  RCP -. événements .-> NOT
  FIN -. événements .-> NOT
  ENR --> SYN
  ASM --> SYN
  ATT --> SYN
  PLT --> T
  DOC -. utilisé par .-> RCP
  DOC -. utilisé par .-> FIN
  RPT -. lecture seule .-> ENR
  RPT -. lecture seule .-> ASM
  RPT -. lecture seule .-> FIN
  AUD -. consomme .-> IAM
```

> Les flèches de consommation d'événements sont asynchrones. `reporting` et `audit`
> ne doivent jamais devenir des dépendances de compilation des modules métier.

### 5.5 Événements et outbox transactionnel

Chaque commande qui produit un effet asynchrone écrit, dans **la même transaction** :

1. la modification métier ;
2. l'événement dans une table `outbox_event` (tenant, type, payload, occurred_at) ;
3. éventuellement une entrée d'audit.

Le worker :

- réclame les événements avec un mécanisme de type `FOR UPDATE SKIP LOCKED` ;
- exécute le handler de manière **idempotente** ;
- enregistre le résultat ou l'échec, avec backoff exponentiel et dead-letter ;
- conserve le `tenant_id` et le vérifie avant toute donnée métier ;
- applique une limite de débit par tenant.

**Événements internes, pas un bus externe au MVP.** Aucun Kafka/RabbitMQ au MVP :
la base suffit, reste transactionnelle et évite une infrastructure supplémentaire.

### 5.6 Transactions et cohérence

- Une commande HTTP ouvre une transaction courte ; les lectures composées peuvent
  utiliser une transaction de lecture.
- Les workflows critiques restent dans un seul module : par exemple, paiement +
  affectation + reçu dans `finance`.
- Les workflows inter-modules utilisent des événements et une compensation explicite
  (ex. inscription créée → facture générée par le module finance). L'état
  intermédiaire est visible et réconciliable.
- Les appels réseau (mail, S3, FCM) sont **hors transaction**.
- Les verrous de base protègent les ressources critiques ; les verrous Redis ne sont
  qu'une optimisation et ne garantissent jamais l'intégrité.

---

## 6. Multi-tenancy

### 6.1 Stratégie retenue

**Une base PostgreSQL, un schéma logique partagé, `tenant_id` sur chaque table
métier, RLS activée et forcée.** Ce choix est adapté au SaaS multi-établissements,
aux coûts d'exploitation maîtrisés et au volume du MVP.

Alternatives écartées au MVP :

| Alternative | Raison du rejet |
|---|---|
| Base par tenant | Exploitation et migrations coûteuses, analytics difficile, coût par école |
| Schéma PostgreSQL par tenant | Migrations multipliées, risque d'oubli, complexité de pool |
| `tenant_id` applicatif seul | Une erreur de filtre suffit à créer une fuite ; insuffisant |

### 6.2 Résolution du tenant

Le tenant **n'est jamais** déduit d'un champ client non vérifié.

```mermaid
sequenceDiagram
  participant U as Utilisateur
  participant API as API
  participant DB as PostgreSQL

  U->>API: POST /auth/login (e-mail, mot de passe)
  API->>DB: vérifier Argon2id + membres actifs
  alt une seule appartenance
    API-->>U: access token + refresh token scoped tenant
  else plusieurs appartenances
    API-->>U: ticket de sélection court (5 min)
    U->>API: POST /auth/select-tenant
    API->>DB: revérifier l'appartenance
    API-->>U: access token + refresh token scoped tenant
  end
```

- **Web** : un sous-domaine d'établissement peut préremplir l'écran de connexion,
  mais le serveur ne l'utilise jamais comme autorité. Le token vérifié et
  l'appartenance déterminent le tenant.
- **Mobile** : sélection explicite du tenant après authentification si l'utilisateur
  en a plusieurs ; le cache local est étiqueté par tenant.
- **API** : un en-tête `X-Tenant-Id` éventuel doit correspondre au tenant du token et
  à une appartenance active ; sinon `403`.
- Le changement de tenant est explicite, journalisé, et purge les caches locaux du
  client.

### 6.3 RLS et rôles PostgreSQL

Conceptuellement :

```sql
-- Conceptuel, non exécuté
ALTER TABLE student ENABLE ROW LEVEL SECURITY;
ALTER TABLE student FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON student
  USING (tenant_id = current_setting('app.tenant_id')::uuid)
  WITH CHECK (tenant_id = current_setting('app.tenant_id')::uuid);
```

Règles :

- Toutes les tables métier ont `tenant_id NOT NULL`.
- Les clés primaires et étrangères sont composites lorsque pertinent :
  `UNIQUE (tenant_id, id)`, `FOREIGN KEY (tenant_id, parent_id) REFERENCES parent
  (tenant_id, id)`. Une référence inter-tenant est ainsi structurellement impossible.
- Le rôle applicatif `app_rw` **n'a pas** `BYPASSRLS` et n'est pas propriétaire des
  tables.
- `SET LOCAL app.tenant_id = ...` et `SET LOCAL app.user_id = ...` sont exécutés dans
  chaque transaction. Jamais `SET` au niveau session : le pool réutilise les
  connexions.
- Le wrapper `TenantDb` est le seul point d'accès aux tables métier ; les repositories
  ne reçoivent jamais un pool brut.
- Les tables de plateforme (`User` global, plans, templates globaux) ont un rôle et
  une politique distincts ; elles ne sont jamais accessibles au rôle `app_rw` sans
  chemin applicatif explicite.
- Les jobs asynchrones ouvrent une transaction avec le tenant du payload, vérifient
  son existence et son statut, puis appliquent RLS.
- L'audit et les exports utilisent des rôles séparés, en lecture seule ou écriture
  append-only.

### 6.4 Caches, fichiers et jobs

- **Redis** : clés préfixées `t:{tenant_id}:...`, TTL obligatoire, invalidation
  explicite lors des changements de rôles, de paramètres ou de structure académique.
  Aucune donnée d'un tenant ne doit pouvoir être servie à un autre, même en cas de
  collision de clé.
- **S3** : préfixe `tenants/{tenant_id}/...`, bucket privé, chiffrement au repos,
  accès uniquement par URL pré-signée courte. Les URLs ne sont jamais publiques et
  ne révèlent pas un chemin devinable.
- **Jobs** : le payload contient `tenant_id`, vérifié avant exécution ; un job ne
  peut pas scanner toutes les données sans rôle plateforme explicite.
- **Logs** : `tenant_id` journalisé comme identifiant, jamais de contenu métier
  d'un autre tenant ; pas de secrets ni de PII inutile.

### 6.5 SUPER_ADMIN et accès support

- L'administration plateforme est un **plan de contrôle séparé** : tables globales,
  routes distinctes, authentification MFA.
- Un SUPER_ADMIN n'accède pas aux données d'un tenant par défaut.
- L'accès support exige une autorisation explicite du tenant, un motif, une durée
  limitée, un rôle restreint (lecture seule par défaut), une session distincte et
  une trace d'audit avec `support_access_id`.
- Aucun "impersonation" silencieux : l'interface indique clairement le mode support,
  et toute écriture exige une autorisation supplémentaire.

### 6.6 Tests d'isolation obligatoires

La CI exécute une suite dédiée qui tente, pour chaque module exposé :

1. l'accès par identifiant d'un autre tenant ;
2. l'accès par changement de paramètre/chemin ;
3. l'ajout d'un `tenant_id` forgé dans un payload ;
4. la lecture via le mauvais cache Redis ;
5. l'accès à une URL S3 signée d'un autre tenant ;
6. l'exécution d'un job avec un tenant forgé ;
7. l'oubli du contexte `SET LOCAL` (doit échouer, pas renvoyer des lignes) ;
8. l'utilisation du rôle DB applicatif sans politique RLS.

Une seule fuite détectée bloque la fusion.

---

## 7. Identité, sessions et autorisation

### 7.1 Modèle

```text
User (global, e-mail unique)
  └── TenantMembership (tenant, statut)
        ├── UserRole (rôles)
        │     └── UserRoleScope (école, campus, niveau, grade, section, classe)
        └── Person (tenant) ── Employee / Teacher / Guardian
```

- Un `User` peut appartenir à plusieurs tenants ; chaque appartenance est distincte.
- `Person` et les profils métier sont tenant-scopés.
- Les permissions ne sont pas dupliquées dans le token : le serveur les résout et les
  met en cache avec un numéro de version.

### 7.2 Authentification

| Élément | Décision proposée |
|---|---|
| Mot de passe | Argon2id, paramètres calibrés, longueur minimale 12, blocage progressif |
| Access token | JWT signé, durée 15 min, `sub`, `sid`, `tenant_id`, `ver`, `jti` |
| Refresh token | Opaque, 256 bits, haché au repos, rotation à chaque usage |
| Réutilisation | Détection et révocation de toute la famille de tokens |
| Révocation | Session, appareil, toutes les sessions, désactivation du compte |
| MFA | TOTP pour SUPER_ADMIN, SUPER_COMPTABLE, comptable, promoteur et rôles sensibles |
| Réinitialisation | Jeton à usage unique, courte durée, haché, sans énumération de comptes |
| Biométrie | Déverrouillage local seulement ; ne remplace jamais le token serveur |
| Web | Refresh en cookie `HttpOnly`, `Secure`, `SameSite=Lax` ; access côté BFF |
| Mobile | Refresh dans Keystore/Keychain ; access en mémoire ; jamais dans Room |

Le token d'accès ne contient **aucune permission détaillée**. Il contient une version
de session et de tenant ; une révocation ou un changement de rôle est détecté côté
serveur, sans attendre l'expiration complète.

### 7.3 Autorisation

Deux niveaux indissociables :

1. **Permission atomique** : `student.read`, `grade.publish`, `payroll.approve`,
   `exchange_rate.manage`, etc.
2. **Portée contextuelle** : école, campus, niveau, grade, section, classe, matière.

Le contrôle s'effectue dans la couche applicative :

```text
autoriser(acteur, permission, ressource)
  → possède la permission ?
  → la portée couvre-t-elle la ressource ?
  → la ressource appartient-elle au tenant actif ?
  → la règle métier est-elle satisfaite ?
```

- Les routes ne suffisent jamais : la même route peut servir plusieurs portées.
- Les listes sont filtrées côté requête selon les portées ; un filtre client n'est
  jamais une sécurité.
- **Anti-escalade** : on ne peut attribuer un rôle ou une permission que si on
  possède soi-même les permissions concernées, dans une portée au moins égale.
- Les rôles système sont non modifiables dans leurs permissions.
- Les changements de rôle/portée incrémentent une version de cache et produisent un
  audit ; le retrait prend effet sans attendre le prochain token.

### 7.4 Actions sensibles

Réauthentification ou MFA de step-up proposée pour :

- approbation et paiement de paie ;
- modification d'un taux de change validé ;
- attribution d'un rôle sensible ;
- accès support ;
- export massif de données personnelles ;
- annulation d'un paiement ou d'une facture.

---

## 8. Données et persistance

### 8.1 Conventions

| Sujet | Convention |
|---|---|
| Identifiants | UUIDv7 générés côté application, triables dans le temps |
| Horodatage | `timestamptz` en UTC ; affichage `Africa/Kinshasa` |
| Dates métier | `date` pour les dates sans heure (année scolaire, échéance) |
| Montants | `bigint` en unité mineure + code devise ; jamais de flottant |
| Devises | USD et CDF ; exposant de devise respecté (CDF entier, USD centimes) |
| Notes | Type décimal à précision fixe ; jamais de flottant |
| Référence humaine | Séquence par tenant (factures, reçus, bulletins) avec contrainte d'unicité |
| JSON | `jsonb` pour les snapshots et métadonnées, jamais pour les invariants relationnels |
| Suppression | Logique (`archived_at`) pour les entités historiques ; physique réservée aux brouillons sans dépendance |

### 8.2 Immuabilité et corrections

- Factures émises, paiements validés, paies approuvées, bulletins publiés : **aucune
  mise à jour destructive**.
- Correction par avenant, contre-écriture, ou nouveau document, avec référence au
  document d'origine et audit.
- Les snapshots contiennent toutes les valeurs et règles utilisées (taux, coefficients,
  maxima, formule, règle annuelle, décision, version de template).
- Les séquences de numérotation ne reculent jamais et sont transactionnelles.

### 8.3 Échange USD/CDF

- Le taux est saisi et validé par le comptable, avec source, auteur et horodatage.
- Il est immuable dès son utilisation sur une facture, un paiement, une paie ou un
  rapport figé.
- Chaque transaction financière référence le taux utilisé et l'équivalent dans la
  devise de référence du tenant.
- Aucun recalcul rétroactif ; les rapports affichent la devise d'origine et
  l'équivalent figé.
- Un taux nouveau s'applique aux nouvelles opérations, jamais aux anciennes.

### 8.4 Migrations

- SQLx migrations, **forward-only**, numérotées et versionnées.
- Stratégie expand/contract pour les changements incompatibles : ajouter, migrer les
  données, basculer le code, supprimer plus tard.
- Aucune migration destructive dans la même livraison que le code qui la rend sûre.
- Les migrations sont testées sur une copie de données représentative et exécutées
  par un job dédié avant le déploiement applicatif.
- Chaque table métier possède `created_at`, `updated_at`, `version` (optimistic
  concurrency) lorsque pertinente.
- Index composites commençant par `tenant_id` ; revue systématique des requêtes
  lentes.

### 8.5 Partitionnement et rétention

Candidats au partitionnement (mensuel ou annuel) :

- `audit_log` (mensuel, dès le MVP) ;
- `notification` et `sync_change` (mensuel) ;
- `attendance_record` (année/période) ;
- `note` et `payment` si le volume l'exige.

La rétention est configurable par tenant et conforme à la politique validée (Q29).
L'export complet d'un tenant (NFR-020) produit un format documenté, sans secrets.

### 8.6 Sauvegardes

- PITR PostgreSQL, RPO ≤ 15 min ; snapshot quotidien ; rétention selon politique.
- Sauvegardes chiffrées, testées trimestriellement par une restauration réelle.
- Versioning sur le stockage objet ; suppression protégée.
- RTO ≤ 4 h au MVP.

### 8.7 Confidentialité et droits des personnes

- **Minimisation** : ne collecter que les données nécessaires à la scolarité, aux
  paiements, à la paie et aux obligations légales.
- **Consentement parental** : enregistrer le consentement/refus du parent ou tuteur
  pour les traitements qui l'exigent, avec la version du texte, la date, l'auteur et
  la preuve associée ; le retrait est historisé, jamais effacé.
- **Droit d'accès et de correction** : un workflow de demande permet de constituer
  l'export des données d'un élève/parent, de tracer la demande, la réponse et les
  corrections apportées.
- Les exports de données personnelles sont chiffrés, à durée de vie limitée, et
  accessibles uniquement aux personnes autorisées ; chaque accès est audité.
- La politique de rétention et d'anonymisation dépend du droit congolais (Q29) et
  s'applique par tenant, avec des exceptions justifiées pour les documents
  comptables et les bulletins publiés.
- Impact à valider avec le PO : le catalogue de permissions devra probablement
  inclure des permissions dédiées à la gestion des consentements et des demandes
  d'accès/correction (voir QA-11).

---

## 9. API et contrats

### 9.1 Principes

- REST JSON, préfixe `/api/v1`.
- OpenAPI 3.1 tirée du code et des réponses observées pendant les tests, versionnée dans
  `docs/api/openapi.json` et vérifiée par la CI ([docs/api](../api/README.md)).
- Même API pour web, Android et iOS ; aucun endpoint spécifique à un écran.
- Transport HTTPS uniquement ; en-têtes de sécurité standard.
- Réponses et erreurs stables, documentées, sans fuite d'existence inter-tenant.

### 9.2 Erreurs

```json
{
  "code": "GRADE_PERIOD_LOCKED",
  "message": "La période est verrouillée.",
  "details": [],
  "request_id": "req_..."
}
```

- `401` non authentifié, `403` non autorisé, `404` inexistant **ou hors tenant**,
  `409` conflit de version/idempotence, `422` validation, `429` limite de débit.
- Aucune trace technique, requête SQL ou secret dans la réponse.

### 9.3 Listes et synchronisation

- Listes d'administration : `page`, `page_size` (max 100), tri et filtres validés
  côté serveur.
- Synchronisation mobile : curseur serveur (`updated_since` / `cursor`), pas de
  pagination par offset.
- Les totaux ne sont calculés que si leur coût est maîtrisé ; sinon, compteur
  approximatif ou endpoint dédié.

### 9.4 Idempotence et concurrence

- `Idempotency-Key` obligatoire pour paiements, factures, paie et synchronisations.
- Même clé + même payload = même résultat, sans doublon.
- Même clé + payload différent = `409`.
- `version` / `If-Match` pour les mises à jour sensibles ; conflit explicite.
- Les webhooks de paiement (post-MVP) sont signés, horodatés et rejouables.

### 9.5 Limites et quotas

- Rate limiting Redis par IP, utilisateur et tenant.
- Limites plus strictes sur `/auth/*`, exports, génération de PDF, imports.
- Taille maximale de requête et de lot de synchronisation.
- Timeouts serveur et budget de requête ; pas de requête illimitée.
- Réponses `429` avec `Retry-After`.

### 9.6 Fichiers

1. Le client demande une URL pré-signée avec type MIME, taille et usage.
2. Le serveur vérifie permission, tenant, quota et extension autorisée.
3. Le client téléverse directement vers S3.
4. Le client appelle un endpoint de finalisation.
5. Le worker analyse le fichier (antivirus), vérifie la signature réelle, supprime
   les métadonnées EXIF et marque le document `ready` ou `quarantined`.
6. Le téléchargement passe par une URL signée courte, privée, avec
   `Content-Disposition: attachment`.

Aucun bucket public. Aucun chemin fourni par le client n'est utilisé comme clé S3.

---

## 10. Hors ligne et synchronisation

### 10.1 Périmètre

| Autorisé hors ligne | Interdit hors ligne |
|---|---|
| Consultation de l'emploi du temps, listes de classe, référentiels autorisés | Paiements, factures, encaissements |
| Saisie de présences et de notes | Paie, dépenses, taux de change |
| File de mutations idempotentes | Toute opération financière |
| Consultation des notes/bulletins publiés mis en cache | Modification de bulletins publiés |

### 10.2 File locale

Chaque client (Room sur Android, SwiftData sur iOS) conserve une file :

```text
client_mutation_id (UUID)
idempotency_key
tenant_id / user_id
mutation_type
entity_id / evaluation_id / session_id
base_version
payload
created_at
status: PENDING | SYNCING | SYNCED | FAILED
attempts / last_error
synced_at
```

- Remplissage chiffré lorsque la plateforme le permet ; sinon, protection par
  système de fichiers + Keychain/Keystore pour les secrets.
- Purge à la déconnexion, au changement de tenant et sur révocation à distance.
- Une base locale ne contient jamais de données d'un autre tenant ou d'un enfant
  non lié.

### 10.3 Push / pull

```mermaid
sequenceDiagram
  participant M as Mobile
  participant S as API /sync
  participant DB as PostgreSQL

  M->>S: POST /sync/push (lot idempotent)
  loop chaque mutation
    S->>DB: vérifier appartenance, portée, idempotence, version
    alt appliquée
      DB-->>S: succès + nouvelle version
    else doublon identique
      DB-->>S: succès idempotent
    else conflit
      DB-->>S: 409 + valeur serveur
    end
  end
  S-->>M: statut par mutation
  M->>S: GET /sync/pull?cursor=...
  S-->>M: changements autorisés + nouveau curseur
```

- Lot maximal borné (ex. 100 mutations) ; réponse par mutation, jamais un succès
  global ambigu.
- Backoff exponentiel avec jitter ; erreurs irrécupérables signalées à l'utilisateur.
- Le serveur enregistre un horodatage de réception ; l'horodatage client n'est pas
  utilisé pour l'ordre.
- La synchronisation est visible : badge, écran dédié, détail des erreurs, bouton
  « réessayer ».

### 10.4 Conflits

| Domaine | Stratégie |
|---|---|
| Présences | Clé session/élève ; doublon identique = succès ; modification concurrente = version serveur gagnante, client notifié |
| Notes | Clé évaluation/élève ; doublon identique = succès ; valeurs divergentes = `409`, résolution par un rôle autorisé, audit |
| Référentiels | Le serveur reste autoritaire ; le client rafraîchit |
| Finance et paie | Aucun mode hors ligne |

Le principe est **serveur autoritaire**, avec conflit explicite plutôt que fusion
silencieuse. Toute résolution est auditée.

### 10.5 Sécurité offline

- Token expiré : l'application demande une réauthentification avant de pousser.
- Rôle retiré ou tenant suspendu : le serveur refuse ; le client purge son cache sur
  la réponse.
- Le déverrouillage biométrique protège la session locale, sans prolonger le token
  serveur.
- Les journaux de synchronisation ne contiennent pas de contenu métier sensible.

---

## 11. Modules métier critiques

### 11.1 Académique et cours de classe

- `ClassSubject` est la source des lignes d'emploi du temps, d'évaluation et de
  bulletin.
- Les affectations (`TeachingAssignment`, `HomeroomAssignment`) et les entrées
  d'emploi du temps référencent un `ClassSubject` actif et cohérent.
- La désactivation d'un cours est tracée ; les bulletins publiés restent inchangés.
- Les offres de matières portent les coefficients par défaut ; la classe peut les
  surcharger.

### 11.2 Évaluation et bulletins

- Les notes sont saisies par évaluation et par élève ; la publication verrouille.
- Le bulletin est généré en brouillon, prévisualisé, puis publié.
- La génération PDF est un job asynchrone : données snapshotées → rendu → stockage →
  checksum.
- Le format `RDC-REF-V1` est versionné ; un bulletin publié conserve sa version de
  template et son snapshot.
- Le classement est calculé côté serveur, avec ex æquo alphabétique et arrondi
  d'affichage à une décimale.
- Les avenants référencent le bulletin d'origine ; aucun écrasement.

### 11.3 Finance

- Toute écriture financière est en ligne et idempotente.
- Une facture émise est immuable ; correction par avoir/contre-écriture.
- Un paiement est affecté à une ou plusieurs échéances dans une transaction ; le
  total affecté ne dépasse jamais le paiement.
- Les reçus sont numérotés par tenant et stockés comme documents immuables.
- Les montants en devise d'origine et l'équivalent au taux snapshoté sont conservés.
- Aucun recalcul lors d'un changement de taux.

### 11.4 Paie

- Cycle de paie : brouillon → vérifié → approuvé → payé.
- Séparation des tâches : créateur, approbateur et payeur distincts ; vérifiée côté
  serveur.
- Un cycle approuvé est immuable ; paiement unique, idempotent.
- Bulletins de paie générés en PDF, stockés et accessibles par permission.
- Aucune saisie hors ligne.

### 11.5 Notifications, documents, rapports

- Notification : événement → template français → rendu → envoi e-mail/push/in-app.
  Les notifications push ne contiennent pas de données sensibles ; l'application
  récupère le détail après authentification.
- Documents : métadonnées en base, contenu S3, accès signé, analyse antivirus.
- Exports : job asynchrone, suivi d'état, URL signée courte, expiration, audit.
- Reporting : vues en lecture seule, filtres par tenant et portée, exports limités.

---

## 12. Frontends

### 12.1 Web — Next.js

- App Router ; composants serveur pour les écrans de consultation, composants client
  pour les formulaires.
- **BFF** : les cookies `HttpOnly` contiennent la session ; le navigateur ne manipule
  jamais directement l'access token ni le refresh token.
- React Hook Form + Zod pour les formulaires ; TanStack Query pour le cache client.
- Tailwind + shadcn/ui ; accessibilité WCAG 2.1 AA.
- Le sous-domaine du tenant est un **contexte d'affichage** ; l'autorisation reste
  serveur.
- CSP stricte, protection CSRF, en-têtes de sécurité, pas de secret côté client.

### 12.2 Android — Kotlin/Compose

- UI Jetpack Compose + Material 3 ; ViewModel + StateFlow/Flow.
- `minSdk` 26 (Android 8.0), cible stable récente ; support des appareils
  d'entrée de gamme.
- Couche data : Ktor (ou client généré), Room chiffré, DataStore pour les préférences
  non sensibles.
- WorkManager pour la synchronisation et les tâches différées ; FCM pour les
  notifications.
- Keystore pour les tokens ; déverrouillage biométrique optionnel.
- Base locale étiquetée tenant, purgée au changement de compte/tenant.
- Navigation adaptée aux rôles ; écrans critiques (présences, notes) disponibles
  hors ligne avec état explicite. Encaissement et paie restent en ligne uniquement.

### 12.3 iOS — SwiftUI

- SwiftUI + Swift Concurrency ; couche data avec SwiftData et Keychain.
- iOS 16 minimum, cible stable récente ; support des appareils d'entrée de gamme.
- BackgroundTasks pour la synchronisation ; APNs pour les notifications.
- Face ID/Touch ID pour déverrouiller la session locale.
- Même contrat OpenAPI et mêmes règles de conflit que Android.
- Protection des fichiers et purge au changement de tenant.
- Encaissement et paie restent en ligne uniquement.

### 12.4 Contrat partagé

- Une seule API versionnée ; génération de clients à partir d'OpenAPI.
- Les évolutions sont additives ; mobile N-1 supporté au moins une version.
- Les messages d'erreur sont traduits côté client à partir de codes stables, pas
  réinventés par écran.
- Accessibilité et offline testés sur les deux plateformes, pas seulement sur le web.

---

## 13. Sécurité

### 13.1 Menaces et parades

| Menace | Parade principale |
|---|---|
| Fuite inter-tenant / IDOR | RLS forcée, clés composites, portées, tests croisés |
| Escalade de privilèges | Permission + portée vérifiées serveur, anti-escalade, audit |
| Vol de token | Access court, refresh rotatif haché, cookies HttpOnly, Keystore/Keychain |
| Réutilisation de refresh token | Détection, révocation de famille, alerte |
| Force brute | Rate limiting, blocage progressif, MFA, réponses non énumérantes |
| Injection SQL | SQLx paramétré, aucune concaténation, RLS |
| XSS | CSP stricte, échappement, pas de token en localStorage |
| CSRF | Cookies SameSite, jeton CSRF sur mutations web |
| Upload malveillant | Bucket privé, pré-signed, taille/type, antivirus, quarantaine |
| SSRF | Aucune récupération d'URL arbitraire ; allowlist de fournisseurs |
| Fuite de secrets | Gestionnaire de secrets, rotation, logs redactés |
| Altération d'audit | Rôle DB append-only, partitionnement, export externe |
| Déni de service | Quotas, timeouts, taille maximale, rate limiting |
| Chaîne d'approvisionnement | Lockfiles, audits de dépendances, SBOM, actions épinglées |

### 13.2 Secrets et clés

- Aucun secret dans le dépôt ; secrets d'exécution injectés par le gestionnaire de
  secrets de l'environnement.
- Clés JWT asymétriques avec `kid`, rotation et publication JWKS.
- Refresh tokens et jetons d'invitation hachés au repos.
- Sauvegardes et buckets chiffrés ; clés gérées séparément.
- Accès aux secrets limité par environnement et audité.

### 13.3 Journalisation et PII

- Jamais de mot de passe, token, clé, numéro de carte ou contenu médical dans les logs.
- Les identifiants tenant/utilisateur sont journalisés de façon contrôlée ; les noms
  et coordonnées ne sont pas nécessaires pour diagnostiquer.
- Les erreurs renvoyées au client ne contiennent ni SQL ni trace interne.
- L'audit métier est distinct des logs techniques et ne contient pas de secrets.

### 13.4 Audit

Événements minimaux : authentification, changement de mot de passe/MFA, attribution
ou retrait de rôle, accès support, création/modification/suppression d'élève,
publication/correction de notes ou bulletins, opérations financières, paie, export
massif, modification de paramètres et de taux.

Chaque entrée contient : acteur, tenant, action, ressource, valeurs avant/après
(sensibles masquées), IP, appareil, `request_id`, horodatage.

---

## 14. Observabilité et exploitation

### 14.1 Logs et traces

- Logs structurés JSON avec `request_id`, `trace_id`, `tenant_id`, route, statut,
  latence, module ; redaction des PII.
- OpenTelemetry pour les traces API → DB → worker ; propagation W3C.
- Échantillonnage configurable ; conservation des erreurs à 100 %.

### 14.2 Métriques

- HTTP : débit, p95/p99, taux d'erreur par route.
- PostgreSQL : connexions, saturation, requêtes lentes, verrous.
- Redis : latence, hits/misses, mémoire.
- Jobs : profondeur, âge, échecs, dead-letter.
- Synchronisation : lots, conflits, échecs par tenant/appareil.
- Auth : échecs, verrouillages, rate limits.
- Métier : bulletins générés, paiements enregistrés, exports, notifications.
- Sécurité : refus inter-tenant, violations RLS, accès support.

### 14.3 Alertes

- p95 au-dessus du budget pendant 5 min.
- Taux 5xx > seuil ; pool DB saturé ; sauvegarde échouée.
- File de jobs > seuil ou âge > seuil.
- Échecs de synchronisation massifs ou pour un tenant.
- Pic d'échecs d'authentification ou de refus tenant.
- Échec de génération PDF / paiement anormal.

### 14.4 Santé

- `/health/live` : processus vivant.
- `/health/ready` : DB, Redis, stockage, migrations à jour.
- Pas de données sensibles dans les réponses de santé.

---

## 15. Performance et scalabilité

### 15.1 Budgets

| NFR | Cible | Moyens |
|---|---|---|
| NFR-001 | p95 < 300 ms lectures, < 800 ms écritures | Index tenant, requêtes bornées, cache référentiel |
| NFR-002 | listes ≤ 100, exports asynchrones | Pagination, jobs |
| NFR-003 | mobile sur réseau lent | Cache local, compression, payloads minimaux |
| NFR-004 | 99,5 % MVP | Réplicas, health checks, déploiement sans coupure |
| NFR-005 | RPO 15 min / RTO 4 h | PITR, sauvegardes testées |
| NFR-017 | dizaines de milliers d'élèves/tenant | Index, partitionnement, montée horizontale |

### 15.2 Leviers

- Index composites `(tenant_id, ...)` sur toutes les requêtes fréquentes.
- Éviter les N+1 ; chargement explicite par lots.
- Cache Redis des référentiels peu changeants, avec TTL et invalidation.
- Génération PDF et exports hors requête HTTP.
- Pool de connexions dimensionné ; timeouts et circuit breakers sur les fournisseurs.
- API sans état, réplicable horizontalement ; worker séparé.
- Quotas par tenant pour éviter le bruit entre établissements.
- Plan de montée en charge : vertical d'abord, réplicas de lecture pour le reporting
  ensuite, partitionnement des tables volumineuses.

### 15.3 Tests de charge

- Pointe de présence du matin (forte concurrence sur les mêmes classes).
- Saison des bulletins (génération massive de PDF).
- Échéances de frais (pics de paiements).
- Synchronisation de lots mobiles après une panne réseau.

---

## 16. Déploiement, CI/CD et exploitation

### 16.1 Environnements

| Environnement | Usage |
|---|---|
| `dev` | Postgres/Redis/MinIO locaux via Docker Compose |
| `staging` | Données synthétiques, tests de migration, E2E, validation PO |
| `production` | Données réelles, sauvegardes, surveillance |

### 16.2 Images et services

- Image `api` : binaire Rust + migrations disponibles.
- Image `worker` : même code, binaire worker, moteur PDF.
- Image `web` : Next.js en mode production.
- Job de migration séparé, exécuté avant le déploiement.
- ClamAV/service d'analyse dans l'environnement worker.
- Aucun service ne tourne en root dans le conteneur.

### 16.3 CI/CD GitHub Actions

Pipeline minimal :

1. `cargo fmt --check`, `cargo clippy -D warnings`.
2. Tests unitaires, propriétés et intégration PostgreSQL/Redis/MinIO.
3. Suite d'isolation multi-tenant **bloquante**.
4. Vérification OpenAPI et des migrations.
5. Audit dépendances, SBOM, scan d'image.
6. Web : lint, typecheck, tests, build, E2E Playwright.
7. Android : lint, tests, build ; iOS : build/tests sur runner macOS.
8. Construction d'images, signature, déploiement staging, smoke tests.
9. Promotion production avec approbation manuelle.

### 16.4 Migrations et déploiement sans coupure

- Expand/contract, migrations compatibles N-1.
- API réplicable : rolling ou blue/green.
- Worker drainé avant arrêt ; jobs idempotents.
- Rollback applicatif possible ; rollback de schéma non destructif.
- Mobile : déploiement progressif, rétrocompatibilité API.

### 16.5 Hébergement (Q6 résolu)

**Décision** : AWS région **`af-south-1` (Le Cap, Afrique du Sud)**, choisie pour
la latence depuis la RDC et la disponibilité de services managés compatibles avec
la stack (PostgreSQL, Redis, S3, conteneurs).

| Élément | Choix |
|---|---|
| Réseau | VPC dédié, 2 à 3 zones de disponibilité, sous-réseaux privés |
| Calcul | Conteneurs sur ECS Fargate derrière un ALB ; workers séparés |
| Base | Amazon RDS PostgreSQL Multi-AZ, PITR, sauvegardes chiffrées |
| Cache/files | ElastiCache Redis Multi-AZ ; S3 privé, versionné, chiffré KMS |
| Entrée | Route 53 + AWS WAF ; CloudFront pour les assets statiques uniquement |
| Secrets | AWS Secrets Manager + rotation ; accès CI par OIDC, sans clé longue durée |
| Comptes | Comptes AWS séparés pour production, staging et sauvegardes |
| IaC | Terraform versionné ; aucune ressource critique créée manuellement |
| Reprise | Sauvegardes chiffrées répliquées vers `eu-west-1` ; usage DR uniquement |

Contraintes maintenues : sortie réseau contrôlée, allowlist des fournisseurs
e-mail/push/paiement, aucun service exclusif non substituable, export complet des
données d'un tenant. La conformité juridique de la localisation hors RDC reste à
confirmer avant la production (Q29) ; en cas d'exigence contraire, l'architecture
permet de conserver la production et la reprise dans `af-south-1`.

### 16.6 Reprise d'activité

- PITR + snapshots + stockage objet versionné.
- Procédure documentée de restauration et de bascule.
- Exercice trimestriel ; RPO/RTO mesurés et consignés.
- Export d'un tenant indépendant de la restauration globale.

---

## 17. Tests et qualité

### 17.1 Stratégie

| Niveau | Contenu | Garde-fou |
|---|---|---|
| Unitaire | Invariants de domaine, formules, arrondis, montants, permissions | CI bloquante |
| Propriétés | Somme pondérée, seuils, idempotence, conversions | Génération de cas limites |
| Intégration | Repositories, RLS, transactions, outbox, jobs | PostgreSQL/Redis/MinIO réels |
| Isolation | Tentatives inter-tenant sur tous les modules | **Obligatoire et bloquante** |
| Contrat | OpenAPI, clients générés, compatibilité N-1 | Diff automatique |
| E2E | Web (Playwright), Android, iOS | Parcours critiques |
| Offline | Coupure réseau, doublons, conflits, purge | Scénarios de chaos |
| Charge | Présences, bulletins, paiements | Seuils NFR |
| Sécurité | OWASP, uploads, auth, rate limit | Scan et tests ciblés |

### 17.2 Cas critiques à couvrir

- Accès à un élève, une note, un paiement ou un document d'un autre tenant.
- Changement de tenant sans rejet.
- Rôle retiré mais token encore valide.
- Refresh token rejoué.
- Paiement soumis deux fois avec la même clé.
- Note offline dupliquée puis modifiée sur un autre appareil.
- Bulletin publié modifié par un changement de coefficient ultérieur.
- Génération de bulletin avec des cours optionnels et un nombre variable de lignes.
- Taux USD/CDF modifié après une facture.
- Job exécuté avec un tenant forgé.
- Upload d'un fichier malveillant ou d'un type déguisé.

### 17.3 Définition de Done architecturale

Chaque story future devra démontrer :

- permission et portée testées ;
- isolation tenant testée ;
- idempotence si mutation sensible ;
- audit des actions sensibles ;
- observabilité (logs/metrics/traces) ;
- migration compatible ;
- tests automatisés passants.

---

## 18. ADR — décisions d'architecture

| ID | Décision | Justification | Statut |
|---|---|---|---|
| ADR-001 | Monolithe modulaire Rust | Simplicité d'exploitation, cohérence transactionnelle, extraction future | Proposé |
| ADR-002 | Une base PostgreSQL, schéma partagé + RLS | Coût, migrations, isolation défense en profondeur | Proposé |
| ADR-003 | Clés composites et `tenant_id` partout | Empêche structurellement les références inter-tenant | Proposé |
| ADR-004 | Outbox + worker PostgreSQL | Fiable, transactionnel, sans infrastructure de bus au MVP | Proposé |
| ADR-005 | Redis non autoritaire | Cache et rate limiting uniquement ; pas de perte de données | Proposé |
| ADR-006 | Access JWT court + refresh opaque rotatif | Révocation rapide, réutilisation détectée | Proposé |
| ADR-007 | Web par BFF + cookies HttpOnly | Réduit le vol de tokens par XSS | Proposé |
| ADR-008 | REST/OpenAPI versionnée | Contrat unique web/mobile, génération de clients | Proposé |
| ADR-009 | UUIDv7 | Tri temporel et indexation efficiente | Proposé |
| ADR-010 | Montants en unité mineure + taux snapshoté | Exactitude financière, pas de recalcul rétroactif | Acté (PO) |
| ADR-011 | Offline limité aux présences et notes, serveur autoritaire | Risque maîtrisé, pas de finance hors ligne | Acté (PO) |
| ADR-012 | S3 privé + préfixes tenant + URLs signées + antivirus | Sécurité des documents | Proposé |
| ADR-013 | Format `RDC-REF-V1` versionné | Conformité évolutive sans réécriture | Acté (PO) |
| ADR-014 | PDF généré côté serveur, jamais par le client | Intégrité, versionnement, audit | Proposé |
| ADR-015 | AWS `af-south-1` avec abstractions portables | Latence RDC, services managés, sortie possible | Acté (PO) |
| ADR-016 | Français seulement, UTC stocké, `Africa/Kinshasa` affiché | Cohérence des dates et des règles | Acté (PO) |
| ADR-017 | Multi-AZ + sauvegardes DR chiffrées vers `eu-west-1` | RPO/RTO sans dépendre d'une seule zone | Proposé |

---

## 19. Risques et questions ouvertes

### 19.1 Risques architecturaux

| ID | Risque | Impact | Mitigation |
|---|---|---|---|
| RA-01 | Oubli de contexte RLS sur une connexion | Fuite inter-tenant | Wrapper `TenantDb`, rôle sans BYPASSRLS, tests bloquants |
| RA-02 | Contournement des frontières de modules | Couplage, régressions | Revue d'architecture, règles de dépendance, pas d'accès direct aux tables |
| RA-03 | Conflits offline mal résolus | Notes/presences erronées | Version serveur, conflit explicite, audit, tests de chaos |
| RA-04 | Coût/latence de génération PDF | Saison des bulletins | Worker, file, quotas, prévisualisation, tests de charge |
| RA-05 | Dépendance à un fournisseur cloud | Portabilité | S3-compatible, PostgreSQL standard, pas de services exclusifs |
| RA-06 | Latence depuis la RDC | UX dégradée | Région proche, cache, payloads compacts, mesure réelle |
| RA-07 | Bruit entre tenants | Un tenant sature la plateforme | Quotas, files équitables, metrics par tenant |
| RA-08 | Complexité des rôles/portées | Erreurs d'autorisation | Modèle simple, tests, audit, anti-escalade |
| RA-09 | Rétention/PII non conforme | Risque juridique | Politique validée (Q29), minimisation, purge |
| RA-10 | Migration destructrice | Perte de données | Expand/contract, tests, sauvegarde, revue |
| RA-11 | Appareils mobiles limités | Offline peu fiable | Stockage borné, compression, purge, tests bas de gamme |
| RA-12 | Fuite de secrets | Compromission | Gestionnaire de secrets, rotation, scan CI |

### 19.2 Questions ouvertes

| ID | Sujet | Bloque | Recommandation |
|---|---|---|---|
| QA-01 | Hébergement et localisation (Q6) | **Résolu (PO, 2026-10-17)** : AWS `af-south-1`, DR `eu-west-1` | Conformité juridique à confirmer avant production |
| QA-02 | Moteur PDF (Typst ou navigateur headless) | Implémentation bulletins | Spike comparatif en Phase 6 ; rendu déterministe |
| QA-03 | Sous-domaines tenant ou domaine personnalisé | Web/production | Sous-domaines par défaut ; domaine personnalisé P2 |
| QA-04 | Fournisseur e-mail et push | Implémentation notifications | Choisir un fournisseur transactionnel avec journal de rebond |
| QA-05 | Gestion des clés de sauvegarde | Production | KMS managé ou coffre de secrets, rotation documentée |
| QA-06 | Rétention/anonymisation (Q29) | Conformité | Conseil juridique congolais |
| QA-07 | Version minimale Android/iOS (Q30) | **Résolu (PO, 2026-10-17)** : Android API 26+, iOS 16+ | Vérifier le parc réel en recette |
| QA-08 | Politique de conflit offline par domaine | UX Phase 5 | Valider les écrans de conflit avec les enseignants |
| QA-09 | Taille maximale et types de fichiers | Uploads | Images et PDF uniquement au MVP |
| QA-10 | Reporting : vues SQL ou read model dédié | Volume | Vues en lecture seule au MVP ; read model si nécessaire |
| QA-11 | Permissions de confidentialité et de consentement | Phase 6 (impact PRD) | Ajouter `consent.manage` et `privacy.request.manage` au catalogue après validation PO |

---

## 20. Traçabilité et critères de sortie

### 20.1 Traçabilité des NFR

| NFR | Section d'architecture |
|---|---|
| NFR-001..003 Performance | § 15 |
| NFR-004..005 Disponibilité/résilience | § 8.6, § 16 |
| NFR-006 Sécurité | § 6, § 7, § 13 |
| NFR-007 Confidentialité | § 8.7, § 10.5, § 13.3 |
| NFR-008..010 Accessibilité/UX | § 12 |
| NFR-011 Localisation | § 8.1, § 12.4 |
| NFR-012..013 Compatibilité | § 12 |
| NFR-014 Observabilité | § 14 |
| NFR-015 Maintenabilité | § 5 |
| NFR-016 Portabilité | § 16.5 |
| NFR-017 Scalabilité | § 6, § 15 |
| NFR-018 Auditabilité | § 13.4 |
| NFR-019 Qualité | § 16.3, § 17 |
| NFR-020 Sauvegarde et export complet | § 8.5, § 8.7, § 11.5 |

### 20.2 Critères de sortie de la Phase 4

1. Frontières de modules et règles de dépendance validées.
2. Stratégie multi-tenant, RLS et tests d'isolation approuvés.
3. Authentification, sessions, MFA et autorisation contextuelle validées.
4. Modèle de données, immuabilité, migrations et sauvegardes validés.
5. Contrats API, idempotence et pagination validés.
6. Stratégie offline, conflits et sécurité mobile validée.
7. Sécurité, observabilité, performance et CI/CD validées.
8. ADR revus ; questions bloquantes pour la Phase 5 identifiées.
9. Product Owner valide explicitement l'architecture.

### 20.3 Étape suivante

L'architecture est validée par le Product Owner le 2026-10-18 dans le cadre de la
Phase 11 (voir [validation Phase 11](../planning/validation-phase-11.md)). Les
phases suivantes (UX, epics, stories, story map, plan de release, backlog) sont
validées et le périmètre MVP est verrouillé. Les points ouverts non bloquants
(QA-02, QA-04, QA-11, Q29) sont suivis avant les stories concernées.

> **Statut BMAD** : Phases 1 à 11 validées. Le développement (Phase 12) démarre
> au sprint S1, le 2026-11-09. Aucun code de production n'est écrit avant cette
> date.
