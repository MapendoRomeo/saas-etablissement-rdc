# Stories — Plateforme SaaS et opérations académiques

> Stories P0 détaillées. Convention et DoD : [`README.md`](README.md).

---

## E-05 — Plateforme SaaS et back-office

### US-05-01 — Provisionner un tenant et son administrateur initial

- **Epic** : E-05 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur de plateforme, **je veux** créer un établissement et
  son premier administrateur, **afin de** rendre le tenant opérationnel.
- **Critères d'acceptation**
  - [x] La création exige le nom, le type d'établissement, le pays et un domaine
    unique.
  - [x] Un administrateur initial reçoit une invitation expirante.
  - [x] Le tenant est créé en état « en configuration ».
  - [x] Aucune donnée métier d'un autre tenant n'est accessible pendant l'opération.
  - [x] La création et l'invitation sont auditées.
- **Dépend de** : E-02 (invitation), E-04 (isolation).
- **Références** : FR-SAAS-001..003, FR-SAAS-011 ; UX-PLAT-01.
- **Progression** :
  - **US-05-01.a — Modèle et provisionnement transactionnel** : migration
    `backend/migrations/0018_plateforme_provisionnement_tenant.sql` — statut
    `configuration` admis sur `tenants`, colonnes `establishment_type`
    (`maternelle`, `primaire`, `secondaire`, `mixte`), `country` (ISO alpha-2
    majuscule) et `domain` (minuscule, unique, format validé), contrainte de
    complétude en état `configuration`, colonne
    `tenant_invitations.is_initial_admin` (`NOT is_initial_admin OR role_code =
    'PROMOTEUR'`) ; deux fonctions `SECURITY DEFINER`
    (`iam_permissions_globales_utilisateur`, `iam_creer_tenant_plateforme`)
    réservées à `app_rw` et retirées de `PUBLIC`, qui vérifient la permission
    globale `saas.tenant.approve` en base et créent le tenant en `configuration`
    dans une même transaction ; l'invitation initiale `PROMOTEUR` (`pending`,
    expiration 1 à 720 h, défaut 72 h) est créée par l'API dans le contexte
    `TenantDb` du seul tenant créé.
  - **US-05-01.b — Endpoint et audit** :
    `POST /api/v1/platform/tenants` (`backend/crates/socle/src/plateforme.rs`)
    exige une session `Bearer` portant `saas.tenant.approve`, normalise le
    domaine et le code, refuse un domaine déjà pris (`409
    DOMAIN_ALREADY_USED`), crée le tenant en état `configuration` et
    l'invitation initiale, puis renvoie `201` avec le tenant, l'invitation
    (`is_initial_admin: true`) et un jeton brut réservé à l'e-mail ; audit
    transactionnel `tenant.provisioned` (`ConfigurationSensible`) et
    `iam.invitation_created` avec `is_initial_admin: true`, e-mail masqué, ni
    jeton ni hachage ; e-mail d'activation envoyé après commit
    (`invitation_email_sent`) ; l'acceptation d'une invitation d'administrateur
    initial autorise un tenant en `configuration` et marque l'appartenance
    `is_owner = true`. Matrice et journal d'audit mis à jour (32 actions).
  - **US-05-01.c — Écran web et relais BFF** : page
    `/plateforme/etablissements/nouveau`
    (`web/src/app/plateforme/etablissements/nouveau/page.tsx`) et formulaire
    `FormulaireProvisionnement` (nom, type, pays, domaine, adresse de
    l'administrateur initial, durée d'expiration) avec validation locale et
    aperçu ; relais same-origin `POST /api/platform/tenants`
    (`web/src/lib/auth/bff-plateforme.ts`) avec liste blanche de la saisie,
    réponse `201` assainie et **jeton brut retiré** (jamais renvoyé au
    navigateur), `Cache-Control: no-store`, purge des cookies sur `401`, erreurs
    métier (`403`, `409`, `422`) relayées et pannes amont génériques ; messages
    français stables.
  - **Tests** : backend — `plateforme_tests::provisionnement_tenant_et_administrateur_initial_audites_et_isoles`
    (création en `configuration`, invitation initiale expirante, refus du
    domaine dupliqué, isolation inter-tenant, audit, e-mail, acceptation avec
    `is_owner`), tests unitaires de normalisation (`plateforme.rs`), garde-fou
    catalogue `verifier_fonctions_iam` (38 fonctions) ; web —
    `tests/unit/plateforme-proxy.test.ts` (8 tests) et
    `tests/unit/plateforme.test.tsx` (6 tests).
  - **Vérifications locales** : `cargo fmt --all --check` et
    `cargo clippy --offline --workspace --all-targets -- -D warnings` verts ;
    `cargo test --offline -p api --bin api -- --include-ignored` (108 tests
    passés) ; `cargo test --offline -p worker --test migrations_integration --
    --include-ignored` vert ; `npm run lint`, `npm run typecheck`, `npm test`
    (47 fichiers / 453 tests) et `npm run build` verts.
  - **CI verte** : run `51595470693` (commit `9b7d637`, PR #39) sur les 10
    contrôles requis (`backend`, `web`, `android`, `ios`, `secrets`,
    `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
    `backup-restore`).
- **Limites** : le statut d'un tenant créé est `configuration` en base et dans
  l'API alors que le libellé FR-SAAS-003 et certains documents de référence
  mentionnent encore `pending_activation` — alignement à faire avec US-05-02 ;
  la session d'un administrateur de plateforme reste une session tenant valide
  portant la permission globale `saas.tenant.approve` (le back-office et les
  sessions de plateforme dédiés relèvent de FR-SAAS-011) ; un domaine déjà
  utilisé renvoie `409 DOMAIN_ALREADY_USED` (pas de normalisation DNS ni
  punycode) ; le jeton d'activation n'est jamais exposé au navigateur et
  l'échec d'envoi d'e-mail laisse le tenant et l'invitation créés
  (`invitation_email_sent: false`) ; aucune annulation ni suppression de
  provisionnement n'est prévue ici (cycle de vie US-05-02) ; pas de limitation
  de débit dédiée supplémentaire au-delà du garde-fou global des routes
  sensibles (US-04-05).

### US-05-02 — Suspendre, réactiver et archiver un tenant

- **Epic** : E-05 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur de plateforme, **je veux** gérer le cycle de vie d'un
  établissement, **afin de** maîtriser l'accès à la plateforme.
- **Critères d'acceptation**
  - [x] La suspension bloque les connexions et les opérations métier des utilisateurs.
  - [x] La réactivation restaure l'accès sans perte de données.
  - [x] L'archivage interdit les écritures et conserve les données selon la politique
    de rétention.
  - [x] Chaque changement d'état est motivé et audité.
  - [x] Les sessions actives sont révoquées lors d'une suspension.
- **Dépend de** : US-05-01 (provisionnement), US-18-01 (audit append-only).
- **Références** : FR-SAAS-004, FR-SAAS-005 ; UX-PLAT-02 (écran réel UX-PLT-04).
- **Progression** :
  - **US-05-02.a — Modèle et transitions transactionnelles** : migration
    `backend/migrations/0019_plateforme_cycle_de_vie_tenant.sql` — fonctions
    `SECURITY DEFINER` réservées à `app_rw` et retirées de `PUBLIC` :
    `iam_lister_tenants_plateforme(uuid)` (liste réservée à `saas.tenant.read`)
    et `iam_transitionner_tenant_plateforme(tenant_id, transition, motif,
    acteur)` qui vérifie en base la permission dédiée (`saas.tenant.approve`
    pour `activate`, `saas.tenant.suspend` pour `suspend`/`reactivate`,
    `saas.tenant.archive` pour `archive`), valide un motif de 5 à 500
    caractères, verrouille le tenant (`FOR UPDATE`), applique la matrice
    `configuration|pending → active`, `active|past_due → suspended`, `suspended
    → active`, `configuration|pending|active|past_due|suspended → archived`
    (état terminal), renseigne `activated_at`/`suspended_at`/`archived_at` et
    révoque dans la même transaction les sessions actives avec
    `revoked_reason = 'tenant_suspended'` ou `'tenant_archived'` en retournant
    leur nombre. Les connexions, le rafraîchissement et les opérations métier
    exigent déjà `tenants.status = 'active'` (`403 TENANT_INACTIVE`, `401
    SESSION_INVALID`).
  - **US-05-02.b — Endpoints et audit** :
    `GET /api/v1/platform/tenants` et
    `POST /api/v1/platform/tenants/{id}/activate|suspend|reactivate|archive`
    (`backend/crates/socle/src/plateforme.rs`) exigent une session `Bearer` et la
    permission globale requise, valident le motif (`422 VALIDATION_ERROR`),
    répondent `404 TENANT_NOT_FOUND`, `403 FORBIDDEN`, `409
    TENANT_STATE_INVALID` ou `200` avec le tenant, le statut précédent et le
    nombre de sessions révoquées ; chaque transition écrit un événement d'audit
    transactionnel (`tenant.activated`, `tenant.suspended`, `tenant.reactivated`,
    `tenant.archived`) avec statut avant/après, motif et sessions révoquées.
    Matrice et journal d'audit mis à jour (36 actions).
  - **US-05-02.c — Écran web et relais BFF** : page
    `/plateforme/etablissements` (`web/src/app/plateforme/etablissements/page.tsx`)
    et composant `ListeEtablissements`
    (`web/src/features/plateforme/liste-etablissements.tsx`) présentant statut,
    domaine, dates et actions disponibles par statut avec motif obligatoire
    (validation locale 5 à 500 caractères), retour succès/erreur français et
    état archivé sans transition ; relais BFF same-origin
    `GET /api/platform/tenants` et
    `POST /api/platform/tenants/{tenantId}/{action}`
    (`web/src/lib/auth/bff-plateforme.ts`) avec identifiant UUID et action en
    liste blanche, saisie `{reason}` assainie, `Cache-Control: no-store`, purge
    des cookies sur `401`, erreurs métier relayées et pannes amont génériques.
  - **Tests** : backend —
    `plateforme_tests::cycle_de_vie_tenant_suspend_reactivation_archivage_audites`
    (permissions de plateforme, activation, sessions actives, suspension avec
    révocation des sessions, blocage connexion/rafraîchissement/opérations
    métier, réactivation sans perte de données ni rétablissement des anciennes
    sessions, archivage terminal, audit motivé et isolation inter-tenant),
    garde-fou catalogue `verifier_fonctions_iam` (40 fonctions) ; web —
    `tests/unit/plateforme-cycle-vie-proxy.test.ts` (7 tests) et
    `tests/unit/plateforme-cycle-vie.test.tsx` (5 tests).
  - **Vérifications locales** : `cargo fmt --all --check` et
    `cargo clippy --offline --workspace --all-targets -- -D warnings` verts ;
    `cargo test --offline -p api --bin api -- --include-ignored` (109 tests
    passés) ; `cargo test --offline -p worker --test migrations_integration --
    --include-ignored` vert ; `npm run lint`, `npm run typecheck`, `npm test`
    (49 fichiers / 465 tests) et `npm run build` verts.
  - **CI verte** : run `51625812365` (commit `9fd8c52`, PR #40) sur les 10
    contrôles requis (`backend`, `web`, `android`, `ios`, `secrets`,
    `dependencies`, `images (api)`, `images (worker)`, `images (web)`,
    `backup-restore`).
- **Limites** : l'archivage est terminal et conserve les données (aucune purge
  physique ni anonymisation dans cette story, à traiter avec la politique de
  rétention dédiée) ; les sessions d'un administrateur de plateforme restent
  des sessions tenant valides portant une permission globale (back-office et
  sessions de plateforme dédiés FR-SAAS-011) ; la révocation des sessions est
  immédiate côté base/API mais un jeton d'accès déjà émis reste rejeté à la
  première requête suivante (pas de liste de révocation en cache) ; aucune
  restauration d'un établissement archivé ni suppression de ses écritures n'est
  proposée ; pas de limitation de débit dédiée supplémentaire au-delà du
  garde-fou global des routes sensibles (US-04-05).

### US-05-03 — Définir les plans et modules souscrits

- **Epic** : E-05 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur de plateforme, **je veux** activer des modules par
  tenant, **afin de** contrôler les fonctionnalités disponibles.
- **Critères d'acceptation**
  - [ ] Un plan regroupe un ensemble de modules.
  - [ ] L'activation d'un module est propre au tenant.
  - [ ] Une fonctionnalité d'un module inactif est refusée côté serveur.
  - [ ] La navigation masque les modules non souscrits.
  - [ ] Les changements de plan sont historisés.
- **Références** : FR-SAAS-006, FR-SBS-001 ; architecture § 4.

### US-05-04 — Gérer les abonnements et leur échéance

- **Epic** : E-05 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur de plateforme, **je veux** suivre les abonnements,
  **afin de** savoir quels tenants sont à jour.
- **Critères d'acceptation**
  - [ ] Un abonnement possède un plan, une date de début, une échéance et un état.
  - [ ] Les états couvrent essai, actif, expiré, suspendu et résilié.
  - [ ] Une échéance proche produit une alerte interne.
  - [ ] L'expiration applique la politique de lecture seule ou de suspension définie.
  - [ ] L'historique des changements est conservé.
- **Références** : FR-SAAS-006, FR-SBS-001, FR-SBS-004 ; UX-PLAT-03.

### US-05-05 — Facturer et encaisser un tenant

- **Epic** : E-05 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur de plateforme, **je veux** émettre et suivre les
  factures d'abonnement, **afin de** sécuriser les revenus.
- **Critères d'acceptation**
  - [ ] Une facture plateforme contient devise d'origine, montant en unités mineures
    et taux de change figé.
  - [ ] L'encaissement est en ligne et jamais saisi comme « hors ligne ».
  - [ ] Une facture payée est immuable ; une correction passe par un avoir.
  - [ ] Les factures sont visibles uniquement par les rôles SaaS autorisés.
  - [ ] Émission, paiement et avoir sont audités.
- **Dépend de** : E-13 (moteur financier et paiement).
- **Références** : FR-SAAS-007, FR-SBS-003, FR-SBS-006, FR-FIN-011, FR-FIN-012.

### US-05-06 — Accorder un accès support tracé

- **Epic** : E-05 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur de plateforme, **je veux** un accès support temporaire
  et approuvé, **afin d'** aider un tenant sans contourner la confidentialité.
- **Critères d'acceptation**
  - [ ] L'accès est limité dans le temps, justifié et rattaché à un ticket.
  - [ ] Le tenant en est informé et peut le refuser selon la politique définie.
  - [ ] L'accès est en lecture seule par défaut.
  - [ ] Chaque consultation est auditée côté tenant.
  - [ ] L'accès expire automatiquement.
- **Références** : FR-SAAS-009, FR-AUD-005 ; architecture § 13.4.

### US-05-07 — Inscriptions en libre-service — P1

- **Epic** : E-05 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : permettre à un établissement de s'inscrire, choisir un plan et être
  provisionné sans intervention manuelle, avec vérification et antifraude.
- **Déjà dans la première version** (FR-SAAS-001 à 003, P0 ; UC-SAS-001 et 002 ; UX-PLT-01
  à 03) : l'école dépose sa demande sans compte (`/inscription-ecole`), la suit par un lien
  reçu par e-mail, et la plateforme l'accepte, la met en attente ou la refuse
  (`/plateforme/demandes`). Preuves : `backend/crates/socle/src/demandes_tests.rs`,
  `web/tests/unit/demandes-inscription.test.tsx`, `web/tests/unit/platform-demandes.test.tsx`.
- **Reste pour cette story** : se passer de l'accord de la plateforme, donc l'offre choisie
  en ligne, la vérification et l'antifraude automatiques.
- **Dépend de** : politiques commerciales, Q27.

### US-05-08 — Tableau de bord de la plateforme — P1

- **Epic** : E-05 · **Priorité** : P1 · **Taille** : M
- **Besoin** : suivre tenants actifs, abonnements, revenus et incidents, sans exposer
  les données pédagogiques.

---

## E-06 — Configuration et structure académique

### US-06-01 — Renseigner l'identité de l'établissement

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** configurer l'identité de mon école,
  **afin de** produire des documents justes.
- **Critères d'acceptation**
  - [ ] Nom, adresse, téléphone, e-mail, logo et signatures sont enregistrables.
  - [ ] Le logo respecte les formats et tailles autorisés.
  - [ ] Les informations apparaissent sur les bulletins et reçus.
  - [ ] Toute modification est auditée.
- **Références** : FR-TNT-001, FR-TNT-010 ; UX-SET-04.

### US-06-02 — Gérer les campus et annexes

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** créer plusieurs campus, **afin de**
  représenter les implantations de l'école.
- **Critères d'acceptation**
  - [ ] Chaque campus possède nom, adresse et statut.
  - [ ] Une classe est rattachée à un campus.
  - [ ] Les portées de rôle peuvent cibler un campus.
  - [ ] Un campus utilisé ne peut pas être supprimé.
- **Références** : FR-TNT-005, FR-ACD-010, FR-IAM-008.

### US-06-03 — Définir les années scolaires et les périodes

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** configurer l'année et ses périodes,
  **afin de** structurer notes, présences et finances.
- **Critères d'acceptation**
  - [ ] Une année possède une date de début, une date de fin et un statut.
  - [ ] Les périodes suivent le modèle RDC (deux semestres, deux périodes chacun).
  - [ ] Les périodes ne se chevauchent pas et restent dans l'année.
  - [ ] Une seule année est active à la fois par tenant.
  - [ ] Le changement d'année ne mélange pas les données historiques.
- **Références** : FR-TNT-003, FR-TNT-004, FR-RCP-011 ; UX-SET-01.

### US-06-04 — Structurer niveaux, cycles et grades

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** définir la structure pédagogique,
  **afin de** classer élèves et cours.
- **Critères d'acceptation**
  - [ ] La hiérarchie niveau → cycle → grade est respectée.
  - [ ] Chaque grade appartient à un seul cycle.
  - [ ] Les niveaux primaire et secondaire sont représentables.
  - [ ] Un grade utilisé ne peut pas être supprimé sans contrôle.
  - [ ] Les identifiants sont uniques dans le tenant.
- **Références** : FR-ACD-001, FR-ACD-002 ; domain model § 6.

### US-06-05 — Créer les sections

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** créer les sections, **afin de** distinguer
  les filières d'un grade.
- **Critères d'acceptation**
  - [ ] Une section est rattachée à un grade.
  - [ ] Le nom est unique pour un grade donné.
  - [ ] Une section inactive n'accepte plus de nouvelles classes.
  - [ ] Les modifications sont auditables.
- **Références** : FR-ACD-003, FR-ACD-004.

### US-06-06 — Créer et gérer les classes

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** créer des classes, **afin de** y inscrire les
  élèves et organiser les cours.
- **Critères d'acceptation**
  - [ ] Une classe possède un nom, un grade, une section, un campus et une année.
  - [ ] Le nom est unique dans l'année et le campus.
  - [ ] Le titulaire et l'effectif sont visibles.
  - [ ] Une classe peut être clôturée sans supprimer son historique.
  - [ ] Les changements sont audités.
- **Références** : FR-ACD-005..009 ; UX-ACD-01.

### US-06-07 — Définir les matières

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** définir les matières, **afin de** les
  proposer dans les classes.
- **Critères d'acceptation**
  - [ ] Une matière possède un code unique, un nom et un statut.
  - [ ] Le code est unique dans le tenant.
  - [ ] Une matière inactive reste lisible dans l'historique.
  - [ ] La suppression est bloquée si des résultats existent.
- **Références** : FR-ACD-011.

### US-06-08 — Définir les offres de matières par grade

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** définir les matières offertes par grade,
  **afin de** préparer les classes et les bulletins.
- **Critères d'acceptation**
  - [ ] Une offre lie une matière à un grade ou une section.
  - [ ] Une offre inactive n'est pas proposée aux nouvelles classes.
  - [ ] Les changements n'affectent pas les bulletins déjà publiés.
  - [ ] Les doublons sont rejetés.
- **Références** : FR-ACD-012, FR-ACD-016, FR-ACD-017 ; domain model `SubjectOffering`.

### US-06-09 — Paramétrer les numérotations

- **Epic** : E-06 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** définir les formats de numérotation,
  **afin de** produire des identifiants cohérents.
- **Critères d'acceptation**
  - [ ] Les matricules élèves, reçus et bulletins suivent un format configurable.
  - [ ] Les numéros restent uniques dans leur périmètre.
  - [ ] Un format utilisé ne peut pas être modifié rétroactivement.
  - [ ] La configuration est auditée.
- **Références** : FR-STD-002, FR-FIN-003.

---

## E-07 — Élèves, familles et inscriptions

### US-07-01 — Créer un élève avec ses tuteurs

- **Epic** : E-07 · **Priorité** : P0 · **Taille** : M
- **En tant que** secrétariat, **je veux** enregistrer un élève et ses responsables,
  **afin de** constituer son dossier.
- **Critères d'acceptation**
  - [ ] Les champs obligatoires sont contrôlés.
  - [ ] Un matricule unique est généré selon le format configuré.
  - [ ] Au moins un tuteur est associé avec un lien de parenté.
  - [ ] Les doublons probables sont signalés avant création.
  - [ ] La création est auditée.
- **Références** : FR-STD-001..003 ; UX-STD-01.

### US-07-02 — Inscrire un élève dans une classe

- **Epic** : E-07 · **Priorité** : P0 · **Taille** : M
- **En tant que** secrétariat, **je veux** inscrire un élève pour une année,
  **afin de** le rattacher à une classe et aux frais applicables.
- **Critères d'acceptation**
  - [ ] Une inscription lie élève, année, classe et date d'inscription.
  - [ ] Une seule inscription active existe par élève et par année.
  - [ ] L'effectif de la classe est contrôlé selon la capacité définie.
  - [ ] Les frais applicables sont proposés à partir de la grille.
  - [ ] L'inscription est auditée.
- **Références** : FR-STD-004, FR-STD-005, FR-FIN-001 ; UX-STD-02.

### US-07-03 — Gérer les tuteurs et leurs coordonnées

- **Epic** : E-07 · **Priorité** : P0 · **Taille** : M
- **En tant que** secrétariat, **je veux** gérer les responsables légaux, **afin de**
  joindre les familles et gérer les autorisations.
- **Critères d'acceptation**
  - [ ] Un tuteur peut être rattaché à plusieurs élèves.
  - [ ] Le tuteur principal est identifiable.
  - [ ] Les coordonnées sont validées (téléphone, e-mail).
  - [ ] L'accès du parent dépend du lien actif et de l'activation du compte.
  - [ ] Les modifications sont auditées.
- **Références** : FR-STD-006, FR-STD-010, FR-STD-011 ; UX-STD-03.

### US-07-04 — Rechercher et consulter le dossier élève

- **Epic** : E-07 · **Priorité** : P0 · **Taille** : M
- **En tant que** membre du personnel autorisé, **je veux** consulter un dossier,
  **afin de** vérifier la situation d'un élève.
- **Critères d'acceptation**
  - [ ] La recherche fonctionne par nom, matricule et classe.
  - [ ] Le dossier agrège identité, inscription, tuteurs, présences et finance selon
    les permissions.
  - [ ] Les données médicales restent masquées sans permission dédiée.
  - [ ] La consultation est bornée au tenant et à la portée de l'acteur.
- **Références** : FR-STD-004, FR-STD-009, FR-STD-012 ; UX-STD-04.

### US-07-05 — Changer de classe, transférer ou clôturer une inscription

- **Epic** : E-07 · **Priorité** : P0 · **Taille** : M
- **En tant que** secrétariat, **je veux** gérer le parcours d'inscription, **afin de**
  refléter les mouvements réels.
- **Critères d'acceptation**
  - [ ] Un changement de classe crée un historique lié à l'ancienne affectation.
  - [ ] Un transfert sortant clôture l'inscription avec date et motif.
  - [ ] L'historique des notes et paiements est conservé.
  - [ ] Les opérations sont auditées.
- **Références** : FR-STD-005, FR-STD-007, FR-STD-008, FR-STD-013.

### US-07-06 — Corriger et archiver un élève sans perte d'historique

- **Epic** : E-07 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** corriger ou archiver un élève, **afin
  de** traiter les erreurs et les départs.
- **Critères d'acceptation**
  - [ ] Une correction conserve la trace avant/après.
  - [ ] L'archivage est interdit si une inscription active existe.
  - [ ] Les données financières et les bulletins sont conservés.
  - [ ] Les accès sont retirés aux utilisateurs liés.
- **Références** : FR-STD-004, FR-STD-013 ; architecture § 8.7.

### US-07-07 — Importer les élèves et tuteurs — P1

- **Epic** : E-07 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : import CSV/XLSX avec modèle, validation ligne à ligne, rapport
  d'erreurs, doublons et création en brouillon avant confirmation.

---

## E-08 — Personnel, contrats et affectations

### US-08-01 — Créer un membre du personnel

- **Epic** : E-08 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** enregistrer un membre du personnel, **afin
  de** le rattacher à l'école et à ses fonctions.
- **Critères d'acceptation**
  - [ ] L'identité, les coordonnées et la fonction sont enregistrées.
  - [ ] Un numéro de personnel unique est attribué.
  - [ ] Le compte utilisateur peut être lié ou créé séparément.
  - [ ] La création est auditée.
- **Références** : FR-HR-001, FR-HR-002, FR-HR-003, FR-TCH-001 ; UX-STF-01.

### US-08-02 — Établir et suivre un contrat

- **Epic** : E-08 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** gérer les contrats, **afin de** connaître la
  situation de chaque membre du personnel.
- **Critères d'acceptation**
  - [ ] Un contrat possède type, date de début, date de fin éventuelle et statut.
  - [ ] Un membre peut avoir plusieurs contrats successifs sans chevauchement.
  - [ ] La fin de contrat retire les affectations actives.
  - [ ] Les données salariales restent réservées aux rôles autorisés.
  - [ ] Les changements sont audités.
- **Références** : FR-HR-004, FR-HR-005, FR-HR-006 ; UX-STF-02.

### US-08-03 — Affecter un titulaire à une classe

- **Epic** : E-08 · **Priorité** : P0 · **Taille** : S
- **En tant que** direction, **je veux** désigner le titulaire, **afin de** clarifier
  la responsabilité pédagogique.
- **Critères d'acceptation**
  - [ ] Une classe a au plus un titulaire principal par année.
  - [ ] Le titulaire affecté doit être un membre actif du tenant.
  - [ ] Le remplacement est historisé.
  - [ ] L'affectation est auditée.
- **Références** : FR-TCH-002 ; domain model `HomeroomAssignment`.

### US-08-04 — Affecter un enseignant à une matière et une classe

- **Epic** : E-08 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** affecter les enseignants, **afin de** leur
  donner les classes et matières qu'ils enseignent.
- **Critères d'acceptation**
  - [ ] Une affectation lie enseignant, classe, matière et année.
  - [ ] Les doublons exacts sont rejetés.
  - [ ] Un enseignant ne voit que ses classes et matières affectées.
  - [ ] L'affectation alimente l'emploi du temps et la saisie des notes.
  - [ ] Les changements sont audités.
- **Références** : FR-TCH-003, FR-TCH-004, FR-TCH-008 ; domain model `TeachingAssignment`.

### US-08-05 — Suspendre ou terminer une collaboration

- **Epic** : E-08 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** gérer la fin d'une collaboration, **afin de**
  retirer les accès et les affectations.
- **Critères d'acceptation**
  - [ ] La suspension bloque les affectations et l'accès sans supprimer l'historique.
  - [ ] La fin de collaboration termine les affectations futures.
  - [ ] Les sessions actives sont révoquées.
  - [ ] L'opération est auditée.
- **Références** : FR-HR-003, FR-TCH-007, FR-IAM-015.

### US-08-06 — Consulter les affectations et la charge d'un enseignant

- **Epic** : E-08 · **Priorité** : P0 · **Taille** : S
- **En tant que** direction, **je veux** voir les classes, matières et heures d'un
  enseignant, **afin de** équilibrer la charge.
- **Critères d'acceptation**
  - [ ] La vue liste les affectations actives et leur volume horaire.
  - [ ] Les conflits d'affectation sont signalés.
  - [ ] L'accès est limité aux permissions et portées.
  - [ ] L'export éventuel est protégé.
- **Références** : FR-TCH-006, FR-TCH-009 ; UX-STF-03.

---

## E-09 — Salles, emploi du temps et substitutions

### US-09-01 — Gérer les salles et leurs disponibilités

- **Epic** : E-09 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** administrateur, **je veux** gérer les salles, **afin d'** éviter les
  doubles réservations.
- **Critères d'acceptation**
  - [ ] Une salle possède nom, campus, capacité et statut.
  - [ ] Une salle indisponible n'est pas proposée pour de nouveaux créneaux.
  - [ ] Les réservations liées à l'emploi du temps sont historisées.
  - [ ] Les modifications sont auditées.
- **Références** : FR-ACD-013, FR-TTB-001 ; UX-TIM-01.

### US-09-02 — Créer l'emploi du temps d'une classe

- **Epic** : E-09 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** planifier les créneaux, **afin de** organiser
  les cours de la semaine.
- **Critères d'acceptation**
  - [ ] Un créneau lie classe, matière, enseignant, salle, jour et heure.
  - [ ] Le créneau appartient à une année et à une période valides.
  - [ ] Les modifications d'un emploi du temps publié sont historisées.
  - [ ] L'emploi du temps est visible par les rôles autorisés.
- **Références** : FR-TTB-001, FR-TTB-002 ; UX-TIM-02.

### US-09-03 — Détecter les conflits et publier l'emploi du temps

- **Epic** : E-09 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** être alerté des conflits, **afin de** publier
  un emploi du temps fiable.
- **Critères d'acceptation**
  - [ ] Les conflits enseignant, classe et salle sont détectés.
  - [ ] Un conflit bloquant empêche la publication.
  - [ ] La publication envoie un événement de notification.
  - [ ] La version publiée est conservée.
- **Références** : FR-TTB-003, FR-TTB-005, FR-TTB-008 ; E-16.

### US-09-04 — Gérer les substitutions — P1

- **Epic** : E-09 · **Priorité** : P1 · **Taille** : M
- **Besoin** : remplacer un enseignant absent, avec validation, notification aux
  classes et historique.
- **Références** : FR-TTB-006.

### US-09-05 — Exporter et imprimer l'emploi du temps — P1

- **Epic** : E-09 · **Priorité** : P1 · **Taille** : S
- **Besoin** : export PDF par classe ou enseignant respectant les permissions et le
  format d'établissement.
- **Références** : FR-TTB-007, FR-RPT-006.

---

## E-10 — Présences

### US-10-01 — Faire l'appel d'une classe

- **Epic** : E-10 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant, **je veux** faire l'appel, **afin de** suivre
  l'assiduité.
- **Critères d'acceptation**
  - [ ] L'appel affiche les élèves de la classe et du créneau.
  - [ ] Les statuts présents, absents, retard et excusé sont disponibles.
  - [ ] L'appel est rattaché à la date, au créneau et à l'enseignant.
  - [ ] Un même appel ne peut pas être créé deux fois pour le même créneau.
  - [ ] Chaque enregistrement est audité.
- **Références** : FR-ATT-001..003, FR-ATT-006 ; UX-ATT-01.

### US-10-02 — Corriger et valider une feuille d'appel

- **Epic** : E-10 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant ou surveillant, **je veux** corriger un appel, **afin de**
  refléter la réalité.
- **Critères d'acceptation**
  - [ ] La correction conserve la valeur précédente et l'auteur.
  - [ ] La validation verrouille la feuille pour les rôles non autorisés.
  - [ ] Une fois la période clôturée, la correction exige une permission dédiée.
  - [ ] Les corrections sont auditées.
- **Références** : FR-ATT-004, FR-ATT-011.

### US-10-03 — Consulter l'historique d'assiduité

- **Epic** : E-10 · **Priorité** : P0 · **Taille** : M
- **En tant que** membre du personnel autorisé, **je veux** consulter l'historique,
  **afin d'** identifier les absences répétées.
- **Critères d'acceptation**
  - [ ] L'historique est filtrable par élève, classe, période et statut.
  - [ ] Les totaux et taux sont calculés côté serveur.
  - [ ] La portée de l'acteur limite les élèves visibles.
  - [ ] Le parent ne voit que ses enfants.
- **Références** : FR-ATT-008, FR-STD-012, FR-RPT-003 ; UX-ATT-02.

### US-10-04 — Justifier et traiter une absence — P1

- **Epic** : E-10 · **Priorité** : P1 · **Taille** : M
- **Besoin** : saisir un justificatif, le valider et recalculer l'assiduité sans
  supprimer la trace d'origine.
- **Références** : FR-ATT-005.

### US-10-05 — Produire les rapports d'assiduité — P1

- **Epic** : E-10 · **Priorité** : P1 · **Taille** : M
- **Besoin** : rapports par classe, période et élève, export protégé et audité.
- **Références** : FR-ATT-008, FR-RPT-003, FR-RPT-006.

---

## E-11 — Évaluations, notes et résultats

### US-11-01 — Configurer les catégories et le barème d'évaluation

- **Epic** : E-11 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** configurer les catégories et leurs poids,
  **afin de** calculer les résultats conformément au règlement.
- **Critères d'acceptation**
  - [ ] Les catégories couvrent TJ, examens et périodes selon RDC-REF-V1.
  - [ ] La somme des poids est vérifiée et doit être cohérente.
  - [ ] Les maxima des évaluations sont configurables.
  - [ ] Un barème utilisé ne peut pas être modifié rétroactivement.
  - [ ] Toute modification est auditée.
- **Références** : FR-EXM-001, FR-NOT-007, FR-TNT-008 ; domain model `AssessmentScheme`.

### US-11-02 — Créer une évaluation

- **Epic** : E-11 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant, **je veux** créer une évaluation, **afin de** saisir les
  notes de mes élèves.
- **Critères d'acceptation**
  - [ ] Une évaluation possède classe, matière, période, type, date et maximum.
  - [ ] L'enseignant ne peut créer que pour ses affectations actives.
  - [ ] Le maximum est cohérent avec le barème.
  - [ ] L'évaluation est identifiable et son statut est visible.
  - [ ] La création est auditée.
- **Références** : FR-EXM-002, FR-TCH-008 ; UX-GRD-01.

### US-11-03 — Saisir et modifier les notes

- **Epic** : E-11 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant qu'** enseignant, **je veux** saisir les notes, **afin de** produire des
  résultats.
- **Critères d'acceptation**
  - [ ] La saisie accepte uniquement les valeurs entre 0 et le maximum.
  - [ ] Les notes peuvent être saisies ou modifiées pendant la fenêtre autorisée.
  - [ ] Un enseignant ne saisit que pour ses classes et matières.
  - [ ] Les modifications après verrouillage passent par une révision.
  - [ ] Chaque saisie et modification est auditée.
- **Références** : FR-NOT-001, FR-NOT-002, FR-NOT-003, FR-NOT-006 ; UX-GRD-02.

### US-11-04 — Verrouiller et réviser les notes

- **Epic** : E-11 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** verrouiller les notes, **afin de** figer les
  résultats avant publication.
- **Critères d'acceptation**
  - [ ] Le verrouillage bloque les modifications directes.
  - [ ] Une révision conserve la valeur précédente, l'auteur, le motif et la date.
  - [ ] Les révisions sont visibles depuis l'historique.
  - [ ] La révision est auditée.
- **Références** : FR-NOT-004, FR-NOT-005 ; domain model `NoteRevision`.

### US-11-05 — Calculer les résultats par matière

- **Epic** : E-11 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** calculer les résultats, **afin de** obtenir
  les totaux et pourcentages justes.
- **Critères d'acceptation**
  - [ ] Les notes manquantes sont traitées selon la règle définie et signalées.
  - [ ] Le calcul applique les poids, maxima et coefficients effectifs.
  - [ ] Aucun arrondi intermédiaire n'est appliqué.
  - [ ] Le calcul est déterministe et rejouable.
  - [ ] Les résultats sont consultables par classe et par élève.
- **Références** : FR-NOT-007, FR-NOT-008, FR-RCP-015, FR-RCP-018 ; domain model § 10.4.

### US-11-06 — Consulter les résultats et statistiques de classe

- **Epic** : E-11 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** enseignant ou direction, **je veux** voir les résultats et
  statistiques, **afin d'** analyser les acquis.
- **Critères d'acceptation**
  - [ ] La vue affiche moyenne, min, max et répartition par matière.
  - [ ] Les statistiques sont calculées sur les résultats verrouillés.
  - [ ] La portée limite les classes visibles.
  - [ ] Aucun résultat d'un autre tenant n'est accessible.
- **Références** : FR-RPT-004, FR-NOT-009 ; UX-GRD-03.

### US-11-07 — Importer des notes — P1

- **Epic** : E-11 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : import contrôlé par classe et évaluation, validation des bornes,
  rapport d'erreurs, confirmation avant écriture et audit.
- **Dépend de** : E-23.
- **Références** : FR-EXM-002, FR-NOT-002.

---

## E-12 — Bulletins RDC-REF-V1

### US-12-01 — Configurer le modèle de bulletin et ses règles

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** administrateur, **je veux** activer le modèle RDC-REF-V1 et ses
  règles, **afin de** produire des bulletins conformes.
- **Critères d'acceptation**
  - [ ] Le modèle `RDC-REF-V1` est disponible et versionné.
  - [ ] Les règles de décision (seuils, libellés) sont configurables sans casser les
    publications existantes.
  - [ ] La configuration exige `reportcard.template.manage`.
  - [ ] Un modèle publié est immuable ; une évolution crée une nouvelle version.
  - [ ] La configuration est auditée.
- **Références** : FR-RCP-004, FR-RCP-010, FR-RCP-019 ; domain model § 10.8.

### US-12-02 — Générer les bulletins d'une période

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : L → à découper
- **En tant que** direction, **je veux** générer les bulletins d'une classe,
  **afin de** préparer la publication.
- **Critères d'acceptation**
  - [ ] La génération exige une période clôturée ou une autorisation explicite.
  - [ ] Les lignes proviennent des `ClassSubject` actifs, optionnels inclus.
  - [ ] Les maxima, coefficients effectifs et totaux sont calculés sans arrondi
    intermédiaire.
  - [ ] Un élève sans note requise est signalé avant génération.
  - [ ] Le document produit est un PDF A4 depuis le snapshot.
- **Références** : FR-RCP-001, FR-RCP-002, FR-RCP-010..012, FR-RCP-014, FR-RCP-016 ; UX-RCP-01.

### US-12-03 — Classer les élèves avec ex aequo alphabétique

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** un classement équitable, **afin de** respecter
  le règlement.
- **Critères d'acceptation**
  - [ ] Les ex aequo sont départagés par nom, prénom puis post-nom (DRC-017).
  - [ ] Le rang et l'effectif classé sont affichés.
  - [ ] Le classement est calculé sur la même base que le pourcentage publié.
  - [ ] Le test de non-régression couvre les ex aequo.
- **Références** : FR-RCP-005, FR-RCP-015, FR-RCP-018.

### US-12-04 — Prévisualiser et contrôler les bulletins

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** prévisualiser avant publication, **afin de**
  corriger les anomalies.
- **Critères d'acceptation**
  - [ ] La prévisualisation affiche toutes les sections RDC-REF-V1.
  - [ ] Les anomalies sont listées (notes manquantes, effectif, signatures).
  - [ ] Les actions de correction renvoient vers la saisie appropriée.
  - [ ] La prévisualisation n'est pas visible par les parents.
- **Références** : FR-RCP-002, FR-RCP-013, FR-RCP-016 ; UX-RCP-02.

### US-12-05 — Publier les bulletins

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** publier les bulletins, **afin de** les rendre
  disponibles aux familles.
- **Critères d'acceptation**
  - [ ] La publication exige une validation explicite et une permission dédiée.
  - [ ] Le snapshot (notes, coefficients, rang, décision, signatures) est figé.
  - [ ] Un bulletin publié ne peut plus être modifié ; toute correction passe par une
    nouvelle version.
  - [ ] La publication émet un événement pour la notification aux familles.
  - [ ] Publication, annulation éventuelle et accès sont audités.
- **Références** : FR-RCP-002, FR-RCP-003, FR-RCP-008, FR-RCP-017 ; UX-RCP-03.

### US-12-06 — Consulter, télécharger et partager un bulletin

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : M
- **En tant que** parent ou élève, **je veux** consulter le bulletin publié, **afin
  de** suivre la scolarité.
- **Critères d'acceptation**
  - [ ] Seuls les bulletins publiés sont visibles.
  - [ ] Le parent n'accède qu'aux enfants dont le lien est actif.
  - [ ] Le téléchargement passe par une URL signée à durée limitée.
  - [ ] Chaque consultation ou téléchargement est audité.
  - [ ] Le rendu respecte le format officiel et la version du modèle.
- **Références** : FR-RCP-006, FR-RCP-007, FR-DOC-005 ; UX-RCP-04.

### US-12-07 — Corriger un bulletin publié par nouvelle version

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** corriger un bulletin sans falsifier
  l'historique, **afin de** préserver la confiance.
- **Critères d'acceptation**
  - [ ] La correction crée une nouvelle version avec motif et auteur.
  - [ ] L'ancienne version reste consultable par les rôles autorisés.
  - [ ] La notification précise qu'une version corrigée est disponible.
  - [ ] Les deux versions sont auditables.
- **Références** : FR-RCP-003, FR-AUD-003 ; domain model § 10.5.

### US-12-08 — Produire la synthèse annuelle pondérée et le rattrapage

- **Epic** : E-12 · **Priorité** : P0 · **Taille** : M
- **En tant que** direction, **je veux** une synthèse annuelle et un bulletin de
  rattrapage, **afin de** clôturer l'année conformément au règlement.
- **Critères d'acceptation**
  - [ ] La synthèse applique la formule pondérée par coefficients effectifs.
  - [ ] Le pourcentage annuel est affiché à un chiffre après la virgule.
  - [ ] Le rattrapage n'apparaît que pour un élève éligible.
  - [ ] La décision est calculée selon les règles configurées et historisées.
  - [ ] La synthèse et le rattrapage sont versionnés et immuables après publication.
- **Références** : FR-RCP-009, FR-RCP-012, FR-RCP-020, FR-RCP-021 ; domain model § 10.7.

### US-12-09 — Faire évoluer le format officiel — P1

- **Epic** : E-12 · **Priorité** : P1 · **Taille** : L → à découper
- **Besoin** : intégrer un nouveau spécimen (`RDC-REF-V2`), avec validation de
  conformité, nouvelle version de modèle et conservation intégrale des bulletins
  publiés en V1.
- **Références** : FR-RCP-019.

---

## E-15 — Documents et fichiers sécurisés

### US-15-01 — Téléverser un document

- **Epic** : E-15 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur autorisé, **je veux** joindre un document, **afin de**
  compléter un dossier.
- **Critères d'acceptation**
  - [ ] Les types et tailles autorisés sont contrôlés.
  - [ ] Le type réel est vérifié et ne se limite pas à l'extension.
  - [ ] Le fichier est stocké sous le préfixe du tenant.
  - [ ] Le document est lié à une entité (élève, personnel, paiement).
  - [ ] Le téléversement est audité.
- **Références** : FR-DOC-001, FR-DOC-002, FR-API-007 ; architecture § 9.7.

### US-15-02 — Analyser et mettre en quarantaine les fichiers

- **Epic** : E-15 · **Priorité** : P0 · **Taille** : M
- **En tant que** plateforme, **je veux** analyser les fichiers, **afin de** bloquer
  les contenus malveillants.
- **Critères d'acceptation**
  - [ ] Chaque fichier est analysé avant d'être téléchargeable.
  - [ ] Un fichier infecté est placé en quarantaine et inaccessible.
  - [ ] L'échec de l'analyse maintient le fichier indisponible.
  - [ ] Les résultats d'analyse sont tracés sans exposer le contenu.
- **Références** : FR-DOC-002 ; architecture § 9.7, § 13.1 ; NFR-006.

### US-15-03 — Consulter les documents autorisés

- **Epic** : E-15 · **Priorité** : P0 · **Taille** : M
- **En tant qu'** utilisateur autorisé, **je veux** consulter les documents liés,
  **afin de** vérifier un dossier.
- **Critères d'acceptation**
  - [ ] La liste est filtrée par tenant, entité et portée.
  - [ ] Un document médical exige une permission dédiée et produit un audit.
  - [ ] Le parent ne voit que les documents de ses enfants.
  - [ ] La suppression est logique et auditée.
- **Références** : FR-DOC-003..006 ; UX-DOC-01.

### US-15-04 — Télécharger via URL signée

- **Epic** : E-15 · **Priorité** : P0 · **Taille** : S
- **En tant qu'** utilisateur autorisé, **je veux** télécharger un document
  efficacement, **afin de** l'exploiter hors ligne.
- **Critères d'acceptation**
  - [ ] Aucun bucket n'est public.
  - [ ] L'URL signée est à durée limitée et liée au tenant.
  - [ ] L'émission de l'URL est auditée.
  - [ ] Un fichier en quarantaine ne peut pas être signé.
- **Références** : FR-DOC-003, FR-API-007 ; architecture § 9.7 ; NFR-006.

---

## Index P1/P2

| ID | Intention | Dépend de |
|---|---|---|
| US-05-07 | Inscription libre-service d'un tenant | Politiques commerciales, Q27 |
| US-05-08 | Tableau de bord SaaS | E-05, E-17 |
| US-07-07 | Import élèves et tuteurs | E-23, E-07 |
| US-09-04 | Substitutions | E-09, E-08 |
| US-09-05 | Export et impression de l'emploi du temps | E-09 |
| US-10-04 | Justificatifs d'absence | E-10 |
| US-10-05 | Rapports d'assiduité | E-10, E-17 |
| US-11-07 | Import de notes | E-23, E-11 |
| US-12-09 | Évolution du format officiel | Spécimen validé |
