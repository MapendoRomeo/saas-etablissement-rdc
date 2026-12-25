# Parité : site, Android, iPhone

Relevé du 25 décembre 2026 (US-25-04), fait dans le code : l'écran existe et appelle la route
indiquée. Rien n'a été essayé sur un téléphone. Sources : `web/src/app/(app)/**`,
`NavigationParRole` et les dépôts de données des deux applications.

Les téléphones ne remplacent pas le site : ils servent à l'enseignant dans sa classe, au surveillant
dans la cour et au parent chez lui. Le reste se fait sur le site, par choix.

**Oui** : complet. **Partiel** : une partie, dite à droite. **Non** : absent.

## 1. Connexion et compte

| Fonction | Route | Site | Android | iPhone | Écart |
|---|---|:-:|:-:|:-:|---|
| Se connecter, choisir l'école, second facteur | `auth/login`, `select-tenant`, `mfa/*` | Oui | Oui | Oui | |
| Activer le second facteur imposé | `auth/mfa/enroll`, `confirm` | Oui | Oui | Oui | Hors connexion : sur le site seulement |
| Mot de passe oublié | `auth/request-password-reset` | Oui | Oui | Oui | Le lien reçu ouvre le site |
| Changer d'école | `auth/switch-tenant` | Oui | Oui | Oui | |
| Voir et fermer ses autres appareils | `auth/sessions` | Oui | Oui | Oui | |
| Activer un compte invité | `invitations/accept` | Oui | Non | Non | Voulu : le lien reçu ouvre le site |
| Verrou par empreinte ou visage | sur l'appareil | Sans objet | Oui | Oui | |
| Ses fiches de paie | `payroll/me/payslips` | Oui | Oui | Oui | Sur téléphone, en ligne seulement |
| Notifications, lues et non lues | `notifications*` | Oui | Oui | Oui | |
| Choisir ce qu'on reçoit | `notifications/preferences` | Oui | Oui | Oui | |
| Notification sur l'écran verrouillé | aucune | Non | Non | Non | Extérieur : comptes Firebase et Apple (US-21-07, US-22-07) |

## 2. Enseignant

| Fonction | Route | Site | Android | iPhone | Écart |
|---|---|:-:|:-:|:-:|---|
| Sa journée et son emploi du temps | `timetable/me` | Oui | Oui | Oui | |
| Ses classes et leurs élèves | `academics/classes`, `…/students` | Oui | Oui | Oui | |
| Faire l'appel de la journée | `attendance/today`, `sessions` | Oui | Oui | Oui | |
| Appel par demi-journée ou par cours | `attendance/sessions` | Oui | Non | Non | À combler si l'école fait l'appel par cours |
| Appel et notes sans réseau | `sync/push` | Non | Oui | Oui | Voulu : le site demande le réseau |
| Préparer l'appareil avant une coupure | `sync/pull` | Sans objet | Partiel | Oui | Android passe par les lectures ordinaires : plus de requêtes, et une classe jamais préparée peut manquer |
| Régler un conflit de saisie | `sync/push` | Sans objet | Oui | Oui | |
| Saisir des notes | `assessment/evaluations/{id}/marks` | Oui | Oui | Oui | |
| Créer une évaluation | `assessment/evaluations` | Oui | Non | Non | Voulu |
| Corriger une note publiée, avec motif | `assessment/marks/{id}/correct` | Oui | Non | Non | Voulu |
| Appréciation d'un bulletin | `report-cards/{id}/appraisal` | Oui | Non | Non | Voulu |

## 3. Surveillant et direction

| Fonction | Route | Site | Android | iPhone | Écart |
|---|---|:-:|:-:|:-:|---|
| Appels du jour, classe par classe | `attendance/today` | Oui | Oui | Oui | L'iPhone ouvre sur un accueil, Android sur les présences |
| Emploi du temps d'une classe | `timetable/classes/{id}` | Oui | Oui | Oui | |
| Chercher un élève | `students` | Oui | Oui (direction) | Oui (direction) | Sur iPhone, depuis l'onglet Classes et en ligne |
| Consulter les notes | `assessment/evaluations` | Oui | Oui | Oui | Sur Android, depuis la classe : ses matières, leurs évaluations, chaque note, en lecture |
| Classes pour un autre rôle | `academics/classes` | Oui | Non | Oui | À combler sur Android |
| Traiter un justificatif d'absence | `attendance/justifications` | Oui | Oui | Oui | |
| Tableau de bord de direction | `reports/dashboard` | Oui | Non | Non | Voulu pour cette version |
| Structure, élèves, personnel, paie, réglages, rapports, journal | divers | Oui | Non | Non | Voulu |

## 4. Comptable, bibliothécaire, plateforme

Tout se fait sur le site, par choix : aucune des deux applications ne contient d'écriture financière.
Un comptable qui ouvre l'application n'y trouve que ses notifications et son profil, avec la liste des
classes sur iPhone ; l'écran devrait le dire. Le promoteur, lui, a l'espace Direction (§ 3). La
bibliothèque n'existe encore nulle part.

## 5. Parent et élève

| Fonction | Route | Site | Android | iPhone | Écart |
|---|---|:-:|:-:|:-:|---|
| Ses enfants et leurs alertes | `family/children` | Oui | Oui | Oui | |
| Notes publiées | `family/children/{id}/marks` | Oui | Oui | Oui | |
| Bulletins et leur PDF | `…/report-cards`, `report-cards/{id}/pdf` | Oui | Oui | Oui | |
| Absences et retards | `…/attendance` | Oui | Oui | Oui | Le choix des dates manque sur Android |
| Emploi du temps | `…/timetable` | Oui | Oui | Oui | |
| Factures, reçus, soldes par devise | `…/finance`, PDF | Oui | Oui | Oui | |
| Remises décidées, échéancier accordé | `finance/discounts`, `…/finance` | Oui | Oui | Oui | |
| Documents partagés par l'école | `documents`, `…/download` | Oui | Oui | Oui | |
| Justifier une absence | `attendance/justifications` | Non | Non | Non | Aucune exigence lue ne le demande ; les parents le demanderont. L'API le réserve à qui traite les justificatifs (`attendance.justify`) |
| Payer en ligne | aucune | Non | Non | Non | Hors de cette version |

Partout, un module que l'école n'a pas souscrit disparaît (Présences, Notes, Paiements). L'onglet
Enfants et l'emploi du temps d'une classe restent affichés sur les deux téléphones (US-21-03, US-22-03).

## 6. Accessibilité : ce qui est garanti

| Point | Site | Android | iPhone |
|---|---|---|---|
| Contraste des textes, 4,5 au moins | axe, WCAG 2.1 A et AA, en clair et en sombre, sur les écrans de quatre comptes (`web/tests/e2e/06-accessibilite.spec.ts`) | Toutes les paires de la palette (`ThemeTokensTest`) | Boutons, statuts et aplats (`DesignTokensTests`) |
| Contour des champs, 3 au moins | axe ne le mesure pas | Oui (`ThemeTokensTest`) | Oui (`DesignTokensTests`) |
| Taille à toucher | Boutons et choix de 44 px (`components/ui/button.tsx`), sans test | 48 dp, mesurés à chaque écran parcouru (`controler`, `EcransTest`) | 44 points, mesurés sur les lignes et commandes communes aux écrans (`AccessibiliteTests`), pas écran par écran |
| Élément actionnable sans nom | axe | Refusé à chaque écran parcouru (`EcransTest`) | Refusé sur ces mêmes vues (`AccessibiliteTests`), sauf si le simulateur ne construit pas l'arbre d'accessibilité : le test est alors ignoré |
| Texte agrandi | Zoom de 200 % et 360 px sans débordement, onze écrans (`07-telephone.spec.ts`) | Texte doublé, espaces enseignant, direction et famille (`EcransTest`) | Plus grand réglage du système sur 320 points de large, sur ces mêmes vues (`AccessibiliteTests`) |
| Clavier et retour du focus | `a11y-keyboard.test.tsx`, `retour-focus.test.tsx` | Sans objet | Sans objet |
| Animations réduites | Coupées par `prefers-reduced-motion` (`globals.css`) ; l'audit s'exécute dans cet état | Durées que le système ramène à zéro ; pas de test | Aucune animation propre à l'application |
| État dit autrement que par la couleur | Pastille avec son texte (`status-badge.test.tsx`) | Libellé sur chaque statut | Libellé sur chaque statut |

Ces tests s'exécutent dans l'intégration continue. Cette relecture ne les a pas relancés, et l'état
d'avancement signale que l'audit du site a encore échoué (US-19-05) : son dernier résultat fait foi.

## 7. Ce qui demande un appareil réel

- **TalkBack et VoiceOver** : l'ordre de lecture, l'annonce d'une saisie enregistrée et d'une erreur.
  Parcours à écouter : connexion, appel, notes, dossier d'un enfant, facture.
- **Texte au plus grand réglage** sur iPhone, sur un petit écran.
- **Android d'entrée de gamme** (Android 8, 2 Go) : démarrage, liste de soixante élèves, fluidité.
- **Réseau faible ou coupé** : appel en mode avion, retour du réseau, envoi en arrière-plan. iOS
  choisit seul le moment.
- **Lecture au soleil**, et empreinte ou visage refusés.

## 8. À combler, dans l'ordre

1. Classes pour les autres rôles sur Android, comme sur iPhone.
2. iPhone : mesurer l'accessibilité écran par écran, dans l'application lancée, comme Android.
3. Android : préparer l'appareil par `sync/pull`, comme l'iPhone.
4. Dire au comptable que son travail se fait sur le site.
5. Appel par cours, sur les deux téléphones.

La story reste ouverte : les parcours sur appareils réels ne sont pas faits, et les écarts ci-dessus
ne sont ni comblés ni acceptés par le propriétaire du produit.
