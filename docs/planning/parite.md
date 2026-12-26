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
| Changer son mot de passe | `auth/change-password` | Oui | Oui | Oui | Mot de passe actuel, plus un code si le compte a un second facteur ; les autres appareils sont déconnectés |
| Voir et fermer ses autres appareils | `auth/sessions` | Oui | Oui | Oui | |
| Activer un compte invité | `invitations/accept` | Oui | Non | Non | Voulu : le lien reçu ouvre le site |
| Verrou par empreinte ou visage | sur l'appareil | Sans objet | Oui | Oui | |
| Ses fiches de paie | `payroll/me/payslips` | Oui | Oui | Oui | Sur téléphone, en ligne seulement |
| Notifications, lues et non lues | `notifications*` | Oui | Oui | Oui | |
| Choisir ce qu'on reçoit | `notifications/preferences` | Oui | Oui | Oui | |
| Notification sur l'écran verrouillé | `notifications/devices` | Non | Partiel | Partiel | Android : accord, inscription, retrait, affichage et ouverture sont faits et testés sans Google ; sans projet Firebase, rien n'a encore été reçu sur un appareil (US-21-07). iPhone : accord, inscription, retrait et ouverture sont faits et testés sans Apple ; sans compte Apple Developer, rien n'a encore été reçu sur un appareil (US-22-07) |

## 2. Enseignant

| Fonction | Route | Site | Android | iPhone | Écart |
|---|---|:-:|:-:|:-:|---|
| Sa journée et son emploi du temps | `timetable/me` | Oui | Oui | Oui | |
| Ses classes et leurs élèves | `academics/classes`, `…/students` | Oui | Oui | Oui | |
| Faire l'appel de la journée | `attendance/today`, `sessions` | Oui | Oui | Oui | |
| Appel par demi-journée ou par cours | `attendance/lessons`, `sessions` | Oui | Oui | Oui | Android, sans réseau : un enseignant ne fait que l'appel de ses propres cours. Sur téléphone, un second appel de la même classe dit d'abord ce qu'il changera |
| Corriger un appel validé, avec motif | `attendance/sessions/{id}/records`, `sync/push` | Oui | Oui | Oui | Sur téléphone, motif exigé aussi sans réseau, et pour maintenir sa valeur dans un conflit |
| Appel et notes sans réseau | `sync/push` | Non | Oui | Oui | Voulu : le site demande le réseau |
| Préparer l'appareil avant une coupure | `sync/pull` | Sans objet | Oui | Oui | Android : l'emploi du temps n'en fait pas partie, il est gardé à part |
| Régler un conflit de saisie | `sync/push` | Sans objet | Oui | Oui | |
| Saisir des notes | `assessment/evaluations/{id}/marks` | Oui | Oui | Oui | Sur téléphone, le commentaire se saisit sans réseau aussi |
| Créer une évaluation | `assessment/evaluations` | Oui | Non | Non | Voulu |
| Corriger une note publiée, avec motif | `assessment/marks/{id}/correct` | Oui | Non | Non | Voulu |
| Appréciation d'un bulletin | `report-cards/{id}/appraisal` | Oui | Non | Non | Voulu |

## 3. Surveillant et direction

| Fonction | Route | Site | Android | iPhone | Écart |
|---|---|:-:|:-:|:-:|---|
| Appels du jour, classe par classe | `attendance/today` | Oui | Oui | Oui | L'iPhone ouvre sur un accueil, Android sur les présences |
| Emploi du temps d'une classe | `timetable/classes/{id}` | Oui | Oui | Oui | |
| Semaine d'un enseignant ou d'une salle | `timetable/teachers/{id}`, `rooms/{id}/week` | Oui | Oui | Oui | Direction |
| Chercher un élève | `students` | Oui | Oui (direction) | Oui (direction) | Sur iPhone, depuis l'onglet Classes et en ligne |
| Assiduité d'un élève | `attendance/students/{id}/history` | Oui | Oui | Oui | Sur téléphone : direction et surveillance, depuis la classe ou la recherche ; en ligne seulement |
| Consulter les notes | `assessment/evaluations` | Oui | Oui | Oui | Sur Android, depuis la classe : ses matières, leurs évaluations, chaque note, en lecture |
| Classes pour un autre rôle | `academics/classes` | Oui | Oui | Oui | |
| Traiter un justificatif d'absence | `attendance/justifications` | Oui | Oui | Oui | |
| Chercher et ouvrir un document de l'école | `documents`, `…/download` | Oui | Oui | Oui | Sur téléphone : tout le personnel qui a `document.read`, enseignants compris ; en ligne seulement |
| Photographier un papier, l'ajouter à un dossier | `documents`, `…/complete` | Oui | Oui | Oui | Le site envoie un fichier. Sur téléphone : photo prise sur le moment, image ou PDF, sans le lieu de la prise de vue ; envoi coupé repris sans doublon ; jamais essayé sur un appareil réel (§ 7) |
| Supprimer un document | `documents/{id}` | Oui | Non | Non | Voulu |
| Photo d'un élève | `students/{id}/photo`, `students/photos` | Oui | Oui | Oui | Sur téléphone : fiche, listes et appel, à la place des initiales ; elle se pose et se retire sur le site |
| Tableau de bord de direction | `reports/dashboard` | Oui | Non | Non | Voulu pour cette version |
| Structure, élèves, personnel, paie, réglages, rapports, journal | divers | Oui | Non | Non | Voulu |

## 4. Comptable, bibliothécaire, plateforme

Tout se fait sur le site, par choix : aucune des deux applications ne contient d'écriture financière.
Un comptable ou un bibliothécaire l'apprend en ouvrant l'application : son accueil dit que son travail se
fait sur le site, puis montre ses notifications, ses fiches de paie, les classes et les documents (§ 3) qu'il a le droit
de lire, même si son enfant est inscrit dans l'école. Le
promoteur, lui, a l'espace Direction (§ 3). La bibliothèque n'existe encore nulle part.

## 5. Parent et élève

| Fonction | Route | Site | Android | iPhone | Écart |
|---|---|:-:|:-:|:-:|---|
| Ses enfants et leurs alertes | `family/children` | Oui | Oui | Oui | |
| Notes publiées | `family/children/{id}/marks` | Oui | Oui | Oui | |
| Bulletins et leur PDF | `…/report-cards`, `report-cards/{id}/pdf` | Oui | Oui | Oui | |
| Absences et retards | `…/attendance` | Oui | Oui | Oui | |
| Emploi du temps | `…/timetable` | Oui | Oui | Oui | |
| Factures, reçus, soldes par devise | `…/finance`, PDF | Oui | Oui | Oui | |
| Remises décidées, échéancier accordé | `finance/discounts`, `…/finance` | Oui | Oui | Oui | |
| Documents partagés par l'école | `documents`, `…/download` | Oui | Oui | Oui | |
| Espace Élève : ses notes et ses documents | `family/children/{id}/marks`, `documents` | Oui | Oui | Oui | Android : onglets Notes et Documents ; iPhone : « Mon dossier », sur l'accueil |
| Justifier une absence | `attendance/justifications` | Non | Non | Non | Aucune exigence lue ne le demande ; les parents le demanderont. L'API le réserve à qui traite les justificatifs (`attendance.justify`) |
| Payer en ligne | aucune | Non | Non | Non | Hors de cette version |

Partout, un module que l'école n'a pas souscrit disparaît (Présences, Notes, Paiements). Sur les deux
téléphones, l'accueil et le dossier d'un enfant suivent aussi l'abonnement (US-21-03, US-22-03).

## 6. Accessibilité : ce qui est garanti

| Point | Site | Android | iPhone |
|---|---|---|---|
| Contraste des textes, 4,5 au moins | axe, WCAG 2.1 A et AA, en clair et en sombre, sur les écrans de quatre comptes (`web/tests/e2e/06-accessibilite.spec.ts`) | Toutes les paires de la palette (`ThemeTokensTest`) | Boutons, statuts et aplats (`DesignTokensTests`) |
| Contour des champs, 3 au moins | axe ne le mesure pas | Oui (`ThemeTokensTest`) | Oui (`DesignTokensTests`) |
| Taille à toucher | Boutons et choix de 44 px (`components/ui/button.tsx`), sans test | 48 dp, mesurés à chaque écran parcouru (`controler`, `EcransTest`) | 44 points, mesurés sur les lignes et commandes communes aux écrans (`AccessibiliteTests`) ; écran par écran, l'audit du système signale les autres dans le journal de la CI, sans l'arrêter |
| Élément actionnable sans nom | axe | Refusé à chaque écran parcouru (`EcransTest`) | Refusé par l'audit du système sur vingt écrans de l'application lancée, avec un rôle mal annoncé (`AccessibiliteParEcranTests`). Écrit le 26 décembre ; premier passage en CI à venir |
| Texte agrandi | Zoom de 200 % et 360 px sans débordement, onze écrans (`07-telephone.spec.ts`) | Texte à 130 % et doublé, espaces enseignant, direction et famille ; aucun mot coupé en deux sur un écran parcouru (`EcransTest`) | Plus grand réglage du système sur 320 points de large, sur ces mêmes vues (`AccessibiliteTests`) |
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
- **Photographier un papier sur iPhone** : accord donné, refusé, puis redonné dans les Réglages ; une feuille A4 encore
  lisible une fois envoyée ; la barre d'avancement sur un réseau lent ; mode avion pendant l'envoi, puis reprise ;
  téléphone verrouillé, ou posé sans y toucher, pendant l'envoi. Une image ou un fichier resté dans iCloud. Un document
  de plus de 5 Mo ouvert sur un réseau lent. Le simulateur n'a pas d'appareil photo.
- **Photographier un papier sur Android** : les mêmes essais, et sur plusieurs marques l'image de l'aperçu, sa netteté, et une
  photo prise téléphone couché. Tout cela marche sur un émulateur Android 14, dont l'objectif est simulé.
- **Notifications d'Apple sur iPhone** : reçue écran verrouillé ; touchée application fermée, un PDF
  ouvert, puis un motif ou un commentaire en cours de saisie ; coupée puis remise dans les Réglages.
- **Notifications de Google sur Android** : reçue écran verrouillé, touchée application fermée, coupée puis
  remise dans les réglages, et un téléphone sans services Google.

## 8. À combler, dans l'ordre

1. iPhone : lire le premier passage de l'audit écran par écran (étape « Accessibilité, écran par écran » de la CI)
   et corriger ce qu'il signale.
2. Sur les deux téléphones : activer de soi-même le second facteur, une fois connecté (UX-AUTH-03).

La story reste ouverte : les parcours sur appareils réels ne sont pas faits, et les écarts ci-dessus
ne sont ni comblés ni acceptés par le propriétaire du produit.
