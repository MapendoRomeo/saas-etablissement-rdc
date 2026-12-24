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
`audit_matrice::tests` (`backend/crates/api/src/audit_matrice.rs`) :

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
| `iam.login_succeeded` | `user` | `null` / `null` (détails dans `metadata`) | `backend/crates/api/src/auth_tests.rs` — `connexion_verifie_identifiants_et_audite_les_evenements` |
| `iam.login_failed` | `user` | `null` / `null` | `backend/crates/api/src/auth_tests.rs` — `connexion_verifie_identifiants_et_audite_les_evenements` |
| `iam.session_created` | `user` | `null` / `null` | `backend/crates/api/src/auth_session_tests.rs` — `une_seule_appartenance_ouvre_le_tenant_et_emet_des_jetons_verifies` |
| `iam.session_revoked` | `user` | `null` / `null` | `backend/crates/api/src/auth_sessions_tests.rs` — `la_revocation_prend_effet_immediatement_et_est_auditee` |
| `iam.tenant_switch_refused` | `user` | `null` / `null` | `backend/crates/api/src/auth_session_tests.rs` — `bascule_d_etablissement_revoque_l_ancienne_session_et_refuse_les_tenants_non_autorises` |
| `iam.email_verification_sent` | `user` | `null` / `null` | `backend/crates/api/src/email_verification_tests.rs` — `activation_envoie_un_email_de_verification_a_usage_unique_hashe_et_expirant` |
| `iam.email_verified` | `user` | `null` / `null` | `backend/crates/api/src/email_verification_tests.rs` — `activation_envoie_un_email_de_verification_a_usage_unique_hashe_et_expirant` |
| `iam.password_reset_requested` | `user` | `null` / `null` | `backend/crates/api/src/password_reset_tests.rs` — `demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee` |
| `iam.password_reset_completed` | `user` | `null` / `null` | `backend/crates/api/src/password_reset_tests.rs` — `demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee` |
| `iam.mfa_enrollment_started` | `user` | `null` / `null` | `backend/crates/api/src/mfa_tests.rs` — `enrolement_active_le_mfa_affiche_les_codes_de_secours_une_seule_fois_et_bloque_le_rejeu` |
| `iam.mfa_enabled` | `user` | `null` / `null` | `backend/crates/api/src/mfa_tests.rs` — `enrolement_active_le_mfa_affiche_les_codes_de_secours_une_seule_fois_et_bloque_le_rejeu` |
| `iam.mfa_verified` | `user` | `null` / `null` | `backend/crates/api/src/mfa_tests.rs` — `connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi` |
| `iam.mfa_failed` | `user` | `null` / `null` | `backend/crates/api/src/mfa_tests.rs` — `connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi` |
| `iam.step_up_granted` | `user` | `null` / `null` | `backend/crates/api/src/mfa_tests.rs` — `step_up_accepte_mot_de_passe_totp_ou_code_de_secours_et_audite` |
| `iam.step_up_failed` | `user` | `null` / `null` | `backend/crates/api/src/mfa_tests.rs` — `step_up_accepte_mot_de_passe_totp_ou_code_de_secours_et_audite` |
| `iam.user_sessions_revoked` | `tenant_membership` | `null` / `null` | `backend/crates/api/src/utilisateurs_tests.rs` — `cycle_de_vie_utilisateur_desactive_archive_et_audite` |

### 2.2 `invitations` — Invitations et activation de compte

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `iam.invitation_created` | `tenant_invitation` | `null` / `{ status: "pending", role_code, expires_at }` (+ `is_initial_admin: true` et métadonnées masquées pour l'administrateur initial, US-05-01) | `backend/crates/api/src/iam_tests.rs` — `invitation_et_activation_respectent_les_regles_iam` ; `backend/crates/api/src/plateforme_tests.rs` — `provisionnement_tenant_et_administrateur_initial_audites_et_isoles` |
| `iam.invitation_accepted` | `tenant_invitation` | `{ status: "pending" }` / `{ status: "accepted", role_code, user_id, membership_id, account_created, role_assigned, is_initial_admin }` | `backend/crates/api/src/attributions_roles_tests.rs` — `niveaux_d_enseignement_et_acceptation_d_invitation` |

### 2.3 `roles_permissions` — Rôles, permissions et attributions

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `iam.privilege_escalation_refused` | `tenant_invitation` / `custom_role` / `tenant_membership` | `null` / `null` | `backend/crates/api/src/attributions_roles_tests.rs` — `regles_d_attribution_et_anti_escalade` |
| `iam.role_assigned` | `tenant_membership` | `null` / `{ assigned: true, assignment_id, role_kind, role_code, role_name, custom_role_id, scope, scopes, assigned_by }` | `backend/crates/api/src/attributions_roles_tests.rs` — `attribution_et_retrait_de_role_effectifs_immediatement_et_audites` |
| `iam.role_removed` | `tenant_membership` | `{ assigned: true, assignment_id, role_kind, role_code, role_name, custom_role_id, scope, scopes, assigned_by, assigned_at }` / `{ assigned: false }` | `backend/crates/api/src/attributions_roles_tests.rs` — `attribution_et_retrait_de_role_effectifs_immediatement_et_audites` |
| `iam.role_created` | `custom_role` | `null` / `{ code, name, permissions, scopes, active: true }` | `backend/crates/api/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |
| `iam.role_updated` | `custom_role` | `{ code, name, permissions, scopes }` / `{ code, name, permissions, scopes }` | `backend/crates/api/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |
| `iam.role_scope_updated` | `custom_role` | `{ scopes }` / `{ scopes }` | `backend/crates/api/src/roles_personnalises_tests.rs` — `les_modifications_de_portee_sont_auditees_et_contraintes_en_base` |
| `iam.role_activated` | `custom_role` | `{ active }` / `{ active }` | `backend/crates/api/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |
| `iam.role_deactivated` | `custom_role` | `{ active }` / `{ active }` | `backend/crates/api/src/roles_personnalises_tests.rs` — `la_modification_et_les_basculements_sont_audites` |

### 2.4 `suppression_archivage` — Suppression et archivage

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `iam.role_deleted` | `custom_role` | `{ code, name, permissions, scopes }` / `null` | `backend/crates/api/src/roles_personnalises_tests.rs` — `les_modifications_de_portee_sont_auditees_et_contraintes_en_base` |
| `iam.user_deactivated` | `tenant_membership` | `{ status }` / `{ status }` | `backend/crates/api/src/utilisateurs_tests.rs` — `cycle_de_vie_utilisateur_desactive_archive_et_audite` |
| `iam.user_archived` | `tenant_membership` | `{ status }` / `{ status }` | `backend/crates/api/src/utilisateurs_tests.rs` — `cycle_de_vie_utilisateur_desactive_archive_et_audite` |
| `tenant.archived` | `tenant` | `{ status }` / `{ status: "archived", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/api/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |

### 2.5 `configuration_sensible` — Configuration sensible

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `tenant.education_levels_updated` | `tenant` | `{ levels }` / `{ levels }` | `backend/crates/api/src/attributions_roles_tests.rs` — `niveaux_d_enseignement_et_acceptation_d_invitation` |
| `tenant.provisioned` | `tenant` | `null` / `{ code, name, status: "configuration", establishment_type, country, domain }` | `backend/crates/api/src/plateforme_tests.rs` — `provisionnement_tenant_et_administrateur_initial_audites_et_isoles` |
| `tenant.activated` | `tenant` | `{ status }` / `{ status: "active", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/api/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |
| `tenant.suspended` | `tenant` | `{ status }` / `{ status: "suspended", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/api/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |
| `tenant.reactivated` | `tenant` | `{ status }` / `{ status: "active", code, name, establishment_type, country, domain, activated_at, suspended_at, archived_at }` (+ `metadata` : transition, motif, statut avant/après, sessions révoquées) | `backend/crates/api/src/plateforme_tests.rs` — `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` |

### 2.6 `journal_audit` — Journal d'audit et export

| Action | Ressource | Avant / après | Test de référence |
|---|---|---|---|
| `audit.exported` | `audit_journal` | `null` / `null` (filtres et nombre de lignes dans `metadata`) | `backend/crates/api/src/audit_tests.rs` — `journal_d_audit_filtre_par_tenant_et_permission_et_export_audite` |

## 3. Synthèse de couverture

- 36 actions d'audit répertoriées dans `ACTIONS_AUDIT`
  (`backend/crates/api/src/audit_matrice.rs`), toutes instrumentées et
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
   `backend/crates/api/src/audit_matrice.rs`.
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
