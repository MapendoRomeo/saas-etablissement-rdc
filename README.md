# SaaS de gestion d'établissements scolaires (RDC)

Plateforme SaaS multi-tenant pour la gestion d'établissements scolaires en
République démocratique du Congo : scolarité, évaluation et bulletins, finances
et paie, mobilité hors ligne, notifications et pilotage.

- **Canaux** : web, Android et iOS
- **Langue** : français
- **Devises** : USD et CDF
- **Hébergement cible** : AWS `af-south-1`

## Statut

**En développement. Rien n'est en service** : aucun déploiement n'a encore abouti, faute
de compte d'hébergement.

| Partie | Ce qui existe |
|---|---|
| Serveur (`backend/`) | API en Rust : comptes, rôles et portées, cloisonnement entre écoles, journal d'audit, puis 17 modules métier, de l'inscription à la paie |
| Traitements différés (`backend/crates/worker`) | Migrations, e-mails, analyse antivirus des documents, tâches à échéance |
| Site (`web/`) | Tous les rôles de l'école, l'espace des familles et l'administration de la plateforme |
| Android et iPhone (`mobile/`) | Enseignants (appel et notes, y compris hors ligne), familles, élèves et direction |

L'[état d'avancement](docs/planning/etat-avancement.md) compare au code les 140 stories
du MVP, une par une : ce qui est fait, avec sa preuve, ce qui manque, et ce qui dépend
d'une décision ou d'un tiers. Les choix de la refonte sont expliqués dans les
[décisions d'architecture](docs/architecture/decisions-refonte.md). L'historique détaillé
du socle (stories livrées avant la refonte) est conservé
[à part](docs/planning/historique-socle.md).

**Avant une mise en service**, il faut encore : les règles de cotisations sociales (Q28),
un hébergement, un serveur d'e-mail, un antivirus, les comptes Firebase et Apple pour les
notifications push, et une école pilote. Le détail est au § 3 de l'état d'avancement.

### Démarrage rapide

```bash
cp .env.example .env && docker compose up -d          # PostgreSQL 5433, Redis 6379, MinIO 9000/9001
cd backend && cargo run -p worker --bin migrate && cargo run -p api   # API sur 127.0.0.1:8081
cd web && npm install && npm run dev                  # web sur http://localhost:3000
```

Procédure complète, prérequis et dépannage : [`docs/runbooks/dev-setup.md`](docs/runbooks/dev-setup.md).

## Documentation

| Phase | Livrable | Document |
|---|---|---|
| 1 — Business | Product brief | [`docs/business/product-brief.md`](docs/business/product-brief.md) |
| 2 — Analysis | PRD | [`docs/requirements/prd.md`](docs/requirements/prd.md) |
| 2 — Analysis | Cas d'usage | [`docs/requirements/use-cases.md`](docs/requirements/use-cases.md) |
| 3 — Model | Modèle de domaine | [`docs/model/domain-model.md`](docs/model/domain-model.md) |
| 4 — Architecture | Architecture système | [`docs/architecture/architecture.md`](docs/architecture/architecture.md) |
| 4 — Architecture | Contrats entre les modules, le site et les applications | [`docs/architecture/contrats-modules.md`](docs/architecture/contrats-modules.md) |
| 4 — Architecture | Décisions de la refonte | [`docs/architecture/decisions-refonte.md`](docs/architecture/decisions-refonte.md) |
| 5 — UX/UI | Parcours, écrans, design system | [`docs/ux/ux-design.md`](docs/ux/ux-design.md) |
| 5 — UX/UI | Format de bulletin | [`docs/ux/report-card-design-proposal.md`](docs/ux/report-card-design-proposal.md) |
| 5 — UX/UI | Direction artistique (site, Android, iPhone) | [`docs/ux/direction-artistique.md`](docs/ux/direction-artistique.md) |
| 5 — UX/UI | Guide de conception et de développement frontend (web) | [`docs/ux/frontend-design-guidelines.md`](docs/ux/frontend-design-guidelines.md) |
| 12 — Développement | États des composants et validation clavier / lecteur d'écran | [`docs/ux/design-system-states.md`](docs/ux/design-system-states.md) |
| 6 — Epics | Découpage en epics | [`docs/planning/epics.md`](docs/planning/epics.md) |
| 7 — Stories | 140 stories P0 | [`docs/planning/stories/README.md`](docs/planning/stories/README.md) |
| 8 — Story map | Dépendances et chaînes critiques | [`docs/planning/story-map.md`](docs/planning/story-map.md) |
| 9 — Release | MVP, vagues et calendrier | [`docs/planning/mvp-release-plan.md`](docs/planning/mvp-release-plan.md) |
| 10 — Backlog | Estimation et ordre des sprints | [`docs/planning/developer-backlog.md`](docs/planning/developer-backlog.md) |
| 11 — Validation | Procès-verbal PO | [`docs/planning/validation-phase-11.md`](docs/planning/validation-phase-11.md) |
| 12 — Développement | État d'avancement du MVP | [`docs/planning/etat-avancement.md`](docs/planning/etat-avancement.md) |
| 12 — Développement | Runbook environnement local | [`docs/runbooks/dev-setup.md`](docs/runbooks/dev-setup.md) |
| 12 — Développement | Runbook pipeline CI de qualité | [`docs/runbooks/ci.md`](docs/runbooks/ci.md) |
| 12 — Développement | Runbook déploiement staging et migrations | [`docs/runbooks/deploy-staging.md`](docs/runbooks/deploy-staging.md) |
| 12 — Développement | Runbook observabilité et health checks | [`docs/runbooks/observability.md`](docs/runbooks/observability.md) |
| 12 — Développement | Runbook secrets, images sécurisées et chaîne d'approvisionnement | [`docs/runbooks/secrets-supply-chain.md`](docs/runbooks/secrets-supply-chain.md) |
| 12 — Développement | Runbook sauvegarde et restauration | [`docs/runbooks/backup-restore.md`](docs/runbooks/backup-restore.md) |
| 12 — Développement | Runbook données d'une école : suspension, copie, fin de contrat | [`docs/runbooks/donnees-d-une-ecole.md`](docs/runbooks/donnees-d-une-ecole.md) |
| 12 — Développement | Runbook infrastructure AWS (Terraform), coût et premier accès à la plateforme | [`docs/runbooks/infrastructure.md`](docs/runbooks/infrastructure.md) |
| 12 — Développement | Runbook alertes : règles, seuils et procédures | [`docs/runbooks/alertes.md`](docs/runbooks/alertes.md) |
| 12 — Développement | Runbook incidents : astreinte, gravité, communication | [`docs/runbooks/incidents.md`](docs/runbooks/incidents.md) |
| 12 — Développement | Runbook notifications des téléphones (Firebase, Apple) | [`docs/runbooks/notifications-push.md`](docs/runbooks/notifications-push.md) |
| 12 — Développement | Runbook isolation multi-tenant (RLS, contexte tenant, caches, stockage et jobs — US-04-01 à US-04-04) | [`docs/runbooks/multi-tenant-rls.md`](docs/runbooks/multi-tenant-rls.md) |
| 12 — Développement | Runbook suite de tests d'isolation croisée (base, HTTP, Redis, MinIO, jobs) | [`docs/runbooks/isolation-tests.md`](docs/runbooks/isolation-tests.md) |
| 12 — Développement | Runbook garde-fous réseau et sécurité (limitation de débit, en-têtes de sécurité, délais et taille maximale de requête — US-04-05) | [`docs/runbooks/garde-fous-reseau.md`](docs/runbooks/garde-fous-reseau.md) |
| 12 — Développement | Runbook IAM : comptes, invitations, connexion, vérification d'e-mail, sessions, choix/bascule d'établissement, rotation du rafraîchissement, gestion des appareils, réinitialisation de mot de passe, MFA TOTP, step-up, catalogue de rôles/permissions, rôles personnalisés, portées, anti-escalade, cycle de vie des utilisateurs, attributions de rôles, niveaux d'enseignement, journal d'audit des changements d'accès, provisionnement d'un établissement avec son administrateur initial et cycle de vie (suspension, réactivation, archivage) (US-02-01 à US-02-08, US-03-01 à US-03-07, US-18-03, US-05-01, US-05-02) | [`docs/runbooks/iam-auth.md`](docs/runbooks/iam-auth.md) |
| 12 — Développement | Matrice des rôles et permissions : catalogue système, rôles personnalisés, portées, anti-escalade, attributions et permission `audit.read` (US-03-01, US-03-02, US-03-03, US-03-04, US-03-06, US-03-07, US-18-03) | [`docs/security/roles-permissions.md`](docs/security/roles-permissions.md) |
| 12 — Développement | Rapport de couverture — isolation croisée (US-04-03, US-04-04, US-18-03, US-05-01, US-05-02) | [`docs/security/isolation-coverage.md`](docs/security/isolation-coverage.md) |
| 12 — Développement | Journal d'audit métier : modèle complet, masquage des données sensibles, append-only, indexation, séparation avec les logs techniques, consultation/export enrichis et cycle de vie des tenants (US-18-01, US-18-03, US-05-02) | [`docs/security/journal-audit.md`](docs/security/journal-audit.md) |
| 12 — Développement | Matrice et rapport de couverture — actions sensibles auditées, catégories prévues et garde-fou CI (US-18-02, US-05-01, US-05-02) | [`docs/security/matrice-audit-actions-sensibles.md`](docs/security/matrice-audit-actions-sensibles.md) |

## Jalons

| Jalon | Date cible |
|---|---|
| Début du développement (S1) | 2026-11-09 |
| V0 — Socle et accès (G0) | 2027-01-01 |
| V1 — Établissement et SaaS (G1) | 2027-01-29 |
| V2 — Scolarité (G2) | 2027-03-12 |
| V3A / V3B — Évaluation, finances et paie (G3) | 2027-05-07 |
| V4 — Mobilité et pilotage (G4), feature freeze | 2027-07-16 |
| Pilote | 2027-07-19 → 2027-08-27 |
| Disponibilité générale `1.0.0` | 2027-09-06 |

## Organisation du dépôt

```text
.github/
  workflows/       # Pipeline CI GitHub Actions (EN-01-02, EN-01-05, EN-01-06), déploiement staging (EN-01-03) et sauvegarde planifiée (EN-01-06)
  dependabot.yml   # Mises à jour de dépendances hebdomadaires (EN-01-05)
.gitleaks.toml     # Détection de secrets en CI (EN-01-05)
scripts/backup/    # Scripts de sauvegarde/restauration PostgreSQL et stockage objet (EN-01-06)
scripts/db/        # Rôle applicatif app_rw (US-04-01) et école de démonstration (développement)
docs/
  business/        # Phase 1 — product brief
  requirements/    # Phase 2 — PRD et cas d'usage
  model/           # Phase 3 — modèle de domaine
  architecture/    # Phase 4 — architecture
  ux/              # Phase 5 — UX/UI, format de bulletin et guide frontend
  planning/        # Phases 6 à 11 — epics, stories, story map,
                   # plan de release, backlog et validation PO
  runbooks/        # Phase 12 — procédures opérationnelles (démarrage local)
  security/        # Isolation croisée (US-04-03, US-04-04), rôle/permissions, portées, anti-escalade, attributions et journal d'audit (US-03-01 à US-03-04, US-03-06, US-03-07)
backend/           # Workspace Rust
  crates/          # kernel, tenant-db, iam, socle (session, droits, audit), module-* (un par
                   # domaine), edition (PDF), api (assemblage) et worker
  migrations/      # Schéma PostgreSQL, appliqué par le worker
web/               # Application web Next.js (App Router, TypeScript, Tailwind)
mobile/
  android/         # Application Android native (Kotlin, Jetpack Compose)
  ios/             # Application iOS native (SwiftUI, projet XcodeGen)
docker-compose.yml # Services locaux : PostgreSQL, Redis, MinIO (S3)
.env.example       # Variables d'environnement de développement (modèle ; .env ignoré)
```

Le registre de dépendances de la story map fait foi pour l'ordre de
réalisation. Toute évolution du périmètre P0 passe par le contrôle de
changement `RP-10` et un arbitrage de capacité validé par le Product Owner.

## Règles du projet

- L'isolation multi-tenant, la sécurité, l'audit et la sauvegarde sont des
  critères de sortie, pas des tâches reportables.
- Les stories P1/P2 ne bloquent jamais le MVP.
- Une fuite inter-tenant ou une paie non idempotente bloque le go-live.

## Conditions de release

| Condition | Échéance |
|---|---|
| Q28 — règles de paie et cotisations | 2027-01-31 |
| Q29 — rétention et conformité | 2027-03-31 |
| Fournisseur antivirus | Avant S5 |
| Parc iOS 16 / Android 26 | Avant S14 |
