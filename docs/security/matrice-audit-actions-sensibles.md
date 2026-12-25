# Matrice et rapport de couverture — Actions sensibles auditées (US-18-02)

> Story : **US-18-02** — Couvrir toutes les actions sensibles (FR-AUD-003,
> PRD § 17, architecture § 13.3 et § 13.4). Tranches livrées par cette story :
> `.a` matrice actions sensibles → événements d'audit, `.b` instrumentation
> des actions sensibles disponibles en V0, `.c` tests de matrice et garde-fou
> CI pour les actions futures, `.d` recette transverse et rapport de
> couverture.
> Références : [`docs/security/journal-audit.md`](journal-audit.md) (modèle
> des entrées, masquage, append-only), stories
> `docs/planning/stories/01-foundation.md` (US-18-02) et
> `docs/planning/stories/02-academic.md` (US-05-01, US-05-02), backlog
> `docs/planning/developer-backlog.md` § 3.2 et § 3.3.
> Dernière mise à jour : 2026-12-24 (US-05-02).

Ce rapport est **vérifié en CI** par les tests unitaires
`audit_matrice::tests` (`backend/crates/socle/src/audit_matrice.rs`) :

- `toute_action_ecrite_dans_le_code_est_repertoriee_dans_la_matrice` :
  tout littéral `iam.*`, `tenant.*` ou `audit.*` présent dans le code source de
  `backend/crates/api/src` doit figurer dans `ACTIONS_AUDIT` ;
- `le_scanner_detecte_une_action_non_repertoriee_et_ignore_les_commentaires` :
  auto-test du scanner de code ;
- `le_rapport_de_couverture_reference_chaque_action_et_categorie` : chaque
  action, fichier de test, catégorie, libellé et vague du registre doit
  apparaître dans ce document (littéral inclus par `include_str!`) ;
- `chaque_action_de_la_matrice_est_couverte_par_un_test_existant` : chaque
  action déclarée doit être vérifiée dans le fichier et la fonction de test
  cités ;
- `le_registre_et_les_categories_sensibles_sont_coherents` : codes uniques et
  valides, catégorie déclarée, catégorie `Instrumentee` ⇒ au moins une action,
  catégorie `Prevue` ⇒ aucune action ;
- `une_action_non_repertoriee_est_refusee` : `verifier_action` accepte toutes
  les actions déclarées et refuse une action inconnue.

À l'exécution, `journal_audit::ecrire_evenement` appelle
`audit_matrice::verifier_action` avant toute insertion : une action non
répertoriée dans la matrice est refusée (erreur `sqlx::Error::Protocol`), donc
jamais écrite dans `audit_events`. Les helpers d'écriture (authentification,
sessions, invitations, rôles, utilisateurs, configuration, export) utilisent
les constantes `ACTION_*` de `audit_matrice.rs` comme source unique des codes.

## 1. Catégories sensibles (FR-AUD-003)

État de couverture à la livraison d'US-18-02 (V0) :

| Code catégorie | Libellé | Référence | Statut | Vague | Stories |
|---|---|---|---|---|---|
| `authentification` | Authentification, sessions et MFA | FR-AUTH, architecture § 13.4 | Instrumentée | V0 | US-02-01 à US-02-08 |
| `invitations` | Invitations et activation de compte | FR-IAM, architecture § 13.4 | Instrumentée | V0 | US-02-01, US-03-05 |
| `roles_permissions` | Rôles, permissions et attributions | FR-AUD-003 (rôles, permissions) | Instrumentée | V0 | US-03-02, US-03-03, US-03-04, US-03-06 |
| `suppression_archivage` | Suppression et archivage | FR-AUD-003 (suppression/archivage) | Instrumentée | V0 | US-03-02, US-03-05, US-05-02 |
| `configuration_sensible` | Configuration sensible | FR-AUD-003 (configuration sensible) | Instrumentée | V0 | US-03-06, US-05-01, US-05-02 ; à compléter par US-06-01, US-11-01, US-12-01, US-13-01, US-13-10, US-14-01 |
| `journal_audit` | Journal d'audit et export | FR-AUD-004, architecture § 13.4 (export massif) | Instrumentée | V0 | US-03-07 |
| `notes` | Notes et résultats | FR-AUD-003 (note) | Prévue | V3A | US-11-03.c, US-11-04, US-12-07 |
| `paiements` | Paiements et encaissements | FR-AUD-003 (paiement) | Prévue | V3B | US-13-04, US-13-05, US-05-05 |
| `remboursements` | Remboursements et annulations | FR-AUD-003 (remboursement) | Prévue | V3B | US-13-08 |
| `salaires` | Salaires et paie | FR-AUD-003 (salaire) | Prévue | V3B | US-14-03, US-14-04, US-14-05.c |
| `publications` | Publications (bulletins, emploi du temps…) | FR-AUD-003 (publication) | Prévue | V2/V3A | US-09-03, US-12-05, US-12-07 |

Les fonctionnalités `notes`, `paiements`, `remboursements`, `salaires` et
`publications` ne sont pas encore livrées en V0 : leurs catégories sont
déclarées `Prévue` sans aucune action. Dès qu'une de ces fonctionnalités est
ajoutée, la garde-fou CI (scan des codes d'action et cohérence du registre)
échoue tant que l'action n'est pas déclarée dans `ACTIONS_AUDIT`, testée et
documentée ici ; la preuve transverse finale est attendue à la porte G5.

## 2. Matrice actions sensibles → événements d'audit (V0)

Toutes les entrées sont écrites par `journal_audit::ecrire_evenement` dans la
transaction `TenantDb` sous RLS (voir `docs/security/journal-audit.md`). Les
valeurs JSON sont masquées avant insertion.

### 2.1 `authentification` — Authentification, sessions et MFA

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `iam.login_succeeded` | `user` | `null` / `null` (détails dans `metadata`) | `backend/crates/socle/src/auth_tests.rs` — `connexion_verifie_identifiants_et_audite_les_evenements` |
| `iam.login_failed` | `user` | `null` / `null` | `backend/crates/socle/src/auth_tests.rs` — `connexion_verifie_identifiants_et_audite_les_evenements` |
| `iam.session_created` | `user` | `null` / `null` | `backend/crates/socle/src/auth_session_tests.rs` — `une_seule_appartenance_ouvre_le_tenant_et_emet_des_jetons_verifies` |
| `iam.session_revoked` | `user` | `null` / `null` | `backend/crates/socle/src/auth_sessions_tests.rs` — `la_revocation_prend_effet_immediatement_et_est_auditee` |
| `iam.tenant_switch_refused` | `user` | `null` / `null` | `backend/crates/socle/src/auth_session_tests.rs` — `bascule_d_etablissement_revoque_l_ancienne_session_et_refuse_les_tenants_non_autorises` |
| `iam.email_verification_sent` | `user` | `null` / `null` | `backend/crates/socle/src/email_verification_tests.rs` — `le_lien_de_verification_est_a_usage_unique_hashe_et_expirant` |
| `iam.email_verified` | `user` | `null` / `null` | `backend/crates/socle/src/email_verification_tests.rs` — `le_lien_de_verification_est_a_usage_unique_hashe_et_expirant` |
| `iam.password_reset_requested` | `user` | `null` / `null` | `backend/crates/socle/src/password_reset_tests.rs` — `demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee` |
| `iam.password_reset_completed` | `user` | `null` / `null` | `backend/crates/socle/src/password_reset_tests.rs` — `demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee` |
| `iam.mfa_enrollment_started` | `user` | `null` / `null` | `backend/crates/socle/src/mfa_tests.rs` — `enrolement_active_le_mfa_affiche_les_codes_de_secours_une_seule_fois_et_bloque_le_rejeu` |
| `iam.mfa_enabled` | `user` | `null` / `null` | `backend/crates/socle/src/mfa_tests.rs` — `enrolement_active_le_mfa_affiche_les_codes_de_secours_une_seule_fois_et_bloque_le_rejeu` |
| `iam.mfa_verified` | `user` | `null` / `null` | `backend/crates/socle/src/mfa_tests.rs` — `connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi` |
| `iam.mfa_failed` | `user` | `null` / `null` | `backend/crates/socle/src/mfa_tests.rs` — `connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi` |
| `iam.step_up_granted` | `user` | `null` / `null` | `backend/crates/socle/src/mfa_tests.rs` — `step_up_accepte_mot_de_passe_totp_ou_code_de_secours_et_audite` |
| `iam.step_up_failed` | `user` | `null` / `null` | `backend/crates/socle/src/mfa_tests.rs` — `step_up_accepte_mot_de_passe_totp_ou_code_de_secours_et_audite` |
| `iam.user_sessions_revoked` | `tenant_membership` | `null` / `null` | `backend/crates/socle/src/utilisateurs_tests.rs` — `cycle_de_vie_utilisateur_desactive_archive_et_audite` |

### 2.2 `invitations` — Invitations et activation de compte

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `iam.invitation_created` | `tenant_invitation` | `null` / `{ status: "pending", role_code, expires_at }` (+ `is_initial_admin: true` et métadonnées masquées pour l'administrateur initial, US-05-01) | `backend/crates/socle/src/iam_tests.rs` — `invitation_et_activation_respectent_les_regles_iam` ; `backend/crates/socle/src/plateforme_tests.rs` — `provisionnement_tenant_et_administrateur_initial_audites_et_isoles` |
| `iam.invitation_accepted` | `tenant_invitation` | `{ status: "pending" }` / `{ status: "accepted", role_code, user_id, membership_id, account_created, role_assigned, is_initial_admin }` | `backend/crates/socle/src/attributions_roles_tests.rs` — `niveaux_d_enseignement_et_acceptation_d_invitation` |

### 2.3 `roles_permissions` — Rôles, permissions et attributions

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `iam.privilege_escalation_refused` | `tenant_invitation` / `custom_role` / `tenant_membership` | `null` / `null` | `backend/crates/socle/src/attributions_roles_tests.rs` — `regles_d_attribution_et_anti_escalade` |
| `iam.role_assigned` | `tenant_membership` | `null` / `{ assigned: true, assignment_id, role_kind, role_code, role_name, custom_role_id, scope, scopes, assigned_by }` | `backend/crates/socle/src/attributions_roles_tests.rs` — `attribution_et_retrait_de_role_effectifs_immediatement_et_audites` |
| `iam.role_removed` | `tenant_membership` | `{ assigned: true, assignment_id, role_kind, role_code, role_name, custom_role_id, scope, scopes, assigned_by, assigned_at }` / `{ assigned: false }` | `backend/crates/socle/src/attributions_roles_tests.rs` — `attribution_et_retrait_de_role_effectifs_immediatement_et_audites` |
| `iam.role_created` | `custom_role` | `null` / `{ code, name, permissions, scopes, active: true }` | `backend/crates/socle/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |
| `iam.role_updated` | `custom_role` | `{ code, name, permissions, scopes }` / `{ code, name, permissions, scopes }` | `backend/crates/socle/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |
| `iam.role_scope_updated` | `custom_role` | `{ scopes }` / `{ scopes }` | `backend/crates/socle/src/roles_personnalises_tests.rs` — `les_modifications_de_portee_sont_auditees_et_contraintes_en_base` |
| `iam.role_activated` | `custom_role` | `{ active }` / `{ active }` | `backend/crates/socle/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |
| `iam.role_deactivated` | `custom_role` | `{ active }` / `{ active }` | `backend/crates/socle/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |
| `iam.platform_access_granted` | `user` | `null` / `null` (rôles dans `metadata`, sans acteur : donné par l'exploitation avec `compte-plateforme`) | `backend/crates/worker/tests/compte_plateforme.rs` — `le_premier_compte_de_la_plateforme_se_cree_sans_mot_de_passe` |
| `iam.platform_access_revoked` | `user` | `null` / `null` (rôles dans `metadata`) | `backend/crates/worker/tests/compte_plateforme.rs` — `le_premier_compte_de_la_plateforme_se_cree_sans_mot_de_passe` |

### 2.4 `suppression_archivage` — Suppression et archivage

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `iam.role_deleted` | `custom_role` | `{ code, name, permissions, scopes }` / `null` | `backend/crates/socle/src/roles_personnalises_tests.rs` — `les_modifications_de_portee_sont_auditees_et_contraintes_en_base` |
| `iam.user_deactivated` | `tenant_membership` | `{ status }` / `{ status }` | `backend/crates/socle/src/utilisateurs_tests.rs` — `cycle_de_vie_utilisateur_desactive_archive_et_audite` |
| `iam.user_archived` | `tenant_membership` | `{ status }` / `{ status }` | `backend/crates/socle/src/utilisateurs_tests.rs` — `cycle_de_vie_utilisateur_desactive_archive_et_audite` |
| `tenant.archived` | `tenant` | `{ status }` / `{ status: "archived", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/socle/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |

### 2.5 `configuration_sensible` — Configuration sensible

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `tenant.education_levels_updated` | `tenant` | `{ levels }` / `{ levels }` | `backend/crates/socle/src/attributions_roles_tests.rs` — `niveaux_d_enseignement_et_acceptation_d_invitation` |
| `tenant.provisioned` | `tenant` | `null` / `{ code, name, status: "configuration", establishment_type, country, domain }` | `backend/crates/socle/src/plateforme_tests.rs` — `provisionnement_tenant_et_administrateur_initial_audites_et_isoles` |
| `tenant.activated` | `tenant` | `{ status }` / `{ status: "active", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/socle/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |
| `tenant.suspended` | `tenant` | `{ status }` / `{ status: "suspended", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/socle/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |
| `tenant.reactivated` | `tenant` | `{ status }` / `{ status: "active", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/socle/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |

### 2.6 `journal_audit` — Journal d'audit et export

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `audit.exported` | `audit_journal` | `null` / `null` (filtres et nombre de lignes dans `metadata`) | `backend/crates/socle/src/audit_tests.rs` — `journal_d_audit_filtre_par_tenant_et_permission_et_export_audite` |

## 3. Synthèse de couverture

- 38 actions d'audit répertoriées dans `ACTIONS_AUDIT`
  (`backend/crates/socle/src/audit_matrice.rs`), toutes instrumentées et
  couvertes par un test de la matrice.
- 6 catégories instrumentées en V0 : `authentification`, `invitations`,
  `roles_permissions`, `suppression_archivage`, `configuration_sensible`,
  `journal_audit`.
- 5 catégories prévues (fonctionnalités futures) : `notes`, `paiements`,
  `remboursements`, `salaires`, `publications`.
- Codes non-action exemptés du scan : `audit.read` et
  `tenant.settings.read` / `tenant.settings.update` (permissions du catalogue
  RBAC, pas des événements d'audit).
- Réserve connue : la catégorie `configuration_sensible` couvre à ce stade
  les niveaux d'enseignement (`tenant.education_levels_updated`), le
  provisionnement d'un établissement (`tenant.provisioned`, US-05-01) et les
  transitions de cycle de vie (`tenant.activated`, `tenant.suspended`,
  `tenant.reactivated`, US-05-02) ; les autres paramètres sensibles (année
  scolaire, périodes, barèmes, paramètres de paie, etc.) seront instrumentés
  par les stories citées (US-06-01, US-11-01, US-12-01, US-13-01, US-13-10,
  US-14-01) et le garde-fou CI imposera leur déclaration ici. La catégorie
  `suppression_archivage` couvre aussi l'archivage d'un établissement
  (`tenant.archived`, US-05-02), qui conserve toutes les données.

## 4. Garde-fou CI et procédure d'ajout

Ajouter une action sensible :

1. Déclarer le code et sa constante `ACTION_*` dans
   `backend/crates/socle/src/audit_matrice.rs`.
2. Ajouter l'entrée correspondante dans `ACTIONS_AUDIT` (catégorie, libellé,
   fichier et nom exact du test qui vérifie l'événement).
3. Utiliser la constante `ACTION_*` dans le code d'écriture (jamais un
   littéral `iam.*`/`tenant.*`/`audit.*` ailleurs que dans la matrice, sous
   peine d'échec du scanner).
4. Ajouter le test d'audit (souvent un test PostgreSQL `#[ignore]` exécuté en
   CI avec `--include-ignored`) qui vérifie l'événement dans `audit_events`.
5. Compléter ce rapport : section de la catégorie, vérification de l'action,
   et mettre à jour le statut de la catégorie si elle était `Prévue`.
6. Si la catégorie est nouvelle, l'ajouter à `CategorieAudit`,
   `CATEGORIES_SENSIBLES` et § 1 de ce rapport.

La CI échoue si une action est écrite en code sans être répertoriée, si une
action répertoriée n'a pas de test existant ou n'est pas citée dans ce
rapport, ou si une catégorie `Prévue` porte déjà une action.

## 5. Limites

- Le scanner de code analyse les littéraux chaîne des fichiers `.rs` de
  `backend/crates/api/src` (hors commentaires et hors `audit_matrice.rs`) ;
  il ne détecte pas un code d'action construit dynamiquement à l'exécution,
  mais `journal_audit::ecrire_evenement` refuse alors l'écriture à l'exécution.
- Les catégories prévues ci-dessus restent à instrumenter au fil des stories
  produit ; la recette transverse finale est planifiée à la porte G5.
- Le détail des garanties d'immuabilité, de masquage et d'indexation reste
  décrit dans [`docs/security/journal-audit.md`](journal-audit.md).

## Actions des modules métier

Registre : `backend/crates/socle/src/audit_modules.rs`. La CI vérifie que toute action
auditée par un module y est déclarée, qu'un test du module l'exerce et qu'elle figure
ci-dessous.

Catégories ajoutées : `scolarite` (Structure, élèves, inscriptions et emploi du temps),
`presences` (Présences et synchronisation), `personnel` (Personnel, contrats et affectations), `donnees_sensibles` (Données médicales), `finances` (Taux, frais, remises et factures), `documents` (Documents et fichiers), `plateforme` (Abonnements, facturation SaaS et accès support) ; vagues V1, V1/V2, V1/V3B, V2, V2/V4 et V3B.

| Module | Action | Libellé |
|---|---|---|
| `module-tenant` | `school.updated` | Identité de l'école modifiée |
| `module-tenant` | `school.logo_updated` | Logo de l'école modifié |
| `module-tenant` | `school.signature_updated` | Signature de l'école modifiée |
| `module-tenant` | `campus.created` | Campus créé |
| `module-tenant` | `campus.updated` | Campus modifié |
| `module-tenant` | `academic_year.created` | Année scolaire créée |
| `module-tenant` | `academic_year.updated` | Année scolaire modifiée |
| `module-tenant` | `academic_year.activated` | Année scolaire activée |
| `module-tenant` | `academic_year.closed` | Année scolaire clôturée |
| `module-tenant` | `academic_year.reopened` | Année scolaire rouverte |
| `module-tenant` | `period.created` | Période créée |
| `module-tenant` | `period.updated` | Période modifiée |
| `module-tenant` | `period.deleted` | Période supprimée |
| `module-tenant` | `period.status_changed` | Statut de période changé |
| `module-tenant` | `numbering.updated` | Numérotation modifiée |
| `module-academic` | `academic.structure_initialized` | Structure pédagogique initialisée |
| `module-academic` | `academic.cycle_saved` | Cycle enregistré |
| `module-academic` | `academic.grade_saved` | Grade enregistré |
| `module-academic` | `academic.section_saved` | Section enregistrée |
| `module-academic` | `academic.class_created` | Classe créée |
| `module-academic` | `academic.class_updated` | Classe modifiée |
| `module-academic` | `academic.class_archived` | Classe archivée |
| `module-academic` | `academic.subject_saved` | Matière enregistrée |
| `module-academic` | `academic.offering_saved` | Offre de matière enregistrée |
| `module-academic` | `academic.offering_removed` | Offre de matière retirée |
| `module-academic` | `academic.class_subject_saved` | Cours de classe enregistré |
| `module-academic` | `academic.class_subject_deactivated` | Cours de classe désactivé |
| `module-people` | `student.created` | Élève créé |
| `module-people` | `student.updated` | Élève modifié |
| `module-people` | `student.archived` | Élève archivé |
| `module-people` | `student.restored` | Élève restauré |
| `module-people` | `guardian.created` | Tuteur créé |
| `module-people` | `guardian.updated` | Tuteur modifié |
| `module-people` | `guardian.linked` | Tuteur lié à un élève |
| `module-people` | `guardian.unlinked` | Lien tuteur-élève terminé |
| `module-people` | `guardian.verified` | Lien tuteur-élève vérifié |
| `module-people` | `person.account_linked` | Personne rattachée à un compte |
| `module-people` | `enrollment.created` | Inscription créée |
| `module-people` | `enrollment.class_changed` | Changement de classe |
| `module-people` | `enrollment.transferred` | Élève transféré |
| `module-people` | `enrollment.withdrawn` | Inscription retirée |
| `module-people` | `enrollment.completed` | Inscription terminée |
| `module-people` | `student.medical_read` | Dossier médical consulté |
| `module-people` | `student.medical_updated` | Dossier médical modifié |
| `module-staff` | `employee.created` | Employé créé |
| `module-staff` | `employee.updated` | Employé modifié |
| `module-staff` | `employee.status_changed` | Statut d'employé changé |
| `module-staff` | `employee.archived` | Employé archivé |
| `module-staff` | `teacher.saved` | Profil enseignant enregistré |
| `module-staff` | `contract_type.saved` | Type de contrat enregistré |
| `module-staff` | `contract.created` | Contrat créé |
| `module-staff` | `contract.updated` | Contrat modifié |
| `module-staff` | `contract.activated` | Contrat activé |
| `module-staff` | `contract.ended` | Contrat terminé |
| `module-staff` | `assignment.homeroom_set` | Titulaire désigné |
| `module-staff` | `assignment.homeroom_ended` | Titulariat terminé |
| `module-staff` | `assignment.course_set` | Cours affecté |
| `module-staff` | `assignment.course_ended` | Affectation terminée |
| `module-staff` | `salary.revised` | Salaire révisé |
| `module-timetable` | `room.saved` | Salle enregistrée |
| `module-timetable` | `time_slot.saved` | Créneau enregistré |
| `module-timetable` | `time_slot.deleted` | Créneau supprimé |
| `module-timetable` | `timetable.entry_saved` | Cours planifié |
| `module-timetable` | `timetable.entry_deleted` | Cours retiré de l'emploi du temps |
| `module-timetable` | `timetable.published` | Emploi du temps publié |
| `module-attendance` | `attendance.session_opened` | Appel ouvert |
| `module-attendance` | `attendance.recorded` | Présences saisies |
| `module-attendance` | `attendance.submitted` | Appel validé |
| `module-attendance` | `attendance.corrected` | Présence corrigée |
| `module-attendance` | `attendance.locked` | Feuille d'appel verrouillée |
| `module-attendance` | `attendance.justification_submitted` | Justificatif déposé |
| `module-attendance` | `attendance.justification_reviewed` | Justificatif traité |
| `module-assessment` | `grading.category_saved` | Catégorie d'évaluation enregistrée |
| `module-assessment` | `grading.scheme_saved` | Barème enregistré |
| `module-assessment` | `grading.appreciation_saved` | Appréciations enregistrées |
| `module-assessment` | `grading.decision_rule_saved` | Règle de décision enregistrée |
| `module-assessment` | `evaluation.created` | Évaluation créée |
| `module-assessment` | `evaluation.updated` | Évaluation modifiée |
| `module-assessment` | `evaluation.deleted` | Évaluation supprimée |
| `module-assessment` | `evaluation.published` | Notes publiées |
| `module-assessment` | `mark.recorded` | Notes saisies |
| `module-assessment` | `mark.corrected` | Note corrigée |
| `module-assessment` | `result.computed` | Résultats calculés |
| `module-reportcard` | `reportcard.template_saved` | Modèle de bulletin enregistré |
| `module-reportcard` | `reportcard.generated` | Bulletins générés |
| `module-reportcard` | `reportcard.reviewed` | Bulletin contrôlé |
| `module-reportcard` | `reportcard.published` | Bulletins publiés |
| `module-reportcard` | `reportcard.amended` | Bulletin corrigé par avenant |
| `module-reportcard` | `reportcard.viewed` | Bulletin consulté à l'écran |
| `module-reportcard` | `reportcard.downloaded` | Bulletin téléchargé |
| `module-reportcard` | `reportcard.appraised` | Conduite et application saisies |
| `module-finance` | `exchange_rate.entered` | Taux de change saisi |
| `module-finance` | `exchange_rate.validated` | Taux de change validé |
| `module-finance` | `fee.created` | Frais créé |
| `module-finance` | `fee.updated` | Frais modifié |
| `module-finance` | `fee.archived` | Frais archivé |
| `module-finance` | `discount.requested` | Remise demandée |
| `module-finance` | `discount.approved` | Remise approuvée |
| `module-finance` | `discount.rejected` | Remise refusée |
| `module-finance` | `invoice.created` | Facture créée |
| `module-finance` | `invoice.issued` | Facture émise |
| `module-finance` | `invoice.voided` | Facture annulée |
| `module-finance` | `credit_note.issued` | Avoir émis |
| `module-finance` | `credit_note.downloaded` | Avoir téléchargé |
| `module-finance` | `payment_plan.granted` | Échéancier accordé |
| `module-finance` | `payment_plan.removed` | Échéancier retiré |
| `module-finance` | `invoice.downloaded` | Facture téléchargée |
| `module-cash` | `payment_method.saved` | Mode de paiement enregistré |
| `module-cash` | `cash_register.saved` | Caisse enregistrée |
| `module-cash` | `cash_session.opened` | Caisse ouverte |
| `module-cash` | `cash_session.closed` | Caisse clôturée |
| `module-cash` | `payment.recorded` | Paiement encaissé |
| `module-cash` | `payment.reversed` | Paiement annulé |
| `module-cash` | `expense_category.saved` | Catégorie de dépense enregistrée |
| `module-cash` | `expense.created` | Dépense créée |
| `module-cash` | `expense.submitted` | Dépense soumise |
| `module-cash` | `expense.approved` | Dépense approuvée |
| `module-cash` | `expense.rejected` | Dépense refusée |
| `module-cash` | `expense.paid` | Dépense payée |
| `module-cash` | `receipt.downloaded` | Reçu téléchargé |
| `module-cash` | `expense.updated` | Dépense modifiée |
| `module-cash` | `expense.reversed` | Dépense contre-passée |
| `module-cash` | `credit.allocated` | Crédit affecté à des factures |
| `module-cash` | `refund.requested` | Remboursement demandé |
| `module-cash` | `refund.approved` | Remboursement approuvé |
| `module-cash` | `refund.rejected` | Remboursement refusé |
| `module-cash` | `refund.paid` | Remboursement versé |
| `module-payroll` | `payroll.component_saved` | Rubrique de paie enregistrée |
| `module-payroll` | `payroll.contract_component_saved` | Rubrique de contrat enregistrée |
| `module-payroll` | `payroll.advance_requested` | Avance demandée |
| `module-payroll` | `payroll.advance_approved` | Avance approuvée |
| `module-payroll` | `payroll.advance_cancelled` | Avance annulée |
| `module-payroll` | `payroll.advance_repaid` | Avance remboursée |
| `module-payroll` | `payroll.variable_saved` | Absence ou heures enregistrées |
| `module-payroll` | `payroll.variable_deleted` | Absence ou heures retirées |
| `module-payroll` | `payroll.run_created` | Cycle de paie créé |
| `module-payroll` | `payroll.run_calculated` | Paie calculée |
| `module-payroll` | `payroll.run_approved` | Paie approuvée |
| `module-payroll` | `payroll.run_paid` | Paie versée |
| `module-payroll` | `payroll.run_cancelled` | Cycle de paie annulé |
| `module-payroll` | `payroll.payslip_paid` | Salaire versé |
| `module-payroll` | `payroll.payslip_payment_failed` | Virement de salaire non abouti |
| `module-payroll` | `payslip.downloaded` | Fiche de paie téléchargée |
| `module-document` | `document.upload_requested` | Téléversement demandé |
| `module-document` | `document.uploaded` | Document reçu |
| `module-document` | `document.scanned` | Document analysé |
| `module-document` | `document.downloaded` | Document téléchargé |
| `module-document` | `document.deleted` | Document supprimé |
| `module-notification` | `notification.sent` | Annonce envoyée |
| `module-notification` | `notification.preferences_updated` | Préférences de notification modifiées |
| `module-notification` | `notification.device_registered` | Téléphone inscrit aux notifications |
| `module-notification` | `notification.device_removed` | Téléphone retiré des notifications |
| `module-reporting` | `report.exported` | Rapport exporté |
| `module-reporting` | `report.export_requested` | Export demandé |
| `module-reporting` | `report.export_downloaded` | Export téléchargé |
| `module-platform` | `subscription.plan_saved` | Plan d'abonnement enregistré |
| `module-platform` | `subscription.created` | Abonnement créé |
| `module-platform` | `subscription.changed` | Abonnement modifié |
| `module-platform` | `subscription.suspended` | Abonnement suspendu |
| `module-platform` | `subscription.reactivated` | Abonnement réactivé |
| `module-platform` | `saas_invoice.issued` | Facture SaaS émise |
| `module-platform` | `saas_invoice.paid` | Facture SaaS réglée |
| `module-platform` | `support.access_granted` | Accès support accordé |
| `module-platform` | `support.access_revoked` | Accès support révoqué |
| `module-platform` | `saas_invoice.credited` | Avoir SaaS émis |
| `module-platform` | `saas_rate.entered` | Taux de change de la plateforme saisi |
| `module-platform` | `support.access_requested` | Accès support demandé |
| `module-platform` | `support.access_refused` | Accès support refusé |
| `module-platform` | `support.access_used` | Données consultées par le support |
| `module-family` | `family.report_cards_read` | Bulletins consultés par la famille |
| `module-family` | `family.finance_read` | Situation financière consultée par la famille |
| `module-sync` | `sync.conflict_resolved` | Conflit de synchronisation résolu |
