# Matrice des permissions : qui lit, qui écrit

Le § 5 est écrit par un script à partir du code : les rôles et les droits semés par les
migrations, puis le droit que chaque route demande vraiment. Les § 1 à 4 sont une relecture,
faite le 25 décembre 2026 (US-25-02).

```bash
node scripts/securite/matrice-permissions.mjs              # réécrit le § 5
node scripts/securite/matrice-permissions.mjs --verifier   # échoue s'il est périmé
```

Le script s'arrête sur une instruction SQL ou une route qu'il ne sait pas lire. Il lit le texte
du code, sans l'exécuter : le test `les_roles_systeme_et_saas_sont_fournis_avec_la_matrice_attendue`
(`socle/src/roles_tests.rs`) reste la preuve pour les rôles, et les tests d'accès de chaque module
pour les routes. Le modèle des droits est décrit dans [roles-permissions.md](roles-permissions.md).

## 1. Constats de la relecture

### Tranché le 26 décembre 2026 (migration 0079)

Le PRD (§ 9.2) dit la portée et le métier de chaque rôle ; ces quatre écarts lui sont ramenés. Un
rôle déjà attribué garde sa portée : personne n'est limité sans qu'on le décide.

| Rôle | Avant | Maintenant | Preuve |
|---|---|---|---|
| Surveillant | Attribué sans portée, il voyait toute l'école, et une invitation l'attribuait toujours ainsi | L'attribution et l'invitation demandent où il vaut : des classes, un niveau, un campus, ou toute l'école, dite en toutes lettres (`SCOPE_REQUIRED`) | `le_surveillant_demande_une_portee_et_toute_l_ecole_se_dit` (`socle/src/attributions_portees_tests.rs`) |
| Surveillant | Il faisait l'appel sans traiter les justificatifs | `attendance.justify`, dans ses classes seulement (UX-ATT-04) | `un_surveillant_traite_les_justificatifs_de_ses_classes_seulement` (`module-attendance/tests/api.rs`) |
| Comptable | `employee.create`, `employee.update` : qui prépare la paie créait aussi les personnes payées | Il lit le personnel, sans créer ni modifier personne | `chaque_acces_exige_sa_permission` (`module-staff/tests/api/employes.rs`) |
| Bibliothécaire | `employee.read` ouvrait téléphone et adresse du personnel | Il lit les enseignants (`teacher.read`), pas le personnel | le même test |

**Applicabilité (FR-IAM-007).** L'école dit si elle est privée, conventionnée ou publique
(Configuration, Établissement). Le rôle Promoteur ne se donne que dans une école privée ; qui l'a déjà
le garde, et une école qui n'a rien dit garde tous ses rôles
(`le_promoteur_ne_se_donne_que_dans_une_ecole_privee`). Le Directeur dirige le fondamental : là où il y
a aussi un secondaire, l'écran propose déjà ses niveaux, et l'administrateur peut choisir toute
l'école. Limité à des niveaux, un rôle n'ouvre ni les comptes, ni le personnel, ni les réglages, qui
valent pour l'école entière : l'écran le dit.

### Droits qui manquent

| Rôle | Manque | Effet | À décider |
|---|---|---|---|
| Directeur | `salary.read` | Il approuve la paie (`payroll.approve`) en voyant sa masse salariale par devise, brute et nette (décision 17), mais pas le salaire de chacun (`sans_salary_read_aucun_montant_n_est_rendu`, `module-payroll/tests/api/droits.rs`) : il ne peut pas repérer une erreur sur une personne. | Lui donner `salary.read`, si l'école l'accepte |
| Directeur | `expense.manage`, `payment.refund`, `fee.manage`, `payroll.pay` | Voir « École sans promoteur au quotidien » | Une permission d'accord distincte, donnée au directeur |

**École sans promoteur au quotidien.** Le premier compte d'une école reçoit toujours le rôle
Promoteur et la propriété du compte (`socle/src/plateforme.rs`) : il les reçoit avant que l'école ait
pu dire si elle est privée. Si cette personne n'agit pas chaque jour, un comptable et un directeur ne
peuvent accorder ni dépense, ni remboursement, ni remise (le comptable en est l'auteur, le directeur
n'a pas le droit), ni verser une paie (le comptable l'a préparée, le directeur l'a approuvée). Ce
n'est pas une faille : c'est une école qui attend, ou qui prête son mot de passe. Le remède existe sans
code : le propriétaire crée un rôle personnalisé « Approbation » (`expense.manage`, `payment.refund`,
`fee.manage`) et le donne au directeur. À proposer pendant la mise en service.

**Droits sans effet.** Six permissions ne commandent aucune route (fin du § 5) : quatre de la
bibliothèque, `exam.publish` (la publication suit `grade.publish`) et `notification.template.manage`.
Les accorder ne donne rien : l'éditeur de rôles ne les propose plus (`permissions-lisibles.ts`), en
attendant leur écran.

### Qui prépare, qui approuve, qui paie

La séparation est tenue par le code, pas par les rôles : Promoteur a tout, et une seule permission
couvre toutes les étapes d'une dépense, d'un remboursement ou d'une remise.

| Opération | Prépare | Approuve | Paie | Ce qui l'impose | Exigence |
|---|---|---|---|---|---|
| Paie | `payroll.create` | `payroll.approve` | `payroll.pay` | Trois personnes différentes ; approuver sa propre paie demande un motif, inscrit au journal. `approuver_sa_propre_paie_demande_une_exception_motivee` (`module-payroll/tests/api/cycles.rs`) | PRD BR-PAY-05, § 9.3 |
| Annulation d'une paie approuvée | `payroll.create` ou `payroll.approve` | `payroll.approve` | sans objet | Un cycle inverse, demandé par l'un et approuvé par un autre (décision 37) | PRD BR-PAY-05 |
| Avance sur salaire | `salary.manage` | `payroll.approve` | retenue sur la paie | Pas le demandeur, jamais la sienne. `nul_n_approuve_sa_propre_avance` (`module-payroll/tests/api/rubriques.rs`) | PRD BR-PAY-05 |
| Remboursement | `payment.refund` | `payment.refund` | `payment.refund` | Une autre personne approuve ; **la même peut ensuite verser**. `un_remboursement_se_demande_s_approuve_par_un_autre_puis_se_verse` (`module-cash/tests/api/remboursements.rs`) | PRD FR-FIN-009 |
| Dépense | `expense.manage` | `expense.manage` | `expense.manage` | Une autre personne approuve ; **la même peut ensuite payer** (`exiger_autre_personne`, `module-cash/src/depenses.rs`) | PRD FR-FIN-015 : « selon les permissions » |
| Remise | `fee.manage` | `fee.manage` | sans objet | Une autre personne décide. `une_remise_est_decidee_par_une_autre_personne` (`module-finance/tests/api.rs`) | — |
| Taux de change | `exchange_rate.manage` | `exchange_rate.manage` | sans objet | Rien : la même personne saisit et valide. C'est le choix du PRD | PRD FR-FIN-023 |
| Annulation d'un paiement ou d'une facture | `payment.update`, `invoice.void` | sans objet | sans objet | Une seule personne, avec un motif et la confirmation de son identité | Architecture § 7.4 |

Le cumul le plus fort est celui du comptable : il fixe le salaire (`salary.manage`), prépare la paie et
en verse d'autres. Il ne peut ni créer la personne ou son contrat, ni approuver, ni verser la paie
qu'il a préparée.

### Confirmation d'identité

Toutes les actions que l'architecture (§ 7.4) cite la demandent : paie, annulations, rôle sensible,
ouverture de l'école au support, gros export. Un taux de change validé ne se modifie pas : on en saisit
un autre. La colonne « Contrôles » du § 5 la signale, sauf pour les rôles, où elle dépend des
permissions accordées (`donner_un_role_sensible_demande_de_confirmer_son_identite`). Pour une dépense,
seule l'annulation après paiement la demande, pas l'accord ni le paiement.

## 2. Comment lire le § 5

Une permission ne suffit jamais seule (PRD BR-IAM-05) : le serveur vérifie d'abord la session en
base, l'appartenance active à l'école et le module souscrit, puis le périmètre. Hors périmètre, la
réponse est « introuvable », jamais « interdit ».

## 3. Périmètre : ce que chacun voit

| Rôle | Voit |
|---|---|
| Parent | Ses enfants, par un lien actif et vérifié |
| Élève | Lui-même |
| Enseignant | Les classes et les cours où il est affecté, et la classe dont il est titulaire |
| Autre rôle, sans portée | Toute l'école |
| Rôle attribué avec une portée | Le campus, le niveau, la section ou la classe désignés |
| Propriétaire du compte | Toute l'école |

Le calcul est dans `socle/src/perimetre.rs`, permission par permission ; ses preuves sont
`chaque_role_ne_voit_que_son_perimetre` et `un_lien_termine_ou_un_eleve_archive_ferme_l_acces_immediatement`
(`socle/src/perimetre_tests.rs`).

## 4. Routes sans permission : pourquoi

**Sans session.** Ce sont les étapes qui en ouvrent une, et des sondes.

| Routes | Ce qui les protège |
|---|---|
| `auth/login`, `auth/select-tenant`, `auth/mfa/verify`, `auth/refresh` | Mot de passe, ticket de cinq minutes, code à usage unique ou jeton de rafraîchissement ; essais ralentis par compte |
| `auth/request-password-reset`, `auth/reset-password`, `auth/verify-email`, `auth/resend-verification`, `invitations/accept` | Jeton haché en base, à usage unique et limité dans le temps ; même réponse, que le compte existe ou non |
| `auth/logout` | Le jeton présenté est la preuve ; ne fait que fermer |
| `downloads/{token}` | Lien signé de cinq minutes vers un seul PDF. À l'ouverture, la session qui l'a demandé, l'abonnement, le droit et le périmètre sont revérifiés (`un_lien_deja_emis_suit_le_droit_du_moment`, `api/tests/liens_signes.rs`) |
| `/health/*`, `/version`, `/metrics` | Aucune donnée personnelle. `/metrics` doit rester inaccessible depuis Internet : c'est une règle du réseau, pas du code |

**Session seule.** `auth/session`, `auth/sessions*`, `auth/mfa*`, `auth/step-up`, `auth/switch-tenant` :
chacun n'agit que sur son propre compte, et l'établissement choisi est revérifié
(`plusieurs_appartenances_exigent_le_choix_puis_reverifient_l_autorisation`). `POST downloads` ne
rend qu'un lien : le droit se vérifie à son ouverture.

**Tout membre de l'école.** Le droit dépend de la donnée, pas du rôle.

| Routes | Règle appliquée |
|---|---|
| `family/*` | Lien actif et vérifié avec l'enfant, ou l'élève lui-même (`module-family/tests/api/intrusions.rs`) |
| `finance/receipts/{id}/pdf` | Son enfant, sinon `payment.read` dans son périmètre (`un_parent_n_ouvre_que_les_recus_de_ses_enfants`) |
| `report-cards/{id}/pdf` | Bulletin publié de sa famille, sinon un droit sur les bulletins dans son périmètre |
| `payroll/me/payslips`, `payroll/payslips/{id}` et son PDF | Sa propre fiche, sinon `payroll.read` et `salary.read` ; consultation inscrite au journal |
| `notifications*` (sauf annonces) | Les siennes seulement |
| `reports/dashboard` | Chaque bloc suit sa propre permission |
| `staff/me/workload` | Sa propre charge |
| `sync/pull`, `sync/push` | Chaque élément suit le périmètre, chaque saisie est jugée une par une (`la_synchronisation_ne_contourne_pas_l_abonnement`) |
| `subscriptions/modules`, `school/images/{genre}`, `me` | Modules ouverts, logo de l'école (la signature demande `tenant.settings.read`), son propre profil |

## 5. Données lues dans le code

<!-- GENERE : debut (scripts/securite/matrice-permissions.mjs) -->

106 permissions (91 d'établissement, 15 de plateforme), 12 rôles d'établissement, 2 rôles de plateforme, 518 routes.

### Rôles système

| Abrégé | Rôle | Lit | Écrit | Secondaire seulement |
|---|:--|:--|:--|:--|
| PRO | Promoteur (`PROMOTEUR`) | 28 | 63 |  |
| DIR | Directeur (`DIRECTEUR`) | 27 | 47 |  |
| PRE | Préfet des études (`PREFET_ETUDES`) | 15 | 20 | oui |
| DE | Directeur des études (`DIRECTEUR_ETUDES`) | 13 | 8 | oui |
| DD | Directeur des disciplines (`DIRECTEUR_DISCIPLINES`) | 8 | 5 | oui |
| SUR | Surveillant (`SURVEILLANT`) | 5 | 3 | oui |
| COM | Comptable (`COMPTABLE`) | 17 | 13 |  |
| BIB | Bibliothécaire (`BIBLIOTHECAIRE`) | 6 | 4 |  |
| ENS | Enseignant (`ENSEIGNANT`) | 9 | 7 |  |
| PAR | Parent / Tuteur (`PARENT`) | 12 | 0 |  |
| ELE | Élève (`ELEVE`) | 10 | 0 |  |
| PER | Personnel (`PERSONNEL`) | 0 | 0 |  |

« Lit » et « Écrit » comptent les permissions. Le périmètre (ses classes, ses enfants) réduit encore ce que chacun voit : § 3.

### Permission par permission

**Établissement**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `tenant.settings.read` | x | x | x | x |  |  | x |  |  |  |  |  |
| `tenant.settings.update` | x | x |  |  |  |  |  |  |  |  |  |  |
| `tenant.subscription.read` | x | x |  |  |  |  | x |  |  |  |  |  |

**Structure scolaire**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `academic.year.manage` | x | x | x | x |  |  |  |  |  |  |  |  |
| `academic.structure.manage` | x | x | x | x |  |  |  |  |  |  |  |  |
| `academic.class.read` | x | x | x | x | x | x | x | x | x |  | x |  |
| `academic.class.manage` | x | x | x | x |  |  |  |  |  |  |  |  |
| `academic.subject.manage` | x | x | x | x |  |  |  |  |  |  |  |  |
| `academic.timetable_slot.manage` | x | x | x | x |  |  |  |  |  |  |  |  |

**Comptes et rôles**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `user.read` | x | x | x |  |  |  |  |  |  |  |  |  |
| `user.create` | x | x |  |  |  |  |  |  |  |  |  |  |
| `user.update` | x | x |  |  |  |  |  |  |  |  |  |  |
| `user.disable` | x | x |  |  |  |  |  |  |  |  |  |  |
| `user.session.revoke` | x | x |  |  |  |  |  |  |  |  |  |  |
| `role.read` | x | x |  |  |  |  |  |  |  |  |  |  |
| `role.create` | x | x |  |  |  |  |  |  |  |  |  |  |
| `role.update` | x | x |  |  |  |  |  |  |  |  |  |  |
| `role.assign` | x | x |  |  |  |  |  |  |  |  |  |  |
| `role.delete` | x |  |  |  |  |  |  |  |  |  |  |  |

**Élèves et familles**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `student.read` | x | x | x | x | x | x | x | x | x | x | x |  |
| `student.create` | x | x |  |  |  |  |  |  |  |  |  |  |
| `student.update` | x | x |  |  |  |  |  |  |  |  |  |  |
| `student.archive` | x | x |  |  |  |  |  |  |  |  |  |  |
| `student.restore` | x | x |  |  |  |  |  |  |  |  |  |  |
| `student.medical.read` | x | x |  |  |  |  |  |  |  |  |  |  |
| `enrollment.read` | x | x | x | x |  |  | x |  |  | x | x |  |
| `enrollment.create` | x | x |  |  |  |  |  |  |  |  |  |  |
| `enrollment.update` | x | x |  |  |  |  |  |  |  |  |  |  |
| `enrollment.transfer` | x | x |  |  |  |  |  |  |  |  |  |  |
| `parent.read` | x | x | x |  | x |  | x |  |  |  |  |  |
| `parent.link.manage` | x | x |  |  |  |  |  |  |  |  |  |  |

**Personnel**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `employee.read` | x | x |  |  |  |  | x |  |  |  |  |  |
| `employee.create` | x | x |  |  |  |  |  |  |  |  |  |  |
| `employee.update` | x | x |  |  |  |  |  |  |  |  |  |  |
| `employee.archive` | x | x |  |  |  |  |  |  |  |  |  |  |
| `contract.read` | x | x |  |  |  |  | x |  |  |  |  |  |
| `contract.create` | x | x |  |  |  |  |  |  |  |  |  |  |
| `contract.update` | x | x |  |  |  |  |  |  |  |  |  |  |
| `teacher.read` | x | x | x | x |  |  |  | x |  |  |  |  |
| `teacher.manage` | x | x | x |  |  |  |  |  |  |  |  |  |
| `assignment.manage` | x | x | x | x |  |  |  |  |  |  |  |  |

**Présences**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `attendance.read` | x | x | x | x | x | x |  |  | x | x | x |  |
| `attendance.create` | x | x |  |  | x | x |  |  | x |  |  |  |
| `attendance.update` | x | x |  |  | x | x |  |  | x |  |  |  |
| `attendance.justify` | x | x |  |  | x | x |  |  |  |  |  |  |

**Évaluations et bulletins**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `exam.read` | x | x | x | x |  |  |  |  | x | x | x |  |
| `exam.create` | x | x | x |  |  |  |  |  | x |  |  |  |
| `exam.update` | x | x | x |  |  |  |  |  | x |  |  |  |
| `exam.publish` | x | x | x |  |  |  |  |  |  |  |  |  |
| `grade.read` | x | x | x | x |  |  |  |  | x | x | x |  |
| `grade.create` | x | x | x |  |  |  |  |  | x |  |  |  |
| `grade.update` | x | x | x |  |  |  |  |  | x |  |  |  |
| `grade.publish` | x | x | x |  |  |  |  |  |  |  |  |  |
| `reportcard.read` | x | x | x | x |  |  |  |  | x | x | x |  |
| `reportcard.generate` | x | x | x |  |  |  |  |  |  |  |  |  |
| `reportcard.publish` | x | x | x |  |  |  |  |  |  |  |  |  |
| `reportcard.template.manage` | x | x | x |  |  |  |  |  |  |  |  |  |

**Emploi du temps**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `timetable.read` | x | x | x | x | x | x |  |  | x | x | x |  |
| `timetable.manage` | x | x | x | x |  |  |  |  |  |  |  |  |
| `timetable.publish` | x | x | x | x |  |  |  |  |  |  |  |  |

**Finances**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `fee.read` | x | x |  |  |  |  | x |  |  | x |  |  |
| `fee.manage` | x |  |  |  |  |  | x |  |  |  |  |  |
| `invoice.read` | x | x |  |  |  |  | x |  |  | x |  |  |
| `invoice.create` | x |  |  |  |  |  | x |  |  |  |  |  |
| `invoice.update` | x |  |  |  |  |  | x |  |  |  |  |  |
| `invoice.void` | x |  |  |  |  |  | x |  |  |  |  |  |
| `payment.read` | x | x |  |  |  |  | x |  |  | x |  |  |
| `payment.create` | x |  |  |  |  |  | x |  |  |  |  |  |
| `payment.update` | x |  |  |  |  |  | x |  |  |  |  |  |
| `payment.refund` | x |  |  |  |  |  | x |  |  |  |  |  |
| `expense.read` | x | x |  |  |  |  | x |  |  |  |  |  |
| `expense.manage` | x |  |  |  |  |  | x |  |  |  |  |  |
| `exchange_rate.manage` | x |  |  |  |  |  | x |  |  |  |  |  |

**Paie**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `payroll.read` | x | x |  |  |  |  | x |  |  |  |  |  |
| `payroll.create` | x |  |  |  |  |  | x |  |  |  |  |  |
| `payroll.approve` | x | x |  |  |  |  |  |  |  |  |  |  |
| `payroll.pay` | x |  |  |  |  |  | x |  |  |  |  |  |
| `salary.read` | x |  |  |  |  |  | x |  |  |  |  |  |
| `salary.manage` | x |  |  |  |  |  | x |  |  |  |  |  |

**Bibliothèque**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `library.read` | x | x |  |  |  |  |  | x | x | x | x |  |
| `library.manage` | x |  |  |  |  |  |  | x |  |  |  |  |
| `loan.create` | x |  |  |  |  |  |  | x |  |  |  |  |
| `loan.return` | x |  |  |  |  |  |  | x |  |  |  |  |

**Documents, notifications, rapports, journal**

| Permission | PRO | DIR | PRE | DE | DD | SUR | COM | BIB | ENS | PAR | ELE | PER |
|---|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|:--|
| `notification.send` | x | x | x |  | x |  |  |  |  |  |  |  |
| `notification.template.manage` | x | x |  |  |  |  |  |  |  |  |  |  |
| `document.read` | x | x | x | x | x | x | x | x | x | x | x |  |
| `document.upload` | x | x | x |  | x |  | x | x | x |  |  |  |
| `document.delete` | x | x |  |  |  |  |  |  |  |  |  |  |
| `report.read` | x | x | x | x | x |  | x | x |  |  |  |  |
| `report.export` | x | x | x | x | x |  | x |  |  |  |  |  |
| `audit.read` | x | x |  |  |  |  |  |  |  |  |  |  |

### Plateforme

| Permission | SUPER_ADMIN | SUPER_COMPTABLE |
|---|:--|:--|
| `saas.tenant.read` | x |  |
| `saas.tenant.approve` | x |  |
| `saas.tenant.suspend` | x |  |
| `saas.tenant.archive` | x |  |
| `saas.plan.manage` | x |  |
| `saas.subscription.read` | x | x |
| `saas.subscription.manage` | x |  |
| `saas.billing.read` | x | x |
| `saas.billing.manage` |  | x |
| `saas.expense.manage` |  | x |
| `saas.report.export` |  | x |
| `saas.admin.manage` | x |  |
| `saas.settings.manage` | x |  |
| `saas.stats.read` | x | x |
| `saas.support.access` | x |  |

### Ce que chaque route exige

« Partout » : un rôle limité à certaines classes est refusé. « Périmètre » : la route filtre aussi par classe, cours, élève ou propriétaire. « Confirmation » : mot de passe ou second facteur saisi depuis moins de cinq minutes.

**module-academic**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/academics/class-settings` | `academic.class.read` ou `academic.structure.manage` |  | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| PUT `/api/v1/academics/class-settings` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/academics/class-settings/preview` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/academics/class-subjects/{id}` | `academic.class.manage` |  | PRO DIR PRE DE |
| POST `/api/v1/academics/class-subjects/{id}/deactivate` | `academic.class.manage` |  | PRO DIR PRE DE |
| GET `/api/v1/academics/classes` | `academic.class.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| POST `/api/v1/academics/classes` | `academic.class.manage` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/academics/classes/{id}` | `academic.class.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| PUT `/api/v1/academics/classes/{id}` | `academic.class.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/academics/classes/{id}/archive` | `academic.class.manage` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/academics/classes/{id}/students` | `academic.class.read` ; selon le cas `student.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| GET `/api/v1/academics/classes/{id}/subjects` | `academic.class.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| POST `/api/v1/academics/classes/{id}/subjects` | `academic.class.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/academics/classes/{id}/subjects/apply-offering` | `academic.class.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/academics/cycles` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/academics/cycles/{id}` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/academics/grades` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/academics/grades/{id}` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/academics/offerings` | `academic.class.read` ou `academic.subject.manage` |  | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| PUT `/api/v1/academics/offerings` | `academic.subject.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/academics/offerings/copy` | `academic.subject.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/academics/sections` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/academics/sections/{id}` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/academics/structure` | `academic.class.read` ou `academic.structure.manage` |  | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| POST `/api/v1/academics/structure/initialize` | `academic.structure.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/academics/subjects` | `academic.class.read` ou `academic.subject.manage` |  | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| POST `/api/v1/academics/subjects` | `academic.subject.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/academics/subjects/{id}` | `academic.subject.manage` | partout | PRO DIR PRE DE |

**module-tenant**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| DELETE `/api/v1/academics/periods/{id}` | `academic.year.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/academics/periods/{id}` | `academic.year.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/academics/periods/{id}/status` | `academic.year.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/academics/years` | `academic.class.read` ou `academic.year.manage` |  | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| POST `/api/v1/academics/years` | `academic.year.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/academics/years/{id}` | `academic.class.read` ou `academic.year.manage` |  | PRO DIR PRE DE DD SUR COM BIB ENS ELE |
| PUT `/api/v1/academics/years/{id}` | `academic.year.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/academics/years/{id}/activate` | `academic.year.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/academics/years/{id}/close` | `academic.year.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/academics/years/{id}/periods` | `academic.year.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/academics/years/{id}/reopen` | `academic.year.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/academics/years/template` | `academic.year.manage` |  | PRO DIR PRE DE |
| GET `/api/v1/school` | `tenant.settings.read` |  | PRO DIR PRE DE COM |
| PUT `/api/v1/school` | `tenant.settings.update` | partout | PRO DIR |
| GET `/api/v1/school/campuses` | `tenant.settings.read` |  | PRO DIR PRE DE COM |
| POST `/api/v1/school/campuses` | `tenant.settings.update` | partout | PRO DIR |
| PUT `/api/v1/school/campuses/{id}` | `tenant.settings.update` | partout | PRO DIR |
| DELETE `/api/v1/school/images/{genre}` | `tenant.settings.update` ; selon le cas `tenant.settings.read` | partout | PRO DIR |
| GET `/api/v1/school/images/{genre}` | membre actif ; selon le cas `tenant.settings.read` |  | tout membre |
| PUT `/api/v1/school/images/{genre}` | `tenant.settings.update` ; selon le cas `tenant.settings.read` | partout | PRO DIR |
| GET `/api/v1/school/numbering` | `tenant.settings.read` |  | PRO DIR PRE DE COM |
| PUT `/api/v1/school/numbering` | `tenant.settings.update` | partout | PRO DIR |
| GET `/api/v1/school/setup` | `tenant.settings.read` |  | PRO DIR PRE DE COM |

**module-assessment**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/assessment/appreciations` | `tenant.settings.read` ou `tenant.settings.update` ou `exam.create` |  | PRO DIR PRE DE COM ENS |
| PUT `/api/v1/assessment/appreciations` | `tenant.settings.update` | partout | PRO DIR |
| GET `/api/v1/assessment/categories` | `tenant.settings.read` ou `tenant.settings.update` ou `exam.create` |  | PRO DIR PRE DE COM ENS |
| POST `/api/v1/assessment/categories` | `tenant.settings.update` | partout | PRO DIR |
| PUT `/api/v1/assessment/categories/{id}` | `tenant.settings.update` | partout | PRO DIR |
| GET `/api/v1/assessment/courses` | `exam.read` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| GET `/api/v1/assessment/courses/{id}` | `exam.read` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| GET `/api/v1/assessment/courses/{id}/gradebook` | `grade.read` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| GET `/api/v1/assessment/decision-rules` | `tenant.settings.read` ou `tenant.settings.update` ou `exam.create` |  | PRO DIR PRE DE COM ENS |
| POST `/api/v1/assessment/decision-rules` | `tenant.settings.update` | partout | PRO DIR |
| PUT `/api/v1/assessment/decision-rules/{id}` | `tenant.settings.update` | partout | PRO DIR |
| GET `/api/v1/assessment/evaluations` | `exam.read` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| POST `/api/v1/assessment/evaluations` | `exam.create` | périmètre | PRO DIR PRE ENS |
| DELETE `/api/v1/assessment/evaluations/{id}` | `exam.update` |  | PRO DIR PRE ENS |
| GET `/api/v1/assessment/evaluations/{id}` | `exam.read` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| PUT `/api/v1/assessment/evaluations/{id}` | `exam.update` | périmètre | PRO DIR PRE ENS |
| POST `/api/v1/assessment/evaluations/{id}/hide` | `grade.publish` |  | PRO DIR PRE |
| GET `/api/v1/assessment/evaluations/{id}/marks` | `grade.read` |  | PRO DIR PRE DE ENS PAR ELE |
| PUT `/api/v1/assessment/evaluations/{id}/marks` | `grade.create` ou `grade.update` |  | PRO DIR PRE ENS |
| POST `/api/v1/assessment/evaluations/{id}/publish` | `grade.publish` |  | PRO DIR PRE |
| POST `/api/v1/assessment/evaluations/{id}/show` | `grade.publish` |  | PRO DIR PRE |
| POST `/api/v1/assessment/marks/{id}/correct` | `grade.update` | périmètre | PRO DIR PRE ENS |
| GET `/api/v1/assessment/marks/{id}/history` | `grade.read` |  | PRO DIR PRE DE ENS PAR ELE |
| GET `/api/v1/assessment/missing-marks` | `grade.read` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| POST `/api/v1/assessment/missing-marks/remind` | `grade.publish` | périmètre | PRO DIR PRE |
| GET `/api/v1/assessment/results` | `grade.read` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| POST `/api/v1/assessment/results/compute` | `grade.update` | périmètre | PRO DIR PRE ENS |
| GET `/api/v1/assessment/schemes` | `tenant.settings.read` ou `tenant.settings.update` ou `exam.create` |  | PRO DIR PRE DE COM ENS |
| POST `/api/v1/assessment/schemes` | `tenant.settings.update` | partout | PRO DIR |
| PUT `/api/v1/assessment/schemes/{id}` | `tenant.settings.update` | partout | PRO DIR |
| POST `/api/v1/assessment/schemes/{id}/duplicate` | `tenant.settings.update` | partout | PRO DIR |

**module-attendance**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/attendance/classes/{id}/summary` | `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| GET `/api/v1/attendance/justifications` | `attendance.justify` ou `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/attendance/justifications` | `attendance.justify` ou `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/attendance/justifications/{id}/document` | `attendance.justify` ou `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/attendance/justifications/{id}/document/{document}/complete` | `attendance.justify` ou `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/attendance/justifications/{id}/review` | `attendance.justify` | périmètre | PRO DIR DD SUR |
| GET `/api/v1/attendance/lessons` | `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| GET `/api/v1/attendance/sessions` | `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/attendance/sessions` | `attendance.create` | périmètre | PRO DIR DD SUR ENS |
| GET `/api/v1/attendance/sessions/{id}` | `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/attendance/sessions/{id}/conflicts` | `attendance.create` ou `attendance.update` |  | PRO DIR DD SUR ENS |
| POST `/api/v1/attendance/sessions/{id}/lock` | `attendance.update` | périmètre | PRO DIR DD SUR ENS |
| PUT `/api/v1/attendance/sessions/{id}/records` | `attendance.create` ou `attendance.update` |  | PRO DIR DD SUR ENS |
| POST `/api/v1/attendance/sessions/{id}/submit` | `attendance.create` | périmètre | PRO DIR DD SUR ENS |
| GET `/api/v1/attendance/students/{id}/history` | `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| GET `/api/v1/attendance/today` | `attendance.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |

**socle**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/audit/events` | `audit.read` | partout | PRO DIR |
| GET `/api/v1/audit/events/export` | `audit.read` | partout | PRO DIR |
| POST `/api/v1/auth/change-password` | session | confirmation |  |
| POST `/api/v1/auth/login` | aucune session |  |  |
| POST `/api/v1/auth/logout` | aucune session |  |  |
| GET `/api/v1/auth/mfa` | session |  |  |
| POST `/api/v1/auth/mfa/confirm` | session | confirmation |  |
| POST `/api/v1/auth/mfa/enroll` | session | confirmation |  |
| POST `/api/v1/auth/mfa/recovery-codes` | session | confirmation |  |
| POST `/api/v1/auth/mfa/replacement` | aucune session |  |  |
| POST `/api/v1/auth/mfa/verify` | aucune session |  |  |
| POST `/api/v1/auth/refresh` | aucune session |  |  |
| POST `/api/v1/auth/request-password-reset` | aucune session |  |  |
| POST `/api/v1/auth/resend-verification` | aucune session |  |  |
| POST `/api/v1/auth/reset-password` | aucune session |  |  |
| POST `/api/v1/auth/select-tenant` | aucune session |  |  |
| GET `/api/v1/auth/session` | session |  |  |
| GET `/api/v1/auth/sessions` | session |  |  |
| DELETE `/api/v1/auth/sessions/{session_id}` | session |  |  |
| POST `/api/v1/auth/sessions/revoke-others` | session |  |  |
| POST `/api/v1/auth/step-up` | session |  |  |
| POST `/api/v1/auth/switch-tenant` | session |  |  |
| POST `/api/v1/auth/verify-email` | aucune session |  |  |
| POST `/api/v1/downloads` | session |  |  |
| GET `/api/v1/downloads/{token}` | aucune session |  |  |
| GET `/api/v1/invitations` | `user.read` | partout | PRO DIR PRE |
| POST `/api/v1/invitations` | `user.create` | confirmation | PRO DIR |
| DELETE `/api/v1/invitations/{invitation_id}` | `user.create` | partout | PRO DIR |
| POST `/api/v1/invitations/{invitation_id}/resend` | `user.create` | partout, confirmation | PRO DIR |
| POST `/api/v1/invitations/accept` | aucune session |  |  |
| GET `/api/v1/me` | membre actif |  | tout membre |
| GET `/api/v1/permissions` | `role.read` |  | PRO DIR |
| POST `/api/v1/platform/accounts/mfa-replacement` | `saas.support.access` | confirmation | plateforme |
| GET `/api/v1/platform/applications` | `saas.tenant.read` |  | plateforme |
| GET `/api/v1/platform/applications/{application_id}` | `saas.tenant.read` |  | plateforme |
| POST `/api/v1/platform/applications/{application_id}/accept` | `saas.tenant.approve` | confirmation | plateforme |
| POST `/api/v1/platform/applications/{application_id}/hold` | `saas.tenant.approve` | confirmation | plateforme |
| POST `/api/v1/platform/applications/{application_id}/refuse` | `saas.tenant.approve` | confirmation | plateforme |
| GET `/api/v1/platform/tenants` | `saas.tenant.read` |  | plateforme |
| POST `/api/v1/platform/tenants` | `saas.tenant.approve` |  | plateforme |
| POST `/api/v1/platform/tenants/{tenant_id}/activate` | `saas.tenant.approve` |  | plateforme |
| POST `/api/v1/platform/tenants/{tenant_id}/archive` | `saas.tenant.archive` |  | plateforme |
| POST `/api/v1/platform/tenants/{tenant_id}/invitation` | `saas.tenant.approve` |  | plateforme |
| POST `/api/v1/platform/tenants/{tenant_id}/reactivate` | `saas.tenant.suspend` |  | plateforme |
| POST `/api/v1/platform/tenants/{tenant_id}/suspend` | `saas.tenant.suspend` |  | plateforme |
| GET `/api/v1/roles` | `role.read` |  | PRO DIR |
| GET `/api/v1/roles/custom` | `role.read` |  | PRO DIR |
| POST `/api/v1/roles/custom` | `role.create` |  | PRO DIR |
| DELETE `/api/v1/roles/custom/{role_id}` | `role.delete` |  | PRO |
| GET `/api/v1/roles/custom/{role_id}` | `role.read` |  | PRO DIR |
| PUT `/api/v1/roles/custom/{role_id}` | `role.update` | confirmation | PRO DIR |
| POST `/api/v1/roles/custom/{role_id}/activate` | `role.update` | confirmation | PRO DIR |
| POST `/api/v1/roles/custom/{role_id}/deactivate` | `role.update` | confirmation | PRO DIR |
| POST `/api/v1/school-applications` | aucune session |  |  |
| GET `/api/v1/school-applications/{token}` | aucune session |  |  |
| POST `/api/v1/school-applications/{token}/reply` | aucune session |  |  |
| POST `/api/v1/school-applications/resend` | aucune session |  |  |
| GET `/api/v1/tenant/education-levels` | `tenant.settings.read` |  | PRO DIR PRE DE COM |
| PUT `/api/v1/tenant/education-levels` | `tenant.settings.update` | partout | PRO DIR |
| GET `/api/v1/tenant/ownership` | `tenant.settings.read` |  | PRO DIR PRE DE COM |
| PUT `/api/v1/tenant/ownership` | `tenant.settings.update` | partout | PRO DIR |
| GET `/api/v1/users` | `user.read` | partout | PRO DIR PRE |
| GET `/api/v1/users/{user_id}` | `user.read` | partout | PRO DIR PRE |
| POST `/api/v1/users/{user_id}/archive` | `user.disable` | partout | PRO DIR |
| POST `/api/v1/users/{user_id}/deactivate` | `user.disable` | partout | PRO DIR |
| POST `/api/v1/users/{user_id}/password-reset` | `user.disable` | partout, confirmation | PRO DIR |
| POST `/api/v1/users/{user_id}/reactivate` | `user.disable` | partout, confirmation | PRO DIR |
| GET `/api/v1/users/{user_id}/roles` | `user.read` |  | PRO DIR PRE |
| POST `/api/v1/users/{user_id}/roles` | `role.assign` | confirmation | PRO DIR |
| DELETE `/api/v1/users/{user_id}/roles/{assignment_id}` | `role.assign` |  | PRO DIR |
| PUT `/api/v1/users/{user_id}/roles/{assignment_id}` | `role.assign` | confirmation | PRO DIR |
| GET `/api/v1/users/{user_id}/sessions` | `user.read` | partout | PRO DIR PRE |
| DELETE `/api/v1/users/{user_id}/sessions/{session_id}` | `user.session.revoke` | partout | PRO DIR |
| POST `/api/v1/users/{user_id}/sessions/revoke` | `user.session.revoke` | partout | PRO DIR |
| GET `/health/live` | aucune session |  |  |
| GET `/health/live/db` | aucune session |  |  |
| GET `/health/ready` | aucune session |  |  |
| GET `/metrics` | aucune session |  |  |
| GET `/version` | aucune session |  |  |

**module-reporting**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/closed-schools` | propriétaire d'une école fermée : ticket de sortie ou session |  |  |
| GET `/api/v1/closed-schools/{tenant_id}/data-exports` | propriétaire d'une école fermée : ticket de sortie ou session |  |  |
| POST `/api/v1/closed-schools/{tenant_id}/data-exports` | propriétaire d'une école fermée : ticket de sortie ou session | confirmation |  |
| GET `/api/v1/closed-schools/{tenant_id}/data-exports/{id}/files/{sequence}/download` | propriétaire d'une école fermée : ticket de sortie ou session | confirmation |  |
| GET `/api/v1/platform/tenants/{tenant_id}/data-exports` | session |  |  |
| POST `/api/v1/platform/tenants/{tenant_id}/data-exports` | session | confirmation |  |
| GET `/api/v1/reports/{report}` | `report.read` | périmètre | PRO DIR PRE DE DD COM BIB |
| GET `/api/v1/reports/{report}/export` | `report.export` | périmètre | PRO DIR PRE DE DD COM |
| POST `/api/v1/reports/{report}/exports` | `report.export` | confirmation | PRO DIR PRE DE DD COM |
| GET `/api/v1/reports/dashboard` | membre actif | périmètre | tout membre |
| GET `/api/v1/reports/exports` | `report.export` |  | PRO DIR PRE DE DD COM |
| GET `/api/v1/reports/exports/{id}/download` | `report.export` |  | PRO DIR PRE DE DD COM |
| GET `/api/v1/school/data-exports` | session |  |  |
| POST `/api/v1/school/data-exports` | session | confirmation |  |
| GET `/api/v1/school/data-exports/{id}/files/{sequence}/download` | session | confirmation |  |

**module-document**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/documents` | `document.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |
| POST `/api/v1/documents` | `document.upload` | périmètre | PRO DIR PRE DD COM BIB ENS |
| DELETE `/api/v1/documents/{id}` | `document.delete` ou `document.upload` | périmètre | PRO DIR PRE DD COM BIB ENS |
| GET `/api/v1/documents/{id}` | `document.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |
| POST `/api/v1/documents/{id}/complete` | `document.upload` | périmètre | PRO DIR PRE DD COM BIB ENS |
| GET `/api/v1/documents/{id}/download` | `document.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |
| POST `/api/v1/documents/{id}/scan` | `document.upload` | périmètre | PRO DIR PRE DD COM BIB ENS |
| GET `/api/v1/documents/settings` | `document.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |

**module-people**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/enrollments` | `enrollment.read` | périmètre | PRO DIR PRE DE COM PAR ELE |
| POST `/api/v1/enrollments` | `enrollment.create` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/{id}/abandon` | `enrollment.update` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/{id}/change-class` | `enrollment.transfer` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/{id}/complete` | `enrollment.update` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/{id}/confirm` | `enrollment.create` | périmètre | PRO DIR |
| GET `/api/v1/enrollments/{id}/fees` | `enrollment.read` ; selon le cas `fee.read` | périmètre | PRO DIR PRE DE COM PAR ELE |
| POST `/api/v1/enrollments/{id}/transfer` | `enrollment.transfer` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/{id}/withdraw` | `enrollment.update` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/batch` | `enrollment.create` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/batch/change-class` | `enrollment.transfer` | périmètre | PRO DIR |
| POST `/api/v1/enrollments/batch/complete` | `enrollment.update` | périmètre | PRO DIR |
| GET `/api/v1/guardians` | `parent.read` | périmètre | PRO DIR PRE DD COM |
| GET `/api/v1/guardians/{id}` | `parent.read` | périmètre | PRO DIR PRE DD COM |
| PUT `/api/v1/guardians/{id}` | `parent.link.manage` | périmètre | PRO DIR |
| POST `/api/v1/guardians/{id}/account` | `parent.link.manage` ; selon le cas `user.create` | périmètre | PRO DIR |
| DELETE `/api/v1/guardians/links/{id}` | `parent.link.manage` | périmètre | PRO DIR |
| PUT `/api/v1/guardians/links/{id}` | `parent.link.manage` | périmètre | PRO DIR |
| POST `/api/v1/guardians/links/{id}/verify` | `parent.link.manage` | périmètre | PRO DIR |
| GET `/api/v1/students` | `student.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |
| POST `/api/v1/students` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| GET `/api/v1/students/{id}` | `student.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |
| PUT `/api/v1/students/{id}` | `student.update` | périmètre | PRO DIR |
| POST `/api/v1/students/{id}/account` | `student.update` ; selon le cas `user.create` | périmètre | PRO DIR |
| POST `/api/v1/students/{id}/archive` | `student.archive` | périmètre | PRO DIR |
| POST `/api/v1/students/{id}/guardians` | `parent.link.manage` | périmètre | PRO DIR |
| GET `/api/v1/students/{id}/medical` | `student.medical.read` | périmètre | PRO DIR |
| PUT `/api/v1/students/{id}/medical` | `student.medical.read` ; selon le cas `student.update` | périmètre | PRO DIR |
| DELETE `/api/v1/students/{id}/photo` | `student.update` | périmètre | PRO DIR |
| GET `/api/v1/students/{id}/photo` | `student.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |
| PUT `/api/v1/students/{id}/photo` | `student.update` | périmètre | PRO DIR |
| POST `/api/v1/students/{id}/restore` | `student.restore` | périmètre | PRO DIR |
| GET `/api/v1/students/categories` | `student.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |
| POST `/api/v1/students/categories` | `student.update` ou `fee.manage` | périmètre | PRO DIR COM |
| PUT `/api/v1/students/categories/{id}` | `student.update` ou `fee.manage` | périmètre | PRO DIR COM |
| GET `/api/v1/students/duplicates` | `student.update` | périmètre | PRO DIR |
| POST `/api/v1/students/duplicates/dismiss` | `student.update` | périmètre | PRO DIR |
| POST `/api/v1/students/duplicates/restore` | `student.update` | périmètre | PRO DIR |
| GET `/api/v1/students/imports` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| POST `/api/v1/students/imports` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| DELETE `/api/v1/students/imports/{id}` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| GET `/api/v1/students/imports/{id}` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| POST `/api/v1/students/imports/{id}/cancel` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| PUT `/api/v1/students/imports/{id}/classes` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| POST `/api/v1/students/imports/{id}/confirm` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| GET `/api/v1/students/imports/{id}/file` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| GET `/api/v1/students/imports/{id}/rows` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| PUT `/api/v1/students/imports/{id}/rows` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| GET `/api/v1/students/imports/template` | `student.create` ; selon le cas `enrollment.create` | périmètre | PRO DIR |
| GET `/api/v1/students/photos` | `student.read` | périmètre | PRO DIR PRE DE DD SUR COM BIB ENS PAR ELE |

**module-family**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/family/children` | membre actif | périmètre | tout membre |
| GET `/api/v1/family/children/{id}/attendance` | membre actif | périmètre | tout membre |
| GET `/api/v1/family/children/{id}/finance` | membre actif | périmètre | tout membre |
| GET `/api/v1/family/children/{id}/marks` | membre actif | périmètre | tout membre |
| GET `/api/v1/family/children/{id}/report-cards` | membre actif | périmètre | tout membre |
| GET `/api/v1/family/children/{id}/timetable` | membre actif | périmètre | tout membre |

**module-finance**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/finance/balances` | `invoice.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/balances/export` | `invoice.read` ; selon le cas `report.export` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/balances/overview` | `invoice.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/balances/students/{id}` | `invoice.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/credit-notes/{id}/pdf` | `invoice.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/discounts` | `invoice.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/discounts` | `fee.manage` | périmètre | PRO COM |
| POST `/api/v1/finance/discounts/{id}/approve` | `fee.manage` | périmètre | PRO COM |
| POST `/api/v1/finance/discounts/{id}/reject` | `fee.manage` | périmètre | PRO COM |
| GET `/api/v1/finance/exchange-rates` | `fee.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/exchange-rates` | `exchange_rate.manage` | partout | PRO COM |
| PUT `/api/v1/finance/exchange-rates/{id}` | `exchange_rate.manage` | partout | PRO COM |
| POST `/api/v1/finance/exchange-rates/{id}/validate` | `exchange_rate.manage` | partout | PRO COM |
| GET `/api/v1/finance/exchange-rates/current` | `fee.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/fees` | `fee.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/fees` | `fee.manage` | partout | PRO COM |
| PUT `/api/v1/finance/fees/{id}` | `fee.manage` | partout | PRO COM |
| POST `/api/v1/finance/fees/{id}/archive` | `fee.manage` | partout | PRO COM |
| GET `/api/v1/finance/fees/{id}/versions` | `fee.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/invoices` | `invoice.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/invoices` | `invoice.create` ; selon le cas `invoice.update` | périmètre | PRO COM |
| GET `/api/v1/finance/invoices/{id}` | `invoice.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/invoices/{id}/credit-notes` | `invoice.void` | périmètre, confirmation | PRO COM |
| POST `/api/v1/finance/invoices/{id}/issue` | `invoice.update` | périmètre | PRO COM |
| DELETE `/api/v1/finance/invoices/{id}/payment-plan` | `fee.manage` | périmètre | PRO COM |
| POST `/api/v1/finance/invoices/{id}/payment-plan` | `fee.manage` | périmètre | PRO COM |
| GET `/api/v1/finance/invoices/{id}/pdf` | `invoice.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/invoices/{id}/rebill` | `invoice.create` | périmètre | PRO COM |
| POST `/api/v1/finance/invoices/{id}/void` | `invoice.void` | périmètre, confirmation | PRO COM |
| POST `/api/v1/finance/invoices/batch` | `invoice.create` ; selon le cas `invoice.update` | périmètre | PRO COM |
| POST `/api/v1/finance/invoices/batch/issue` | `invoice.update` | périmètre | PRO COM |
| POST `/api/v1/finance/invoices/batch/preview` | `invoice.create` | périmètre | PRO COM |
| POST `/api/v1/finance/invoices/reminders` | `invoice.update` | périmètre | PRO COM |
| GET `/api/v1/finance/settings` | `fee.manage` ou `payment.create` ou `expense.read` ou `tenant.settings.update` | périmètre | PRO DIR COM |
| PUT `/api/v1/finance/settings/expense-approval` | `tenant.settings.update` | partout, périmètre | PRO DIR |
| PUT `/api/v1/finance/settings/mentions` | `fee.manage` | partout, périmètre | PRO COM |

**module-cash**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/finance/cash-registers` | `payment.create` ou `expense.read` ou `fee.manage` |  | PRO DIR COM |
| POST `/api/v1/finance/cash-registers` | `fee.manage` | partout | PRO COM |
| PUT `/api/v1/finance/cash-registers/{id}` | `fee.manage` | partout | PRO COM |
| GET `/api/v1/finance/cash-registers/cashiers` | `fee.manage` | partout | PRO COM |
| GET `/api/v1/finance/cash-sessions` | `payment.create` ou `expense.read` ou `fee.manage` |  | PRO DIR COM |
| GET `/api/v1/finance/cash-sessions/{id}` | `payment.create` ou `expense.read` ou `fee.manage` |  | PRO DIR COM |
| POST `/api/v1/finance/cash-sessions/{id}/close` | `payment.create` |  | PRO COM |
| GET `/api/v1/finance/cash-sessions/current` | `payment.create` ou `expense.read` ou `fee.manage` |  | PRO DIR COM |
| POST `/api/v1/finance/cash-sessions/open` | `payment.create` |  | PRO COM |
| GET `/api/v1/finance/expense-categories` | `expense.read` | partout | PRO DIR COM |
| POST `/api/v1/finance/expense-categories` | `expense.manage` | partout | PRO COM |
| PUT `/api/v1/finance/expense-categories/{id}` | `expense.manage` | partout | PRO COM |
| GET `/api/v1/finance/expenses` | `expense.read` | partout | PRO DIR COM |
| POST `/api/v1/finance/expenses` | `expense.manage` | partout | PRO COM |
| GET `/api/v1/finance/expenses/{id}` | `expense.read` | partout | PRO DIR COM |
| PUT `/api/v1/finance/expenses/{id}` | `expense.manage` | partout | PRO COM |
| POST `/api/v1/finance/expenses/{id}/approve` | `expense.manage` | partout | PRO COM |
| POST `/api/v1/finance/expenses/{id}/pay` | `expense.manage` | partout | PRO COM |
| POST `/api/v1/finance/expenses/{id}/reject` | `expense.manage` | partout | PRO COM |
| POST `/api/v1/finance/expenses/{id}/reverse` | `expense.manage` | partout, confirmation | PRO COM |
| POST `/api/v1/finance/expenses/{id}/submit` | `expense.manage` | partout | PRO COM |
| GET `/api/v1/finance/payment-methods` | `payment.create` ou `expense.read` ou `fee.manage` |  | PRO DIR COM |
| POST `/api/v1/finance/payment-methods` | `fee.manage` | partout | PRO COM |
| PUT `/api/v1/finance/payment-methods/{id}` | `fee.manage` | partout | PRO COM |
| GET `/api/v1/finance/payments` | `payment.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/payments` | `payment.create` | périmètre | PRO COM |
| GET `/api/v1/finance/payments/{id}` | `payment.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/payments/{id}/allocations` | `payment.create` | périmètre | PRO COM |
| POST `/api/v1/finance/payments/{id}/reverse` | `payment.update` | périmètre, confirmation | PRO COM |
| GET `/api/v1/finance/payments/counter` | `payment.create` | périmètre | PRO COM |
| GET `/api/v1/finance/payments/credits` | `payment.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/receipts/{id}` | `payment.read` | périmètre | PRO DIR COM PAR |
| GET `/api/v1/finance/receipts/{id}/pdf` | membre actif ; selon le cas `payment.read` | périmètre | tout membre |
| GET `/api/v1/finance/refunds` | `payment.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/refunds` | `payment.refund` | périmètre | PRO COM |
| GET `/api/v1/finance/refunds/{id}` | `payment.read` | périmètre | PRO DIR COM PAR |
| POST `/api/v1/finance/refunds/{id}/approve` | `payment.refund` | périmètre, confirmation | PRO COM |
| POST `/api/v1/finance/refunds/{id}/pay` | `payment.refund` | périmètre, confirmation | PRO COM |
| GET `/api/v1/finance/refunds/{id}/pdf` | membre actif ; selon le cas `payment.read` | périmètre | tout membre |
| POST `/api/v1/finance/refunds/{id}/reject` | `payment.refund` | périmètre | PRO COM |

**module-notification**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/notifications` | membre actif |  | tout membre |
| GET `/api/v1/notifications/{id}` | membre actif |  | tout membre |
| POST `/api/v1/notifications/{id}/read` | membre actif |  | tout membre |
| GET `/api/v1/notifications/announcements` | `notification.send` | périmètre | PRO DIR PRE DD |
| POST `/api/v1/notifications/announcements` | `notification.send` | périmètre | PRO DIR PRE DD |
| POST `/api/v1/notifications/announcements/preview` | `notification.send` | périmètre | PRO DIR PRE DD |
| GET `/api/v1/notifications/announcements/targets` | `notification.send` | périmètre | PRO DIR PRE DD |
| GET `/api/v1/notifications/count` | membre actif |  | tout membre |
| POST `/api/v1/notifications/devices` | membre actif |  | tout membre |
| DELETE `/api/v1/notifications/devices/{id}` | membre actif |  | tout membre |
| GET `/api/v1/notifications/preferences` | membre actif |  | tout membre |
| PUT `/api/v1/notifications/preferences` | membre actif |  | tout membre |
| POST `/api/v1/notifications/read-all` | membre actif |  | tout membre |

**module-payroll**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/payroll/advances` | `payroll.read` | partout, périmètre | PRO DIR COM |
| POST `/api/v1/payroll/advances` | `salary.manage` | partout, périmètre | PRO COM |
| POST `/api/v1/payroll/advances/{id}/approve` | `payroll.approve` | partout, périmètre | PRO DIR |
| POST `/api/v1/payroll/advances/{id}/cancel` | `salary.manage` ou `payroll.approve` | périmètre | PRO DIR COM |
| POST `/api/v1/payroll/advances/{id}/repay` | `payroll.pay` | partout, périmètre, confirmation | PRO COM |
| GET `/api/v1/payroll/components` | `payroll.read` | partout | PRO DIR COM |
| POST `/api/v1/payroll/components` | `salary.manage` | partout | PRO COM |
| PUT `/api/v1/payroll/components/{id}` | `salary.manage` ; selon le cas `salary.read` | partout, périmètre | PRO COM |
| POST `/api/v1/payroll/components/{id}/apply` | `salary.manage` | partout | PRO COM |
| GET `/api/v1/payroll/contracts/{id}/components` | `salary.read` | partout, périmètre | PRO COM |
| POST `/api/v1/payroll/contracts/{id}/components` | `salary.manage` | partout, périmètre | PRO COM |
| DELETE `/api/v1/payroll/contracts/{id}/components/{rattachement}` | `salary.manage` | partout, périmètre | PRO COM |
| POST `/api/v1/payroll/contracts/{id}/components/{rattachement}/end` | `salary.manage` | partout, périmètre | PRO COM |
| GET `/api/v1/payroll/employees` | `payroll.read` | partout | PRO DIR COM |
| GET `/api/v1/payroll/employees/{id}/history` | `payroll.read` ; selon le cas `salary.read` | partout, périmètre | PRO DIR COM |
| GET `/api/v1/payroll/employees/{id}/payslips` | `payroll.read` ; selon le cas `salary.read` | partout, périmètre | PRO DIR COM |
| GET `/api/v1/payroll/me/payslips` | membre actif |  | tout membre |
| GET `/api/v1/payroll/payslips/{id}` | membre actif | périmètre | tout membre |
| POST `/api/v1/payroll/payslips/{id}/payment` | `payroll.pay` | partout, périmètre, confirmation | PRO COM |
| POST `/api/v1/payroll/payslips/{id}/payment/fail` | `payroll.pay` | partout, périmètre, confirmation | PRO COM |
| GET `/api/v1/payroll/payslips/{id}/payout` | `payroll.pay` | partout | PRO COM |
| GET `/api/v1/payroll/payslips/{id}/pdf` | membre actif | périmètre | tout membre |
| GET `/api/v1/payroll/runs` | `payroll.read` | partout, périmètre | PRO DIR COM |
| POST `/api/v1/payroll/runs` | `payroll.create` | partout, périmètre | PRO COM |
| GET `/api/v1/payroll/runs/{id}` | `payroll.read` | partout, périmètre | PRO DIR COM |
| POST `/api/v1/payroll/runs/{id}/approve` | `payroll.approve` | partout, périmètre, confirmation | PRO DIR |
| POST `/api/v1/payroll/runs/{id}/calculate` | `payroll.create` | partout, périmètre | PRO COM |
| POST `/api/v1/payroll/runs/{id}/cancel` | `payroll.create` ou `payroll.approve` | périmètre | PRO DIR COM |
| POST `/api/v1/payroll/runs/{id}/close` | `payroll.pay` ou `payroll.approve` | périmètre | PRO DIR COM |
| POST `/api/v1/payroll/runs/{id}/correct` | `payroll.create` | partout, périmètre | PRO COM |
| GET `/api/v1/payroll/runs/{id}/items` | `payroll.read` | partout, périmètre | PRO DIR COM |
| POST `/api/v1/payroll/runs/{id}/pay` | `payroll.pay` | partout, périmètre, confirmation | PRO COM |
| GET `/api/v1/payroll/runs/{id}/payout` | `payroll.pay` | partout | PRO COM |
| GET `/api/v1/payroll/runs/{id}/payslips/pdf` | `payroll.read` ; selon le cas `salary.read` | partout, périmètre | PRO DIR COM |
| GET `/api/v1/payroll/variables` | `payroll.create` | partout, périmètre | PRO COM |
| POST `/api/v1/payroll/variables` | `payroll.create` | partout | PRO COM |
| DELETE `/api/v1/payroll/variables/{id}` | `payroll.create` | partout | PRO COM |
| PUT `/api/v1/payroll/variables/{id}` | `payroll.create` | partout | PRO COM |

**module-platform**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/platform/accounts` | session |  |  |
| POST `/api/v1/platform/accounts` | session | confirmation |  |
| POST `/api/v1/platform/accounts/{user_id}/revoke` | session | confirmation |  |
| GET `/api/v1/platform/audit/events` | session |  |  |
| GET `/api/v1/platform/expenses` | session |  |  |
| POST `/api/v1/platform/expenses` | session |  |  |
| POST `/api/v1/platform/expenses/{id}/reverse` | session |  |  |
| GET `/api/v1/platform/invoices` | `saas.billing.read` ou `saas.billing.manage` |  | plateforme |
| POST `/api/v1/platform/invoices` | `saas.billing.manage` |  | plateforme |
| GET `/api/v1/platform/invoices/{id}` | `saas.billing.read` ou `saas.billing.manage` |  | plateforme |
| POST `/api/v1/platform/invoices/{id}/credit-notes` | `saas.billing.manage` |  | plateforme |
| POST `/api/v1/platform/invoices/{id}/payments` | `saas.billing.manage` |  | plateforme |
| GET `/api/v1/platform/invoices/{id}/pdf` | `saas.billing.read` ou `saas.billing.manage` |  | plateforme |
| GET `/api/v1/platform/invoices/exchange-rates` | `saas.billing.read` ou `saas.billing.manage` |  | plateforme |
| POST `/api/v1/platform/invoices/exchange-rates` | `saas.billing.manage` |  | plateforme |
| GET `/api/v1/platform/messages` | session |  |  |
| POST `/api/v1/platform/messages` | session |  |  |
| POST `/api/v1/platform/messages/{id}/resume` | session |  |  |
| GET `/api/v1/platform/overview` | `saas.stats.read` |  | plateforme |
| GET `/api/v1/platform/plans` | `saas.plan.manage` ou `saas.subscription.read` ou `saas.subscription.manage` |  | plateforme |
| POST `/api/v1/platform/plans` | `saas.plan.manage` |  | plateforme |
| PUT `/api/v1/platform/plans/{id}` | `saas.plan.manage` |  | plateforme |
| GET `/api/v1/platform/receipts/{id}/pdf` | `saas.billing.read` ou `saas.billing.manage` |  | plateforme |
| GET `/api/v1/platform/reports/result` | session |  |  |
| GET `/api/v1/platform/reports/result/csv` | session |  |  |
| GET `/api/v1/platform/reports/result/pdf` | session |  |  |
| GET `/api/v1/platform/settings` | session |  |  |
| PUT `/api/v1/platform/settings` | session | confirmation |  |
| GET `/api/v1/platform/subscriptions` | `saas.subscription.read` ou `saas.subscription.manage` |  | plateforme |
| POST `/api/v1/platform/subscriptions` | `saas.subscription.manage` |  | plateforme |
| GET `/api/v1/platform/subscriptions/{id}` | `saas.subscription.read` ou `saas.subscription.manage` |  | plateforme |
| POST `/api/v1/platform/subscriptions/{id}/{transition}` | `saas.subscription.manage` |  | plateforme |
| PUT `/api/v1/platform/subscriptions/{id}/modules` | `saas.subscription.manage` |  | plateforme |
| PUT `/api/v1/platform/subscriptions/{id}/plan` | `saas.subscription.manage` |  | plateforme |
| POST `/api/v1/platform/subscriptions/run-due` | `saas.subscription.manage` ou `saas.billing.manage` |  | plateforme |
| GET `/api/v1/platform/subscriptions/unsubscribed` | `saas.subscription.read` ou `saas.subscription.manage` |  | plateforme |
| GET `/api/v1/platform/support` | `saas.support.access` |  | plateforme |
| POST `/api/v1/platform/support` | `saas.support.access` |  | plateforme |
| POST `/api/v1/platform/support/{id}/close` | `saas.support.access` |  | plateforme |
| GET `/api/v1/platform/support/{id}/diagnostic` | `saas.support.access` |  | plateforme |
| GET `/api/v1/platform/tenants/{tenant_id}` | `saas.tenant.read` |  | plateforme |
| GET `/api/v1/subscriptions/current` | `tenant.subscription.read` |  | PRO DIR COM |
| GET `/api/v1/subscriptions/invoices` | `tenant.subscription.read` |  | PRO DIR COM |
| GET `/api/v1/subscriptions/invoices/{id}/pdf` | `saas.billing.read` ou `saas.billing.manage` |  | plateforme |
| GET `/api/v1/subscriptions/modules` | membre actif |  | tout membre |
| GET `/api/v1/subscriptions/receipts/{id}/pdf` | `saas.billing.read` ou `saas.billing.manage` |  | plateforme |
| GET `/api/v1/subscriptions/support` | `tenant.subscription.read` |  | PRO DIR COM |
| POST `/api/v1/subscriptions/support/{id}/{decision}` | `tenant.settings.update` | partout, confirmation | PRO DIR |

**module-reportcard**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/report-card-verifications/{code}` | aucune session |  |  |
| GET `/api/v1/report-cards` | `reportcard.read` ou `reportcard.generate` ou `reportcard.publish` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| GET `/api/v1/report-cards/{id}` | `reportcard.read` ou `reportcard.generate` ou `reportcard.publish` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| POST `/api/v1/report-cards/{id}/amend` | `reportcard.publish` | périmètre | PRO DIR PRE |
| PUT `/api/v1/report-cards/{id}/appraisal` | `reportcard.generate` | périmètre | PRO DIR PRE |
| GET `/api/v1/report-cards/{id}/pdf` | membre actif | périmètre | tout membre |
| GET `/api/v1/report-cards/annual` | `reportcard.generate` | périmètre | PRO DIR PRE |
| GET `/api/v1/report-cards/appraisals` | `reportcard.generate` ou `grade.update` | périmètre | PRO DIR PRE ENS |
| PUT `/api/v1/report-cards/appraisals` | `reportcard.generate` ou `grade.update` | périmètre | PRO DIR PRE ENS |
| GET `/api/v1/report-cards/checks` | `reportcard.generate` | périmètre | PRO DIR PRE |
| POST `/api/v1/report-cards/generate` | `reportcard.generate` | périmètre | PRO DIR PRE |
| GET `/api/v1/report-cards/pdf` | `reportcard.read` ou `reportcard.generate` ou `reportcard.publish` | périmètre | PRO DIR PRE DE ENS PAR ELE |
| POST `/api/v1/report-cards/publish` | `reportcard.publish` | périmètre | PRO DIR PRE |
| POST `/api/v1/report-cards/review` | `reportcard.generate` | périmètre | PRO DIR PRE |
| GET `/api/v1/report-cards/template` | `reportcard.template.manage` ou `reportcard.generate` |  | PRO DIR PRE |
| PUT `/api/v1/report-cards/template` | `reportcard.template.manage` | partout | PRO DIR PRE |

**module-staff**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/staff/accounts` | `user.read` ; selon le cas `employee.create` | partout, périmètre | PRO DIR PRE |
| GET `/api/v1/staff/assignments/courses` | `teacher.read` ou `assignment.manage` | périmètre | PRO DIR PRE DE BIB |
| POST `/api/v1/staff/assignments/courses` | `assignment.manage` | périmètre | PRO DIR PRE DE |
| PUT `/api/v1/staff/assignments/courses/{id}` | `assignment.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/staff/assignments/courses/{id}/end` | `assignment.manage` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/staff/assignments/homeroom` | `teacher.read` ou `assignment.manage` | périmètre | PRO DIR PRE DE BIB |
| POST `/api/v1/staff/assignments/homeroom` | `assignment.manage` | périmètre | PRO DIR PRE DE |
| PUT `/api/v1/staff/assignments/homeroom/{id}` | `assignment.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/staff/assignments/homeroom/{id}/end` | `assignment.manage` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/staff/assignments/overview` | `teacher.read` ou `assignment.manage` | périmètre | PRO DIR PRE DE BIB |
| GET `/api/v1/staff/contract-types` | `contract.read` ou `contract.create` |  | PRO DIR COM |
| POST `/api/v1/staff/contract-types` | `contract.create` | partout | PRO DIR |
| PUT `/api/v1/staff/contract-types/{id}` | `contract.update` | partout | PRO DIR |
| GET `/api/v1/staff/contracts/{id}` | `contract.read` | partout, périmètre | PRO DIR COM |
| PUT `/api/v1/staff/contracts/{id}` | `contract.update` | partout, périmètre | PRO DIR |
| POST `/api/v1/staff/contracts/{id}/activate` | `contract.update` | partout, périmètre | PRO DIR |
| POST `/api/v1/staff/contracts/{id}/end` | `contract.update` | partout, périmètre | PRO DIR |
| GET `/api/v1/staff/contracts/{id}/salary-revisions` | `salary.read` | partout | PRO COM |
| POST `/api/v1/staff/contracts/{id}/salary-revisions` | `salary.manage` | partout, périmètre | PRO COM |
| GET `/api/v1/staff/employees` | `employee.read` | partout, périmètre | PRO DIR COM |
| POST `/api/v1/staff/employees` | `employee.create` ; selon le cas `teacher.manage`, `user.read` | partout, périmètre | PRO DIR |
| GET `/api/v1/staff/employees/{id}` | `employee.read` | partout, périmètre | PRO DIR COM |
| PUT `/api/v1/staff/employees/{id}` | `employee.update` | partout, périmètre | PRO DIR |
| DELETE `/api/v1/staff/employees/{id}/account` | `employee.update` ; selon le cas `user.read` | partout, périmètre | PRO DIR |
| POST `/api/v1/staff/employees/{id}/account` | `employee.update` ; selon le cas `user.read` | partout, périmètre | PRO DIR |
| GET `/api/v1/staff/employees/{id}/contracts` | `contract.read` | partout, périmètre | PRO DIR COM |
| POST `/api/v1/staff/employees/{id}/contracts` | `contract.create` ; selon le cas `contract.update` | partout, périmètre | PRO DIR |
| POST `/api/v1/staff/employees/{id}/status` | `employee.update` ou `employee.archive` ; selon le cas `user.update` | périmètre | PRO DIR |
| GET `/api/v1/staff/employees/{id}/status-impact` | `employee.update` ou `employee.archive` | périmètre | PRO DIR |
| GET `/api/v1/staff/functions` | `employee.read` | partout | PRO DIR COM |
| GET `/api/v1/staff/me/contact` | membre actif |  | tout membre |
| PUT `/api/v1/staff/me/contact` | membre actif |  | tout membre |
| GET `/api/v1/staff/me/workload` | membre actif |  | tout membre |
| GET `/api/v1/staff/replacements` | `teacher.read` ou `assignment.manage` |  | PRO DIR PRE DE BIB |
| POST `/api/v1/staff/replacements` | `assignment.manage` |  | PRO DIR PRE DE |
| POST `/api/v1/staff/replacements/{id}/cancel` | `assignment.manage` |  | PRO DIR PRE DE |
| GET `/api/v1/staff/teachers` | `teacher.read` ou `assignment.manage` |  | PRO DIR PRE DE BIB |
| POST `/api/v1/staff/teachers` | `teacher.manage` | partout, périmètre | PRO DIR PRE |
| GET `/api/v1/staff/teachers/{id}` | `teacher.read` ou `assignment.manage` | périmètre | PRO DIR PRE DE BIB |
| PUT `/api/v1/staff/teachers/{id}` | `teacher.manage` | partout, périmètre | PRO DIR PRE |
| DELETE `/api/v1/staff/teachers/{id}/account` | `teacher.manage` ; selon le cas `user.read` | partout, périmètre | PRO DIR PRE |
| POST `/api/v1/staff/teachers/{id}/account` | `teacher.manage` ; selon le cas `user.read` | partout, périmètre | PRO DIR PRE |
| GET `/api/v1/staff/teachers/{id}/history` | `teacher.read` ou `assignment.manage` |  | PRO DIR PRE DE BIB |
| POST `/api/v1/staff/teachers/{id}/invitation` | `teacher.manage` ; selon le cas `user.create` | partout, périmètre | PRO DIR PRE |
| GET `/api/v1/staff/teachers/{id}/workload` | `teacher.read` ou `assignment.manage` |  | PRO DIR PRE DE BIB |

**module-sync**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/sync/pull` | membre actif | périmètre | tout membre |
| POST `/api/v1/sync/push` | membre actif |  | tout membre |

**module-timetable**

| Route | Exigé | Contrôles | Rôles système admis |
|---|:--|:--|:--|
| GET `/api/v1/timetable/classes/{id}` | `timetable.read` ou `timetable.manage` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| DELETE `/api/v1/timetable/classes/{id}/draft` | `timetable.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/timetable/classes/{id}/draft` | `timetable.manage` | périmètre | PRO DIR PRE DE |
| PUT `/api/v1/timetable/classes/{id}/entries` | `timetable.manage` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/timetable/classes/{id}/history` | `timetable.manage` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/timetable/classes/{id}/options` | `timetable.manage` | périmètre | PRO DIR PRE DE |
| POST `/api/v1/timetable/classes/{id}/publish` | `timetable.publish` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/timetable/classes/{id}/review` | `timetable.manage` | périmètre | PRO DIR PRE DE |
| DELETE `/api/v1/timetable/entries/{id}` | `timetable.manage` | périmètre | PRO DIR PRE DE |
| GET `/api/v1/timetable/me` | `timetable.read` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| GET `/api/v1/timetable/overview` | `timetable.read` ou `timetable.manage` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| GET `/api/v1/timetable/rooms` | `timetable.read` ou `timetable.manage` ou `academic.timetable_slot.manage` |  | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/timetable/rooms` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/timetable/rooms/{id}` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/timetable/rooms/{id}/week` | `timetable.read` ou `timetable.manage` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |
| GET `/api/v1/timetable/settings` | `timetable.manage` ou `timetable.publish` ou `academic.timetable_slot.manage` |  | PRO DIR PRE DE |
| PUT `/api/v1/timetable/settings` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/timetable/slots` | `timetable.read` ou `timetable.manage` ou `academic.timetable_slot.manage` |  | PRO DIR PRE DE DD SUR ENS PAR ELE |
| POST `/api/v1/timetable/slots` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| DELETE `/api/v1/timetable/slots/{id}` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/timetable/slots/{id}` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| PUT `/api/v1/timetable/slots/day` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| POST `/api/v1/timetable/slots/duplicate` | `academic.timetable_slot.manage` | partout | PRO DIR PRE DE |
| GET `/api/v1/timetable/teachers/{id}` | `timetable.read` ou `timetable.manage` | périmètre | PRO DIR PRE DE DD SUR ENS PAR ELE |

### Permissions qu'aucune route ne lit

`exam.publish`, `library.read`, `library.manage`, `loan.create`, `loan.return`, `notification.template.manage`

<!-- GENERE : fin -->
