# Direction artistique — web, Android, iOS

| Élément | Valeur |
|---|---|
| Statut | **V2 applicable** — 2026-12-25, remplace la V1.1 du 24 décembre, jugée trop austère |
| Portée | Apparence, structure des écrans, mouvement. Les parcours restent ceux de [ux-design.md](ux-design.md) |
| Priorité | En cas d'écart avec `ux-design.md` § 5.1, 9 et 11, ce document prévaut |
| Code | Tokens : `web/src/app/globals.css`. Composants : `web/src/components/{ui,patterns,shell}` |

Ce qui suit est notre choix, sauf mention « Apple » (Human Interface Guidelines) ou « WCAG ».

## 1. L'idée : la feuille et les protège-cahiers

Dans une école, chaque matière a son cahier, sous un protège-cahier de couleur, et l'on travaille sur une feuille blanche. L'interface reprend ces deux objets :

- **Une feuille blanche** aux grands coins arrondis, posée sur une couverture de couleur. On travaille sur la feuille ; la navigation et les outils restent sur la couverture.
- **La couverture dit quel cahier est ouvert** : sa couleur change avec le domaine, d'un seul attribut (`data-cahier`, posé par la coque).
- **Des aplats de couleur** qui disent *de quoi l'on parle* : une matière, une rubrique, une personne. La même matière a la même couleur à l'emploi du temps, aux notes, au bulletin et chez les familles.
- **Ce qui est fait est plein, ce qui reste est hachuré** : appels, notes saisies, factures réglées. Lisible en noir et blanc et par un œil daltonien.

Le parti pris s'arrête là. Tout le reste est calme : un seul bouton plein, pas de cadre, pas d'ombre sur ce qui ne flotte pas.

| Cahier | Domaine |
|---|---|
| sarcelle | accueil, notifications, compte |
| ciel | élèves et familles |
| menthe | classes, emploi du temps, présences |
| lilas | évaluations, résultats, bulletins |
| rose | personnel, paie |
| beurre | finances, caisse |
| peche | espace des familles |
| brume | rapports, documents, réglages, administration, plateforme |

## 2. Règles en bref

1. **Une feuille, pas des cartes.** Le contenu est posé sur la feuille ; l'espace et le titre séparent les sections. Aucun cadre gris, aucune carte blanche sur blanc.
2. **Quatre aplats au plus par écran**, sur une même rangée, en haut. Jamais une tuile dans une autre. Un tableau, un formulaire, une fiche n'en ont pas besoin.
3. **Un aplat n'est jamais un état.** Succès, alerte, danger et info ont leurs propres teintes, toujours avec un mot et une icône.
4. **Un seul bouton plein (sarcelle) par écran**, en capsule. Les autres sont neutres, ou dans le menu « … ».
5. **De grands chiffres, une petite unité** : `GrandChiffre`. Un chiffre a toujours sa période ou sa base de calcul.
6. **Un titre en deux temps** : le sujet à l'encre, sa précision en gris (`EntetePage precision`), par exemple « Élèves *140 inscrits* ».
7. **La couleur d'une personne** (`Initiales`) aide à retrouver une ligne ; son nom est toujours écrit.
8. **Rien d'inventé** : un chiffre affiché vient de l'API, une icône a une fonction, un vide s'explique.
9. **Tout s'aligne sur le même bord gauche.** Rien n'est centré, sauf la connexion et les états vides.
10. **Le mouvement répond à un geste** ou montre d'où vient ce qui apparaît. Rien ne bouge au repos, rien ne retarde une saisie.

## 3. Couleur

| Token | Rôle | Clair | Sombre |
|---|---|---|---|
| `toile` / `encre-toile` | la couverture : barre latérale, barre d'outils ; ce qui s'y écrit | selon le cahier | selon le cahier |
| `fond` | la feuille | `#FFFFFF` | `#141C1F` |
| `structure` | fond neutre dans la feuille : champ en lecture, piste d'onglets, total | `#F1F6F6` | `#1C262A` |
| `survol` | survol, bouton neutre | `#EAF1F1` | `#243035` |
| `selection` | ligne ou case choisie | `#DCEBEE` | `#17383F` |
| `texte-1` / `texte-2` / `texte-3` | texte, secondaire, discret | `#10262C` / `#44575D` / `#586A70` | `#EDF4F5` / `#B3C1C6` / `#95A5AB` |
| `action`, `bouton` | lien, bouton plein | `#0F5C6E` | `#74CBDC`, `#1B7D92` |
| `encre` / `sur-encre` | jour choisi, notification brève | `#10262C` / `#FFFFFF` | `#EDF4F5` / `#10262C` |

**Aplats** (`bg-menthe text-encre-menthe`, ou `APLATS[…]`) : `menthe`, `ciel`, `lilas`, `rose`, `beurre`, `peche`, `sauge`, `brume` (neutre).
Les couvertures reprennent ces couleurs, plus `sarcelle`. Sur une couverture, `texte-1`, `texte-2` et `encre-toile` seulement, jamais `texte-3`.
`aplatMatiere(nom)` donne la couleur d'une matière, `aplatDe(cle)` celle d'une personne ou d'un objet ; elles ne changent jamais d'un écran à l'autre.

Les autres tokens (papier, petite étiquette, case d'un registre, chiffres qui suivent la largeur, trait de l'option active) et la règle qui refuse toute valeur écrite ailleurs : [design-system-states.md](design-system-states.md#jetons--une-seule-source).

**Contrastes calculés (WCAG 2)** — texte sur la feuille : 15,7 / 7,6 / 5,7 en clair, 15,5 / 9,4 / 6,8 en sombre ; texte discret sur la sélection, le cas le plus faible : 4,6 et 4,9 ; blanc sur bouton : 7,6 et 4,8 ; encre sur son aplat : 7,4 à 8,4 en clair, 8,5 à 9,2 en sombre ; contour de champ : 3,5 et 4,5 (minimum 3).

## 4. Typographie

**Figtree** (licence OFL, 20 Ko, hébergée par nous). Comparée à Manrope, Onest et Plus Jakarta Sans avec de vrais noms congolais : la plus étroite, donc celle qui coupe le moins les noms, avec des chiffres alignés.

| Classe | Taille | Emploi |
|---|---|---|
| `text-heading` | 34 px (27 au téléphone), 650 | titre de page |
| `text-display` | 42 px (34), 600 | grand chiffre |
| `text-title` | 21 px, 650 | section, dialogue |
| `text-headline` | 17 px, 600 | ligne importante, aplat |
| `text-body` | 16 px | saisie, lecture |
| `text-small` | 14 px | tableau, liste, bouton |
| `text-caption`, `text-micro` | 13, 12 px | aide, en-tête de colonne |

Quatre tailles au plus par écran. Montants et numéros avec la classe `tabular`. Jamais de capitales espacées ni de surtitre.

## 5. Forme et espace

- Rayons : 8 (`sm`), 12 (`md`, champs), 18 (`lg`, listes et menus), 24 (`xl`, tuiles), 30 (`feuille`). Boutons, filtres, onglets et statuts en capsule. Intérieur = extérieur − marge.
- Rythme : 4, 8, 12, 16, 24, 32. Entre deux sections, 32.
- Hauteurs : 40 px pour un bouton, 44 px pour un champ ; au doigt, 44 et 48 px (Apple, WCAG 2.5.5). 52 px pour une ligne de tableau.
- Ombre réservée à ce qui flotte : menu, dialogue, feuille modale. `shadow-posee`, presque invisible, pour la seule pastille choisie.

## 6. Mouvement

| Geste | Mouvement | Durée |
|---|---|---|
| Ouvrir une page | la feuille reste, le contenu monte de 10 px | 260 ms |
| Changer d'onglet ou de segment | la pastille glisse de l'ancien au nouveau choix | 240 ms |
| Menu, bulle | grandit depuis son bouton (`animate-apparition`) | 220 ms |
| Dialogue | monte et grandit légèrement (`animate-dialogue`) | 320 ms |
| Feuille latérale | glisse du bord ; du bas au téléphone | 320 ms |
| Enregistrer | le bouton montre la progression, puis une coche qui se trace | 260 ms |
| Lire un graphique | les colonnes poussent, la courbe se trace, une seule fois | 520 ms |
| Cocher, saisir une note | aucun mouvement : la réponse est immédiate | < 100 ms |

Courbes : `--ease-out` pour ce qui arrive, `--ease-ressort` pour ce qui s'ouvre. Sortie deux fois plus courte que l'entrée. `transform` et `opacity` seulement. Mouvement réduit : tout s'affiche sans animation et reste compréhensible.

Piège : Radix n'attend que les `animation` CSS. Une sortie écrite en `transition` est coupée net.

## 7. Composants

| Besoin | Composant |
|---|---|
| Titre, précision, contexte, actions | `EntetePage` (`patterns/page`) |
| Deux à quatre chiffres | `ChiffresCles` |
| Un sujet sur son aplat, avec une flèche | `Tuile` |
| Fait et reste à faire | `Avancement` (barre), `Registre` (cases, jusqu'à 60), `Anneau` (un par écran) |
| Semaine | `BandeJours` |
| Personne | `Initiales` + nom |
| Un choix parmi cinq | `ChoixSegmente` ; un écran en parties : `Onglets` |
| Lignes à comparer | `Tableau` ; au téléphone, titre, détail, valeur à droite, puis précisions « Libellé : valeur ». Lignes à parcourir ou à traiter : `ListeGroupee` |
| État | `Statut` dans une liste, `StatusBadge` une fois par fiche |
| Rien à montrer | `EmptyState` : pourquoi, puis quoi faire |

Une ligne de tableau mène à sa fiche ; pas de colonne « Actions » visible, un menu « … » au plus.

## 8. Modèles d'écran

- **Accueil** : salutation en deux temps, puis ce qu'il faut faire aujourd'hui, puis deux à quatre chiffres. Chaque rôle voit son travail, pas celui des autres.
- **Liste** : titre et nombre, recherche et filtres en capsule sur une ligne, tableau. Le filtre actif se voit.
- **Fiche** : initiales ou aplat, nom, état, geste du moment ; onglets ; définitions à gauche, activité à droite.
- **Formulaire** : une colonne de 640 px, sections titrées, aide sous le champ, actions en bas à gauche. Après l'enregistrement, une page ou un message qui dit la suite.
- **Emploi du temps** : un cours est un aplat de sa matière ; les cases vides montrent le papier Seyès (`seyes`).
- **Connexion** : une feuille, une seule question à la fois, un dessin d'objets d'école, rien d'autre.

## 9. Contrôle avant livraison d'un écran

1. À quoi sert l'écran se comprend en trois secondes ; le geste principal est le seul bouton plein.
2. Vu à 1440 et 1366 px, à 390 et 360 px, en clair et en sombre, avec un nom long et sans données.
3. Aucun débordement horizontal ; cibles de 44 px au doigt ; focus visible ; parcours au clavier.
4. Aucune couleur, taille ou ombre hors tokens.
5. Un élément de moins : ce qui n'aide pas est retiré.

## 10. Références regardées

Images et vidéos choisies par le commanditaire (applications d'apprentissage, de planning et de vente), logiciels scolaires (Pronote, École Directe, Toddle, Arbor, iDoceo, Untis, Google Classroom, Apple Schoolwork) et outils reconnus pour leur soin (Structured, Tiimo, Things, Linear, Amie, Notion Calendar, Family, Duolingo). Aucune image de tiers n'est dans ce dépôt. Retenu : les aplats doux et les chiffres très grands des premières ; la densité utile des seconds, à alléger ; l'accueil centré sur la journée et la pastille qui glisse des derniers.

## 11. Écarts assumés avec Apple

- Onglets et boutons en capsule partout, y compris sur le Web : cohérence avec les applications mobiles.
- Police de marque au lieu de San Francisco, qui n'est pas disponible hors des appareils Apple ; les applications mobiles gardent la police du système.
