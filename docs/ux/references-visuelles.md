# Références visuelles — ce qui a été vu, ce que l'on en retient

| Élément | Valeur |
|---|---|
| Date | 2026-12-24 |
| Rôle | Preuves à l'appui de [direction-artistique.md](direction-artistique.md) |
| Méthode | Pages ouvertes dans un navigateur ; captures de fiches App Store regardées en planches (Schoolwork en plein écran) ; vidéos WWDC arrêtées sur image aux minutes indiquées, non suivies en entier |
| Droits | Aucune image de tiers n'est copiée dans le dépôt : liens et descriptions seulement |

**Mention de preuve** : **[V]** image extraite d'une vidéo et regardée · **[I]** capture ou image regardée · **[T]** texte lu seulement.
Les captures App Store sont choisies par les éditeurs : elles montrent l'intention, pas toujours l'usage réel.

---

## 1. Coque et navigation

| Vu | Pourquoi cela fonctionne | Décision pour nous |
|---|---|---|
| **Mail sur Mac** [V] — [WWDC26 292](https://developer.apple.com/videos/play/wwdc2026/292/), 8:35 | Barre latérale grise, contenu blanc, aucun cadre. Titre puis, dessous en gris, le périmètre et le nombre de résultats. Compteurs gris à droite des dossiers | Coque § 5 : structure grise / contenu blanc. Contexte **sous** le titre. Compteurs discrets, sans pastille |
| **Finder** [V] — [WWDC25 356](https://developer.apple.com/videos/play/wwdc2025/356/), 12:10 | Groupes de la barre latérale titrés en gris, un seul niveau d'éléments sous chaque titre ; section active : fond léger, icône et texte dans la teinte | Même traitement avec `selection-nav` et `sur-selection` |
| **Schoolwork d'Apple** [I] — [App Store](https://apps.apple.com/us/app/schoolwork/id1355112526) | Outil d'enseignant : « Library », puis « Classes » ; une classe se déplie en Évaluations, Devoirs, Élèves | Groupes « Scolarité » et « Finances » dépliables. Schoolwork descend d'un cran de plus ; nous nous arrêtons à deux niveaux |
| **Réglages, Messages, Mail sur iPhone** [V] — [WWDC26 292](https://developer.apple.com/videos/play/wwdc2026/292/), 4:35 | Deux familles seulement : liste **groupée** (réglages) et liste **simple** (contenus) | iOS : `.insetGrouped` pour fiche et réglages, `.plain` pour élèves, notes, notifications |
| **Avant / après d'un écran confus** [V] — [WWDC25 359](https://developer.apple.com/videos/play/wwdc2025/359/), 2:50 puis 7:00 et 7:30 | Départ : slogan de marque à la place du titre, cinq onglets dont une action. Arrivée : titre qui nomme l'écran, onglets réduits aux sections, action déplacée en haut | Le titre nomme l'écran ou l'objet, jamais le produit. « Ajouter » n'est pas un onglet |
| **Emplacements de recherche** [V] — [WWDC26 292](https://developer.apple.com/videos/play/wwdc2026/292/), 7:35 et 8:05 | L'emplacement dit la portée : barre d'outils = tout ; sous le titre = cet écran, avec une invite précise | Recherche globale = **bouton** de barre d'outils ; recherche de liste = champ sous le titre (« Rechercher un élève »). Jamais deux champs visibles |

## 2. Listes, fiches, tableaux

| Vu | Pourquoi cela fonctionne | Décision pour nous |
|---|---|---|
| **Détail d'une évaluation, Schoolwork** [I] — [App Store](https://apps.apple.com/us/app/schoolwork/id1355112526), capture 2 | Tableau posé sur le blanc. Élèves **groupés par état**, « à corriger » en premier. Seul l'état qui demande un geste est coloré ; « corrigé », « rendu » restent gris. Nom de famille en gras, prénom normal | Listes de travail groupées par état, l'action d'abord. NOM POST-NOM 600, prénom 400. États normaux sans couleur |
| **Finder, présentation en liste** [V] — [WWDC25 356](https://developer.apple.com/videos/play/wwdc2025/356/), 12:10 | Lignes alternées **sans** traits, tailles de fichiers à droite, en-têtes gris séparés par de courts traits verticaux | Tableau dense : alternance *ou* séparateurs, jamais les deux |
| **Mail sur iPhone** [V] — [WWDC26 292](https://developer.apple.com/videos/play/wwdc2026/292/), 4:35 | Le trait commence au texte, pas à l'avatar. Date et chevron à droite sur la première ligne. Point bleu = non lu | Lignes mobiles § 8.1 ; notifications non lues : point `action` de 8 px + titre en 600 |
| **Grille transformée en liste** [V] — [WWDC25 359](https://developer.apple.com/videos/play/wwdc2025/359/), 10:40 | Deux grandes vignettes laissent place à trois lignes plus lisibles : la liste supporte les noms longs | Confirme « lignes, pas cartes » pour élèves, classes, établissements, factures |
| **Réglages Système sur Mac** [V] — [WWDC26 292](https://developer.apple.com/videos/play/wwdc2026/292/), 9:35 | Groupes gris très clair **sans bordure ni ombre** sur fond blanc ; libellé à gauche, contrôle à droite ; titre de groupe en gras au-dessus | Nouveau modèle « Réglages » et variante groupée de la fiche (§ 8.2, 8.12) |
| **Liste de factures** (Miro, via [Mobbin](https://mobbin.com/explore/screens/97fe7e54-3634-4895-8ee3-767694227c01)) [I] | Date, objet, prix, état, puis un seul geste « Télécharger » en bout de ligne | Colonnes de l'historique des reçus ; une action de ligne visible, le reste dans « … » |

## 3. Écrans du métier

| Écran | Vu | Ce que l'on retient | Ce que l'on évite |
|---|---|---|---|
| Saisie de notes | **iDoceo** [I] — [App Store](https://apps.apple.com/us/app/idoceo-planner-and-gradebook/id477120941) | Première colonne figée, en-têtes de groupe d'épreuves, colonne de synthèse en bout de ligne | Colonnes teintées en rose et jaune : la couleur ne désigne plus rien, l'œil ne trouve pas la note manquante |
| Appel | **Campus Parent**, absences par cours [I] — [App Store](https://apps.apple.com/us/app/campus-parent/id1384542785) | Totaux « Absences / Retards » en deux colonnes de chiffres, ligne de total | Zéros aussi marqués que les valeurs : chez nous, 0 en `texte-3` |
| Emploi du temps, téléphone | **PRONOTE** [I] — [App Store](https://apps.apple.com/fr/app/pronote/id1138223804) ; **Calendrier d'Apple** [I] — [App Store](https://apps.apple.com/us/app/calendar/id1108185179) | Un jour à la fois : heures à gauche, matière en gras, enseignant, salle ; bande des jours en tête (Calendrier) ou date fléchée (PRONOTE) | Une teinte vive par matière (PRONOTE) |
| Emploi du temps, web | **Calendrier d'Apple**, événements [I] ; **iDoceo**, semaine [I] | Bloc à fond léger et trait vertical à gauche ; vu sur iPhone, transposé à la semaine web | Texte de 8 px dans des cases étroites (iDoceo) |
| Notes côté parent | **PRONOTE**, « Dernières notes » [I] | Matière, date, note à droite : trois informations par ligne | Fond coloré derrière chaque note |
| Accueil et comptes parent | **Campus Parent** [I] | Enfant choisi, visible en permanence en haut de chaque écran | Barre vert vif, menu caché pour toute la navigation |
| Tableau de bord | **Schoolwork** [I], capture 2 ; galerie [Mobbin](https://mobbin.com/explore/web/screens/dashboard-layout) [I] | Chiffre, libellé court dessous, trait vertical entre deux chiffres | Schoolwork pose ses chiffres sur des cartes ombrées : on garde les traits, pas les cartes |
| Graphique | **Santé et ventes** [V] — [WWDC22 110340](https://developer.apple.com/videos/play/wwdc2022/110340/), 10:40 et 16:00 | Une phrase-conclusion ou le total au-dessus ; axe à droite, peu de graduations ; une couleur, le reste gris | Anneau à quatre couleurs pour les présences (iDoceo) |
| Facture, reçu | **Reçu Mailchimp** via [Mobbin](https://mobbin.com/explore/screens/132f9209-0768-43ea-8e73-0fc54b9f7a42) [I] ; **Stripe**, détail [I] — [App Store](https://apps.apple.com/us/app/stripe-dashboard/id978516833) | Titre = « Reçu n° … » ; émetteur, destinataire, détails en trois colonnes ; « Imprimer » seule action pleine | — |
| Encaissement | **Square** [I] — [App Store](https://apps.apple.com/us/app/square-point-of-sale-pos/id335393788) | Montant très grand, une action pleine, autres moyens en simple liste | Moyens de paiement en tuiles à icônes |
| Montants en deux devises | **Revolut Business** [I] — [App Store](https://apps.apple.com/us/app/revolut-business/id1436969262) | Montant d'origine d'abord, équivalent dessous, plus petit et gris | Deux montants de même poids |
| Caisse, versements | **Stripe**, soldes [I] | Libellé à gauche, montant à droite, total en gras, puis la liste des mouvements | Badge vert sur chaque ligne réussie |
| Budgets, dépenses | **Qonto** [I] — [App Store](https://apps.apple.com/us/app/qonto-business-finance-app/id1214811644) | Dépensé et plafond aux deux extrémités d'une barre fine ; orange et symbole d'alerte seulement à l'approche du plafond | Mise en scène photographique |
| Recherche sans résultat | [WWDC26 292](https://developer.apple.com/videos/play/wwdc2026/292/), 15:05 [V] | Le texte cherché est **répété** pour révéler une faute de frappe ; une ligne d'aide | Zone blanche muette |
| Accueil enseignant | **Rappels** d'Apple, « Aujourd'hui » [I] — [App Store](https://apps.apple.com/us/app/reminders/id1108187841) ; **Structured** (finaliste Apple Design Awards 2026) [I] — [App Store](https://apps.apple.com/us/app/structured-daily-planner/id1499198946) | Journée en groupes « matin, après-midi, soir » à titres gris ; une ligne = tâche, heure dessous ; heures à gauche chez Structured | Pastilles colorées par activité (Structured) |
| Feuille modale mobile | [WWDC25 356](https://developer.apple.com/videos/play/wwdc2025/356/), 8:10 [V] ; **Rappels**, « Nouveau rappel » [I] | Fermer à gauche, titre au centre, valider à droite ; champs groupés, interrupteurs à droite | Deux boutons empilés en bas *et* une croix |
| Connexion | **Compte Apple** [I] — [page de connexion](https://account.apple.com/sign-in) ; **Campus Parent** [I] | Compte Apple : une colonne centrée posée sur le blanc, sans carte ; logo, titre, un seul champ à la fois | Le grand logo décoratif d'Apple ; la carte blanche sur fond vert vif de Campus Parent |
| Cycles de paie | **Oyster**, **7shifts**, **Deputy**, **Deel**, via la galerie [Mobbin](https://mobbin.com/explore/web/screens/payroll-analytics-dashboard) [I] | Oyster : lien « retour » au parent, titre, une action pleine à droite, tableau mois · personnes · coût · état. 7shifts : la période dans le titre, son état et « Clôturer » ensemble. Deputy : détail à droite de la liste, total en bas, « Approuver » puis « Approuver et suivant » | Étiquette « Brouillon » répétée sur chaque ligne (Oyster) ; un bouton noir plein par ligne (Deel) |

## 4. Textes de référence lus

| Source | Apport |
|---|---|
| [HIG Layout](https://developer.apple.com/design/human-interface-guidelines/layout) [T], révision du 9 septembre 2026 | Ordre d'importance depuis le haut et le bord de lecture ; alignement ; groupement par espace, conteneur ou trait |
| [HIG Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars) [T], révision du 8 juin 2026 | Deux niveaux au plus ; couleur d'icône utile ; rien de critique en bas |
| [HIG Lists and tables](https://developer.apple.com/design/human-interface-guidelines/lists-and-tables) [T, I] | Tri inversé au second clic ; alternance à envisager en colonnes multiples |
| [Material 3, Lists](https://m3.material.io/components/lists/guidelines) [I] | Anatomie Android : image ou icône au début, libellé et texte d'appui, valeur ou commande à la fin ; même contenu que nos lignes, composant `ListItem` natif |
| [WWDC26 250](https://developer.apple.com/videos/play/wwdc2026/250/) « Principles of great design » [T] | Simple ne veut pas dire minimal : retirer la friction, garder le contexte utile |
| [Apple Design Awards 2026](https://developer.apple.com/design/awards/) [T] | Aucune application de gestion scolaire ou financière parmi les 36 citations. *Structured* (regardée en image) et *Tide Guide* (aucune capture chargée) sont les plus proches : des données quotidiennes rendues claires |

Autres pages HIG lues : liste au § 12 de la direction artistique.

## 5. Limites de cette recherche

- **Non accessible** : captures App Store de Gusto (aucune trouvée) et de Cartes d'Apple (non chargées). *Additio* : une seule image partiellement visible, écartée.
- **Accès partiel** : Mobbin montre des écrans isolés et des galeries sans compte, pas la bibliothèque ; vignettes regardées, écrans non parcourus. [Page Flows](https://pageflows.com/web/screens/) : galerie de vignettes vue, aucun parcours étudié. Aucun compte n'a été créé.
- **Non observé** : aucune application n'a été installée ni manipulée ; les transitions n'ont été vues que par images arrêtées, donc les durées du § 9 ne sont pas mesurées sur des produits d'Apple.
- **Sans référence visuelle suffisante** : aperçu de bulletin A4, centre de synchronisation, journal de caisse à deux devises. Leurs règles viennent des parcours de `ux-design.md` et des modèles proches (tableau dense, reçu, liste par état).
