# Matrice des rôles et permissions (US-03-01)

> Story : **US-03-01** — Fournir le catalogue de permissions et les rôles
> système (epic E-03, sprint S3). Références : PRD FR-IAM-004, FR-IAM-007,
> FR-IAM-012, PRD § 9.1 (permissions), § 9.2 (rôles système), § 9.3
> (séparation des tâches et portées) ; architecture § 7.3 ; migration
> `backend/migrations/0012_iam_permissions_roles.sql` ; runbook
> [`docs/runbooks/iam-auth.md`](../runbooks/iam-auth.md) ; story
> `docs/planning/stories/01-foundation.md`.
> Dernière mise à jour : 2026-12-19.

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
   `UPDATE`/`DELETE`. Seules deux fonctions `SECURITY DEFINER` en lecture seule
   sont exécutables par `app_rw` : `iam_lister_permissions_tenant()` et
   `iam_lister_roles_systeme()`. Aucune API d'écriture du catalogue n'existe.
6. **Secondaire uniquement** (FR-IAM-007) : quatre rôles portent
   `secondary_only = true` — `PREFET_ETUDES`, `DIRECTEUR_ETUDES`,
   `DIRECTEUR_DISCIPLINES`, `SURVEILLANT`. Le contrôle d'applicabilité à
   l'attribution relève d'US-03-06.
7. **Portée contextuelle** : la matrice ne remplace pas le contrôle
   `autoriser(acteur, permission, ressource)` (architecture § 7.3) qui
   restreindra par exemple `ENSEIGNANT` aux classes/matières affectées, `PARENT`
   à ses enfants et `ELEVE` à ses propres données publiées (PRD § 9.3) —
   livré avec les portées (US-03-03) et l'attribution des rôles (US-03-06).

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
| `COMPTABLE` | Comptable | Non | 32 |
| `DIRECTEUR_ETUDES` | Directeur des études | **Oui** | 21 |
| `ENSEIGNANT` | Enseignant | Non | 16 |
| `DIRECTEUR_DISCIPLINES` | Directeur des disciplines | **Oui** | 13 |
| `PARENT` | Parent / Tuteur | Non | 12 |
| `BIBLIOTHECAIRE` | Bibliothécaire | Non | 11 |
| `ELEVE` | Élève | Non | 10 |
| `SURVEILLANT` | Surveillant | **Oui** | 7 |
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

### 3.6 `SURVEILLANT` — Surveillant (7, secondaire uniquement)

`academic.class.read`, `timetable.read`, `student.read`, `attendance.read`,
`attendance.create`, `attendance.update`, `document.read`.

### 3.7 `COMPTABLE` — Comptable (32)

`tenant.settings.read`, `tenant.subscription.read`, `academic.class.read`,
`employee.read`, `employee.create`, `employee.update`, `contract.read`,
`student.read`, `enrollment.read`, `parent.read`, `fee.read`, `fee.manage`,
`invoice.read`, `invoice.create`, `invoice.update`, `invoice.void`,
`payment.read`, `payment.create`, `payment.update`, `payment.refund`,
`expense.read`, `expense.manage`, `exchange_rate.manage`, `payroll.read`,
`payroll.create`, `payroll.pay`, `salary.read`, `salary.manage`,
`document.read`, `document.upload`, `report.read`, `report.export`.

### 3.8 `BIBLIOTHECAIRE` — Bibliothécaire (11)

`academic.class.read`, `employee.read`, `student.read`, `teacher.read`,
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
proviennent des rôles personnalisés qui lui seront attribués (US-03-02).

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

## 5. Séparation des tâches (PRD § 9.3)

Points explicitement vérifiés par `les_roles_systeme_et_saas_sont_fournis_avec_la_matrice_attendue`
(`backend/crates/api/src/roles_tests.rs`) :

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

## 6. Application technique

- **Migration** `backend/migrations/0012_iam_permissions_roles.sql` : 5 tables
  de plateforme (`REVOKE ALL` de `PUBLIC` et `app_rw`), seed des 106
  permissions, des 2 rôles SaaS + 16 affectations, des 12 rôles système +
  matrice de tenant, FK `global_role_assignments.role_code → saas_roles (code)`,
  2 fonctions `SECURITY DEFINER` en lecture seule (`iam_lister_permissions_tenant`,
  `iam_lister_roles_systeme`, `REVOKE ALL FROM PUBLIC` puis `GRANT EXECUTE TO
  app_rw`).
- **Crate `iam`** (`backend/crates/iam/src/rbac.rs`) : `PERMISSIONS_PRD` (106),
  `PREFIXE_DOMAINE_SAAS`, `ROLES_SAAS`, `ROLES_SYSTEME`, `est_permission_valide`,
  `est_permission_saas`, `est_role_saas_reserve`, `est_role_systeme` ;
  3 tests unitaires (complétude/unicité/format du catalogue, format strict,
  séparation SaaS/tenant).
- **API** (`backend/crates/api/src/roles.rs`) : `GET /api/v1/roles` (12 rôles
  système de tenant avec permissions, `secondary_only`), `GET /api/v1/permissions`
  (91 permissions de tenant) — session `Bearer` obligatoire (`valider_bearer`,
  `401 SESSION_INVALID`), lecture seule, aucune donnée d'établissement. La
  création d'invitation (`iam.rs`) refuse les codes SaaS réservés.
- **Web** : page `/roles` (`RolesSysteme`, badge « Secondaire uniquement »,
  bloc repliable des permissions, `PERSONNEL` « Aucune permission implicite. »),
  relais BFF `GET /api/roles` (`bff-roles.ts`, assainissement et refus de tout
  rôle SaaS ou permission `saas.*` en `502`), bouton « Rôles et permissions »
  dans `/espace`.
- **Garde-fous CI** : `verifier_fonctions_iam` (32 fonctions `SECURITY DEFINER`,
  aucun privilège `app_rw` sur les 14 tables de plateforme, dont les 5 tables
  du catalogue), `roles_tests.rs` (matrice, contraintes déclaratives,
  endpoints, refus SaaS à l'invitation).

## 7. Limites connues

- La **matrice rôle × permission** du PRD est différée à la Phase 4 : celle
  ci-dessus est **dérivée du PRD § 9.2/§ 9.3** (descriptions des rôles,
  séparation des tâches et cas d'usage) et devra être réconciliée avec la revue
  PO/UX avant l'attribution réelle des rôles (US-03-06).
- La permission `academic.class_subject.manage` citée dans des cas d'usage
  n'apparaît pas dans le PRD § 9.1 : elle n'est **pas seedée**.
- `consent.manage` et `privacy.request.manage` ne sont pas seedées : arbitrage
  QA-11 en attente.
- **Aucun contrôle par permission** n'est encore appliqué aux endpoints :
  `GET /api/v1/roles` et `GET /api/v1/permissions` exigent seulement une
  session valide ; les rôles système ne sont pas encore attribués aux
  appartenances (`role.assign`, portées contextuelles et gating : US-03-06).
- Les rôles système sont en **lecture seule** : la création de rôles
  personnalisés relève d'US-03-02 (aucune API d'écriture du catalogue livrée
  ici).
- La création d'invitation refuse les deux codes SaaS réservés mais n'exige pas
  encore que `role_code` existe dans `system_roles` (contrôle prévu avec
  US-03-02/06).
- `GET /api/v1/roles` n'expose pas de rôles personnalisés (à venir, US-03-02) ;
  `secondary_only` est exposé mais son application à l'attribution reste à
  faire (US-03-06).
