# Design system web — états des composants et validation clavier / lecteur d'écran

> Story : **US-19-04.d** — Validation clavier et lecteur d'écran, documentation
> des états (sprint S1). Livré le 2026-12-18 avec les tranches `.a` à `.d` de
> **US-19-04**.
>
> Références : `docs/ux/ux-design.md` § 9.6, § 10, § 11 ;  
> `docs/ux/frontend-design-guidelines.md` § B.0, § B.8, § B.10, § B.12,
> § G.1, § G.5, § G.6 ; `docs/runbooks/dev-setup.md` § 5.

Les tokens (couleurs, typographie, rayons, élévations, points de rupture) sont
définis une seule fois dans `web/src/app/globals.css` (US-19-01) ; aucun
composant n'utilise de couleur, de taille de police ou de rayon codé en dur.

## 1. États attendus (UX § 9.6)

Chaque composant documente ses états : **normal**, **survol**, **focus**,
**actif**, **désactivé**, **chargement**, **erreur**, **vide**, **lecture
seule**. Le focus visible est garanti globalement par la règle
`:focus-visible` (anneau 3 px `focus`, décalage 2 px, `globals.css`).

## 2. Matrice des états par composant

### 2.1 Primitives — `web/src/components/ui/`

| Composant | États couverts | Comportement clavier / lecteur d'écran |
|---|---|---|
| `Button` | normal, survol, focus, actif, désactivé, chargement (désactivé + `aria-busy` + `loadingText` + indicateur animé), variantes `primary`, `secondary`, `ghost`, `destructive`, `link`, tailles `sm`/`md`/`lg`, `asChild` pour les liens | `<button type="button">` natif : `Entrée` et `Espace` activent ; `disabled` retire du parcours de tabulation ; un seul `primary` par écran ; cibles ≥ 44 px sur mobile |
| `Input`, `Textarea` | normal, survol, focus, désactivé, lecture seule (fond `neutral-50` + bordure pointillée), erreur (`aria-invalid`) | Contrôles natifs ; `id`, `aria-describedby`, `aria-invalid`, `aria-required` fournis par `FormField` ; clavier natif (dont clavier numérique pour `MoneyField`/`GradeField`) |
| `Select` | normal, survol, focus, désactivé, erreur (`aria-invalid`), ouvert/fermé | Radix Select : `role="combobox"` + `aria-expanded`, `Entrée`/`Espace` ouvre la liste, flèches déplacent, `Entrée` sélectionne, `Échap` ferme et restaure le focus ; options `role="option"` |
| `Checkbox` | coché, non coché, indéterminé (`aria-checked="mixed"`), focus, désactivé | Radix Checkbox : `role="checkbox"`, `Espace` bascule, libellé accessible obligatoire (`aria-label` ou `FormField`) |
| `RadioGroup` | sélectionné, non sélectionné, focus, désactivé | Radix RadioGroup : `role="radiogroup"`/`role="radio"`, flèches déplacent et sélectionnent (bouclage), `Espace` sélectionne |
| `Switch` | activé, désactivé, focus, disabled | Radix Switch : `role="switch"` + `aria-checked`, `Espace` bascule |
| `Table` | densité confortable (44 px) et compacte (36 px) via `data-density`, survol de ligne, ligne sélectionnée (`data-state="selected"`) | `<caption>` (masqué visuellement dans `DataTable`), `TableHead` avec `scope="col"` par défaut ; conteneur défilable horizontalement |
| `Dialog` | fermé, ouvert, taille `sm` (400 px) / `md` (560 px) / `lg` (720 px) via `--container-dialog-*`, bouton « Fermer » ou `hideCloseButton` | Radix Dialog : focus piégé, `Échap` ferme, focus restitué au déclencheur, `aria-labelledby`/`aria-describedby` via `DialogTitle`/`DialogDescription`, icône de fermeture `aria-hidden` + `aria-label="Fermer"` |
| `AlertDialog` | idem `Dialog`, sans fermeture au clic extérieur ; focus initial sur « Annuler » | Radix AlertDialog : `role="alertdialog"`, `Échap` ferme (si non bloqué), focus piégé et restitué |
| `Toaster` (Sonner) | toast neutre, succès, erreur, avertissement, information, chargement ; disparition 5 s ; fermeture manuelle | Zone `aria-live="polite"`, icônes de statut `aria-hidden` + couleur, bouton de fermeture `aria-label="Fermer la notification"`, action/annulation annoncées |

### 2.2 Patterns — `web/src/components/patterns/`

| Composant | États couverts | Comportement clavier / lecteur d'écran |
|---|---|---|
| `FormField` | normal, aide, erreur (`role="alert"` + `aria-invalid` + `aria-describedby`), obligatoire (`aria-required` + astérisque `aria-hidden`), compteur | Label persistant au-dessus lié par `htmlFor` ; l'erreur remplace l'aide et reste liée au champ ; le contrôle enfant ou une fonction reçoit les attributs ARIA |
| `FormErrorSummary` | erreurs multiples, focusable par programme (`tabIndex={-1}`), aucun rendu sans erreur | `role="alert"` en tête de formulaire : à focaliser après une soumission invalide ; chaque entrée est un lien qui ramène le focus sur le champ (`fieldId`) et défile jusqu'à lui ; messages français (UX § 12.2) |
| `StatusBadge` | tons `success`, `warning`, `danger`, `info`, `neutral` ; icône + libellé + couleur (UX-04) | L'icône est `aria-hidden`, le libellé porte le sens : jamais la couleur seule |
| `DateField` | normal, focus, erreur, désactivé, lecture seule (via `Input`/`FormField`) | Champ `type="date"` natif, valeur ISO `yyyy-mm-dd`, affichage `Africa/Kinshasa` |
| `MoneyField` | normal, focus, erreur, désactivé, lecture seule ; équivalent facultatif « Équivalent … » | `inputMode="decimal"`, séparateur `,` ou `.` accepté, chiffres tabulaires, devise toujours accolée |
| `GradeField` | normal, focus, erreur immédiate (borne 0 à `max`), désactivé, lecture seule | Validation immédiate et message « La note doit être comprise entre 0 et 20. » ; affichage `14,5 / 20` |
| `CurrencySelect` | normal, erreur, désactivé (via `Select`/`FormField`) | Liste `USD`/`CDF`, jamais de montant sans devise |
| `DataTable` | normal, tri (`aria-sort` + flèches), recherche, filtre de colonne, filtres actifs/réinitialisation, pagination, vide, sélection multiple (case d'en-tête indéterminée + compteur + actions groupées), densité, **lecture seule** (masque sélection/actions, mention « Lecture seule »), vue cartes `< md`, chargement délégué à `SkeletonTable` | `<caption>` lisible par lecteur d'écran, en-têtes `<th scope="col">` avec `aria-sort`, boutons de tri accessibles au clavier (`Entrée`/`Espace`), cases avec libellés nominatifs (« Sélectionner MUKENDI KABEYA Jean »), pagination dans `<nav aria-label="Pagination du tableau">` |
| `ConfirmDialog` | fermé, ouvert, variante `primary`/`destructive`, chargement (boutons désactivés, libellé `loadingText`, fermeture bloquée), erreur persistante dans le dialogue (`role="alert"`), saisie de confirmation exacte (`confirmationText`) qui désactive l'action tant qu'elle ne correspond pas, réinitialisée à la fermeture | `role="alertdialog"`, focus initial sur « Annuler », focus piégé, `Échap` ferme hors chargement, focus restitué ; saisie liée par `FormField` avec label explicite |
| `EmptyState` | icône discrète, titre, description, action facultative | Icône `aria-hidden`, titre et description textuels, action focusable |
| `ErrorState` | erreur réseau/serveur/403/404 (message générique), référence `request_id` copiable, bouton « Réessayer » facultatif | Conteneur `role="alert"`, référence dans `<code>`, bouton de copie au libellé explicite qui devient « Référence copiée » (`aria-live="polite"`), bouton « Réessayer » |
| `SkeletonTable` | chargement de tableau (`rows`, `columns` configurables) | `role="status"`, `aria-live="polite"`, `aria-busy="true"`, libellé masqué `sr-only` ; éléments décoratifs `aria-hidden` ; animation désactivée sous `prefers-reduced-motion` |
| `SkeletonCards` | chargement de cartes/indicateurs (`count` configurable) | Même annonce accessible que `SkeletonTable` ; grille responsive, `prefers-reduced-motion` respecté |

## 3. États transverses (UX § 11)

| État transverse | Implémentation design system | Écran appelant |
|---|---|---|
| Chargement | `SkeletonTable`, `SkeletonCards` (jamais de spinner plein écran) | Structure de l'écran dès la conception |
| Vide | `EmptyState` avec action principale | Liste ou écran sans donnée |
| Erreur réseau | `ErrorState` + bouton « Réessayer » ; les données en cache restent affichées | Bandeau/console d'écran |
| Erreur serveur | `ErrorState` avec `requestId` copiable (message générique, jamais de détail technique) | Toute mutation ou lecture échouée |
| Permission refusée (403) | `ErrorState` / écran 403 expliquant le rôle requis | Garde serveur (US-19-02/03) |
| Ressource absente (404) | `ErrorState` / 404 sans révéler l'existence inter-tenant | Garde serveur |
| Lecture seule | `DataTable readOnly`, champs `disabled`/`readOnly` expliqués, bandeau d'écran | Selon permissions / période clôturée |
| Hors ligne | Bandeau persistant + dernière mise à jour (coque, écrans mobiles) | Hors périmètre des primitives S1 |
| Session expirée | Dialogue de reconnexion, saisie préservée si possible | US-19-02/03 |
| Abonnement suspendu | Écran dédié + contacts | Back-office plateforme |
| Succès rapide | `Toaster` (5 s, fermeture manuelle) ; paiement : toast avec n° de reçu | Après mutation réussie |
| Confirmation destructive | `ConfirmDialog` (`destructive`, `confirmationText` pour l'irréversible) | Avant suppression, paiement, publication, révocation |

Règle UX § 11 : aucun écran n'est un cul-de-sac — chaque état propose une
action ou un retour.

## 4. Validation clavier et lecteur d'écran

### 4.1 Couverture automatisée (Vitest + Testing Library)

Exécutée le 2026-12-18 (`cd web && npm test`) : **81 tests, 15 fichiers, tous
verts**. Tests dédiés :

| Fichier | Ce qui est vérifié |
|---|---|
| `tests/unit/a11y-keyboard.test.tsx` | Piège de focus `Tab`/`Shift+Tab`, fermeture `Échap` et restitution du focus au déclencheur (`Dialog`) ; activation `Entrée`/`Espace` (`Button`) ; bascule `Espace` (`Checkbox`, `Switch`) ; déplacement et sélection aux flèches (`RadioGroup`) ; ouverture/sélection/fermeture au clavier (`Select`) ; tri au clavier et sélection `Espace` (`DataTable`) ; `<caption>`, `scope="col"` et résumé accessible |
| `tests/unit/dialog.test.tsx` | `role="dialog"`, nom et description accessibles, fermeture par « Fermer » et `Échap`, masquage du bouton de fermeture |
| `tests/unit/confirm-dialog.test.tsx` | `role="alertdialog"`, focus initial sur « Annuler », `Échap` bloqué pendant le chargement, erreur `role="alert"`, saisie exacte |
| `tests/unit/form-field.test.tsx`, `form-error-summary.test.tsx` | Label lié, `aria-describedby`, `aria-invalid`, `aria-required`, erreur `role="alert"`, résumé focusable et liens vers les champs |
| `tests/unit/data-table.test.tsx` | `aria-sort`, libellés de sélection, état indéterminé, lecture seule, vues |
| `tests/unit/toaster.test.tsx` | Message annoncé dans une zone `aria-live="polite"`, fermeture manuelle avec libellé français |
| `tests/unit/states.test.tsx` | `role="status"` + `aria-busy` des squelettes, `role="alert"` et référence copiable de `ErrorState`, libellés des actions |

### 4.2 Protocole de vérification manuelle (à rejouer sur chaque écran)

**Clavier uniquement** (masquer la souris) :

1. `Tab`/`Shift+Tab` : ordre logique, aucun élément interactif sauté, focus
   toujours visible (anneau 3 px, décalage 2 px).
2. `Entrée`/`Espace` : activent boutons, cases, interrupteurs ; les boutons de
   chargement sont ignorés (aucune double soumission).
3. `Échap` : ferme `Dialog` et `ConfirmDialog` (sauf chargement en cours) et
   restitue le focus au déclencheur ; `AlertDialog` ne se ferme pas au clic
   extérieur.
4. Flèches : `Select`, `RadioGroup`, `DataTable` (navigation des contrôles).
5. `Tab` dans un dialogue ouvert : le focus ne sort jamais du panneau.

**Lecteur d'écran** (NVDA sous Windows, VoiceOver sous macOS, TalkBack pour les
vues mobiles) :

1. `Dialog` / `ConfirmDialog` : nom (titre), description, rôle annoncés à
   l'ouverture ; focus déplacé dans le dialogue ; restitution du focus à la
   fermeture.
2. `FormField` / `FormErrorSummary` : label lu avec le contrôle, aide ou erreur
   annoncée (`aria-describedby`), résumé d'erreurs annoncé (`role="alert"`)
   après soumission invalide, lien du résumé menant au champ.
3. `DataTable` : caption lue, en-têtes `scope`, état de tri `aria-sort`
   annoncé, case d'en-tête indéterminée, compteur de sélection (`role="status"`).
4. `Toaster` : message annoncé poliment, fermeture accessible.
5. `StatusBadge` : le statut est compris sans la couleur (icône + libellé).
6. `Skeleton*` : « Chargement… » annoncé, contenu décoratif ignoré.

### 4.3 Limites connues à ce stade

- La vérification automatisée couvre les rôles ARIA, les libellés, le piège et
  la restitution du focus, et les interactions clavier dans jsdom. Elle ne
  remplace pas un passage réel sur NVDA/VoiceOver : ce passage sera rejoué sur
  les **écrans métier intégrés** lors de **US-19-05** (accessibilité et
  responsive de base) et à chaque revue d'écran (DoD UI § G.5).
- Les contrastes sont définis par les tokens validés (`ux-design.md` § 9) ; un
  audit automatisé axe-core sur les pages clés est prévu en CI (US-19-05,
  EN-01-02).
