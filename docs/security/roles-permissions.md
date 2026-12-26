# Matrice des rôles et permissions (US-03-01, US-03-02, US-03-03, US-03-04, US-03-06, US-03-07, US-05-01, US-05-02)

> Stories : **US-03-01** — Fournir le catalogue de permissions et les rôles
> système ; **US-03-02** — Créer et modifier un rôle personnalisé ;
> **US-03-03** — Limiter un rôle à une portée ; **US-03-04** — Empêcher
> l'escalade de privilèges ; **US-03-06** — Attribuer et retirer un rôle avec
> effet immédiat ; **US-03-07** — Auditer et consulter les changements
> d'accès ; **US-05-01** — Provisionner un tenant et son administrateur initial
> (contrôle global `saas.tenant.approve` ; epic E-03/E-05, sprint S3, profil
> BE/Web) ; **US-05-02** — Suspendre, réactiver et archiver un tenant
> (contrôles globaux `saas.tenant.read`, `saas.tenant.approve`,
> `saas.tenant.suspend` et `saas.tenant.archive`).
> Références : PRD FR-SAAS-001..003, FR-SAAS-011, FR-IAM-003, FR-IAM-004, FR-IAM-005,
> FR-IAM-006, FR-IAM-007, FR-IAM-008, FR-IAM-009, FR-IAM-012, FR-IAM-014,
> PRD § 9.1 (permissions),
> § 9.2 (rôles système),
> § 9.3 (séparation des tâches et portées) ; architecture § 7.3 ; migrations
> `backend/migrations/0012_iam_permissions_roles.sql`,
> `backend/migrations/0013_iam_roles_personnalises.sql`,
> `backend/migrations/0014_iam_portees_roles.sql`,
> `backend/migrations/0016_iam_attributions_roles.sql`,
> `backend/migrations/0018_plateforme_provisionnement_tenant.sql` et
> `backend/migrations/0019_plateforme_cycle_de_vie_tenant.sql` ; runbook
> [`docs/runbooks/iam-auth.md`](../runbooks/iam-auth.md) ; stories
> `docs/planning/stories/01-foundation.md` et
> `docs/planning/stories/02-academic.md`.
> Dernière mise à jour : 2026-12-24.

## 1. Règles et invariants

1. **Nommage** : toute permission est nommée `domaine.action` (ou
   `domaine.sous_domaine.action`), en minuscules, segments
   `[a-z][a-z0-9_]*`, au moins deux segments, 100 caractères au plus
   (`permissions_code_check`, `iam::rbac::est_permission_valide`).
2. **Catalogue unique** : le PRD § 9.1 liste **106 codes uniques** —
   `contract.read` y figure dans deux domaines mais n'est seedé qu'une fois.
   Le catalogue est réparti en **15 permissions globales `saas.*`** (plateforme)
   et **91 permissions de tenant**.
3. **Domaine global réservé** : `is_global = (split_part(code, '.', 1) = 'saas')`
   (`permissions_global_check`) et `domain = split_part(code, '.', 1)`
   (`permissions_domain_check`). Toute permission `saas.*` est globale ; toute
   autre est une permission de tenant.
4. **Séparation totale SaaS / tenant** (FR-IAM-012) — garantie déclarative :
   - deux paires de tables distinctes : `system_roles` /
     `system_role_permissions` (tenant) et `saas_roles` / `saas_role_permissions`
     (plateforme) ;
   - `system_role_permissions` porte la clé étrangère composite
     `(permission_code, permission_global) REFERENCES permissions (code, is_global)`
     **et** `CHECK (permission_global = false)` → un rôle de tenant ne peut
     référencer aucune permission `saas.*` (erreur `23503` ou `23514`) ;
   - `saas_role_permissions` porte la clé étrangère composite symétrique **et**
     `CHECK (permission_global = true)` → un rôle SaaS ne peut référencer aucune
     permission de tenant ;
   - `custom_role_permissions` (rôles personnalisés, migration 0013) porte la
     même clé étrangère composite `(permission_code, permission_global)` **et**
     `CHECK (permission_global = false)` → un rôle personnalisé d'établissement
     ne peut référencer aucune permission `saas.*` (garantie déclarative,
     doublee par le refus `422` de l'API) ;
   - `system_roles` refuse les codes réservés `SUPER_ADMIN` et
     `SUPER_COMPTABLE` (`system_roles_reserved_check`) ; un code `saas.*` est de
     toute façon impossible au format `^[A-Z][A-Z0-9_]{1,63}$` ;
   - `global_role_assignments.role_code` (migration 0011) référence
     `saas_roles (code)` : seuls les rôles SaaS sont attribuables globalement ;
   - la création d'invitation refuse un `role_code` SaaS réservé
     (`422 VALIDATION_ERROR`, `role_code : Ce code de rôle est réservé à la
     plateforme SaaS.`) ;
   - `GET /api/v1/roles` et `GET /api/v1/permissions` n'exposent **jamais** de
     rôle SaaS ni de permission `saas.*` ; le BFF web rejette en `502` toute
     réponse amont qui en contiendrait.
5. **Rôles système non modifiables par un tenant** (FR-IAM-004) : les cinq
   tables du catalogue sont des **tables de plateforme** — `REVOKE ALL … FROM
   PUBLIC` et `REVOKE ALL … FROM app_rw`, aucun privilège `SELECT`/`INSERT`/
   `UPDATE`/`DELETE`. Les seules fonctions `SECURITY DEFINER` exécutables par
   `app_rw` sur le catalogue sont en lecture seule :
   `iam_lister_permissions_tenant()`, `iam_lister_roles_systeme()` et
   `iam_permissions_globales_utilisateur(uuid)` (US-05-01, contrôle de la
   permission globale `saas.tenant.approve`). Le provisionnement de tenant
   (US-05-01, migration 0018) utilise en outre `iam_creer_tenant_plateforme`,
   qui re-vérifie `saas.tenant.approve` en base avant de créer le tenant en
   `configuration`. Le cycle de vie d'un tenant (US-05-02, migration 0019)
   utilise `iam_lister_tenants_plateforme` (`saas.tenant.read`) et
   `iam_transitionner_tenant_plateforme` (`saas.tenant.approve` pour
   l'activation, `saas.tenant.suspend` pour la suspension et la réactivation,
   `saas.tenant.archive` pour l'archivage), qui re-vérifient la permission en
   base. Aucune API d'écriture du catalogue n'existe.
6. **Secondaire uniquement** (FR-IAM-007) : quatre rôles portent
   `secondary_only = true` — `PREFET_ETUDES`, `DIRECTEUR_ETUDES`,
   `DIRECTEUR_DISCIPLINES`, `SURVEILLANT`. Depuis **US-03-06**, le contrôle
   d'applicabilité est appliqué : l'établissement doit avoir activé le niveau
   `secondaire` (`tenant_education_levels`, `GET/PUT
   /api/v1/tenant/education-levels`), sinon l'attribution répond
   `422 ROLE_NOT_APPLICABLE`, la création d'invitation `422 VALIDATION_ERROR`
   et la désactivation du secondaire `409 EDUCATION_LEVEL_IN_USE` tant qu'un
   rôle secondaire-only est attribué ; un rôle secondaire-only est ignoré par
   `charger_droits_acteur` si le secondaire n'est pas activé. `PROMOTEUR` ne se
   donne que dans une école privée (`GET/PUT /api/v1/tenant/ownership`,
   migration 0079) : une école qui n'a rien dit garde ses rôles, et qui le porte
   déjà le garde.
7. **Portée contextuelle** : la matrice ne remplace pas le contrôle
   `autoriser(acteur, permission, ressource)` (architecture § 7.3) qui
   restreindra par exemple `ENSEIGNANT` aux classes/matières affectées, `PARENT`
   à ses enfants et `ELEVE` à ses propres données publiées (PRD § 9.3). La
   sémantique de portée est livrée par **US-03-03** (`iam::portee`, stockage
   `custom_role_scopes`, filtrage serveur des rôles, audit) ; l'attribution des
   rôles avec portée (`membership_role_assignments`/`membership_role_scopes`)
   est livrée par **US-03-06** et restreint les droits effectifs à
   l'intersection de la portée du rôle et de celle de l'attribution ; son
   application aux ressources métier relève des tables de structure scolaire
   (US-06+).
8. **Rôles personnalisés d'établissement** (FR-IAM-005, BR-IAM-02, BR-IAM-03,
   migrations 0013 et 0014) :
   - un rôle personnalisé appartient à **un seul établissement** (tables métier
     `custom_roles`, `custom_role_permissions` et `custom_role_scopes`, RLS
     activée et forcée) ;
   - son **code** est unique par établissement (`^[A-Z][A-Z0-9_]{1,63}$`),
     **réservé** aux 12 codes de rôles système et aux 2 codes SaaS réservés
     (`CHECK` en base + validation API), et **immuable** après création
     (`PUT` refusé si le code change) ;
   - son **nom** (comparaison insensible à la casse) ne peut pas reprendre le
     libellé d'un rôle système ;
   - il combine **uniquement des permissions de tenant** (jamais `saas.*`,
     jamais une permission inconnue du catalogue) ;
   - sa **portée** est soit « Établissement » (`scope: "tenant"`, aucune cible),
     soit **restreinte** (`scope: "restricted"`) à des cibles de type `school`,
     `campus`, `education_level`, `grade`, `section` ou `class`, chacune avec
     un identifiant facultatif (`scope_id` nul = tout le type) — US-03-03, § 5.5 ;
   - un rôle **utilisé** (au moins une invitation `pending` ou `accepted`
     portant son code) peut être **désactivé** mais sa **suppression** exige une
     confirmation explicite (`?confirmer=<CODE>`) après `409 ROLE_IN_USE` ;
   - création, modification, activation, désactivation et suppression sont
     **auditées** (`iam.role_created`, `iam.role_updated`, `iam.role_activated`,
     `iam.role_deactivated`, `iam.role_deleted`, `resource_type = custom_role`),
     ainsi que toute modification de portée (`iam.role_scope_updated`).

## 2. Catalogue des 106 permissions (PRD § 9.1)

### 2.1 Permissions globales SaaS (15)

#### SaaS tenants

| Code | Description |
|---|---|
| `saas.tenant.read` | Consulter les établissements de la plateforme. |
| `saas.tenant.approve` | Approuver la création d’un établissement. |
| `saas.tenant.suspend` | Suspendre un établissement. |
| `saas.tenant.archive` | Archiver un établissement. |

#### SaaS plans/abonnements

| Code | Description |
|---|---|
| `saas.plan.manage` | Gérer les plans d’abonnement. |
| `saas.subscription.read` | Consulter les abonnements des établissements. |
| `saas.subscription.manage` | Gérer les abonnements des établissements. |

#### SaaS finances

| Code | Description |
|---|---|
| `saas.billing.read` | Consulter la facturation de la plateforme. |
| `saas.billing.manage` | Gérer la facturation de la plateforme. |
| `saas.expense.manage` | Gérer les dépenses de la plateforme. |
| `saas.report.export` | Exporter les rapports financiers de la plateforme. |

#### SaaS administration

| Code | Description |
|---|---|
| `saas.admin.manage` | Administrer les comptes de la plateforme. |
| `saas.settings.manage` | Gérer les paramètres de la plateforme. |
| `saas.stats.read` | Consulter les statistiques de la plateforme. |
| `saas.support.access` | Accéder aux données d’un établissement dans le cadre d’un support audité. |

### 2.2 Permissions de tenant (91)

#### École

| Code | Description |
|---|---|
| `tenant.settings.read` | Consulter les paramètres de l’établissement. |
| `tenant.settings.update` | Modifier les paramètres de l’établissement. |
| `tenant.subscription.read` | Consulter l’abonnement de l’établissement. |

#### Structure

| Code | Description |
|---|---|
| `academic.year.manage` | Gérer les années scolaires. |
| `academic.structure.manage` | Gérer la structure pédagogique (niveaux, sections, options). |
| `academic.class.read` | Consulter les classes. |
| `academic.class.manage` | Créer et modifier les classes. |
| `academic.subject.manage` | Gérer les matières. |
| `academic.timetable_slot.manage` | Gérer les créneaux horaires. |

#### Utilisateurs

| Code | Description |
|---|---|
| `user.read` | Consulter les comptes utilisateurs de l’établissement. |
| `user.create` | Inviter ou créer un utilisateur. |
| `user.update` | Modifier un utilisateur. |
| `user.disable` | Désactiver un utilisateur. |
| `user.session.revoke` | Révoquer les sessions d’un utilisateur. |

#### Rôles

| Code | Description |
|---|---|
| `role.read` | Consulter les rôles et permissions. |
| `role.create` | Créer un rôle personnalisé. |
| `role.update` | Modifier un rôle personnalisé. |
| `role.assign` | Attribuer ou retirer un rôle. |
| `role.delete` | Supprimer un rôle personnalisé. |

#### Employés

| Code | Description |
|---|---|
| `employee.read` | Consulter les employés. |
| `employee.create` | Créer un employé. |
| `employee.update` | Modifier un employé. |
| `employee.archive` | Archiver un employé. |

#### Contrats

| Code | Description |
|---|---|
| `contract.read` | Consulter les contrats. |
| `contract.create` | Créer un contrat. |
| `contract.update` | Modifier un contrat. |

#### Élèves

| Code | Description |
|---|---|
| `student.read` | Consulter les élèves. |
| `student.create` | Créer un élève. |
| `student.update` | Modifier un élève. |
| `student.archive` | Archiver un élève. |
| `student.restore` | Restaurer un élève archivé. |
| `student.medical.read` | Consulter le dossier médical d’un élève. |

#### Inscriptions

| Code | Description |
|---|---|
| `enrollment.read` | Consulter les inscriptions. |
| `enrollment.create` | Créer une inscription. |
| `enrollment.update` | Modifier une inscription. |
| `enrollment.transfer` | Transférer une inscription. |

#### Parents

| Code | Description |
|---|---|
| `parent.read` | Consulter les parents et tuteurs. |
| `parent.link.manage` | Lier ou délier un parent à un élève. |

#### Enseignants

| Code | Description |
|---|---|
| `teacher.read` | Consulter les enseignants. |
| `teacher.manage` | Gérer les enseignants. |
| `assignment.manage` | Gérer les affectations aux classes et matières. |

#### Présences

| Code | Description |
|---|---|
| `attendance.read` | Consulter les présences. |
| `attendance.create` | Saisir les présences. |
| `attendance.update` | Modifier les présences. |
| `attendance.justify` | Justifier une absence. |

#### Examens

| Code | Description |
|---|---|
| `exam.read` | Consulter les examens. |
| `exam.create` | Créer un examen. |
| `exam.update` | Modifier un examen. |
| `exam.publish` | Publier les résultats d’examen. |

#### Notes

| Code | Description |
|---|---|
| `grade.read` | Consulter les notes. |
| `grade.create` | Saisir des notes. |
| `grade.update` | Modifier des notes. |
| `grade.publish` | Publier les notes. |

#### Bulletins

| Code | Description |
|---|---|
| `reportcard.read` | Consulter les bulletins. |
| `reportcard.generate` | Générer les bulletins. |
| `reportcard.publish` | Publier les bulletins. |
| `reportcard.template.manage` | Gérer les modèles de bulletin. |

#### Emploi du temps

| Code | Description |
|---|---|
| `timetable.read` | Consulter l’emploi du temps. |
| `timetable.manage` | Élaborer l’emploi du temps. |
| `timetable.publish` | Publier l’emploi du temps. |

#### Finances

| Code | Description |
|---|---|
| `fee.read` | Consulter la grille des frais. |
| `fee.manage` | Gérer la grille des frais. |
| `invoice.read` | Consulter les factures. |
| `invoice.create` | Créer une facture. |
| `invoice.update` | Modifier une facture. |
| `invoice.void` | Annuler une facture. |
| `payment.read` | Consulter les paiements. |
| `payment.create` | Enregistrer un paiement. |
| `payment.update` | Modifier un paiement. |
| `payment.refund` | Rembourser un paiement. |
| `expense.read` | Consulter les dépenses. |
| `expense.manage` | Gérer les dépenses. |
| `exchange_rate.manage` | Saisir et valider le taux de change. |

#### Paie

| Code | Description |
|---|---|
| `payroll.read` | Consulter les paies. |
| `payroll.create` | Créer une paie. |
| `payroll.approve` | Approuver une paie. |
| `payroll.pay` | Payer une paie. |
| `salary.read` | Consulter les salaires. |
| `salary.manage` | Gérer les salaires. |

#### Bibliothèque

| Code | Description |
|---|---|
| `library.read` | Consulter le catalogue de la bibliothèque. |
| `library.manage` | Gérer le catalogue et les ouvrages. |
| `loan.create` | Enregistrer un prêt. |
| `loan.return` | Enregistrer un retour de prêt. |

#### Notifications

| Code | Description |
|---|---|
| `notification.send` | Envoyer une notification. |
| `notification.template.manage` | Gérer les modèles de notification. |

#### Documents

| Code | Description |
|---|---|
| `document.read` | Consulter les documents. |
| `document.upload` | Téléverser un document. |
| `document.delete` | Supprimer un document. |

#### Rapports

| Code | Description |
|---|---|
| `report.read` | Consulter les rapports. |
| `report.export` | Exporter les rapports. |

#### Audit

| Code | Description |
|---|---|
| `audit.read` | Consulter le journal d’audit. |

## 3. Rôles système de tenant (12, PRD § 9.2)

Fournis prêts à l'emploi avec leurs permissions (seed de la migration 0012),
non modifiables par un établissement.

| Code | Libellé | Secondaire uniquement | Permissions |
|---|---|---|---:|
| `PROMOTEUR` | Promoteur | Non | 91 (toutes les permissions de tenant) |
| `DIRECTEUR` | Directeur | Non | 74 |
| `PREFET_ETUDES` | Préfet des études | **Oui** | 35 |
| `COMPTABLE` | Comptable | Non | 30 |
| `DIRECTEUR_ETUDES` | Directeur des études | **Oui** | 21 |
| `ENSEIGNANT` | Enseignant | Non | 16 |
| `DIRECTEUR_DISCIPLINES` | Directeur des disciplines | **Oui** | 13 |
| `PARENT` | Parent / Tuteur | Non | 12 |
| `BIBLIOTHECAIRE` | Bibliothécaire | Non | 10 |
| `ELEVE` | Élève | Non | 10 |
| `SURVEILLANT` | Surveillant | **Oui** | 8 |
| `PERSONNEL` | Personnel | Non | 0 (aucun accès implicite) |

### 3.1 `PROMOTEUR` — Promoteur (91)

Toutes les permissions de tenant : `SELECT 'PROMOTEUR', p.code FROM permissions p
WHERE NOT p.is_global` (les 91 codes de la section 2.2).

### 3.2 `DIRECTEUR` — Directeur (74)

`tenant.settings.read`, `tenant.settings.update`, `tenant.subscription.read`,
`academic.year.manage`, `academic.structure.manage`, `academic.class.read`,
`academic.class.manage`, `academic.subject.manage`,
`academic.timetable_slot.manage`, `user.read`, `user.create`, `user.update`,
`user.disable`, `user.session.revoke`, `role.read`, `role.create`,
`role.update`, `role.assign`, `employee.read`, `employee.create`,
`employee.update`, `employee.archive`, `contract.read`, `contract.create`,
`contract.update`, `student.read`, `student.create`, `student.update`,
`student.archive`, `student.restore`, `student.medical.read`,
`enrollment.read`, `enrollment.create`, `enrollment.update`,
`enrollment.transfer`, `parent.read`, `parent.link.manage`, `teacher.read`,
`teacher.manage`, `assignment.manage`, `attendance.read`, `attendance.create`,
`attendance.update`, `attendance.justify`, `exam.read`, `exam.create`,
`exam.update`, `exam.publish`, `grade.read`, `grade.create`, `grade.update`,
`grade.publish`, `reportcard.read`, `reportcard.generate`,
`reportcard.publish`, `reportcard.template.manage`, `timetable.read`,
`timetable.manage`, `timetable.publish`, `fee.read`, `invoice.read`,
`payment.read`, `expense.read`, `payroll.read`, `payroll.approve`,
`library.read`, `notification.send`, `notification.template.manage`,
`document.read`, `document.upload`, `document.delete`, `report.read`,
`report.export`, `audit.read`.

### 3.3 `PREFET_ETUDES` — Préfet des études (35, secondaire uniquement)

`tenant.settings.read`, `academic.year.manage`, `academic.structure.manage`,
`academic.class.read`, `academic.class.manage`, `academic.subject.manage`,
`academic.timetable_slot.manage`, `user.read`, `teacher.read`,
`teacher.manage`, `assignment.manage`, `student.read`, `enrollment.read`,
`parent.read`, `attendance.read`, `exam.read`, `exam.create`, `exam.update`,
`exam.publish`, `grade.read`, `grade.create`, `grade.update`, `grade.publish`,
`reportcard.read`, `reportcard.generate`, `reportcard.publish`,
`reportcard.template.manage`, `timetable.read`, `timetable.manage`,
`timetable.publish`, `document.read`, `document.upload`, `notification.send`,
`report.read`, `report.export`.

### 3.4 `DIRECTEUR_ETUDES` — Directeur des études (21, secondaire uniquement)

`tenant.settings.read`, `academic.year.manage`, `academic.structure.manage`,
`academic.class.read`, `academic.class.manage`, `academic.subject.manage`,
`academic.timetable_slot.manage`, `teacher.read`, `assignment.manage`,
`student.read`, `enrollment.read`, `attendance.read`, `exam.read`,
`grade.read`, `reportcard.read`, `timetable.read`, `timetable.manage`,
`timetable.publish`, `document.read`, `report.read`, `report.export`.

### 3.5 `DIRECTEUR_DISCIPLINES` — Directeur des disciplines (13, secondaire uniquement)

`academic.class.read`, `timetable.read`, `student.read`, `parent.read`,
`attendance.read`, `attendance.create`, `attendance.update`,
`attendance.justify`, `notification.send`, `document.read`,
`document.upload`, `report.read`, `report.export`.

### 3.6 `SURVEILLANT` — Surveillant (8, secondaire uniquement)

`academic.class.read`, `timetable.read`, `student.read`, `attendance.read`,
`attendance.create`, `attendance.update`, `attendance.justify` (migration
0079), `document.read`. Ce rôle demande une portée (PRD § 9.2, « classes
affectées ») : sans elle, `422 SCOPE_REQUIRED` ; toute l'école s'écrit
`[{ "type": "school", "id": null }]`.

### 3.7 `COMPTABLE` — Comptable (30)

`tenant.settings.read`, `tenant.subscription.read`, `academic.class.read`,
`employee.read`, `contract.read`,
`student.read`, `enrollment.read`, `parent.read`, `fee.read`, `fee.manage`,
`invoice.read`, `invoice.create`, `invoice.update`, `invoice.void`,
`payment.read`, `payment.create`, `payment.update`, `payment.refund`,
`expense.read`, `expense.manage`, `exchange_rate.manage`, `payroll.read`,
`payroll.create`, `payroll.pay`, `salary.read`, `salary.manage`,
`document.read`, `document.upload`, `report.read`, `report.export`.

### 3.8 `BIBLIOTHECAIRE` — Bibliothécaire (10)

`academic.class.read`, `student.read`, `teacher.read`,
`library.read`, `library.manage`, `loan.create`, `loan.return`,
`document.read`, `document.upload`, `report.read`.

### 3.9 `ENSEIGNANT` — Enseignant (16)

`academic.class.read`, `timetable.read`, `student.read`, `attendance.read`,
`attendance.create`, `attendance.update`, `exam.read`, `exam.create`,
`exam.update`, `grade.read`, `grade.create`, `grade.update`,
`reportcard.read`, `library.read`, `document.read`, `document.upload`.

### 3.10 `PARENT` — Parent / Tuteur (12)

`timetable.read`, `student.read`, `enrollment.read`, `attendance.read`,
`exam.read`, `grade.read`, `reportcard.read`, `fee.read`, `invoice.read`,
`payment.read`, `library.read`, `document.read`.

### 3.11 `ELEVE` — Élève (10)

`academic.class.read`, `timetable.read`, `student.read`, `enrollment.read`,
`attendance.read`, `exam.read`, `grade.read`, `reportcard.read`,
`library.read`, `document.read`.

### 3.12 `PERSONNEL` — Personnel (0)

Aucune permission implicite et aucune ligne dans `system_role_permissions` :
`GET /api/v1/roles` renvoie `"permissions": []` (LEFT JOIN). Les permissions
proviennent des rôles personnalisés qui lui seront attribués (rôles
personnalisés : US-03-02, § 5 ; attribution : US-03-06).

## 4. Rôles SaaS (2, totalement séparés)

Table `saas_roles` + `saas_role_permissions`, permissions `saas.*` uniquement.
Jamais exposés par `GET /api/v1/roles`, jamais acceptés comme `role_code`
d'invitation, jamais attribuables autrement que par
`global_role_assignments` (administration SaaS).

| Code | Libellé | Permissions |
|---|---|---:|
| `SUPER_ADMIN` | Super administrateur | 11 |
| `SUPER_COMPTABLE` | Super comptable | 5 |

- **`SUPER_ADMIN`** (11) : `saas.tenant.read`, `saas.tenant.approve`,
  `saas.tenant.suspend`, `saas.tenant.archive`, `saas.plan.manage`,
  `saas.subscription.read`, `saas.subscription.manage`, `saas.admin.manage`,
  `saas.settings.manage`, `saas.stats.read`, `saas.support.access`.
  Pas de `saas.billing.*` ni `saas.expense.manage` ni `saas.report.export`.
- **`SUPER_COMPTABLE`** (5) : `saas.subscription.read`, `saas.billing.read`,
  `saas.billing.manage`, `saas.expense.manage`, `saas.report.export`.
  Pas de `saas.tenant.approve` (aucune administration d'établissement).

Les 15 permissions `saas.*` sont toutes couvertes par au moins un des deux
rôles (vérifié par `roles_tests.rs`).

## 5. Rôles personnalisés d'établissement (US-03-02, US-03-03, US-03-04)

Un établissement compose ses propres rôles à partir des **91 permissions de
tenant** uniquement ; les rôles système (§ 3) restent en lecture seule. Depuis
US-03-03, un rôle personnalisé peut en plus être limité à une **portée**
contextuelle (§ 5.5) ; depuis US-03-04, un acteur ne peut attribuer à un rôle
que des permissions qu'il détient, dans une portée au moins égale (§ 5.6).

### 5.1 Tables et contraintes (migrations 0013 et 0014)

| Table | Colonnes / contraintes |
|---|---|
| `custom_roles` (métier, RLS forcée) | `id` (UUIDv7), `tenant_id` (FK `tenants`), `code`, `name`, `description`, `active` (défaut `true`), `created_by`, `updated_by`, `created_at`, `updated_at`, `version` ; `PRIMARY KEY (tenant_id, id)` ; `UNIQUE (tenant_id, code)` ; `CHECK` code `^[A-Z][A-Z0-9_]{1,63}$` ; `CHECK` de refus des 12 codes de rôles système de tenant et des 2 codes SaaS réservés ; nom 1–100, description 1–300 |
| `custom_role_permissions` (métier, RLS forcée) | `id`, `tenant_id`, `role_id`, `permission_code`, `permission_global` (défaut `false`), `created_at` ; `PRIMARY KEY (tenant_id, id)` ; `UNIQUE (tenant_id, role_id, permission_code)` ; FK composite `(tenant_id, role_id)` → `custom_roles (tenant_id, id)` `ON DELETE CASCADE` ; FK composite `(permission_code, permission_global)` → `permissions (code, is_global)` ; `CHECK (permission_global = false)` |
| `custom_role_scopes` (métier, RLS forcée, migration 0014) | `id`, `tenant_id`, `role_id`, `scope_type` (`CHECK` dans `school`, `campus`, `education_level`, `grade`, `section`, `class`), `scope_id` (UUID nullable), `created_at` ; `PRIMARY KEY (tenant_id, id)` ; `UNIQUE NULLS NOT DISTINCT (tenant_id, role_id, scope_type, scope_id)` ; FK composite `(tenant_id, role_id)` → `custom_roles (tenant_id, id)` `ON DELETE CASCADE` ; pas de FK sur `scope_id` (tables de structure scolaire : US-06) |

`app_rw` reçoit `SELECT, INSERT, UPDATE, DELETE` sur les trois tables
métier ; la RLS `tenant_isolation` (`USING`/`WITH CHECK tenant_id =
current_setting('app.tenant_id')::uuid`) empêche toute lecture ou écriture
hors établissement (vérifié par `cross_tenant_isolation.rs`, qui couvre aussi
la clé étrangère composite inter-tenant de `custom_role_scopes`, et
`roles_personnalises_tests.rs`, qui vérifie les contraintes `CHECK` et
d'unicité en base).

### 5.2 API (`backend/crates/socle/src/roles_personnalises.rs`)

| Endpoint | Rôle |
|---|---|
| `GET /api/v1/roles/custom` | liste des rôles personnalisés de l'établissement (permissions triées, `scope: "tenant" \| "restricted"`, `scopes` triés, `used`, `used_count`) ; filtre serveur facultatif `?scope_type=<type>&scope_id=<uuid>` |
| `POST /api/v1/roles/custom` | création (`201`) — `422` si permission `saas.*`, inconnue, dupliquée ou vide, code/nom réservé, format invalide, portée invalide (`scopes` : liste d'au plus 50 cibles `{ type, id }`, type parmi les six types, `id` nul ou UUID, sans doublon) ; `403 PRIVILEGE_ESCALATION` si l'acteur ne détient pas une permission ou si la portée dépasse la sienne (US-03-04, § 5.6) ; `409 ROLE_CODE_TAKEN` si code déjà pris |
| `GET /api/v1/roles/custom/{role_id}` | détail (portée `scope`/`scopes` incluse) ; `404 ROLE_NOT_FOUND` générique hors établissement |
| `PUT /api/v1/roles/custom/{role_id}` | modification du nom, de la description, des permissions et des portées (remplacement complet ; `scopes` absent réinitialise à « Établissement ») ; code immuable (`422`) ; `403 PRIVILEGE_ESCALATION` anti-escalade (US-03-04, § 5.6) |
| `POST /api/v1/roles/custom/{role_id}/activate` \| `/deactivate` | bascule idempotente de `active` (un rôle utilisé peut toujours être désactivé) |
| `DELETE /api/v1/roles/custom/{role_id}` | suppression ; `409 ROLE_IN_USE` si le rôle est utilisé et que `?confirmer=<CODE>` est absent ou différent du code exact |

Toutes les requêtes passent par `TenantDb::begin` (contexte RLS du tenant issu
de la session `Bearer`). Chaque opération d'écriture s'accompagne d'un
événement d'audit dans la même transaction :
`iam.role_created` (`code`, `name`, `permissions`, `permission_count`,
`scopes`, `scope_count`),
`iam.role_updated` (+ `permissions_added`, `permissions_removed`, `scopes`,
`scopes_added`, `scopes_removed`, `scope_count`),
`iam.role_scope_updated` (`code`, `name`, `previous_scopes`, `scopes`,
`scopes_added`, `scopes_removed`, `scope_count`, émis seulement lorsque
l'ensemble des cibles change),
`iam.role_activated` / `iam.role_deactivated` (`code`, `name`, `scopes`,
`scope_count`, émis seulement si l'état change) et `iam.role_deleted` (`code`,
`name`, `was_used`, `used_count`, `scopes`, `scope_count`).
Tout refus anti-escalade (US-03-04, § 5.6) écrit et commité
`iam.privilege_escalation_refused` (`code`, `name`, `permissions`,
`permissions_not_held`, `scopes`, `scope_exceeded` ; ressource `custom_role`,
`resource_id` nul en création, identifiant du rôle en modification) avant de
répondre `403 PRIVILEGE_ESCALATION`.

### 5.3 Usage et contrôle de suppression

- `used_count` = nombre d'invitations de l'établissement au statut `pending`
  ou `accepted` portant le code du rôle (les invitations révoquées ou expirées
  ne comptent pas ; depuis US-03-06, les attributions
  `membership_role_assignments` ne sont pas comptées non plus).
- Un rôle **non utilisé** se supprime avec une simple confirmation dans
  `ConfirmDialog`.
- Un rôle **utilisé** peut être désactivé librement ; sa suppression exige
  d'abord `409 ROLE_IN_USE`, puis la saisie **exacte** du code du rôle côté
  écran (qui relaie `?confirmer=<CODE>`), ou l'envoi direct du paramètre.
- La suppression emporte en cascade les lignes `custom_role_permissions`,
  `custom_role_scopes` et, depuis **US-03-06**, les attributions
  `membership_role_assignments` (et leurs `membership_role_scopes`).

### 5.4 Écrans (UX-IAM-04/05)

`/roles/personnalises` (liste), `/roles/personnalises/nouveau` et
`/roles/personnalises/{id}` (éditeur, voir
[`iam-auth.md`](../runbooks/iam-auth.md) § 8.13) : matrice des permissions de
tenant groupée par domaine avec recherche, récapitulatif permanent des
permissions sélectionnées et de leur portée (badge « Établissement » ou cibles
restreintes), section « Portée du rôle » (cases à cocher par type et
identifiant facultatif par type, validation UUID locale), validation
locale et serveur mappée sur les champs, code immuable en modification, commandes
Activer/Désactiver et Supprimer.

### 5.5 Portées contextuelles (US-03-03)

- **Types** (`iam::portee::TypePortee`, ordre canonique) : `school` (école),
  `campus`, `education_level` (niveau), `grade`, `section`, `class` (classe).
  `tenant` n'est pas un type de cible : une liste vide signifie « Établissement »
  (`scope: "tenant"`).
- **Cible** (`PorteeCible`) : `{ scope_type, scope_id }` — `scope_id` nul couvre
  toutes les entités du type ; renseigné, il désigne une entité précise (UUID
  non vérifié contre une table à ce stade, US-06).
- **Couverture** (`portee_couvre`) : une portée vide couvre toute ressource du
  tenant ; une portée restreinte couvre une ressource si une cible partage le
  type d'une coordonnée de la ressource et, si la cible porte un identifiant,
  que cet identifiant est celui de la coordonnée.
- **Décision** (`autoriser`) : refuse `Refus::PermissionManquante` si la
  permission n'est pas détenue, puis `Refus::HorsPortee` si la ressource est
  hors portée **même lorsque la permission est détenue** (FR-IAM-014). Cette
  sémantique est testée unitairement (7 tests) et sera branchée sur les routes
  de ressources métier avec les tables de structure scolaire (US-06+).
- **Filtrage serveur** (`portee_couvre_cible`) : `GET /api/v1/roles/custom`
  avec `?scope_type=&scope_id=` retourne toujours les rôles « Établissement »
  et ne retourne un rôle restreint que si une cible couvre la cible demandée
  (même type et identifiant identique, ou cible de portée sans identifiant, ou
  filtre sans identifiant) ; filtre invalide → `422`.
- **Audit** : toute modification de l'ensemble des cibles est auditée
  (`iam.role_scope_updated`), en plus de `iam.role_updated`.
- **Attributions (US-03-06)** : une attribution porte le rôle attribué
  (`membership_role_assignments`) et sa propre portée
  (`membership_role_scopes`, vide = Établissement). `charger_droits_acteur`
  calcule les droits effectifs dans la portée du rôle **et** de l'attribution :
  pour un rôle restreint, une attribution en portée Établissement ne
  l'élargit pas, et une attribution restreinte ne peut pas dépasser la portée
  du rôle personnalisé (`422 VALIDATION_ERROR`,
  `scopes : La portée demandée dépasse celle du rôle personnalisé.`).

### 5.6 Anti-escalade (US-03-04, FR-IAM-006, architecture § 7.3)

- **Règle** : « on ne peut attribuer un rôle ou une permission que si on possède
  soi-même les permissions concernées, dans une portée au moins égale ».
- **Domaine pur** (`iam::escalade`) : `DroitsActeur` (permissions détenues +
  portées ; portées vides = « Établissement »), `EcartEscalade`
  (`permissions_manquantes` triées/dédoublonnées, `portee_depassee`),
  `portee_acteur_couvre_cible` (portée acteur vide couvre tout ; sinon même
  type et cible acteur sans identifiant ou identifiant identique),
  `portee_couvre_attribution` (portée demandée vide exige une portée acteur
  vide ; sinon chaque cible demandée doit être couverte) et
  `verifier_attribution(droits, permissions, portees) -> Result<(), EcartEscalade>`
  (5 tests unitaires).
- **Droits de l'acteur** (`charger_droits_acteur`, API, US-03-06) : lus dans la
  transaction tenant depuis `tenant_memberships` et les attributions du tenant
  de la session — `is_owner = true` et statut actif → les 91 permissions de
  tenant (via `iam_lister_permissions_tenant()`) et une portée
  « Établissement » ; autre membre actif → union des permissions de ses rôles
  système applicables (un rôle `secondary_only` est ignoré sans niveau
  secondaire activé) et de ses rôles personnalisés actifs, chacune restreinte
  à la portée effective (intersection portée du rôle ∩ portée de
  l'attribution) ; appartenance absente/inactive ou membre sans attribution →
  `DroitsActeur::default()` (aucun droit). Les droits sont rechargés à chaque
  requête : un retrait de rôle prend effet immédiatement.
- **Contrôle serveur** : `POST /api/v1/roles/custom` et
  `PUT /api/v1/roles/custom/{role_id}`, ainsi que depuis US-03-06
  `POST /api/v1/users/{user_id}/roles` et `POST /api/v1/invitations`
  (rôle prévu), appellent `verifier_attribution` **avant toute écriture**
  (après la validation du catalogue / du corps). En cas d'écart :
  `403 PRIVILEGE_ESCALATION`, message fixe « Vous ne pouvez attribuer que des
  droits que vous détenez, dans une portée au moins égale. », `details`
  génériques préfixés (`permissions : Un rôle ne peut contenir que des
  permissions que vous détenez.`, `scopes : La portée demandée ne peut pas
  dépasser la portée qui vous est attribuée.` ; sur l'invitation :
  `role_code : Ce rôle contient des permissions que vous ne détenez pas.` /
  `role_code : Ce rôle est de portée Établissement, au-delà de la portée qui
  vous est attribuée.`) — **aucun code de permission ni identifiant de cible**
  dans la réponse ; le rôle n'est ni créé ni modifié, l'attribution n'est pas
  créée et l'invitation n'est pas créée.
- **Audit** : chaque refus écrit et commité une ligne
  `iam.privilege_escalation_refused` dans `audit_events` (tenant de la session,
  acteur = utilisateur de la session ; métadonnées `code`, `name`,
  `permissions` demandées, `permissions_not_held`, `scopes` demandées,
  `scope_exceeded` ; sur l'attribution : `user_id`, `email_masked`,
  `role_kind`, `role_code`, `role_name`, `custom_role_id`, `permissions`,
  `permissions_not_held`, `scopes`, `scope_exceeded` ; sur la création
  d'invitation, ressource `tenant_invitation` avec `resource_id` nul et
  métadonnées `email_masked`, `role_code`, `role_name`,
  `permissions_not_held`, `scope_exceeded`).
- **Exposition des droits** (`GET /api/v1/permissions`) : en plus des
  `permissions`, la réponse porte `attributable` — codes triés détenus par
  l'acteur (91 pour un propriétaire, union effective des rôles attribués pour
  un membre non propriétaire, vide sans attribution).
- **Écran** (`/roles/personnalises/nouveau`, `/roles/personnalises/{id}`) :
  les cases des permissions non détenues sont désactivées avec un indice (ou un
  avertissement si la permission figure déjà dans le rôle : elle reste
  décochable), la validation locale refuse l'enregistrement tant qu'une
  permission non détenue est sélectionnée, l'encart de portée précise qu'une
  portée attribuée ne peut pas dépasser celle de l'acteur, et le refus serveur
  `403 PRIVILEGE_ESCALATION` est mappé sur `permissions` / `scopes` (repli
  message général avec référence, corps brut jamais affiché). Le BFF rejette en
  `502` un `attributable` absent, hors catalogue, en doublon ou `saas.*`.

## 6. Séparation des tâches (PRD § 9.3)

Points explicitement vérifiés par `les_roles_systeme_et_saas_sont_fournis_avec_la_matrice_attendue`
(`backend/crates/socle/src/roles_tests.rs`) :

| Règle | Vérification |
|---|---|
| Le comptable **paie** mais n'**approuve pas** une paie | `COMPTABLE` : `payroll.create` + `payroll.pay`, **sans** `payroll.approve` |
| Le directeur **approuve** mais ne **paie pas** | `DIRECTEUR` : `payroll.approve`, **sans** `payroll.pay` |
| L'enseignant **saisit** mais ne **publie pas** les notes | `ENSEIGNANT` : `grade.create` + `grade.update`, **sans** `grade.publish` |
| Le préfet des études **publie** les notes | `PREFET_ETUDES` : `grade.publish` |
| Le dossier médical est **restreint** | `ENSEIGNANT` : **sans** `student.medical.read` (seul `DIRECTEUR`, via `PROMOTEUR`, le détient) |
| Le bibliothécaire n'a **aucun accès aux finances** | `BIBLIOTHECAIRE` : **sans** `fee.read` |
| L'audit est consultable par le directeur | `DIRECTEUR` : `audit.read` |
| Le comptable n'a **aucune modification académique** | `COMPTABLE` : ni `academic.*.manage`, ni `grade.*`, ni `exam.*` |
| Les rôles SaaS ne débordent pas sur le tenant | `SUPER_ADMIN` sans `saas.billing.manage`, `SUPER_COMPTABLE` sans `saas.tenant.approve`, chaque rôle SaaS uniquement sur des permissions `saas.*` |

## 7. Application technique

- **Migrations** : `backend/migrations/0012_iam_permissions_roles.sql` — 5
  tables de plateforme (`REVOKE ALL` de `PUBLIC` et `app_rw`), seed des 106
  permissions, des 2 rôles SaaS + 16 affectations, des 12 rôles système +
  matrice de tenant, FK `global_role_assignments.role_code → saas_roles (code)`,
  2 fonctions `SECURITY DEFINER` en lecture seule
  (`iam_lister_permissions_tenant`, `iam_lister_roles_systeme`, `REVOKE ALL
  FROM PUBLIC` puis `GRANT EXECUTE TO app_rw`) ;
  `backend/migrations/0013_iam_roles_personnalises.sql` — tables métier
  `custom_roles` et `custom_role_permissions` (RLS activée et forcée, `GRANT`
  `app_rw`, contraintes déclaratives de § 5.1) ;
  `backend/migrations/0014_iam_portees_roles.sql` — table métier
  `custom_role_scopes` (RLS activée et forcée, `GRANT` `app_rw`, `CHECK` des
  six types, unicité `NULLS NOT DISTINCT`, FK composite `ON DELETE CASCADE`) ;
  `backend/migrations/0016_iam_attributions_roles.sql` — tables métier
  `tenant_education_levels`, `membership_role_assignments` et
  `membership_role_scopes` (RLS activée et forcée, `GRANT` `app_rw`, `CHECK`
  de cohérence `role_kind`/`role_code`/`custom_role_id` et des six types de
  portée, unicité `NULLS NOT DISTINCT`, FK composites `ON DELETE CASCADE`).
- **Crate `iam`** (`backend/crates/iam/src/rbac.rs`) : `PERMISSIONS_PRD` (106),
  `PREFIXE_DOMAINE_SAAS`, `ROLES_SAAS`, `ROLES_SYSTEME`, `est_permission_valide`,
  `est_permission_saas`, `est_role_saas_reserve`, `est_role_systeme` ;
  3 tests unitaires (complétude/unicité/format du catalogue, format strict,
  séparation SaaS/tenant) ; portées (`backend/crates/iam/src/portee.rs`) :
  `TypePortee`, `PorteeCible`, `RessourcePortee`, `Refus`, `portee_couvre`,
  `autoriser`, `portee_couvre_cible` — 7 tests unitaires (§ 5.5) ;
  anti-escalade (`backend/crates/iam/src/escalade.rs`) : `DroitsActeur`,
  `EcartEscalade`, `portee_acteur_couvre_cible`, `portee_couvre_attribution`,
  `verifier_attribution` — 5 tests unitaires (§ 5.6).
- **API** (`backend/crates/socle/src/roles.rs`, `roles_personnalises.rs`,
  `attributions_roles.rs`, `etablissement.rs`) :
  `GET /api/v1/roles` (12 rôles système de tenant avec permissions,
  `secondary_only`), `GET /api/v1/permissions` (91 permissions de tenant +
  `attributable` des codes détenus par l'acteur, US-03-04) —
  session `Bearer` obligatoire (`valider_bearer`, `401 SESSION_INVALID`) et
  permission `role.read` dans la transaction tenant depuis US-03-06
  (`403 FORBIDDEN`), lecture seule, aucune donnée d'établissement ; endpoints
  `/api/v1/roles/custom…` (§ 5.2) avec validation des portées, filtre serveur,
  audit `iam.role_scope_updated`, gating `role.read`/`role.create`/
  `role.update`/`role.delete` (US-03-06) et contrôle anti-escalade
  (`charger_droits_acteur`, `verifier_attribution`, `403 PRIVILEGE_ESCALATION`,
  audit `iam.privilege_escalation_refused`) ; attributions :
  `GET/POST /api/v1/users/{user_id}/roles`, `DELETE
  /api/v1/users/{user_id}/roles/{assignment_id}` (`user.read` / `role.assign`,
  audits `iam.role_assigned` / `iam.role_removed`, anti-escalade) ;
  niveaux d'enseignement : `GET/PUT /api/v1/tenant/education-levels`
  (`tenant.settings.read` / `tenant.settings.update`, audit
  `tenant.education_levels_updated`, `409 EDUCATION_LEVEL_IN_USE`) ; journal
  d'audit (US-03-07, US-18-03) : `GET /api/v1/audit/events` et
  `GET /api/v1/audit/events/export` (`audit.read`, lecture seule, isolation
  par tenant, filtres période/acteur/action/ressource/résultat, détail
  avant/après autorisé, export CSV enrichi plafonné à 5 000 entrées audité
  `audit.exported` — pas de permission `audit.export` distincte dans le
  catalogue 0012). La création
  d'invitation (`iam.rs`) refuse les codes SaaS réservés, valide le rôle
  (existence, activité, applicabilité secondaire, anti-escalade) et l'attribue
  en portée Établissement à l'acceptation (`role_assigned`,
  `role_assignment_id` dans l'audit `iam.invitation_accepted`).
- **Web** : page `/roles` (`RolesSysteme`, badge « Secondaire uniquement »,
  bloc repliable des permissions, `PERSONNEL` « Aucune permission implicite. »),
  relais BFF `GET /api/roles` (`bff-roles.ts`, assainissement et refus de tout
  rôle SaaS ou permission `saas.*` en `502`), bouton « Rôles et permissions »
  dans `/espace` ; rôles personnalisés : module partagé
  `web/src/lib/roles/portee.ts` (types, normalisation, tri, résumés humains),
  relais BFF `bff-roles-personnalises.ts`
  (`/api/permissions` avec `attributable` assaini, `/api/roles/custom` avec
  filtre `?scope_type=&scope_id=` validé, `/api/roles/custom/{id}`,
  `…/{id}/activate`, `…/{id}/deactivate`, refus `502` de toute portée
  incohérente ou inconnue, permission `saas.*`, code SaaS réservé ou code
  attribuable invalide, refus `400` des portées de saisie invalides), écrans
  `/roles/personnalises`, `/roles/personnalises/nouveau`,
  `/roles/personnalises/{id}` (`features/roles/roles-personnalises.tsx`,
  `editeur-role-personnalise.tsx`, section « Portée du rôle », permissions non
  détenues désactivées et validées localement, refus `403
  PRIVILEGE_ESCALATION` mappé).
- **Garde-fous CI** : `verifier_fonctions_iam` (36 fonctions `SECURITY DEFINER`,
  aucun privilège `app_rw` sur les 14 tables de plateforme, dont les 5 tables
  du catalogue), `verifier_modules_isoles` (`custom_roles`,
  `custom_role_permissions`, `custom_role_scopes`, `tenant_education_levels`,
  `membership_role_assignments` et `membership_role_scopes` dans
  `MODULES_EXPOSES`), `cross_tenant_isolation.rs` (RLS, clés intra-tenant et
  clé étrangère composite inter-tenant des six tables, payloads forgés
  `42501`), `roles_tests.rs` (matrice, contraintes déclaratives, endpoints,
  refus SaaS à l'invitation, `attributable`), `roles_personnalises_tests.rs`
  (session requise, permissions de tenant uniquement, contraintes
  déclaratives, audit, suppression contrôlée, isolation inter-tenant, portées
  des six types, filtrage serveur, audit `iam.role_scope_updated`, contraintes
  `CHECK`/unicité en base, anti-escalade : propriétaire peut tout attribuer,
  membre sans droit refusé en `403 PRIVILEGE_ESCALATION` sans fuite avec deux
  audits), `attributions_roles_tests.rs` (US-03-06 : attribution/retrait,
  effet immédiat sur le jeton en cours, audits, gating `role.*`, règles
  d'attribution, anti-escalade d'un acteur restreint, niveaux d'enseignement
  et acceptation d'invitation), `audit_tests.rs` (US-03-07 : gating
  `audit.read` — `403 FORBIDDEN` pour un membre sans droit, `200` pour le
  propriétaire et pour un membre portant `DIRECTEUR`, export refusé sans
  permission, filtres enrichis et isolation inter-tenant avec `result`,
  US-18-03), tests web `portee-roles.test.ts`,
  `roles-personnalises-proxy.test.ts`, `roles-personnalises.test.tsx`,
  `editeur-role-personnalise.test.tsx`, `utilisateurs-proxy.test.ts`,
  `utilisateurs.test.tsx`, `audit-proxy.test.ts`, `journal-audit.test.tsx`.

## 8. Limites connues

- La **matrice rôle × permission** du PRD est différée à la Phase 4 : celle
  ci-dessus est **dérivée du PRD § 9.2/§ 9.3** (descriptions des rôles,
  séparation des tâches et cas d'usage) et devra être réconciliée avec la revue
  PO/UX.
- La permission `academic.class_subject.manage` citée dans des cas d'usage
  n'apparaît pas dans le PRD § 9.1 : elle n'est **pas seedée**.
- `consent.manage` et `privacy.request.manage` ne sont pas seedées : arbitrage
  QA-11 en attente.
- **Contrôle par permission (US-03-06)** : livré sur les endpoints
  d'administration — `GET /api/v1/roles` et `GET /api/v1/permissions`
  (`role.read`), `/api/v1/roles/custom…` (`role.read`, `role.create`,
  `role.update`, `role.delete`), `/api/v1/users…` (`user.read`,
  `user.disable`, `user.session.revoke`), `/api/v1/users/{user_id}/roles…`
  (`user.read`, `role.assign`), `/api/v1/tenant/education-levels`
  (`tenant.settings.read`, `tenant.settings.update`),
  `POST /api/v1/invitations` (`user.create`) et, depuis US-03-07,
  `GET /api/v1/audit/events` et `GET /api/v1/audit/events/export`
  (`audit.read`) — mais **pas encore** sur les
  routes de ressources métier ni sur les autres endpoints existants, qui le
  brancheront en US-06+ ; les droits effectifs sont rechargés à chaque requête
  (`charger_droits_acteur`). L'export du journal d'audit est soumis à la même
  permission `audit.read` que la consultation (aucune permission `audit.export`
  distincte dans le catalogue 0012) et il est lui-même audité
  (`audit.exported`).
- Les rôles système sont en **lecture seule** ; les rôles personnalisés
  (§ 5) sont livrés avec US-03-02 (API d'écriture, audit et écrans de
  composition), US-03-03 (portées contextuelles : stockage
  `custom_role_scopes`, validation, filtre serveur, audit
  `iam.role_scope_updated`), US-03-04 (anti-escalade : contrôle serveur
  permissions/portée, `403 PRIVILEGE_ESCALATION`, audit
  `iam.privilege_escalation_refused`, `attributable` exposé, écran bloquant)
  et US-03-06 (attribution aux appartenances, portées d'attribution, gating),
  mais la **sémantique de refus** (`autoriser`,
  `HorsPortee` / `PermissionManquante`) n'est **pas encore branchée** sur les
  routes de ressources métier : aucun effet d'exécution sur les données visibles
  tant que les ressources concernées n'existent pas (structure scolaire, US-06+).
- **Attributions et niveaux d'enseignement (US-03-06)** : le retrait d'un rôle
  prend effet immédiatement sur les permissions, mais la session du membre
  reste valide jusqu'à son expiration ou sa révocation explicite ; une
  attribution est supprimée physiquement (l'historique reste dans l'audit
  `iam.role_assigned`/`iam.role_removed`) ; `is_owner` n'est pas modifié par
  une attribution ou un retrait ; les niveaux d'enseignement n'ont ni écran web
  ni relais BFF (`GET/PUT /api/v1/tenant/education-levels` par API seulement) ;
  le dialogue d'attribution web n'offre qu'une cible facultative par type pour
  une portée restreinte sur un rôle système ; les invitations n'attribuent le
  rôle qu'en portée Établissement et l'omission est silencieuse
  (`role_assigned: false`) si le rôle n'est plus actif ou applicable à
  l'acceptation.
- **Anti-escalade (US-03-04, US-03-06)** : les droits de l'acteur sont chargés
  par `charger_droits_acteur` (propriétaire = 91 permissions de tenant en
  portée Établissement ; membre non propriétaire = union effective de ses rôles
  attribués) ; le contrôle couvre la composition des rôles personnalisés
  (`POST`/`PUT /api/v1/roles/custom`), l'attribution d'un rôle
  (`POST /api/v1/users/{user_id}/roles`) et la création d'invitation
  (`POST /api/v1/invitations`) ; un acteur restreint est atteignable par API
  via une attribution restreinte et couvert par les tests PostgreSQL
  `attributions_roles_tests.rs`.
- `GET /api/v1/roles` n'expose toujours que les rôles système (les rôles
  personnalisés ont leur endpoint `GET /api/v1/roles/custom`) ;
  `secondary_only` est désormais appliqué à l'attribution, à l'invitation et
  au calcul des droits effectifs.
- Pour un rôle personnalisé, `used_count` ne repose que sur les invitations
  `pending`/`accepted` (les attributions ne sont pas comptées) ; le nom n'est
  pas unique (seul le code l'est) ; le code est immuable après création.
- **Portées (US-03-03, US-03-06)** : `scope_id` n'est **pas vérifié** contre
  une entité existante ni contre le tenant (aucune table de structure scolaire
  à ce stade, US-06) — un UUID bien formé arbitraire est accepté et la portée
  reste sans effet d'exécution tant que les entités n'existent pas ;
  l'éditeur web n'offre qu'**une cible facultative par type** (l'API accepte
  jusqu'à 50 cibles, dont plusieurs du même type) et l'écran liste n'expose pas
  encore de contrôle de filtre de portée (`listerRolesPersonnalises(filtre)` et
  le relais BFF `?scope_type=&scope_id=` sont prêts) ; les tests PostgreSQL
  `roles_personnalises_tests.rs`, `attributions_roles_tests.rs` et
  `cross_tenant_isolation.rs` (dont `custom_role_scopes`,
  `membership_role_scopes`, `membership_role_assignments`,
  `tenant_education_levels`) ne s'exécutent qu'en CI (Docker arrêté
  localement).
