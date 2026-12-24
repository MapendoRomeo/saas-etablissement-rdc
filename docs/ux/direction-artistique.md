# Direction artistique — web, Android, iOS

| Élément | Valeur |
|---|---|
| Statut | **V1.1 applicable** — 2026-12-24, complétée après la recherche visuelle ([références](references-visuelles.md)) ; ce qui a changé : § 13 |
| Portée | Apparence, structure des écrans, mouvement. Les parcours et contenus restent ceux de [ux-design.md](ux-design.md) |
| Priorité | En cas d'écart avec `ux-design.md` § 5.1, 9 et 11, ce document prévaut ; les écarts sont listés au § 11 |
| Conservé | Sarcelle de marque `#0F5C6E`, statuts vert / ambre / rouge / bleu, police système, français, densité des tableaux |

**Origine des règles** — `[HIG]` : recommandation lue dans les Human Interface Guidelines (lien au § 12).
`[MAISON]` : Apple ne formule pas de recommandation explicite ; la raison du choix est donnée.
`[WCAG]` : exigence de contraste ou de taille. `[VU]` : choix tiré d'un écran réel, décrit dans les références.

---

## 1. Décisions en bref

1. **Le contenu est posé sur le fond, pas dans une carte.** Fond de contenu blanc, structure (barre latérale, groupes) gris très clair. Aucun cadre blanc + bordure + ombre.
2. **Une coque unique** : barre latérale 248 px, barre d'outils 52 px, titre de page à gauche, action principale à droite du titre.
3. **Tout s'aligne sur le même bord gauche** : titre, contexte, filtres, tableau, formulaire. Rien n'est centré, sauf la connexion et les états vides.
4. **Pas de surtitre.** Le contexte (classe, période, année) est une ligne *sous* le titre.
5. **Une seule action pleine (sarcelle) par écran** ; le reste est neutre ou dans le menu « … ».
6. **La couleur signale l'action ou l'exception.** Un état normal (« Actif », « Présent ») reste en texte neutre.
7. **Un séparateur avant une bordure, un espace avant un séparateur.** L'ombre est réservée à ce qui flotte.
8. **Clair et sombre suivent le système**, sans réglage dans l'application.
9. **Composants natifs sur mobile.** Aucun effet de verre ajouté par nous.
10. **Le mouvement explique un changement de niveau** (menu, feuille, panneau). Il n'accompagne jamais une saisie.

---

## 2. Couleur

### 2.1 Tokens

Deux fonds, une surface élevée. En clair comme en sombre, le **contenu est l'extrême** (le plus clair / le plus foncé) et la **structure** est un cran vers le gris. `[MAISON]` : reprend la relation contenu / barre latérale des applications de bureau d'Apple, sans leur transparence.

| Token | Rôle | Clair | Sombre |
|---|---|---|---|
| `fond` | Fond de page et de contenu | `#FFFFFF` | `#11161A` |
| `structure` | Barre latérale, fond groupé, ligne de total | `#F3F5F7` | `#1A2126` |
| `eleve` | Menu, dialogue, feuille, toast | `#FFFFFF` + ombre | `#222A30` + liseré |
| `survol` | Ligne ou élément survolé, pressé | `#EDF0F3` | `#262F36` |
| `selection` | Ligne sélectionnée | `#E3F0F3` | `#17343D` |
| `selection-nav` | Section active de la barre latérale | `#D6E7EB` | `#1D414B` |
| `separateur` | Trait décoratif entre éléments | `#D8DEE4` | `#313B43` |
| `bordure-champ` | Contour des champs, cases, boutons neutres | `#7F8B97` | `#74818D` |
| `texte-1` | Titres, valeurs, corps | `#16212B` | `#EEF2F5` |
| `texte-2` | Contexte, libellés, aide | `#4B5966` | `#B4BFC9` |
| `texte-3` | Métadonnées, invite de saisie | `#5F6B78` | `#97A3AF` |
| `action` | Lien, bouton texte, icône active, focus | `#0F5C6E` | `#6CC5D9` |
| `bouton` | Remplissage du bouton principal | `#0F5C6E` | `#1C7F97` |
| `bouton-survol` | Idem, survolé ou pressé | `#0B4A59` | `#186F84` |
| `sur-bouton` | Texte sur bouton plein | `#FFFFFF` | `#FFFFFF` |
| `sur-selection` | Texte sur `selection-nav` | `#0B4A59` | `#A5DEEB` |
| `succes` / fond | Payé, publié, synchronisé | `#1C7547` / `#E7F3EC` | `#63C993` / `#15301F` |
| `alerte` / fond | Retard, en attente, à vérifier | `#985600` / `#FBF1E3` | `#F0B054` / `#38270C` |
| `danger` / fond | Absent, erreur, destruction | `#B42318` / `#FBEAE8` | `#FF8A7E` / `#40191A` |
| `info` / fond | Justifié, information | `#175CD3` / `#E8EFFC` | `#8AB4FF` / `#17294A` |
| `bouton-danger` | Bouton destructif plein | `#B42318` | `#D0443A` |
| `voile` | Derrière une modale | `rgb(22 33 43 / .40)` | `rgb(0 0 0 / .60)` |

Le doré `#F2B705` n'est plus un token d'interface : 1,8:1 sur blanc et confusion avec `alerte`. Il reste réservé au logo.

### 2.2 Contrastes calculés (formule WCAG 2, minimum 4,5 pour le texte, 3 pour les composants)

| Paire | Clair | Sombre |
|---|---|---|
| `texte-1` sur `fond` / `structure` / `eleve` | 16,3 / 14,9 / 16,3 | 16,2 / 14,5 / 12,9 |
| `texte-2` sur `fond` / `structure` / `eleve` | 7,2 / 6,6 / 7,2 | 9,7 / 8,7 / 7,8 |
| `texte-3` sur `fond` / `structure` / `selection` | 5,4 / 5,0 / 4,7 | 7,1 / 6,3 / 5,1 |
| `action` sur `fond` / `structure` / `selection` | 7,6 / 6,9 / 6,5 | 9,2 / 8,2 / 6,7 |
| `sur-bouton` sur `bouton` / `bouton-survol` | 7,6 / 9,8 | 4,6 / 5,8 |
| `bouton` contre `fond` / `eleve` (composant) | 7,6 / 7,6 | 3,9 / 3,1 |
| `sur-selection` sur `selection-nav` | 7,7 | 7,5 |
| `bordure-champ` contre `fond` / `structure` / `eleve` (composant) | 3,5 / 3,2 / 3,5 | 4,6 / 4,1 / 3,7 |
| `succes` sur `fond` / son fond | 5,7 / 5,0 | 8,9 / 7,0 |
| `alerte` sur `fond` / son fond | 5,7 / 5,1 | 9,6 / 7,5 |
| `danger` sur `fond` / son fond | 6,6 / 5,6 | 8,0 / 6,7 |
| `info` sur `fond` / son fond | 6,0 / 5,2 | 8,7 / 6,9 |

Défauts corrigés dans l'existant : le contour des champs `neutral-200` valait **1,36:1** (minimum 3) ; `neutral-500` valait 4,29 sur `neutral-50` et 4,02 sur `neutral-100` (minimum 4,5) ; la carte blanche sur `neutral-50` valait 1,06:1, d'où l'ajout d'une bordure **et** d'une ombre pour la rendre visible.

### 2.3 Règles d'emploi

| Règle | Origine |
|---|---|
| Une couleur a un seul sens. `action` ne sert ni de décor ni de statut ; `danger` ne sert jamais à attirer l'œil | [HIG Couleur](https://developer.apple.com/design/human-interface-guidelines/color) |
| Jamais la couleur seule : icône ou mot en plus | [HIG Couleur](https://developer.apple.com/design/human-interface-guidelines/color), UX-04 |
| Suivre l'apparence du système ; pas d'interrupteur clair/sombre sur iOS et Android | [HIG Mode sombre](https://developer.apple.com/design/human-interface-guidelines/dark-mode) |
| Web : choix « Système / Clair / Sombre » toléré dans le menu du compte, « Système » par défaut | `[MAISON]`, **écart** à la recommandation d'Apple : sur un poste partagé, l'utilisateur ne maîtrise pas toujours le réglage du système |
| Viser 7:1 pour le petit texte personnalisé, 4,5:1 au minimum | [HIG Mode sombre](https://developer.apple.com/design/human-interface-guidelines/dark-mode) |
| En sombre, une surface élevée est **plus claire** que le fond | [HIG Mode sombre](https://developer.apple.com/design/human-interface-guidelines/dark-mode) (couleurs *base* et *elevated*) |
| Avec `prefers-contrast: more` : `texte-3` → `texte-2`, `separateur` → `bordure-champ` | [HIG Accessibilité](https://developer.apple.com/design/human-interface-guidelines/accessibility) (contraste accru) |
| Pas de dégradé, pas de flou, pas de transparence dans le contenu | [HIG Matériaux](https://developer.apple.com/design/human-interface-guidelines/materials) pour le verre dans le contenu ; le reste est `[MAISON]` (demande du propriétaire) |
| Aperçu de bulletin, reçu, facture : la feuille reste blanche en mode sombre | `[MAISON]` : c'est l'image fidèle d'un document imprimé |

### 2.4 Variables web (Tailwind 4)

```css
:root {
  color-scheme: light dark;
  --fond: #ffffff; --structure: #f3f5f7; --eleve: #ffffff; --survol: #edf0f3;
  --selection: #e3f0f3; --selection-nav: #d6e7eb;
  --separateur: #d8dee4; --bordure-champ: #7f8b97;
  --texte-1: #16212b; --texte-2: #4b5966; --texte-3: #5f6b78;
  --action: #0f5c6e; --bouton: #0f5c6e; --bouton-survol: #0b4a59;
  --sur-bouton: #ffffff; --sur-selection: #0b4a59;
  --succes: #1c7547; --succes-fond: #e7f3ec;
  --alerte: #985600; --alerte-fond: #fbf1e3;
  --danger: #b42318; --danger-fond: #fbeae8; --bouton-danger: #b42318;
  --info: #175cd3; --info-fond: #e8effc;
  --voile: rgb(22 33 43 / 0.4);
  --ombre-menu: 0 0 0 1px rgb(22 33 43 / 0.08), 0 8px 24px rgb(22 33 43 / 0.14);
  --ombre-dialogue: 0 0 0 1px rgb(22 33 43 / 0.06), 0 24px 64px rgb(22 33 43 / 0.22);
}
@media (prefers-color-scheme: dark) {
  :root {
    --fond: #11161a; --structure: #1a2126; --eleve: #222a30; --survol: #262f36;
    --selection: #17343d; --selection-nav: #1d414b;
    --separateur: #313b43; --bordure-champ: #74818d;
    --texte-1: #eef2f5; --texte-2: #b4bfc9; --texte-3: #97a3af;
    --action: #6cc5d9; --bouton: #1c7f97; --bouton-survol: #186f84;
    --sur-selection: #a5deeb;
    --succes: #63c993; --succes-fond: #15301f;
    --alerte: #f0b054; --alerte-fond: #38270c;
    --danger: #ff8a7e; --danger-fond: #40191a; --bouton-danger: #d0443a;
    --info: #8ab4ff; --info-fond: #17294a;
    --voile: rgb(0 0 0 / 0.6);
    --ombre-menu: 0 0 0 1px rgb(255 255 255 / 0.1), 0 8px 24px rgb(0 0 0 / 0.5);
    --ombre-dialogue: 0 0 0 1px rgb(255 255 255 / 0.1), 0 24px 64px rgb(0 0 0 / 0.6);
  }
}
```

Remplacements dans l'existant :

| Aujourd'hui | Devient |
|---|---|
| `bg-neutral-50` (page), `bg-surface` (carte) | `fond` ; `structure` pour un groupe |
| `border-neutral-200` sur un champ | `bordure-champ` |
| `border-neutral-200` ailleurs | `separateur`, ou rien |
| `text-neutral-950` / `700` / `500` | `texte-1` / `texte-2` / `texte-3` |
| `text-brand-700` / `bg-brand-700` / `bg-brand-50` | `action` / `bouton` / `selection` |
| `shadow-elevation-1` | supprimé |
| `shadow-elevation-2` | `ombre-menu` ou `ombre-dialogue` |

### 2.5 Android et iOS

| Rôle | iOS | Android (`ColorScheme`, clair / sombre) |
|---|---|---|
| Fonds, textes, séparateurs | **Couleurs système** : `systemBackground`, `systemGroupedBackground`, `.primary`, `.secondary`, `separator` ([HIG Couleur](https://developer.apple.com/design/human-interface-guidelines/color)) | `background` et `surface` = `fond` ; `surfaceContainer*` = `structure` ; `surfaceContainerHigh` = `eleve` ; `onSurface` = `texte-1` ; `onSurfaceVariant` = `texte-2` ; `outline` = `bordure-champ` ; `outlineVariant` = `separateur` |
| Teinte | `AccentColor` : `#0F5C6E` / `#6CC5D9` | `primary` : `#0F5C6E` / `#6CC5D9` |
| Texte sur teinte | `sur-bouton` | `onPrimary` : `#FFFFFF` / `#06232B` (convention Material en sombre) |
| Bouton plein | `.borderedProminent` avec `.tint` = `bouton` (`#0F5C6E` / `#1C7F97`), texte blanc | `Button` par défaut |
| Onglet actif | teinte `AccentColor` | `secondaryContainer` = `selection-nav`, `onSecondaryContainer` = `sur-selection` |
| Statuts | jeux de couleurs du § 2.1 | idem ; `error` = `danger`, `errorContainer` = `danger-fond` |

- iOS : ne pas utiliser `AccentColor` sombre comme remplissage sous un texte blanc (contraste 2:1).
- Android : couleur dynamique (fond d'écran) **désactivée**. `[MAISON]` : les statuts et la marque doivent rester identiques d'un appareil partagé à l'autre.

---

## 3. Typographie

Police système partout : SF sur iOS, Roboto sur Android, pile système sur le web. Graisses autorisées : 400, 500, 600 ; 700 seulement pour les grands titres iOS gérés par le système. Pas de graisse fine ([HIG Typographie](https://developer.apple.com/design/human-interface-guidelines/typography)).

| Rôle | Web (px, taille/interligne/graisse) | iOS (style dynamique, 100 %) | Android (sp, rôle M3) |
|---|---|---|---|
| Titre de page | 28/34/600, approche −0,01 em ; 24/30 sous 768 px | `.largeTitle` 34/41 géré par `NavigationStack` ; `.inline` au second niveau | `headlineSmall` 24/32, dans la barre |
| Chiffre clé | 28/34/600 tabulaire | `.title` 28/34 + `.monospacedDigit()` | `headlineMedium` 28/36 |
| Titre de section | 18/24/600 | `.title3` 20/25 semibold | `titleMedium` 16/24/500 |
| Titre de ligne, de dialogue | 16/22/600 | `.headline` 17/22 | `bodyLarge` 16/24, ou `titleMedium` |
| Corps, champ de saisie | 16/24/400 | `.body` 17/22 | `bodyLarge` 16/24 |
| Tableau, liste, navigation | 14/20/400 ou 500 | `.subheadline` 15/20 | `bodyMedium` 14/20 |
| Libellé de champ, bouton | 14/20/500 | `.subheadline` / `.body` | `labelLarge` 14/20/500 |
| Aide, erreur, métadonnée | 13/18/400 | `.footnote` 13/18 | `bodySmall` 12/16 |
| En-tête de colonne, groupe de barre latérale | 12/16/600 | `.footnote` | `labelMedium` 12/16/500 |
| Matricule, référence | 14/20 chasse fixe | `.body.monospaced()` | `bodyMedium` + `FontFamily.Monospace` |

- **Au plus trois tailles et deux graisses par écran**, titre compris. `[MAISON]` : la hiérarchie vient de l'espace et de la position avant la taille.
- Pas de capitales espacées, pas d'italique d'interface, pas de texte centré sur plus de deux lignes. `[MAISON]` : lisibilité pour un public à littératie variable. Exception : « NOM POST-NOM » en capitales, usage administratif existant.
- iOS : uniquement des styles dynamiques, jamais `.system(size:)`. Agrandissement jusqu'à 200 % sans perte d'information ([HIG Accessibilité](https://developer.apple.com/design/human-interface-guidelines/accessibility)) ; aux grandes tailles, les éléments côte à côte s'empilent.
- Chiffres : `tabular-nums`, alignés à droite en colonne, unité toujours visible.
- Plancher : 12 px web, 11 pt iOS (minimum HIG), 12 sp Android.

---

## 4. Espace, forme, profondeur

**Échelle** : 4, 8, 12, 16, 24, 32, 48. Aucune autre valeur. Apple ne publie pas d'échelle d'espacement ; on garde celle du projet.

| Écart | Valeur |
|---|---|
| Icône ↔ texte | 8 |
| Libellé ↔ champ ; champ ↔ aide | 6 (exception admise) |
| Champ ↔ champ | 16 |
| Section ↔ section | 32 |
| Titre de page ↔ contenu | 24 |
| Marge latérale du contenu | 32 (≥ 1280), 24 (768–1279), 16 (< 768 et mobile) |

| Rayon | Valeur | Usage |
|---|---|---|
| petit | 6 | Case à cocher, étiquette de statut, cellule de saisie |
| moyen | 8 | Bouton, champ, élément de barre latérale, menu (intérieur) |
| grand | 12 | Menu, toast, groupe |
| aucun | 0 | Tableau, document A4 |
| dialogue | 16 | Dialogue, feuille modale (haut) |

Sur iOS et Android, garder les formes natives des composants. Un rayon intérieur est toujours plus petit que le rayon extérieur : intérieur = extérieur − marge.

**Règle d'élévation** `[MAISON]`, fondée sur [HIG Mise en page](https://developer.apple.com/design/human-interface-guidelines/layout) (grouper par l'espace, un conteneur ou un trait) :

| Question | Réponse |
|---|---|
| L'élément recouvre-t-il du contenu et peut-on le fermer ? | Ombre permise (`ombre-menu`, `ombre-dialogue`) |
| Deux groupes voisins se confondent-ils ? | 1. Espace de 32 ; 2. titre de section ; 3. séparateur ; 4. fond `structure` — dans cet ordre, un seul à la fois |
| Faut-il encadrer un bloc de contenu ? | Non. Seules exceptions : champ de saisie, zone de dépôt de fichier, document A4 |

**Le groupe** `[VU]` (Réglages Système sur Mac) : fond `structure`, rayon 12, marge interne 16, **sans bordure ni ombre**, titre en 600 au-dessus. Réservé aux réglages, au récapitulatif d'un paiement et aux contrôles d'un bulletin. Jamais pour une liste d'objets, jamais imbriqué.

Interdits : bordure **et** ombre sur le même élément statique ; bloc encadré dans un bloc encadré ; ombre au survol d'une ligne.

**Séparateurs** : 1 px `separateur`. Dans une liste, le trait commence au début du texte ; dans un tableau, il prend toute la largeur. Pas de trait après la dernière ligne ni sous un titre déjà suivi d'un espace.

**Icônes** : trait 1,75 px, 18 px dans la barre latérale et les boutons, 20 px dans la barre d'outils, 24 pt/dp sur mobile (SF Symbols, Material Symbols). Une icône accompagne une action ou un statut, jamais un titre de section ni un chiffre clé.

---

## 5. Coque web

```text
┌────────────────────┬─────────────────────────────────────────────────────────┐
│ École Lumière    ⌄ │ ‹ Élèves                    [ Rechercher  Ctrl K ] 🔔 IM │ 52
│ Année 2026–2027    ├─────────────────────────────────────────────────────────┤
│                    │                                                         │
│ Vue d'ensemble     │ 1re Électronique A                    [Prendre l'appel] │
│ Élèves             │ Secondaire · 28 élèves · titulaire M. Kalala            │
│ Scolarité        ▸ │                                                         │
│ Finances         ▸ │ contenu posé sur le fond, aligné sur le titre           │
│                    │                                                         │
│ Aide               │                                                         │
└────────────────────┴─────────────────────────────────────────────────────────┘
        248                              fluide
```

| Zone | Spécification |
|---|---|
| Barre latérale | 248 px, fond `structure`, trait droit `separateur`, sans ombre, marge interne 12. Éléments : 32 px de haut (44 au tactile), rayon 8, icône 18 en `texte-2`, texte 14/20/500. Actif : fond `selection-nav`, texte et icône `sur-selection`, graisse 600, `aria-current="page"` |
| Niveaux | Deux au maximum, groupes titrés en un ou deux mots ([HIG Barres latérales](https://developer.apple.com/design/human-interface-guidelines/sidebars)). Au-delà : liste puis fiche |
| Sélecteur de contexte | En haut : établissement (15/20/600) et année (13/18). Ouvre un menu : changer d'établissement, changer d'année. Rien d'important en bas de la barre ([HIG Barres latérales](https://developer.apple.com/design/human-interface-guidelines/sidebars)) : seulement « Aide » |
| Barre d'outils | 52 px, fond `fond`, collante. Trait bas **seulement** quand du contenu passe dessous. Trois groupes au plus ([HIG Barres d'outils](https://developer.apple.com/design/human-interface-guidelines/toolbars)) : retour au parent · recherche · notifications et compte |
| Recherche | Deux portées, deux emplacements ([WWDC26, recherche](https://developer.apple.com/videos/play/wwdc2026/292/)) : globale = **bouton** de la barre d'outils, ouvre un panneau de résultats groupés par type ; locale = champ sous le titre, invite précise (« Rechercher un élève »). Jamais deux champs visibles |
| Retour | Chevron + nom du parent (« ‹ Élèves »). Jamais le chemin complet, jamais sur un écran de premier niveau |
| Titre de page | `h1` unique, 24 px sous la barre d'outils. Quand il sort de l'écran, il réapparaît en 14/20/600 dans la barre d'outils (principe du grand titre, [HIG Barres d'outils](https://developer.apple.com/design/human-interface-guidelines/toolbars)) |
| Fil de contexte | Une ligne sous le titre, 14/20 `texte-2`, éléments séparés par « · ». Porte classe, période, échéance, statut. Remplace le surtitre |
| Actions de page | À droite du titre : une action pleine, une neutre au plus, puis « … » |
| Bandeaux | Sous la barre d'outils, pleine largeur du contenu, 40 px min., fond de statut, icône + phrase + action. Un seul à la fois ; priorité : accès support, session, hors ligne, lecture seule. L'accès support couvre toute la fenêtre |

**Largeur de contenu**, toujours alignée au bord gauche :

| Contenu | Largeur |
|---|---|
| Tableau, grille de saisie, journal | fluide, 1440 max. |
| Fiche | 1200 max. ; colonne d'appoint 320 à partir de 1280 |
| Formulaire | 640 max. ; à partir de 1280, titre de section à gauche (240) et champs à droite (560) |
| Texte suivi | 680 max. |

**Adaptation**

| Largeur | Coque |
|---|---|
| ≥ 1024 | Barre latérale fixe ; bouton pour la masquer, choix mémorisé |
| 768–1023 | Barre latérale masquée, ouverte en panneau (280 px, voile, piège de focus) par un bouton à gauche de la barre d'outils |
| < 768 | Même panneau, plein écran moins 56 px. Barre d'outils : menu, titre, une icône d'action. Bouton principal des formulaires et grilles dans une barre basse collante de 64 px |

Pas de barre d'onglets en bas sur le web. `[MAISON]` : elle entrerait en concurrence avec celle du navigateur ; les applications natives couvrent cet usage. Le masquage automatique de la barre latérale quand la fenêtre rétrécit suit [HIG Barres latérales](https://developer.apple.com/design/human-interface-guidelines/sidebars).

---

## 6. Navigation mobile

| Sujet | iOS | Android |
|---|---|---|
| Racine | `TabView`, 5 onglets au plus, libellé d'un mot, symbole plein | `NavigationBar`, 3 à 5 destinations, libellé toujours visible ; `NavigationRail` à partir de 600 dp |
| Règle | Les onglets naviguent, ils n'agissent pas ; ils restent visibles ; aucun onglet désactivé, un onglet vide explique pourquoi ([HIG Barres d'onglets](https://developer.apple.com/design/human-interface-guidelines/tab-bars)) | Identique |
| Pastille | Réservée à ce qui exige une action : conflit de synchronisation, notification non lue ([HIG Barres d'onglets](https://developer.apple.com/design/human-interface-guidelines/tab-bars)) | Identique |
| Titre | Grand titre à la racine, `.inline` ensuite | `MediumTopAppBar` à la racine, `TopAppBar` ensuite |
| Pile | `NavigationStack`, retour système et geste | Retour système prédictif |
| Action principale | Bouton de barre à droite, ou bouton plein en bas pour une saisie | Bouton plein en bas pour une saisie ; bouton flottant pour « ajouter » dans une liste, un seul |
| Contexte (enfant, classe) | Menu sous le titre | Menu sous le titre |
| Barres | Apparence standard du système. Sur iOS 26 et suivants, le verre des barres vient d'UIKit/SwiftUI ; **aucun `glassEffect` ajouté**, jamais dans le contenu ([HIG Matériaux](https://developer.apple.com/design/human-interface-guidelines/materials)) | Barres opaques, `surfaceContainer` au défilement |

Onglets par rôle : ceux de `ux-design.md` § 5.3. « Plus » est un vrai écran (profil, synchronisation, aide, établissement, déconnexion), pas un débordement automatique : Apple déconseille l'onglet de débordement.

---

## 7. Composants

| Composant | Règle |
|---|---|
| Bouton principal | Plein `bouton`. 36 px dans une barre ou un titre, 40 dans un formulaire, 44 au tactile. Libellé = verbe + objet (« Enregistrer le paiement »). Un seul par écran ; Apple en admet un ou deux ([HIG Boutons](https://developer.apple.com/design/human-interface-guidelines/buttons)) |
| Bouton neutre | Fond `fond`, contour `bordure-champ`, texte `texte-1`. En tableau : bouton texte `action`, sans contour |
| Hiérarchie | Par le style, jamais par la taille : deux boutons voisins ont la même hauteur ([HIG Boutons](https://developer.apple.com/design/human-interface-guidelines/buttons)) |
| Destructif | Texte `danger` dans la page ; plein `bouton-danger` seulement dans le dialogue de confirmation. Jamais le bouton par défaut ([HIG Boutons](https://developer.apple.com/design/human-interface-guidelines/buttons)) |
| En cours | Indicateur **dans** le bouton, libellé « Enregistrement… », largeur figée |
| Champ | Libellé au-dessus, toujours visible ; l'invite ne remplace pas le libellé ([HIG Champs de texte](https://developer.apple.com/design/human-interface-guidelines/text-fields)). Hauteur 40 (48 au tactile), contour 1 px, focus 2 px `action`. Largeur selon le contenu : date 160, montant 180, téléphone 220 |
| Choix | ≤ 5 options courtes : sélecteur segmenté ([HIG](https://developer.apple.com/design/human-interface-guidelines/segmented-controls) : 5 segments environ sur iPhone) ; 6 à 15 : menu ; plus : champ avec recherche |
| Statut | **En ligne** (tableau, liste) : icône 16 colorée + mot en `texte-1`, sans fond. **Étiquette à fond** : une par fiche, à côté du contexte. État normal : mot seul en `texte-2`, sans icône |
| Menu | Fond `eleve`, rayon 12, éléments de 32 px (44 au tactile), destructif en dernier après un séparateur |
| Toast | Succès bref et sans conséquence uniquement, 4 s, en bas à droite (bas sur mobile). Une erreur reste dans la page |
| Focus | Anneau 3 px `action`, décalage 2 px ; en sombre, même teinte claire |

---

## 8. Modèles d'écran

### 8.1 Liste
- Web : tableau posé sur le fond. En-tête 36 px, 12/16/600 `texte-2`, sans fond, collant sous la barre d'outils. Lignes 44 px ; séparateurs ; survol `survol` si la ligne ouvre une fiche. Première colonne = nom, en lien `texte-1` 500.
- Au-dessus : recherche (280 px), trois filtres au plus en boutons-menus, « Effacer » si un filtre est actif, nombre de résultats à droite.
- Cinq à sept colonnes. Tri au clic sur l'en-tête, second clic = ordre inverse ([HIG Listes et tableaux](https://developer.apple.com/design/human-interface-guidelines/lists-and-tables)).
- Séparateurs par défaut (Mail, Schoolwork) ; alternance `fond` / `structure` **sans séparateurs** à partir de 8 colonnes (Finder). Jamais les deux `[VU]`.
- **Liste de travail** (notes à saisir, justificatifs, factures en retard) : lignes groupées par état, celui qui demande une action en premier ; seul cet état est coloré `[VU]` (Schoolwork).
- Nom d'élève : « NOM POST-NOM » en 600, prénom en 400. L'œil suit la clé de tri `[VU]`.
- Sous 768 px et sur mobile : **lignes, pas cartes**. Titre 16/22/500, détail 14/20 `texte-2`, valeur ou statut à droite, chevron si navigation. iOS `List(.plain)`, Android `ListItem` + `HorizontalDivider`.

### 8.2 Fiche
- Titre = nom ; contexte = matricule · classe · statut. Action « Modifier », le reste dans « … ».
- Contenu en listes de définitions : libellé 180 px `texte-2`, valeur `texte-1`, lignes de 36 px, sections espacées de 32 px. Pas de champ grisé pour une lecture seule.
- Onglets soulignés si plus de quatre sections ; six au plus.
- À partir de 1280 : colonne d'appoint 320 (tuteurs, solde), séparée par un trait vertical.
- Mobile : iOS `List(.insetGrouped)` ; Android sections `ListItem` sur le fond.

### 8.3 Formulaire
- Une colonne ; deux champs côte à côte seulement s'ils se lisent ensemble (début / fin, montant / devise).
- Valeurs par défaut fournies, choix plutôt que frappe ([HIG Saisie](https://developer.apple.com/design/human-interface-guidelines/entering-data)). Facultatif signalé « (facultatif) » ; pas d'astérisque.
- Contrôle au départ du champ, erreur sous le champ avec la correction à faire.
- **Écart assumé** : Apple suggère de rendre « Continuer » indisponible tant que l'obligatoire manque. Ici le bouton reste actif et l'envoi liste les erreurs, car un bouton grisé n'explique rien à un lecteur d'écran ni à un débutant.
- Fin de formulaire : « Annuler » puis action principale à droite ; barre collante si le formulaire dépasse l'écran.
- iOS : `Form` natif. Android : `OutlinedTextField`, une colonne.

### 8.4 Feuille modale
- Pour une tâche courte et autonome : trois champs au plus, ou une confirmation. Une seule à la fois ; un parcours long a sa propre page ([HIG Feuilles](https://developer.apple.com/design/human-interface-guidelines/sheets)).
- Web : 400 / 560 / 720 px, rayon 16, `ombre-dialogue`, titre 16/22/600, annulation à gauche de l'action. Sous 768 px : feuille basse pleine largeur.
- iOS : `.sheet`, hauteurs moyenne et grande, poignée si redimensionnable ; annuler à gauche (`.cancellationAction`), titre au centre, valider à droite (`.confirmationAction`) ; confirmation avant de perdre une saisie. Android : `ModalBottomSheet` pour choisir, plein écran pour saisir.
- Alerte : seulement pour l'irréversible ou l'inattendu, jamais pour informer ([HIG Alertes](https://developer.apple.com/design/human-interface-guidelines/alerts)). Bouton nommé par l'effet (« Publier 26 bulletins »), jamais « OK » ni « Oui ».

### 8.5 Tableau dense (paie, journal de caisse, balance)
- Lignes 36 px, 14/20, nombres à droite, première colonne et en-tête figés, défilement horizontal interne.
- Ligne de total : fond `structure`, graisse 600, libellée « Total de la page » ou « Total général ».
- Devise dans l'en-tête si elle est unique, sinon à chaque montant. Un négatif s'écrit avec « − », pas seulement en rouge.

### 8.6 Grille de saisie
- **Notes** : colonnes n° · élève · note · état. Cellule 96 × 32 (44 de haut au tactile), contour visible au repos `[WCAG]`, saisie à droite, Entrée = élève suivant, Maj+Entrée = précédent. Hors barème : contour `danger` et message sous la cellule, la saisie n'est pas effacée. « Manquante » en `texte-3`. Aucune colonne teintée : une seule cellule colorée doit se voir de loin. Barre basse collante : « 25 sur 28 · 3 manquantes · Brouillon enregistré à 08:42 » et bouton.
- **Présences** : une ligne par élève, 64 px ; nom à gauche, sélecteur segmenté à droite. Web et tablette : « Présent · Absent · Retard · Justifié ». Téléphone : « P · A · R · J », segments de 44 × 44, légende fixe sous le titre, libellé complet au lecteur d'écran. Segment choisi : fond du statut + texte du statut en 600.
- Rien n'est présélectionné : « Tout présent » est un geste explicite, réversible. Compteurs dans la barre basse, avec « Enregistrer l'appel ».
- **Aucune animation** dans ces deux écrans.

### 8.7 Tableau de bord
- Ordre : 1. « À traiter » (liste d'actions, cinq au plus, chacune ouvre l'écran concerné) ; 2. trois ou quatre chiffres clés sur une ligne, séparés par des traits verticaux, sans cadre ni icône ; 3. **un** graphique.
- Chiffre 28/34/600, libellé dessous en 13/18 `texte-2`. Chaque chiffre porte sa période et mène au détail. Pas de variation en % sans période de comparaison.
- Graphique : une série `action`, une seconde `texte-3` au plus ; titre = la conclusion chiffrée ([HIG Graphiques](https://developer.apple.com/design/human-interface-guidelines/charts)) ; mêmes valeurs en tableau accessible (`ux-design.md` § 13.1).

### 8.8 État vide
- Dans la zone du contenu, centré, 360 px max. : une phrase qui dit pourquoi, une action. Icône facultative 24 px `texte-3`, pas d'illustration. Dire l'étape suivante : [HIG Rédaction](https://developer.apple.com/design/human-interface-guidelines/writing).
- Après une recherche : répéter le texte saisi (« Aucun résultat pour « Mukedi » »), « Vérifiez l'orthographe », et « Effacer les filtres » s'il y en a. iOS 17+ : `ContentUnavailableView`.

### 8.9 Chargement
- Coque et titre immédiats. Rien avant 300 ms ; ensuite squelette **fixe**, sans balayage lumineux, aux dimensions réelles. Rechargement : garder les données affichées et signaler la mise à jour dans le contexte.
- Durée connue (génération des bulletins) : progression réelle « 12 sur 28 » ([HIG Chargement](https://developer.apple.com/design/human-interface-guidelines/loading)). Seuil de 300 ms : `[MAISON]`, évite un clignotement.

### 8.10 Erreur
- Champ : sous le champ. Bloc : à la place du bloc, avec « Réessayer ». Page : titre, cause probable, action, référence copiable.
- Ton neutre, sans « Oups », sans reproche ([HIG Rédaction](https://developer.apple.com/design/human-interface-guidelines/writing)).

### 8.11 Connexion
- Sans coque. Colonne de 360 px centrée, sur `fond`, sans carte. Logo 40 px, nom du produit, titre « Se connecter », e-mail, mot de passe (« Afficher » dans le champ), bouton pleine largeur, « Mot de passe oublié ? », ligne d'aide aux parents. Aucune image, aucun argument commercial.
- Choix d'établissement : même colonne, 440 px ; lignes de 64 px séparées par des traits (nom, ville · rôle · dernière ouverture), chevron. Pas de cartes.

### 8.12 Réglages, structure scolaire
- Réglages : groupes (§ 4) de lignes de 44 px, libellé à gauche, valeur ou contrôle à droite, aide sous le libellé. Un interrupteur agit tout de suite ; tout le reste passe par « Enregistrer ». iOS : `Form`.
- Structure (niveau › section › classe) : une seule liste indentée de 24 px par niveau, dépliable, effectif à droite. Pas d'organigramme, pas de cartes par niveau. Cours d'une classe : tableau.

### 8.13 Emploi du temps
- **Web** : semaine en grille, colonne d'heures de 56 px, lignes de séparation `separateur`. Séance : fond `structure`, trait gauche 3 px `action`, matière 13/18/600, puis enseignant · salle en 12/16. Aujourd'hui : date en `action` 600.
- **Téléphone** : un jour à la fois, liste chronologique ; heures à gauche (56), matière en gras, enseignant · salle dessous ; bande des jours en tête `[VU]` (PRONOTE, Calendrier d'Apple).
- Pas de couleur par matière : la couleur reste disponible pour l'exception. Séance annulée : texte barré + « Annulée » ; remplacement : icône + « Remplacement » en `info`.

### 8.14 Facture, encaissement, reçu
- **Montant** : devise d'origine en 28/34/600, équivalent dessous en 14/20 `texte-2` (« soit 1 710 000 CDF au taux de 2 850 du 17/10 ») `[VU]`. Jamais deux montants de même poids.
- **Encaisser** (web) : colonne de saisie (560) et groupe récapitulatif (320) à droite, collant : facture, reçu, reste dû, action « Enregistrer le paiement de 600,00 USD ». Moyen de paiement : liste simple ou menu, pas de tuiles.
- **Reçu** : titre « Reçu n° REC-… », trois blocs (élève et payeur, établissement, détails), lignes, total. « Imprimer » est l'action pleine. « Paiement enregistré » en une ligne `succes`, sans animation.
- **Facture** : statut en étiquette à côté du contexte, solde dû en chiffre clé, lignes puis paiements reçus.

### 8.15 Caisse et paie
- **Caisse** : solde actuel en chiffre clé ; journal en tableau : heure, libellé, entrée, sortie, solde. Clôture : compté, attendu, écart sur trois lignes ; écart non nul en `danger` avec motif obligatoire.
- **Paie** : titre « Paie d'octobre 2026 », contexte « 42 employés · net 18 450,00 USD · vérifiée par … ». Avancement en texte (« Calculée › Vérifiée › Approuvée › Payée »), étape en cours en 600. Anomalies avant le tableau, chacune liée à sa ligne. Une seule action pleine : l'étape suivante ; si elle est interdite, la phrase d'explication prend sa place.

### 8.16 Bulletin
- Fond `structure` pleine zone, feuille A4 blanche avec `ombre-menu` (seul document à ombre), zoom ajusté à la largeur. Colonne de 320 : contrôles (bloquants d'abord), puis « Publier 26 bulletins ». Élève précédent / suivant dans le titre et aux flèches du clavier.

### 8.17 Notifications et synchronisation
- Liste simple groupée par jour. Non lue : point `action` de 8 px et titre en 600. La cloche porte un nombre, plafonné à « 99+ ».
- Synchronisation : trois sections dans cet ordre, « Conflits », « En attente », « Synchronisé à 08:41 ». Conflit : les deux valeurs côte à côte, auteur et heure, deux boutons neutres de même poids.

### 8.18 Accueils par rôle (mobile)
- **Parent** : enfant choisi en sous-titre cliquable. Puis quatre lignes, sans cartes : dernier bulletin, absences du mois, prochain cours, solde dû. Une ligne = libellé, valeur, chevron. Un solde en retard est la seule valeur colorée.
- **Enseignant** : séance en cours en tête avec « Faire l'appel » (action pleine), puis les séances groupées « Matin » et « Après-midi », puis les notes à saisir `[VU]` (Rappels, vue « Aujourd'hui »).
- **Direction** : modèle 8.7, une colonne, chiffres en deux colonnes.

---

## 9. Mouvement

Apple ne publie **aucune durée en millisecondes** ; il demande des animations utiles, brèves, précises, interruptibles, et rares sur les gestes fréquents ([HIG Mouvement](https://developer.apple.com/design/human-interface-guidelines/motion)). Les valeurs ci-dessous sont donc `[MAISON]`, dans la plage 150–250 ms de `ux-design.md` § 9.8.

| Élément | Entrée | Sortie | Effet |
|---|---|---|---|
| Couleur au survol, à la pression | 100 ms | 100 ms | couleur seule |
| Menu, liste déroulante | 150 ms | 100 ms | opacité + échelle 0,98 → 1 depuis le déclencheur |
| Dialogue | 200 ms | 150 ms | opacité + échelle 0,98 → 1 |
| Panneau latéral, feuille basse | 250 ms | 200 ms | glissement depuis le bord |
| Toast | 200 ms | 150 ms | opacité + 8 px |

- Courbes web : entrée `cubic-bezier(0.2, 0, 0, 1)`, sortie `cubic-bezier(0.4, 0, 1, 1)`. iOS et Android : transitions natives, non redéfinies.
- **Ne bouge jamais** : saisie de notes, appel, encaissement, chiffres (pas de compteur qui défile), lignes de tableau (pas d'apparition en cascade), changement de section, squelettes, icônes au survol.
- `prefers-reduced-motion`, « Réduire les animations » : fondu de 100 ms à la place de tout déplacement ou changement d'échelle ([HIG Accessibilité](https://developer.apple.com/design/human-interface-guidelines/accessibility)).

---

## 10. Contrôle avant livraison d'un écran

1. Aucun bloc statique avec bordure ou ombre.
2. Un seul bouton plein, un seul `h1`, aucun surtitre.
3. Titre, contexte, filtres et contenu partagent le même bord gauche.
4. Clair **et** sombre capturés ; 360, 768 et 1440 px capturés.
5. Tout statut reste compréhensible en niveaux de gris.
6. Cibles ≥ 44 au tactile ; focus visible au clavier.
7. États vide, chargement et erreur présents.
8. Textes en vouvoiement, sans phrase d'ambiance.

---

## 11. Écarts avec `ux-design.md`

| Section | Avant | Maintenant | Raison |
|---|---|---|---|
| 5.1 | Établissement, année, recherche, synchro, notifications, compte dans la barre du haut | Établissement et année en tête de barre latérale | Six groupes dans une barre ; Apple conseille trois au plus |
| 5.1 | Fil d'Ariane complet | Parent seul + fil de contexte sous le titre | Le chemin répétait la barre latérale |
| 9.2 | Fond de page `#F7F8FA` et cartes blanches | Contenu blanc, structure grise | Écart de 1,06:1, invisible sans bordure ni ombre |
| 9.2 | Bordure des champs `#D8DEE4` | `#7F8B97` | 1,36:1, sous le minimum de 3:1 |
| 9.2 | Mode sombre hors MVP | Inclus | Demande du propriétaire |
| 9.2 | Doré en accent d'interface | Logo seulement | 1,8:1 sur blanc |
| 10.1 | Lignes transformées en cartes sur mobile | Lignes de liste | Plus d'élèves visibles, balayage vertical plus rapide |
| 11 | Squelettes | Squelettes fixes, après 300 ms | Pas d'animation gratuite, appareils modestes |

| 9.2 | — | Choix du thème toléré sur le web | Voir § 2.3 |
| 10.1 | Actions de ligne dans un menu | Une action visible au plus, le reste dans « … » | Le geste principal (télécharger, corriger) mérite un seul clic |

---

## 12. Sources

Human Interface Guidelines, consultées le 2026-12-24 (texte officiel lu par extraction automatique : nos formulations sont des paraphrases, à vérifier sur la page avant de les citer ; dernière révision vue : *Layout*, 9 septembre 2026) :
[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility) ·
[Alerts](https://developer.apple.com/design/human-interface-guidelines/alerts) ·
[Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons) ·
[Charts](https://developer.apple.com/design/human-interface-guidelines/charts) ·
[Color](https://developer.apple.com/design/human-interface-guidelines/color) ·
[Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode) ·
[Entering data](https://developer.apple.com/design/human-interface-guidelines/entering-data) ·
[Layout](https://developer.apple.com/design/human-interface-guidelines/layout) ·
[Lists and tables](https://developer.apple.com/design/human-interface-guidelines/lists-and-tables) ·
[Loading](https://developer.apple.com/design/human-interface-guidelines/loading) ·
[Materials](https://developer.apple.com/design/human-interface-guidelines/materials) ·
[Motion](https://developer.apple.com/design/human-interface-guidelines/motion) ·
[Segmented controls](https://developer.apple.com/design/human-interface-guidelines/segmented-controls) ·
[Sheets](https://developer.apple.com/design/human-interface-guidelines/sheets) ·
[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars) ·
[Tab bars](https://developer.apple.com/design/human-interface-guidelines/tab-bars) ·
[Text fields](https://developer.apple.com/design/human-interface-guidelines/text-fields) ·
[Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars) ·
[Typography](https://developer.apple.com/design/human-interface-guidelines/typography) ·
[Writing](https://developer.apple.com/design/human-interface-guidelines/writing).

Conférences regardées par images arrêtées : [WWDC26 292, recherche](https://developer.apple.com/videos/play/wwdc2026/292/) · [WWDC25 356, nouveau système](https://developer.apple.com/videos/play/wwdc2025/356/) · [WWDC25 359, de l'idée à l'interface](https://developer.apple.com/videos/play/wwdc2025/359/) · [WWDC22 110340, graphiques](https://developer.apple.com/videos/play/wwdc2022/110340/).

---

## 13. Ce que la recherche visuelle a changé (V1 → V1.1)

1. Le **groupe** gris sans bordure ni ombre est admis pour les réglages et les récapitulatifs (§ 4, 8.12).
2. Deux recherches, deux emplacements ; la recherche globale devient un bouton (§ 5).
3. Listes de travail groupées par état, l'action en premier ; nom de famille accentué (§ 8.1).
4. Séparateurs **ou** alternance, jamais les deux (§ 8.1).
5. Équivalent en devise secondaire sous le montant, plus petit (§ 8.14).
6. Emploi du temps sans couleur par matière, vue jour en liste sur téléphone (§ 8.13).
7. Recherche vide : le texte saisi est répété (§ 8.8).
8. Modèles ajoutés pour les écrans qui n'en avaient pas (§ 8.12 à 8.18).

Aucun token, aucune mesure de la coque n'a changé.
