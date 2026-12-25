# État d'avancement du MVP

**Date** : 25 décembre 2026.
**Code examiné** : branche `feat/refonte-produit`, commit `ed541af`, poussé sur GitHub ([pull request 41](https://github.com/MapendoRomeo/saas-etablissement-rdc/pull/41)). Les modifications non commitées ne sont pas comptées.

**Méthode**
1. Les critères d'acceptation des 140 stories P0 (704 points) ont été comparés un par un au code : route, table, écran ou test nommé.
2. « Faite » : chaque critère a une preuve. « Partielle » : au moins un critère manque ou reste non vérifié. « Absente » : aucun critère n'est satisfait.
3. Un premier bilan portait sur le commit `fa62a26`. Sept commits ont suivi. Seules les 48 stories alors « Partielle » ou « Absente » ont été rejugées, sur `ed541af`. Les 92 autres gardent leur premier jugement : elles n'ont pas été relues, alors que le code a beaucoup changé.
4. Aucun test n'a été lancé pour ce bilan ; les résultats cités viennent de la CI GitHub.

## 1. L'essentiel

**99 stories sur 140 sont faites, soit 490 points sur 704 (70 %).** 35 sont partielles (190 points) et 6 absentes (24 points).

Depuis le premier bilan, sept stories sont passées à « Faite » : US-05-03, US-07-04, US-12-03, US-12-05, US-12-08, US-16-02 et US-21-09. Pour US-12-03, le code n'a pas changé : c'est le critère de la story qui a été corrigé pour suivre le PRD.

Le MVP ne peut pas encore être mis en service : rien n'a été déployé, et 41 stories restent à terminer.

| Pour terminer ces 41 stories | Stories | Points |
|---|---:|---:|
| Il faut un élément extérieur (§ 3.1 à 3.6) | 17 | 95 |
| Il suffit d'une décision de votre part (§ 3.7) | 8 | 40 |
| Il reste du travail dans le dépôt (§ 4) | 16 | 79 |

Les 17 premières ne peuvent pas être closes aujourd'hui, même en écrivant tout le code possible.

« Faite » ne veut dire ni « en service », ni « essayée par un utilisateur ».

### Totaux par epic

| Epic | Faites | Partielles | Absentes | Points faits | Points partiels | Points absents | Total |
|---|---:|---:|---:|---:|---:|---:|---:|
| E-01 Socle technique et mise en ligne | 4 | 2 | 0 | 17 | 10 | 0 | 6 stories, 27 points |
| E-02 Comptes, connexion et sessions | 8 | 0 | 0 | 31 | 0 | 0 | 8 stories, 31 points |
| E-03 Rôles et droits d'accès | 7 | 0 | 0 | 32 | 0 | 0 | 7 stories, 32 points |
| E-04 Cloisonnement entre établissements | 5 | 0 | 0 | 41 | 0 | 0 | 5 stories, 41 points |
| E-05 Plateforme et abonnements | 6 | 0 | 0 | 30 | 0 | 0 | 6 stories, 30 points |
| E-06 Configuration de l'école | 8 | 1 | 0 | 28 | 2 | 0 | 9 stories, 30 points |
| E-07 Élèves et familles | 6 | 0 | 0 | 27 | 0 | 0 | 6 stories, 27 points |
| E-08 Personnel | 6 | 0 | 0 | 24 | 0 | 0 | 6 stories, 24 points |
| E-09 Emploi du temps et salles | 2 | 1 | 0 | 7 | 5 | 0 | 3 stories, 12 points |
| E-10 Présences | 3 | 0 | 0 | 15 | 0 | 0 | 3 stories, 15 points |
| E-11 Évaluations et notes | 6 | 0 | 0 | 38 | 0 | 0 | 6 stories, 38 points |
| E-12 Bulletins | 7 | 1 | 0 | 43 | 5 | 0 | 8 stories, 48 points |
| E-13 Finances de l'école | 5 | 5 | 0 | 25 | 25 | 0 | 10 stories, 50 points |
| E-14 Paie | 1 | 6 | 0 | 5 | 46 | 0 | 7 stories, 51 points |
| E-15 Documents | 3 | 1 | 0 | 12 | 5 | 0 | 4 stories, 17 points |
| E-16 Notifications | 2 | 1 | 0 | 10 | 5 | 0 | 3 stories, 15 points |
| E-17 Tableaux de bord et rapports | 4 | 1 | 0 | 20 | 5 | 0 | 5 stories, 25 points |
| E-18 Journal d'audit | 4 | 0 | 0 | 25 | 0 | 0 | 4 stories, 25 points |
| E-19 Site : charte, navigation, accessibilité | 0 | 5 | 0 | 0 | 27 | 0 | 5 stories, 27 points |
| E-20 Synchronisation hors ligne | 4 | 1 | 0 | 20 | 5 | 0 | 5 stories, 25 points |
| E-21 Application Android | 4 | 4 | 1 | 20 | 20 | 2 | 9 stories, 42 points |
| E-22 Application iPhone | 4 | 4 | 1 | 20 | 20 | 2 | 9 stories, 42 points |
| E-25 Préparation de la production | 0 | 2 | 4 | 0 | 10 | 20 | 6 stories, 30 points |
| **Total** | **99** | **35** | **6** | **490** | **190** | **24** | **140 stories, 704 points** |

Les epics E-23 (import) et E-24 (bibliothèque) ne font pas partie du MVP.

### Derniers résultats des vérifications automatiques

| Partie | Résultat | Portée |
|---|---|---|
| Serveur | @@CI@@ | CI, tâche `backend` : règles de code, tests unitaires, tests sur un vrai PostgreSQL |
| iPhone | @@CI@@ | CI, tâche `ios` : compilation et tests sur simulateur |
| Site | @@CI@@ | CI, tâche `web` : règles de code, types, tests unitaires, construction |
| Android | @@CI@@ | CI, tâche `android` : compilation, tests unitaires et tests d'écrans, contrôle du code |
| Parcours dans un vrai navigateur | 15 réussis sur 17 | CI du commit `ed541af`, tâche `e2e` : vraie API, école de démonstration. Les deux échecs sont ceux de l'audit d'accessibilité (US-19-05) |
| Staging | 22 déploiements échoués, aucun réussi ; 6 sauvegardes planifiées, 6 échecs | GitHub Actions |

## 2. Détail par epic

Les chemins du serveur partent de `backend/crates/`, sauf mention contraire. Les noms de tests décrivent le comportement vérifié ; ceux du serveur et de l'iPhone cités ici ont tous réussi en CI sur `ed541af`. Dans la dernière colonne : « À faire » relève du dépôt, « À décider » attend votre accord, « Extérieur » dépend d'un tiers ou d'un matériel.

### E-01 : Socle technique et mise en ligne

4 faites, 2 partielles. 17 points acquis sur 27.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| EN-01-01 | 5 | Environnement local reproductible | Faite | `les_migrations_creent_le_socle_et_sont_idempotentes` (`worker/tests/migrations_integration.rs`) ; `docker-compose.yml` ; `worker/src/bin/seed-demo.rs` ; `docs/runbooks/dev-setup.md` | — |
| EN-01-02 | 5 | Contrôles automatiques (CI) | Faite | `.github/workflows/ci.yml` ; branche `main` protégée, dix vérifications obligatoires (lu sur GitHub le 25/12) | — |
| EN-01-03 | 5 | Déploiement staging et migrations | **Partielle** | `.github/workflows/deploy-staging.yml` ; route `GET /version` (`socle/src/lib.rs:133`) | Extérieur : pas d'identifiants AWS. Aucun déploiement n'a réussi (22 échecs, 7 ignorés) ; le retour arrière n'a donc jamais été démontré. À faire : décrire l'infrastructure (aucun fichier Terraform dans le dépôt) ; réafficher la version déployée dans le site (`web/src/lib/version.ts:8` n'est plus appelé). |
| EN-01-04 | 5 | Observabilité et contrôles de santé | Faite | `chaque_requete_porte_request_id_et_trace_id`, `les_logs_json_excluent_secrets_et_pii` (`socle/src/lib.rs`) ; routes `/health/live`, `/health/ready`, `/metrics` | — |
| EN-01-05 | 2 | Secrets externalisés, images sécurisées | Faite | CI : tâches `secrets`, `dependencies` et `images` réussies sur `fa62a26` | — |
| EN-01-06 | 5 | Sauvegarde et restauration initiales | **Partielle** | CI : tâche `backup-restore` réussie ; `scripts/backup/` ; `docs/runbooks/backup-restore.md` | Extérieur : pas d'identifiants AWS. Aucune restauration en staging (journal du runbook, § 10, vide) ; les six sauvegardes planifiées ont échoué, l'alerte d'échec aussi. |

### E-02 : Comptes, connexion et sessions

8 faites. 31 points acquis sur 31.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-02-01 | 5 | Créer un compte et une appartenance | Faite | `invitation_et_activation_respectent_les_regles_iam` (`socle/src/iam_tests.rs`) | — |
| US-02-02 | 5 | Se connecter par e-mail et mot de passe | Faite | `connexion_verifie_identifiants_et_audite_les_evenements`, `connexion_limite_les_tentatives_avec_un_delai_progressif` (`socle/src/auth_tests.rs`) | — |
| US-02-03 | 2 | Vérifier l'e-mail et activer le compte | Faite | `activation_envoie_un_email_de_verification_a_usage_unique_hashe_et_expirant` (`socle/src/email_verification_tests.rs`) | Critères satisfaits. En service, aucun e-mail ne part sans fournisseur (§ 3.6). |
| US-02-04 | 5 | Choisir et changer d'établissement | Faite | `plusieurs_appartenances_exigent_le_choix_puis_reverifient_l_autorisation` (`socle/src/auth_session_tests.rs`) | — |
| US-02-05 | 5 | Prolonger et révoquer une session | Faite | `la_reutilisation_d_un_ancien_jeton_revoque_la_famille_et_est_auditee` (`socle/src/auth_refresh_tests.rs`) | — |
| US-02-06 | 2 | Lister et révoquer ses appareils | Faite | `la_revocation_prend_effet_immediatement_et_est_auditee` (`socle/src/auth_sessions_tests.rs`) | — |
| US-02-07 | 2 | Réinitialiser un mot de passe oublié | Faite | `demande_generique_jeton_usage_unique_hashe_expirant_et_reinitialisation_auditee` (`socle/src/password_reset_tests.rs`) | Critères satisfaits. En service, aucun e-mail ne part sans fournisseur (§ 3.6). |
| US-02-08 | 5 | Double authentification (TOTP) | Faite | `connexion_mfa_verifie_code_totp_ou_code_de_secours_et_consomme_le_defi`, `les_roles_sensibles_sans_mfa_imposent_l_enrolement_et_la_connexion_se_poursuit` (`socle/src/mfa_tests.rs`) | — |

### E-03 : Rôles et droits d'accès

7 faites. 32 points acquis sur 32.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-03-01 | 5 | Catalogue de permissions et rôles système | Faite | `les_roles_systeme_et_saas_sont_fournis_avec_la_matrice_attendue` (`socle/src/roles_tests.rs`) | — |
| US-03-02 | 5 | Créer un rôle personnalisé | Faite | `un_role_personnalise_combine_uniquement_des_permissions_de_tenant` (`socle/src/roles_personnalises_tests.rs`) | — |
| US-03-03 | 5 | Limiter un rôle à une portée | Faite | `la_portee_d_un_role_cible_les_six_types_et_filtre_les_listes` (`socle/src/roles_personnalises_tests.rs`) | Critères satisfaits. Peu pratique : la classe ou le campus visé se saisit par identifiant technique, pas dans une liste (`web/src/features/roles/editeur-role-personnalise.tsx:894`). |
| US-03-04 | 5 | Empêcher l'escalade de privilèges | Faite | `regles_d_attribution_et_anti_escalade` (`socle/src/attributions_roles_tests.rs`) ; `iam/src/escalade.rs` | — |
| US-03-05 | 5 | Inviter, désactiver, archiver un utilisateur | Faite | `cycle_de_vie_utilisateur_desactive_archive_et_audite`, `dernier_administrateur_actif_est_protege` (`socle/src/utilisateurs_tests.rs`) | — |
| US-03-06 | 5 | Attribuer et retirer un rôle | Faite | `attribution_et_retrait_de_role_effectifs_immediatement_et_audites` (`socle/src/attributions_roles_tests.rs`) | Critères satisfaits. Même saisie par identifiant technique (`web/src/features/utilisateurs/dialogue-attribution-role.tsx:601`). |
| US-03-07 | 2 | Consulter les changements d'accès | Faite | `journal_d_audit_filtre_par_tenant_et_permission_et_export_audite` (`socle/src/audit_tests.rs`) | — |

### E-04 : Cloisonnement entre établissements

5 faites. 41 points acquis sur 41.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-04-01 | 13 | Cloisonnement en base de données (RLS) | Faite | `le_contexte_tenant_transactionnel_et_la_rls_sont_garantis` (`tenant-db/tests/tenant_isolation_integration.rs`) | — |
| US-04-02 | 5 | Références internes à l'établissement | Faite | `une_reference_vers_un_autre_etablissement_est_structurellement_refusee` (`socle/src/isolation_modules_tests.rs`) | — |
| US-04-03 | 13 | Tests de cloisonnement croisé | Faite | `la_suite_d_isolation_croisee_bloque_les_acces_inter_tenant` (`tenant-db/tests/cross_tenant_isolation.rs`), `aucune_table_metier_ne_fuit_vers_un_autre_etablissement` (`socle/src/isolation_modules_tests.rs`) | — |
| US-04-04 | 5 | Isoler caches, fichiers et tâches | Faite | `la_suite_d_isolation_des_infrastructures_isole_cache_stockage_et_jobs` (`tenant-db/tests/infrastructure_isolation.rs`) | — |
| US-04-05 | 5 | Garde-fous réseau | Faite | `le_depassement_renvoie_429_avec_retry_after_et_est_observe`, `les_entetes_de_securite_sont_presents_et_hsts_seulement_en_https` (`socle/src/garde_fous_tests.rs`) | — |

### E-05 : Plateforme et abonnements

6 faites. 30 points acquis sur 30.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-05-01 | 5 | Créer un établissement et son administrateur | Faite | `provisionnement_tenant_et_administrateur_initial_audites_et_isoles` (`socle/src/plateforme_tests.rs`) | — |
| US-05-02 | 5 | Suspendre, réactiver, archiver | Faite | `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` (`socle/src/plateforme_tests.rs`) | — |
| US-05-03 | 5 | Plans et modules souscrits | Faite | `un_module_non_souscrit_est_ferme_dans_l_application_servie`, `la_synchronisation_ne_contourne_pas_l_abonnement` (`api/tests/assemblage.rs`) ; `changer_d_offre_garde_les_factures_et_l_historique` (`module-platform/tests/abonnements/mod.rs`) ; « retire les modules que l'abonnement ne comprend pas » (`web/tests/unit/navigation-plan.test.ts`) | Critères satisfaits. Sans abonnement enregistré, rien n'est fermé. Sur le site, deux onglets restent visibles quand leur module est fermé : Présences dans la fiche de l'élève, Documents dans le dossier d'un enfant ; le serveur les refuse. Pour les applications, voir US-21-03 et US-22-03. |
| US-05-04 | 5 | Abonnements et échéances | Faite | `un_impaye_passe_par_la_grace_puis_suspend_et_le_reglement_retablit` (`module-platform/tests/abonnements/mod.rs`) ; `la_boucle_envoie_clot_reprend_et_s_arrete_proprement` (`worker/tests/boucle.rs`) | — |
| US-05-05 | 5 | Facturer et encaisser un établissement | Faite | `une_facture_se_corrige_par_un_avoir_jamais_autrement`, `un_reglement_n_est_enregistre_qu_une_fois` (`module-platform/tests/factures/mod.rs`) | — |
| US-05-06 | 5 | Accès support tracé | Faite | `un_acces_support_s_autorise_se_trace_et_se_revoque` (`module-platform/tests/support/mod.rs`) | — |

### E-06 : Configuration de l'école

8 faites, 1 partielle. 28 points acquis sur 30.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-06-01 | 2 | Identité de l'établissement | **Partielle** | `l_identite_se_cree_puis_se_modifie_avec_sa_version` (`module-tenant/tests/api.rs`) | À faire : logo et signatures. Le formulaire et l'API ne les acceptent pas (`module-tenant/src/ecole.rs:83`) ; la colonne `logo_document_id` (`backend/migrations/0021_etablissement_structure.sql:19`) n'est jamais remplie ; aucun document imprimé ne porte de logo. |
| US-06-02 | 2 | Campus et annexes | Faite | `les_campus_gardent_un_principal_et_un_code_unique`, `un_campus_occupe_ne_se_desactive_pas` (`module-tenant/tests/api.rs`) | — |
| US-06-03 | 5 | Années scolaires et périodes | Faite | `une_annee_se_cree_avec_deux_semestres_de_deux_periodes`, `une_seule_annee_est_active_a_la_fois` (`module-tenant/tests/api.rs`) | — |
| US-06-04 | 5 | Niveaux, cycles et grades | Faite | `un_grade_garde_son_niveau_et_ses_sections_utilisees` (`module-academic/tests/api/structure.rs`) | — |
| US-06-05 | 2 | Sections | Faite | `une_section_se_rattache_a_des_grades_et_porte_un_nom_unique` (`module-academic/tests/api/structure.rs`) | — |
| US-06-06 | 5 | Classes | Faite | `une_classe_est_unique_par_annee_grade_section_et_parallele`, `la_liste_donne_effectif_et_titulaire_et_se_filtre` (`module-academic/tests/api/classes.rs`) | — |
| US-06-07 | 2 | Matières | Faite | `une_matiere_a_un_code_unique_et_se_desactive` (`module-academic/tests/api/structure.rs`) | — |
| US-06-08 | 5 | Matières par grade | Faite | `l_offre_se_remplace_et_garde_les_cours_des_classes`, `les_doublons_et_les_valeurs_invalides_sont_rejetes` (`module-academic/tests/api/offres.rs`) | — |
| US-06-09 | 2 | Numérotations | Faite | `un_nouveau_format_ne_vaut_que_pour_les_numeros_a_venir` (`module-tenant/tests/api.rs`) | — |

### E-07 : Élèves et familles

6 faites. 27 points acquis sur 27.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-07-01 | 5 | Créer un élève avec ses tuteurs | Faite | `un_eleve_est_cree_avec_ses_tuteurs_et_son_inscription`, `un_doublon_probable_est_signale_puis_confirme` (`module-people/tests/api/eleves.rs`) | — |
| US-07-02 | 5 | Inscrire dans une classe | Faite | `une_seule_inscription_en_cours_par_annee`, `les_frais_applicables_suivent_la_grille` (`module-people/tests/api/inscriptions.rs`) | — |
| US-07-03 | 5 | Tuteurs et coordonnées | Faite | `la_verification_ouvre_l_acces_et_la_fin_du_lien_le_coupe` (`module-people/tests/api/tuteurs.rs`) | — |
| US-07-04 | 5 | Dossier de l'élève | Faite | `la_recherche_ignore_les_accents_et_les_filtres_se_combinent`, `chacun_ne_voit_que_son_perimetre` (`module-people/tests/api/eleves.rs`) ; « réunit identité, inscription et tuteurs » (`web/tests/unit/eleves-fiche.test.tsx`) ; tuile « Reste à payer » (`web/src/features/eleves/reperes-eleve.tsx:141`) | Critères satisfaits. La tuile n'a pas de test ; elle est absente d'une fiche archivée et disparaît sans message si la lecture échoue. L'onglet Documents n'existe toujours pas (`web/src/features/documents/documents-lies.tsx:32` n'est affiché nulle part), mais ce n'est pas un critère. |
| US-07-05 | 5 | Changer de classe, transférer, clôturer | Faite | `un_changement_de_classe_garde_l_ancienne_affectation`, `transfert_et_retrait_sont_motives_dates_et_reversibles_par_reinscription` (`module-people/tests/api/inscriptions.rs`) | — |
| US-07-06 | 2 | Corriger et archiver un élève | Faite | `une_correction_garde_l_avant_et_l_apres`, `l_archivage_garde_l_historique_et_coupe_les_acces` (`module-people/tests/api/eleves.rs`) | — |

### E-08 : Personnel

6 faites. 24 points acquis sur 24.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-08-01 | 5 | Créer un membre du personnel | Faite | `un_employe_se_cree_avec_profil_contrat_et_compte_en_une_fois` (`module-staff/tests/api/employes.rs`) | — |
| US-08-02 | 5 | Contrats | Faite | `deux_contrats_en_vigueur_ne_se_chevauchent_pas`, `la_fin_d_un_contrat_retire_les_affectations_sauf_relais` (`module-staff/tests/api/contrats.rs`) | — |
| US-08-03 | 2 | Titulaire d'une classe | Faite | `un_titulaire_se_remplace_sans_perdre_l_historique` (`module-staff/tests/api/affectations.rs`) | — |
| US-08-04 | 5 | Affecter un enseignant à un cours | Faite | `un_cours_change_d_enseignant_et_l_acces_suit_aussitot` (`module-staff/tests/api/affectations.rs`) ; `un_enseignant_ne_voit_que_ses_classes` (`module-academic/tests/api/droits.rs`) | — |
| US-08-05 | 5 | Suspendre ou terminer une collaboration | Faite | `la_suspension_annonce_puis_coupe_l_acces_et_la_reprise_le_rend` (`module-staff/tests/api/statuts.rs`) | — |
| US-08-06 | 2 | Charge d'un enseignant | Faite | `la_charge_additionne_les_heures_et_signale_les_conflits` (`module-staff/tests/api/affectations.rs`) | — |

### E-09 : Emploi du temps et salles

2 faites, 1 partielle. 7 points acquis sur 12.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-09-01 | 2 | Salles | Faite | `une_salle_se_cree_se_modifie_et_n_est_plus_proposee_une_fois_indisponible` (`module-timetable/tests/api/cadre.rs`) | — |
| US-09-02 | 5 | Emploi du temps d'une classe | **Partielle** | `placer_un_cours_ouvre_un_brouillon_avec_l_enseignant_affecte`, `modifier_une_version_publiee_travaille_sur_une_copie` (`module-timetable/tests/api/elaboration.rs`) | À faire : rattacher l'emploi du temps à une période. Il ne l'est qu'à une année (`backend/migrations/0024_emploi_du_temps_presences.sql:6`). |
| US-09-03 | 5 | Conflits et publication | Faite | `la_publication_est_refusee_tant_qu_il_reste_un_conflit`, `publier_conserve_l_ancienne_version_et_previent_les_personnes_concernees` (`module-timetable/tests/api/publication.rs`) | — |

### E-10 : Présences

3 faites. 15 points acquis sur 15.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-10-01 | 5 | Faire l'appel | Faite | `un_enseignant_fait_l_appel_puis_le_valide`, `deux_ouvertures_simultanees_donnent_la_meme_feuille` (`module-attendance/tests/api.rs`) | — |
| US-10-02 | 5 | Corriger et valider l'appel | Faite | `une_correction_apres_validation_est_motivee_versionnee_et_tracee`, `une_periode_close_n_est_corrigee_que_par_la_direction` (`module-attendance/tests/api.rs`) | — |
| US-10-03 | 5 | Historique d'assiduité | Faite | `l_assiduite_se_calcule_sur_les_appels_faits`, `chacun_reste_dans_son_perimetre` (`module-attendance/tests/api.rs`) | — |

### E-11 : Évaluations et notes

6 faites. 38 points acquis sur 38.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-11-01 | 5 | Catégories et barèmes | Faite | `un_bareme_utilise_ne_change_plus_retroactivement` (`module-assessment/tests/api/configuration.rs`) | — |
| US-11-02 | 5 | Créer une évaluation | Faite | `un_enseignant_gere_les_evaluations_de_ses_cours`, `une_evaluation_exige_un_bareme_et_une_periode_ouverte` (`module-assessment/tests/api/evaluations.rs`) | — |
| US-11-03 | 13 | Saisir et modifier les notes | Faite | `une_note_hors_bornes_refuse_la_saisie_sans_rien_ecrire`, `la_saisie_respecte_la_periode_et_sa_fenetre`, `seul_l_enseignant_affecte_ou_la_direction_saisit` (`module-assessment/tests/api/saisie.rs`) | — |
| US-11-04 | 5 | Verrouiller et réviser les notes | Faite | `une_note_publiee_se_corrige_avec_un_motif_historise` (`module-assessment/tests/api/publication.rs`) | — |
| US-11-05 | 5 | Calculer les résultats | Faite | `le_calcul_enregistre_des_valeurs_exactes_et_rejouables` (`module-assessment/tests/api/resultats.rs`) ; `l_exemple_de_reference_donne_73_89_pour_cent` (`module-assessment/src/calcul_tests.rs`) | — |
| US-11-06 | 5 | Résultats et statistiques de classe | Faite | `les_statistiques_repartissent_chaque_valeur_une_seule_fois` (`module-assessment/src/calcul_tests.rs`) ; `l_exemple_de_reference_se_retrouve_dans_la_matrice` (`module-assessment/tests/api/resultats.rs`) | — |

### E-12 : Bulletins

7 faites, 1 partielle. 43 points acquis sur 48.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-12-01 | 5 | Modèle de bulletin et règles | Faite | `un_modele_utilise_ne_change_plus_une_nouvelle_version_le_remplace` (`module-reportcard/tests/api/modele.rs`) | — |
| US-12-02 | 13 | Générer les bulletins | Faite | `une_ligne_par_cours_actif_avec_totaux_ponderes_et_rang`, `une_note_manquante_est_signalee_et_jamais_comptee_zero` (`module-reportcard/tests/api/generation.rs`) | — |
| US-12-03 | 5 | Classement et ex æquo | Faite | `les_ex_aequo_suivent_nom_prenom_post_nom_sans_casse_ni_accents` (`module-assessment/src/calcul_tests.rs`) ; `une_ligne_par_cours_actif_avec_totaux_ponderes_et_rang` (`module-reportcard/tests/api/generation.rs`) ; rang et effectif classé affichés (`module-reportcard/src/pdf.rs:107`, `web/src/features/reportcard/feuille.tsx:219`) | Critères satisfaits. Le code n'a pas changé : le critère de la story a été corrigé pour suivre le PRD, nom, prénom, post-nom (`docs/architecture/decisions-refonte.md`, § 16). |
| US-12-04 | 5 | Prévisualiser et contrôler | Faite | `un_parent_ne_lit_que_les_bulletins_publies_de_ses_enfants` (`module-reportcard/tests/api/lecture.rs`) ; `module-reportcard/src/controles.rs` ; `web/src/features/reportcard/controles.tsx` | — |
| US-12-05 | 5 | Publier les bulletins | Faite | `publier_fige_le_bulletin_et_previent_la_famille` (`module-reportcard/tests/api/publication.rs`) ; `chaque_consultation_a_l_ecran_laisse_une_trace_nominative` (`module-reportcard/tests/api/lecture.rs`) | — |
| US-12-06 | 5 | Consulter et télécharger un bulletin | **Partielle** | `le_pdf_se_regenere_a_l_identique_et_refuse_un_contenu_altere`, `chaque_consultation_a_l_ecran_laisse_une_trace_nominative` (`module-reportcard/tests/api/lecture.rs`) | À décider : le PDF est servi par l'API (`module-reportcard/src/pdf.rs:568`), pas par l'URL signée à durée limitée que demande la story. C'est le seul manque. |
| US-12-07 | 5 | Corriger par une nouvelle version | Faite | `un_avenant_remplace_le_bulletin_a_sa_publication_et_garde_l_ancien` (`module-reportcard/tests/api/publication.rs`) | — |
| US-12-08 | 5 | Synthèse annuelle et rattrapage | Faite | `la_synthese_annuelle_suit_la_regle_configuree`, `la_decision_suit_la_regle_la_plus_precise_et_ses_conditions` (`module-reportcard/tests/api/generation.rs`) ; `le_repechage_suit_l_eligibilite_reglee_par_l_ecole` (`module-assessment/tests/api/resultats.rs`) ; réglage à l'écran (`web/src/features/assessment/notation-baremes.tsx:307`) | Critères satisfaits. Chaque école règle le pourcentage en dessous duquel le repêchage est ouvert. Tant qu'elle ne l'a pas fait, il l'est à tous. |

### E-13 : Finances de l'école

5 faites, 5 partielles. 25 points acquis sur 50.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-13-01 | 5 | Frais, modes de paiement et caisses | **Partielle** | `l_applicabilite_suit_grade_section_categorie_et_campus` (`module-finance/tests/api.rs`) ; `un_mode_ou_une_caisse_utilises_gardent_leur_nature` (`module-cash/tests/api/configuration.rs`) | À faire : un frais ne peut pas viser une classe (`backend/migrations/0026_finances.sql:76`). Un frais déjà utilisé se modifie sur place : l'ancienne version ne reste que dans le journal d'audit. Les factures émises gardent leur montant. |
| US-13-02 | 5 | Facturer un élève | **Partielle** | `une_facture_passe_du_brouillon_a_l_emission_puis_devient_immuable`, `le_lot_suit_son_apercu_et_ne_cree_jamais_de_doublon` (`module-finance/tests/api.rs`) | À faire : l'avoir n'existe pas. Une facture émise ne peut qu'être annulée, et seulement si rien n'est encaissé (`une_facture_ne_s_annule_que_sans_encaissement_et_avec_un_motif`). L'échéance est sur la facture, pas sur chaque ligne. |
| US-13-03 | 5 | Dépenses | **Partielle** | `une_depense_suit_son_circuit_jusqu_au_paiement_en_especes`, `une_depense_payee_se_corrige_par_contre_ecriture` (`module-cash/tests/api/depenses.rs`) | À faire : aucun écran ne permet de joindre la pièce. L'API l'accepte (`module-cash/src/depenses.rs:216`), mais ni le formulaire de dépense ni l'ajout de document (`web/src/features/documents/depot.tsx:155`) ne le proposent. |
| US-13-04 | 5 | Encaisser au guichet | Faite | `un_paiement_solde_la_facture_et_emet_son_recu_en_une_fois`, `l_excedent_devient_un_credit_puis_regle_une_autre_facture` (`module-cash/tests/api/paiements.rs`) | — |
| US-13-05 | 5 | Reçus | Faite | `le_pdf_se_reimprime_a_l_identique_depuis_l_instantane` (`module-cash/tests/api/recus.rs`) | Critères satisfaits. Le reçu porte le nom et les coordonnées de l'école ; le logo dépend d'US-06-01. |
| US-13-06 | 5 | Remises et échéanciers | **Partielle** | `une_remise_est_decidee_par_une_autre_personne`, `une_remise_ne_touche_que_les_factures_suivantes_et_reste_exacte` (`module-finance/tests/api.rs`) | À faire : pas de pièce justificative sur une remise. Sur le site, le parent ne voit pas la remise (`web/src/features/famille/paiements-enfant.tsx:219`), alors que l'API l'envoie (`module-family/src/finances.rs:179`) ; dans les applications, elle n'apparaît que dans le PDF de la facture. |
| US-13-07 | 5 | Soldes et échéances | **Partielle** | `le_retard_se_lit_sur_les_echeances_et_les_devises_restent_separees`, `un_parent_ne_lit_que_les_factures_de_ses_enfants` (`module-finance/tests/api.rs`) | À faire : tenir compte des avoirs dans le solde. Ils n'existent pas encore (US-13-02). |
| US-13-08 | 5 | Rembourser ou annuler un paiement | Faite | `un_remboursement_se_demande_s_approuve_par_un_autre_puis_se_verse` (`module-cash/tests/api/remboursements.rs`) | — |
| US-13-09 | 5 | Clôture de caisse | Faite | `la_cloture_calcule_l_attendu_et_exige_l_explication_d_un_ecart` (`module-cash/tests/api/caisse.rs`) | — |
| US-13-10 | 5 | Taux USD/CDF | Faite | `un_taux_est_saisi_corrige_valide_puis_ne_change_plus` (`module-finance/tests/api.rs`) ; `un_paiement_cdf_regle_une_facture_usd_au_taux_valide_et_verrouille_ce_taux` (`module-cash/tests/api/paiements.rs`) | — |

### E-14 : Paie

1 faite, 6 partielles. 5 points acquis sur 51.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-14-01 | 5 | Rubriques de paie | **Partielle** | `une_rubrique_se_cree_se_modifie_et_garde_sa_version` (`module-payroll/tests/api/rubriques.rs`) | Extérieur : Q28. Une école peut rendre une rubrique obligatoire (`backend/migrations/0040_paie_controles_correctifs.sql:8`), mais aucune rubrique légale n'est identifiée. |
| US-14-02 | 5 | Préparer un cycle | **Partielle** | `un_mois_n_a_qu_un_cycle_et_la_periode_est_un_mois_civil` (`module-payroll/tests/api/cycles.rs`) | À faire : reprendre les absences et les heures du personnel. Un employé suspendu ou en congé ne déclenche qu'un avertissement (`module-payroll/src/preparation.rs:614`). |
| US-14-03 | 13 | Calculer les salaires | **Partielle** | `les_anomalies_nomment_l_employe_et_bloquent_l_approbation`, `chaque_employe_est_paye_dans_la_devise_de_son_contrat_au_taux_fige` (`module-payroll/tests/api/cycles.rs`) | Extérieur : Q28. Les cinq critères sont codés et testés avec les rubriques de l'école ; les tests de référence des cotisations légales ne peuvent pas être écrits. Le backlog (§ 3.3) interdit de clore la story sans eux. |
| US-14-04 | 5 | Approuver la paie | Faite | `createur_approbateur_et_payeur_sont_distincts`, `un_cycle_approuve_est_immuable_et_s_annule_seulement_par_l_approbateur` (`module-payroll/tests/api/cycles.rs`) | — |
| US-14-05 | 13 | Verser les salaires | **Partielle** | `le_versement_est_unique_meme_en_concurrence_et_se_rejoue_sans_doublon` (`module-payroll/tests/api/cycles.rs`) | Extérieur : Q28 (backlog, § 3.3). À faire : un cycle n'a qu'un versement global (`backend/migrations/0027_paie.sql:198`) ; l'échec d'un virement pour un seul salarié ne peut être ni enregistré ni signalé. |
| US-14-06 | 5 | Fiches de paie | **Partielle** | `un_employe_ne_consulte_que_ses_propres_fiches`, `la_fiche_est_numerotee_figee_et_imprimable` (`module-payroll/tests/api/fiches.rs`) | À décider : la fiche est servie par l'API, après contrôle des droits et audit (`module-payroll/src/fiches.rs:346`), sans URL signée. |
| US-14-07 | 5 | Annuler et corriger un cycle | **Partielle** | `un_correctif_ne_verse_que_le_complement_et_laisse_l_original_intact`, `un_trop_percu_devient_une_avance_retenue_au_cycle_suivant` (`module-payroll/tests/api/correctifs.rs`) | À décider : la story demande un « cycle inverse ». Le code annule un cycle non versé ; après versement, il ajoute un cycle correctif et retient un trop-perçu comme une avance. |

### E-15 : Documents

3 faites, 1 partielle. 12 points acquis sur 17.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-15-01 | 5 | Déposer un document | **Partielle** | `le_contenu_reel_prime_sur_le_type_et_la_taille_annonces` (`module-document/tests/api/depot.rs`) | À faire : rattacher un document à un paiement ; la base le refuse (`backend/migrations/0028_documents_exports.sql:27`). |
| US-15-02 | 5 | Antivirus et quarantaine | Faite | `un_fichier_infecte_est_mis_en_quarantaine_efface_et_signale`, `sans_antivirus_le_document_reste_en_attente_et_bloque` (`module-document/tests/api/analyse.rs`) | Critères satisfaits. En service, aucun document ne s'ouvre sans antivirus (§ 3.2). |
| US-15-03 | 5 | Consulter les documents autorisés | Faite | `un_parent_ne_voit_que_les_documents_partages_de_ses_enfants` (`module-document/tests/api/acces.rs`) | — |
| US-15-04 | 2 | Télécharger par URL signée | Faite | `un_document_suit_son_parcours_du_depot_au_telechargement`, `une_url_de_lecture_ne_permet_pas_d_ecrire` (`module-document/tests/api/depot.rs`) | — |

### E-16 : Notifications

2 faites, 1 partielle. 10 points acquis sur 15.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-16-01 | 5 | Boîte de notifications | Faite | `la_boite_est_personnelle_paginee_et_triee`, `la_lecture_met_a_jour_le_compteur_et_reste_consultable` (`module-notification/tests/api/boite.rs`) | — |
| US-16-02 | 5 | Notifications des événements | Faite | `la_famille_apprend_l_inscription_le_changement_de_classe_et_le_depart` (`module-people/tests/api/inscriptions.rs`) ; `un_evenement_rejoue_n_envoie_qu_un_message`, `une_reprise_reussit_sans_doublon` (`module-notification/tests/api/envois.rs`) ; `chaque_type_declare_est_depose_par_le_projet` (`module-notification/src/catalogue.rs`) | Critères satisfaits. Sur les huit types qui ne partaient jamais, sept partent. Le dernier, « rapport prêt », attend les exports en arrière-plan (US-17-04). En service, aucun e-mail ne part sans fournisseur (§ 3.6). |
| US-16-03 | 5 | Push et préférences | **Partielle** | `une_preference_enregistree_filtre_les_depots_et_est_auditee` (`module-notification/tests/api/preferences.rs`) | Extérieur : comptes Firebase et Apple. À faire ensuite : tout l'envoi push. Seule l'interface existe (`module-notification/src/push.rs:1`), sans table d'appareils ni route. |

### E-17 : Tableaux de bord et rapports

4 faites, 1 partielle. 20 points acquis sur 25.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-17-01 | 5 | Tableau de bord de la direction | Faite | `la_direction_voit_ce_qui_demande_une_action_avec_son_lien`, `chaque_role_a_son_accueil_et_rien_de_plus` (`module-reporting/tests/api.rs`) | — |
| US-17-02 | 5 | Rapports financiers | Faite | `les_filtres_financiers_reduisent_chaque_tableau`, `deux_devises_ne_s_additionnent_jamais_sans_equivalent_fige` (`module-reporting/tests/api.rs`) | — |
| US-17-03 | 5 | Rapports académiques et d'assiduité | Faite | `les_resultats_sont_ceux_des_bulletins_publies`, `l_assiduite_ne_compte_que_les_appels_valides` (`module-reporting/tests/api.rs`) | — |
| US-17-04 | 5 | Exports PDF et CSV | **Partielle** | `l_export_pdf_est_produit_et_audite_pour_chaque_rapport`, `un_export_trop_long_est_refuse_en_annoncant_son_plafond` (`module-reporting/tests/api.rs`) | À faire : produire les gros exports en arrière-plan. Au-delà de 20 000 lignes (CSV) ou 2 000 (PDF), l'export est refusé (`module-reporting/src/export.rs:22`). Le fichier n'est ni conservé ni servi par URL signée. |
| US-17-05 | 5 | Rapports de personnel et de paie | Faite | `la_paie_exige_l_acces_aux_salaires_et_le_personnel_n_en_montre_aucun` (`module-reporting/tests/api.rs`) | — |

### E-18 : Journal d'audit

4 faites. 25 points acquis sur 25.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-18-01 | 5 | Audit non modifiable | Faite | `journal_d_audit_complet_masque_indexe_et_append_only_renforce` (`socle/src/audit_tests.rs`) | — |
| US-18-02 | 13 | Couverture des actions sensibles | Faite | `toute_action_auditee_par_un_module_est_declaree`, `chaque_action_de_module_est_exercee_par_ses_tests_et_documentee` (`socle/src/audit_matrice.rs`) | — |
| US-18-03 | 5 | Consulter et exporter l'audit | Faite | `filtres_resultat_detail_avant_apres_et_export_enrichi` (`socle/src/audit_tests.rs`) | — |
| US-18-04 | 2 | Accès aux données médicales | Faite | `chaque_lecture_medicale_est_auditee_et_le_contenu_n_en_sort_pas` (`module-people/tests/api/sante.rs`) | — |

### E-19 : Site : charte, navigation, accessibilité

5 partielles. Aucun point acquis sur 27.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-19-01 | 2 | Charte graphique | **Partielle** | `web/src/app/globals.css` ; contrastes mesurés par axe en CI, en clair et en sombre (`web/tests/e2e/06-accessibilite.spec.ts`) | À faire : six couleurs écrites en dur dans l'aperçu du bulletin (`web/src/features/reportcard/feuille.tsx:28`) ; un contraste trop faible sur `/famille` en sombre, pour le nom de l'école et l'année (`web/src/components/shell/selecteur-contexte.tsx:41`). Non vérifié : affichage au-delà de 1 366 px. |
| US-19-02 | 5 | Navigation par rôle | **Partielle** | « limite chaque rôle à ses permissions », « retire les modules que l'abonnement ne comprend pas » (`web/tests/unit/navigation-plan.test.ts`) ; « explique un accès refusé sans rendre l'écran » (`web/tests/unit/coque.test.tsx`) | À décider : le fil d'Ariane a été remplacé par un lien vers l'écran parent (`web/src/components/shell/barre-outils.tsx:70`). C'est le seul manque ; plus aucun document ne consigne cet écart. |
| US-19-03 | 2 | Établissement, année et période affichés | **Partielle** | « change d'année, la porte dans l'URL et signale la lecture seule », « change d'établissement depuis le contexte de travail » (`web/tests/unit/coque.test.tsx`) | À faire : garder l'établissement actif toujours visible. Il ne s'affiche que dans la barre latérale, absente sous 1024 px ou quand on la masque (`web/src/components/shell/coque.tsx:96`). Au téléphone, il faut ouvrir la navigation pour le lire, sauf sur l'accueil des familles. |
| US-19-04 | 13 | Formulaires, tableaux et états | **Partielle** | `web/tests/unit/data-table.test.tsx`, `web/tests/unit/form-field.test.tsx`, `web/tests/unit/a11y-keyboard.test.tsx` | À faire : documenter les états de 27 fichiers de composants sur 51, absents de `docs/ux/design-system-states.md`. Les autres critères sont satisfaits. |
| US-19-05 | 5 | Accessibilité et petits écrans | **Partielle** | `web/tests/unit/a11y-keyboard.test.tsx` ; focus visible (`web/src/app/globals.css:553`) ; audit axe, WCAG 2.1 AA (`web/tests/e2e/06-accessibilite.spec.ts`) ; neuf écrans sans débordement à 360 et 412 px, réussi en CI (`web/tests/e2e/07-telephone.spec.ts`) | À faire : l'audit tourne en CI mais échoue sur `ed541af`. La connexion et les écrans du comptable, de l'enseignant et de la plateforme passent. Ceux de la direction ne sont pas mesurés : l'essai s'arrête avant, faute de cycle de paie dans l'école de démonstration. `/famille` manque de contraste en sombre (US-19-01). Non vérifié : zoom à 200 %. |

### E-20 : Synchronisation hors ligne

4 faites, 1 partielle. 20 points acquis sur 25.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-20-01 | 5 | File de saisies sur l'appareil | Faite | Android : « la file survit a la fermeture de l'application et garde son ordre » (`BaseLocaleTest`) ; iOS : `testLesSaisiesSurviventALaFermetureDeLApplication` | — |
| US-20-02 | 5 | Synchroniser les présences | Faite | `un_appel_fait_hors_ligne_est_ecrit_une_seule_fois`, `les_droits_sont_relus_a_chaque_envoi` (`module-sync/tests/api.rs`) | — |
| US-20-03 | 5 | Synchroniser les notes | Faite | `le_verrou_du_serveur_prime_sur_la_saisie_hors_ligne` (`module-sync/tests/api.rs`) ; `une_mutation_s_applique_une_seule_fois` (`module-assessment/tests/api/synchronisation.rs`) | — |
| US-20-04 | 5 | Résoudre les conflits | **Partielle** | `un_conflit_montre_la_valeur_du_serveur_puis_se_tranche` (`module-sync/tests/api.rs`) ; Android : « garder la valeur du serveur la lui confirme pour le journal » (`MoteurSynchroTest`) ; iOS : `testGarderLaValeurDuServeurLuiEstConfirmePourEtreJournalise` | À faire : sur Android, traiter le cas où la note du serveur a été effacée. Si l'enseignant garde cette note vide, l'application efface sa saisie sans prévenir le serveur (`mobile/android/app/src/main/java/rdc/saasetablissement/app/domain/modele/Saisies.kt:129`) : la décision n'est pas journalisée. Dans les autres cas elle l'est ; l'iPhone n'a pas ce défaut. |
| US-20-05 | 5 | Reprendre après une coupure | Faite | Android : « les delais de reprise croissent, plafonnent et varient » (`MoteurSynchroTest`) ; iOS : `testLeDelaiDeRepriseCroitEstPlafonneEtSuitLeConseilDuServeur` | — |

### E-21 : Application Android

4 faites, 4 partielles, 1 absente. 20 points acquis sur 42.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-21-01 | 5 | Socle Android | **Partielle** | `mobile/android/app/build.gradle.kts:41` (Android 8 et plus) ; « le theme sombre couvre les ecrans principaux » (`EcransTest`) | Extérieur : appareil d'entrée de gamme et réseau faible, non vérifiés. Aucun essai sur appareil réel. |
| US-21-02 | 5 | Connexion sécurisée | Faite | « une session revoquee est fermee et le cache efface, les saisies restent », « la deconnexion efface tout et previent le serveur » (`DepotSessionTest`) | — |
| US-21-03 | 5 | Navigation par rôle | **Partielle** | « un onglet sans permission disparait », « un module non souscrit n'a pas d'onglet » (`NavigationParRoleTest`) ; « changer d'etablissement purge les donnees de l'ancien » (`DepotSessionTest`) | À faire : finir de masquer les modules non souscrits. Présences, Notes et Paiements disparaissent. L'onglet Enfants (module Espace famille) et l'emploi du temps d'une classe restent, et mènent à « Votre rôle ne permet pas cette action » (`mobile/android/app/src/main/java/rdc/saasetablissement/app/domain/navigation/NavigationParRole.kt:87`). Extérieur : TalkBack, non vérifié sur appareil. |
| US-21-04 | 5 | Présences hors ligne | Faite | « la preparation telecharge la journee, les listes et les evaluations ouvertes » (`LecteurTest`) ; « l'appel s'enregistre hors ligne et se relit aussitot » (`SaisieViewModelsTest`) | — |
| US-21-05 | 5 | Notes hors ligne | Faite | « une note est bornee par le maximum de l'evaluation » (`FusionTest`) ; « seules les notes modifiees sont transmises, avec leur version » (`SaisieViewModelsTest`) | — |
| US-21-06 | 5 | Bulletins et situation familiale | **Partielle** | `seule_la_derniere_revision_publiee_d_un_bulletin_apparait`, `les_consultations_de_bulletins_et_de_finances_sont_auditees` (`module-family/tests/api/lectures.rs`) | À décider : le PDF est servi par l'API, sans URL signée (`mobile/android/app/src/main/java/rdc/saasetablissement/app/data/depots/DepotScolarite.kt:146`). |
| US-21-07 | 2 | Notifications push (FCM) | **Absente** | Aucune : `PushAbsent` (`mobile/android/app/src/main/java/rdc/saasetablissement/app/data/appareil/ServicePush.kt:15`) | Extérieur : projet Firebase. À faire ensuite : réception, enregistrement de l'appareil, ouverture du bon écran. |
| US-21-08 | 5 | Factures, reçus et soldes | **Partielle** | `la_situation_financiere_ignore_brouillons_et_annulations` (`module-family/tests/api/lectures.rs`) | À décider : le reçu est servi par l'API et audité (`module-cash/src/recus.rs:208`), sans URL signée. |
| US-21-09 | 5 | Vie scolaire de l'enfant | Faite | `les_presences_viennent_d_appels_valides_et_restent_legeres`, `seul_l_emploi_du_temps_publie_de_la_classe_apparait` (`module-family/tests/api/lectures.rs`) ; « la liste ne demande que les documents de l'enfant », « le fichier se lit a l'adresse signee sans le jeton de session » (`DocumentsEnfantTest`) ; « sans reseau, la copie reste affichee avec sa date » (`LecteurTest`) | — |

### E-22 : Application iPhone

4 faites, 4 partielles, 1 absente. 20 points acquis sur 42.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-22-01 | 5 | Socle iOS | **Partielle** | `mobile/ios/project.yml:8` (iOS 16) ; `testLaTacheDeFondEstDeclaree`, `testChaqueRoleAAuPlusCinqOnglets` | À décider : SwiftData, exigé par la story, demande iOS 17 alors que la cible est iOS 16 ; l'écart est documenté (`docs/architecture/decisions-refonte.md`, § 10). Extérieur : appareil d'entrée de gamme et réseau faible, non vérifiés. |
| US-22-02 | 5 | Connexion, Keychain et biométrie | Faite | `testUneSessionRevoqueeEstFermeeEtEffacee`, `testLaDeconnexionEffaceMemeHorsLigneEtLeDit` ; `mobile/ios/SaasEtablissement/Systeme/CoffreKeychain.swift:53` | — |
| US-22-03 | 5 | Navigation par rôle | **Partielle** | `testLesOngletsSuiventLesPermissions`, `testUnModuleNonSouscritNAPasDOnglet`, `testChangerDeProprietaireEffaceLesDonneesPrecedentes` | À faire : finir de masquer les modules non souscrits. Comme sur Android, l'onglet Enfants et l'emploi du temps d'une classe restent ; la rubrique Documents d'un enfant aussi (`mobile/ios/SaasEtablissement/Ecrans/Parent/ModeleFamille.swift:136`). Extérieur : VoiceOver, non vérifié sur appareil. |
| US-22-04 | 5 | Présences hors ligne | Faite | `testUneClasseJamaisOuverteEstDisponibleHorsLigne`, `testRienNEstPreselectionneEtToutPresentEstReversible` | — |
| US-22-05 | 5 | Notes hors ligne | Faite | `testLesBornesSuiventLeMaximumDeLEvaluation`, `testUneNoteHorsBaremeEstSignaleeSansEtreEffaceeNiEnvoyee` | — |
| US-22-06 | 5 | Bulletins et situation familiale | **Partielle** | `testUnBulletinAfficheResultatEtRang` ; `les_consultations_de_bulletins_et_de_finances_sont_auditees` (`module-family/tests/api/lectures.rs`) | À décider : le PDF est servi par l'API, sans URL signée (`mobile/ios/SaasKit/Sources/SaasKit/Services/ServicesFamille.swift:62`). |
| US-22-07 | 2 | Notifications push (APNs) | **Absente** | Aucune : interface `EnregistrementPush` seulement (`mobile/ios/SaasKit/Sources/SaasKit/Services/ServiceCompte.swift:71`) | Extérieur : compte Apple Developer et clé APNs. À faire ensuite : la même chose que sur Android. |
| US-22-08 | 5 | Factures, reçus et soldes | **Partielle** | `testLesFinancesDUnEnfantGardentChaqueDeviseSeparee` | À décider : le reçu est servi par l'API et audité, sans URL signée (`mobile/ios/SaasKit/Sources/SaasKit/Services/ServicesFamille.swift:64`). |
| US-22-09 | 5 | Vie scolaire de l'enfant | Faite | `testLUrlSigneeEstSuivieSansTransmettreLeJeton`, `testLEmploiDuTempsTrouveLeProchainCours` ; `mobile/ios/SaasEtablissement/Ecrans/Parent/FinancesViews.swift:117` | — |

### E-25 : Préparation de la production

2 partielles, 4 absentes. Aucun point acquis sur 30.

| Story | Points | Titre | État | Preuve principale | Ce qui manque |
|---|---:|---|---|---|---|
| US-25-01 | 5 | Performance sous charge | **Absente** | Mesures isolées seulement : `une_classe_de_soixante_eleves_et_quinze_cours_se_genere_en_secondes` (`module-reportcard/tests/api/volume.rs`) | À faire : scénarios de charge, temps de réponse p95, essai avec plusieurs écoles à la fois. La limite de 100 lignes par liste n'est pas générale : 500 pour les bulletins (`module-reportcard/src/lecture.rs:185`), 200 pour les crédits (`module-cash/src/credits.rs:56`). |
| US-25-02 | 5 | Sécurité avant production | **Partielle** | `les_entetes_de_securite_sont_presents_et_hsts_seulement_en_https` (`socle/src/garde_fous_tests.rs`) ; CI : tâches `secrets` et `dependencies` | Extérieur : test d'intrusion, sur un staging qui n'existe pas encore. À faire : revue OWASP Top 10 et revue de la matrice de permissions, introuvables dans le dépôt. |
| US-25-03 | 5 | Reprise après sinistre | **Partielle** | CI : tâche `backup-restore`, restauration complète dans une base et un stockage isolés | Extérieur : RPO et RTO jamais mesurés, faute de staging. À faire : l'essai de la CI porte sur la première migration et trois lignes, pas sur le schéma actuel ni sur le cloisonnement entre écoles ; responsables non désignés ; aucun exercice tracé. |
| US-25-04 | 5 | Parité et accessibilité | **Absente** | Aucune | À faire : matrice de parité entre site, Android et iPhone ; audit WCAG 2.1 AA complet. Le site n'a qu'un audit automatique, en échec (US-19-05) ; les applications n'en ont pas. Extérieur : appareils réels pour TalkBack et VoiceOver. |
| US-25-05 | 5 | Alertes et astreinte | **Absente** | Aucune : les métriques sont exposées (`/metrics`), sans règle d'alerte (`docs/runbooks/observability.md`, § 8) | Extérieur : un environnement en service. À faire : seuils, responsables, procédures, tableaux de bord, astreinte, canal d'incident. |
| US-25-06 | 5 | Pilote et mise en production | **Absente** | Aucune | Extérieur : école pilote et décision de lancement. À faire : critères de sortie vérifiés, plan de retour arrière et de communication. |

## 3. Ce qui bloque et ne dépend pas du code

### 3.1 Règles de cotisations (question Q28)

- **Bloque** : US-14-01, US-14-03 et US-14-05 (31 points), donc la porte G3B et le MVP.
- **Pourquoi** : aucun document validé ne dit quelles cotisations appliquer. Le code n'en invente aucune (`backend/migrations/0027_paie.sql:1`).
- **Il faut** : les rubriques obligatoires, leurs taux et leurs bases, écrits par un expert-comptable, avec quelques fiches de paie calculées à la main. Échéance du plan : 31 janvier 2027.
- **Ensuite** : saisir ces rubriques, signaler celles que la loi impose, écrire les tests de référence. Le moteur connaît le montant fixe et le pourcentage du salaire de base ou du brut ; un plafond ou un barème par tranches serait à ajouter.
- **D'ici là** : la paie fonctionne avec les rubriques saisies par l'école, sans valeur de déclaration sociale.

### 3.2 Fournisseur antivirus

- **Bloque** : l'ouverture de tout document déposé. US-15-02 est faite, mais sans antivirus en service un document reste « en attente d'analyse ».
- **Pourquoi** : le choix était attendu pour le 15 décembre 2026. Les documents de planification n'en consignent aucun ; la refonte a retenu ClamAV (`docs/architecture/decisions-refonte.md`, § 8).
- **Il faut** : confirmer ClamAV, un logiciel libre, et prévoir le serveur qui le fera tourner ; ou désigner un autre fournisseur.
- **Ensuite** : avec ClamAV, renseigner `CLAMAV_ADDR` et faire un essai réel. Avec un autre fournisseur, écrire le connecteur.

### 3.3 Comptes Firebase et Apple pour les push

- **Bloque** : US-16-03, US-21-07 et US-22-07 (9 points), et la publication de l'application iPhone.
- **Pourquoi** : Google et Apple ne transmettent une notification push que pour un compte enregistré chez eux.
- **Il faut** : un projet Firebase avec son compte de service ; un compte Apple Developer payant avec une clé APNs. Échéance du plan : 31 mars 2027.
- **Ensuite** : enregistrer les appareils, envoyer, désactiver les jetons périmés, recevoir dans les deux applications. Seules les interfaces existent.
- **D'ici là** : les notifications se lisent dans le site et les applications.

### 3.4 Identifiants AWS du staging

- **Bloque** : EN-01-03, EN-01-06, US-25-02, US-25-03 et US-25-05 (25 points). La porte G0, prévue le 1er janvier 2027, exige un déploiement et une restauration démontrés : elle ne peut pas être franchie sans cela.
- **Pourquoi** : déploiements et sauvegardes s'arrêtent à la connexion à AWS, faute d'identifiants.
- **Il faut** : un compte AWS dans la région `af-south-1`, son budget, et le rôle à déclarer dans GitHub (`STAGING_AWS_ROLE_ARN` et les variables de `docs/runbooks/deploy-staging.md`, § 5). Échéance dépassée : 15 décembre 2026.
- **Ensuite** : créer l'infrastructure, que rien ne décrit encore dans le dépôt ; déployer ; essayer le retour arrière ; restaurer pour de vrai en mesurant la perte de données et la durée ; poser les alertes.

### 3.5 Machine macOS et appareils réels

- **Bloque** : US-21-01, US-21-03, US-22-01, US-22-03 et US-25-04 (25 points), et l'envoi sur l'App Store.
- **Pourquoi** : le poste de développement est sous Windows. L'application iPhone n'est compilée et testée que sur les machines macOS de GitHub, qui ont manqué une partie du 25 décembre. Un simulateur ne remplace ni VoiceOver ou TalkBack sur un téléphone, ni un réseau faible.
- **Il faut** : un Mac avec Xcode, un iPhone sous iOS 16, un Android d'entrée de gamme sous Android 8. Échéance du plan pour les appareils : 30 avril 2027.
- **Ensuite** : recette sur appareils, icône de l'application iPhone (absente), signature et envoi aux magasins.

### 3.6 Autres éléments extérieurs prévus au plan

| Élément | Échéance | Conséquence |
|---|---|---|
| Fournisseur d'e-mail | 30 novembre 2026, dépassée | Aucun e-mail ne part : invitations, mot de passe oublié, notifications. L'envoi SMTP est codé ; il reste à renseigner `SMTP_HOST` et le compte |
| Avis juridique sur l'hébergement et la conservation des données (Q29) | 31 mars 2027 | Bloque la mise en production, pas le développement |
| Écoles pilotes | 31 mars 2027 | Bloque US-25-06 |
| Test d'intrusion | 30 avril 2027 | Bloque US-25-02 |

### 3.7 Décisions qui ne dépendent que de vous

| Question | Ce que fait le code | Effet de votre accord |
|---|---|---|
| Accepter que les PDF passent par l'API, sans URL signée ? | L'API revérifie les droits et journalise chaque téléchargement de bulletin, reçu, facture ou fiche de paie. Les documents déposés, eux, utilisent une URL signée de cinq minutes | Clôt US-12-06, US-14-06, US-21-06, US-21-08, US-22-06 et US-22-08 (30 points) |
| Remplacer le fil d'Ariane par un lien vers l'écran parent ? | C'est déjà le cas sur le site | Clôt US-19-02 (5 points) |
| Accepter un cycle correctif à la place d'un cycle de paie inverse ? | Un complément est versé ; un trop-perçu est retenu comme une avance | Clôt US-14-07 (5 points) |
| Renoncer à SwiftData pour garder iOS 16 ? | Fichiers protégés sur l'appareil | Lève un des deux manques d'US-22-01 |

Recommandation pour la première question : accepter. Une URL signée reste utilisable par quiconque la reçoit pendant sa durée de validité, alors que l'API contrôle chaque demande. L'écart est décrit dans `docs/architecture/decisions-refonte.md`, § 13, et attend votre accord. Toute dérogation se consigne selon la règle RP-10 du plan de release.

Deux questions du premier bilan ont reçu une réponse pendant la refonte. Dites-le si vous en voulez une autre :

- **Ordre des ex æquo** : nom, prénom, post-nom, comme le PRD. Le critère d'US-12-03 a été corrigé en ce sens.
- **Droit au rattrapage** : chaque école règle son seuil. Sans réglage, le repêchage est ouvert à tous (US-12-08).

## 4. Reste à faire, par ordre de valeur

1. **Obtenir une CI entièrement verte, puis fusionner.** Le code est poussé, mais la pull request 41 est encore un brouillon. Sur `ed541af`, la tâche `e2e` échoue : l'école de démonstration n'a pas de cycle de paie, et `/famille` manque de contraste en sombre. Cette tâche reste à ajouter aux vérifications obligatoires.
2. **Créer l'avoir.** Une facture qui a reçu un paiement ne peut pas être corrigée aujourd'hui sans annuler ce paiement. US-13-02, US-13-07.
3. **Prendre les décisions du § 3.7.** Huit stories closes sans coder : US-12-06, US-14-06, US-14-07, US-19-02, US-21-06, US-21-08, US-22-06, US-22-08.
4. **Mettre en service l'e-mail et l'antivirus.** Sans eux, ni invitation, ni mot de passe oublié, ni document consultable, même si les stories sont faites.
5. **Ouvrir le staging et prouver la restauration.** C'est la condition de la porte G0 et du pilote. EN-01-03, EN-01-06, US-25-03, US-25-05.
6. **Finir ce que l'école et les parents utilisent chaque jour.**
   - Logo et signatures sur les documents : US-06-01.
   - Frais par classe : US-13-01.
   - Pièce jointe aux dépenses, aux remises et aux paiements : US-13-03, US-13-06, US-15-01.
   - Remise visible par le parent sur le site : US-13-06.
   - Nom de l'école toujours visible au téléphone : US-19-03.
7. **Finir les applications.** Masquer les derniers modules non souscrits : US-21-03, US-22-03. Journaliser, sur Android, le choix d'une note vide du serveur : US-20-04.
8. **Clore la paie.** Règles Q28 et versement par salarié : US-14-01, US-14-03, US-14-05. Absences et heures du personnel : US-14-02.
9. **Combler les autres écarts.** Gros exports en arrière-plan : US-17-04. Emploi du temps par période : US-09-02.
10. **Finir la charte et l'accessibilité du site.** Audit réussi sur tous les écrans, direction comprise ; essai au zoom de 200 % ; couleurs écrites en dur ; états des composants documentés. US-19-01, US-19-04, US-19-05.
11. **Ajouter les push**, une fois les comptes ouverts. US-16-03, US-21-07, US-22-07.
12. **Préparer la production.** Essais sur appareils réels : US-21-01, US-22-01. Charge, sécurité, parité, pilote : US-25-01, US-25-02, US-25-04, US-25-06.

## 5. Ce que ce bilan n'a pas pu vérifier

- **L'usage réel.** Aucun écran n'a été ouvert et aucune application lancée pour ce bilan. La CI rejoue dix-sept parcours du site dans un vrai navigateur ; cela ne remplace pas des utilisateurs.
- **L'affichage** au-delà de 1 366 px, le zoom à 200 %, VoiceOver, TalkBack, les appareils d'entrée de gamme et le réseau faible.
- **L'accessibilité des écrans de la direction**, que l'audit de la CI n'a pas atteints sur `ed541af`.
- **Les temps de réponse** et la tenue en charge.
- **Les services réels.** L'e-mail et l'antivirus n'ont été essayés qu'avec des services simulés, le stockage qu'avec un service simulé ou MinIO. Rien n'a tourné sur AWS.
- **Les 92 stories jugées faites sur `fa62a26`.** Elles n'ont pas été relues ; les numéros de ligne cités pour elles peuvent avoir bougé.
