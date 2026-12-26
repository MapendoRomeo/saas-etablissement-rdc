# Design system web — états des composants et validation clavier / lecteur d'écran

> Story : **US-19-04.d** — Validation clavier et lecteur d'écran, documentation
> des états (sprint S1). Livré le 2026-12-18 avec les tranches `.a` à `.d` de
> **US-19-04**.
>
> **Révision du 25 décembre 2026**, après la refonte : chaque ligne vient du code
> du composant (commit `d0bbf0a`). Aucun test ni navigateur n'a été lancé pour
> cette révision. Le même jour, les jetons, l'option active et le contour sur
> l'encre ont été repris, avec leurs tests (§ 4.1).
>
> Références : `docs/ux/direction-artistique.md`, qui prévaut pour l'apparence ;
> `docs/ux/ux-design.md` § 9.6, § 10, § 11 ;
> `docs/ux/frontend-design-guidelines.md` § B.0, § B.8, § B.10, § B.12,
> § G.1, § G.5, § G.6 ; `docs/runbooks/dev-setup.md` § 5.

## Jetons : une seule source

Couleurs, tailles de texte, rayons, ombres et points de rupture s'écrivent une
seule fois, dans `web/src/app/globals.css` (US-19-01).

**La règle.** Un composant n'écrit aucune de ces valeurs. Sont refusés, partout
dans `web/src` : une couleur chiffrée ou nommée (`bg-[white]` comme
`color: "red"`), `bg-white`, `text-black` et la palette de Tailwind
(`bg-red-500`) ; une taille de texte, un interligne ou une approche entre crochets
(`text-[11px]`) ou en attribut (`fontSize`) ; un espacement hors de l'échelle de
4 px (`p-[13px]`) ; un rayon ou une ombre qui n'est pas un jeton
(`rounded-[7px]`, `rounded-2xl`, `shadow-[…]`, `shadow-lg`).

**Le contrôle.** `web/tests/unit/jetons.test.ts` relit les sources en CI et
donne le fichier et la ligne de chaque écart. La feuille de style ferme aussi les
échelles livrées par Tailwind (`--color-*: initial`, puis `text`, `radius` et
`shadow`) : `bg-red-500` ou `text-sm` ne produisent plus rien.

**Quatre exceptions**, nommées dans le test avec leur raison : la couleur de
l'onglet (`app/layout.tsx`, comparée à `sarcelle`), l'icône de l'onglet
(`app/icon.svg`), les chiffres tracés dans les dessins de la connexion et des
erreurs (`features/auth/dessins.tsx`, dans l'unité du dessin), la taille d'un
montant calculée d'après sa longueur (`features/finance/montants.tsx`).

**Il manque une valeur ?** Ajouter un jeton nommé d'après son rôle, jamais d'après
sa valeur ; une couleur a aussi sa version sombre ; une taille de texte s'ajoute à
la liste de `web/src/lib/utils.ts`, sinon `cn` la prend pour une couleur. Le test
signale chacun de ces oublis.

Jetons ajoutés le 25 décembre 2026, en plus de ceux de `direction-artistique.md`
(§ 3 à 5) :

| Jeton | Valeur | Rôle |
|---|---|---|
| `bg-papier` | blanc, en clair comme en sombre | Ce qui s'imprime : PDF, logo, signature, code QR. En sombre aussi, c'est du papier |
| `bg-pouce` | blanc, en clair comme en sombre | Pastille d'un interrupteur, posée sur `bouton` ou `bordure-champ` |
| `text-etiquette` | 11 px | Initiales d'une pastille de 28 px, nombre de la cloche. Jamais une phrase |
| `text-chiffre` | 22 px à `text-display`, selon la largeur du bloc | Chiffre d'une tuile (`GrandChiffre`) |
| `text-solde`, `text-encaisse`, `text-taux` | 28 à 60 px, 44 à 84 px, 48 à 88 px | Le plus grand chiffre d'un écran : reste à payer d'une famille, montant reçu au guichet, taux de change |
| `text-filigrane` | 48 à 128 px | Mot en travers d'un bulletin |
| `text-unite`, `text-unite-ligne`, `text-unite-saisie` | 0,5, 0,6 et 0,42 fois le chiffre | Unité d'un grand chiffre, d'un montant dans une ligne, du montant reçu |
| `rounded-case` | 4 px | Case d'un registre, siège d'une classe |
| `--rayon-notification` | 26 px | Notification brève : une ligne donne une capsule |
| `shadow-halo` | 4 px de `selection` | Champ où l'on écrit |
| `trait-actif` | trait plein de 3 px, `action` | Option active d'un menu ou d'une liste (§ 1) |

## 1. États attendus (UX § 9.6)

Chaque composant documente les états qui ont un sens pour lui : **normal**,
**survol**, **focus**, **actif**, **désactivé**, **chargement**, **erreur**,
**vide**, **lecture seule**. « Non prévu » : l'état serait attendu, mais le code
ne le traite pas.

Ces règles valent partout et ne sont pas répétées dans les tableaux :

| État | Rendu commun |
|---|---|
| Focus | Contour plein de 3 px `action`, décalé de 2 px (`:focus-visible`, `globals.css`) |
| Focus d'un champ | Contour de 2 px et halo de 4 px `selection` ; en erreur, contour `danger` (`champ-classes.ts`) |
| Focus sur l'encre (onglet ouvert, jour choisi, filtre choisi et sa croix, prochaine étape, boutons d'une notification) | Le même contour, en `sur-encre` : `action` n'y donnerait que 2,1 pour 1 |
| Option active d'un menu, d'une liste ou d'une recherche, au clavier comme à la souris | Trait plein de 3 px à gauche (`trait-actif`), en `action`, ou en `danger` sur une entrée destructive ; et fond `survol` (`selection` dans la recherche globale, `danger-fond` pour détruire). Contraste du trait : 6,2 au moins en clair et 6,8 en sombre, 5,4 et 6,7 en `danger` (minimum 3). Le fond seul ne donne que 1,1 |
| Désactivé | Bouton, case, interrupteur : opacité de 50 %. Champ : fond `structure`, contour `separateur` |
| Lecture seule | Champ : fond `structure`, contour pointillé, texte `texte-2` |
| Erreur | `aria-invalid` et contour `danger` ; message en `role="alert"` |
| Taille au doigt | 44 px sous 768 px ou avec un pointeur grossier ; 48 px pour un champ. Exceptions au § 4.3 |
| Mouvement réduit | Animations et transitions coupées. Une icône de chargement ne tourne plus ; son libellé reste |

## 2. Matrice des états par composant

Cinq composants ne servent à aucun écran au 25 décembre 2026 : `DataTable` et
`Table`, `CurrencySelect`, `GradeField` et `ChampNote`. Ils restent décrits tant
que leur code existe.

### 2.1 Primitives — `web/src/components/ui/`

Les parties d'une primitive (`DialogTitle`, `SelectItem`, `SheetContent`…) sont
décrites dans sa ligne.

| Composant | États couverts | Clavier et lecteur d'écran |
|---|---|---|
| `Button` (`button.tsx`) | Normal, survol, actif (échelle 0,97), désactivé, chargement (`loading` : désactivé, icône animée, `loadingText`, « Enregistrement… » par défaut). Variantes `primary`, `secondary`, `ghost`, `danger` (texte, dans la page), `destructive` (plein, dans une confirmation), `link`. Tailles `sm` 32 px, `md` 40 px, `lg` 44 px, `icone` 40 px. Réussite (coche) : non prévu. Avec `asChild`, `disabled` et `loading` sont ignorés | `<button type="button">` natif : `Entrée` et `Espace`. `aria-busy` pendant le chargement. Désactivé, il sort de la tabulation. `icone` demande un `aria-label`. Un seul `primary` par écran |
| `Input`, `Textarea` (`input.tsx`, `textarea.tsx`) | Normal, survol (contour `texte-2`), focus, vide (invite en `texte-3`), désactivé, lecture seule, erreur. Hauteur de 44 px, 48 px au doigt ; `Textarea`, 96 px au moins. Chargement : non prévu | Contrôles natifs. `FormField` fournit `id`, `aria-describedby`, `aria-invalid` et `aria-required`. En lecture seule, le champ reste atteignable et lu |
| `champ-classes.ts` | Sans état : contour et hauteur communs aux champs | — |
| `Select` (`select.tsx`) | Fermé, ouvert (chevron retourné), survol, focus, sans choix (invite en `texte-3`), désactivé, erreur. Option active (`survol` et trait plein), choisie (`selection` et coche), désactivée (`texte-3`). Chargement, liste vide et lecture seule : non prévu | Radix Select : `role="combobox"`, `aria-expanded`, `listbox`, `option`. Fermé : `Entrée`, `Espace`, `↑` ou `↓` ouvre ; une lettre change le choix. Ouvert : `↑` `↓` `Début` `Fin` ou une lettre déplace, `Entrée` ou `Espace` choisit, `Échap` ferme, `Tab` est bloquée. Le focus revient au champ |
| `Checkbox` (`checkbox.tsx`) | Cochée, non cochée, indéterminée, survol (contour `action`), désactivée, erreur ; 22 px. Lecture seule : non prévu | Radix Checkbox : `role="checkbox"`, `aria-checked` (`mixed` si indéterminée). `Espace` bascule ; `Entrée` est sans effet. Libellé obligatoire : `aria-label` ou `<label>` |
| `RadioGroup` (`radio-group.tsx`) | Choisi, non choisi, survol (contour `action`), désactivé ; 22 px. Erreur : contour `danger` si `aria-invalid` est posé sur l'option ; posé sur le groupe, il n'a pas de style. Lecture seule : non prévu | Radix RadioGroup : `radiogroup` et `radio`, un seul arrêt de tabulation. Les flèches passent à l'option voisine et la choisissent, en boucle. `Espace` choisit ; `Entrée` est sans effet |
| `Switch` (`switch.tsx`) | Activé (`bouton`), éteint (`bordure-champ`), désactivé ; pastille `pouce` ; 48 × 28 px. Survol : non prévu. Erreur : `aria-invalid` est transmis, le style est non prévu | Radix Switch : `role="switch"`, `aria-checked`. `Espace` et `Entrée` basculent |
| `Table` et ses parties (`table.tsx`) | Ligne survolée (`structure`), choisie (`data-state="selected"`, `selection`) ; lignes de 52 px, 40 px en `compact`. Vide et chargement : non prévu. Ne sert qu'à `DataTable`, donc à aucun écran | Éléments natifs, `<caption>`. `TableHead` pose `scope="col"`. Défilement horizontal dans le conteneur |
| `Dialog` (`dialog.tsx`) | Fermé, ouvert. Tailles `sm` 400 px, `md` 560 px, `lg` 720 px ; sous 768 px, posé en bas de l'écran. `hideCloseButton` retire la croix. Le chargement est porté par le bouton d'action | Radix Dialog : `role="dialog"`, titre et description reliés, reste de la page masqué. `Tab` ne sort pas ; `Échap`, la croix « Fermer » ou le voile ferment. Focus initial : premier champ modifiable, sinon premier bouton. À la fermeture, `useRetourFocus` rend le focus à l'élément qui a ouvert, au bouton du menu pour une entrée de menu, à `#contenu` si l'élément a disparu |
| `AlertDialog` (`alert-dialog.tsx`) | Fermé, ouvert ; 560 px. Base de `ConfirmDialog` | Radix AlertDialog : `role="alertdialog"`. Focus initial sur `AlertDialogCancel`. `Échap` ferme, pas un clic sur le voile. Retour du focus comme `Dialog` |
| `Sheet` (`sheet.tsx`) | Fermée, ouverte ; à droite, ou à gauche (`cote`), 560 px. Sous 768 px, elle monte du bas et se ferme en tirant sa poignée de plus de 96 px. Actions fixes en bas (`pied`) | Comme `Dialog`. Sans champ, le focus va au cadre de la feuille. La poignée est `aria-hidden` ; `Échap` et la croix « Fermer » la remplacent |
| `DropdownMenu` (`dropdown-menu.tsx`) | Fermé, ouvert. Entrée active (`survol` et trait plein), choisie (`selection` et coche), destructive (`danger`, trait compris), désactivée (`texte-3`) ; 40 px, 44 px au doigt. Chargement et vide sont écrits par l'appelant | Radix DropdownMenu : bouton `aria-haspopup="menu"`, `aria-expanded` ; `menu`, `menuitem`, `menuitemradio`. `Entrée`, `Espace` ou `↓` ouvre. `↑` `↓` (sans boucle), `Début`, `Fin` ou une lettre déplace ; `Entrée` ou `Espace` choisit ; `Échap` ferme ; `Tab` est bloquée. Le focus revient au bouton |
| `Toaster` (`sonner.tsx`) | Neutre, succès, erreur, avertissement, information, chargement (reste affiché, sans croix) ; action ou annulation facultatives. Capsule `encre`, en bas au centre, 4 s ; le délai s'arrête au survol | Zone `aria-live="polite"`. Les signes sont `aria-hidden` : le message doit dire le résultat. `Alt + T` mène aux notifications, `Échap` les replie. `Tab` s'arrête sur la capsule (contour `action` autour), puis sur le bouton « Fermer la notification » |

### 2.2 Patterns — `web/src/components/patterns/`

| Composant | États couverts | Clavier et lecteur d'écran |
|---|---|---|
| `EntetePage`, `CorpsPage`, `SectionPage`, `ListeDefinitions` (`page.tsx`) | Normal. `EntetePage` : précision, contexte et actions facultatifs ; quand le titre sort de l'écran, la barre d'outils le rappelle. `ListeDefinitions` : une valeur absente s'écrit « Non renseigné ». Le chargement est porté par `EtatLecture` | Un `<h1>` ; la précision est un paragraphe voisin, hors du titre. `SectionPage` : `<section aria-labelledby>` et `<h2>`. `ListeDefinitions` : `<dl>`. Points médians `aria-hidden` |
| `Initiales` (`initiales.tsx`) | Normal : 28, 36 ou 64 px ; la couleur suit le nom | `aria-hidden` : le nom est toujours écrit à côté |
| `aplats.ts` | Sans état : couleurs des matières, des rubriques et des personnes | — |
| `GrandChiffre` (`grand-chiffre.tsx`) | Normal ; la taille suit la largeur du bloc | Nombre et unité lus d'un trait (`sr-only`) ; le dessin est `aria-hidden` |
| `ChiffresCles` (`chiffres-cles.tsx`) | Normal ; avec `href`, survol (monte de 2 px, la flèche tourne) et actif. Chargement : `SkeletonCards` | `<dl>`. Un seul lien par tuile, nommé par le libellé, couvre toute la surface. Flèche `aria-hidden` |
| `Tuile` (`tuile.tsx`) | Comme `ChiffresCles` ; valeur, détail et contenu facultatifs | `<h3>` ; un seul lien, nommé par le titre. Icône et flèche `aria-hidden` |
| `Avancement`, `Anneau`, `Registre` (`avancement.tsx`) | Fait (plein), reste (hachuré), rien, complet. Total nul : tout est hachuré, `Registre` n'a aucune case. Au-delà de 60, `Registre` devient une barre | `role="img"`, nommé par `libelle`, obligatoire. Hors tabulation |
| `Tableau` (`tableau.tsx`) | Ligne normale, survolée (`survol`, si elle a un lien), total (`structure`) ; colonne non triée, croissante, décroissante. Lignes de 52 px, 40 px en `dense` ; fonds alternés dès huit colonnes. Sous 768 px, une liste. Vide, chargement et erreur sont portés par `TableauListe` ou `EtatLecture`. Sélection de lignes, et tri sous 768 px : non prévu | `<caption>` masqué, `<th scope="col">`, `aria-sort`. Tri par un bouton : `Entrée` ou `Espace`. Un seul lien par ligne, dans la première colonne, puis les actions. Sous 768 px, `<ul aria-label>` : chaque détail est précédé du nom de sa colonne (`sr-only`) |
| `TableauListe`, `useListe` (`liste.tsx`) | Chargement (`SkeletonTable`, huit lignes), relecture (« mise à jour… »), données, vide (message de l'écran), aucun résultat (« Effacer les filtres »), erreur (`ErrorState`, sans « Réessayer » sur un 403). Relecture échouée : les données restent, une ligne dit l'heure de lecture et propose « Réessayer » | Nombre de lignes en `role="status"`. Retirer un filtre rend le focus au filtre. `<nav aria-label="Pagination">` : « Précédent » et « Suivant », désactivés aux deux bouts. Recherche, filtres, tri et page sont dans l'URL |
| `ChampRechercheListe` (`liste.tsx`) | États d'`Input`, en capsule sans contour ; 40 px. La recherche en cours est dite par `TableauListe` | `type="search"`, nommé par son invite. La recherche part 300 ms après la dernière frappe |
| `MenuFiltre` (`liste.tsx`) | Au repos (`survol`), survolé (`selection`), choisi (fond `encre`, « Statut : actif », croix) | `Select`, nommé par le libellé du filtre. La croix est un second arrêt : « Retirer le filtre Statut » |
| `ListeGroupee`, `LigneListe` (`liste-groupee.tsx`) | Ligne normale ; avec un lien, survol (`structure`) et actif (`survol`). Le vide est écrit par l'écran | `<section aria-labelledby>`, `<h2>` qui peut être masqué, `<ul>`. Le lien couvre la ligne ; les commandes viennent après lui |
| `DataTable` (`data-table.tsx`) | **Plus employé par aucun écran** : seuls ses tests l'importent. `Tableau` et `TableauListe` le remplacent, sans la sélection. Tri, recherche, filtres, pagination, vide, sélection multiple (compteur, actions groupées), densité (52 ou 40 px), lecture seule (mention, ni sélection ni actions), cartes sous 768 px avec `renderMobileCard`. Chargement : non prévu | `<caption>`, `<th scope="col">`, `aria-sort`, tri par un bouton. Cases nommées (« Sélectionner MUKENDI KABEYA Jean »), case d'en-tête `mixed`, compteur en `role="status"`, `<nav aria-label="Pagination du tableau">` |
| `tri-local.ts` | Sans état visible : `useTriLocal` trie une liste déjà entière, pour `Tableau` | — |
| `MenuActions` (`menu-actions.tsx`) | Absent sans action permise. Bouton « … » en texte, ou à fond neutre (`contour`). Entrée normale, désactivée, destructive (en dernier, après un séparateur) | Comme `DropdownMenu`. `libelle` nomme le bouton : « Actions pour KABEYA Ruth » |
| `FormField` (`form-field.tsx`) | Normal, aide, erreur (remplace l'aide, avec une icône), facultatif (« (facultatif) »), compteur, groupe. Obligatoire : aucune marque visible | `<label for>` au-dessus ; pour un groupe, un `<span>`, car le groupe porte son nom. `aria-describedby` relie l'aide ou l'erreur ; `aria-invalid`, `aria-required`. Le compteur est lu avec le champ |
| `FormErrorSummary` (`form-error-summary.tsx`) | Absent sans erreur ; un lien par erreur, `danger` au survol | `role="alert"`, `tabIndex={-1}`. Un lien place le focus sur son champ et le centre ; dans un groupe radio, sur le choix fait ou le premier |
| `DateField` (`date-field.tsx`) | États d'`Input` | `<input type="date">` : clavier et calendrier du navigateur. Valeur ISO `aaaa-mm-jj` |
| `MoneyField` (`money-field.tsx`) | États d'`Input` ; devise à droite, « Équivalent : … » facultatif | `inputMode="decimal"`. La devise est lue avec le champ ; l'équivalent est un texte voisin |
| `GradeField` (`grade-field.tsx`) | États d'`Input` ; erreur dès la frappe hors de 0 à `max`. Employé par `ChampNote` seul, donc par aucun écran | `inputMode="decimal"`. Message relié au champ si un `id` est donné. Lien entre « / 20 » et le champ : non prévu |
| `CurrencySelect` (`currency-select.tsx`) | États de `Select` ; deux options, `USD` et `CDF`. Employé par aucun écran | Comme `Select` ; nommé par `FormField` |
| `ChoixSegmente` (`choix-segmente.tsx`) | Sans choix, choisi (pastille `fond` qui glisse ; fond d'état, sans mouvement, si les segments ont un `ton`), survol, désactivé (tient lieu de lecture seule), erreur (anneau `danger`) ; 32 px, 40 px au doigt | `role="radiogroup"` nommé, boutons radio natifs : un arrêt de tabulation, les flèches changent le choix, `Espace` choisit. Le libellé entier est lu, même si l'écran montre « P » |
| `BandeJours` (`bande-jours.tsx`) | Choisi (`encre`), survol, focus (contour intérieur, clair sur un jour choisi), désactivé (opacité de 45 %), marqué (point sous le jour) | Boutons radio natifs, comme `ChoixSegmente`. Le jour est lu en entier. Annonce du point : non prévu (`aria-hidden`) |
| `PastilleGlissante` (`pastille-glissante.tsx`) | Masquée sans choix, posée, en mouvement (240 ms) | Décorative : `aria-hidden`. L'état est porté par la commande |
| `Onglets` (`onglets.tsx`) | Ouvert (`encre`), fermé, survol, focus (contour intérieur, clair sur l'onglet ouvert). L'onglet ouvert est dans l'URL ; lui seul est monté. Désactivé : non prévu | Radix Tabs : `tablist` nommé, `tab`, `aria-selected`, `tabpanel`. `←` et `→` ouvrent aussitôt l'onglet voisin, en boucle ; `Début` et `Fin`. `Tab` mène au panneau |
| `SelecteurRecherche` (`selecteur-recherche.tsx`) | Sans choix, choisi (croix), ouvert, option active (`survol` et trait plein) ou choisie (`selection`), désactivé, erreur du champ. Recherche en cours (« Recherche… »), aucun résultat, liste coupée à 300, échec de l'API (son message, sans bouton « Réessayer »). Lecture seule : non prévu | `role="combobox"`, `aria-expanded`, `aria-activedescendant`, `listbox` ; le focus reste dans le champ. `↓` ou `↑` ouvre, puis parcourt en boucle ; `Entrée` choisit sans envoyer le formulaire ; `Échap` ferme la liste, pas la fenêtre ; `Tab` la ferme. Messages en `role="status"`. Croix « Effacer le choix », qui rend le focus au champ |
| `ConfirmDialog` (`confirm-dialog.tsx`) | Fermé, ouvert ; action `primary` ou `destructive`. Appel en cours : boutons désactivés, `loadingLabel`, fermeture bloquée. Erreur : affichée dans la fenêtre, qui reste ouverte. Saisie exacte (`confirmationText`) : l'action reste désactivée tant qu'elle diffère ; vidée à la réouverture | Comme `AlertDialog` : focus initial sur « Annuler », `Échap` ferme hors appel. Erreur en `role="alert"`. Saisie nommée par `FormField` |
| `BarreActions`, `useAvertissementSortie` (`barre-actions.tsx`) | Avec avancement (« 25 sur 28 »), ou réduite à ses boutons ; collée en bas. L'avertissement couvre la fermeture de l'onglet ; pour un changement d'écran dans l'application : non prévu | Avancement en `role="status"`, annoncé à chaque changement |
| `Alerte`, `AlerteErreur` (`alerte.tsx`) | Tons `info`, `succes`, `attention`, `danger` ; action facultative. Reste affichée, sans croix. `AlerteErreur` ajoute les précisions et la référence | `role="alert"` pour `danger`, `role="status"` sinon. Icône `aria-hidden` |
| `ReferenceSupport` (`alerte.tsx`) | À copier, « Copiée ». Copie refusée par le navigateur : non prévu, rien ne change | Bouton « Copier ». Annonce de « Copiée » hors d'une alerte : non prévu, pas d'`aria-live` |
| `StatusBadge`, `Statut` (`status-badge.tsx`) | Tons `success`, `warning`, `danger`, `info`, `neutral`. `StatusBadge` : étiquette à fond, 28 px. `Statut` : icône et mot ; mot seul pour un état normal | Icône `aria-hidden` ; le mot porte le sens, jamais la couleur seule |
| `EmptyState` (`empty-state.tsx`) | Titre ; icône sur fond hachuré, description et action facultatives | Icône `aria-hidden`. Texte simple, sans rôle d'annonce |
| `ErrorState` (`error-state.tsx`) | Avec ou sans référence, avec ou sans « Réessayer » ; « Référence copiée ». Reste affiché. Copie refusée : non prévu | `role="alert"`. Bouton de copie en `aria-live="polite"`. Icône `aria-hidden` |
| `EtatLecture` (`etat-lecture.tsx`) | Chargement (`SkeletonTable` par défaut), erreur (`ErrorState`, sans « Réessayer » sur 403 et 404), vide, données. « Réessayer » ramène le squelette. Relecture échouée (`RelectureEchouee`) : les données restent, une ligne dit leur heure et propose « Réessayer » | Ceux du composant affiché ; la ligne est en `role="status"` |
| `SkeletonTable`, `SkeletonCards` (`skeleton-table.tsx`, `skeleton-cards.tsx`) | Chargement seulement. Invisibles 300 ms, puis fixes. Lignes de 52 px qui s'estompent ; tuiles à la grille de `ChiffresCles` | `role="status"`, `aria-live="polite"`, `aria-busy="true"` ; libellé `sr-only`, dessin `aria-hidden` |
| `ApercuDocument`, `BoutonImprimer` (`apercu-document.tsx`) | Chargement (boutons désactivés, « Ouverture du document… »), prêt, erreur (`ErrorState`, « Réessayer »). « Imprimer » est absent sous 768 px. `BoutonImprimer` disparaît du papier | Chargement en `role="status"`, `aria-busy`. `<iframe>` nommé par `titre`. « Télécharger » est un lien |
| `Televersement` (`televersement.tsx`) | Normal, fichier glissé au-dessus (`selection`, contour `action`), désactivé (opacité de 60 %), refus avant l'envoi (motif), envoi (part réelle), analyse, prêt, refusé après analyse. Erreur du champ (`aria-invalid`) : non prévu | Un bouton ouvre le choix du fichier ; l'`<input type="file">` est hors tabulation. Formats et taille en `aria-describedby`. `role="alert"` pour un refus avant l'envoi, `progressbar` pour l'envoi, `role="status"` pour l'analyse. « Prêt » et le refus après analyse sont annoncés |

### 2.3 Formulaire — `web/src/components/formulaire/`

| Composant | États couverts | Clavier et lecteur d'écran |
|---|---|---|
| `Formulaire`, `useFormulaire` (`formulaire.tsx`) | Normal, envoi, refusé par la saisie (résumé « 2 champs sont à corriger. »), refusé par l'API (`AlerteErreur` et messages sous les champs ; référence pour une panne). La saisie est gardée après un échec | `noValidate`. `Entrée` dans un champ envoie. Un champ se vérifie quand on le quitte, puis à la frappe s'il est en erreur. Après un refus, le focus va au résumé en tête |
| `Champ` (`champs.tsx`) | Normal, aide, erreur, facultatif, désactivé (`desactive`), compteur, groupe. Lecture seule : non prévu, pour tous les champs de ce fichier | Transmet au contrôle les attributs de `FormField`, le nom, la valeur et la sortie du champ |
| `ChampTexte`, `ChampZoneTexte`, `ChampDate`, `ChampMontant`, `ChampNote` (`champs.tsx`) | Ceux de `Champ` et du contrôle. `ChampNote` : employé par aucun écran | Ceux d'`Input`, `Textarea`, `DateField`, `MoneyField`, `GradeField` |
| `ChampChoix` (`champs.tsx`) | Ceux de `Champ` et de `Select` ; option désactivée, option qui efface le choix (`optionVide`) | Comme `Select` ; se vérifie à la fermeture de la liste |
| `ChampRecherche` (`champs.tsx`) | Ceux de `Champ` et de `SelecteurRecherche` ; élément prérempli (`initial`) | Comme `SelecteurRecherche` |
| `ChampSegmente` (`champs.tsx`) | Ceux de `Champ` et de `ChoixSegmente` | Comme `ChoixSegmente` ; se vérifie quand le focus quitte le groupe |
| `ChampCase`, `ChampInterrupteur` (`champs.tsx`) | Coché, non coché, aide, erreur (message), désactivé. Obligatoire (`aria-required`) : non prévu | Comme `Checkbox` et `Switch`. `<label for>` à droite ; aide ou erreur reliée |
| `RangeeChamps` (`champs.tsx`) | Sans état : deux colonnes dès 1024 px | La tabulation suit l'ordre du document |
| `ActionsFormulaire` (`champs.tsx`) | Normal, envoi (« Enregistrement… », « Annuler » désactivé), désactivé. Réussite : non prévu ; une notification ou l'écran suivant la dit | `<button type="submit">`. L'action précède « Annuler » à la tabulation, même dans une fenêtre où elle s'affiche à droite |
| `schemas.ts`, `erreurs-serveur.ts`, `index.ts` | Sans état : règles de saisie, répartition des erreurs de l'API, exports | — |

### 2.4 Coque — `web/src/components/shell/`

| Composant | États couverts | Clavier et lecteur d'écran |
|---|---|---|
| `Coque`, `Structure` (`coque.tsx`) | Chargement de la session (`SqueletteCoque`), écran affiché, écran refusé (`AccesRefuse`) ; barre latérale visible ou masquée, choix gardé sur l'appareil | Premier arrêt : « Aller au contenu », visible au focus, vers `<main id="contenu">` |
| `FournisseurEntete` (`entete-contexte.tsx`) | Sans rendu : passe le titre et le parent de la page à la barre d'outils | — |
| `BarreOutils` (`barre-outils.tsx`) | Avec ou sans lien parent ; titre rappelé quand il sort de l'écran. Porte la recherche, la cloche (`features/notifications/cloche.tsx`) et le compte | « Ouvrir la navigation », « Masquer la barre latérale » (`aria-expanded`). Le titre rappelé est `aria-hidden` |
| `ContenuBarreLaterale` (`barre-laterale.tsx`) | Entrée normale, survolée, page courante (fond `selection-nav`) ; section repliée ou ouverte | `<nav aria-label="Navigation principale">`, `aria-current="page"`. Section : bouton `aria-expanded`, `aria-controls` |
| `SheetNavigation` (`navigation-mobile.tsx`) | Panneau sous 1024 px : fermé, ouvert ; se ferme en changeant d'écran. Survol de la croix : non prévu | Fenêtre nommée « Navigation ». `Tab` ne sort pas ; `Échap` ou « Fermer la navigation » |
| `SelecteurContexte` (`selecteur-contexte.tsx`) | Année choisie, « Aucune année scolaire », actif (échelle 0,985). Survol : non prévu | Comme `DropdownMenu`. Bouton nommé par l'école et l'année ; années en `menuitemradio`, avec leur statut |
| `RechercheGlobale` (`recherche-globale.tsx`) | Fermée, ouverte, résultats par groupe, résultat actif (`selection` et trait plein), aucun résultat. Recherche en cours, recherche incomplète (sources en échec nommées, « Réessayer »). Absente pour une famille | `Ctrl K` ou `⌘ K` ouvre et ferme. `combobox` et `listbox` : `↑` `↓` en boucle, `Entrée` ouvre, `Échap` ferme. Décompte en `role="status"`. Le champ n'a pas de contour de focus |
| `MenuCompte` (`menu-compte.tsx`) | Fermé, ouvert ; apparence choisie ; déconnexion en cours (« Déconnexion… », entrée désactivée) | Comme `DropdownMenu`. « Compte de … ». Choisir une apparence laisse le menu ouvert |
| `Bandeaux` (`bandeaux.tsx`) | Aucun, hors connexion (avec l'heure), année clôturée ; un seul à la fois, sans croix | `role="status"`, icône `aria-hidden` |
| `DialogueSessionExpiree` (`session-expiree.tsx`) | Ouvert ou non ; la page reste derrière. Vérification en cours : non prévu | Fenêtre bloquante : ni `Échap`, ni voile, ni croix. Deux issues : « Nouvel onglet », « Se reconnecter » |
| `SqueletteCoque` (`squelette-coque.tsx`) | Chargement seulement, fixe | `role="status"`, `aria-busy="true"`, « Ouverture de votre espace… » |
| `EtatPage` (`etat-page.tsx`) | Titre, cause, au moins une issue | `<h1>` ; actions en boutons ou en liens |
| `AccesRefuse` (`acces-refuse.tsx`) | Refus selon le rôle, ou module hors abonnement | Comme `EtatPage` ; lien « Retour à l'accueil » |
| `ErreurSession` (`erreur-session.tsx`) | Établissement inaccessible (403), ou panne avec « Réessayer » ; référence si l'API en donne une | Comme `EtatPage` |

## 3. États transverses (UX § 11)

| État transverse | Implémentation | Où |
|---|---|---|
| Chargement | `SqueletteCoque`, `SkeletonTable`, `SkeletonCards` ; jamais d'indicateur plein écran | `EtatLecture` et `TableauListe` les affichent |
| Vide | `EmptyState`, avec une action quand il y en a une | `EtatLecture`, `TableauListe` |
| Erreur réseau ou serveur en lecture | `ErrorState` : message, référence copiable, « Réessayer ». Si une relecture échoue, les données restent, avec leur heure et « Réessayer » | `EtatLecture`, `TableauListe` |
| Erreur serveur en écriture | `AlerteErreur` en tête du formulaire ; `ConfirmDialog` reste ouvert avec l'erreur | Formulaires, confirmations |
| Permission refusée (403) | `AccesRefuse`, selon le rôle ou l'abonnement | Coque |
| Ressource absente (404) | `ErrorState` sans « Réessayer » ; `web/src/app/not-found.tsx` pour une adresse inconnue | Lecture, route |
| Erreur de rendu (500) | `EtatErreur` (`features/auth`) : référence, « Réessayer », retour à l'accueil | Pages `error.tsx` |
| Lecture seule | `Bandeaux` annonce l'année clôturée ; les écrans retirent ou désactivent leurs actions (`useAnnee`) | Coque et écrans |
| Hors ligne | `Bandeaux` : « Hors connexion depuis 14:05 » | Coque |
| Session expirée | `DialogueSessionExpiree` ; la saisie reste derrière | Coque |
| Abonnement suspendu | `ErreurSession` : message de l'API et « Changer d'établissement ». Coordonnées de contact : non prévu | Coque |
| Succès rapide | `Toaster`, 4 s. Un encaissement a son propre écran, avec le reçu (`features/cash/guichet.tsx`) | Après une écriture réussie |
| Confirmation destructive | `ConfirmDialog` (`destructive`, et `confirmationText` pour l'irréversible) | Avant suppression, paiement, publication, révocation |

Règle UX § 11 : aucun écran n'est un cul-de-sac — chaque état propose une
action ou un retour.

## 4. Validation clavier et lecteur d'écran

### 4.1 Couverture automatisée

Dernière exécution consignée ici : 18 décembre 2026, 81 tests, 15 fichiers, tous
verts. Depuis, la suite est passée à 111 fichiers de tests unitaires
(`cd web && npm test`) et à dix fichiers de parcours dans un vrai navigateur
(`web/tests/e2e/`). La CI les lance sur chaque demande de fusion vers `main` ;
le dernier bilan est dans `docs/planning/etat-avancement.md`.

| Fichier | Ce qui est vérifié |
|---|---|
| `tests/unit/a11y-keyboard.test.tsx` | Piège de focus `Tab` / `Maj + Tab`, fermeture par `Échap` et retour du focus (`Dialog`) ; `Entrée` et `Espace` (`Button`) ; `Espace` (`Checkbox`, `Switch`) ; flèches (`RadioGroup`) ; ouverture et choix au clavier (`Select`) ; tri et sélection (`DataTable`) |
| `tests/unit/jetons.test.ts` | Aucune couleur, taille de texte, espacement, rayon ou ombre écrits hors de `globals.css` ; mêmes jetons pour le sombre choisi et celui de l'appareil ; contrastes calculés en clair et en sombre : textes (4,5), contours et commandes (3), option active (3) ; contour de focus clair sur l'encre |
| `tests/unit/option-active.test.tsx` | Trait plein sur l'option active, au clavier et à la souris : menu d'actions, menu du compte, liste déroulante, choix avec recherche, recherche globale |
| `tests/unit/retour-focus.test.tsx` | Focus rendu au bouton qui a ouvert `Dialog`, `Sheet` ou `ConfirmDialog`, au bouton du menu, ou au contenu si le bouton a disparu |
| `tests/unit/composants-socle.test.tsx` | `SelecteurRecherche`, `ChampRechercheListe`, `Onglets`, `MenuActions`, `Tableau`, `Televersement`, `Statut` |
| `tests/unit/etats-lecture.test.tsx` | Relecture échouée, focus rendu au filtre, recherche en cours, en panne ou sans résultat, devise lue avec le montant, refus écrit une seule fois |
| `tests/unit/formulaire.test.tsx` | Focus au résumé après un refus, erreur retirée à la frappe, un seul envoi, refus de l'API sous son champ, référence sur une panne |
| `tests/unit/form-field.test.tsx`, `form-error-summary.test.tsx` | Label lié, `aria-describedby`, `aria-invalid`, `aria-required` sans astérisque, « (facultatif) », résumé et liens vers les champs |
| `tests/unit/coque.test.tsx` | Section active, année en lecture seule, session expirée, accès refusé, recherche `Ctrl K`, apparence, hors connexion, navigation au téléphone |
| `tests/unit/dialog.test.tsx` | `role="dialog"`, nom et description, fermeture par « Fermer » et `Échap`, bouton de fermeture masqué |
| `tests/unit/confirm-dialog.test.tsx` | Focus initial sur « Annuler », fermeture bloquée pendant l'appel, erreur dans la fenêtre, saisie exacte |
| `tests/unit/button.test.tsx`, `fields.test.tsx`, `toggles.test.tsx`, `currency-select.test.tsx`, `status-badge.test.tsx` | États des boutons, des champs, des bascules, de la devise et des statuts |
| `tests/unit/data-table.test.tsx` | `aria-sort`, libellés de sélection, état indéterminé, lecture seule, vues |
| `tests/unit/toaster.test.tsx` | Zone `aria-live="polite"`, fermeture au libellé français, contour de focus de la capsule et de ses boutons |
| `tests/unit/states.test.tsx` | `EmptyState`, `ErrorState` et sa référence, `role="status"` des squelettes |
| `tests/e2e/06-accessibilite.spec.ts` | Audit axe, WCAG 2.1 A et AA, sur la connexion et les écrans de quatre comptes ; contrastes en clair et en sombre |
| `tests/e2e/07-telephone.spec.ts` | Aucun débordement à 360, 412 et 640 px, soit un zoom de 200 % sur 1 280 px |

### 4.2 Protocole de vérification manuelle (à rejouer sur chaque écran)

**Clavier uniquement** (masquer la souris) :

1. `Tab` / `Maj + Tab` : ordre logique, aucun élément sauté, focus toujours
   visible (§ 1).
2. `Entrée` et `Espace` activent boutons et interrupteurs ; `Espace` seul, les
   cases et les boutons radio. Un bouton en chargement ne répond pas.
3. `Échap` ferme `Dialog`, `Sheet`, `ConfirmDialog` (sauf pendant l'appel), les
   menus, les listes et la recherche ; le focus revient à l'élément qui a ouvert.
   `DialogueSessionExpiree` ne se ferme pas.
4. Flèches : `Select`, `RadioGroup`, `ChoixSegmente`, `BandeJours`, `Onglets`,
   menus, `SelecteurRecherche`, recherche globale.
5. `Tab` dans une fenêtre ouverte : le focus n'en sort jamais.
6. « Aller au contenu » au premier `Tab` ; `Ctrl K` depuis n'importe quel écran,
   sauf pour une famille.

**Lecteur d'écran** (NVDA sous Windows, VoiceOver sous macOS, TalkBack pour les
vues mobiles) :

1. `Dialog`, `Sheet`, `ConfirmDialog` : nom, description et rôle annoncés à
   l'ouverture ; focus dans la fenêtre, puis rendu à la fermeture.
2. `Formulaire` : label lu avec le contrôle, aide ou erreur annoncée, résumé
   annoncé après un envoi refusé, lien du résumé menant au champ.
3. `Tableau` : légende, en-têtes et tri (`aria-sort`) ; sous 768 px, la liste et
   le nom de chaque colonne. `TableauListe` : nombre de lignes après un filtre.
4. `Toaster` : message annoncé poliment, fermeture accessible.
5. `StatusBadge`, `Statut` : l'état est compris sans la couleur.
6. `SkeletonTable`, `SkeletonCards`, `SqueletteCoque` : chargement annoncé,
   dessin ignoré.
7. `Onglets`, menus, sections de la barre latérale : état ouvert, choisi ou
   replié annoncé.

### 4.3 Limites connues à ce stade

- **Lecteur d'écran.** Aucun passage réel sur NVDA, VoiceOver ou TalkBack n'est
  consigné. Les tests vérifient les rôles, les libellés et le clavier dans
  jsdom ; ils ne le remplacent pas. Ce passage relève de **US-19-05**.
- **Contraste du focus.** Il est calculé sur les jetons
  (`tests/unit/jetons.test.ts`), pas mesuré à l'écran : l'audit axe ne le regarde
  pas.
- **Focus non replacé.** « Retirer le filtre », « Effacer », « Effacer le choix »
  et « Réessayer » disparaissent une fois activés ; le code ne place pas le focus
  ailleurs.
- **Cibles sous 44 px au doigt** : segments de `ChoixSegmente` (40 px de haut),
  croix de `SelecteurRecherche` (36 px de large). À partir de 1024 px, la barre
  latérale (36 px) et la barre d'outils (40 px) gardent leur taille de souris,
  même sur un écran tactile.
- **Sélection multiple** : seul `DataTable` la propose, et aucun écran ne
  l'emploie.
- Les contrastes du texte sont ceux des tokens (`direction-artistique.md` § 3).
