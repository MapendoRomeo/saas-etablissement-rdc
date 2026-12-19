-- Migration 0012 (US-03-01) : catalogue de permissions et rôles système
-- (FR-IAM-004, FR-IAM-012, PRD § 9, architecture § 7.3).
--
-- Cinq tables de plateforme (catalogue global en lecture seule, aucun accès
-- direct pour `app_rw`, chemins applicatifs par fonctions SECURITY DEFINER) :
--   * permissions               : catalogue atomique des permissions du PRD
--     § 9.1, nommées `domaine.action` (`is_global = true` pour le domaine
--     réservé `saas.*` de la plateforme, `false` pour les permissions de
--     tenant). Aucune description n'existe dans le PRD : les libellés ci-dessous
--     explicitent le code sans en changer le sens.
--   * system_roles              : rôles système de tenant fournis prêts à
--     l'emploi (PRD § 9.2 : PROMOTEUR, DIRECTEUR, PREFET_ETUDES,
--     DIRECTEUR_ETUDES, DIRECTEUR_DISCIPLINES, SURVEILLANT, COMPTABLE,
--     BIBLIOTHECAIRE, ENSEIGNANT, PARENT, ELEVE, PERSONNEL). `secondary_only`
--     porte la restriction « Secondaire uniquement » (FR-IAM-007 ; contrôle
--     d'applicabilité à l'attribution en US-03-06). Aucun code de rôle SaaS
--     n'est admis (`system_roles_reserved_check`).
--   * system_role_permissions   : permissions accordées à chaque rôle système
--     de tenant. La clé étrangère composite `(permission_code,
--     permission_global)` avec `permission_global = false` interdit
--     déclarativement toute permission globale SaaS dans un rôle de tenant
--     (DM-INV-019, BR-IAM-03).
--   * saas_roles                : rôles globaux SaaS (SUPER_ADMIN,
--     SUPER_COMPTABLE), totalement séparés des rôles de tenant (FR-IAM-012) ;
--     `global_role_assignments.role_code` (migration 0011) référence ce
--     catalogue par clé étrangère.
--   * saas_role_permissions     : permissions globales (`is_global = true`)
--     accordées aux rôles SaaS uniquement (clé étrangère composite symétrique
--     avec `permission_global = true`).
--
-- Les rôles système de tenant sont fournis avec leurs permissions et **non
-- modifiables par un tenant** : `app_rw` n'a aucun privilège direct sur ces
-- tables (REVOKE ALL) et aucune fonction d'écriture n'est exposée. La matrice
-- rôle × permission est documentée dans `docs/security/roles-permissions.md`.
--
-- Deux fonctions SECURITY DEFINER en lecture seule :
--   * iam_lister_permissions_tenant() : catalogue des permissions de tenant
--     (hors `saas.*`), trié par code ;
--   * iam_lister_roles_systeme()      : rôles système de tenant avec leurs
--     permissions (une ligne par couple, `permission_code` NULL pour un rôle
--     sans aucune permission, ex. PERSONNEL « aucun accès implicite »).
--
-- Limites : la matrice rôle × permission du PRD (différée à la Phase 4) est
-- dérivée du PRD § 9.2/§ 9.3 et des cas d'usage ; elle ne remplace pas la
-- vérification contextuelle (`autoriser(acteur, permission, ressource)`,
-- architecture § 7.3), livrée avec les portées (US-03-03) et l'attribution
-- des rôles (US-03-06).

CREATE TABLE permissions (
    code        text    PRIMARY KEY,
    domain      text    NOT NULL,
    description text    NOT NULL,
    is_global   boolean NOT NULL DEFAULT false,
    CONSTRAINT permissions_code_check
        CHECK (code ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$' AND char_length(code) <= 100),
    CONSTRAINT permissions_domain_check
        CHECK (domain = split_part(code, '.', 1)),
    CONSTRAINT permissions_description_check
        CHECK (char_length(btrim(description)) BETWEEN 1 AND 200),
    CONSTRAINT permissions_global_check
        CHECK (is_global = (split_part(code, '.', 1) = 'saas')),
    CONSTRAINT permissions_code_global_unique UNIQUE (code, is_global)
);

CREATE TABLE system_roles (
    code           text    PRIMARY KEY,
    name           text    NOT NULL,
    description    text    NOT NULL,
    secondary_only boolean NOT NULL DEFAULT false,
    CONSTRAINT system_roles_code_check
        CHECK (code ~ '^[A-Z][A-Z0-9_]{1,63}$'),
    CONSTRAINT system_roles_reserved_check
        CHECK (code NOT IN ('SUPER_ADMIN', 'SUPER_COMPTABLE')),
    CONSTRAINT system_roles_name_check
        CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    CONSTRAINT system_roles_description_check
        CHECK (char_length(btrim(description)) BETWEEN 1 AND 300)
);

CREATE TABLE system_role_permissions (
    role_code         text    NOT NULL REFERENCES system_roles (code) ON DELETE RESTRICT,
    permission_code   text    NOT NULL,
    permission_global boolean NOT NULL DEFAULT false,
    PRIMARY KEY (role_code, permission_code),
    CONSTRAINT system_role_permissions_permission_fk
        FOREIGN KEY (permission_code, permission_global)
        REFERENCES permissions (code, is_global),
    CONSTRAINT system_role_permissions_tenant_only_check
        CHECK (permission_global = false)
);

CREATE TABLE saas_roles (
    code        text PRIMARY KEY,
    name        text NOT NULL,
    description text NOT NULL,
    CONSTRAINT saas_roles_code_check
        CHECK (code ~ '^[A-Z][A-Z0-9_]{1,63}$'),
    CONSTRAINT saas_roles_name_check
        CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    CONSTRAINT saas_roles_description_check
        CHECK (char_length(btrim(description)) BETWEEN 1 AND 300)
);

CREATE TABLE saas_role_permissions (
    role_code         text    NOT NULL REFERENCES saas_roles (code) ON DELETE RESTRICT,
    permission_code   text    NOT NULL,
    permission_global boolean NOT NULL DEFAULT true,
    PRIMARY KEY (role_code, permission_code),
    CONSTRAINT saas_role_permissions_permission_fk
        FOREIGN KEY (permission_code, permission_global)
        REFERENCES permissions (code, is_global),
    CONSTRAINT saas_role_permissions_global_only_check
        CHECK (permission_global = true)
);

-- Les affectations de rôles SaaS (migration 0011) référencent désormais le
-- catalogue `saas_roles` : un rôle inconnu ne peut plus être attribué.
ALTER TABLE global_role_assignments
    ADD CONSTRAINT global_role_assignments_saas_role_fk
    FOREIGN KEY (role_code) REFERENCES saas_roles (code);

-- Aucun privilège direct pour le rôle applicatif : les tables ne sont atteintes
-- que par les fonctions SECURITY DEFINER ci-dessous.
REVOKE ALL ON TABLE permissions FROM PUBLIC;
REVOKE ALL ON TABLE permissions FROM app_rw;
REVOKE ALL ON TABLE system_roles FROM PUBLIC;
REVOKE ALL ON TABLE system_roles FROM app_rw;
REVOKE ALL ON TABLE system_role_permissions FROM PUBLIC;
REVOKE ALL ON TABLE system_role_permissions FROM app_rw;
REVOKE ALL ON TABLE saas_roles FROM PUBLIC;
REVOKE ALL ON TABLE saas_roles FROM app_rw;
REVOKE ALL ON TABLE saas_role_permissions FROM PUBLIC;
REVOKE ALL ON TABLE saas_role_permissions FROM app_rw;

-- Catalogue des permissions (PRD § 9.1) : 106 codes uniques (le PRD liste
-- `contract.read` dans deux domaines ; il n'est seedé qu'une fois), dont 15
-- permissions globales `saas.*` et 91 permissions de tenant.
INSERT INTO permissions (code, domain, description, is_global)
SELECT v.code,
       split_part(v.code, '.', 1),
       v.description,
       (split_part(v.code, '.', 1) = 'saas')
FROM (VALUES
    -- SaaS tenants
    ('saas.tenant.read', 'Consulter les établissements de la plateforme.'),
    ('saas.tenant.approve', 'Approuver la création d’un établissement.'),
    ('saas.tenant.suspend', 'Suspendre un établissement.'),
    ('saas.tenant.archive', 'Archiver un établissement.'),
    -- SaaS plans/abonnements
    ('saas.plan.manage', 'Gérer les plans d’abonnement.'),
    ('saas.subscription.read', 'Consulter les abonnements des établissements.'),
    ('saas.subscription.manage', 'Gérer les abonnements des établissements.'),
    -- SaaS finances
    ('saas.billing.read', 'Consulter la facturation de la plateforme.'),
    ('saas.billing.manage', 'Gérer la facturation de la plateforme.'),
    ('saas.expense.manage', 'Gérer les dépenses de la plateforme.'),
    ('saas.report.export', 'Exporter les rapports financiers de la plateforme.'),
    -- SaaS administration
    ('saas.admin.manage', 'Administrer les comptes de la plateforme.'),
    ('saas.settings.manage', 'Gérer les paramètres de la plateforme.'),
    ('saas.stats.read', 'Consulter les statistiques de la plateforme.'),
    ('saas.support.access', 'Accéder aux données d’un établissement dans le cadre d’un support audité.'),
    -- École
    ('tenant.settings.read', 'Consulter les paramètres de l’établissement.'),
    ('tenant.settings.update', 'Modifier les paramètres de l’établissement.'),
    ('tenant.subscription.read', 'Consulter l’abonnement de l’établissement.'),
    -- Structure
    ('academic.year.manage', 'Gérer les années scolaires.'),
    ('academic.structure.manage', 'Gérer la structure pédagogique (niveaux, sections, options).'),
    ('academic.class.read', 'Consulter les classes.'),
    ('academic.class.manage', 'Créer et modifier les classes.'),
    ('academic.subject.manage', 'Gérer les matières.'),
    ('academic.timetable_slot.manage', 'Gérer les créneaux horaires.'),
    -- Utilisateurs
    ('user.read', 'Consulter les comptes utilisateurs de l’établissement.'),
    ('user.create', 'Inviter ou créer un utilisateur.'),
    ('user.update', 'Modifier un utilisateur.'),
    ('user.disable', 'Désactiver un utilisateur.'),
    ('user.session.revoke', 'Révoquer les sessions d’un utilisateur.'),
    -- Rôles
    ('role.read', 'Consulter les rôles et permissions.'),
    ('role.create', 'Créer un rôle personnalisé.'),
    ('role.update', 'Modifier un rôle personnalisé.'),
    ('role.assign', 'Attribuer ou retirer un rôle.'),
    ('role.delete', 'Supprimer un rôle personnalisé.'),
    -- Employés
    ('employee.read', 'Consulter les employés.'),
    ('employee.create', 'Créer un employé.'),
    ('employee.update', 'Modifier un employé.'),
    ('employee.archive', 'Archiver un employé.'),
    -- Contrats
    ('contract.read', 'Consulter les contrats.'),
    ('contract.create', 'Créer un contrat.'),
    ('contract.update', 'Modifier un contrat.'),
    -- Élèves
    ('student.read', 'Consulter les élèves.'),
    ('student.create', 'Créer un élève.'),
    ('student.update', 'Modifier un élève.'),
    ('student.archive', 'Archiver un élève.'),
    ('student.restore', 'Restaurer un élève archivé.'),
    ('student.medical.read', 'Consulter le dossier médical d’un élève.'),
    -- Inscriptions
    ('enrollment.read', 'Consulter les inscriptions.'),
    ('enrollment.create', 'Créer une inscription.'),
    ('enrollment.update', 'Modifier une inscription.'),
    ('enrollment.transfer', 'Transférer une inscription.'),
    -- Parents
    ('parent.read', 'Consulter les parents et tuteurs.'),
    ('parent.link.manage', 'Lier ou délier un parent à un élève.'),
    -- Enseignants
    ('teacher.read', 'Consulter les enseignants.'),
    ('teacher.manage', 'Gérer les enseignants.'),
    ('assignment.manage', 'Gérer les affectations aux classes et matières.'),
    -- Présences
    ('attendance.read', 'Consulter les présences.'),
    ('attendance.create', 'Saisir les présences.'),
    ('attendance.update', 'Modifier les présences.'),
    ('attendance.justify', 'Justifier une absence.'),
    -- Examens
    ('exam.read', 'Consulter les examens.'),
    ('exam.create', 'Créer un examen.'),
    ('exam.update', 'Modifier un examen.'),
    ('exam.publish', 'Publier les résultats d’examen.'),
    -- Notes
    ('grade.read', 'Consulter les notes.'),
    ('grade.create', 'Saisir des notes.'),
    ('grade.update', 'Modifier des notes.'),
    ('grade.publish', 'Publier les notes.'),
    -- Bulletins
    ('reportcard.read', 'Consulter les bulletins.'),
    ('reportcard.generate', 'Générer les bulletins.'),
    ('reportcard.publish', 'Publier les bulletins.'),
    ('reportcard.template.manage', 'Gérer les modèles de bulletin.'),
    -- Emploi du temps
    ('timetable.read', 'Consulter l’emploi du temps.'),
    ('timetable.manage', 'Élaborer l’emploi du temps.'),
    ('timetable.publish', 'Publier l’emploi du temps.'),
    -- Finances
    ('fee.read', 'Consulter la grille des frais.'),
    ('fee.manage', 'Gérer la grille des frais.'),
    ('invoice.read', 'Consulter les factures.'),
    ('invoice.create', 'Créer une facture.'),
    ('invoice.update', 'Modifier une facture.'),
    ('invoice.void', 'Annuler une facture.'),
    ('payment.read', 'Consulter les paiements.'),
    ('payment.create', 'Enregistrer un paiement.'),
    ('payment.update', 'Modifier un paiement.'),
    ('payment.refund', 'Rembourser un paiement.'),
    ('expense.read', 'Consulter les dépenses.'),
    ('expense.manage', 'Gérer les dépenses.'),
    ('exchange_rate.manage', 'Saisir et valider le taux de change.'),
    -- Paie
    ('payroll.read', 'Consulter les paies.'),
    ('payroll.create', 'Créer une paie.'),
    ('payroll.approve', 'Approuver une paie.'),
    ('payroll.pay', 'Payer une paie.'),
    ('salary.read', 'Consulter les salaires.'),
    ('salary.manage', 'Gérer les salaires.'),
    -- Bibliothèque
    ('library.read', 'Consulter le catalogue de la bibliothèque.'),
    ('library.manage', 'Gérer le catalogue et les ouvrages.'),
    ('loan.create', 'Enregistrer un prêt.'),
    ('loan.return', 'Enregistrer un retour de prêt.'),
    -- Notifications
    ('notification.send', 'Envoyer une notification.'),
    ('notification.template.manage', 'Gérer les modèles de notification.'),
    -- Documents
    ('document.read', 'Consulter les documents.'),
    ('document.upload', 'Téléverser un document.'),
    ('document.delete', 'Supprimer un document.'),
    -- Rapports
    ('report.read', 'Consulter les rapports.'),
    ('report.export', 'Exporter les rapports.'),
    -- Audit
    ('audit.read', 'Consulter le journal d’audit.')
) AS v(code, description);

-- Rôles globaux SaaS (PRD § 9.2) : totalement séparés des rôles de tenant.
INSERT INTO saas_roles (code, name, description) VALUES
    ('SUPER_ADMIN', 'Super administrateur',
     'Administration de la plateforme SaaS : établissements, plans, abonnements, paramètres et statistiques ; aucun accès métier tenant sans procédure support auditée.'),
    ('SUPER_COMPTABLE', 'Super comptable',
     'Finances de la plateforme SaaS : facturation, revenus, dépenses et rapports ; aucune administration de tenant.');

-- Rôles système de tenant (PRD § 9.2) : fournis prêts à l'emploi, permissions
-- non modifiables par un tenant. `secondary_only = true` pour les quatre rôles
-- réservés au secondaire.
INSERT INTO system_roles (code, name, description, secondary_only) VALUES
    ('PROMOTEUR', 'Promoteur',
     'Direction générale de l’établissement privé : paramètres, académique, personnel, finances, rapports et audit.', false),
    ('DIRECTEUR', 'Directeur',
     'Direction de l’école fondamentale : structure, élèves, personnel, vie scolaire, notes et bulletins.', false),
    ('PREFET_ETUDES', 'Préfet des études',
     'Encadrement académique du secondaire : examens, notes, bulletins et emploi du temps.', true),
    ('DIRECTEUR_ETUDES', 'Directeur des études',
     'Organisation académique du secondaire : structure, classes, matières et emploi du temps.', true),
    ('DIRECTEUR_DISCIPLINES', 'Directeur des disciplines',
     'Discipline et présences du secondaire.', true),
    ('SURVEILLANT', 'Surveillant',
     'Surveillance des présences du secondaire, limitée aux classes affectées.', true),
    ('COMPTABLE', 'Comptable',
     'Finances et paie de l’établissement, sans modification académique.', false),
    ('BIBLIOTHECAIRE', 'Bibliothécaire',
     'Gestion de la bibliothèque, sans accès aux finances.', false),
    ('ENSEIGNANT', 'Enseignant',
     'Saisie des présences, notes et examens, limitée aux classes et matières affectées.', false),
    ('PARENT', 'Parent / Tuteur',
     'Consultation des données de ses enfants uniquement.', false),
    ('ELEVE', 'Élève',
     'Consultation de ses propres données publiées uniquement.', false),
    ('PERSONNEL', 'Personnel',
     'Aucun accès implicite : les permissions proviennent des rôles personnalisés qui lui sont attribués.', false);

-- Matrice rôles de tenant × permissions (permissions de tenant uniquement : la
-- clé étrangère composite et la contrainte `permission_global = false`
-- rejettent toute permission globale SaaS).
--
-- PROMOTEUR : toutes les permissions de tenant (administrateur de
-- l'établissement).
INSERT INTO system_role_permissions (role_code, permission_code)
SELECT 'PROMOTEUR', p.code
FROM permissions p
WHERE NOT p.is_global;

-- DIRECTEUR : fondamental — structure, élèves, personnel, vie scolaire,
-- académique, rapports et audit.
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('DIRECTEUR', 'tenant.settings.read'),
    ('DIRECTEUR', 'tenant.settings.update'),
    ('DIRECTEUR', 'tenant.subscription.read'),
    ('DIRECTEUR', 'academic.year.manage'),
    ('DIRECTEUR', 'academic.structure.manage'),
    ('DIRECTEUR', 'academic.class.read'),
    ('DIRECTEUR', 'academic.class.manage'),
    ('DIRECTEUR', 'academic.subject.manage'),
    ('DIRECTEUR', 'academic.timetable_slot.manage'),
    ('DIRECTEUR', 'user.read'),
    ('DIRECTEUR', 'user.create'),
    ('DIRECTEUR', 'user.update'),
    ('DIRECTEUR', 'user.disable'),
    ('DIRECTEUR', 'user.session.revoke'),
    ('DIRECTEUR', 'role.read'),
    ('DIRECTEUR', 'role.create'),
    ('DIRECTEUR', 'role.update'),
    ('DIRECTEUR', 'role.assign'),
    ('DIRECTEUR', 'employee.read'),
    ('DIRECTEUR', 'employee.create'),
    ('DIRECTEUR', 'employee.update'),
    ('DIRECTEUR', 'employee.archive'),
    ('DIRECTEUR', 'contract.read'),
    ('DIRECTEUR', 'contract.create'),
    ('DIRECTEUR', 'contract.update'),
    ('DIRECTEUR', 'student.read'),
    ('DIRECTEUR', 'student.create'),
    ('DIRECTEUR', 'student.update'),
    ('DIRECTEUR', 'student.archive'),
    ('DIRECTEUR', 'student.restore'),
    ('DIRECTEUR', 'student.medical.read'),
    ('DIRECTEUR', 'enrollment.read'),
    ('DIRECTEUR', 'enrollment.create'),
    ('DIRECTEUR', 'enrollment.update'),
    ('DIRECTEUR', 'enrollment.transfer'),
    ('DIRECTEUR', 'parent.read'),
    ('DIRECTEUR', 'parent.link.manage'),
    ('DIRECTEUR', 'teacher.read'),
    ('DIRECTEUR', 'teacher.manage'),
    ('DIRECTEUR', 'assignment.manage'),
    ('DIRECTEUR', 'attendance.read'),
    ('DIRECTEUR', 'attendance.create'),
    ('DIRECTEUR', 'attendance.update'),
    ('DIRECTEUR', 'attendance.justify'),
    ('DIRECTEUR', 'exam.read'),
    ('DIRECTEUR', 'exam.create'),
    ('DIRECTEUR', 'exam.update'),
    ('DIRECTEUR', 'exam.publish'),
    ('DIRECTEUR', 'grade.read'),
    ('DIRECTEUR', 'grade.create'),
    ('DIRECTEUR', 'grade.update'),
    ('DIRECTEUR', 'grade.publish'),
    ('DIRECTEUR', 'reportcard.read'),
    ('DIRECTEUR', 'reportcard.generate'),
    ('DIRECTEUR', 'reportcard.publish'),
    ('DIRECTEUR', 'reportcard.template.manage'),
    ('DIRECTEUR', 'timetable.read'),
    ('DIRECTEUR', 'timetable.manage'),
    ('DIRECTEUR', 'timetable.publish'),
    ('DIRECTEUR', 'fee.read'),
    ('DIRECTEUR', 'invoice.read'),
    ('DIRECTEUR', 'payment.read'),
    ('DIRECTEUR', 'expense.read'),
    ('DIRECTEUR', 'payroll.read'),
    ('DIRECTEUR', 'payroll.approve'),
    ('DIRECTEUR', 'library.read'),
    ('DIRECTEUR', 'notification.send'),
    ('DIRECTEUR', 'notification.template.manage'),
    ('DIRECTEUR', 'document.read'),
    ('DIRECTEUR', 'document.upload'),
    ('DIRECTEUR', 'document.delete'),
    ('DIRECTEUR', 'report.read'),
    ('DIRECTEUR', 'report.export'),
    ('DIRECTEUR', 'audit.read');

-- PREFET_ETUDES : académique, notes, bulletins, emploi du temps (secondaire).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('PREFET_ETUDES', 'tenant.settings.read'),
    ('PREFET_ETUDES', 'academic.year.manage'),
    ('PREFET_ETUDES', 'academic.structure.manage'),
    ('PREFET_ETUDES', 'academic.class.read'),
    ('PREFET_ETUDES', 'academic.class.manage'),
    ('PREFET_ETUDES', 'academic.subject.manage'),
    ('PREFET_ETUDES', 'academic.timetable_slot.manage'),
    ('PREFET_ETUDES', 'user.read'),
    ('PREFET_ETUDES', 'teacher.read'),
    ('PREFET_ETUDES', 'teacher.manage'),
    ('PREFET_ETUDES', 'assignment.manage'),
    ('PREFET_ETUDES', 'student.read'),
    ('PREFET_ETUDES', 'enrollment.read'),
    ('PREFET_ETUDES', 'parent.read'),
    ('PREFET_ETUDES', 'attendance.read'),
    ('PREFET_ETUDES', 'exam.read'),
    ('PREFET_ETUDES', 'exam.create'),
    ('PREFET_ETUDES', 'exam.update'),
    ('PREFET_ETUDES', 'exam.publish'),
    ('PREFET_ETUDES', 'grade.read'),
    ('PREFET_ETUDES', 'grade.create'),
    ('PREFET_ETUDES', 'grade.update'),
    ('PREFET_ETUDES', 'grade.publish'),
    ('PREFET_ETUDES', 'reportcard.read'),
    ('PREFET_ETUDES', 'reportcard.generate'),
    ('PREFET_ETUDES', 'reportcard.publish'),
    ('PREFET_ETUDES', 'reportcard.template.manage'),
    ('PREFET_ETUDES', 'timetable.read'),
    ('PREFET_ETUDES', 'timetable.manage'),
    ('PREFET_ETUDES', 'timetable.publish'),
    ('PREFET_ETUDES', 'document.read'),
    ('PREFET_ETUDES', 'document.upload'),
    ('PREFET_ETUDES', 'notification.send'),
    ('PREFET_ETUDES', 'report.read'),
    ('PREFET_ETUDES', 'report.export');

-- DIRECTEUR_ETUDES : organisation académique (secondaire).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('DIRECTEUR_ETUDES', 'tenant.settings.read'),
    ('DIRECTEUR_ETUDES', 'academic.year.manage'),
    ('DIRECTEUR_ETUDES', 'academic.structure.manage'),
    ('DIRECTEUR_ETUDES', 'academic.class.read'),
    ('DIRECTEUR_ETUDES', 'academic.class.manage'),
    ('DIRECTEUR_ETUDES', 'academic.subject.manage'),
    ('DIRECTEUR_ETUDES', 'academic.timetable_slot.manage'),
    ('DIRECTEUR_ETUDES', 'teacher.read'),
    ('DIRECTEUR_ETUDES', 'assignment.manage'),
    ('DIRECTEUR_ETUDES', 'student.read'),
    ('DIRECTEUR_ETUDES', 'enrollment.read'),
    ('DIRECTEUR_ETUDES', 'attendance.read'),
    ('DIRECTEUR_ETUDES', 'exam.read'),
    ('DIRECTEUR_ETUDES', 'grade.read'),
    ('DIRECTEUR_ETUDES', 'reportcard.read'),
    ('DIRECTEUR_ETUDES', 'timetable.read'),
    ('DIRECTEUR_ETUDES', 'timetable.manage'),
    ('DIRECTEUR_ETUDES', 'timetable.publish'),
    ('DIRECTEUR_ETUDES', 'document.read'),
    ('DIRECTEUR_ETUDES', 'report.read'),
    ('DIRECTEUR_ETUDES', 'report.export');

-- DIRECTEUR_DISCIPLINES : discipline et présences (secondaire).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('DIRECTEUR_DISCIPLINES', 'academic.class.read'),
    ('DIRECTEUR_DISCIPLINES', 'timetable.read'),
    ('DIRECTEUR_DISCIPLINES', 'student.read'),
    ('DIRECTEUR_DISCIPLINES', 'parent.read'),
    ('DIRECTEUR_DISCIPLINES', 'attendance.read'),
    ('DIRECTEUR_DISCIPLINES', 'attendance.create'),
    ('DIRECTEUR_DISCIPLINES', 'attendance.update'),
    ('DIRECTEUR_DISCIPLINES', 'attendance.justify'),
    ('DIRECTEUR_DISCIPLINES', 'notification.send'),
    ('DIRECTEUR_DISCIPLINES', 'document.read'),
    ('DIRECTEUR_DISCIPLINES', 'document.upload'),
    ('DIRECTEUR_DISCIPLINES', 'report.read'),
    ('DIRECTEUR_DISCIPLINES', 'report.export');

-- SURVEILLANT : présences du secondaire (classes affectées, contexte § 9.3).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('SURVEILLANT', 'academic.class.read'),
    ('SURVEILLANT', 'timetable.read'),
    ('SURVEILLANT', 'student.read'),
    ('SURVEILLANT', 'attendance.read'),
    ('SURVEILLANT', 'attendance.create'),
    ('SURVEILLANT', 'attendance.update'),
    ('SURVEILLANT', 'document.read');

-- COMPTABLE : finances et paie, sans modification académique ni approbation
-- de paie (séparation des duties, § 9.3).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('COMPTABLE', 'tenant.settings.read'),
    ('COMPTABLE', 'tenant.subscription.read'),
    ('COMPTABLE', 'academic.class.read'),
    ('COMPTABLE', 'employee.read'),
    ('COMPTABLE', 'employee.create'),
    ('COMPTABLE', 'employee.update'),
    ('COMPTABLE', 'contract.read'),
    ('COMPTABLE', 'student.read'),
    ('COMPTABLE', 'enrollment.read'),
    ('COMPTABLE', 'parent.read'),
    ('COMPTABLE', 'fee.read'),
    ('COMPTABLE', 'fee.manage'),
    ('COMPTABLE', 'invoice.read'),
    ('COMPTABLE', 'invoice.create'),
    ('COMPTABLE', 'invoice.update'),
    ('COMPTABLE', 'invoice.void'),
    ('COMPTABLE', 'payment.read'),
    ('COMPTABLE', 'payment.create'),
    ('COMPTABLE', 'payment.update'),
    ('COMPTABLE', 'payment.refund'),
    ('COMPTABLE', 'expense.read'),
    ('COMPTABLE', 'expense.manage'),
    ('COMPTABLE', 'exchange_rate.manage'),
    ('COMPTABLE', 'payroll.read'),
    ('COMPTABLE', 'payroll.create'),
    ('COMPTABLE', 'payroll.pay'),
    ('COMPTABLE', 'salary.read'),
    ('COMPTABLE', 'salary.manage'),
    ('COMPTABLE', 'document.read'),
    ('COMPTABLE', 'document.upload'),
    ('COMPTABLE', 'report.read'),
    ('COMPTABLE', 'report.export');

-- BIBLIOTHECAIRE : bibliothèque, sans accès aux finances.
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('BIBLIOTHECAIRE', 'academic.class.read'),
    ('BIBLIOTHECAIRE', 'employee.read'),
    ('BIBLIOTHECAIRE', 'student.read'),
    ('BIBLIOTHECAIRE', 'teacher.read'),
    ('BIBLIOTHECAIRE', 'library.read'),
    ('BIBLIOTHECAIRE', 'library.manage'),
    ('BIBLIOTHECAIRE', 'loan.create'),
    ('BIBLIOTHECAIRE', 'loan.return'),
    ('BIBLIOTHECAIRE', 'document.read'),
    ('BIBLIOTHECAIRE', 'document.upload'),
    ('BIBLIOTHECAIRE', 'report.read');

-- ENSEIGNANT : présences, notes et examens (classes/matières affectées, pas de
-- publication ni d'accès global aux élèves — contexte § 9.3).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('ENSEIGNANT', 'academic.class.read'),
    ('ENSEIGNANT', 'timetable.read'),
    ('ENSEIGNANT', 'student.read'),
    ('ENSEIGNANT', 'attendance.read'),
    ('ENSEIGNANT', 'attendance.create'),
    ('ENSEIGNANT', 'attendance.update'),
    ('ENSEIGNANT', 'exam.read'),
    ('ENSEIGNANT', 'exam.create'),
    ('ENSEIGNANT', 'exam.update'),
    ('ENSEIGNANT', 'grade.read'),
    ('ENSEIGNANT', 'grade.create'),
    ('ENSEIGNANT', 'grade.update'),
    ('ENSEIGNANT', 'reportcard.read'),
    ('ENSEIGNANT', 'library.read'),
    ('ENSEIGNANT', 'document.read'),
    ('ENSEIGNANT', 'document.upload');

-- PARENT : ses enfants uniquement (contexte § 9.3).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('PARENT', 'timetable.read'),
    ('PARENT', 'student.read'),
    ('PARENT', 'enrollment.read'),
    ('PARENT', 'attendance.read'),
    ('PARENT', 'exam.read'),
    ('PARENT', 'grade.read'),
    ('PARENT', 'reportcard.read'),
    ('PARENT', 'fee.read'),
    ('PARENT', 'invoice.read'),
    ('PARENT', 'payment.read'),
    ('PARENT', 'library.read'),
    ('PARENT', 'document.read');

-- ELEVE : lui-même, données publiées uniquement (contexte § 9.3).
INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('ELEVE', 'academic.class.read'),
    ('ELEVE', 'timetable.read'),
    ('ELEVE', 'student.read'),
    ('ELEVE', 'enrollment.read'),
    ('ELEVE', 'attendance.read'),
    ('ELEVE', 'exam.read'),
    ('ELEVE', 'grade.read'),
    ('ELEVE', 'reportcard.read'),
    ('ELEVE', 'library.read'),
    ('ELEVE', 'document.read');

-- PERSONNEL : aucun accès implicite (aucune ligne dans
-- system_role_permissions ; permissions fournies par les rôles personnalisés).

-- Matrice des rôles SaaS × permissions globales (permissions `saas.*`
-- uniquement : la clé étrangère composite et la contrainte
-- `permission_global = true` rejettent toute permission de tenant).
INSERT INTO saas_role_permissions (role_code, permission_code) VALUES
    ('SUPER_ADMIN', 'saas.tenant.read'),
    ('SUPER_ADMIN', 'saas.tenant.approve'),
    ('SUPER_ADMIN', 'saas.tenant.suspend'),
    ('SUPER_ADMIN', 'saas.tenant.archive'),
    ('SUPER_ADMIN', 'saas.plan.manage'),
    ('SUPER_ADMIN', 'saas.subscription.read'),
    ('SUPER_ADMIN', 'saas.subscription.manage'),
    ('SUPER_ADMIN', 'saas.admin.manage'),
    ('SUPER_ADMIN', 'saas.settings.manage'),
    ('SUPER_ADMIN', 'saas.stats.read'),
    ('SUPER_ADMIN', 'saas.support.access'),
    ('SUPER_COMPTABLE', 'saas.subscription.read'),
    ('SUPER_COMPTABLE', 'saas.billing.read'),
    ('SUPER_COMPTABLE', 'saas.billing.manage'),
    ('SUPER_COMPTABLE', 'saas.expense.manage'),
    ('SUPER_COMPTABLE', 'saas.report.export');

CREATE OR REPLACE FUNCTION iam_lister_permissions_tenant()
RETURNS TABLE (
    code text,
    domain text,
    description text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT p.code, p.domain, p.description
    FROM public.permissions p
    WHERE NOT p.is_global
    ORDER BY p.code;
$$;

CREATE OR REPLACE FUNCTION iam_lister_roles_systeme()
RETURNS TABLE (
    role_code text,
    role_name text,
    role_description text,
    secondary_only boolean,
    permission_code text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT r.code,
           r.name,
           r.description,
           r.secondary_only,
           rp.permission_code
    FROM public.system_roles r
    LEFT JOIN public.system_role_permissions rp ON rp.role_code = r.code
    ORDER BY r.code, rp.permission_code;
$$;

REVOKE ALL ON FUNCTION iam_lister_permissions_tenant() FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_lister_roles_systeme() FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_lister_permissions_tenant() TO app_rw;
GRANT EXECUTE ON FUNCTION iam_lister_roles_systeme() TO app_rw;
