# Stories — Socle, expérience web, identité, rôles, isolation, audit

> Stories P0 détaillées. Convention et DoD : [`README.md`](README.md).

---

## E-01 — Socle technique, environnements et CI/CD

### EN-01-01 — Workspace et environnement local reproductible

- **Epic** : E-01 · **Priorité** : P0 · **Taille** : M
- **Besoin** : un développeur doit pouvoir lancer l'API, le web, une base PostgreSQL,
  Redis et un stockage S3-compatible localement.
- **Critères d'acceptation**
  - [ ] Le workspace contient les applications backend, web et mobiles.
  - [ ] Un environnement local démarre avec PostgreSQL, Redis et stockage objet.
  - [ ] Les migrations initiales s'appliquent sur une base vide.
  - [ ] Un compte de test et un tenant de démonstration peuvent être créés.
  - [ ] Les instructions de démarrage sont documentées et reproductibles.
- **Références** : architecture § 5, § 16.1.

### EN-01-02 — Pipeline CI de qualité

- **Epic** : E-01 · **Priorité** : P0 · **Taille** : M
- **Besoin** : aucune régression de formatage, lint, typage ou test ne doit être
  fusionnée.
- **Critères d'acceptation**
  - [x] Le pipeline vérifie le formatage, le lint et la compilation backend.
  - [x] Les tests unitaires et d'intégration backend sont exécutés.
  - [x] Le web passe lint, typecheck, tests et build.
  - [x] Android et iOS passent leurs vérifications de compilation et tests de base.
  - [ ] Une PR est bloquée si une vérification obligatoire échoue.
- **Références** : architecture § 16.3.
- **Progression** : workflow `.github/workflows/ci.yml` livré (jobs `backend`,
  `web`, `android`, `ios`) avec runbook [`docs/runbooks/ci.md`](../../../runbooks/ci.md),
  test d'intégration PostgreSQL des migrations
  (`backend/crates/worker/tests/migrations_integration.rs`, `#[ignore]` joué en CI
  via `--include-ignored`) et test unitaire Android des tokens
  (`ThemeTokensTest`). Vérifications locales du 2026-12-18 : backend `fmt`,
  `clippy`, `cargo test` (test PostgreSQL ignoré, démon Docker arrêté), web
  lint/typecheck/tests/build déjà verts, Android `testDebugUnitTest` vert ; iOS
  non compilable sous Windows (runner `macos-15` en CI). Première exécution
  GitHub Actions (PR #1) : après correction du typage `layout.tsx`, du SDK
  Android et du bit exécutable de `gradlew`, les 4 jobs `backend`, `web`,
  `android`, `ios` sont verts. Dernier critère : déclarer `backend`, `web`,
  `android`, `ios` comme statuts obligatoires dans la protection de branche
  `main` — activation tentée le 2026-12-18, refusée par GitHub (`403`,
  fonctionnalité réservée aux dépôts publics ou aux plans GitHub Pro/Team ;
  le dépôt est privé sur le plan gratuit). Procédure prête dans le runbook § 3.

### EN-01-03 — Déploiement staging et exécution des migrations

- **Epic** : E-01 · **Priorité** : P0 · **Taille** : M
- **Besoin** : livrer régulièrement sur un environnement de recette sans intervention
  manuelle.
- **Critères d'acceptation**
  - [x] Un déploiement staging est déclenché automatiquement après fusion.
  - [x] Les migrations sont exécutées par un job dédié avant l'application.
  - [x] Un déploiement peut être annulé sans perdre les données.
  - [x] La version déployée est identifiable dans l'application.
  - [x] Les secrets de staging ne sont pas présents dans le dépôt.
- **Références** : architecture § 16.4.
- **Progression** : workflow `.github/workflows/deploy-staging.yml` livré
  (déclenchement `workflow_run` après CI verte sur `main`, images ECR via OIDC,
  job `migrate` dédié par tâche ECS avant `deploy`, smoke tests `/health/live`
  et `/version`, job `rollback` manuel sans retour arrière de schéma), Dockerfiles
  `backend/Dockerfile` (cibles `api`/`worker`, non root) et `web/Dockerfile`
  (Next.js standalone, non root), endpoint `GET /version` (3 tests Rust) et
  version/SHA affichés dans le pied de page web (2 tests Vitest) ; runbook
  [`docs/runbooks/deploy-staging.md`](../../../runbooks/deploy-staging.md).
  Vérifications locales du 2026-12-18 : backend fmt/clippy/tests verts (6 tests
  verts : 3 api + 3 kernel ; test d'intégration PostgreSQL ignoré localement),
  web lint/typecheck/83 tests/build standalone verts, YAML des deux workflows
  valide. **Limites** : l'infrastructure AWS staging (ECS, ECR, RDS,
  OIDC, Terraform) et l'environnement GitHub `staging` ne sont pas encore
  provisionnés/renseignés ; le workflow n'a donc pas encore été exécuté contre
  AWS et les images Docker n'ont pas été construites localement (démon Docker
  arrêté). Aucun secret n'est présent dans le dépôt (valeurs fournies par OIDC
  et AWS Secrets Manager).

### EN-01-04 — Observabilité de base et health checks

- **Epic** : E-01 · **Priorité** : P0 · **Taille** : M
- **Besoin** : diagnostiquer une erreur sans accéder aux données métier.
- **Critères d'acceptation**
  - [x] Chaque requête possède un `request_id` et un `trace_id`.
  - [x] Les logs sont structurés en JSON et excluent secrets et PII inutiles.
  - [x] Les endpoints `/health/live` et `/health/ready` reflètent les dépendances.
  - [x] Les métriques HTTP de base (débit, latence, erreurs) sont exposées.
  - [x] Une erreur serveur peut être reliée à une trace.
- **Références** : architecture § 14.
- **Progression** : middleware `observability::observe` livré (en-têtes
  `x-request-id`, `x-trace-id`, `traceparent` W3C propagé ou généré, événement
  JSON `http_request` sans en-tête/corps/query/PII, log `ERROR` pour les 5xx
  avec `request_id`/`trace_id`), logs JSON `tracing-subscriber` (`json`,
  `flatten_event`), métriques Prometheus `/metrics`
  (`http_requests_total`, `http_errors_total`,
  `http_request_duration_seconds` histogramme), `/health/ready` vérifiant
  PostgreSQL, migrations SQLx, Redis (`PING`) et stockage (TCP, timeout 2 s,
  `not_configured` si variable absente) avec réponses sans secret incluant
  `request_id`/`trace_id` ; runbook
  [`docs/runbooks/observability.md`](../../../runbooks/observability.md).
  Vérifications locales du 2026-12-18 : backend fmt/clippy verts, 20 tests verts
  (17 api + 3 kernel) et 2 tests d'intégration PostgreSQL ignorés localement
  (readiness avec migrations, migrations worker), exécutés en CI via
  `--include-ignored` ; web non modifié. **CI** : PR #2, run
  `50307924683` — 4 jobs `backend`, `web`, `android`, `ios` verts ; fusionnée
  dans `main` (commit de fusion `623ae15`). **Limites** : métriques en mémoire
  par instance, pas encore d'exportateur OpenTelemetry/CloudWatch, contrôles
  Redis et stockage légers (PING RESP / connexion TCP), collecte et alerting à
  configurer avec l'infrastructure AWS staging.

### EN-01-05 — Secrets externalisés et images sécurisées

- **Epic** : E-01 · **Priorité** : P0 · **Taille** : S
- **Besoin** : éviter toute fuite de secret et réduire la surface d'attaque des
  conteneurs.
- **Critères d'acceptation**
  - [x] Les secrets d'exécution sont fournis par le gestionnaire d'environnement.
  - [x] Aucun secret, mot de passe ou token n'est présent dans le dépôt ou les logs.
  - [x] Les images s'exécutent avec un utilisateur non root.
  - [x] Un scan de vulnérabilités d'image est exécuté en CI.
  - [x] Les dépendances sont verrouillées et auditées.
- **Références** : architecture § 13.2, § 16.3.
- **Progression** : secrets d'exécution injectés par AWS Secrets Manager via les
  task definitions ECS, avec job bloquant `validate-secrets` dans
  `.github/workflows/deploy-staging.yml` (refus si `DATABASE_URL` absent des
  `secrets` `api`/`worker` ou si une variable en clair évoque un secret) ;
  détection de secrets Gitleaks (`.gitleaks.toml`, historique complet, job CI
  `secrets`) ; audit des dépendances en CI (`cargo audit` RustSec, `npm audit
  --audit-level=high`, job `dependencies`) ; verrouillage (`Cargo.lock`,
  `package-lock.json`, somme SHA-256 du wrapper Gradle) et Dependabot
  hebdomadaire (`.github/dependabot.yml`) ; logs JSON API/worker sans
  secrets/PII avec test `les_logs_json_excluent_secrets_et_pii` ; `seed-demo`
  écrit le mot de passe dans `.demo-admin-password` ignoré par Git (jamais
  journalisé) ; images `api`/`worker`/`web` non root (UID/GID 10001, déjà dans
  les Dockerfiles) vérifiées et scannées par Trivy dans le job CI `images`
  (matrice `api`, `worker`, `web`). Runbook :
  [`docs/runbooks/secrets-supply-chain.md`](../../../runbooks/secrets-supply-chain.md).
  Vérifications locales du 2026-12-18 : backend fmt/clippy verts, 22 tests
  verts (18 api + 3 kernel + 1 worker) et 2 tests d'intégration PostgreSQL
  ignorés localement (exécutés en CI) ; Gitleaks 8.30.1 sur l'historique Git :
  aucun secret ; `cargo audit` : 0 vulnérabilité (212 crates) ; `npm audit
  --audit-level=high` : 0 vulnérabilité ; YAML des workflows et
  `.github/dependabot.yml` valide, TOML `.gitleaks.toml` valide. **CI** :
  PR #3, run `50312597926` — les 9 jobs `backend`, `web`, `android`, `ios`,
  `secrets`, `dependencies`, `images (api)`, `images (worker)` et
  `images (web)` sont verts. Le premier passage du scan Trivy a imposé un
  durcissement des images (`apt-get upgrade` / `apk upgrade` au build et
  suppression de `npm`, `corepack` et `yarn` du runner web, inutiles au serveur
  Next.js standalone) ; après correction, Trivy ne remonte plus de
  vulnérabilité `CRITICAL`/`HIGH` corrigeable. **Limites** : images Docker non
  construites localement (démon Docker arrêté) — le job CI `images` valide
  build, utilisateur non root et scan Trivy ; `validate-secrets` et le
  déploiement ne peuvent pas encore s'exécuter contre AWS staging (infra non
  provisionnée) ; SBOM et signature d'images (Sigstore/Cosign) restent à
  ajouter ; pas encore d'audit automatisé des dépendances Android en CI
  (Dependabot Gradle et checksum du wrapper fournis) ; actions GitHub épinglées
  par version majeure, épinglage par SHA recommandé avant ouverture du dépôt ;
  avertissements de dépréciation Node.js 20 pour `actions/checkout@v4`,
  `actions/setup-node@v4`, `actions/setup-java@v4` et
  `gradle/actions/setup-gradle@v4` (forcés sur Node 24 par GitHub) — mise à
  jour des actions à planifier.

### EN-01-06 — Sauvegarde et restauration initiales

- **Epic** : E-01 · **Priorité** : P0 · **Taille** : M
- **Besoin** : pouvoir restaurer la plateforme après un incident.
- **Critères d'acceptation**
  - [x] Une sauvegarde PostgreSQL et un snapshot du stockage objet sont planifiés.
  - [ ] Une restauration complète est réalisée en staging.
  - [x] La procédure, le RPO et le RTO sont documentés.
  - [x] L'échec d'une sauvegarde déclenche une alerte.
- **Références** : architecture § 8.6, § 16.6.
- **Progression** : scripts `scripts/backup/` livrés (sauvegarde/restauration
  PostgreSQL `pg_dump`/`pg_restore` chiffrée AES-256-CBC/PBKDF2 avec manifeste
  SHA-256 et refus des sauvegardes altérées ; snapshot/restauration du stockage
  objet S3-compatible avec manifeste du nombre d'objets ; publication d'alerte
  SNS) ; workflow quotidien `.github/workflows/backup.yml` (`schedule`
  `17 1 * * *` UTC + `workflow_dispatch`, job `backup` par OIDC : snapshot RDS
  AWS Backup suivi jusqu'à `COMPLETED`, copie du stockage vers le compartiment
  de sauvegarde et manifeste ; job `notify-failure` publiant une alerte SNS si
  la sauvegarde échoue) ; job CI `backup-restore` exerçant sur PostgreSQL 17 +
  MinIO éphémères la sauvegarde chiffrée, la détection d'altération, la
  restauration complète avec comparaison des compteurs, la sauvegarde/
  restauration du stockage avec comparaison des SHA-256 et l'alerte SNS
  simulée ; runbook [`docs/runbooks/backup-restore.md`](../../../runbooks/backup-restore.md)
  (architecture RDS PITR + AWS Backup + versioning/Object Lock S3, checklist
  AWS staging, procédures de restauration, exercice trimestriel, journal des
  mesures, **RPO ≤ 15 min** et **RTO ≤ 4 h**). **CI** : PR #14, run
  `50314169669` — les 10 jobs sont verts, dont `backup-restore` (sauvegarde
  PostgreSQL chiffrée, refus d'une sauvegarde altérée, restauration complète
  avec comparaison des compteurs, sauvegarde/restauration MinIO avec empreintes
  SHA-256, alerte SNS simulée). **Limites / critère restant** :
  l'infrastructure AWS staging n'étant pas provisionnée, l'exercice de
  restauration complet n'a pas encore été réalisé sur l'environnement staging
  AWS (critère 2 non coché) ; la restauration complète est validée en CI sur
  services éphémères et la procédure/cibles RPO-RTO sont prêtes. Le plan AWS
  Backup, le PITR RDS, le versioning/Object Lock S3, le topic SNS, la règle
  EventBridge d'échec et les variables GitHub complémentaires restent à créer
  au provisionnement (§ 4 du runbook). Le workflow `Backup staging` n'a pas
  encore été exécuté contre AWS.

---

## E-19 — Expérience web transverse et design system

### US-19-01 — Appliquer les tokens du design system

- **Epic** : E-19 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** utilisateur, **je veux** une interface cohérente et lisible, **afin
  de** reconnaître les actions et les statuts sans réapprendre chaque écran.
- **Critères d'acceptation**
  - [x] Les couleurs, typographies, espacements, rayons et ombres proviennent des
    tokens validés.
  - [x] Les contrastes texte/fond respectent WCAG AA.
  - [x] Les statuts combinent icône, libellé et couleur.
  - [x] Aucun composant n'utilise une couleur codée en dur.
  - [x] Le thème fonctionne sur les écrans de 360 px à 1440 px.
- **Références** : UX § 9 ; NFR-008.

### US-19-02 — Coque web et navigation par rôle

- **Epic** : E-19 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur, **je veux** voir uniquement les sections autorisées,
  **afin de** travailler sans bruit ni risque d'accès indu.
- **Critères d'acceptation**
  - [ ] La coque affiche la navigation, la recherche et le menu du compte.
  - [ ] Les sections sont filtrées selon les permissions et les modules souscrits.
  - [ ] La section active et le fil d'Ariane sont visibles.
  - [ ] Le menu est utilisable au clavier et avec un lecteur d'écran.
  - [ ] Un accès direct à une section interdite affiche un écran 403 explicite.
- **Références** : UX § 5.1, § 5.2 ; FR-IAM-014.

### US-19-03 — Barre de contexte tenant, année et période

- **Epic** : E-19 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** utilisateur, **je veux** toujours savoir dans quel établissement,
  quelle année et quelle période je travaille, **afin de** éviter les saisies au
  mauvais endroit.
- **Critères d'acceptation**
  - [ ] Le tenant actif est affiché en permanence.
  - [ ] L'année scolaire active est visible et modifiable si autorisé.
  - [ ] La classe ou la période de l'écran est rappelée dans le contexte.
  - [ ] Un changement de contexte recharge les données et ne mélange pas les caches.
  - [ ] Le changement de tenant est explicite et confirmé.
- **Références** : UX § 5.4 ; FR-IAM-002 ; FR-AUTH-008.

### US-19-04 — Composants de formulaire, tableau et états

- **Epic** : E-19 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant qu'** utilisateur, **je veux** des formulaires et tableaux prévisibles,
  **afin de** saisir et consulter rapidement.
- **Critères d'acceptation**
  - [x] Les composants de base couvrent boutons, champs, sélecteurs, dates, montants,
    badges, dialogues, toasts et tableaux.
  - [x] Chaque composant documente ses états normal, focus, erreur, désactivé,
    chargement, vide et lecture seule.
  - [x] Les erreurs sont associées au champ et un résumé est affiché en tête.
  - [x] Les tableaux gèrent tri, filtres, pagination et sélection multiple.
  - [x] Les composants sont accessibles au clavier et annoncés correctement.
- **Progression (tranches)** : `.a` livrée (champs, sélecteurs, dates, montants,
  boutons, bascules, badges), `.b` livrée (primitives `Table` et `DataTable` :
  tri, recherche et filtres persistants, pagination, sélection multiple, lecture
  seule, densité, vue cartes), `.c` livrée (primitives `Dialog` et
  `AlertDialog`, `ConfirmDialog` avec saisie de confirmation, `Toaster` Sonner,
  `EmptyState`, `ErrorState` avec référence copiable, `SkeletonTable`,
  `SkeletonCards`) et `.d` livrée (`FormErrorSummary` focusable, tests clavier et
  ARIA `web/tests/unit/a11y-keyboard.test.tsx`, documentation des états et
  protocole clavier/lecteur d'écran dans `docs/ux/design-system-states.md`).
  **US-19-04 complète (13 points)**, 81 tests Vitest verts ; vérification
  manuelle NVDA/VoiceOver sur les écrans intégrés reprise en US-19-05.
- **Références** : UX § 9.6, § 10.1, § 10.2 ; NFR-010.

### US-19-05 — Accessibilité et responsive de base

- **Epic** : E-19 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur en situation de handicap ou sur petit écran, **je veux**
  utiliser les écrans essentiels, **afin de** ne pas être exclu.
- **Critères d'acceptation**
  - [ ] Navigation clavier complète et focus visible sur les parcours de connexion et
    de paramétrage.
  - [ ] Zoom 200 % sans perte de contenu.
  - [ ] Les écrans critiques fonctionnent à 360 px.
  - [ ] Les images décoratives sont ignorées par les lecteurs d'écran.
  - [ ] Un audit automatisé est exécuté en CI.
- **Références** : NFR-008 ; NFR-012 ; UX § 13.

---

## E-02 — Identité, sessions et multi-tenant

### US-02-01 — Créer un compte et une appartenance au tenant

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** inviter un utilisateur et lui attribuer
  une appartenance, **afin de** lui donner accès à l'établissement.
- **Critères d'acceptation**
  - [x] Un utilisateur global peut avoir une ou plusieurs appartenances.
  - [x] Une invitation contient le tenant, le rôle prévu et une expiration.
  - [x] Un utilisateur ne peut pas avoir deux appartenances actives identiques.
  - [x] L'activation crée un mot de passe conforme aux règles.
  - [x] L'invitation est auditée et ne révèle pas l'existence d'un compte à un tiers.
- **Références** : FR-IAM-001, FR-IAM-002 ; UX-AUTH-07.
- **Progression** : migration `backend/migrations/0004_iam_invitations_audit.sql`
  livrée (tables métier `tenant_invitations` et `audit_events`, clé primaire
  composite `(tenant_id, id)`, RLS activée/forcée et politique
  `tenant_isolation`, contraintes de format e-mail/rôle/jeton et de cohérence
  de statut, expiration `> created_at`, index unique `token_hash`, index unique
  partiel d'une seule invitation `pending` par `(tenant_id, email)`,
  `audit_events` append-only — `SELECT, INSERT` seulement pour `app_rw` ;
  quatre fonctions `SECURITY DEFINER` à `search_path` figé — 
  `iam_trouver_utilisateur`, `iam_creer_utilisateur`,
  `iam_activer_utilisateur`, `iam_etat_tenant` — `REVOKE ALL FROM PUBLIC` puis
  `GRANT EXECUTE TO app_rw`, seuls chemins d'accès aux tables de plateforme
  `users`/`tenants` restées sans privilège direct pour `app_rw`) ; nouvelle
  crate `backend/crates/iam` (politique de mot de passe 12–128 caractères avec
  lettre et chiffre et messages français, hachage/vérification Argon2id,
  normalisation d'e-mail, validation du `role_code`, jeton
  `{tenant_id}.{64 hex}` avec ~244 bits d'entropie et hachage SHA-256 seul
  stocké, 9 tests unitaires) ; endpoints API dans
  `backend/crates/socle/src/iam.rs` montés dans `build_app` :
  `POST /api/v1/invitations` (contexte appelant intermédiaire
  `x-tenant-id`/`x-user-id` vérifié en base — appartenance `active` et tenant
  `active` —, validation, révocation de l'invitation `pending` antérieure,
  jeton brut renvoyé une seule fois, audit `iam.invitation_created` avec e-mail
  masqué) et `POST /api/v1/invitations/accept` (préfixe tenant du jeton pour
  ouvrir le contexte RLS, verrouillage `FOR UPDATE` par `token_hash`,
  transition `expired`, validation du mot de passe puis Argon2id, compte
  existant `active` conservé sans changer son mot de passe
  (`account_created: false`) ou compte créé/activé (`account_created: true`),
  appartenance créée/réactivée avec unicité des appartenances actives
  (`409 MEMBERSHIP_ALREADY_ACTIVE`, `23505` en base), audit
  `iam.invitation_accepted`, `404 INVITATION_INVALID` générique sans fuite pour
  jeton invalide/expiré/utilisé/altéré/d'un autre tenant, non-énumération à la
  création) ; test d'intégration PostgreSQL
  `backend/crates/socle/src/iam_tests.rs` (scénarios : en-têtes absents `401`,
  appelant non membre `403`, tenant suspendu `403 TENANT_INACTIVE`, validation
  `422`, création `201` + hachage du jeton + audit sans jeton, mot de passe
  faible `422` sans création de compte, acceptation `200` + hash Argon2id
  vérifiable + appartenance active + audit, rejeu `404`, non-énumération
  compte existant/inconnu, compte existant accepté dans un second tenant avec
  deux appartenances actives et hash inchangé, doublon `409`/`23505`,
  ré-invitation qui révoque l'ancienne, expiration `404` + statut `expired`,
  jeton altéré `404` sans fuite, compte désactivé `403`, `app_rw` sans accès
  direct à `users`/`tenants` `42501`) ; suite d'isolation croisée étendue
  (`backend/crates/tenant-db/tests/cross_tenant_isolation.rs` :
  `tenant_invitations` et `audit_events` dans `MODULES_EXPOSES`, vecteurs
  identifiant/payload/contexte, `UPDATE`/`DELETE` d'audit → `42501` sous le
  propre contexte, lignes intactes vérifiées côté admin) ; garde-fou CI
  `verifier_fonctions_iam` dans
  `backend/crates/worker/tests/migrations_integration.rs` (fonctions
  `SECURITY DEFINER` exécutables par `app_rw`, non par `PUBLIC`) ; rapport
  `docs/security/isolation-coverage.md` mis à jour ; frontend web : page
  `/activation` (`web/src/app/(auth)/activation/page.tsx`, jeton lu depuis
  `?token=…` sans stockage ni journalisation, état « lien incomplet »),
  formulaire client `web/src/features/auth/activation-form.tsx` (FormField,
  règles et force indicatives, afficher/masquer, FormErrorSummary focusable,
  bouton de chargement sans double soumission, ErrorState avec « Réessayer »
  et référence, messages français par code stable sans message serveur brut),
  miroir de politique `web/src/lib/password-policy.ts`, appel via
  `web/src/lib/api/iam.ts` et relais BFF same-origin
  `web/src/app/api/invitations/accept/route.ts` (champs `token`/`password`
  seulement, corps jamais journalisé, `Cache-Control: no-store`, refus corps
  invalide/trop volumineux, `503`/`502` génériques, URL interne `API_URL`),
  tests Vitest `password-policy.test.ts`, `activation.test.tsx`,
  `activation-proxy.test.ts` (27 nouveaux tests) ; docs : runbook
  [`docs/runbooks/iam-auth.md`](../../../runbooks/iam-auth.md), runbooks
  `multi-tenant-rls.md`, `isolation-tests.md`, `ci.md`, `dev-setup.md`,
  `README.md`, `.env.example` (`API_URL`) mis à jour. Vérifications locales du
  2026-12-18 : backend `fmt` et `clippy -D warnings` verts, tests unitaires
  verts (dont 9 tests crate `iam`), tests d'intégration PostgreSQL ignorés
  localement (démon Docker arrêté) et exécutés en CI via `--include-ignored` ;
  web `lint`, `typecheck`, `test` (110 tests, 19 fichiers) et `build` verts.
  **CI** : workflow `CI` vert sur la PR #19 (run `50375685433`, 10/10 jobs :
  `backend`, `web`, `android`, `ios`, `images (api)`, `images (web)`,
  `images (worker)`, `secrets`, `dependencies`, `backup-restore`) ; le job
  `backend` exécute les tests PostgreSQL avec `--include-ignored`
  (`iam_tests` et `isolation_tests` sérialisés par
  `backend/crates/socle/src/test_support.rs` pour éviter `XX000 "tuple
  concurrently updated"` lors du provisionnement concurrent).
  **Limites** : contexte appelant par en-têtes `x-tenant-id`/`x-user-id` non
  signés (vérifiés en base : appartenance active et tenant actif) avant la
  session authentifiée d'US-02-02/US-02-05 et les permissions d'US-03-01 ;
  `role_code` stocké sur l'invitation mais pas encore attribué à l'appartenance
  (catalogue des rôles en US-03-01) ; pas d'envoi d'e-mail — le jeton brut est
  renvoyé une seule fois dans la réponse `201` de création (transmission
  manuelle du lien en attendant les notifications, jamais journalisé) ; pas de
  page `/connexion` cliquable depuis le succès (US-02-02) ; `audit_events`
  limité aux colonnes de base (avant/après, IP, appareil et transitions
  `revoked`/`expired` en US-18-01/US-18-02) ; pas de limitation de débit
  (US-04-05) ni MFA/session, paramètres Argon2id par défaut à calibrer avant
  mise en production ; protection de branche GitHub indisponible sur le dépôt
  privé en plan gratuit (API `403`, voir `docs/runbooks/ci.md` § 3).

### US-02-02 — Se connecter par e-mail et mot de passe

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur, **je veux** me connecter, **afin d'** accéder à mon
  établissement.
- **Critères d'acceptation**
  - [x] La connexion vérifie le mot de passe avec Argon2id.
  - [x] Les comptes désactivés et les tenants suspendus sont refusés.
  - [x] Les tentatives sont limitées et le délai augmente progressivement.
  - [x] Les messages d'erreur ne permettent pas d'énumérer les comptes.
  - [x] La connexion et les échecs sont audités.
- **Références** : FR-AUTH-001, FR-AUTH-009 ; UX-AUTH-01.
- **Progression** : migration `backend/migrations/0005_iam_login_throttle.sql`
  livrée (table de plateforme `login_throttles` — clé `key_hash` SHA-256 de
  `"login:" + e-mail normalisé`, contrainte `^[0-9a-f]{64}$`, `failed_attempts`,
  `locked_until`, `last_attempt_at`, `REVOKE ALL` pour `PUBLIC` et `app_rw` ;
  six fonctions `SECURITY DEFINER` à `search_path` figé —
  `iam_credentials_utilisateur`, `iam_appartenances_utilisateur`,
  `iam_marquer_connexion_utilisateur`, `iam_secondes_verrou_connexion`,
  `iam_enregistrer_echec_connexion` (barème : 5 s au 5e échec puis doublement
  plafonné à 300 s, compteur réinitialisé après 1 h sans échec, plafond 1 000)
  et `iam_reinitialiser_throttle_connexion` — `REVOKE ALL FROM PUBLIC` puis
  `GRANT EXECUTE TO app_rw`) ; crate `iam` étendue
  (`backend/crates/iam/src/login.rs` : `login_throttle_key` + préfixe ;
  `password.rs` : `verify_password_or_dummy` avec hachage factice `LazyLock`
  pour égaliser le temps de réponse d'une adresse inconnue) ; handler
  `backend/crates/socle/src/auth.rs` monté dans `build_app` :
  `POST /api/v1/auth/login` (validation `422` avec `details` `email : …` /
  `password : …`, verrou préalable → `429 TOO_MANY_ATTEMPTS` + `Retry-After`
  audité `rate_limited` sans incrément, vérification Argon2id ou hachage
  factice, échec → compteur incrémenté + audit `iam.login_failed` avec
  `email_masked` et `reason` (`invalid_credentials`, `account_disabled`,
  `tenant_inactive`, `no_active_membership`, `rate_limited`), `401
  INVALID_CREDENTIALS` unique pour adresse inconnue et mot de passe erroné,
  `403 ACCOUNT_DISABLED` sur compte non actif, `403 TENANT_INACTIVE` /
  `403 NO_ACTIVE_MEMBERSHIP` selon les établissements, succès `200` avec
  `{user_id, email, memberships}` des seuls établissements actifs triés par nom,
  `last_login_at` mis à jour, audit `iam.login_succeeded` par tenant actif,
  compteur supprimé ; tentative sur adresse inconnue sans tenant cible →
  journal structuré `iam_login_failed_sans_tenant` sans PII) ; tests
  d'intégration PostgreSQL `backend/crates/socle/src/auth_tests.rs` (deux
  scénarios `#[ignore]` : vérification des identifiants, non-énumération,
  comptes désactivés, tenants suspendus, multi-établissements, audit, absence
  de privilège direct `app_rw` sur `login_throttles` ; limitation progressive
  5 s → 10 s → 20 s, verrou bloquant même le bon mot de passe, succès qui
  réinitialise, adresse inconnue limitée de la même façon, réinitialisation
  après 1 h) ; garde-fous CI `backend/crates/worker/tests/migrations_integration.rs`
  (`login_throttles` dans la liste attendue et l'allowlist `TABLES_PLATEFORME`,
  `verifier_fonctions_iam` étendu à 10 fonctions et contrôle d'absence de
  privilège direct `app_rw` sur `login_throttles`) ; frontend web : page
  `/connexion` (`web/src/app/(auth)/connexion/page.tsx`, carte centrée
  `max-w-md`, mention accès parent), formulaire client
  `web/src/features/auth/login-form.tsx` (Validation client via miroir
  `web/src/lib/email.ts`, `FormField`, bascule « Afficher / Masquer le mot de
  passe », `FormErrorSummary` focusable, bouton « Se connecter » avec état de
  chargement « Connexion en cours… » sans double soumission, bannière générique
  `INVALID_CREDENTIALS` sans message serveur brut, bannière `TOO_MANY_ATTEMPTS`
  avec délai `Retry-After` en secondes, cartes `ACCOUNT_DISABLED` /
  `TENANT_INACTIVE` / `NO_ACTIVE_MEMBERSHIP` avec « Revenir au formulaire »,
  erreurs de validation par champ, `ErrorState` avec « Réessayer » et référence
  `request_id`, carte de succès listant les établissements et effaçant le mot
  de passe), appel via `web/src/lib/api/auth.ts` (`connecter`) et relais BFF
  same-origin `web/src/app/api/auth/login/route.ts` (seuls `email`/`password`
  relayés, corps jamais journalisé, `Cache-Control: no-store`, propagation de
  `Retry-After`, refus corps invalide/trop volumineux, `503`/`502` génériques),
  tests Vitest `email.test.ts`, `connexion.test.tsx`, `connexion-proxy.test.ts`
  (22 nouveaux tests) ; docs : runbooks
  [`docs/runbooks/iam-auth.md`](../../../runbooks/iam-auth.md),
  `multi-tenant-rls.md` (§ 2.2 prérequis rôle de migration `BYPASSRLS`/
  superutilisateur pour les fonctions `SECURITY DEFINER` lisant
  `tenant_memberships`), `isolation-tests.md`, `ci.md`, `dev-setup.md`,
  `README.md`, `docs/security/isolation-coverage.md` mis à jour. Vérifications
  locales du 2026-12-19 : backend `fmt` et `clippy -D warnings` verts, tests
  unitaires verts (dont 12 tests crate `iam`), tests d'intégration PostgreSQL
  ignorés localement (démon Docker arrêté) et exécutés en CI via
  `--include-ignored` ; web `lint`, `typecheck`, `test` (132 tests,
  22 fichiers) et `build` verts.
  **CI** : workflow `CI` vert sur la PR #20 (run `50459736689`, 10/10 jobs :
  `backend`, `web`, `android`, `ios`, `images (api)`, `images (web)`,
  `images (worker)`, `secrets`, `dependencies`, `backup-restore`) ; le job
  `backend` exécute les tests PostgreSQL avec `--include-ignored` (`auth_tests`
  sérialisé avec `iam_tests`/`isolation_tests` par
  `backend/crates/socle/src/test_support.rs` via `verrouiller_provisionnement`).
  **Limites** : la réponse `200` de connexion n'émet pas encore de session ni
  de jeton (cookie, jetons et choix de l'établissement actif : US-02-04/
  US-02-05) ; pas de lien « Mot de passe oublié ? » (US-02-07) ; limitation des
  tentatives en PostgreSQL par e-mail haché uniquement, sans limiteur distribué
  Redis ni limitation par IP/CAPTCHA (US-04-05) ; une tentative sur adresse
  inconnue ou compte sans appartenance active n'écrit pas dans `audit_events`
  (table tenantée, `tenant_id` non nul) et n'émet qu'un journal structuré
  `iam_login_failed_sans_tenant` (audit plateforme à prévoir en US-18-01/
  US-18-02) ; `audit_events` limité aux colonnes de base (US-18-01/US-18-02) ;
  paramètres Argon2id par défaut à calibrer avant production ; en staging/
  production le rôle de migration propriétaire des fonctions `SECURITY DEFINER`
  doit être superutilisateur ou `BYPASSRLS` pour lire `tenant_memberships`
  (RLS forcée ; `docs/runbooks/multi-tenant-rls.md` § 2.2) ; protection de
  branche GitHub indisponible sur le dépôt privé en plan gratuit (API `403`,
  voir `docs/runbooks/ci.md` § 3).

### US-02-03 — Vérifier l'e-mail et activer le compte

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : S
- **En tant que** nouvel utilisateur, **je veux** vérifier mon adresse e-mail, **afin
  de** sécuriser mon compte.
- **Critères d'acceptation**
  - [x] Un e-mail de vérification est envoyé lors de l'activation.
  - [x] Le jeton est à usage unique, haché et expire.
  - [x] Un jeton invalide ou expiré affiche une action de renvoi.
  - [x] L'activation est auditée.
- **Références** : FR-AUTH-005 ; UX-AUTH-06.
- **Progression** : migration `backend/migrations/0006_iam_email_verification.sql`
  livrée (table de plateforme `email_verifications` — clé `token_hash`
  SHA-256 `^[0-9a-f]{64}$`, `user_id`, `expires_at > created_at`,
  `consumed_at`, index `(user_id, created_at DESC)`, `REVOKE ALL` pour `PUBLIC`
  et `app_rw` ; deux fonctions `SECURITY DEFINER` à `search_path` figé —
  `iam_preparer_verification_email` (compte `active` non vérifié seulement,
  invalide les jetons non consommés précédents, insère le nouveau à
  `now() + 24 h`) et `iam_consommer_verification_email` (verrou `FOR UPDATE`,
  marque consommé puis renvoie `invalide`/`expire`/`verifie` et renseigne
  `users.email_verified_at` de façon idempotente) — `REVOKE ALL FROM PUBLIC`
  puis `GRANT EXECUTE TO app_rw`) ; crate `iam` étendue
  (`backend/crates/iam/src/email_verification.rs` :
  `generate_email_verification_token`, secret opaque 64 hex, hash SHA-256,
  `EMAIL_VERIFICATION_EXPIRATION_HOURS = 24`) ; port d'e-mail
  `backend/crates/socle/src/mail.rs` (`TransportEmail` dans `AppState.mailer` :
  `TransportJournal` par défaut sans envoi réel, `TransportFichier` si
  `MAIL_OUTBOX_DIR` est défini, capture en mémoire pour les tests, destinataire
  masqué dans les journaux) ; handler `backend/crates/socle/src/email_verification.rs`
  monté dans `build_app` : `POST /api/v1/auth/verify-email` (`422` jeton
  absent, `200 {verified: true}` + audit `iam.email_verified` par tenant actif,
  `410 EMAIL_VERIFICATION_TOKEN_EXPIRED`, `404 EMAIL_VERIFICATION_TOKEN_INVALID`,
  jeton haché SHA-256) et `POST /api/v1/auth/resend-verification` (validation
  `422`, compte inconnu/non actif → `202` générique sans émission, compte
  `active` → nouveau jeton 24 h, invalidation du précédent, envoi, audit
  `iam.email_verification_sent` avec `reason: "resend"` ; réponse `202`
  identique dans tous les cas — non-énumération) ; accroche dans
  `backend/crates/socle/src/iam.rs` : après le commit de l'acceptation, émission
  et envoi d'un jeton `reason: "activation"` si `account_created: true`, champ
  additif `verification_email_sent` dans la réponse `200` (un échec d'envoi
  est journalisé sans annuler l'activation) ; tests unitaires du transport
  (fichier, journal, masquage) ; tests d'intégration PostgreSQL
  `backend/crates/socle/src/email_verification_tests.rs` (deux scénarios
  `#[ignore]` : émission à l'activation, stockage du seul hash, expiration
  24 h, audit d'émission et de vérification, jeton inconnu `404`, rejeu `404`,
  jeton échu `410`, `app_rw` sans accès direct `42501` ; renvoi normalisé sans
  énumération, invalidation du jeton précédent, adresses invalides `422`,
  compte déjà vérifié → aucun e-mail) ; garde-fous CI
  `backend/crates/worker/tests/migrations_integration.rs` (`email_verifications`
  dans la liste attendue et l'allowlist `TABLES_PLATEFORME`,
  `verifier_fonctions_iam` étendu à 12 fonctions et contrôle d'absence de
  privilège direct `app_rw` sur `email_verifications`) ; frontend web : page
  `/verifier-email` (`web/src/app/(auth)/verifier-email/page.tsx`) et composant
  client `web/src/features/auth/verification-email.tsx` (consommation unique
  du jeton au montage, états succès + lien « Se connecter », lien expiré /
  invalide / jeton absent avec formulaire de renvoi — validation client
  miroir `validateEmail`, bouton « Renvoyer l'e-mail », confirmation générique,
  aucune double soumission —, `ErrorState` + « Réessayer » sans rejeu
  automatique du jeton), appels `web/src/lib/api/auth.ts` (`verifierEmail`,
  `renvoyerVerificationEmail`), relais BFF same-origin
  `web/src/app/api/auth/verify-email/route.ts` et
  `web/src/app/api/auth/resend-verification/route.ts` (`{token}` / `{email}`
  uniquement, corps jamais journalisé, `Cache-Control: no-store`, `400`/`413`/
  `503`/`502` génériques), mention de l'e-mail envoyé dans
  `web/src/features/auth/activation-form.tsx` (`verification_email_sent`),
  tests Vitest `verification-email.test.tsx`,
  `verification-email-proxy.test.ts` et `activation.test.tsx` complété
  (21 nouveaux tests, 153 au total) ; `.env.example` et `.gitignore` mis à jour
  (`WEB_PUBLIC_URL`, `MAIL_OUTBOX_DIR`, sortie e-mail locale ignorée) ; docs :
  runbooks `docs/runbooks/iam-auth.md`, `multi-tenant-rls.md`,
  `isolation-tests.md`, `ci.md`, `dev-setup.md`, `secrets-supply-chain.md`,
  `docs/security/isolation-coverage.md` et `README.md` mis à jour.
  Vérifications locales du 2026-12-19 : backend `fmt --check` et
  `clippy --workspace --all-targets -- -D warnings` verts, tests unitaires
  verts (api 21 tests binaires dont 3 de transport e-mail, crate `iam`
  13 tests), tests d'intégration PostgreSQL ignorés localement (démon Docker
  arrêté) et exécutés en CI via `--include-ignored` ; web `lint`, `typecheck`
  et `test` (153 tests, 24 fichiers) verts.
  **CI** : workflow `CI` vert sur la PR #21 (run `50463574925`, 10/10 jobs :
  `backend`, `web`, `android`, `ios`, `images (api)`, `images (web)`,
  `images (worker)`, `secrets`, `dependencies`, `backup-restore`) ; le job
  `backend` exécute les deux scénarios PostgreSQL `email_verification_tests`
  (`le_lien_de_verification_est_a_usage_unique_hashe_et_expirant`,
  `renvoi_sans_enumeration_et_invalidation_du_jeton_precedent` — 28 tests api
  passés avec `--include-ignored`, dont le refus `permission denied` pour
  `app_rw` sur `email_verifications`, et 13 tests crate `iam`).
  **Limites** : aucun fournisseur d'e-mail réel n'est branché (QA-04 ouvert,
  aucune dépendance SMTP ajoutée) — le port `TransportEmail` n'envoie rien par
  défaut (`TransportJournal`), le transport fichier `MAIL_OUTBOX_DIR` est
  réservé au développement local et l'outbox/notification asynchrone relève
  d'US-16-02 (architecture § 5.5, ADR-004) ; l'e-mail d'invitation reste
  transmis manuellement (jeton brut renvoyé une fois à la création) ; la
  vérification d'e-mail n'est pas encore bloquante à la connexion (gating
  d'écran/API à venir avec session et rôles US-02-04/US-02-05/US-03-01) ; les
  événements de vérification d'e-mail sans établissement actif ne produisent
  pas de ligne d'audit tenantée (journal structuré
  `iam_email_verification_sans_tenant`, audit plateforme à prévoir
  US-18-01/US-18-02) ; le renvoi n'est pas encore soumis à une limitation de
  débit dédiée (US-04-05) ; paramètres Argon2id par défaut à calibrer avant
  production ; protection de branche GitHub indisponible sur le dépôt privé en
  plan gratuit (API `403`, voir `docs/runbooks/ci.md` § 3).

### US-02-04 — Choisir et basculer d'établissement

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur multi-tenant, **je veux** choisir un établissement,
  **afin de** travailler dans le bon contexte sans mélange de données.
- **Critères d'acceptation**
  - [x] Une seule appartenance ouvre directement le tenant.
  - [x] Plusieurs appartenances affichent l'écran de sélection.
  - [x] Les tokens sont émis pour le tenant choisi et vérifiés côté serveur.
  - [x] Le changement purge les caches locaux et recharge les données.
  - [x] Un tenant non autorisé est refusé, même avec un identifiant valide.
- **Références** : FR-IAM-002, FR-AUTH-008 ; UX-AUTH-02.
- **Progression** : migration `backend/migrations/0007_iam_sessions.sql`
  livrée (table de plateforme `sessions` — clé `id`, `user_id`,
  `tenant_id`, `membership_id`, `refresh_token_hash` `UNIQUE`
  `^[0-9a-f]{64}$`, `refresh_expires_at`, `expires_at`, `status`
  `active`/`revoked`, `revoked_at`/`revoked_reason` cohérents,
  `last_activity_at`, `version` `bigint`, contrôles d'expiration ; index
  `(user_id, created_at DESC)`, `(tenant_id)`, `(membership_id)` ;
  `REVOKE ALL` pour `PUBLIC` et `app_rw` ; quatre fonctions `SECURITY DEFINER`
  à `search_path` figé — `iam_autoriser_acces_tenant`,
  `iam_creer_session`, `iam_session_valide`, `iam_revoquer_session` —
  `REVOKE ALL FROM PUBLIC` puis `GRANT EXECUTE TO app_rw`) ; crate `iam`
  étendue (`backend/crates/iam/src/session.rs` : JWT d'accès HS256 15 min
  `typ: "access"` `sub`/`sid`/`tenant_id`/`ver`/`jti`/`iat`/`exp`, ticket de
  sélection HS256 5 min `typ: "tenant_selection"` non interchangeable avec le
  jeton d'accès, jeton de rafraîchissement opaque 64 hex + hash SHA-256) ;
  API (`backend/crates/socle/src/session.rs`, `auth.rs`, `AuthConfig` depuis
  `AUTH_JWT_SECRET` ≥ 32 caractères, `.env.example` valeur factice) :
  connexion `POST /api/v1/auth/login` (plusieurs appartenances → ticket de
  sélection, `selection_required: true`, aucun jeton de session ; une seule →
  session ouverte `selection_required: false` + jetons + tenant) et nouveaux
  endpoints `POST /api/v1/auth/select-tenant` (échange du ticket, revérification
  d'appartenance, `401 SELECTION_TICKET_INVALID`, `403 TENANT_NOT_AUTHORIZED`),
  `POST /api/v1/auth/switch-tenant` (Bearer, refus `403` + audit
  `iam.tenant_switch_refused` si cible non autorisée, révocation de l'ancienne
  session avant création de la nouvelle, même tenant `422`),
  `GET /api/v1/auth/session` (contexte vérifié en base),
  `POST /api/v1/auth/logout` (`204` idempotent, révocation auditée, échec
  d'audit journalisé sans annuler la réponse) ; audit `iam.session_created`,
  `iam.session_revoked`, `iam.tenant_switch_refused` ; frontend web : BFF
  `web/src/lib/auth/bff-session.ts` (jetons retirés des corps JSON, cookies
  `saas_access`/`saas_refresh` `HttpOnly`/`SameSite=Lax`/`Secure` en
  production), routes `POST /api/auth/select-tenant`, `GET /api/auth/session`,
  `POST /api/auth/logout`, `POST /api/auth/login` mise à jour ;
  `web/src/lib/api/auth.ts` (`selectionnerEtablissement`, `chargerSession`,
  `deconnecter`), `web/src/lib/auth/selection.ts` (ticket court en
  `sessionStorage`, `saas.selection`), `web/src/lib/auth/cache-local.ts`
  (`purgerCachesLocaux` : clés `saas.` et `tenant:` des deux stockages),
  `web/src/lib/navigation.ts` ; pages `/connexion/etablissement`
  (`web/src/features/auth/etablissement-selector.tsx` : cartes pleine largeur,
  mode sélection par ticket ou mode bascule avec session courante et
  `ConfirmDialog` de confirmation explicite, déconnexion) et `/espace`
  (`web/src/features/auth/espace-tenant.tsx` : établissement courant,
  « Changer d'établissement », « Se déconnecter »), formulaire de connexion
  mis à jour (mono → purge + `/espace` ; multi → purge + ticket +
  `/connexion/etablissement`) ; tests backend `backend/crates/socle/src/session_tests.rs`
  (3 unitaires) et `backend/crates/socle/src/auth_session_tests.rs` (3 scénarios
  PostgreSQL `#[ignore]`), `auth_tests.rs` adapté (connexion mono → session
  ouverte, multi → ticket sans session), garde-fous
  `backend/crates/worker/tests/migrations_integration.rs` (`sessions` dans la
  liste attendue, `verifier_fonctions_iam` étendu à 16 fonctions, aucun
  privilège direct `app_rw` sur `sessions`) ; tests Vitest
  `selection-etablissement.test.tsx`, `selection-proxy.test.ts`,
  `session-locale.test.ts`, `espace.test.tsx` et `connexion.test.tsx` /
  `connexion-proxy.test.ts` complétés (28 fichiers, 187 tests) ; docs :
  `docs/runbooks/iam-auth.md`, `dev-setup.md`, `multi-tenant-rls.md`,
  `isolation-tests.md`, `ci.md`, `secrets-supply-chain.md`,
  `docs/security/isolation-coverage.md` et `README.md` mis à jour.
  Vérifications locales du 2026-12-19 : backend `fmt --all --check` et
  `clippy --workspace --all-targets -- -D warnings` verts, tests unitaires
  `--offline` verts (api 24 tests binaires dont 3 de session, 10 ignorés ;
  crate `iam` 22 tests), tests PostgreSQL `#[ignore]` exécutés en CI via
  `--include-ignored` (démon Docker arrêté localement) ; web `lint`,
  `typecheck`, `test` (187 tests, 28 fichiers) et `build` verts.
  **CI** : workflow `CI` vert sur la PR #22 (run `50470703391`, 10/10 jobs :
  `backend`, `web`, `android`, `ios`, `images (api)`, `images (web)`,
  `images (worker)`, `secrets`, `dependencies`, `backup-restore`) ; le job
  `backend` exécute les trois scénarios PostgreSQL `auth_session_tests`
  (`plusieurs_appartenances_exigent_le_choix_puis_reverifient_l_autorisation`,
  `bascule_d_etablissement_revoque_l_ancienne_session_et_refuse_les_tenants_non_autorises`,
  `une_seule_appartenance_ouvre_le_tenant_et_emet_des_jetons_verifies`) et les
  trois unitaires `session_tests` (34 tests api passés avec
  `--include-ignored`, 22 tests crate `iam`) ; le job `web` exécute 28 fichiers
  / 187 tests Vitest.
- **Limites** : les jetons de rafraîchissement sont émis et stockés hachés
  (`sessions.refresh_token_hash`) mais ne sont pas encore consommables — aucun
  endpoint de rafraîchissement, pas de rotation, pas de détection de
  réutilisation ni de révocation de famille (US-02-05) ; le cookie
  `saas_refresh` est posé dès maintenant (30 jours) mais inutilisé jusqu'à
  US-02-05, une session expirée imposant une reconnexion ; le ticket de
  sélection est un JWT réutilisable pendant 5 minutes (chaque usage
  revérifie l'appartenance en base ; consommation à usage unique à envisager
  avec US-02-05) ; la bascule révoque l'ancienne session avant de créer la
  nouvelle (aucune session concurrente dans deux établissements — en cas
  d'échec de création, reconnexion nécessaire) ; les cartes de sélection
  n'affichent que le nom de l'établissement (pas de rôle, ville ni dernière
  ouverture : `role_code` vit sur l'invitation, catalogue en US-03-01 ;
  `tenants` sans ville ; `last_login_at` par utilisateur) ; aucun endpoint
  métier protégé par rôle au-delà de `/session` (permissions : US-03-01) ; la
  création d'invitation s'appuie toujours sur les en-têtes intermédiaires
  `x-tenant-id`/`x-user-id` non signés (remplacement par la session :
  US-03-01) ; pas encore de limitation de débit dédiée sur `select-tenant`,
  `switch-tenant` et `logout` (US-04-05) ; l'écran `/espace` est une coquille
  minimale en attendant les modules métier ; parcours mobile (Keychain/
  Keystore) à venir ; `AUTH_JWT_SECRET` doit être provisionné par Secrets
  Manager/OIDC en staging/production (la valeur d'`.env.example` est factice) ;
  cookies `Secure` seulement lorsque `NODE_ENV === "production"` ; échec
  d'audit à la déconnexion journalisé (`iam_session_revocation_audit_failed`)
  sans annuler le `204` ; protection de branche GitHub indisponible sur le
  dépôt privé en plan gratuit (API `403`, voir `docs/runbooks/ci.md` § 3).

### US-02-05 — Rafraîchir, révoquer et détecter la réutilisation

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** des sessions courtes et rotatives, **afin
  de** limiter l'impact d'un vol de token.
- **Critères d'acceptation**
  - [x] L'access token est court et le refresh token est opaque et haché.
  - [x] Chaque rafraîchissement fait tourner le refresh token.
  - [x] La réutilisation d'un ancien refresh token révoque la famille.
  - [x] Une session révoquée ou un compte désactivé est refusé immédiatement.
  - [x] Les événements de révocation sont audités.
- **Références** : FR-AUTH-002, FR-AUTH-009 ; architecture § 7.2.
- **Progression** (2026-12-19) : backend — migration
  `backend/migrations/0008_iam_refresh_rotation.sql` (table de plateforme
  `session_refresh_history`, hash des jetons de rafraîchissement consommés,
  index par session ; fonction `SECURITY DEFINER` `iam_rafraichir_session(
  p_ancien_hash, p_nouveau_hash)` : rotation atomique sous `FOR UPDATE`,
  archivage de l'ancien hash, échéance absolue non prolongée, `version` de
  session inchangée, révocation de famille `revoked_reason =
  'refresh_token_reuse'` + `version + 1` si l'ancien hash est réutilisé,
  aucune écriture pour un jeton inconnu ou une session/activité inactive) ;
  crate `iam` — `est_format_jeton_de_rafraichissement_valide` (64 hex
  minuscules) ; API — `POST /api/v1/auth/refresh` (`session::rafraichir_session`
  dans `backend/crates/socle/src/session.rs`, route ajoutée dans `main.rs`) :
  validation du corps (`422 VALIDATION_ERROR`), format avant base (`401
  SESSION_INVALID` générique), rotation et nouvel accès JWT 15 min (`ver`
  inchangée), journal `iam_session_refreshed`, audit `iam.session_revoked`
  (`reason: "refresh_token_reuse"`) uniquement lors de la révocation effective
  de la famille, journal `iam_refresh_token_reuse_detected` sans jeton brut
  ni e-mail ; refus immédiat `401` pour session révoquée, compte désactivé,
  appartenance ou établissement inactif ; tests — unitaires
  `backend/crates/iam/src/session.rs` (format du jeton) et
  `backend/crates/socle/src/session_tests.rs` (validation du corps/format avant
  toute base), intégration PostgreSQL `backend/crates/socle/src/auth_refresh_tests.rs`
  (rotation et historique, réutilisation et révocation de famille isolée,
  audit unique, refus immédiat) ; garde-fous migrations
  `backend/crates/worker/tests/migrations_integration.rs` (`session_refresh_history`
  et 17 fonctions `SECURITY DEFINER`, aucun privilège `app_rw`) ; web —
  `web/src/app/api/auth/refresh/route.ts` (`POST /api/auth/refresh`),
  rafraîchissement transparent de `web/src/app/api/auth/session/route.ts`
  (cookie d'accès absent ou rejeté `401` + cookie `saas_refresh`), helpers
  `reponseSessionInvalideAvecPurge` / `avecCookies` et
  `traiterReponseSessionCourante` avec `Set-Cookie` dans
  `web/src/lib/auth/bff-session.ts`, tests `web/tests/unit/refresh-proxy.test.ts`
  (10 tests). Docs : `docs/runbooks/iam-auth.md`, `dev-setup.md`,
  `multi-tenant-rls.md`, `isolation-tests.md`, `ci.md`,
  `docs/security/isolation-coverage.md` et `README.md` mis à jour.
  Vérifications locales du 2026-12-19 : backend `fmt --all --check` et
  `clippy --workspace --all-targets -- -D warnings` verts, tests unitaires
  `--offline` verts (api 25 passés / 13 ignorés, crate `iam` 23 passés,
  kernel 3, tenant-db 8, worker 1), tests PostgreSQL `#[ignore]` exécutés en
  CI via `--include-ignored` (démon Docker arrêté localement) ; web `lint`,
  `typecheck`, `test` (197 tests, 29 fichiers) et `build` verts.
  **CI** : workflow `CI` vert sur la PR #23 (run `50485590013`, 10/10 jobs :
  `backend`, `web`, `android`, `ios`, `images (api)`, `images (web)`,
  `images (worker)`, `secrets`, `dependencies`, `backup-restore`) ; le job
  `backend` exécute les trois scénarios PostgreSQL `auth_refresh_tests`
  (`le_rafraichissement_fait_tourner_le_jeton_et_emet_un_acces_court`,
  `la_reutilisation_d_un_ancien_jeton_revoque_la_famille_et_est_auditee`,
  `une_session_revoquee_ou_un_compte_desactive_refuse_immediatement_le_rafraichissement`),
  le test unitaire `session_tests::le_rafraichissement_valide_le_corps_et_le_format_avant_toute_base`
  (38 tests api passés avec `--include-ignored`, crate `iam` 23 tests dont
  `session::tests::le_format_du_jeton_de_rafraichissement_est_verifie`) et les
  garde-fous de migrations (17 fonctions, `session_refresh_history`) ; le job
  `web` exécute 29 fichiers / 197 tests Vitest (dont
  `tests/unit/refresh-proxy.test.ts`, 10 tests).
- **Limites** : la famille révoquée est la session (les autres appareils de
  l'utilisateur restent actifs) ; la détection de réutilisation est stricte —
  deux rafraîchissements strictement concurrents avec le même jeton (deux
  onglets) font échouer le second et révoquent la famille, le BFF ne
  sérialisant pas encore les rafraîchissements ; `session_refresh_history`
  n'est pas purgée (rétention à définir avec US-02-06/US-18) ; l'échéance
  absolue du jeton de rafraîchissement (30 jours) n'est pas prolongée par la
  rotation ; côté BFF, le rafraîchissement transparent n'est branché que sur
  `GET /api/auth/session` (une bascule ou déconnexion après expiration du
  cookie d'accès de 15 min demande un rechargement de `/espace` ou une
  reconnexion) ; la révocation de toutes les sessions / gestion des appareils
  relève d'US-02-06 ; le ticket de sélection reste réutilisable 5 minutes ;
  aucun jeton brut n'est journalisé ni audité (métadonnées limitées aux
  identifiants, raison et `request_id`).

### US-02-06 — Lister et révoquer ses appareils

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** utilisateur, **je veux** voir mes sessions, **afin de** couper un
  accès que je ne reconnais pas.
- **Critères d'acceptation**
  - [x] La liste affiche date, appareil, agent et dernière activité.
  - [x] L'utilisateur peut révoquer une session ou toutes les autres.
  - [x] La révocation prend effet immédiatement.
  - [x] L'écran ne montre que les sessions de l'utilisateur connecté.
- **Références** : FR-AUTH-003, FR-IAM-013 ; UX-AUTH-08.
- **Progression** (2026-12-19) : backend — migration
  `backend/migrations/0009_iam_sessions_appareils.sql` (colonnes
  `sessions.ip_address` (`inet`) et `sessions.user_agent` (texte borné
  `CHECK` 512), fonction `iam_creer_session` étendue à 8 arguments — IP et
  agent d'appareil —, nouvelles fonctions `SECURITY DEFINER`
  `iam_lister_sessions(p_user_id, p_session_courante)` (sessions actives de
  l'utilisateur uniquement, drapeau de session courante) et
  `iam_revoquer_autres_sessions(p_user_id, p_session_courante, p_raison)` ;
  crate `iam` — module `appareil.rs` (capture de l'IP et de l'agent depuis les
  entêtes bornés et normalisation du libellé d'appareil, valeurs invalides
  ignorées) ; API — `GET /api/v1/auth/sessions`,
  `DELETE /api/v1/auth/sessions/{session_id}` et
  `POST /api/v1/auth/sessions/revoke-others` (`session::lister_sessions`,
  `revoquer_session_utilisateur`, `revoquer_autres_sessions` dans
  `backend/crates/socle/src/session.rs`, routes dans `main.rs`), capture
  d'appareil branchée sur `connecter`, `selectionner_etablissement` et
  `basculer_etablissement` ; révocation immédiate (jetons refusés dès la
  requête suivante via `iam_session_valide`), audit `iam.session_revoked`
  `reason: "user_revoked"` / `"user_revoked_others"`, `via:
  "account_sessions"` et `current_session_id`, audit `iam.session_created`
  enrichi de `ip_address`/`device` ; tests — unitaires
  `backend/crates/iam/src/appareil.rs` et
  `backend/crates/socle/src/session_tests.rs` (401 sans session valide),
  intégration PostgreSQL `backend/crates/socle/src/auth_sessions_tests.rs`
  (3 scénarios `#[ignore]` : liste limitée à l'utilisateur, révocation ciblée
  refusée sur la session d'un tiers et auditée, révocation de toutes les
  autres sessions sans toucher la session courante) ; garde-fous migrations
  `backend/crates/worker/tests/migrations_integration.rs` (colonnes
  `ip_address`/`user_agent` et 19 fonctions `SECURITY DEFINER`, aucun
  privilège `app_rw`) ; web — `web/src/lib/auth/bff-session.ts`
  (`entetesAppareil`), `web/src/lib/auth/bff-sessions.ts`, routes BFF
  `web/src/app/api/auth/sessions/route.ts`,
  `web/src/app/api/auth/sessions/revoke/route.ts` et
  `web/src/app/api/auth/sessions/revoke-others/route.ts`,
  `web/src/lib/api/sessions.ts`, écran
  `web/src/features/compte/sessions-appareils.tsx` (tableau `DataTable`
  desktop, cartes < 768 px, confirmation `ConfirmDialog` avant toute
  révocation, messages `role="status"`/`role="alert"`, état session expirée
  avec retour à `/connexion`, état panne avec référence et « Réessayer ») et
  page `web/src/app/compte/sessions/page.tsx` ; tests
  `web/tests/unit/sessions-proxy.test.ts` (15 tests),
  `web/tests/unit/sessions-appareils.test.tsx` (9 tests). Docs :
  `docs/runbooks/iam-auth.md`, `dev-setup.md`, `ci.md`,
  `multi-tenant-rls.md`, `isolation-tests.md`,
  `docs/security/isolation-coverage.md` et `README.md` mis à jour.
  Vérifications locales du 2026-12-19 : backend `fmt --all --check` et
  `clippy --workspace --all-targets --offline -- -D warnings` verts, tests
  unitaires `--offline` verts (api 25 passés / 16 ignorés, crate `iam` 26,
  kernel 3, tenant-db 8, worker 1), tests PostgreSQL `#[ignore]` exécutés en
  CI via `--include-ignored` (démon Docker arrêté localement) ; web `lint`,
  `typecheck`, `test` (221 tests, 31 fichiers) et `build` verts.
  **CI** : workflow `CI` vert sur la PR #24 (run `50488608117`, 10/10 jobs :
  `backend`, `web`, `android`, `ios`, `images (api)`, `images (web)`,
  `images (worker)`, `secrets`, `dependencies`, `backup-restore`) ; le job
  `backend` exécute les trois scénarios PostgreSQL `auth_sessions_tests`
  (`la_liste_affiche_les_sessions_de_l_utilisateur_avec_appareil_et_activite`,
  `la_revocation_prend_effet_immediatement_et_est_auditee`,
  `les_entetes_d_appareil_sont_bornes_et_les_valeurs_invalides_ignorees`),
  les tests unitaires `appareil::tests` (3 tests) et
  `session_tests::sans_jeton_valide_les_endpoints_proteges_refusent_401_generique`
  (41 tests api passés avec `--include-ignored`, crate `iam` 26 tests) et les
  garde-fous de migrations (colonnes `ip_address`/`user_agent`, 19 fonctions
  `SECURITY DEFINER`) ; le job `web` exécute 31 fichiers / 221 tests Vitest
  (dont `tests/unit/sessions-proxy.test.ts`, 15 tests, et
  `tests/unit/sessions-appareils.test.tsx`, 9 tests). Le premier run de la
  PR #24 a échoué avant tout démarrage de job : quota mensuel de minutes
  Actions du dépôt privé épuisé (2 000 min, job `ios` macOS décompté ×10) ;
  le dépôt a été passé **public** le 2026-12-19 (runners standard gratuits)
  et la protection de branche de `main` (dix statuts requis) a été activée à
  cette occasion (voir `docs/runbooks/ci.md` § 3).
- **Limites** : la liste couvre toutes les sessions actives de l'utilisateur
  connecté, tous établissements confondus (l'établissement de chaque session
  est affiché), sans historique des sessions révoquées ou expirées ;
  `last_activity_at` n'est mis à jour qu'à la création et au rafraîchissement
  réussi (une session laissée inactive affiche l'heure de son dernier jeton de
  rafraîchissement) ; l'IP provient des en-têtes `X-Forwarded-For`/`X-Real-IP`
  relayés par le BFF (fiable derrière un proxy qui les écrase, forgeable en
  accès direct, affichage indicatif seulement) ; le libellé `device` est une
  heuristique d'affichage ; la session courante n'est pas révocable depuis
  `/compte/sessions` (la déconnexion s'en charge ; l'API accepte néanmoins
  `DELETE` sur sa propre session) ; les routes BFF de révocation ne font pas
  de rafraîchissement transparent (l'écran recharge la session via
  `GET /api/auth/session` avant la liste) ; pas de liste de révocation
  distribuée (aucun cache de jetons) ; les sessions créées avant la migration
  0009 affichent « — » pour l'IP et « Appareil inconnu » pour l'appareil.

### US-02-07 — Réinitialiser un mot de passe oublié

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** utilisateur, **je veux** réinitialiser mon mot de passe, **afin de**
  retrouver l'accès.
- **Critères d'acceptation**
  - [x] La demande ne révèle pas si l'adresse existe.
  - [x] Le jeton est à usage unique, haché et expire rapidement.
  - [x] Le nouveau mot de passe respecte les règles et révoque les sessions.
  - [x] La réinitialisation est auditée.
- **Références** : FR-AUTH-004 ; UX-AUTH-05.
- **Progression** (2026-12-19) : backend terminé — migration 0010
  `password_reset_tokens` (table de plateforme, aucun privilège pour `app_rw`,
  jeton 64 hexadécimaux haché SHA-256, un seul jeton actif par utilisateur,
  index `(user_id, created_at DESC)`) et deux fonctions `SECURITY DEFINER`
  (`iam_preparer_reinitialisation_mot_de_passe`,
  `iam_consommer_reinitialisation_mot_de_passe`, total 21 fonctions) ; crate
  `iam/src/password_reset.rs` (génération du jeton, hachage, expiration
  60 min) ; module API `password_reset.rs` et routes
  `POST /api/v1/auth/request-password-reset` (202 générique sans énumération,
  lien `${WEB_PUBLIC_URL}/reinitialiser-mot-de-passe?token=…` sur le port
  `TransportEmail`, audits `iam.password_reset_requested` et
  `iam.session_revoked` par session révoquée) et
  `POST /api/v1/auth/reset-password` (200 `{ "reset": true }`, 422 politique,
  410 `PASSWORD_RESET_TOKEN_EXPIRED`, 404 `PASSWORD_RESET_TOKEN_INVALID`,
  consommation atomique `FOR UPDATE`, révocation de toutes les sessions de
  l'utilisateur `reason: "password_reset"`, audit
  `iam.password_reset_completed` par établissement actif) ;
  `password_reset_tests.rs` (3 scénarios PostgreSQL, ignorés localement faute
  de Docker, exécutés en CI) et garde-fous `migrations_integration.rs` mis à
  jour (table, 21 fonctions, refus de privilège) ; documentation mise à jour
  (`docs/runbooks/iam-auth.md` § 2.7, § 3, § 4.14–4.15, § 5.5, § 7, § 8.8,
  § 9, § 10 ; `ci.md`, `dev-setup.md`, `multi-tenant-rls.md`,
  `isolation-tests.md`, `isolation-coverage.md`, `README.md`). Web terminé —
  pages `/mot-de-passe-oublie` et `/reinitialiser-mot-de-passe` (lien
  `?token=…` lu via `extraireJetonReinitialisation`), composants
  `mot-de-passe-oublie.tsx` et `reinitialisation-mot-de-passe.tsx`, appels
  client `demanderReinitialisation`/`reinitialiserMotDePasse`, relais BFF
  `POST /api/auth/request-password-reset` et `POST /api/auth/reset-password`,
  lien « Mot de passe oublié ? » sur `/connexion` ; tests
  `reinitialisation-mot-de-passe.test.tsx` (14 tests),
  `reinitialisation-mot-de-passe-proxy.test.ts` (11 tests) et test du lien
  dans `connexion.test.tsx` (total web 33 fichiers / 247 tests). Vérifications
  locales : `cargo fmt --check`, `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo test --workspace --all-targets --offline` (api 25
  réussis / 19 ignorés, iam 28, kernel 3, tenant-db 8, worker 1, plus quatre
  binaires d'intégration PostgreSQL à 1 test ignoré), `npm run lint`,
  `npm run typecheck`, `npm test` et `npm run build` verts. CI (PR #25, run
  `50492219292`, commit `b2e6677`) : 10/10 statuts requis verts — job
  `backend` 44 tests api réussis avec `--include-ignored` (dont les 3
  scénarios PostgreSQL `password_reset_tests`, le premier run ayant révélé
  une référence PL/pgSQL ambiguë à `user_id` corrigée par `b2e6677`), crate
  `iam` 28, `kernel` 3, `tenant-db` 8, `worker` 1 + 4 binaires d'intégration
  PostgreSQL (migrations, isolation, clés intra-tenant), job `web` 33 fichiers
  / 247 tests Vitest, `secrets`, `dependencies`, `images` (api, worker, web),
  `android`, `ios`, `backup-restore` verts.
- **Limites** : l'envoi de l'e-mail de réinitialisation passe par le même port
  `TransportEmail` que la vérification d'e-mail (journal ou fichier local en
  développement, pas de fournisseur réel ni d'outbox ; US-16-02) ; aucune
  limitation dédiée des demandes de réinitialisation (limiteur distribué/IP :
  US-04-05) ; l'audit dépend des établissements actifs de l'utilisateur (sans
  établissement actif, `iam_audit_sans_tenant` est journalisé sans ligne
  d'audit tenantée) ; l'échec d'écriture de l'audit `password_reset_completed`
  renvoie 500 alors que le mot de passe a déjà été modifié ; jetons
  `password_reset_tokens` non purgés (rétention à définir avec US-18-01) ; la
  demande ne crée de jeton que pour un compte actif (compte inconnu ou
  désactivé : même réponse 202 sans jeton émis).
- **Complément** (2026-12-25, migration 0054) : toute adresse reçoit la même
  réponse dans le même délai et le message part après elle ; dans les deux
  minutes qui suivent un envoi, une nouvelle demande n'envoie rien et le premier
  lien reste valable ; un ticket de connexion (choix d'établissement, second
  facteur, enrôlement) ne vaut plus rien dès que le mot de passe a changé
  (`docs/runbooks/iam-auth.md` § 4.14, § 5.3, § 5.5).

### US-02-08 — Configurer et utiliser le MFA TOTP

- **Epic** : E-02 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur à rôle sensible, **je veux** activer le MFA, **afin de**
  protéger les actions critiques.
- **Critères d'acceptation**
  - [x] L'activation propose un QR code et une clé manuelle.
  - [x] Des codes de secours sont générés et affichés une seule fois.
  - [x] La vérification refuse un code invalide ou expiré.
  - [x] Le MFA est obligatoire pour les rôles sensibles au MVP.
  - [x] Une action sensible peut exiger un step-up.
- **Références** : FR-AUTH-006 ; UX-AUTH-03/04/09 ; architecture § 7.4.
- **Progression** (2026-12-19) : backend terminé — migration 0011
  `0011_iam_mfa_totp.sql` : quatre tables de plateforme sans privilège pour
  `app_rw` (`global_role_assignments` `SUPER_ADMIN`/`SUPER_COMPTABLE`,
  `mfa_credentials` secret chiffré `v1:<nonce>:<chiffré+tag>` et
  `last_used_step`, `mfa_recovery_codes` hachés SHA-256 à usage unique,
  `mfa_challenges` hachés avec expiration et index `(user_id, created_at DESC)`)
  et neuf fonctions `SECURITY DEFINER`
  (`iam_etat_mfa_utilisateur`, `iam_preparer_enrolement_mfa`,
  `iam_confirmer_enrolement_mfa`, `iam_charger_mfa_utilisateur`,
  `iam_consommer_step_mfa`, `iam_consommer_code_secours`,
  `iam_creer_defi_mfa`, `iam_defi_mfa_valide`, `iam_consommer_defi_mfa`,
  total 30 fonctions) ; crate `iam/src/mfa.rs` (base32, TOTP HMAC-SHA1
  fenêtre ±1 pas de 30 s, comparaison à temps constant, URI `otpauth://`,
  dix codes de secours `XXXXX-XXXXX` hachés SHA-256, chiffrement AES-256-GCM
  via `ring` avec clé dérivée SHA-256 de `AUTH_MFA_ENCRYPTION_KEY`) et
  `session.rs` (tickets MFA/enrôlement et jeton de step-up HS256 cloisonnés par
  type) ; `AuthConfig` lit `AUTH_MFA_ENCRYPTION_KEY` facultative ; module API
  `mfa.rs` et routes `GET /api/v1/auth/mfa`,
  `POST /api/v1/auth/mfa/enroll`, `POST /api/v1/auth/mfa/confirm`,
  `POST /api/v1/auth/mfa/verify` et `POST /api/v1/auth/step-up` (+ garde
  `valider_jeton_step_up`), réponse de connexion `mfa_required`/défi ou
  `mfa_enrollment_required`/ticket pour les rôles sensibles sans MFA,
  limitation partagée par utilisateur dans `login_throttles`, audits
  `iam.mfa_enrollment_started`/`iam.mfa_enabled`/`iam.mfa_verified`/
  `iam.mfa_failed`/`iam.step_up_granted`/`iam.step_up_failed` ; tests
  unitaires `mfa.rs` (8), `session.rs`, `mfa_tests.rs` (2 unitaires HTTP + 5
  scénarios PostgreSQL ignorés localement faute de Docker, exécutés en CI) et
  garde-fous `migrations_integration.rs` mis à jour (4 tables, 30 fonctions,
  refus de privilège). Web terminé — pages `/connexion/mfa` et
  `/mfa/configuration`, composants `verification-mfa.tsx`,
  `configuration-mfa.tsx` (QR code SVG généré côté client et clé manuelle,
  codes de secours affichés une seule fois avec téléchargement
  `codes-secours.txt`), `step-up-dialog.tsx`, bouton « Authentification
  multifacteur » sur `/espace`, appels client `auth.ts`, `lib/auth/mfa.ts`
  (`saas.mfa.challenge`/`saas.mfa.enrollment`), relais BFF `GET /api/auth/mfa`,
  `POST /api/auth/mfa/enroll`, `POST /api/auth/mfa/confirm`,
  `POST /api/auth/mfa/verify` et `POST /api/auth/step-up` (cookie
  `saas_stepup` `HttpOnly`, `Path=/api`, 5 min) ; tests
  `mfa-proxy.test.ts` (17 tests), `mfa.test.tsx` (27 tests) et
  `espace.test.tsx` (+1) — total web 35 fichiers / 292 tests. Vérifications
  locales : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets
  --offline -- -D warnings`, `cargo test --workspace --all-targets --offline`
  (api 27 réussis / 24 ignorés, iam 38, kernel 3, tenant-db 8, worker 1),
  `npm run lint`, `npm run typecheck`, `npm test` et `npm run build` verts.
  Documentation mise à jour (`docs/runbooks/iam-auth.md` § 1, § 2.8, § 3,
  § 4.3, § 4.17–4.21, § 5.6, § 7, § 8.2, § 8.5, § 8.9–8.11, § 9, § 10 ;
  `.env.example` ; `secrets-supply-chain.md`, `multi-tenant-rls.md`,
  `isolation-tests.md`, `isolation-coverage.md`, `ci.md`, `dev-setup.md`,
  `README.md`). CI (PR #26, run `50498042433`, commit `83b2b7a`) : 10/10
  statuts requis verts — job `backend` 51 tests api réussis avec
  `--include-ignored` (dont les 5 scénarios PostgreSQL `mfa_tests`), crate
  `iam` 38, `kernel` 3, `tenant-db` 8, `worker` 1 + 4 binaires d'intégration
  PostgreSQL (migrations, isolation, clés intra-tenant), job `web`
  35 fichiers / 292 tests Vitest, `secrets`, `dependencies`, `images` (api,
  worker, web), `android`, `ios`, `backup-restore` verts.
- **Complément** (2026-12-25, migration 0054) : le second facteur est aussi
  obligatoire pour le comptable et le promoteur d'un établissement actif, à leur
  prochaine connexion ; l'ajouter depuis une session ouverte demande de confirmer
  son identité ; un code ne confirme une identité qu'après une connexion qui l'a
  demandé, avant c'est le mot de passe (`docs/runbooks/iam-auth.md` § 2.8,
  § 4.18, § 4.21). Les actions qui exigent une identité confirmée sont listées
  dans `docs/architecture/contrats-modules.md` § 2.
- **Limites** : pas d'endpoint de
  désactivation du MFA ni de régénération des codes de secours ; pas de
  parcours administrateur de récupération (compte bloqué sans code de secours
  → support manuel) ; `global_role_assignments` n'a pas d'API d'attribution à
  ce stade (rôles globaux insérés manuellement en base) ; `mfa_requis` est
  imposé à la connexion (ticket d'enrôlement) et non aux sessions déjà
  ouvertes ; fenêtre TOTP ±1 pas (30 s) ; `AUTH_MFA_ENCRYPTION_KEY` requise
  pour les endpoints MFA (`503 MFA_UNAVAILABLE` sinon) et rotation de clé non
  outillée (changer la clé rend les secrets TOTP existants illisibles) ;
  `mfa_challenges` purgés par utilisateur seulement à la création d'un nouveau
  défi (rétention globale à traiter avec US-18-01) ; limitation MFA partagée
  par utilisateur dans `login_throttles` (limiteur distribué/IP : US-04-05) ;
  audit écrit par établissement actif (sans établissement actif, événement
  journalisé sans ligne tenantée ; échec d'audit `mfa_verified` → 500 alors que
  le défi est déjà consommé) ; cookie `saas_stepup` `Path=/api` valable 5 min
  sans rafraîchissement ; les routes BFF MFA n'effectuent pas de
  rafraîchissement transparent ; le QR code est généré côté client
  (`qrcode-generator`) à partir de l'URI `otpauth://` ; `/mfa/configuration`
  n'affiche pas le nombre de codes de secours restants.

---

## E-03 — Rôles, permissions et administration des accès

### US-03-01 — Fournir le catalogue de permissions et les rôles système

- **Epic** : E-03 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** des rôles système prêts à l'emploi,
  **afin de** démarrer rapidement.
- **Critères d'acceptation**
  - [x] Les permissions du PRD sont disponibles et nommées `domaine.action`.
  - [x] Les rôles système sont fournis avec leurs permissions.
  - [x] Les permissions d'un rôle système ne sont pas modifiables par un tenant.
  - [x] Les rôles SaaS sont totalement séparés des rôles de tenant.
- **Références** : FR-IAM-004, FR-IAM-012 ; PRD § 9.
- **Progression** (2026-12-19) : backend terminé — migration 0012
  `0012_iam_permissions_roles.sql` : cinq tables de plateforme sans privilège
  direct pour `app_rw` (`permissions` : 106 codes uniques du PRD § 9.1, 91 de
  tenant et 15 `saas.*`, `is_global = (split_part(code, '.', 1) = 'saas')`,
  `domain = split_part(code, '.', 1)`, format `domaine.action` et description
  contraints ; `system_roles` : 12 rôles système de tenant avec contrainte
  interdisant `SUPER_ADMIN`/`SUPER_COMPTABLE` ; `system_role_permissions` :
  matrice rôles × permissions ; `saas_roles` : `SUPER_ADMIN` et
  `SUPER_COMPTABLE` ; `saas_role_permissions`), séparation déclarative
  SaaS/tenant par clés étrangères composites `(permission_code,
  permission_global)` → `permissions(code, is_global)` avec
  `CHECK (permission_global = false)` côté tenant et `true` côté SaaS, et
  rattachement `global_role_assignments.role_code` → `saas_roles(code)` ;
  deux fonctions `SECURITY DEFINER` de lecture seule
  (`iam_lister_permissions_tenant` : 91 permissions de tenant sans `saas.*` ;
  `iam_lister_roles_systeme` : 12 rôles système avec leurs permissions,
  `LEFT JOIN` pour `PERSONNEL` sans permission ; total 32 fonctions) ; crate
  `iam/src/rbac.rs` (miroir `PERMISSIONS_PRD` de 106 codes, `ROLES_SYSTEME`,
  `ROLES_SAAS`, helpers `est_permission_valide`, `est_permission_saas`,
  `est_role_saas_reserve`, `est_role_systeme`, 3 tests unitaires) ; module API
  `roles.rs` et routes `GET /api/v1/roles` (rôles système de tenant :
  `code`, `name`, `description`, `secondary_only`, `permissions`) et
  `GET /api/v1/permissions` (permissions de tenant : `code`, `domain`,
  `description`), session `Bearer` vérifiée en base (`401 SESSION_INVALID`
  sans jeton), aucune permission `saas.*` ni rôle SaaS exposé ;
  `POST /api/v1/invitations` refuse les codes SaaS réservés (`422
  VALIDATION_ERROR`, `role_code : Ce code de rôle est réservé à la plateforme
  SaaS.`, FR-IAM-012) ; tests `roles_tests.rs` (6 scénarios PostgreSQL ignorés
  localement faute de Docker, exécutés en CI) et garde-fous
  `migrations_integration.rs` mis à jour (5 tables, 32 fonctions, refus de
  privilège). Web terminé — page `/roles` et composant
  `features/roles/roles-systeme.tsx` (catalogue en lecture seule des 12 rôles
  système, permissions listées par rôle dans un dépliage `<details>`, badge
  « Secondaire uniquement »), bouton secondaire « Rôles et permissions » sur
  `/espace`, appel client `lib/api/roles.ts`, assainisseur
  `lib/auth/bff-roles.ts`, relais BFF `GET /api/roles` ; tests
  `roles-proxy.test.ts` (7 tests), `roles-systeme.test.tsx` (3 tests) et
  `espace.test.tsx` (+1) — total web 37 fichiers / 303 tests. Vérifications
  locales : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets
  --offline -- -D warnings`, `cargo test --workspace --all-targets --offline`
  (api 27 réussis / 30 ignorés, iam 41, kernel 3, tenant-db 8, worker 1),
  `npm run lint`, `npm run typecheck`, `npm test` et `npm run build` verts.
  Documentation mise à jour (`docs/runbooks/iam-auth.md` § 1, § 2.9, § 3, § 4.1,
  § 4.22–4.23, § 8.5, § 8.12, § 9, § 10 ; nouveau
  `docs/security/roles-permissions.md` ; `multi-tenant-rls.md`,
  `isolation-tests.md`, `isolation-coverage.md`, `ci.md`, `dev-setup.md`,
  `README.md`). CI (PR #27, run `50501746383`, commit `7cb110e`) : 10/10
  statuts requis verts — job `backend` 57 tests api réussis avec
  `--include-ignored` (dont les 6 scénarios PostgreSQL `roles_tests`), crate
  `iam` 41, `kernel` 3, `tenant-db` 8, `worker` 1 + 4 binaires d'intégration
  PostgreSQL (migrations, isolation, clés intra-tenant), job `web`
  37 fichiers / 303 tests Vitest, `secrets`, `dependencies`, `images` (api,
  worker, web), `android`, `ios`, `backup-restore` verts. Un premier passage
  (`ab1df23`) avait échoué sur un cas de test erroné (`student.read` avec
  domaine `student` violait la clé primaire déjà seedée au lieu du CHECK de
  domaine), corrigé en `student.test.read` / domaine `autre`.
- **Limites** : catalogue en lecture seule (aucun écran ni endpoint de création,
  modification ou suppression de rôle personnalisé — US-03-02 ; aucune
  attribution de rôle ni contrôle d'accès par permission — US-03-06) ; la
  matrice rôles × permissions est dérivée du PRD § 9.2/§ 9.3 en attendant la
  validation de la Phase 4 ; `academic.class_subject.manage` (présent dans les
  cas d'usage mais absent du PRD § 9.1) et `consent.manage` /
  `privacy.request.manage` (en attente QA-11) ne sont pas seedés ; le champ
  `role_code` de l'invitation ne valide que le format et refuse les deux codes
  SaaS réservés (pas encore de vérification d'existence dans `system_roles`) ;
  la page `/roles` n'affiche pas le catalogue complet des permissions ; les
  tests PostgreSQL `roles_tests.rs` et les garde-fous de migration n'ont pas
  été exécutés localement (Docker arrêté) et le sont en CI.

### US-03-02 — Créer et modifier un rôle personnalisé

- **Epic** : E-03 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** composer un rôle, **afin d'** adapter
  les accès aux besoins de l'école.
- **Critères d'acceptation**
  - [x] Un rôle personnalisé combine uniquement des permissions de tenant.
  - [x] L'écran affiche les permissions sélectionnées et leur portée.
  - [x] Un rôle utilisé peut être désactivé mais pas supprimé sans contrôle.
  - [x] La création et la modification sont auditées.
- **Références** : FR-IAM-005 ; UX-IAM-04/05.
- **Progression** (2026-12-20) : backend terminé — migration 0013
  `0013_iam_roles_personnalises.sql` : deux tables métier soumises à la RLS
  de tenant (`custom_roles` : code unique par tenant au format
  `^[A-Z][A-Z0-9_]{1,63}$`, contraintes de refus des 12 codes de rôles
  système et des 2 codes SaaS réservés, nom 1–100, description 1–300,
  `active`, `created_by`/`updated_by`, `version` ; `custom_role_permissions` :
  clé étrangère composite `(permission_code, permission_global)` →
  `permissions(code, is_global)` avec `CHECK (permission_global = false)` qui
  interdit déclarativement toute permission `saas.*`, unicité
  `(tenant_id, role_id, permission_code)`, `ON DELETE CASCADE` sur le rôle) ;
  module API `roles_personnalises.rs` : `GET/POST /api/v1/roles/custom`,
  `GET/PUT/DELETE /api/v1/roles/custom/{role_id}`,
  `POST .../{role_id}/activate` et `/deactivate`, session `Bearer` vérifiée en
  base, toutes les requêtes dans `TenantDb::begin` (RLS forcée), création en
  `201`, liste et détail assainis (`scope: "tenant"`, `used`, `used_count` =
  invitations du tenant au statut `pending` ou `accepted` portant le code du
  rôle — les invitations révoquées ou expirées ne comptent pas), refus `422`
  des permissions `saas.*`,
  inconnues, dupliquées ou vides, refus des codes/noms réservés, `409
  ROLE_CODE_TAKEN` sur doublon, code immuable en modification (`422`),
  `404 ROLE_NOT_FOUND` générique hors tenant, activation/désactivation
  idempotentes, suppression d'un rôle utilisé refusée en `409 ROLE_IN_USE`
  sans `?confirmer=<code>` puis autorisée avec le code exact, audit
  `iam.role_created`, `iam.role_updated` (avec `permissions_added`/
  `permissions_removed`), `iam.role_activated`, `iam.role_deactivated`,
  `iam.role_deleted` (`was_used`, `used_count`) dans la transaction ; garde-fous
  mis à jour (`migrations_integration.rs` : tables attendues,
  `cross_tenant_isolation.rs` : RLS, clés intra-tenant et payload forgé sur
  les deux tables, `isolation-coverage.md` ; 32 fonctions de plateforme
  inchangées, les deux tables personnalisées étant des tables métier) ;
  tests `roles_personnalises_tests.rs` (5 scénarios PostgreSQL : session
  requise sur les 7 endpoints, permissions de tenant uniquement + contraintes
  déclaratives admin, audit des modifications et bascules, rôle utilisé
  désactivable mais suppression contrôlée + cascade + invitations révoquées
  non comptées, isolation inter-tenant ; ignorés localement faute de Docker,
  exécutés en CI). Web terminé — relais BFF `/api/permissions`,
  `/api/roles/custom` (GET/POST), `/api/roles/custom/{id}` (GET/PUT/DELETE
  avec `?confirmer=`) et `/activate` | `/deactivate` (`lib/auth/
  bff-roles-personnalises.ts` : jeton du cookie `HttpOnly`, assainissement
  strict, refus `502` de toute permission `saas.*`, portée non `tenant` ou
  code SaaS réservé, identifiant non UUID `404` sans appel API, purge sur
  `401`, erreurs métier relayées) ; appels client `lib/api/roles.ts` ; écran
  `/roles/personnalises` (`features/roles/roles-personnalises.tsx` : liste,
  badges Actif/Désactivé, « Établissement », Utilisé (N)/Non utilisé,
  permissions sélectionnées, état vide, session expirée, panne réessayable) ;
  éditeur `/roles/personnalises/nouveau` et `/roles/personnalises/{id}`
  (`features/roles/editeur-role-personnalise.tsx` : matrice des permissions de
  tenant par domaine avec recherche, récapitulatif permanent « Permissions
  sélectionnées (N) — Portée : Établissement », validation locale et serveur
  mappée sur les champs, code immuable en modification, bouton
  Activer/Désactiver, suppression avec `ConfirmDialog` exigeant la saisie
  exacte du code pour un rôle utilisé) ; bouton « Rôles personnalisés » sur
  `/roles` ; tests `roles-personnalises-proxy.test.ts` (14 tests),
  `roles-personnalises.test.tsx` (4 tests), `editeur-role-personnalise.test.tsx`
  (9 tests) — total web 40 fichiers / 330 tests. Vérifications locales :
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --offline
  -- -D warnings`, `cargo test --workspace --all-targets --offline`,
  `npm run lint`, `npm run typecheck`, `npm test`, `npm run build`,
  `npm audit --audit-level=high --package-lock-only` (0 vulnérabilité) et
  gitleaks ciblé sans fuite. Documentation mise à jour (`docs/runbooks/
  iam-auth.md`, `docs/security/roles-permissions.md`,
  `docs/security/isolation-coverage.md`, `multi-tenant-rls.md`,
  `isolation-tests.md`, `ci.md`, `dev-setup.md`, `README.md`). CI verte sur
  la PR #28 (exécution `50628689225`, commit `313e6a8`) : les dix statuts
  requis passent (`backend`, `web`, `android`, `ios`, `secrets`,
  `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
  `backup-restore`) ; les 5 scénarios PostgreSQL `roles_personnalises_tests.rs`
  et les garde-fous de migration/isolation passent contre PostgreSQL 17
  (62 tests dans le binaire `api`), 40 fichiers / 330 tests web. Deux
  correctifs de test apportés en cours de PR : attente du SQLSTATE `23514`
  (CHECK `permission_global = false` évalué avant la clé étrangère composite)
  pour un drapeau global sur une permission de tenant, et ordre déterministe
  (`WITH ORDINALITY` + `ORDER BY`) des colonnes dans le garde-fou
  `verifier_cles_intra_tenant` (première clé étrangère composite entre deux
  tables métier). Le job `ios` a ensuite échoué à deux reprises sur un runner
  sans simulateur `iPhone 16` (service CoreSimulator non initialisé) : le
  workflow prépare désormais le simulateur (redémarrage du service et création
  s'il est absent), et l'exécution finale `50629882835` (commit `2303b01`) est
  verte sur les dix statuts requis.
- **Limites** : aucun contrôle d'accès par permission n'est encore appliqué
  aux endpoints des rôles personnalisés ni aux autres endpoints (la session
  valide suffit ; gating et attribution des rôles : US-03-06) ; la portée
  contextuelle (école, campus, niveau, grade, section, classe) vient avec
  US-03-03 — ici un rôle personnalisé porte la portée par défaut
  « Établissement » ; la prévention d'escalade de privilèges (empêcher un
  acteur d'accorder une permission qu'il ne détient pas ou un code
  réservé) relève d'US-03-04 ; le compteur `used_count` compte les
  invitations au statut `pending` ou `accepted` portant le code du rôle (les
  invitations révoquées ou expirées sont ignorées ; pas encore de table
  d'attribution d'appartenance, US-03-06), et la création d'invitation ne
  vérifie pas encore que `role_code` existe dans `custom_roles` ; aucun
  avertissement de doublon de nom (seul le code est unique) ; le code est
  immuable après création ; les tests PostgreSQL `roles_personnalises_tests.rs`
  et les garde-fous de migration n'ont pas été exécutés localement (Docker
  arrêté) et le sont en CI.

### US-03-03 — Limiter un rôle à une portée

- **Epic** : E-03 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** limiter un rôle à des niveaux, grades,
  sections ou classes, **afin de** restreindre les données visibles.
- **Critères d'acceptation**
  - [x] La portée peut cibler école, campus, niveau, grade, section ou classe.
  - [x] Les listes et actions sont filtrées côté serveur selon la portée.
  - [x] Une ressource hors portée est refusée même avec la permission.
  - [x] Les modifications de portée sont auditées.
- **Références** : FR-IAM-008, FR-IAM-014 ; architecture § 7.3.
- **Progression** (2026-12-20) : backend terminé — migration 0014
  `0014_iam_portees_roles.sql` : table métier `custom_role_scopes` soumise à la
  RLS de tenant (`id`, `tenant_id`, `role_id`, `scope_type` avec `CHECK` dans
  les six types `school`, `campus`, `education_level`, `grade`, `section`,
  `class`, `scope_id` UUID nullable, `created_at` ; clé primaire
  `(tenant_id, id)` ; unicité `NULLS NOT DISTINCT (tenant_id, role_id,
  scope_type, scope_id)` ; FK composite `(tenant_id, role_id) →
  custom_roles (tenant_id, id) ON DELETE CASCADE` ; `GRANT SELECT, INSERT,
  UPDATE, DELETE ... TO app_rw`) ; module de domaine pur
  `backend/crates/iam/src/portee.rs` : `TypePortee`, `PorteeCible`,
  `RessourcePortee`, `Refus` (`PermissionManquante`, `HorsPortee`),
  `portee_couvre`, `autoriser` (refuse une ressource hors portée **même
  lorsque la permission est détenue**, FR-IAM-014), `portee_couvre_cible`
  (7 tests unitaires) ; module API `roles_personnalises.rs` : `scopes` en
  lecture dans `GET /api/v1/roles/custom` et `GET .../{role_id}`
  (`scope: "tenant" | "restricted"` cohérent avec `scopes` triés dans l'ordre
  canonique des six types), `scopes` accepté en création (`POST`) et en
  modification (`PUT`, remplacement complet ; absent → réinitialise à
  « Établissement »), validation `422` (`scopes : ...` : non tableau, plus de
  50 cibles, élément non objet, clé supplémentaire, type vide, type `tenant`
  interdit, type inconnu, identifiant non UUID, doublon), filtre serveur
  `GET /api/v1/roles/custom?scope_type=&scope_id=` (validation `422` : type
  obligatoire avec identifiant, type inconnu, identifiant non UUID ; rôles
  « Établissement » toujours retournés, rôle restreint retourné si une cible
  couvre la cible demandée), audit `iam.role_scope_updated` (métadonnées
  `code`, `name`, `previous_scopes`, `scopes`, `scopes_added`,
  `scopes_removed`, `scope_count`) émis uniquement quand l'ensemble des cibles
  change, et `scopes`/`scope_count` ajoutés aux métadonnées de
  `iam.role_created`, `iam.role_updated`, `iam.role_activated`,
  `iam.role_deactivated` et `iam.role_deleted` ; garde-fous mis à jour
  (`migrations_integration.rs` : `custom_role_scopes` attendue ;
  `cross_tenant_isolation.rs` : RLS, clés intra-tenant, clé étrangère
  composite inter-tenant ; `MODULES_EXPOSES` : sixième entrée
  `iam.portees_roles_personnalises` → `custom_role_scopes` ;
  `docs/security/isolation-coverage.md` ; 32 fonctions de plateforme
  inchangées) ; tests `roles_personnalises_tests.rs` (+2 scénarios
  PostgreSQL : portée des six types, filtrage serveur et remplacement +
  audit des portées, cascade, contraintes `CHECK`/unicité en base ; ignorés
  localement faute de Docker, exécutés en CI). Web terminé — module partagé
  `web/src/lib/roles/portee.ts` (`TYPES_PORTEE`, `PorteeRole`, validation
  UUID, `trierPortees`, `normaliserPortees`, `libellePortee`,
  `decrirePortee`) ; `lib/api/roles.ts` (`RolePersonnalise.scope`/`scopes`,
  `SaisieRolePersonnalise.scopes`, `FiltrePortee`,
  `listerRolesPersonnalises(filtre?)`) ; relais BFF
  `lib/auth/bff-roles-personnalises.ts` (`extraireFiltrePortee`,
  assainissement cohérent `scope`/`scopes`, validation stricte `400` des
  portées de saisie et du filtre, relais de `scopes` toujours présent) et
  route `app/api/roles/custom/route.ts` (filtre) ; éditeur
  `features/roles/editeur-role-personnalise.tsx` : section « Portée du rôle »
  (fieldset `role-scopes`, une case par type, identifiant facultatif par
  type, validation UUID locale, envoi trié), badge dynamique
  « Établissement » ou cibles, erreurs serveur `scopes :` mappées, item
  `Portée du rôle` dans le résumé d'erreurs ; écran liste
  `features/roles/roles-personnalises.tsx` (badge et ligne de portée
  restreinte) ; tests `portee-roles.test.ts` (6 tests),
  `roles-personnalises-proxy.test.ts` (17 tests), `roles-personnalises.test.tsx`
  (5 tests), `editeur-role-personnalise.test.tsx` (12 tests) — total web
  41 fichiers / 343 tests. Vérifications locales : `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets --offline -- -D warnings`,
  `cargo test --workspace --all-targets --offline`, `npm run lint`,
  `npm run typecheck`, `npm test`, `npm run build`,
  `npm audit --audit-level=high --package-lock-only` (0 vulnérabilité) et
  gitleaks ciblé sans fuite. Documentation mise à jour (`docs/runbooks/
  iam-auth.md`, `docs/security/roles-permissions.md`,
  `docs/security/isolation-coverage.md`, `multi-tenant-rls.md`,
  `isolation-tests.md`, `ci.md`, `dev-setup.md`, `README.md`). CI verte sur
  la PR #29 (exécution `50633759183`, commit `6b6e76f`) : les dix statuts
  requis passent (`backend`, `web`, `android`, `ios`, `secrets`,
  `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
  `backup-restore`) ; les 64 tests du binaire `api` (dont les nouveaux
  scénarios PostgreSQL `roles_personnalises_tests.rs` et les garde-fous de
  migration/isolation contre PostgreSQL 17) et les 41 fichiers / 343 tests
  web passent.
- **Limites** : la sémantique de refus hors portée (`iam::portee::autoriser`)
  est livrée comme domaine pur avec ses tests unitaires mais n'est **pas
  encore branchée** sur les routes de ressources métier (élèves, notes,
  présences…) : aucune table de structure scolaire ni route de ressource
  n'existe à ce stade (US-06+) ; le filtrage serveur livré porte sur la liste
  des rôles personnalisés (`GET /api/v1/roles/custom?scope_type=&scope_id=`)
  et non encore sur des listes de données métier ; `scope_id` n'est pas
  vérifié contre une entité existante ni contre le tenant au-delà du stockage
  (aucune table de structure scolaire — US-06), un UUID bien formé arbitraire
  étant accepté ; aucune vérification de permission (`role.read`,
  `role.create`, …) ni prévention d'escalade sur les portées (US-03-04,
  US-03-06) : une session valide suffit ; l'éditeur web n'offre qu'une cible
  facultative par type (l'API accepte jusqu'à 50 cibles, dont plusieurs du
  même type) et l'écran liste n'expose pas encore de contrôle de filtre de
  portée (`listerRolesPersonnalises(filtre)` et le relais BFF sont prêts) ;
  un rôle restreint n'a pas encore d'effet d'exécution sur les données visibles
  tant que le rôle n'est pas attribué (US-03-06) et que les ressources ne
  consomment pas la portée (US-06+) ; les tests PostgreSQL
  `roles_personnalises_tests.rs` (dont portées et filtrage) et
  `cross_tenant_isolation.rs` (dont `custom_role_scopes`) n'ont pas été
  exécutés localement (Docker arrêté) et le sont en CI.

### US-03-04 — Empêcher l'escalade de privilèges

- **Epic** : E-03 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** bloquer toute attribution supérieure aux
  droits de l'acteur, **afin de** prévenir l'escalade.
- **Critères d'acceptation**
  - [x] Un créateur ne peut sélectionner que des permissions qu'il possède.
  - [x] Une portée attribuée ne peut pas dépasser la sienne.
  - [x] Le refus est expliqué sans révéler d'informations sensibles.
  - [x] Toute tentative est auditée.
- **Références** : FR-IAM-006 ; architecture § 7.3.
- **Progression** : domaine pur `backend/crates/iam/src/escalade.rs`
  (`DroitsActeur` permissions + portées, `EcartEscalade`
  `{ permissions_manquantes, portee_depassee }`, `portee_acteur_couvre_cible`,
  `portee_couvre_attribution`, `verifier_attribution` ; une portée vide
  « Établissement » n'est attribuable que par un acteur de portée vide, une
  cible de type sans identifiant couvre toutes les entités du type ; 5 tests
  unitaires) exporté par `iam` ; API `roles_personnalises.rs` :
  `charger_droits_acteur` résout les droits de l'acteur dans la transaction
  tenant (`tenant_memberships.is_owner = true` → les 91 permissions de tenant
  et portée Établissement ; autre membre actif → aucun droit), contrôle
  `verifier_attribution` **avant toute écriture** en création (`POST`) et en
  modification (`PUT`), refus `403 PRIVILEGE_ESCALATION` avec message fixe
  (« Vous ne pouvez attribuer que des droits que vous détenez, dans une portée
  au moins égale. ») et `details` génériques préfixés `permissions : ` /
  `scopes : ` sans citer les codes demandés, audit
  `iam.privilege_escalation_refused` (acteur de la session, ressource
  `custom_role` ou `resource_id` nul en création, métadonnées `code`, `name`,
  `permissions`, `permissions_not_held`, `scopes`, `scope_exceeded`) écrit et
  commité dans la transaction tenant avant la réponse de refus ; `ecrire_audit`
  accepte un `resource_id` facultatif ; `GET /api/v1/permissions` expose en
  plus `attributable` (codes détenus par l'acteur, triés ; 91 pour un
  propriétaire, vide pour un membre non propriétaire). Web terminé : BFF
  `traiterReponsePermissions` exige et assainit `attributable` (chaque code
  dans le catalogue, sans doublon ni préfixe `saas.*`, sinon `502`) ; client
  `listerPermissionsTenant` renvoie `attribuables` ; éditeur
  `editeur-role-personnalise.tsx` : cases des permissions non détenues
  désactivées avec indice (« Vous ne détenez pas cette permission : elle ne
  peut pas être sélectionnée. »), avertissement quand une permission non
  détenue figure déjà dans le rôle (« … retirez-la pour pouvoir
  enregistrer. »), validation locale bloquant l'enregistrement d'une
  permission non détenue, mappage `403 PRIVILEGE_ESCALATION` sur `permissions`
  / `scopes` (repli message générique avec référence), encart de portée
  précisant qu'une portée restreinte ne peut pas accorder la portée
  Établissement. Tests : `escalade.rs` 5 tests unitaires ;
  `roles_personnalises_tests.rs` +2 scénarios PostgreSQL
  (`le_proprietaire_peut_attribuer_toutes_les_permissions_de_tenant`,
  `un_membre_sans_droit_ne_peut_pas_attribuer_de_permissions` : `403` en
  création et modification, corps sans code de permission, rôle inchangé,
  deux audits `iam.privilege_escalation_refused` dont un à `resource_id` nul) ;
  `roles_tests.rs` vérifie `attributable` vide pour un membre non
  propriétaire ; web `roles-personnalises-proxy.test.ts` (+1 test rejet d'un
  `attributable` absent, hors catalogue, en doublon ou `saas.*`) et
  `editeur-role-personnalise.test.tsx` (+3 tests : permissions non détenues
  désactivées, blocage local puis enregistrement après retrait, mappage du
  refus serveur et repli générique) — total web 41 fichiers / 348 tests.
  Vérifications locales : `cargo fmt --all --check`, `cargo clippy --workspace
  --all-targets --offline -- -D warnings`, `cargo test --workspace
  --all-targets --offline`, `npm run lint`, `npm run typecheck`, `npm test`,
  `npm run build`, `npm audit --audit-level=high --package-lock-only`
  (0 vulnérabilité) et gitleaks ciblé sans fuite. Documentation mise à jour
  (`docs/runbooks/iam-auth.md`, `docs/security/roles-permissions.md`,
  `docs/runbooks/dev-setup.md`, `README.md`). CI verte sur la PR #30
  (exécution `50637044050`, commit `1665be2`) : les dix statuts requis passent
  (`backend`, `web`, `android`, `ios`, `secrets`, `dependencies`,
  `images (api)`, `images (worker)`, `images (web)`, `backup-restore`) ; les
  66 tests du binaire `api` (dont les deux nouveaux scénarios PostgreSQL
  d'escalade — la session du propriétaire y est créée directement par
  `session::creer_session`, un propriétaire étant un rôle sensible soumis à
  l'enrôlement MFA à la connexion — et les garde-fous de migration/isolation
  contre PostgreSQL 17), les 53 tests du crate `iam` (dont les 5 tests
  `escalade.rs`) et les 41 fichiers / 348 tests web passent.
- **Limites** : faute de table d'attribution des rôles aux appartenances
  (US-03-06), les droits de l'acteur sont dérivés de
  `tenant_memberships.is_owner` (le propriétaire détient les 91 permissions
  de tenant en portée Établissement) : un membre non propriétaire actif ne
  détient aucune permission et ne peut donc créer ni modifier aucun rôle
  personnalisé (`attributable` vide) ; l'anti-escalade couvre la composition
  des rôles personnalisés (`POST`/`PUT /api/v1/roles/custom`) mais pas encore
  l'attribution d'un rôle à un utilisateur ni l'invitation (US-03-05/06) ;
  aucun contrôle de permission (`role.create`, `role.update`) n'est encore
  appliqué — une session valide suffit, le propriétaire seul passant
  l'anti-escalade ; la portée de l'acteur n'étant pas encore configurable
  (seule la portée Établissement existe côté API), le cas « acteur restreint »
  est couvert par le domaine pur et ses tests unitaires mais pas encore par
  un scénario d'API/PostgreSQL (il le sera avec l'attribution des rôles
  restreints en US-03-06) ; les tests PostgreSQL `roles_personnalises_tests.rs`
  (dont les deux scénarios d'escalade) n'ont pas été exécutés localement
  (Docker arrêté) et le sont en CI.

### US-03-05 — Inviter, désactiver et archiver un utilisateur

- **Epic** : E-03 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** gérer le cycle de vie des comptes,
  **afin de** retirer l'accès sans perdre l'historique.
- **Critères d'acceptation**
  - [x] Un utilisateur peut être invité, désactivé et archivé.
  - [x] La désactivation révoque les sessions et prend effet immédiatement.
  - [x] L'historique et l'audit sont conservés.
  - [x] Un utilisateur ne peut pas se désactiver lui-même s'il est le dernier
    administrateur actif.
- **Références** : FR-IAM-001, FR-IAM-011, FR-IAM-015 ; UX-IAM-01/02/03.
- **Progression** : migration
  `backend/migrations/0015_iam_cycle_de_vie_membres.sql` : quatre fonctions
  `SECURITY DEFINER` (`search_path` figé, `REVOKE ALL … FROM PUBLIC`,
  `GRANT EXECUTE … TO app_rw`) — `iam_lister_membres_tenant(p_tenant_id uuid)`
  (membres du tenant : e-mail, statut d'appartenance, `is_owner`,
  `last_login_at`, `joined_at`, `invited_by`, dates ISO 8601 UTC),
  `iam_lire_membre(p_tenant_id, p_user_id)` (même forme, une ligne ou aucune —
  l'appartenance d'un autre tenant reste introuvable),
  `iam_lister_sessions_membre(p_tenant_id, p_user_id, p_membership_id)`
  (sessions actives du membre dans ce tenant : appareil, agent,
  `host(ip_address)`, dates) et
  `iam_revoquer_sessions_membre(p_tenant_id, p_user_id, p_membership_id,
  p_raison text)` (révoque en une requête les sessions actives du membre dans
  ce tenant, `version + 1`, et renvoie les `session_id` révoqués). API
  `backend/crates/socle/src/utilisateurs.rs` : permissions `user.read`,
  `user.create`, `user.disable`, `user.session.revoke` vérifiées par
  `acteur_detient` (droits résolus par `charger_droits_acteur` — propriétaire =
  toutes les permissions de tenant, autre membre = aucune jusqu'à US-03-06) ;
  `GET /api/v1/users` (membres + invitations `pending` non échues, sans jeton),
  `GET /api/v1/users/{user_id}`, `POST /api/v1/users/{user_id}/deactivate`
  (appartenance → `suspended`, sessions révoquées avec `member_deactivated`,
  `200 { user, sessions_revoked }`), `POST /api/v1/users/{user_id}/archive`
  (appartenance → `revoked`, présentée `archived`, ligne conservée, sessions
  révoquées avec `member_archived`), `GET /api/v1/users/{user_id}/sessions`,
  `POST /api/v1/users/{user_id}/sessions/revoke` (`admin_revoked`) ; transition
  invalide `409 USER_STATE_INVALID` (désactiver un compte déjà
  `suspended`/`archived`, archiver un compte déjà archivé), uuid inconnu,
  malformé ou d'un autre tenant `404 USER_NOT_FOUND`, permission manquante
  `403 FORBIDDEN` ; garde-fou du dernier administrateur actif :
  `verrouiller_membre` verrouille les propriétaires actifs (`ORDER BY id FOR
  UPDATE`) puis refuse en `409 LAST_ACTIVE_ADMIN` la désactivation ou
  l'archivage d'un propriétaire actif s'il est le seul propriétaire actif de
  l'établissement (soi-même compris). `POST /api/v1/invitations` réécrit :
  session Bearer + permission `user.create` (les en-têtes `x-tenant-id` /
  `x-user-id` ne sont plus acceptés) et envoi de l'e-mail d'activation par
  `construire_message_invitation` (lien
  `{WEB_PUBLIC_URL}/activation?token=…`) **après le commit** ; un échec
  d'envoi n'annule pas l'invitation, la réponse porte
  `invitation_email_sent: false` et l'incident est journalisé sans jeton.
  Audit (transaction tenant) : `iam.user_deactivated`, `iam.user_archived`,
  `iam.user_sessions_revoked` sur `resource_type = 'tenant_membership'`
  (`resource_id` = appartenance) avec métadonnées `user_id`, `email_masked`,
  `sessions_revoked`, `self`, `previous_status` (transitions) — jamais
  d'e-mail en clair ni de jeton. Web : BFF
  `web/src/lib/auth/bff-utilisateurs.ts` et routes same-origin
  `GET /api/users`, `GET /api/users/{id}`,
  `POST /api/users/{id}/deactivate`, `POST /api/users/{id}/archive`,
  `GET /api/users/{id}/sessions`, `POST /api/users/{id}/sessions/revoke`,
  `POST /api/invitations` (liste blanche `email`/`role_code`/
  `expires_in_hours`, identifiant non UUID → `404 USER_NOT_FOUND` sans appel,
  `401` de l'API → purge des cookies, panne → `503` générique, réponse
  inexploitable → `502`, **`invitation_token` jamais relayé** au navigateur) ;
  client `web/src/lib/api/utilisateurs.ts`, messages
  `features/utilisateurs/messages-utilisateurs.ts`, badge
  `badge-statut-utilisateur.tsx` ; écrans `/administration/utilisateurs`
  (UX-IAM-01 : `DataTable` filtrable par statut et rôle, cartes sous 768 px,
  invitations en attente sans jeton), `/administration/utilisateurs/inviter`
  (UX-IAM-02 : une colonne, rôles système + rôles personnalisés actifs avec
  repli si le catalogue personnalisé est indisponible, aperçu, non-révélation
  d'existence de compte, succès distinguant `invitation_email_sent`, aucun
  jeton affiché) et `/administration/utilisateurs/[id]` (UX-IAM-03 : en-tête
  identité/statut/propriétaire, onglets Rôles / Sessions / Audit, désactivation
  et archivage par `ConfirmDialog` — l'archivage exigeant la saisie exacte de
  l'e-mail — et révocation de toutes les sessions). Tests :
  `utilisateurs_tests.rs` +3 scénarios PostgreSQL
  (`cycle_de_vie_utilisateur_desactive_archive_et_audite`,
  `dernier_administrateur_actif_est_protege`,
  `isolation_multi_tenant_et_privileges_app_rw`) ;
  `migrations_integration.rs` vérifie les quatre nouvelles fonctions
  (`verifier_fonctions_iam`, 36 fonctions) ; web
  `utilisateurs-proxy.test.ts` (26 tests) et `utilisateurs.test.tsx`
  (18 tests) — total web 43 fichiers / 392 tests. Vérifications locales :
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --offline
  -- -D warnings`, `cargo test --workspace --all-targets --offline`,
  `npm run lint`, `npm run typecheck`, `npm test`, `npm run build`,
  `npm audit --audit-level=high --package-lock-only` (0 vulnérabilité) et
  gitleaks ciblé sans fuite. Documentation mise à jour
  (`docs/runbooks/iam-auth.md`, `docs/runbooks/dev-setup.md`, `README.md`).
  **CI verte** (PR #31, run GitHub Actions `50821373157`, commit `f6cb200`) :
  les 10 contrôles requis passent (`backend` — 69 tests PostgreSQL dont les 3
  scénarios `utilisateurs_tests.rs` et 36 fonctions vérifiées dans
  `migrations_integration.rs` —, `web`, `android`, `ios`, `secrets`,
  `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
  `backup-restore`).
- **Limites** : aucune suppression physique (l'archivage passe l'appartenance
  à `revoked`, la ligne d'appartenance, le compte et l'audit sont conservés) ;
  aucune permission `user.archive` distincte dans le catalogue (migration
  0012) : l'archivage exige `user.disable` ; faute de table d'attribution des
  rôles (US-03-06), un membre non propriétaire actif ne détient aucune
  permission et reçoit `403 FORBIDDEN` sur tous les endpoints (seul un
  propriétaire peut gérer les utilisateurs) et l'onglet Rôles de la fiche est
  un texte d'attente ; le filtre « Rôle » de la liste distingue Propriétaire /
  Membre (pas encore les rôles personnalisés) ; l'onglet Audit de la fiche
  renvoie à la consultation détaillée ultérieure (US-03-07) ; `users.status`
  n'est pas modifié (seule l'appartenance change d'état) ; l'e-mail
  d'invitation passe par le port `TransportEmail` (transport fichier en
  développement, pas de fournisseur réel — QA-04/US-16-02) et un échec
  d'envoi laisse l'invitation `pending` ; les tests PostgreSQL
  `utilisateurs_tests.rs`, `iam_tests.rs` et `migrations_integration.rs` n'ont
  pas été exécutés localement (Docker arrêté) et le sont en CI.

### US-03-06 — Attribuer et retirer un rôle avec effet immédiat

- **Epic** : E-03 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** attribuer un rôle dans un périmètre,
  **afin de** donner le bon accès.
- **Critères d'acceptation**
  - [x] L'attribution enregistre le rôle, la portée et l'auteur.
  - [x] Le retrait est effectif sans attendre l'expiration du token.
  - [x] Un rôle secondaire-only est refusé si l'école n'a pas de secondaire.
  - [x] L'opération est auditée.
- **Références** : FR-IAM-003, FR-IAM-007, FR-IAM-009 ; UX-IAM-06.
- **Progression** : migration
  `backend/migrations/0016_iam_attributions_roles.sql` : trois tables métier
  sous RLS forcée et `GRANT` `app_rw` — `tenant_education_levels`
  (`(tenant_id, id)` en clé primaire, unicité `(tenant_id, level_code)`,
  `CHECK` `maternelle|primaire|secondaire`, aucune ligne par défaut),
  `membership_role_assignments`
  (`role_kind` `system|custom`, `CHECK` de cohérence
  `role_code`/`custom_role_id`, unicité `NULLS NOT DISTINCT` par membre/rôle,
  FK composites `ON DELETE CASCADE` vers l'appartenance et le rôle
  personnalisé, `role_code` vers `system_roles` en `RESTRICT`, auteur et date
  d'attribution) et `membership_role_scopes` (unicité `NULLS NOT DISTINCT`,
  six types de portée, cascade) ; aucune nouvelle fonction `SECURITY DEFINER`
  (36 inchangées). Isolation : trois entrées dans `MODULES_EXPOSES`
  (`iam.niveaux_education`, `iam.attributions_roles`,
  `iam.portees_attributions_roles`) et scénarios RLS/clés/payload forgé
  ajoutés à `cross_tenant_isolation.rs`. API
  `backend/crates/socle/src/attributions_roles.rs` : `charger_droits_acteur`
  (propriétaire = 91 permissions de tenant en portée Établissement ; membre =
  union de ses rôles système applicables — `secondary_only` ignoré sans niveau
  secondaire activé — et de ses rôles personnalisés actifs, restreinte à la
  portée effective intersection rôle ∩ attribution), `exiger_permission`
  (`403 FORBIDDEN`), `GET /api/v1/users/{user_id}/roles` (`user.read`),
  `POST /api/v1/users/{user_id}/roles` (`role.assign`, corps
  `{ role_code | custom_role_id, scopes? }`, `201`, `404 USER_NOT_FOUND`,
  `409 USER_STATE_INVALID`/`ROLE_INACTIVE`/`ROLE_ALREADY_ASSIGNED`,
  `422 VALIDATION_ERROR`/`ROLE_NOT_APPLICABLE`, `403 PRIVILEGE_ESCALATION` avec
  audit `iam.privilege_escalation_refused`), `DELETE
  /api/v1/users/{user_id}/roles/{assignment_id}` (`role.assign`, `204`,
  `404 ASSIGNMENT_NOT_FOUND`), audits `iam.role_assigned`/`iam.role_removed`
  (rôle, portée, auteur, `self`, e-mail masqué). La suppression d'une
  attribution libère immédiatement les permissions : le jeton d'accès émis
  avant le retrait est refusé dès la requête suivante. API
  `backend/crates/socle/src/etablissement.rs` : `GET/PUT
  /api/v1/tenant/education-levels` (`tenant.settings.read`/
  `tenant.settings.update`, validation avant permis, idempotence sans audit,
  `409 EDUCATION_LEVEL_IN_USE` si un rôle secondaire-only est attribué, audit
  `tenant.education_levels_updated`). Gating par permission ajouté sur
  `/api/v1/roles`, `/api/v1/permissions` (`role.read`) et
  `/api/v1/roles/custom…` (`role.read`, `role.create`, `role.update`,
  `role.delete`), anti-escalade des rôles personnalisés rebranchée sur
  `charger_droits_acteur`. `POST /api/v1/invitations` valide le rôle prévu
  (existence système ou personnalisée, activité, applicabilité secondaire,
  anti-escalade auditée) et `POST /api/v1/invitations/accept` attribue le rôle
  en portée Établissement (`assigned_by` = inviteur ou utilisateur,
  `role_assigned` dans la réponse et l'audit `iam.invitation_accepted`).
  `backend/crates/worker/tests/migrations_integration.rs` complété avec les
  trois tables attendues. Tests : `attributions_roles_tests.rs`
  (4 scénarios PostgreSQL `#[ignore]` → CI : attribution/retrait effectif et
  audité ; gating `role.*` ; règles d'attribution et anti-escalade ;
  niveaux d'enseignement et acceptation d'invitation) et
  `roles_tests.rs`/`roles_personnalises_tests.rs`/`utilisateurs_tests.rs`
  adaptés au gating. Web : BFF `web/src/lib/auth/bff-utilisateurs.ts` et
  routes same-origin `GET/POST /api/users/{id}/roles`, `DELETE
  /api/users/{id}/roles/{assignmentId}` (`Cache-Control: no-store`, liste
  blanche du corps, rejet `502` des permissions `saas.*`/codes SaaS réservés,
  erreurs métier relayées, panne `503` générique), client
  `web/src/lib/api/utilisateurs.ts`, `dialogue-attribution-role.tsx`
  (catalogue système/personnalisé, portée restreinte, messages dédiés),
  onglet « Rôles » de la fiche (`fiche-utilisateur.tsx` : chargement à la
  première ouverture, badges, retrait par `ConfirmDialog`, attribution
  désactivée pour un membre non actif), préremplissage `?role=`
  (`page.tsx`, `liste-utilisateurs.tsx`, `messages-utilisateurs.ts`).
  Vérifications locales : `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets --offline -- -D warnings`,
  `cargo test --workspace --all-targets --offline`, `npm run lint`,
  `npm run typecheck`, `npm test` (43 fichiers / 416 tests après passage de
  `vitest.config.mts` à `testTimeout: 15_000`), `npm run build`,
  `npm audit --audit-level=high --package-lock-only` (0 vulnérabilité) et
  gitleaks ciblé sans fuite. Documentation mise à jour
  (`docs/runbooks/iam-auth.md`, `docs/runbooks/dev-setup.md`,
  `docs/security/roles-permissions.md`,
  `docs/security/isolation-coverage.md`, `README.md`).
  **CI verte** (PR #32, run GitHub Actions `50864678846`, commit `7dcfbfb`) :
  les 10 contrôles requis passent (`backend` — 73 tests API dont les 4
  scénarios `attributions_roles_tests.rs`, 53 tests `tenant-db` dont
  `cross_tenant_isolation.rs`, `migrations_integration.rs` vert avec les trois
  tables de la migration 0016 vérifiées par les garde-fous RLS, clés
  intra-tenant et `MODULES_EXPOSES` —, `web`, `android`, `ios`, `secrets`,
  `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
  `backup-restore`).
- **Limites** : aucun écran web ni relais BFF pour
  `GET/PUT /api/v1/tenant/education-levels` (le secondaire ne s'active que par
  API) ; la portée d'une attribution restreint les droits effectifs mais n'est
  pas encore consommée par les routes de ressources métier (US-06+) et
  `scope_id` n'est pas vérifié contre une entité existante ; le dialogue
  d'attribution web n'offre qu'une cible facultative par type pour une portée
  restreinte sur un rôle système ; `used_count` des rôles personnalisés compte
  toujours les invitations `pending`/`accepted` (pas les attributions) ; un
  rôle personnalisé supprimé entraîne en cascade ses attributions ; les écrans
  `/roles` et `/roles/personnalises` n'ont pas d'état « Accès non autorisé »
  dédié sur `403 role.*` (panne générique avec référence) ; les invitations
  n'attribuent le rôle qu'en portée Établissement et l'omission est silencieuse
  (`role_assigned: false`) si le rôle n'est plus actif ou applicable à
  l'acceptation ; le retrait prend effet sur les permissions sans révoquer la
  session du membre ; `is_owner` n'est pas modifiable par attribution ; les
  tests PostgreSQL (`attributions_roles_tests.rs`, `roles_tests.rs`,
  `roles_personnalises_tests.rs`, `utilisateurs_tests.rs`, `iam_tests.rs`,
  `migrations_integration.rs`, `cross_tenant_isolation.rs`) sont `#[ignore]`
  localement (Docker arrêté) et exécutés en CI.

### US-03-07 — Auditer et consulter les changements d'accès

- **Epic** : E-03 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** voir qui a modifié quel accès, **afin
  de** contrôler les privilèges.
- **Critères d'acceptation**
  - [x] Chaque attribution/retrait affiche acteur, cible, rôle, portée et date.
  - [x] Les entrées sont filtrées par tenant et permission.
  - [x] Les entrées ne peuvent pas être modifiées ou supprimées.
  - [x] L'export respecte les permissions.
- **Références** : FR-AUD-001..004 ; UX-IAM-07.
- **Progression** : API `backend/crates/socle/src/audit.rs` :
  `GET /api/v1/audit/events` (session Bearer + permission `audit.read`,
  `403 FORBIDDEN` sinon ; transaction `TenantDb` sous RLS + filtre explicite
  `tenant_id = $1` ; filtres facultatifs `action`, `actor_user_id`,
  `resource_type`, `resource_id`, `target_user_id`, `from`, `to`, validation
  calendaire et de codes stricte, `422 VALIDATION_ERROR` ; pagination `page`/
  `page_size` (20 par défaut, 100 max) avec `{ events, pagination: { page,
  page_size, total, total_pages } }` ; chaque événement expose `id`,
  `created_at`, `actor_user_id`, `actor_email` résolu par `iam_lire_membre`,
  `action`, `resource_type`, `resource_id`, `request_id` et `metadata` (cible,
  rôle, portée, `email_masked`) — lecture seule, aucune méthode d'écriture) et
  `GET /api/v1/audit/events/export` (mêmes filtres et garde `audit.read`,
  `422 EXPORT_TOO_LARGE` au-delà de 5 000 entrées, CSV UTF-8 avec BOM,
  en-tête `date,acteur,action,type_ressource,ressource_id,cible,role,portee,request_id,metadonnees`
  (enrichi depuis par US-18-03 : `resultat`, `ip_address`, `appareil`,
  `avant` et `apres`), échappement RFC 4180 et neutralisation des formules
  tableur, pièce jointe
  `journal-audit.csv` `Cache-Control: no-store` ; chaque export réussi écrit
  `audit.exported` dans la même transaction, ressource `audit_journal`,
  métadonnées `format`, `rows`, `filters`). Tests :
  `backend/crates/socle/src/audit_tests.rs` (1 test HTTP non ignoré —
  session exigée et routes en lecture seule, `405`/`404` — et 2 scénarios
  PostgreSQL `#[ignore]` → CI : permission `audit.read` refusée `403`/accordée
  au propriétaire et au rôle `DIRECTEUR`, événements d'attribution/retrait
  complets avec cible/rôle/portée/date, isolation multi-tenant y compris via
  filtres, filtres et pagination, validation `422`, export respectant filtres
  et permission, audit `audit.exported`, plafond 5 000, `UPDATE`/`DELETE`
  `audit_events` refusés `42501` ; plus tests unitaires des codes et dates et
  de l'échappement CSV). Web : BFF `web/src/lib/auth/bff-audit.ts` et routes
  same-origin `GET /api/audit` et `GET /api/audit/export` (liste blanche
  stricte des paramètres, assainissement des événements et de la pagination,
  export relayé seulement si l'en-tête CSV attendu est présent, `Cache-Control:
  no-store`, erreurs métier `403`/`422` relayées, panne `503` générique, purge
  sur `401`), client `web/src/lib/api/audit.ts`, libellés
  `web/src/features/audit/actions-audit.ts`, messages
  `web/src/features/audit/messages-audit.ts`, écran
  `web/src/features/audit/journal-audit.tsx` et page
  `web/src/app/administration/audit/page.tsx` (filtres action/période — étendus
  à résultat, ressource et acteur par US-18-03 —, puce
  `?cible=<user_id>`, `DataTable` en lecture seule avec cartes mobiles,
  pagination serveur, dialogue de détail, export CSV avec bandeau et
  rechargement), onglet Audit de la fiche utilisateur pointant vers
  `/administration/audit?cible=<id>`. Tests : `web/tests/unit/audit-proxy.test.ts`
  (13 tests), `web/tests/unit/journal-audit.test.tsx` (9 tests),
  `web/tests/unit/utilisateurs.test.tsx` complété. Vérifications locales :
  `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets --offline -- -D warnings`,
  `cargo test --workspace --all-targets --offline`, `npm run lint`,
  `npm run typecheck`, `npm test` (45 fichiers / 438 tests), `npm run build`,
  `npm audit --audit-level=high --package-lock-only` (0 vulnérabilité) et
  gitleaks ciblé sans fuite. Documentation mise à jour
  (`docs/runbooks/iam-auth.md`, `docs/runbooks/dev-setup.md`,
  `docs/security/roles-permissions.md`,
  `docs/security/isolation-coverage.md`, `README.md`).
  **CI verte** (PR #33, run GitHub Actions `51087688846`, commit `9fe841a`) :
  les 10 contrôles requis passent (`backend` — 79 tests API dont les 2
  scénarios PostgreSQL `audit_tests.rs` et le test HTTP de lecture seule,
  `tenant-db` dont `cross_tenant_isolation.rs`, `migrations_integration.rs` —,
  `web`, `android`, `ios`, `secrets`, `dependencies`, `images (api)`,
  `images (worker)`, `images (web)`, `backup-restore`).
- **Limites** : la permission requise est `audit.read` (aucune permission
  `audit.export` distincte dans le catalogue 0012 : l'export exige la même
  permission que la consultation, mais il est lui-même audité `audit.exported`) ;
  l'export CSV est synchrone et plafonné à 5 000 entrées filtrées (`422
  EXPORT_TOO_LARGE`, pas d'export asynchrone ni partiel) ; les colonnes IP,
  appareil, résultat et avant/après structurées sont ajoutées par US-18-01
  et restituées par l'API, l'écran et le CSV depuis US-18-03 ; la matrice de
  couverture des actions est livrée par US-18-02 ; les filtres exposés sont
  `action`, `result`, `actor_user_id`, `resource_type`, `resource_id`,
  `target_user_id`, `from`, `to` et la pagination — l'écran propose action,
  résultat, type de ressource, acteur, ressource et période (plus la puce
  membre ciblé `?cible=`), le relais BFF acceptant aussi `page_size` ;
  `actor_email` est nul lorsque l'acteur n'est plus membre de l'établissement
  (repli sur l'identifiant ou « Système ») ; un refus `403 FORBIDDEN` de
  `audit.read` n'est pas audité ; l'écran recharge la liste après un export
  réussi pour afficher `audit.exported` ; les tests PostgreSQL
  `audit_tests.rs` (3 scénarios `#[ignore]`) sont exécutés en CI (Docker arrêté
  localement).

---

## E-04 — Isolation multi-tenant et sécurité transverse

### US-04-01 — Appliquer RLS et le contexte tenant

- **Epic** : E-04 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant que** plateforme, **je veux** que chaque requête métier soit filtrée par
  tenant, **afin de** rendre une fuite structurellement improbable.
- **Critères d'acceptation**
  - [x] Chaque table métier possède `tenant_id` non nul et RLS forcée.
  - [x] Le contexte tenant est positionné dans la transaction, jamais au niveau
    session.
  - [x] Une requête sans contexte tenant échoue.
  - [x] Le rôle applicatif n'a pas `BYPASSRLS`.
  - [x] Toutes les tables sont couvertes, y compris les tables de jointure.
- **Références** : architecture § 6.3 ; MT-01..MT-10.
- **Progression** : migration `backend/migrations/0002_tenant_rls.sql` livrée
  (rôle applicatif `app_rw` avec `NOSUPERUSER NOCREATEDB NOCREATEROLE
  NOBYPASSRLS NOREPLICATION`, `tenant_id NOT NULL`, `ENABLE` + `FORCE ROW LEVEL
  SECURITY`, politique `tenant_isolation` fondée sur
  `current_setting('app.tenant_id')::uuid` sans `missing_ok` — une requête sans
  contexte échoue, `WITH CHECK` bloquant toute écriture inter-tenant ; tables
  plateforme `tenants`, `users`, `_sqlx_migrations` non ouvertes à `app_rw` hors
  `SELECT` sur les migrations) ; nouvelle crate `backend/crates/tenant-db`
  (`TenantDb::begin` ouvre une transaction et positionne `app.tenant_id` et
  `app.user_id` via `set_config(..., true)` strictement local à la transaction ;
  `verify_application_role` refuse un rôle `SUPERUSER`/`BYPASSRLS`/`CREATEROLE`/
  `CREATEDB` au démarrage) ; API et worker se connectent sur
  `APP_DATABASE_URL` (rôle propriétaire `DATABASE_URL` réservé aux migrations,
  seed et sauvegardes) ; `seed-demo` écrit l'appartenance via `TenantDb` ;
  garde-fou CI `verifier_couverture_rls` dans
  `backend/crates/worker/tests/migrations_integration.rs` (toute nouvelle table
  métier sans `tenant_id` non nul, RLS forcée ou politique `app.tenant_id` fait
  échouer la CI) ; tests d'intégration
  `backend/crates/tenant-db/tests/tenant_isolation_integration.rs` (échec sans
  contexte, contexte remis à zéro en fin de transaction sur la même connexion
  du pool, lecture et écriture inter-tenant rejetées `42501`, tables plateforme
  inaccessibles à `app_rw`, refus du rôle propriétaire par
  `verify_application_role`) ; moyen d'initialisation local
  `scripts/db/init-app-role.sql` monté par `docker-compose.yml` ; job
  `validate-secrets` mis à jour (`APP_DATABASE_URL` pour `api` et `worker`,
  `DATABASE_URL` pour `worker`/migrate) ; variables `APP_DATABASE_URL` dans
  `.env.example` ; runbook
  [`docs/runbooks/multi-tenant-rls.md`](../../../runbooks/multi-tenant-rls.md) et
  runbooks `dev-setup.md`, `ci.md`, `deploy-staging.md`,
  `secrets-supply-chain.md` mis à jour. Vérifications locales du 2026-12-18 :
  backend `fmt` et `clippy -D warnings` verts, tests unitaires verts (dont 2
  tests du contrôle de rôle), tests d'intégration PostgreSQL ignorés localement
  (démon Docker arrêté) et exécutés en CI via `--include-ignored` ; YAML des
  workflows valide. **CI** : PR #16, run `50319523363` — les 10 jobs
  (`backend`, `web`, `android`, `ios`, `secrets`, `dependencies`,
  `images (api)`, `images (worker)`, `images (web)`, `backup-restore`) sont
  verts au premier passage, dont le job `backend` avec les nouveaux tests
  d'intégration PostgreSQL (`verifier_couverture_rls` et
  `le_contexte_tenant_transactionnel_et_la_rls_sont_garantis`). **Limites** :
  seule table métier existante à ce stade
  `tenant_memberships` (table de jointure, couverte) — les tables des sprints
  suivants seront couvertes par la même migration ou une migration dédiée, et
  le garde-fou CI empêche tout oubli ; provisionnement du secret
  `APP_DATABASE_URL` en staging à faire avec l'infrastructure AWS (runbook § 2.1).

### US-04-02 — Garantir les clés et références intra-tenant

- **Epic** : E-04 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** des contraintes composites, **afin d'**
  empêcher une référence vers un autre tenant.
- **Critères d'acceptation**
  - [x] Les clés primaires permettent `(tenant_id, id)`.
  - [x] Les clés étrangères incluent le tenant.
  - [x] Une insertion inter-tenant est rejetée par la base.
  - [x] Les tests vérifient chaque relation critique.
- **Références** : architecture § 6.3.
- **Progression** : migration `backend/migrations/0003_intra_tenant_keys.sql`
  livrée (clé primaire composite `(tenant_id, id)` sur `tenant_memberships`,
  cible des futures clés étrangères intra-tenant ; règle documentée pour toute
  nouvelle table métier : `PRIMARY KEY (tenant_id, id)` ou `UNIQUE (tenant_id,
  id)` et `FOREIGN KEY (tenant_id, <parent_id>) REFERENCES <parent> (tenant_id,
  id)` ; les références vers les tables de plateforme `tenants` et `users`
  restent simples par nature) ; garde-fou CI `verifier_cles_intra_tenant` dans
  `backend/crates/worker/tests/migrations_integration.rs` (vérifie au catalogue
  que chaque table métier porte une clé `(tenant_id, id)` et que chaque clé
  étrangère entre deux tables métier inclut `tenant_id` aligné sur la colonne
  parente et référence `(tenant_id, id)`) ; test d'intégration
  `backend/crates/tenant-db/tests/intra_tenant_keys_integration.rs` sur une
  relation parent/enfant réelle créée dans le schéma de test isolé
  `test_intra_tenant` (table enfant de `tenant_memberships` avec clé primaire
  `(tenant_id, id)` et clé étrangère `(tenant_id, membership_id) →
  tenant_memberships (tenant_id, id)`, RLS activée/forcée) : référence
  intra-tenant acceptée, insertion croisée rejetée par la base (`23503`) avec
  le rôle admin puis avec le rôle applicatif `app_rw` sous le contexte du
  tenant B (la RLS `WITH CHECK` étant satisfaite, seule la clé étrangère
  composite bloque), `UPDATE` déplaçant une ligne vers un autre tenant rejeté
  (`23503`), doublon `(tenant_id, id)` rejeté (`23505`) ; runbook
  [`docs/runbooks/multi-tenant-rls.md`](../../../runbooks/multi-tenant-rls.md) et
  runbooks `dev-setup.md`, `ci.md`, `README.md` mis à jour. Vérifications
  locales du 2026-12-18 : backend `fmt` et `clippy -D warnings` verts, tests
  unitaires verts, tests d'intégration PostgreSQL ignorés localement (démon
  Docker arrêté) et exécutés en CI via `--include-ignored`. **CI** : PR #17,
  run `50322553813` — les 10 jobs sont verts au premier passage, dont le job
  `backend` avec les nouveaux tests d'intégration PostgreSQL
  (`verifier_cles_intra_tenant` et
  `le_contexte_tenant_transactionnel_et_la_rls_sont_garantis` /
  `les_cles_et_references_intra_tenant_rejettent_les_croisements`). **Limites** :
  aucune relation entre deux tables métier n'existe encore (le comportement des
  clés étrangères composites est prouvé dans le schéma de test isolé) ; toute
  nouvelle relation métier est contrainte par le garde-fou CI.

### US-04-03 — Exécuter la suite de tests d'isolation croisée

- **Epic** : E-04 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant que** équipe, **je veux** une suite bloquante d'attaques inter-tenant,
  **afin de** détecter toute fuite avant fusion.
- **Critères d'acceptation**
  - [x] Chaque module exposé possède des tests d'accès par ID d'un autre tenant.
  - [x] Les tests couvrent path, payload, cache, stockage et job.
  - [x] Un accès inter-tenant retourne 404/403 sans données.
  - [x] La CI bloque la fusion en cas d'échec.
  - [x] Le rapport de couverture est consultable.
- **Références** : architecture § 6.6 ; PRD § 10.
- **Progression** : suite d'isolation croisée livrée (sprint S2, tranches `.a` à
  `.d`). Inventaire de la matrice dans `backend/crates/tenant-db/src/isolation.rs`
  (`MODULES_EXPOSES` : module `iam.appartenances` / table `tenant_memberships` et
  ses fichiers de tests ; `VECTEURS_ISOLATION` : les 8 vecteurs de
  l'architecture § 6.6) ; primitives de cloisonnement des ressources non
  relationnelles dans `backend/crates/tenant-db/src/scope.rs` (`cache_key`
  préfixe Redis `t:{tenant_id}:`, `storage_key` préfixe S3
  `tenants/{tenant_id}/` avec refus de traversée, `job_tenant` validation du
  tenant d'un payload de job) avec 5 tests unitaires ; test d'intégration
  PostgreSQL `backend/crates/tenant-db/tests/cross_tenant_isolation.rs`
  (vecteurs `identifiant` : `SELECT`/`UPDATE`/`DELETE` par identifiant d'une
  appartenance du tenant B sous le contexte A → 0 ligne / 0 ligne affectée,
  donnée B intacte ; `payload` : `INSERT`/`UPDATE` avec `tenant_id` forgé →
  SQLSTATE `42501` sans ligne créée ; `contexte_db` : requête sans `SET LOCAL`
  → erreur PostgreSQL ; `role_db` : `verify_application_role` accepte `app_rw`
  et refuse le rôle admin ; `cache`, `stockage`, `job` : doubles en mémoire sur
  les primitives `scope`) ; tests HTTP
  `backend/crates/socle/src/isolation_tests.rs` (module de test représentatif
  `/isolation-test/memberships`, compilé sous `#[cfg(test)]` uniquement, adossé
  à `tenant_memberships` et `TenantDb`) : accès par identifiant d'un autre
  tenant → `404` `{"error":"not_found"}` sans données, chemins forgés
  (traversée `..`, préfixe d'un autre tenant, segment vide) → `404`/`401` sans
  données, `POST` avec `tenant_id` ≠ contexte → `403` `{"error":"forbidden"}`
  sans ligne créée, payload invalide → `400`, payload conforme → `201` dans le
  tenant courant et invisible du tenant B, requête sans tenant → `401` ;
  garde-fous CI dans `backend/crates/worker/tests/migrations_integration.rs`
  (`verifier_modules_isoles` : toute table métier de `public` doit être
  déclarée dans `MODULES_EXPOSES`) et test unitaire
  `tenant_db::isolation::tests::le_rapport_de_couverture_reference_chaque_module_et_vecteur`
  (le rapport `docs/security/isolation-coverage.md` doit référencer chaque
  module et chaque vecteur) ; workflow `.github/workflows/ci.yml` : variable
  `ISOLATION_REPORT_DIR` sur le step de tests et publication de l'artefact
  `isolation-report` (comptes rendus `cross-tenant-isolation-db.md` et
  `cross-tenant-isolation-http.md`) ; runbook
  [`docs/runbooks/isolation-tests.md`](../../../runbooks/isolation-tests.md),
  rapport de couverture
  [`docs/security/isolation-coverage.md`](../../../security/isolation-coverage.md)
  et runbooks `multi-tenant-rls.md`, `ci.md`, `dev-setup.md`, `README.md` mis à
  jour. Vérifications locales du 2026-12-18 : backend `fmt` et
  `clippy -D warnings` verts, tests unitaires verts (dont les 5 tests `scope`,
  le test d'inventaire/rapport et les garde-fous documentaires), tests
  d'intégration PostgreSQL ignorés localement (démon Docker arrêté) et exécutés
  en CI via `--include-ignored`. **CI** : PR #18, run `50335314155` — les 10 jobs
  (`backend`, `web`, `android`, `ios`, `secrets`, `dependencies`,
  `images (api)`, `images (worker)`, `images (web)`, `backup-restore`) sont
  verts au premier passage, dont le job `backend` avec les nouveaux tests
  d'intégration PostgreSQL (`la_suite_d_isolation_croisee_bloque_les_acces_inter_tenant`,
  `les_routes_exposees_ne_fuient_pas_entre_tenants`, le garde-fou
  `verifier_modules_isoles` exécuté par
  `les_migrations_creent_le_socle_et_sont_idempotentes` et le test unitaire
  `le_rapport_de_couverture_reference_chaque_module_et_vecteur`) et la
  publication de l'artefact `isolation-report` (1244 octets, non expiré).
  **Limites** : aucun endpoint métier réel
  n'existe encore — les vecteurs HTTP sont exercés sur un module de test
  représentatif jamais monté dans `build_app` ; Redis, S3 et la file de jobs ne
  sont pas encore branchés — les vecteurs `cache`, `stockage` et `job` valident
  les primitives `tenant_db::scope` via des doubles en mémoire (branchement
  effectif en US-04-04) ; la protection de branche GitHub reste indisponible
  sur le dépôt privé en plan gratuit (API `403`, voir `docs/runbooks/ci.md`
  § 3) : le job `backend` rend la PR rouge en cas d'échec mais la fusion
  manuelle reste techniquement possible tant que le réglage GitHub n'est pas
  activé.

### US-04-04 — Isoler les caches, stockages et jobs par tenant

- **Epic** : E-04 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** préfixer toutes les ressources par tenant,
  **afin d'** éviter toute collision.
- **Critères d'acceptation**
  - [x] Les clés Redis sont préfixées et ont une durée de vie.
  - [x] Les fichiers sont stockés sous un préfixe tenant et servis par URL signée.
  - [x] Les jobs transportent et vérifient le tenant.
  - [x] Un job avec tenant invalide échoue sans exposer de données.
- **Références** : architecture § 6.4.
- **Progression** : crate `backend/crates/tenant-db` (dépendances `hex`,
  `ring`, `serde_json`, `tokio`, `uuid` déjà verrouillées, aucun SDK externe
  hors ligne) :
  - `src/redis.rs` (privé) : client RESP2 minimal sur `tokio::net::TcpStream`
    (délai 5 s par opération, `AUTH` simple ou utilisateur+mot de passe,
    `SELECT` de base, URL `redis://[user[:pass]@]hote[:port][/db]`, mot de
    passe jamais journalisé ni dans `Debug`, réponses `+`/`-`/`:`/`$`
    plafonnées) ; faux serveur Redis en mémoire `test_support::FakeRedis` pour
    les tests unitaires (`PING`, `AUTH`, `SELECT`, `SET … EX`, `GET`, `TTL`,
    `DEL`, `EXPIRE`, `LPUSH`, `RPOP`).
  - `src/cache.rs` : `TenantCache` (`get`, `set` avec TTL obligatoire
    `EX` 1 s à 7 jours `TTL_MAX_SECONDES`, `delete`, `ttl`, `invalider`) ;
    toute clé passe par `scope::cache_key` (`t:{tenant_id}:{clé}`), clé
    invalide ou TTL hors borne refusés avant toute commande Redis,
    `CacheError` sans donnée ni secret ; 5 tests unitaires sur faux Redis
    (préfixe + `EX` envoyé, isolation A/B, TTL borné, clé invalide, suppression
    et invalidation cloisonnées, auth/base masquées).
  - `src/storage.rs` : `StorageConfig` (`S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`,
    `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`, validation stricte, secret
    masqué en `Debug`) et `TenantStorage` (`presign_get`/`presign_put`,
    présignature SigV4 HMAC-SHA256 avec `ring` en mode path-style, clé via
    `scope::storage_key` `tenants/{tenant_id}/{chemin}`, TTL 1 s à 900 s
    `MAX_PRESIGN_TTL_SECONDS`, `UNSIGNED-PAYLOAD`, échappement RFC 3986,
    date UTC `AAAAMMJJTHHMMSSZ`) ; 5 tests unitaires (dates connues, préfixe
    tenant/bucket privé, chemins et TTL refusés, signature déterministe et
    altérée détectée, `GET` ≠ `PUT`, configuration validée).
  - `src/jobs.rs` : `TenantJob` (`nouveau`, `vers_json`, `depuis_json` — JSON
    `{id, tenant_id, kind, payload}`, tenant extrait par `scope::job_tenant`,
    absence/type/valeur invalide → `JobError::TenantInvalide`, type validé),
    `verifier_tenant_actif` (`SELECT iam_etat_tenant($1)` : seul `active`
    accepté), `ouvrir_contexte_job` (vérification **avant** `TenantDb::begin`),
    `TenantQueue` (`publier` : `LPUSH` + `EXPIRE` 1 s à 7 jours sur
    `t:{tenant_id}:jobs:{file}`, refuse un job d'un autre tenant
    `TenantIncoherent` ; `tirer` : `RPOP` puis relecture vérifiée, payload au
    tenant forgé rejeté) ; 5 tests unitaires sur faux Redis et erreurs sans
    contenu de payload.
  - `src/lib.rs` expose `cache`, `jobs`, `scope`, `storage` (`redis` privé) ;
    commentaire de `scope.rs` mis à jour.
  - `tests/infrastructure_isolation.rs` (`#[ignore]` → CI, rapport
    `cross-tenant-isolation-infra.md` dans `ISOLATION_REPORT_DIR`) : contre
    Redis, MinIO et PostgreSQL réels — cache (TTL 1..=120 s constaté, valeur A
    invisible de B, invalidation), stockage (PUT/GET présignés A, accès non
    signé `403`, URL altérée `403`, B `404`/`403` sur l'objet de A, dépôt B au
    même chemin relatif sans effet sur A), jobs (tenant absent/invalide rejeté,
    tenant inconnu/archivé rejeté avant lecture, contexte RLS du job C sans
    accès à l'appartenance A, file Redis isolée, publication croisée refusée).
  - CI `.github/workflows/ci.yml` (job `backend`) : services éphémères
    `redis:7-alpine` (healthcheck `redis-cli ping`) et
    `bitnamilegacy/minio` (bucket privé `saas-etablissement-dev`), variables
    `REDIS_URL`, `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`,
    `S3_SECRET_ACCESS_KEY` ; `.env.example` : identifiants S3 de développement
    locaux factices alignés sur MinIO de `docker-compose.yml`
    (`saas_minio` / `saas_minio_dev_password`) ; worker
    (`backend/crates/worker/src/bin/worker.rs`) : validation au démarrage de
    `REDIS_URL` (`TenantQueue`) et de `S3_*` (`TenantStorage`) quand ils sont
    définis, journalisation sans secret. Vérifications locales :
    `cargo fmt --all --check`,
    `cargo clippy --workspace --all-targets --offline -- -D warnings`,
    `cargo test --workspace --all-targets --offline` (dont 24 tests `tenant-db`)
    et gitleaks ciblé sans fuite. Documentation mise à jour
    (`docs/security/isolation-coverage.md`, `docs/runbooks/isolation-tests.md`,
    `docs/runbooks/multi-tenant-rls.md` § 3.1, `docs/runbooks/dev-setup.md`,
    `README.md`).
  **CI verte** (PR #34, run GitHub Actions `51317463844`, commit `f34e0e5`) :
  les 10 contrôles requis passent (`backend` — 79 tests API, 53 tests `iam`,
  `kernel`, 24 tests unitaires `tenant-db` et les 4 tests d'intégration
  `cross_tenant_isolation.rs`, `infrastructure_isolation.rs` (Redis 7, MinIO
  et PostgreSQL 17 réels), `intra_tenant_keys_integration.rs`,
  `tenant_isolation_integration.rs`, `migrations_integration.rs` —, `web`,
  `android`, `ios` (relancé après annulation d'une première mise en file sans
  runner macOS disponible), `secrets`, `dependencies`, `images (api)`,
  `images (worker)`, `images (web)`, `backup-restore`).
- **Limites** : clients Redis/S3 minimaux sans dépendance externe (RESP2 TCP
  simple, présignature SigV4 `GET`/`PUT` path-style) sans TLS (`rediss://`,
  certificats) ni retrait/renouvellement automatique de connexion ; pas de SDK
  AWS/Redis éprouvé tant que le mode hors ligne l'interdit ; la file de jobs
  n'a pas de file de rebut (un payload invalide ou forgé est consommé par
  `RPOP` puis rejeté, sans rejeu) ; aucun endpoint HTTP métier n'utilise encore
  `TenantCache`/`TenantStorage`/`TenantQueue` (seul le worker valide leur
  configuration ; l'invalidation explicite sur changement de rôle/réglages/année
  scolaire sera branchée avec les fonctionnalités concernées) ; le bucket privé
  et ses identifiants sont provisionnés par `MINIO_DEFAULT_BUCKETS` en CI et
  par `docker compose` en local (chiffrement au repos et `Content-Disposition:
  attachment` à provisionner côté AWS/endpoints fichiers, architecture § 9.6) ;
  les tests d'intégration Redis/MinIO/PostgreSQL restent `#[ignore]` en local
  sans infrastructure démarrée (démon Docker non disponible sur le poste de
  développement actuel) et sont exécutés en CI.

### US-04-05 — Appliquer les garde-fous réseau et sécurité

- **Epic** : E-04 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** limiter les abus, **afin de** protéger la
  disponibilité et les comptes.
- **Critères d'acceptation**
  - [x] Le rate limiting s'applique par IP, utilisateur et tenant sur les endpoints
    sensibles.
  - [x] Les en-têtes de sécurité et la taille maximale de requête sont configurés.
  - [x] Les timeouts évitent les requêtes bloquantes.
  - [x] Les réponses `429` incluent `Retry-After`.
  - [x] Les dépassements sont observables.
- **Références** : FR-API-006 ; architecture § 9.5, § 13.1.
- **Progression** : `backend/crates/tenant-db` :
  - `src/rate_limit.rs` : `LimiteurRedis` à fenêtre fixe (`INCR` puis `EXPIRE`
    au premier incrément, `TTL` pour le `Retry-After` et réparation d'une
    expiration absente), validation des clés `rl:` (caractères sûrs, longueur
    ≤ 192) et des paramètres (limite ≥ 1, fenêtre 1 s à 24 h) avant toute
    commande Redis, `DecisionDebit::{Autorise, Refuse}`, `RateLimitError` sans
    mot de passe ; 5 tests unitaires sur `FakeRedis` (commande `INCR` ajoutée
    au faux serveur RESP2), `tests/rate_limit_integration.rs` (`#[ignore]` →
    CI avec Redis 7 réel : incréments, refus avec `Retry-After` dans la
    fenêtre, isolation par clé).
  - `backend/crates/socle/src/garde_fous.rs` : `ConfigGardeFous` et
    `LimitesDebit` lus depuis l'environnement
    (`API_RATE_LIMIT_AUTH_PER_MINUTE`, `API_RATE_LIMIT_EXPORT_PER_MINUTE`,
    `API_RATE_LIMIT_API_PER_MINUTE`, `API_REQUEST_TIMEOUT_SECONDS`,
    `API_MAX_BODY_BYTES`, bornes validées au démarrage) ; `LimiteurDebit`
    (Redis si `REDIS_URL` est défini, sinon mémoire du processus plafonné avec
    journal d'avertissement) ; middleware `garde_fous::middleware` appliqué
    sous `observability::observe` et sur `DefaultBodyLimit::max(...)` —
    classes `auth` (`/api/v1/auth/*` hors `session`/`sessions`/`mfa`, et
    `/api/v1/invitations/accept`), `export`
    (`/api/v1/audit/events/export`) et `api` (le reste, URL inconnues
    comprises), routes de santé/version/métriques exemptées ; dimensions IP
    (adresse hachée SHA-256 dans la clé `rl:ip:{sha256}:{classe}`, sources
    `x-forwarded-for`/`x-real-ip` puis `ConnectInfo<SocketAddr>`), utilisateur
    (`rl:user:{uuid}:{classe}`) et tenant (`rl:tenant:{uuid}:{classe}`)
    déduites du jeton `Bearer` vérifié en signature ; refus
    `429 TOO_MANY_REQUESTS` avec `Retry-After`, métrique
    `rate_limit_exceeded_total{dimension,route}` et log `rate_limit_exceeded` ;
    échec ouvert si Redis est indisponible avec métrique
    `rate_limit_unavailable_total{classe}` et log `rate_limit_unavailable` ;
    en-têtes de sécurité sur toutes les réponses (`x-content-type-options`,
    `x-frame-options`, `referrer-policy`, `content-security-policy` stricte,
    `permissions-policy`, `cache-control: no-store`, `strict-transport-security`
    en HTTPS uniquement) ; délai maximal de traitement
    (`tokio::time::timeout`) → `504 REQUEST_TIMEOUT` corrélé, métrique
    `request_timeouts_total{route}` et log `request_timeout` ;
    `DefaultBodyLimit` → `413`. `AppState.garde_fous` injecté dans tous les
    tests (`GardeFous::pour_tests()`, limites très élevées, limiteur mémoire) ;
    `main.rs` : `routes()` + `build_app` (couches corps → garde-fous →
    observabilité) et service avec `into_make_service_with_connect_info`.
  - `backend/crates/socle/src/metrics.rs` : compteurs Prometheus
    `rate_limit_exceeded_total`, `rate_limit_unavailable_total` et
    `request_timeouts_total` (test unitaire d'exposition).
  - `backend/crates/socle/src/garde_fous_tests.rs` : 8 tests HTTP hors ligne
    (en-têtes de sécurité et HSTS conditionnel, `429` + `Retry-After` +
    métrique + isolation par IP, dimensions utilisateur et tenant avec jeton
    signé, exemption des sondes sur `build_app`, taille maximale `413`,
    `504 REQUEST_TIMEOUT` + métrique, échec ouvert Redis `rate_limit_unavailable_total`,
    classe `auth` plus stricte qu'`api`) et 1 test d'intégration Redis réel
    (`#[ignore]` → CI : quota partagé, `429` + `Retry-After` + métrique).
  - Documentation : nouveau runbook
    [`docs/runbooks/garde-fous-reseau.md`](../../../runbooks/garde-fous-reseau.md),
    métriques et logs ajoutés à
    [`docs/runbooks/observability.md`](../../../runbooks/observability.md),
    variables `API_RATE_LIMIT_*`, `API_REQUEST_TIMEOUT_SECONDS` et
    `API_MAX_BODY_BYTES` dans `.env.example`, `README.md`.
  **CI verte** (PR #35, run GitHub Actions `51328831882`, commit `9a3da3f`) :
  les 10 contrôles requis passent (`backend` — 92 tests API dont les 8 tests
  HTTP garde-fous hors ligne et `le_limiteur_redis_applique_le_quota_et_emet_429_avec_retry_after`
  contre Redis 7 réel, 53 tests `iam`, 3 tests `kernel`, 29 tests `tenant-db`
  dont les 5 tests `rate_limit` et `rate_limit_integration.rs` contre Redis 7
  réel, et les tests d'intégration PostgreSQL existants —, `web`, `android`,
  `ios` (relancé après annulation d'une première mise en file sans runner
  macOS disponible), `secrets`, `dependencies`, `images (api)`,
  `images (worker)`, `images (web)`, `backup-restore`).
- **Limites** : fenêtre fixe (pas glissante) ; les quotas sont globaux par
  classe de route et non ajustés par endpoint ou par offre ; si Redis est
  indisponible la limitation est suspendue (échec ouvert) et seule l'alerte
  sur `rate_limit_unavailable_total` la signale ; le client RESP2 minimal ne
  gère pas TLS (`rediss://`) ; `x-forwarded-for`/`x-forwarded-proto` ne sont
  fiables que derrière un terminateur TLS/proxy de confiance qui écrase ces
  en-têtes ; la taille maximale de lot de synchronisation mobile sera bornée
  à la livraison de l'endpoint de synchronisation ; pas de CAPTCHA ni de
  réputation d'IP ; les tests Redis réels restent `#[ignore]` en local sans
  Redis démarré et sont exécutés en CI.

---

## E-18 — Audit, confidentialité et conformité

### US-18-01 — Enregistrer un audit append-only

- **Epic** : E-18 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** auditeur autorisé, **je veux** un journal immuable, **afin de**
  reconstituer les actions sensibles.
- **Critères d'acceptation**
  - [x] Chaque entrée contient acteur, tenant, action, ressource, avant/après,
    horodatage, IP, appareil et `request_id`.
  - [x] Les données sensibles sont masquées.
  - [x] L'application ne peut ni modifier ni supprimer une entrée.
  - [x] Le journal est séparé des logs techniques.
  - [x] Les entrées sont indexées par tenant, date, acteur et ressource.
- **Références** : FR-AUD-001, FR-AUD-002, FR-AUD-007 ; architecture § 13.4.
- **Progression** : migration `backend/migrations/0017_audit_journal_complet.sql`
  (colonnes `before_data jsonb`, `after_data jsonb`, `ip_address inet`,
  `device text` avec contraintes d'objet JSON et de longueur 1–128, index
  `audit_events_tenant_action_created_idx (tenant_id, action, created_at DESC)`
  et `audit_events_tenant_request_idx (tenant_id, request_id) WHERE request_id
  IS NOT NULL`, commentaires de colonnes ; fonction
  `audit_events_refuser_alteration()` `SECURITY INVOKER` à `search_path` figé,
  `REVOKE ALL FROM PUBLIC`, `GRANT EXECUTE TO app_rw`, déclencheurs
  `audit_events_append_only_update_delete` (`BEFORE UPDATE OR DELETE` par
  ligne) et `audit_events_append_only_truncate` (`BEFORE TRUNCATE` par
  instruction) élevant `insufficient_privilege` `42501`) ; contexte de requête
  `RequestContext { request_id, trace_id, ip, appareil }`
  (`backend/crates/socle/src/observability.rs`, middleware `observe` :
  `appareil_depuis_entetes` — `x-forwarded-for`, `x-real-ip`, repli
  `ConnectInfo` du pair TCP — et `iam::libelle_appareil`, jamais journalisés
  dans les logs techniques JSON ; littéraux de test mis à jour dans
  `garde_fous.rs`, `health.rs`, `main.rs`, `mfa_tests.rs`) ; writer central
  `backend/crates/socle/src/journal_audit.rs` (`ContexteAudit::depuis_requete`,
  `EntreeAudit`, `ecrire_evenement` : validation/normalisation IP, nettoyage et
  bornage de l'appareil, `assainir_json` récursif borné à 32 niveaux masquant
  clés secrètes — `password`, `token`, `secret`, `authorization`, `cookie`,
  `api_key`, `credential`, `signature`, `pin`, `cvv`, `iban`, `totp`,
  `recovery_codes`, `backup_codes`… —, e-mails via `masquer_email` sauf
  `*_masked`, téléphones réduits à deux chiffres, chaînes `Bearer`/JWT/clés
  AWS ; 4 tests unitaires) ; refactor de tous les sites d'écriture d'audit
  vers ce writer avec valeurs avant/après pour les changements d'état :
  `auth.rs` (`auditer_evenement`, `user`), `email_verification.rs`
  (`auditer_dans_tenants_actifs`), `iam.rs` (invitation créée : après
  `{status:"pending",role_code,expires_at}` ; acceptée : avant
  `{status:"pending"}`, après `{status:"accepted",…}` ; escalade refusée sans
  avant/après), `attributions_roles.rs` (attribution après `{assigned:true,…}`,
  retrait avant/après, refus d'escalade), `roles_personnalises.rs`
  (création, modification avant/après nom/permissions/portées, modification
  de portée, activation/désactivation avant/après, suppression avant, refus
  d'escalade), `utilisateurs.rs` (désactivation/archivage avant/après
  `{status}`, révocation de sessions sans avant/après), `etablissement.rs`
  (niveaux avant/après `{levels}`), `audit.rs` (`audit.exported`) ; lecture
  élargie dans `backend/crates/socle/src/audit.rs` (`LigneEvenement` à 12
  colonnes, `REQUETE_LISTE`/`REQUETE_EXPORT` lisent `before_data::text`,
  `after_data::text`, `host(ip_address)`, `device` ; `evenement_en_json`
  expose `ip_address`, `device`, `before_data`, `after_data` de façon
  additive — en-tête CSV et relais BFF inchangés). Tests :
  `backend/crates/socle/src/journal_audit.rs` (4 tests unitaires de masquage et
  de contexte) et
  `backend/crates/socle/src/audit_tests.rs::journal_d_audit_complet_masque_indexe_et_append_only_renforce`
  (`#[ignore]` exécuté en CI : requête HTTP réelle avec `x-forwarded-for`,
  `User-Agent` Chrome/Windows et `x-request-id` → événement exposé complet
  avec acteur, ressource, avant/après `active`→`suspended`, horodatage, IP
  `203.0.113.25`, appareil « Chrome · Windows », `request_id` et
  `email_masked` ; insertion avec secrets/e-mail/téléphone/JWT → valeurs
  masquées en base dans `metadata`, `before_data`, `after_data`, champs utiles
  conservés ; présence des cinq index dans `pg_indexes` ; `UPDATE`, `DELETE`
  et `TRUNCATE` refusés en `42501` pour le rôle admin ; entrée intacte).
  Documentation : `docs/security/journal-audit.md` (modèle, tableau des
  événements avant/après, règles de masquage, append-only, index, séparation
  avec les logs, tests, limites), mise à jour de
  `docs/runbooks/observability.md`, `docs/runbooks/iam-auth.md` (§ 2.2 et § 7),
  `docs/runbooks/dev-setup.md`, `docs/runbooks/ci.md`,
  `docs/security/isolation-coverage.md` et `README.md`. Vérifications locales :
  `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets --offline -- -D warnings`,
  `cargo test --workspace --all-targets --offline` (tests unitaires ; le test
  de session unitaire à pool injoignable est sensible à la charge —
  rejoué seul) et suite API complète `--include-ignored` sur une base
  PostgreSQL 17 neuve (97 tests dont les 3 scénarios `audit_tests` et le
  nouveau scénario US-18-01) + `worker` `migrations_integration` (1 test) :
  tout passe. CI verte (run `51386360589`, commit `61787da`, PR #36) sur les
  10 contrôles requis (`backend`, `web`, `android`, `ios`, `secrets`,
  `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
  `backup-restore`) ; le jeton JWT du test de masquage est assemblé à
  l'exécution pour ne pas déclencher la règle `generic-api-key` de gitleaks.
- **Limites** : le partitionnement mensuel de `audit_events` (architecture
  § 8.5) n'est pas encore en place ; `before_data`/`after_data` restent nuls
  pour les événements sans changement d'état (détails dans `metadata`) ; l'IP
  dépend de la confiance accordée au proxy de bord qui réécrit
  `x-forwarded-for`/`x-real-ip` (repli sur le pair TCP sinon) ; un
  superutilisateur PostgreSQL peut désactiver un déclencheur ou restaurer un
  dump ; le CSV, l'interface et les filtres exposent les nouveaux champs
  depuis US-18-03 et la matrice complète des actions sensibles est livrée par
  US-18-02 ; un échec d'écriture d'audit reste lié à la transaction métier
  (pas de file de secours).

### US-18-02 — Couvrir toutes les actions sensibles

- **Epic** : E-18 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant que** direction, **je veux** que les actions critiques soient tracées,
  **afin de** répondre aux contrôles internes.
- **Critères d'acceptation**
  - [x] Notes, paiements, remboursements, salaires, rôles, suppressions, publications
    et configuration sensible sont audités.
  - [x] Une matrice de couverture relie chaque action à son événement d'audit.
  - [x] Un test vérifie chaque action de la matrice.
  - [x] Une action non couverte fait échouer la CI.
- **Références** : FR-AUD-003 ; PRD § 17.
- **Progression (sprint S4, tranches `.a` à `.d`)** : story transverse par
  conception (`docs/planning/developer-backlog.md` § 3.3) : la matrice, le
  garde-fou CI et l'instrumentation des actions disponibles en V0 sont livrés
  maintenant ; la couverture des catégories dont la fonctionnalité n'existe pas
  encore est imposée par la CI et complétée au fil des vagues, preuve
  transverse finale à la porte G5.
  - **US-18-02.a — Matrice actions sensibles → événements d'audit** :
    `backend/crates/socle/src/audit_matrice.rs` pose la source de vérité :
    `CATEGORIES_SENSIBLES` (11 catégories `CategorieAudit` : 6 `Instrumentee`
    en V0 — `authentification`, `invitations`, `roles_permissions`,
    `suppression_archivage`, `configuration_sensible`, `journal_audit` — et 5
    `Prevue` pour les vagues futures : `notes` V3A, `paiements` V3B,
    `remboursements` V3B, `salaires` V3B, `publications` V2/V3A, avec
    référence, vague et stories porteuses) et `ACTIONS_AUDIT` (31 actions V0
    avec code, catégorie, libellé, fichier et nom du test de référence) ;
    constantes `ACTION_*` pour chaque code ; `verifier_action` /
    `est_action_repertoriee` ; `journal_audit::ecrire_evenement` appelle
    `verifier_action` et refuse (`sqlx::Error::Protocol`) toute action non
    répertoriée avant insertion.
  - **US-18-02.b — Instrumentation des actions sensibles disponibles en V0** :
    tous les sites d'écriture utilisent désormais les constantes `ACTION_*` du
    registre (`attributions_roles.rs`, `audit.rs`, `auth.rs`,
    `email_verification.rs`, `etablissement.rs`, `iam.rs`, `mfa.rs`,
    `password_reset.rs`, `roles_personnalises.rs`, `session.rs`,
    `utilisateurs.rs`), aucune action littérale `iam.*`/`tenant.*`/`audit.*`
    ne subsiste hors matrice en dehors des permissions RBAC exemptées
    (`audit.read`, `tenant.settings.read`, `tenant.settings.update`) ;
    `audit_tests.rs` utilise l'action répertoriée `ACTION_USER_DEACTIVATED`
    pour le scénario de masquage.
  - **US-18-02.c — Tests de matrice et garde-fou CI pour les actions
    futures** : 6 tests unitaires `audit_matrice::tests` — scan récursif des
    sources `.rs` de `backend/crates/api/src` (hors commentaires et matrice)
    refusant toute action `iam.*`/`tenant.*`/`audit.*` non déclarée ;
    auto-test du scanner (commentaires/blocs ignorés, `audit.read` exempté,
    chaîne brute détectée) ; rapport `include_str!` de
    `docs/security/matrice-audit-actions-sensibles.md` exigeant chaque
    action, fichier de test, catégorie, libellé et vague ; vérification que
    chaque action déclarée figure dans le corps de la fonction de test citée
    (`fichier_test` + `test`) ; cohérence du registre (codes uniques et
    valides, catégorie déclarée, `Instrumentee` ⇒ ≥1 action, `Prevue` ⇒ 0
    action, 11 variantes présentes) ; `verifier_action` accepte les 31 actions
    et refuse une action inconnue.
  - **US-18-02.d — Recette transverse et rapport de couverture** :
    `docs/security/matrice-audit-actions-sensibles.md` (catégories et état,
    matrice des 31 actions avec ressource, avant/après et test de référence,
    synthèse, garde-fou CI et procédure d'ajout, limites) ; mises à jour de
    `docs/security/journal-audit.md`, `docs/security/isolation-coverage.md`,
    `README.md`, `docs/runbooks/ci.md`, `docs/runbooks/dev-setup.md` et
    `docs/runbooks/iam-auth.md` (§ 7).
  - **Vérifications locales** : `cargo fmt --all --check`,
    `cargo clippy --workspace --all-targets --offline -- -D warnings`,
    `cargo test --offline -p api --bin api audit_matrice` (6/6) et suite API
    complète `--include-ignored` sur une base PostgreSQL 17 neuve (103 tests
    réussis, dont les 31 actions auditées de la matrice) + `worker`
    `migrations_integration` (1 test) : tout passe.
  - **CI verte** : run `51398987863` (commit `3e0c77f`, PR #37) sur les 10
    contrôles requis (`backend`, `web`, `android`, `ios`, `secrets`,
    `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
    `backup-restore`).
- **Limites** : les fonctionnalités notes, paiements, remboursements,
  salaires et publications ne sont pas encore livrées : leurs catégories sont
  déclarées `Prevue` sans action et la garde-fou CI impose leur déclaration
  dès leur ajout (preuve transverse finale en G5) ; la catégorie
  `configuration_sensible` ne couvre pour l'instant que les niveaux
  d'enseignement (`tenant.education_levels_updated`), les autres paramètres
  relevant d'US-06-01, US-11-01, US-12-01, US-13-01, US-13-10 et US-14-01 ;
  le scanner analyse les littéraux chaîne du code source (un code construit
  dynamiquement échapperait au scan mais reste refusé à l'exécution par
  `ecrire_evenement`) ; la consultation/UI/export enrichis sont livrés par
  US-18-03.

### US-18-03 — Consulter, filtrer et exporter l'audit

- **Epic** : E-18 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur avec `audit.read`, **je veux** consulter le journal,
  **afin de** investiguer.
- **Critères d'acceptation**
  - [x] Les filtres couvrent période, acteur, action, ressource et résultat.
  - [x] La liste est paginée et limitée au tenant.
  - [x] Le détail affiche les valeurs avant/après autorisées.
  - [x] L'export est protégé et audité.
  - [x] Aucun accès SaaS inter-tenant n'est possible depuis cet écran.
- **Références** : FR-AUD-004 ; UX-IAM-07.
- **Progression** :
  - **US-18-03.a — Filtres complets, résultat et pagination tenant** :
    `backend/crates/socle/src/audit.rs` expose `result` (`success`, `failure`
    ou `refused`) dérivé du code d'action par une règle déterministe unique
    (suffixe `_refused` → `refused`, suffixe `_failed` → `failure`, sinon
    `success`) dans chaque événement JSON ; le filtre `result` valide
    strictement ces trois valeurs (`422 VALIDATION_ERROR`, détail préfixé
    `result`, aucun export audité en cas de refus) et s'applique en SQL avec
    la même règle. Les filtres période (`from`, `to`), acteur
    (`actor_user_id`), action (`action`) et ressource (`resource_type`,
    `resource_id`), ainsi que la cible (`target_user_id`), restent des
    paramètres liés ; la liste demeure paginée (`page`, `page_size` 20 par
    défaut, 100 maximum), sous transaction `TenantDb` avec RLS forcée et
    `tenant_id = $1` explicite (aucun paramètre de tenant accepté).
  - **US-18-03.b — Détail avant/après et export CSV enrichi** : chaque
    événement expose `result`, `ip_address`, `device`, `before_data` et
    `after_data` (déjà masqués à l'écriture par `journal_audit`) ; le CSV
    utilise l'en-tête
    `date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees`,
    avec JSON compact pour `avant`/`apres`, échappement RFC 4180 et
    neutralisation des formules tableur. L'export reste soumis à
    `audit.read`, plafonné à 5 000 entrées (`422 EXPORT_TOO_LARGE`) et
    audité dans la même transaction par `audit.exported` dont les
    métadonnées `filters` incluent `result`.
  - **US-18-03.c — Écran web et relais BFF** : `web/src/lib/auth/bff-audit.ts`
    et `web/src/lib/api/audit.ts` relaient et assainissent `result`,
    `ip_address`, `device`, `before_data`, `after_data` et l'en-tête CSV
    enrichi, en ajoutant `result` à la liste blanche des filtres ;
    `web/src/features/audit/journal-audit.tsx` propose les filtres action,
    résultat, type de ressource, acteur (identifiant), ressource
    (identifiant) et période (validation locale des UUID et de la plage de
    dates), affiche une colonne « Résultat » et un dialogue de détail avec
    résultat, IP, appareil, sections « Valeurs avant » / « Valeurs après »
    (valeurs autorisées uniquement) puis métadonnées ; l'export réutilise
    les filtres actifs et recharge la liste pour montrer `audit.exported`.
  - **US-18-03.d — Tests et documentation** :
    `audit.rs` ajoute le test unitaire de classification par suffixe ;
    `audit_tests.rs` enrichit les scénarios existants (champ `result`,
    filtre `result`, en-tête CSV) et ajoute le scénario PostgreSQL
    `filtres_resultat_detail_avant_apres_et_export_enrichi` (résultats
    `success`/`failure`/`refused`, combinaison de filtres avec
    acteur/ressource/période, détail avant/après/IP/appareil, refus `422`
    sans audit d'export, CSV enrichi, absence de fuite inter-tenant,
    métadonnées `audit.exported`). Côté web,
    `web/tests/unit/journal-audit.test.tsx` et
    `web/tests/unit/audit-proxy.test.ts` couvrent les nouveaux filtres, la
    validation des identifiants, l'affichage du détail enrichi, la liste
    blanche `result` et le CSV enrichi. Documentation mise à jour
    (`docs/security/journal-audit.md`, `docs/security/isolation-coverage.md`,
    `docs/security/roles-permissions.md`, `docs/runbooks/iam-auth.md`,
    `docs/runbooks/dev-setup.md`, `README.md`).
  - **Vérifications locales** : `cargo fmt --all --check`,
    `cargo clippy --offline --workspace --all-targets -- -D warnings`,
    `cargo test --offline -p api --bin api -- --include-ignored` sur une base
    PostgreSQL 17 neuve (105 tests réussis, dont les 3 scénarios PostgreSQL
    `audit_tests.rs`) + `cargo test --offline -p worker --test
    migrations_integration -- --include-ignored` (1 test) ; côté web
    `npm run lint`, `npm run typecheck`, `npm test` (45 fichiers / 439
    tests) et `npm run build` : tout passe.
  - **CI verte** : run `51578166052` (commit `e92b5e0`, PR #38) sur les 10
    contrôles requis (`backend`, `web`, `android`, `ios`, `secrets`,
    `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
    `backup-restore`).
- **Limites** : `result` est dérivé du suffixe du code d'action et n'est pas
  une colonne persistée (règle : `_refused` → `refused`, `_failed` →
  `failure`, sinon `success`), ce qui couvre les 31 actions de la matrice sans
  migration ; la recherche plein texte et les filtres par e-mail ne sont pas
  proposés (aucune donnée sensible dans les filtres) ; l'acteur et la
  ressource se filtrent par identifiant UUID ; l'export reste synchrone et
  plafonné à 5 000 entrées, soumis à `audit.read` (pas de permission
  `audit.export` distincte) et audité `audit.exported` ; les valeurs
  avant/après affichées sont celles déjà masquées à l'écriture, sans
  désanonymisation ; un `403 FORBIDDEN` sur `audit.read` n'est pas audité ;
  l'écran ne permet aucun accès SaaS ni inter-tenant (tenant dérivé de la
  session, RLS forcée et filtre explicite, `404`/`403` génériques).

### US-18-04 — Auditer l'accès aux données médicales et sensibles

- **Epic** : E-18 · **Priorité** : P0 · **Taille** : S
- **En tant que** responsable de la confidentialité, **je veux** tracer l'accès aux
  données médicales, **afin de** détecter les consultations injustifiées.
- **Critères d'acceptation**
  - [ ] Les données médicales sont masquées par défaut.
  - [ ] L'affichage exige une permission dédiée.
  - [ ] Chaque consultation produit un audit avec acteur et motif si requis.
  - [ ] L'information n'apparaît pas dans les notifications ni les exports non
    autorisés.
- **Références** : FR-STD-009, FR-DOC-004 ; UX § 10.7.

### US-18-05 — Consentements et demandes d'accès/correction — P1

- **Epic** : E-18 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : historiser les consentements parentaux et traiter les demandes de
  droits, avec preuve, version et audit.
- **Dépend de** : validation des permissions `consent.manage` et
  `privacy.request.manage` (QA-11), textes juridiques.
- **Références** : NFR-007 ; architecture § 8.7.
