# SaaS de gestion d'établissements scolaires (RDC)

Plateforme SaaS multi-tenant pour la gestion d'établissements scolaires en
République démocratique du Congo : scolarité, évaluation et bulletins, finances
et paie, mobilité hors ligne, notifications et pilotage.

- **Canaux** : web, Android et iOS
- **Langue** : français
- **Devises** : USD et CDF
- **Hébergement cible** : AWS `af-south-1`

## Statut

**Phases BMAD 1 à 11 validées par le Product Owner le 2026-10-18.** Le périmètre
du MVP est verrouillé : **140 stories P0, 704 points, 22 sprints**. Le
développement (Phase 12) a démarré par le sprint S1, en cours : le socle
technique `EN-01-01` (workspace, environnement local reproductible, squelettes
backend Rust, web Next.js, Android et iOS), le pipeline CI GitHub Actions
`EN-01-02` (formatage, lint, tests et build backend, web, Android et iOS), le
déploiement staging `EN-01-03` (workflow ECR/ECS avec job de migration dédié,
rollback et endpoint `/version`), l'observabilité `EN-01-04` (`request_id` /
`trace_id` W3C, logs JSON, métriques Prometheus `/metrics`, `/health/live` et
`/health/ready`), la sécurité de la chaîne d'approvisionnement `EN-01-05`
(secrets fournis par AWS Secrets Manager avec contrôle bloquant
`validate-secrets`, détection de secrets Gitleaks, logs JSON sans secrets/PII,
images non root scannées par Trivy en CI, dépendances verrouillées et auditées
avec Dependabot), la sauvegarde/restauration initiales `EN-01-06` (scripts
PostgreSQL chiffrés et stockage objet avec manifestes, workflow quotidien
`Backup staging` avec alerte SNS en cas d'échec, exercice de restauration
complet testé en CI, RPO ≤ 15 min / RTO ≤ 4 h documentés), les tokens du design
system web `US-19-01`
et la story `US-19-04` (tranches `.a` à `.d` : boutons, champs, sélecteurs,
dates, montants, bascules, badges, tableaux de données, dialogues, toasts,
états de chargement/vide/erreur, documentation des états et validation
clavier/lecteur d'écran) sont en place, ainsi que **US-04-01**, **US-04-02**,
**US-04-03** et **US-04-04** (sprint S2 : rôle applicatif `app_rw` sans
`BYPASSRLS`, RLS activée et forcée sur les tables métier, wrapper `TenantDb` à
contexte transactionnel, clés primaires et étrangères composites
`(tenant_id, id)` rejetant les références inter-tenant, suite bloquante
d'isolation croisée — identifiant, path, payload, cache, stockage, job,
`contexte_db`, `role_db` — garde-fous de couverture en CI et rapport
[`docs/security/isolation-coverage.md`](docs/security/isolation-coverage.md) ;
clients d'infrastructure cloisonnés par tenant : cache Redis `t:{tenant_id}:…`
à TTL obligatoire, stockage objet `tenants/{tenant_id}/…` en bucket privé avec
URLs présignées SigV4 ≤ 900 s, jobs portant et vérifiant le tenant actif avant
ouverture du contexte RLS, file Redis `t:{tenant_id}:jobs:{file}` expirante,
prouvés contre Redis, MinIO et PostgreSQL en CI).
Ils sont documentés dans le
[runbook de développement](docs/runbooks/dev-setup.md), les runbooks
[CI](docs/runbooks/ci.md), [déploiement staging](docs/runbooks/deploy-staging.md),
[observabilité](docs/runbooks/observability.md),
[sécurité et chaîne d'approvisionnement](docs/runbooks/secrets-supply-chain.md),
[sauvegarde et restauration](docs/runbooks/backup-restore.md),
[isolation multi-tenant (RLS)](docs/runbooks/multi-tenant-rls.md) et
[suite d'isolation croisée](docs/runbooks/isolation-tests.md), ainsi que
**US-02-01** (sprint S2 : comptes globaux et appartenances multi-établissements,
invitations avec rôle prévu et expiration, jetons hachés SHA-256, acceptation
avec mot de passe Argon2id conforme à la politique — page web `/activation` via
relais BFF —, non-énumération, audit append-only `tenant_invitations` /
`audit_events` et chemins plateforme `SECURITY DEFINER` ; voir
[runbook IAM](docs/runbooks/iam-auth.md)), ainsi que
**US-02-02** (sprint S2 : connexion e-mail + mot de passe vérifiée en
Argon2id avec hachage factice pour les adresses inconnues, refus des comptes
désactivés et établissements suspendus, limitation progressive des tentatives
avec `Retry-After`, non-énumération, audit des succès et échecs, table
plateforme `login_throttles` sans privilège direct et page web `/connexion`
via relais BFF ; voir [runbook IAM](docs/runbooks/iam-auth.md)) et
**US-02-03** (sprint S2 : e-mail de vérification émis à l'activation, jeton à
usage unique haché SHA-256 expirant en 24 h, renvoi non énumératif, audit
`iam.email_verification_sent`/`iam.email_verified`, page web `/verifier-email`
avec états succès/expiré/invalide et renvoi via relais BFF ; transport e-mail
abstrait `TransportEmail` — fournisseur réel à venir, voir
[runbook IAM](docs/runbooks/iam-auth.md)) et
**US-02-04** (sprint S2 : sessions scopées tenant — jeton d'accès JWT HS256
15 min vérifié en base à chaque requête, jeton de rafraîchissement opaque
haché SHA-256, ticket de sélection court 5 min —, table plateforme `sessions`
et quatre fonctions `SECURITY DEFINER` supplémentaires, choix d'établissement
multi-appartenances et bascule avec confirmation explicite et révocation de
l'ancienne session, refus `403` d'un tenant non autorisé même avec un
identifiant valide, purge des caches locaux avant rechargement, pages web
`/connexion/etablissement` et `/espace` via relais BFF à cookies `HttpOnly` ;
voir [runbook IAM](docs/runbooks/iam-auth.md)) et
**US-02-05** (sprint S2 : rotation du jeton de rafraîchissement à chaque usage
via `POST /api/v1/auth/refresh`, historique des jetons consommés
`session_refresh_history` et fonction `iam_rafraichir_session`, détection de
réutilisation révoquant toute la famille avec audit `iam.session_revoked`
`reason: "refresh_token_reuse"`, refus immédiat d'une session révoquée ou d'un
compte désactivé, rafraîchissement transparent du BFF `POST /api/auth/refresh`
et `GET /api/auth/session` avec rotation des cookies `HttpOnly` et purge sur
refus ; voir [runbook IAM](docs/runbooks/iam-auth.md)) et
**US-02-06** (sprint S2 : liste des sessions et appareils de l'utilisateur
connecté — date, appareil, agent, adresse IP et dernière activité — via
`GET /api/v1/auth/sessions`, révocation d'une session
(`DELETE /api/v1/auth/sessions/{session_id}`) ou de toutes les autres
(`POST /api/v1/auth/sessions/revoke-others`) à effet immédiat et auditée
(`iam.session_revoked` `reason: "user_revoked"` / `"user_revoked_others"`),
migration 0009 `sessions.ip_address`/`user_agent` et deux fonctions
`SECURITY DEFINER` supplémentaires, page web `/compte/sessions` avec
confirmation explicite via relais BFF ; voir
[runbook IAM](docs/runbooks/iam-auth.md)) et
**US-02-07** (sprint S2 : réinitialisation de mot de passe oublié —
`POST /api/v1/auth/request-password-reset` à réponse 202 générique sans
énumération, jeton 64 hexadécimaux haché SHA-256 à usage unique expirant en
60 min, `POST /api/v1/auth/reset-password` appliquant la politique de mot de
passe et révoquant toutes les sessions de l'utilisateur, migration 0010
`password_reset_tokens` et deux fonctions `SECURITY DEFINER` supplémentaires,
audits `iam.password_reset_requested`/`iam.password_reset_completed` et
`iam.session_revoked` `reason: "password_reset"`, pages web
`/mot-de-passe-oublie` et `/reinitialiser-mot-de-passe` avec relais BFF et lien
« Mot de passe oublié ? » sur `/connexion` ; voir
[runbook IAM](docs/runbooks/iam-auth.md)) et
**US-02-08** (sprint S2 : MFA TOTP — activation avec QR code et clé manuelle,
secret TOTP chiffré AES-256-GCM au repos, codes de secours hachés SHA-256
affichés une seule fois, vérification à la connexion par code à 6 chiffres ou
code de secours avec défi à usage unique et anti-rejeu, MFA obligatoire pour
les rôles sensibles sans MFA avant l'enrôlement, step-up mot de passe/TOTP/code
de secours pour action sensible, `AUTH_MFA_ENCRYPTION_KEY` requise pour les
endpoints MFA, migration 0011 `global_role_assignments`/`mfa_credentials`/
`mfa_recovery_codes`/`mfa_challenges` et neuf fonctions `SECURITY DEFINER`
supplémentaires, pages web `/connexion/mfa` et `/mfa/configuration`,
`StepUpDialog`, relais BFF `/api/auth/mfa`, `/api/auth/mfa/enroll`,
`/api/auth/mfa/confirm`, `/api/auth/mfa/verify` et `/api/auth/step-up` ; voir
[runbook IAM](docs/runbooks/iam-auth.md)) et
**US-03-01** (sprint S3 : catalogue de permissions et rôles système — 106
permissions `domaine.action` du PRD § 9.1 (91 de tenant et 15 `saas.*`), 12
rôles système de tenant prêts à l'emploi et 2 rôles SaaS
`SUPER_ADMIN`/`SUPER_COMPTABLE` séparés déclarativement par clés étrangères
composites et contraintes `CHECK`, non modifiables par un tenant, migration
0012 (`permissions`, `system_roles`, `system_role_permissions`, `saas_roles`,
`saas_role_permissions`) et deux fonctions `SECURITY DEFINER` en lecture seule,
`GET /api/v1/roles` et `GET /api/v1/permissions` en session `Bearer`,
invitation refusant les codes SaaS réservés (`422`), page web `/roles` et relais
BFF `/api/roles` ; voir [runbook IAM](docs/runbooks/iam-auth.md) et
[catalogue des rôles et permissions](docs/security/roles-permissions.md)) et
**US-03-02** (sprint S3 : rôles personnalisés d'établissement — tables métier
`custom_roles`/`custom_role_permissions` en migration 0013 sous RLS forcée,
permissions de tenant uniquement (refus déclaratif et API des permissions
`saas.*`), codes système/SaaS réservés et code immuable, audit des créations,
modifications, bascules et suppressions, désactivation possible d'un rôle
utilisé et suppression contrôlée par saisie exacte du code,
`GET/POST /api/v1/roles/custom`, `GET/PUT/DELETE /api/v1/roles/custom/{role_id}`,
`POST …/activate` et `/deactivate`, pages web `/roles/personnalises`,
`/roles/personnalises/nouveau` et `/roles/personnalises/{id}` avec relais BFF
`/api/permissions` et `/api/roles/custom…` ; voir
[runbook IAM](docs/runbooks/iam-auth.md)) et **US-03-03** (portées des rôles
personnalisés — table métier `custom_role_scopes` en migration 0014 sous RLS
forcée, cibles école/campus/niveau/grade/section/classe avec identifiant
facultatif, filtrage serveur `GET /api/v1/roles/custom?scope_type=&scope_id=`,
validation et remplacement des portées en création/modification, refus hors
portée et sémantique d'autorisation `iam::portee::autoriser`, audit
`iam.role_scope_updated`, section « Portée du rôle » dans l'éditeur web et
badges de portée dans la liste) et **US-03-04** (anti-escalade de privilèges —
module pur `iam::escalade` (`DroitsActeur`, `EcartEscalade`,
`verifier_attribution`), contrôle serveur en création et modification de rôle
(`403 PRIVILEGE_ESCALATION`, message et `details` génériques sans code de
permission, aucune écriture), audit `iam.privilege_escalation_refused` pour
chaque tentative refusée, `attributable` exposé par `GET /api/v1/permissions`,
permissions non détenues désactivées et signalées dans l'éditeur web avec
blocage local et mappage du refus serveur ; droits de l'acteur dérivés de
`tenant_memberships.is_owner` en US-03-04 puis des attributions de rôles avec
US-03-06)
et **US-03-05** (cycle de vie des utilisateurs — migration
`0015_iam_cycle_de_vie_membres.sql` avec quatre fonctions `SECURITY DEFINER`
`iam_lister_membres_tenant`, `iam_lire_membre`,
`iam_lister_sessions_membre` et `iam_revoquer_sessions_membre`, endpoints
`GET /api/v1/users`, `GET /api/v1/users/{user_id}`,
`POST /api/v1/users/{user_id}/deactivate` et `/archive`,
`GET /api/v1/users/{user_id}/sessions` et `POST …/sessions/revoke` (session
`Bearer` + permissions `user.read`, `user.disable`, `user.session.revoke`),
désactivation effective immédiatement avec révocation des sessions, archivage
logique qui conserve l'historique et l'audit (`iam.user_deactivated`,
`iam.user_archived`, `iam.user_sessions_revoked`), garde du dernier
administrateur actif `409 LAST_ACTIVE_ADMIN`, création d'invitation par session
`Bearer` avec `user.create` et envoi de l'e-mail d'invitation via
`TransportEmail` après commit (`invitation_email_sent`), pages web
`/administration/utilisateurs`, `/administration/utilisateurs/inviter` et
`/administration/utilisateurs/{id}` avec relais BFF `/api/users/**` et
`POST /api/invitations` — voir
[runbook IAM](docs/runbooks/iam-auth.md)) et **US-03-06** (attribution et
retrait de rôles à effet immédiat — migration
`0016_iam_attributions_roles.sql` avec les tables métier
`tenant_education_levels`, `membership_role_assignments` et
`membership_role_scopes` sous RLS forcée, endpoints `GET/POST
/api/v1/users/{user_id}/roles` et `DELETE
/api/v1/users/{user_id}/roles/{assignment_id}` (`user.read`, `role.assign`),
retrait effectif sur les permissions dès la requête suivante, gating par
permission `role.read`/`role.create`/`role.update`/`role.delete` des endpoints
de rôles et rôles personnalisés, droits effectifs calculés à chaque requête
(`charger_droits_acteur` : propriétaire = 91 permissions, membre = union de ses
rôles applicables restreinte à la portée), anti-escalade à l'attribution et à
la création d'invitation, validation du rôle prévu et attribution du rôle à
l'acceptation de l'invitation, `GET/PUT /api/v1/tenant/education-levels`
(refus `422 ROLE_NOT_APPLICABLE` d'un rôle secondaire-only sans niveau
secondaire, `409 EDUCATION_LEVEL_IN_USE` avant désactivation du secondaire),
audits `iam.role_assigned`, `iam.role_removed` et
`tenant.education_levels_updated`, onglet « Rôles » de la fiche utilisateur
avec attribution/retrait et préremplissage `?role=`, relais BFF
`/api/users/{id}/roles…` — voir
[runbook IAM](docs/runbooks/iam-auth.md)) et **US-03-07** (consultation et
export du journal d'audit des changements d'accès — `GET /api/v1/audit/events`
filtré par action, acteur, ressource, cible et période avec pagination
serveur, `GET /api/v1/audit/events/export` en CSV UTF-8 avec BOM, échappement
RFC 4180 et neutralisation des formules, plafonné à 5 000 entrées et
lui-même audité `audit.exported`, permission `audit.read`, isolation par
tenant, lecture seule append-only — page web `/administration/audit` avec
`DataTable`, filtres, panneau de détail et export, lien depuis l'onglet Audit
de la fiche `?cible=<user_id>`, relais BFF `/api/audit` et `/api/audit/export`
à liste blanche stricte — voir [runbook IAM](docs/runbooks/iam-auth.md)) et
**US-04-04** (isolation des caches, stockages et jobs par tenant : clés Redis
`t:{tenant_id}:…` à durée de vie obligatoire et invalidation explicite, objets
S3 `tenants/{tenant_id}/…` servis par URL présignée SigV4 de 900 s maximum sur
bucket privé, jobs portant et vérifiant le tenant actif avant l'ouverture du
contexte RLS, file Redis `t:{tenant_id}:jobs:{file}` cloisonnée et expirante —
clients `tenant_db::cache`, `tenant_db::storage` et `tenant_db::jobs` vérifiés
contre Redis, MinIO et PostgreSQL en CI ; voir
[runbook isolation multi-tenant](docs/runbooks/multi-tenant-rls.md) § 3.1 et
[runbook des tests d'isolation](docs/runbooks/isolation-tests.md)) et
**US-04-05** (garde-fous réseau et sécurité : limitation de débit par IP,
utilisateur et tenant sur les routes sensibles — compteur Redis à fenêtre fixe
de 60 s, repli en mémoire du processus en développement, réponse `429` avec
`Retry-After`, échec ouvert et observé si Redis est indisponible —, en-têtes de
sécurité dont CSP stricte et HSTS en HTTPS, taille maximale de requête `413`
et délai maximal de traitement `504`, dépassements observables par métriques
Prometheus et logs JSON ; voir
[runbook des garde-fous réseau](docs/runbooks/garde-fous-reseau.md)) et
**US-18-01** (journal d'audit append-only complet : colonnes `before_data`,
`after_data`, `ip_address` et `device` (migration 0017), écriture centralisée
`journal_audit::ecrire_evenement` depuis le contexte de requête (IP cliente
validée et appareil dérivé de l'agent utilisateur, jamais journalisés dans les
logs techniques), masquage récursif des secrets, e-mails, téléphones et jetons
avant insertion, index par tenant/date, acteur, ressource, action et
`request_id`, déclencheurs refusant `UPDATE`, `DELETE` et `TRUNCATE` même pour
le propriétaire de la table, exposition additive des nouveaux champs dans
`GET /api/v1/audit/events` — voir
[documentation du journal d'audit](docs/security/journal-audit.md)) et
**US-18-02** (matrice des actions sensibles et garde-fou CI : registre
`audit_matrice::ACTIONS_AUDIT` de 36 actions, 6 catégories sensibles
instrumentées en V0 et 5 catégories prévues pour les vagues futures
(notes, paiements, remboursements, salaires, publications), constantes
`ACTION_*` utilisées par tous les sites d'écriture, refus à l'exécution par
`journal_audit::ecrire_evenement` de toute action non répertoriée, tests CI
vérifiant que toute action du code est déclarée, documentée et couverte par un
test — voir
[matrice et rapport de couverture](docs/security/matrice-audit-actions-sensibles.md)) et
**US-18-03** (consultation, filtrage et export enrichis du journal d'audit :
filtres période, acteur, action, ressource et résultat (`result` dérivé du
suffixe de l'action : `_refused` → `refused`, `_failed` → `failure`, sinon
`success`), liste paginée limitée au tenant, détail avec valeurs avant/après
autorisées, IP et appareil, export CSV enrichi plafonné à 5 000 entrées et
audité `audit.exported`, relais BFF et écran web `/administration/audit` avec
filtres complets, badge de résultat et détail enrichi — voir
[documentation du journal d'audit](docs/security/journal-audit.md) et
[runbook IAM](docs/runbooks/iam-auth.md)) et
**US-05-01** (provisionnement d'un établissement et de son administrateur
initial : migration `0018` ajoutant le statut `configuration`, le type
d'établissement, le pays ISO alpha-2, le domaine unique et l'indicateur
`is_initial_admin`, fonctions `SECURITY DEFINER`
`iam_permissions_globales_utilisateur` et `iam_creer_tenant_plateforme`
contrôlées par la permission globale `saas.tenant.approve`, endpoint
`POST /api/v1/platform/tenants` créant le tenant en « configuration » et son
invitation expirante `PROMOTEUR`, audit transactionnel `tenant.provisioned` et
`iam.invitation_created`, page web `/plateforme/etablissements/nouveau` avec
relais BFF `POST /api/platform/tenants` — le jeton d'activation n'est jamais
renvoyé au navigateur — voir
[runbook IAM](docs/runbooks/iam-auth.md) et
[rapport d'isolation](docs/security/isolation-coverage.md)) et
**US-05-02** (cycle de vie d'un établissement : migration `0019` ajoutant
les fonctions `SECURITY DEFINER` `iam_lister_tenants_plateforme` et
`iam_transitionner_tenant_plateforme` contrôlées par les permissions globales
`saas.tenant.read`, `saas.tenant.approve`, `saas.tenant.suspend` et
`saas.tenant.archive`, endpoints `GET /api/v1/platform/tenants` et
`POST /api/v1/platform/tenants/{id}/activate|suspend|reactivate|archive`
avec motif obligatoire (5 à 500 caractères), révocation transactionnelle des
sessions actives lors d'une suspension ou d'un archivage, audit de chaque
transition (`tenant.activated`, `tenant.suspended`, `tenant.reactivated`,
`tenant.archived`), relais BFF et écran web `/plateforme/etablissements` —
voir [runbook IAM](docs/runbooks/iam-auth.md) et
[rapport d'isolation](docs/security/isolation-coverage.md)),

et le guide [états des composants](docs/ux/design-system-states.md).

Le MVP est défini comme la première version exploitable en production pour une
année scolaire complète, avec isolation multi-tenant démontrée, comptabilité de
caisse et paie internes fiables, bulletins conformes à `RDC-REF-V1` et parcours
mobiles utiles par rôle.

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
| 5 — UX/UI | Parcours, écrans, design system | [`docs/ux/ux-design.md`](docs/ux/ux-design.md) |
| 5 — UX/UI | Format de bulletin | [`docs/ux/report-card-design-proposal.md`](docs/ux/report-card-design-proposal.md) |
| 5 — UX/UI | Guide de conception et de développement frontend (web) | [`docs/ux/frontend-design-guidelines.md`](docs/ux/frontend-design-guidelines.md) |
| 12 — Développement | États des composants et validation clavier / lecteur d'écran | [`docs/ux/design-system-states.md`](docs/ux/design-system-states.md) |
| 6 — Epics | Découpage en epics | [`docs/planning/epics.md`](docs/planning/epics.md) |
| 7 — Stories | 140 stories P0 | [`docs/planning/stories/README.md`](docs/planning/stories/README.md) |
| 8 — Story map | Dépendances et chaînes critiques | [`docs/planning/story-map.md`](docs/planning/story-map.md) |
| 9 — Release | MVP, vagues et calendrier | [`docs/planning/mvp-release-plan.md`](docs/planning/mvp-release-plan.md) |
| 10 — Backlog | Estimation et ordre des sprints | [`docs/planning/developer-backlog.md`](docs/planning/developer-backlog.md) |
| 11 — Validation | Procès-verbal PO | [`docs/planning/validation-phase-11.md`](docs/planning/validation-phase-11.md) |
| 12 — Développement | Runbook environnement local | [`docs/runbooks/dev-setup.md`](docs/runbooks/dev-setup.md) |
| 12 — Développement | Runbook pipeline CI de qualité | [`docs/runbooks/ci.md`](docs/runbooks/ci.md) |
| 12 — Développement | Runbook déploiement staging et migrations | [`docs/runbooks/deploy-staging.md`](docs/runbooks/deploy-staging.md) |
| 12 — Développement | Runbook observabilité et health checks | [`docs/runbooks/observability.md`](docs/runbooks/observability.md) |
| 12 — Développement | Runbook secrets, images sécurisées et chaîne d'approvisionnement | [`docs/runbooks/secrets-supply-chain.md`](docs/runbooks/secrets-supply-chain.md) |
| 12 — Développement | Runbook sauvegarde et restauration | [`docs/runbooks/backup-restore.md`](docs/runbooks/backup-restore.md) |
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
scripts/db/        # Initialisation du rôle applicatif app_rw en développement (US-04-01)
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
backend/           # Workspace Rust : crates kernel, tenant-db, iam, api, worker + migrations SQL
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

- Aucun code de production n'est écrit pendant les phases BMAD.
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
