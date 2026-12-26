# Dossier de sortie du MVP

> Story : **US-25-06** — Conduire la recette et le go-live.
> Références : [PRD § 17](../requirements/prd.md) ;
> [plan de release](mvp-release-plan.md), § 5 (porte G5), § 7 (pilote) et § 8 (go-live).
> Établi le 25 décembre 2026. À mettre à jour avant chaque revue de porte.

## 1. Où en est la sortie

**Le lancement n'est pas possible aujourd'hui.** Aucune école n'a utilisé le produit et
rien n'est déployé. Sur les treize critères du PRD :

| État | Sens | Critères |
|---|---|---|
| **Démontré** | une école pilote l'a fait avec ses vraies données | aucun |
| **Prouvé par les tests** | des tests automatiques le vérifient sur des données fictives | 2, 3, 4, 6, 7, 9, 10, 11 |
| **Partiel** | il manque une partie du produit, ou une preuve que les tests n'apportent pas | 1, 5, 8, 12, 13 |

La porte G5 demande treize critères **démontrés** : le pilote reste indispensable, même
pour les huit qui sont prouvés.

Les tests cités ont réussi en CI sur le commit `aa45888`, toutes tâches vertes
([exécution 51757077342](https://github.com/MapendoRomeo/saas-etablissement-rdc/actions/runs/51757077342)).
Sur `ce0fe22`, 365 fichiers plus loin, les tests du serveur, du site, d'Android et les
parcours dans un navigateur ont réussi aussi. L'exécution est pourtant rouge
([51777070904](https://github.com/MapendoRomeo/saas-etablissement-rdc/actions/runs/51777070904)) :
la tâche `backend` a dépassé sa limite de 20 minutes juste après ses tests, et `ios` n'a pas
obtenu de machine macOS. **La version livrée devra être entièrement verte.**

## 2. Les treize critères du PRD § 17

Chemins du serveur : à partir de `backend/crates/`. « CI » : tâche de
`.github/workflows/ci.yml`.

| N° | Critère | État | Preuve existante | Ce qui manque | Qui |
|---|---|---|---|---|---|
| 1 | Une école est inscrite, validée, abonnée et activée, de bout en bout | **Partiel** | `provisionnement_tenant_et_administrateur_initial_audites_et_isoles`, `cycle_de_vie_tenant_suspend_reactivation_archivage_audites` (`socle/src/plateforme_tests.rs`) ; `souscrire_ouvre_la_periode_et_emet_la_premiere_facture` (`module-platform/tests/abonnements/mod.rs`) ; `09-plateforme.spec.ts` (CI `e2e`) | Chaque étape est testée à part ; aucun test ne les enchaîne, de l'inscription à la première connexion du directeur. Un fournisseur d'e-mail : l'invitation n'arrive pas sans lui | QA ; Produit et DevOps |
| 2 | Le directeur configure année, niveaux, sections et classes parallèles | Prouvé par les tests | `une_annee_se_cree_avec_deux_semestres_de_deux_periodes`, `la_mise_en_service_suit_les_donnees_reelles` (`module-tenant/tests/api.rs`) ; `initialiser_propose_la_structure_usuelle_sans_ecraser_l_existant`, `une_classe_est_unique_par_annee_grade_section_et_parallele` (`module-academic/tests/api/`) | Le refaire avec la structure réelle d'une école | École pilote |
| 3 | Élèves, parents, enseignants et employés créés et liés | Prouvé par les tests | `un_eleve_est_cree_avec_ses_tuteurs_et_son_inscription`, `l_invitation_acceptee_ouvre_le_dossier_de_l_enfant_et_lui_seul` (`module-people/tests/api/`) ; `un_employe_se_cree_avec_profil_contrat_et_compte_en_une_fois` (`module-staff/tests/`) | Fournisseur d'e-mail. Données pilotes saisies et contrôlées, 400 élèves au plus par école | Produit et DevOps ; équipe d'onboarding |
| 4 | Titulaires et affectations par matière opérationnels | Prouvé par les tests | `un_titulaire_se_remplace_sans_perdre_l_historique`, `un_cours_change_d_enseignant_et_l_acces_suit_aussitot` (`module-staff/tests/`) | Usage réel | École pilote |
| 5 | Présences et notes en ligne et hors ligne, avec synchronisation | **Partiel** | `un_enseignant_fait_l_appel_puis_le_valide` (`module-attendance/tests/api.rs`) ; `un_appel_fait_hors_ligne_est_ecrit_une_seule_fois`, `un_conflit_montre_la_valeur_du_serveur_puis_se_tranche` (`module-sync/tests/api.rs`) ; Android : `SaisieViewModelsTest` ; iPhone : `CopieHorsLigneTests` ; `03-appel.spec.ts`, `05-notes.spec.ts` | Aucun essai sur un vrai téléphone, réseau coupé puis rétabli ([parité](parite.md), § 7) | QA, avec le parc d'appareils |
| 6 | Bulletins générés, publiés et lus par les parents | Prouvé par les tests | `publier_fige_le_bulletin_et_previent_la_famille`, `un_parent_ne_lit_que_les_bulletins_publies_de_ses_enfants` (`module-reportcard/tests/api/`) ; `seule_la_derniere_revision_publiee_d_un_bulletin_apparait` (`module-family/tests/api/lectures.rs`) | Une vraie clôture de période, contrôlée à la main. Notifications sur l'écran du téléphone : comptes Firebase et Apple | École pilote ; Mobile et DevOps |
| 7 | Frais, factures et paiements USD/CDF, reçus et rapports | Prouvé par les tests | `un_paiement_cdf_regle_une_facture_usd_au_taux_valide_et_verrouille_ce_taux`, `la_cloture_calcule_l_attendu_et_exige_l_explication_d_un_ecart` (`module-cash/tests/`) ; `deux_devises_ne_s_additionnent_jamais_sans_equivalent_fige` (`module-reporting/tests/api.rs`) ; `04-encaissement.spec.ts` | Une vraie clôture de caisse, écarts expliqués | École pilote (comptable) |
| 8 | Employés, contrats et paie, payés une seule fois | **Partiel** | `un_cycle_va_du_calcul_au_versement_avec_trois_personnes`, `le_versement_est_unique_meme_en_concurrence_et_se_rejoue_sans_doublon` (`module-payroll/tests/`) ; `05-paie.spec.ts` | Les règles de cotisations (Q28) et des fiches de référence calculées à la main. Échéance : 31 janvier 2027 | Product Owner et expert-comptable, puis Backend |
| 9 | Rapports essentiels, exportables selon les droits | Prouvé par les tests | `chaque_rapport_exige_ses_permissions`, `l_export_pdf_est_produit_et_audite_pour_chaque_rapport` (`module-reporting/tests/api.rs`) ; gros exports en arrière-plan : `module-reporting/tests/exports.rs`, réussi sur `ce0fe22` | Des rapports comparés aux chiffres tenus à la main par une école | École pilote |
| 10 | L'audit couvre toutes les actions sensibles | Prouvé par les tests | Une action non déclarée est refusée à l'écriture ; registres `socle/src/audit_matrice.rs` et `socle/src/audit_modules.rs` ; `le_registre_et_les_categories_sensibles_sont_coherents` ; [matrice](../security/matrice-audit-actions-sensibles.md) | Le § 1 de la matrice classe encore notes, paiements, remboursements, salaires et publications en « Prévue », alors que les modules existent : à corriger | Sécurité |
| 11 | Aucun accès d'une école à l'autre | Prouvé par les tests | `la_suite_d_isolation_croisee_bloque_les_acces_inter_tenant`, `la_suite_d_isolation_des_infrastructures_isole_cache_stockage_et_jobs` (`tenant-db/tests/`) ; `aucune_table_metier_ne_fuit_vers_un_autre_etablissement` (`socle/src/isolation_modules_tests.rs`) ; rapport `isolation-report` joint à chaque CI | Le test d'intrusion, sur staging. À réserver avant le 30 avril 2027 | Sécurité ; DevOps pour staging |
| 12 | Parcours critiques utilisables sur web, Android et iOS | **Partiel** | [Relevé de parité](parite.md) ; audit d'accessibilité du site sur quatre comptes (`06-accessibilite.spec.ts`) ; tests d'écrans Android ; tâches CI `android` et `ios` | TalkBack, VoiceOver, appareils d'entrée de gamme. Les écarts de parité (§ 8 du relevé) ne sont ni comblés ni acceptés | QA ; Product Owner pour les écarts |
| 13 | Documentation à jour : OpenAPI, runbooks, sauvegarde | **Partiel** | [Sauvegarde et restauration](../runbooks/backup-restore.md), rejouée à chaque CI ; [alertes](../runbooks/alertes.md) ; [incidents](../runbooks/incidents.md) ; [déploiement](../runbooks/deploy-staging.md) | **Aucun fichier OpenAPI** n'est dans le dépôt, alors que l'architecture (§ 9.1) le prévoit ; les contrats sont décrits à la main dans [contrats-modules.md](../architecture/contrats-modules.md). Runbook de déploiement en production absent | Backend ; DevOps |

## 3. Les autres conditions de la porte G5

| Condition (plan de release, § 5) | État | Ce qui manque | Qui | Échéance du plan |
|---|---|---|---|---|
| Aucun défaut bloquant ou majeur non accepté | À établir | La liste des défauts, après le pilote | QA | revue du 27 août 2027 |
| Test d'intrusion corrigé ou accepté | **Absent** | Staging, prestataire. La relecture interne est faite : [OWASP](../security/revue-owasp.md) | Sécurité | réservation 30 avril 2027 |
| Budgets de performance tenus | **Non prouvé** | L'outil existe (`scripts/charge/`) ; aucun résultat n'est consigné | QA et Backend | pilote |
| Restauration réelle, RPO 15 min et RTO 4 h | **Non prouvé** | Staging. Premier exercice proposé au 24 mars 2027 au plus tard ([§ 9.1](../runbooks/backup-restore.md)) | DevOps | porte G0, 1er janvier 2027 : **compromise**, faute de staging |
| Accessibilité sans défaut bloquant | Partiel | Voir critère 12 | QA | parc d'appareils, 30 avril 2027 |
| Applications approuvées par les magasins | **Absent** | Comptes Google Play et Apple, signature | Mobile et DevOps | 16 juillet 2027 |
| Conformité de l'hébergement (Q29) | **Absent** | Avis juridique | Product Owner et conseil juridique | 31 mars 2027 |
| Rapport de pilote favorable et signé | **Absent** | Deux ou trois écoles | Product Owner | convention 31 mars, rapport 27 août 2027 |
| Retour arrière, communication et support validés | Proposé ici, § 4 et 5 | Validation ; astreinte à nommer ([incidents, § 1](../runbooks/incidents.md)) | Product Owner | avant le pilote |
| Décision approuvée, avis favorables | **Absent** | § 7 | Product Owner, Sécurité, Exploitation | 27 août 2027 |

## 4. Plan de retour arrière

Il applique le plan de release, § 7.4 et § 8.3. **Aucun retour arrière n'a encore été
essayé** : aucun déploiement n'a réussi. À jouer en staging, puis pendant le pilote.

### 4.1 Qui décide

| Décision | Qui décide | Qui est consulté | Délai visé |
|---|---|---|---|
| Revenir à la version précédente | L'astreinte, seule | personne ; elle prévient ensuite | 15 min |
| Restaurer la base à un instant choisi | Product Owner | responsable technique | 30 min |
| Fermer l'accès d'une école, ou de toutes | L'astreinte si une fuite est confirmée, sinon le Product Owner | Sécurité | immédiat |
| Rendre une école à son ancien fonctionnement | Product Owner | direction de l'école | 1 jour |
| Suspendre ou reporter le lancement | Product Owner ; Sécurité et Exploitation ont un droit de veto | comité de pilotage | revue de porte |

### 4.2 Ce qui déclenche un retour arrière

- Une école voit une donnée d'une autre.
- Un paiement ou une paie est versé deux fois, ou un bulletin publié est faux, à cause de la
  nouvelle version.
- Le service ne répond plus, ou plus de 5 % des réponses sont en erreur, dans l'heure qui
  suit un déploiement.
- Un parcours critique est impossible et la correction prendrait plus d'une heure.

Une gêne sans conséquence sur les données ne déclenche rien : elle se corrige.

### 4.3 Comment

| Quoi | Comment | Données perdues | Limite connue |
|---|---|---|---|
| Serveur et site | *Actions → Deploy staging → rollback* ([procédure](../runbooks/deploy-staging.md), § 6) | aucune | N'existe que pour staging ; à écrire pour la production |
| Schéma de la base | Il reste en place : une migration n'efface rien, et l'ancienne version doit savoir lire le nouveau schéma | aucune | Au 25 décembre 2026, aucune migration ne supprime ni ne renomme de table ou de colonne. Que l'ancienne version sache lire le nouveau schéma n'est testé nulle part |
| Applications | Arrêter la diffusion progressive ; l'API garde l'ancien contrat | aucune | Un téléphone déjà à jour ne revient pas : corriger par une nouvelle version |
| Données abîmées | Restaurer à côté, comparer, puis basculer ([procédure](../runbooks/backup-restore.md), § 7.1) | tout ce qui est écrit après l'instant choisi | Dernier recours : l'école devra ressaisir |
| Une école quitte le service | Copie complète de ses données remise à son propriétaire, puis école archivée, données gardées ([procédure](../runbooks/donnees-d-une-ecole.md)) | aucune | Durée de conservation après l'archivage : à décider (Q29) |

Après tout retour arrière : vérifier le service ([incidents](../runbooks/incidents.md),
§ 4.1, étape 7), prévenir (§ 5), rédiger un post-mortem.

### 4.4 Si le pilote est défavorable

1. Le lancement est suspendu ; les défauts sont classés selon le plan, § 6.2.
2. Chaque école pilote choisit : continuer, ou reprendre son ancien fonctionnement avec ses
   rapports et ses listes.
3. Une nouvelle période de pilote est fixée.
4. Le Product Owner tranche entre un report, un périmètre réduit et écrit, ou la rentrée
   suivante. Aucun test n'est sauté pour tenir la date.

## 5. Communication

### 5.1 Qui prévenir, quand

L'équipe parle aux directions ; chaque école parle à ses familles, avec les textes
ci-dessous. Le SMS n'existe pas au MVP : les messages aux familles tiennent en quelques
lignes pour que l'école puisse les transmettre par ses propres moyens.

| Moment | Écoles | Familles | Qui envoie aux écoles | Modèle |
|---|---|---|---|---|
| Ouverture | 10 jours avant, puis la veille | le jour même, par l'école | Product Owner | A, F1 |
| Maintenance prévue | 3 jours avant, hors heures de classe et de caisse | non, sauf coupure en journée | Support | B |
| Panne de plus de 15 min | tout de suite, puis toutes les 30 min | si elle dure plus de 2 h | Product Owner | C, F2 |
| Retour à la normale | dans les 15 min | si elles ont été prévenues | Product Owner | D, F3 |
| Retour arrière ou restauration | avant de le faire si possible | si une donnée visible par elles change | Product Owner | E |
| Bulletin publié faux, puis corrigé | la direction, avant la nouvelle publication | le jour de la correction, par l'école | Product Owner | F4 |
| Report du lancement | le jour de la décision | par l'école | Product Owner | F |
| Données vues par une personne non autorisée | après avis du conseil juridique, sans attendre la fin de l'enquête | selon cet avis | Product Owner | G |

### 5.2 Modèles pour les écoles

**A. Ouverture**

> Objet : Ouverture de votre espace le [date]
>
> Bonjour,
> Votre espace ouvre le [date] à [heure]. Ce jour-là, chaque membre du personnel reçoit une
> invitation par e-mail pour choisir son mot de passe.
> À faire avant : vérifier la liste du personnel et les adresses e-mail, choisir la personne
> qui aidera les autres.
> Formation : [date, lieu ou lien]. Aide : [numéro], de [heure] à [heure].
> Gardez votre fonctionnement actuel jusqu'au [date] : les deux se font en parallèle.

**B. Maintenance prévue**

> Objet : Service arrêté le [date] de [heure] à [heure]
>
> Bonjour,
> Le service sera arrêté le [date] de [heure] à [heure], heure de Kinshasa, pour une mise à
> jour. Pendant ce temps, l'appel et les notes restent possibles sur téléphone pour les
> classes déjà ouvertes ; ils partiront au retour du réseau. Encaissement et paie attendront.
> Aucune action de votre part.

**C. Panne en cours**

> Objet : Service perturbé depuis [heure]
>
> Bonjour,
> Depuis [heure], [ce qui ne marche pas]. [Ce qui marche encore.]
> En attendant : notez les paiements sur votre carnet, avec l'heure et le montant, sans les
> ressaisir tant que nous ne vous l'avons pas dit. L'appel et les notes restent possibles sur
> téléphone.
> Prochain message à [heure], même sans nouvelle.

**D. Retour à la normale**

> Objet : Service rétabli à [heure]
>
> Bonjour,
> Le service fonctionne de nouveau depuis [heure]. L'arrêt a duré [durée].
> Vos données : [aucune perte / les saisies faites entre [heure] et [heure] sont à refaire :
> liste jointe].
> À faire : ouvrir les téléphones avec du réseau pour envoyer les saisies en attente, puis
> vérifier votre dernière caisse.
> Nous vous dirons ce qui s'est passé et ce que nous changeons avant le [date].

**E. Retour à la version précédente, ou restauration**

> Objet : Nous revenons à la version précédente
>
> Bonjour,
> La mise à jour du [date] a un défaut : [conséquence pour l'école, sans terme technique].
> Nous revenons à la version précédente à [heure]. Coupure prévue : [durée].
> Vos données : [aucune perte / tout ce qui a été saisi après [heure] sera à refaire. Nous
> vous envoyons la liste].
> Ne saisissez aucun paiement entre [heure] et notre message de reprise.

**F. Report du lancement**

> Objet : L'ouverture est reportée au [date ou « date à confirmer avant le … »]
>
> Bonjour,
> Nous reportons l'ouverture prévue le [date]. Raison : [une phrase vraie].
> Votre école garde son fonctionnement actuel. Ce qui a été saisi reste en place ; nous
> pouvons vous en remettre les listes et les rapports.
> Prochaine nouvelle le [date]. Votre interlocuteur : [numéro].

**G. Données vues par une personne non autorisée** — à faire relire par le conseil juridique

> Objet : Information importante sur vos données
>
> Bonjour,
> Le [date] à [heure], nous avons constaté que [quelles données] de [nombre] personnes de
> votre école ont pu être vues par [qui, sans nommer une autre école].
> Nous avons fermé cet accès le [date] à [heure]. [Ce que nous savons ; ce que nous
> cherchons encore.]
> À faire de votre côté : [changer les mots de passe / prévenir les personnes de la liste
> jointe / rien].
> Nous vous appelons aujourd'hui et vous écrirons de nouveau le [date].

### 5.3 Modèles pour les familles, envoyés par l'école

**F1. Ouverture**

> [Nom de l'école] : vous pouvez suivre l'appel, les notes, les bulletins et les frais de
> votre enfant. Ouvrez l'invitation reçue par e-mail et choisissez un mot de passe. Ne le
> donnez à personne, même à l'école. Pas d'e-mail ? Passez au secrétariat.

**F2. Panne**

> [Nom de l'école] : le suivi en ligne est arrêté depuis [heure]. Les cours continuent. [La
> caisse note les paiements sur carnet et vous remet un reçu signé / est fermée jusqu'au
> retour.] Ne payez pas deux fois. Nous vous préviendrons du retour.

**F3. Retour à la normale**

> [Nom de l'école] : le suivi en ligne fonctionne de nouveau. [Un paiement fait le [date]
> n'apparaît pas ? Présentez votre reçu au secrétariat.]

**F4. Bulletin corrigé**

> [Nom de l'école] : le bulletin de [période] a été corrigé le [date]. La version en ligne est
> la bonne. Pour une explication, adressez-vous au titulaire de la classe.

## 6. Pièces à joindre avant la décision

- [ ] Ce dossier, avec les treize critères « Démontré »
- [ ] Rapport de pilote signé par les écoles, avec les mesures du plan, § 7.3
- [ ] Rapport du test d'intrusion et suites données
- [ ] Résultats de l'essai de charge, exécutable de production
- [ ] Relevé d'un exercice de restauration réussi en staging
- [ ] Relevé d'un retour arrière réussi en staging
- [ ] Audit d'accessibilité et parité sur appareils réels ; écarts acceptés par écrit
- [ ] Avis juridique sur l'hébergement (Q29) et règles de paie validées (Q28)
- [ ] Astreinte, canal et annuaire en place ; un incident fictif joué
- [ ] CI entièrement verte sur la version livrée, avec son numéro de commit

## 7. Décision

À remplir le jour de la revue. Les noms et signatures restent dans l'exemplaire privé.

| Avis | Rôle | Favorable / défavorable | Réserves | Date |
|---|---|---|---|---|
| Sécurité (droit de veto) | Sécurité | | | |
| Exploitation (droit de veto) | DevOps / SRE | | | |
| Technique | Responsable technique | | | |
| **Décision** | **Product Owner** | GO / NO-GO | | |

Version concernée : `________` · Commit : `________` · Dérogations acceptées, chacune avec sa
mesure de compensation et son échéance : ________

## 8. Ce qui reste, par responsable

| Qui | À fournir | Échéance du plan |
|---|---|---|
| Product Owner | Fournisseur d'e-mail | 30 novembre 2026, **dépassée** |
| Product Owner | Compte et budget AWS | 15 décembre 2026, **dépassée** |
| Product Owner | Règles de paie (Q28), avec un expert-comptable | 31 janvier 2027 |
| Product Owner | Avis juridique (Q29) ; conventions avec les écoles pilotes | 31 mars 2027 |
| Product Owner | Validation des § 4 et 5 ; astreinte nommée | avant le pilote |
| DevOps / SRE | Staging puis production ; exercice de restauration ; retour arrière essayé ; alertes branchées | dès le compte AWS ouvert |
| Backend | Contrat OpenAPI ; tests de paie de référence ; une CI entièrement verte | avant le gel du 16 juillet 2027 |
| Sécurité | Test d'intrusion ; matrice d'audit à jour | réservation 30 avril 2027 |
| QA | Essais sur appareils réels ; essai de charge consigné ; parcours d'inscription complet ; ancienne version essayée sur le nouveau schéma | 30 avril 2027, puis pilote |
| Mobile | Magasins, signature, notifications push | 31 mars et 16 juillet 2027 |
