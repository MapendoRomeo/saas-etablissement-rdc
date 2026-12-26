# Guide de conception et de développement frontend — Web (Next.js)

| Élément | Valeur |
|---|---|
| Statut | Référence de développement (Phase 12 — sprint S1) |
| Version | 1.0 |
| Date | 2026-12-17 |
| Portée | Application web Next.js : identité visuelle, design system, architecture du code, responsive, UX, inventaire des pages, qualité |
| Hors portée | Applications natives Android/iOS (voir `ux-design.md` § 14 et `architecture.md` § 12.2–12.3), contenu du bulletin `RDC-REF-V1` (`report-card-design-proposal.md`), choix de fonctionnalités |
| Documents sources | [`ux-design.md`](ux-design.md) (validé Phase 11), [`architecture.md`](../architecture/architecture.md) § 12.1 et § 16, [`prd.md`](../requirements/prd.md) (NFR), [`stories/01-foundation.md`](../planning/stories/01-foundation.md) (US-19-01…05) |

> **Révision du 25 décembre 2026.** L'apparence a été refaite. Pour les couleurs,
> la typographie, les hauteurs, les rayons, le mouvement et les états,
> [`direction-artistique.md`](direction-artistique.md) et
> [`design-system-states.md`](design-system-states.md) font foi ; les valeurs
> visuelles des § B.1, B.2, B.3 et B.10 ci-dessous décrivent la première version :
> leurs noms (`bg-brand-700`, `text-neutral-700`, `shadow-elevation-1`…) n'existent
> plus dans `globals.css`.

> **Règle de dérivation.** Ce guide **ne définit aucune fonctionnalité nouvelle**.
> Il traduit en décisions techniques directement exploitables ce qui est déjà
> validé dans l'UX (tokens § 9, composants § 9.6, patterns § 10, états § 11,
> microcopie § 12, accessibilité § 13), l'architecture (§ 12.1) et les User
> Stories P0. En cas de divergence, `ux-design.md` et `architecture.md`
> prévalent ; toute évolution passe par le contrôle de changement `RP-10`.
> Les éléments marqués **« proposition »** sont des choix d'implémentation
> réversibles (noms de fichiers, routes, outils) qui ne modifient ni le
> périmètre ni les décisions d'architecture actées.

---

## Sommaire

- [A. Direction artistique et identité visuelle](#a-direction-artistique-et-identité-visuelle)
- [B. Design System](#b-design-system)
- [C. Architecture et organisation du frontend](#c-architecture-et-organisation-du-frontend)
- [D. Responsive Design](#d-responsive-design)
- [E. Expérience utilisateur](#e-expérience-utilisateur)
- [F. Pages et interfaces](#f-pages-et-interfaces)
- [G. Qualité et bonnes pratiques](#g-qualité-et-bonnes-pratiques)

---

## A. Direction artistique et identité visuelle

### A.1 Principes directeurs

L'identité est **sobre, fiable et lisible** (`ux-design.md` § 9.1) : fond clair,
teal profond, accents dorés discrets, beaucoup d'espace, tableaux nets.
Le produit doit inspirer la rigueur d'un document officiel tout en restant
chaleureux pour les parents.

Références de bonnes pratiques (sans reprise d'identité) :

| Référence | Pratique retenue | Ce que l'on ne reprend pas |
|---|---|---|
| Linear | Hiérarchie typographique nette, densité maîtrisée, raccourcis clavier, états vides soignés | Noir profond dominant, animations marquées |
| Stripe | Rigueur des tableaux financiers, chiffres tabulaires, clarté des états et des messages | Dégradés colorés, illustrations marketing |
| Vercel | Simplicité monochrome, bordures fines, focus clavier évident | Esthétique noir/blanc minimaliste |
| Notion | Espacement généreux, blocs lisibles, actions secondaires discrètes | Souplesse documentaire, icônes fantaisie |

Interdits visuels : dégradés lumineux, illustrations envahissantes, surcharge
décorative, plus d'une couleur d'accent par écran, composants d'apparences
hétérogènes, mise en page non adaptée au mobile, mode sombre (hors MVP — UXQ-02).

### A.2 Palette de couleurs

Source unique : `ux-design.md` § 9.2. **Aucune couleur codée en dur dans un
composant** (US-19-01) : les composants consomment les tokens sémantiques
(§ B.1).

| Token | Hex | Usage | Contraste vérifié |
|---|---|---|---|
| `color.brand.700` | `#0F5C6E` | Actions primaires, liens, en-têtes, section active | 7,56:1 sur blanc ; 15,36:1 si texte blanc sur `neutral.950` |
| `color.brand.600` | `#146E83` | Survol, accents | 5,85:1 sur blanc |
| `color.brand.50` | `#E6F2F4` | Fonds sélectionnés, badges neutres, survol de ligne | Texte `neutral.950` : 14,28:1 |
| `color.accent.500` | `#F2B705` | Accent, éléments d'attention — **jamais texte sur blanc (1,82:1)** ; utilisable avec texte `neutral.950` (8,98:1) ou en fond de surbrillance | — |
| `color.neutral.950` | `#16212B` | Texte principal, titres | 16,32:1 sur blanc ; 15,36:1 sur `neutral.50` |
| `color.neutral.700` | `#3D4A55` | Texte secondaire, libellés, corps de tableau | 9,09:1 sur blanc ; 8,56:1 sur `neutral.50` |
| `color.neutral.500` | `#6B7785` | Texte désactivé, métadonnées — **uniquement sur `surface` blanc (4,56:1)** ; sur `neutral.50` utiliser `neutral.700` (4,29:1 insuffisant) | 4,56:1 sur blanc |
| `color.neutral.200` | `#D8DEE4` | Bordures, séparateurs de champs | Composants ≥ 3:1 non requis pour bordures décoratives ; ne jamais porter une information seule |
| `color.neutral.100` | `#EEF1F4` | Fonds d'en-tête de tableau, séparateurs, fonds désactivés | — |
| `color.neutral.50` | `#F7F8FA` | Fond de page | — |
| `color.surface` | `#FFFFFF` | Cartes, formulaires, tableaux | — |
| `color.success.600` | `#1E7A4B` | Présent, validé, payé | 5,33:1 sur blanc |
| `color.warning.600` | `#A15C00` | Retard, avertissement, en attente | 5,19:1 sur blanc |
| `color.danger.600` | `#B42318` | Absent, erreur, action destructive | 6,57:1 sur blanc |
| `color.info.600` | `#175CD3` | Information, justifié, lien secondaire | 5,99:1 sur blanc |
| `color.focus` | `#0F5C6E` | Anneau de focus : 3 px, offset 2 px | ≥ 3:1 sur tous les fonds clairs |

**Tons de fond associés aux statuts** (proposition d'implémentation dérivée des
tokens ci-dessus, contraste texte ≥ 4,5:1) : `success.600` sur teinte
`#E7F3EC`, `warning.600` sur `#FBF1E3`, `danger.600` sur `#FBEAE8`,
`info.600` sur `#E8EFFC`, `brand.700` sur `brand.50`. Ces teintes sont
déclarées comme tokens (`--color-success-bg`, etc.) et jamais utilisées pour du
texte.

Règles :

- Contrastes texte/fond **≥ 4,5:1** ; composants et focus **≥ 3:1** (`ux-design.md` § 9.2).
- Les statuts combinent **icône + libellé + couleur** (UX-04) — jamais la couleur seule.
- Graphiques : palette distinguable en niveaux de gris, motifs, légende, valeurs
  lisibles et tableau de données équivalent.
- Le bulletin imprimé reste noir et blanc (`RDC-REF-V1`).

### A.3 Typographie

Pile système (`ux-design.md` § 9.3) pour la performance et le rendu natif :

```css
--font-sans: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Arial, sans-serif;
--font-mono: ui-monospace, "Cascadia Mono", "SFMono-Regular", Consolas, monospace;
```

| Token | Taille / interligne | Graisse | Usage |
|---|---|---|---|
| `text.caption` | 12 px / 16 px | 400 | Métadonnées, aides, compteurs |
| `text.small` | 14 px / 20 px | 400 / 500 | Tableaux denses, libellés secondaires |
| `text.body` | 16 px / 24 px | 400 | Corps, formulaires |
| `text.body-lg` | 18 px / 28 px | 400 | Intro, écrans mobiles |
| `text.title` | 20 px / 28 px | 600 | Titres de section, titre de carte |
| `text.heading` | 24 px / 32 px | 600 | Titres de page (un seul `h1` par page) |
| `text.display` | 32 px / 40 px | 600 | Chiffres clés, accueil, KPI |
| `text.mono` | 14 px / 20 px | 400 | Matricules, références, codes, `request_id` |

Règles :

- **Chiffres tabulaires** (`font-variant-numeric: tabular-nums`) pour montants,
  notes, effectifs et toutes les colonnes numériques.
- Aucun texte essentiel en dessous de 12 px.
- Hiérarchie : `h1` (`text.heading`) → `h2` (`text.title`) → `h3` (`text.body`
  semi-gras). En-tête de page : titre + fil d'Ariane, jamais deux `h1`.
- Typographie française : espace insécable avant `:` ; `!` ; `?`, dans les
  montants et unités (`1 200,00 USD`), guillemets « … », majuscule accentuée
  (É, À).
- Le PDF de bulletin conserve ses polices propres (`RDC-REF-V1`, Arial/Times 8–9 pt) —
  hors périmètre de cette pile.

### A.4 Espacements, rayons et profondeur

| Token | Valeur | Usage | Utilitaire Tailwind |
|---|---|---|---|
| `space.1` | 4 px | Séparateurs internes, icône/texte serré | `p-1`, `gap-1` |
| `space.2` | 8 px | Icône/texte, badges | `p-2`, `gap-2` |
| `space.3` | 12 px | Champs, cellules | `p-3`, `gap-3` |
| `space.4` | 16 px | Padding standard, marge mobile | `p-4`, `gap-4` |
| `space.6` | 24 px | Cartes, sections, gouttière de grille | `p-6`, `gap-6` |
| `space.8` | 32 px | Blocs majeurs | `p-8`, `gap-8` |
| `space.12` | 48 px | Espacement de page | `p-12` |

| Token | Valeur | Usage |
|---|---|---|
| `radius.sm` | 6 px | Champs, badges, cases |
| `radius.md` | 8 px | Boutons, cartes |
| `radius.lg` | 12 px | Modales, panneaux, popovers |
| `elevation.1` | `0 1px 2px rgb(22 33 43 / .06), 0 1px 3px rgb(22 33 43 / .10)` | Cartes au survol |
| `elevation.2` | `0 4px 6px -1px rgb(22 33 43 / .08), 0 10px 15px -3px rgb(22 33 43 / .12)` | Menus, modales, popovers |

La grille d'espacement Tailwind par défaut (4 px par unité) correspond exactement
aux tokens : ne pas introduire de valeurs intermédiaires arbitraires.

### A.5 Grille et points de rupture

- Web : contenu max **1440 px**, zone de lecture **1200 px**, grille **12 colonnes**,
  gouttière **24 px**, marges latérales 24 px (ordinateur) / 16 px (mobile).
- Points de rupture : **360, 768, 1024, 1280, 1440 px** (`ux-design.md` § 9.5).
- Densité : confortable par défaut (hauteur de ligne de tableau 44 px) ; option
  **compacte** (36 px) activable pour les tableaux d'administration (UXQ-07).
- Cibles tactiles **≥ 44 × 44 px** sur toute surface tactile (y compris le web
  sous 768 px).

### A.6 Iconographie, illustrations, imagerie

- Icônes linéaires simples, **20 px** en ligne de texte / **24 px** en bouton ou
  navigation, trait 1,5–2 px (bibliothèque **Lucide**, intégrée à shadcn/ui).
- Jamais d'icône seule pour une action critique ou ambiguë : libellé visible ou
  infobulle accessible (`aria-label` + `title`).
- Icônes de statut toujours accompagnées du libellé (UX-04).
- Illustrations d'états vides **discrètes**, sans personnages stéréotypés, en
  teintes neutres + `brand.50`.
- Photos d'élèves : optionnelles, recadrées, avec consentement et accès
  restreint ; jamais de photo dans un tableau de liste par défaut.
- Logo de l'école : affiché dans la barre de contexte ; identité de marque
  provisoire en attendant UXQ-01.

### A.7 Mouvement

- Transitions **150–250 ms**, courbe `ease-out` (`--ease-out: cubic-bezier(0.2, 0, 0, 1)`).
- **Aucune animation pendant la saisie de notes ou de présences** (UX § 9.8).
- Respect de `prefers-reduced-motion: reduce` (suppression des translations et
  fondus non essentiels).
- Pas d'animation de progression factice pour PDF/exports : afficher un état
  réel (en file, en cours, terminé, échec).

---

## B. Design System

### B.0 Principes d'implémentation

- **shadcn/ui + Tailwind CSS** (architecture § 12.1). Les primitives shadcn/ui
  sont copiées dans `src/components/ui/` puis personnalisées **via les tokens**
  uniquement.
- Chaque composant documente ses états : normal, survol, focus, actif,
  désactivé, chargement, erreur, vide, lecture seule (`ux-design.md` § 9.6,
  US-19-04).
- Un composant n'a aucun code couleur en dur, aucune taille de police en dur,
  aucun rayon en dur : uniquement des classes issues des tokens.
- Les composants métier composés vivent dans `src/components/patterns/` (§ C.3) ;
  les écrans assemblent, ils ne réinventent pas.
- Un seul composant par responsabilité : avant d'en créer un, vérifier
  l'inventaire § B.14.

### B.1 Tokens en code (dès US-19-01)

Fichier `web/src/app/globals.css` — **contenu de référence** (Tailwind CSS v4) :

```css
@import "tailwindcss";

/* ------------------------------------------------------------------ */
/* Tokens du design system — docs/ux/ux-design.md § 9                 */
/* Source unique : aucun composant ne code une couleur en dur.        */
/* ------------------------------------------------------------------ */
@theme {
  /* Couleurs de marque */
  --color-brand-700: #0F5C6E;
  --color-brand-600: #146E83;
  --color-brand-50: #E6F2F4;
  --color-accent-500: #F2B705;

  /* Neutres */
  --color-neutral-950: #16212B;
  --color-neutral-700: #3D4A55;
  --color-neutral-500: #6B7785;
  --color-neutral-200: #D8DEE4;
  --color-neutral-100: #EEF1F4;
  --color-neutral-50: #F7F8FA;
  --color-surface: #FFFFFF;

  /* Statuts (texte) + fonds associés */
  --color-success-600: #1E7A4B;
  --color-success-bg: #E7F3EC;
  --color-warning-600: #A15C00;
  --color-warning-bg: #FBF1E3;
  --color-danger-600: #B42318;
  --color-danger-bg: #FBEAE8;
  --color-info-600: #175CD3;
  --color-info-bg: #E8EFFC;
  --color-focus: #0F5C6E;

  /* Typographie */
  --font-sans: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Arial, sans-serif;
  --font-mono: ui-monospace, "Cascadia Mono", "SFMono-Regular", Consolas, monospace;
  --text-caption: 12px;
  --text-caption--line-height: 16px;
  --text-small: 14px;
  --text-small--line-height: 20px;
  --text-body: 16px;
  --text-body--line-height: 24px;
  --text-body-lg: 18px;
  --text-body-lg--line-height: 28px;
  --text-title: 20px;
  --text-title--line-height: 28px;
  --text-heading: 24px;
  --text-heading--line-height: 32px;
  --text-display: 32px;
  --text-display--line-height: 40px;
  --text-mono: 14px;
  --text-mono--line-height: 20px;

  /* Rayons */
  --radius-sm: 6px;
  --radius-md: 8px;
  --radius-lg: 12px;

  /* Élévations */
  --shadow-elevation-1: 0 1px 2px rgb(22 33 43 / 0.06), 0 1px 3px rgb(22 33 43 / 0.10);
  --shadow-elevation-2: 0 4px 6px -1px rgb(22 33 43 / 0.08), 0 10px 15px -3px rgb(22 33 43 / 0.12);

  /* Points de rupture (§ 9.5) — noms explicites */
  --breakpoint-sm: 360px;
  --breakpoint-md: 768px;
  --breakpoint-lg: 1024px;
  --breakpoint-xl: 1280px;
  --breakpoint-2xl: 1440px;

  /* Mouvement */
  --ease-out: cubic-bezier(0.2, 0, 0, 1);
  --default-transition-duration: 200ms;
}

/* ------------------------------------------------------------------ */
/* Correspondance shadcn/ui → tokens (variables attendues par shadcn) */
/* ------------------------------------------------------------------ */
:root {
  --background: var(--color-neutral-50);
  --foreground: var(--color-neutral-950);
  --card: var(--color-surface);
  --card-foreground: var(--color-neutral-950);
  --popover: var(--color-surface);
  --popover-foreground: var(--color-neutral-950);
  --primary: var(--color-brand-700);
  --primary-foreground: #FFFFFF;
  --secondary: var(--color-brand-50);
  --secondary-foreground: var(--color-neutral-950);
  --muted: var(--color-neutral-100);
  --muted-foreground: var(--color-neutral-700);
  --accent: var(--color-neutral-100);
  --accent-foreground: var(--color-neutral-950);
  --destructive: var(--color-danger-600);
  --destructive-foreground: #FFFFFF;
  --border: var(--color-neutral-200);
  --input: var(--color-neutral-200);
  --ring: var(--color-focus);
  --radius: var(--radius-md);
  --sidebar: var(--color-surface);
  --sidebar-foreground: var(--color-neutral-950);
  --sidebar-primary: var(--color-brand-700);
  --sidebar-primary-foreground: #FFFFFF;
  --sidebar-accent: var(--color-brand-50);
  --sidebar-accent-foreground: var(--color-neutral-950);
  --sidebar-border: var(--color-neutral-200);
}

@layer base {
  html {
    font-family: var(--font-sans);
    color: var(--color-neutral-950);
    background: var(--color-neutral-50);
  }

  /* Focus visible unique et homogène sur toute l'application */
  :focus-visible {
    outline: 3px solid var(--color-focus);
    outline-offset: 2px;
  }

  /* Chiffres tabulaires pour toutes les données numériques */
  .tabular {
    font-variant-numeric: tabular-nums;
  }

  @media (prefers-reduced-motion: reduce) {
    *, *::before, *::after {
      animation-duration: 0s !important;
      transition-duration: 0s !important;
      scroll-behavior: auto !important;
    }
  }
}
```

Après application : `bg-brand-700`, `text-neutral-700`, `border-neutral-200`,
`text-heading`, `text-small`, `rounded-md`, `shadow-elevation-1`, `md:`,
`lg:`, `xl:`… sont disponibles et pointent tous vers les tokens.

### B.2 Boutons

| Variante | Usage | Fond / texte | Bordure |
|---|---|---|---|
| `primary` | Action principale unique de l'écran (UX-01) | `brand.700` / blanc ; survol `brand.600` | aucune |
| `secondary` | Actions secondaires courantes | `surface` / `neutral.950` | `neutral.200` |
| `ghost` | Actions tertiaires, barres d'outils, fermetures | transparent / `brand.700` | aucune |
| `destructive` | Actions destructives uniquement (après confirmation) | `danger.600` / blanc | aucune |
| `link` | Lien intégré dans un texte | transparent / `brand.700` souligné au survol | aucune |

| Taille | Hauteur | Typo | Usage |
|---|---|---|---|
| `sm` | 32 px | `text-small` 500 | Barres d'outils, tableaux denses |
| `md` | 40 px | `text-small` 600 | Défaut |
| `lg` | 48 px | `text-body` 600 | Écrans mobiles, actions en bas d'écran |

États : survol, actif, focus visible (anneau 3 px offset 2 px), désactivé
(opacité 50 %, curseur `not-allowed`), **chargement** (libellé passe à
« Enregistrement… » + icône `Loader2` animée, bouton désactivé — jamais de double
soumission, UX-10/UX-14).

```tsx
// src/components/ui/button.tsx (variantes cva — extrait)
const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 rounded-md font-semibold transition-colors " +
    "focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus " +
    "disabled:pointer-events-none disabled:opacity-50",
  {
    variants: {
      variant: {
        primary: "bg-brand-700 text-white hover:bg-brand-600",
        secondary: "bg-surface text-neutral-950 border border-neutral-200 hover:bg-neutral-50",
        ghost: "text-brand-700 hover:bg-brand-50",
        destructive: "bg-danger-600 text-white hover:bg-danger-600/90",
        link: "text-brand-700 underline-offset-4 hover:underline",
      },
      size: { sm: "h-8 px-3 text-small", md: "h-10 px-4 text-small", lg: "h-12 px-5 text-body" },
    },
    defaultVariants: { variant: "primary", size: "md" },
  },
);
```

Règles : un seul bouton `primary` par écran ou par zone d'action ; les actions
de ligne passent par un menu (§ B.9), jamais uniquement au survol ; sur mobile,
la hauteur minimale effective est 44 px (utiliser `size="lg"` ou une classe
`min-h-11`).

### B.3 Champs de formulaire

Structure obligatoire (`ux-design.md` § 9.6, § 10.2) : **label au-dessus**
(persistant, jamais en placeholder seul), aide facultative, message d'erreur
sous le champ lié par `aria-describedby`, compteur si longueur limitée,
indicateur « obligatoire » cohérent (astérisque + mention en tête de formulaire).

États : normal, survol, focus (bordure `brand.700` + anneau), désactivé
(`neutral.100`), lecture seule (fond `neutral.50`, bordure pointillée légère,
raison expliquée), erreur (bordure `danger.600` + icône + message), chargement
(squelette pour un champ asynchrone).

```tsx
// src/components/patterns/form-field.tsx (structure de référence)
export function FormField({ label, help, error, required, id, children }: FormFieldProps) {
  const describedBy = [error ? `${id}-error` : null, help ? `${id}-help` : null]
    .filter(Boolean).join(" ") || undefined;
  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={id} className="text-small font-medium text-neutral-700">
        {label}
        {required && <span aria-hidden="true" className="text-danger-600"> *</span>}
      </label>
      {children /* champ recevant id, aria-invalid, aria-describedby={describedBy} */}
      {help && !error && <p id={`${id}-help`} className="text-caption text-neutral-500">{help}</p>}
      {error && (
        <p id={`${id}-error`} role="alert" className="text-caption text-danger-600">
          {error /* message UX § 12.2 : « Indiquez le nom de l'élève. » */}
        </p>
      )}
    </div>
  );
}
```

Types de champs : texte, zone de texte, mot de passe (bouton « Afficher » avec
`aria-pressed`), sélecteur, combobox avec recherche, date, montant, note,
téléphone (saisie tolérante), téléversement (§ B.13).

### B.4 Sélecteurs, dates, montants et notes

- **Sélecteur** (`Select` Radix) pour listes courtes ; **Combobox** avec
  recherche pour listes longues (élèves, classes, matières, tuteurs). Recherche
  locale avec debounce ; affichage « Aucun résultat » explicite.
- **Date** : affichage `dd/MM/yyyy` (`17/10/2026`) et date longue
  `17 octobre 2026` ; saisie au clavier `JJ/MM/AAAA` + calendrier ; heure
  `08:42` ; fuseau d'affichage `Africa/Kinshasa`. Validation : « La date de fin
  doit être postérieure à la date de début. »
- **Montant** : saisie au clavier numérique, séparateur décimal local accepté
  (`,` et `.`), **devise explicite** accolée (USD ou CDF), aperçu de
  l'équivalent si la devise diffère de la devise de référence ; jamais de montant
  sans devise (UX-05, § 10.6).
- **Note** : accepte `,` et `.`, validation immédiate contre le maximum
  (« La note doit être comprise entre 0 et 20. »), affichage français `14,5 / 20`,
  jamais de valeur hors bornes.

```ts
// src/lib/format.ts — formats officiels ux-design.md § 12.3
const TZ = "Africa/Kinshasa";
export const formatDate = (d: Date | string) =>
  new Intl.DateTimeFormat("fr-FR", { timeZone: TZ, day: "2-digit", month: "2-digit", year: "numeric" }).format(new Date(d));
export const formatLongDate = (d: Date | string) =>
  new Intl.DateTimeFormat("fr-FR", { timeZone: TZ, day: "numeric", month: "long", year: "numeric" }).format(new Date(d));
export const formatTime = (d: Date | string) =>
  new Intl.DateTimeFormat("fr-FR", { timeZone: TZ, hour: "2-digit", minute: "2-digit" }).format(new Date(d));
export const formatAmount = (value: string | number, currency: "USD" | "CDF") =>
  `${new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(Number(value))} ${currency}`;
export const formatPercent = (value: number) =>
  `${new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(value)} %`;
export const formatGrade = (value: number, max = 20) =>
  `${new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 2 }).format(value)} / ${max}`;
```

Les montants issus de l'API sont des chaînes décimales (jamais des flottants) :
les afficher via `formatAmount` après parsing décimal ; ne jamais faire
d'arithmétique monétaire côté client (le serveur fait foi).

### B.5 Badges de statut

Composant `StatusBadge` : **icône + libellé + couleur** (UX-04), rayon `radius.sm`,
typo `text-caption` 500, hauteur 24 px. Jamais un badge qui repose sur la seule
couleur.

```tsx
type Tone = "success" | "warning" | "danger" | "info" | "neutral";
const toneClasses: Record<Tone, string> = {
  success: "bg-success-bg text-success-600",
  warning: "bg-warning-bg text-warning-600",
  danger: "bg-danger-bg text-danger-600",
  info: "bg-info-bg text-info-600",
  neutral: "bg-neutral-100 text-neutral-700",
};
```

Correspondances de référence (les statuts font foi dans les modules et le
contrat OpenAPI) :

| Domaine | Statut affiché | Ton | Icône |
|---|---|---|---|
| Présence | Présent / Justifié | success / info | `check` / `file-check` |
| Présence | Retard / En attente | warning | `clock` |
| Présence | Absent | danger | `x` |
| Finance | Payé | success | `circle-check` |
| Finance | Partiellement payé | warning | `circle-half` |
| Finance | En retard / Impayé | danger | `alert-triangle` |
| Documents | Brouillon | neutral | `pencil` |
| Documents | Publié / Verrouillé | info / neutral | `send` / `lock` |
| Synchronisation | En attente / Conflit / Synchronisé | warning / danger / success | `refresh-cw` / `alert-triangle` / `check` |

### B.6 Tableaux

Composant unique `DataTable` (TanStack Table) structuré ainsi :

```text
┌ En-tête de page : titre · actions de page (export, création) ──────────────┐
│ Barre d'outils : [Rechercher…] [Filtres ▾] [Densité] [Colonnes ▾]  Sélection: 3 │
├─────────────────────────────────────────────────────────────────────────────┤
│ ☐ │ Colonne triable ⇅ │ …  │ Statut        │ Actions ⋮                     │
│ ☐ │ …                 │ …  │ ● Badge       │ ⋮                             │
├─────────────────────────────────────────────────────────────────────────────┤
│ 28 élèves · 25 affichés        [Précédent] Page 1 sur 2 [Suivant]           │
└─────────────────────────────────────────────────────────────────────────────┘
```

Règles (`ux-design.md` § 10.1, US-19-04) :

- **Tri par colonne** (`aria-sort`), **filtres persistants pendant la session**
  et réinitialisables, **pagination serveur**, **sélection multiple** avec
  compteur et actions groupées.
- **Actions de ligne** dans un menu `⋮` toujours visible (pas uniquement au survol),
  avec libellé accessible.
- En-tête de tableau : fond `neutral.100`, texte `text-small` 500, `scope="col"`.
- Ligne : hauteur 44 px (confortable) ou 36 px (compacte) ; séparateur
  `neutral.200` ; survol `brand.50` ; sélection `brand.50` + case cochée.
- Cellules numériques alignées à droite et en chiffres tabulaires.
- **Totaux** : libellés « totaux de la page » s'ils ne couvrent pas tout.
- **Export** respectant filtres et permissions.
- **États** : chargement (squelette de lignes), vide (message + action
  principale), erreur (bandeau + réessai), lecture seule.
- **Accessibilité** : `<table>` natif avec `<caption>`, `aria-label` sur les
  cases de sélection (« Sélectionner MUKENDI KABEYA Jean »), navigation clavier
  complète.
- **Mobile (< 768 px)** : chaque ligne devient une **carte** présentant les 2–3
  champs essentiels (titre, statut, métadonnée) + menu d'actions ; le détail se
  consulte en ouvrant la fiche (§ D.4).

### B.7 Cartes

- **Carte de contenu** : fond `surface`, bordure `neutral.200`, rayon `radius.md`,
  padding `space.6` (24 px), titre `text.title`, aucune ombre au repos
  (`elevation.1` au survol si cliquable).
- **Carte KPI** (tableau de bord) : libellé `text-small` `neutral.700`, valeur
  `text.display` tabulaire, variation `text-caption` (icône + signe + libellé),
  période de référence, lien « Voir le détail ». **Quatre indicateurs maximum**
  en tête d'un tableau de bord (`ux-design.md` § 8.2).
- Carte cliquable : balise `<a>`/`<Link>` englobante, focus visible, pas de
  clic imbriqué.

### B.8 Modales et dialogues

- `Dialog` Radix : overlay `neutral.950/40`, panneau `surface`, rayon `radius.lg`,
  ombre `elevation.2`, largeur `sm` 400 px / `md` 560 px / `lg` 720 px.
- **Focus piégé**, fermeture `Échap`, restitution du focus à l'élément
  déclencheur, titre lié par `aria-labelledby`, description par
  `aria-describedby`.
- **Confirmation** : titre à l'infinitif (ex. « Publier les bulletins »),
  corps rappelant le périmètre et les **conséquences** (nombre, période,
  verrouillage, notification), boutons `[Annuler]` (secondaire) puis action
  (primaire ou destructive).
- **Opérations irréversibles** (ex. paiement de paie) : confirmation par saisie
  du mot « PAYER » ou du nom de l'entité (§ 10.2).
- Le bouton de confirmation passe en état **chargement** et se désactive pendant
  l'appel ; en cas de succès, fermeture + toast ou reçu ; en cas d'échec, le
  dialogue reste ouvert avec l'erreur.

### B.9 Menus déroulants

`DropdownMenu` (actions de ligne, menu du compte, sélecteur de contexte),
`Popover` (filtres avancés, détails de notification), `Command` (recherche
globale, palette de commandes). Navigation clavier flèches/Entrée/Échap,
`aria-expanded`, items destructifs en dernier avec ton `danger.600` et
séparateur.

### B.10 Notifications, alertes et bandeaux

| Mécanisme | Usage | Comportement |
|---|---|---|
| **Toast** (Sonner) | Succès rapide, brouillon enregistré, copie | Bas droite, `aria-live="polite"`, disparition 5 s, fermeture manuelle possible |
| **Alerte inline** (`Alert`) | Erreur de formulaire, avertissement contextuel, lecture seule | Persistante jusqu'à résolution ; icône + titre + description + action |
| **Bandeau global** | Hors ligne, mode support, abonnement suspendu, imposteur | Haut de page, persistant, impossible à ignorer ; jamais masquable pour le mode support |
| **Erreur persistante** | Échec d'une mutation financière ou de publication | Ne jamais auto-masquer ; afficher le code/`request_id` copiable |

Tout toast d'erreur doit pouvoir être copié (référence) et annoncé par
`role="status"`/`aria-live`.

### B.11 Navigation

- **Bandeau supérieur de contexte** (persistant) : logo et nom du tenant avec
  sélecteur `▾`, sélecteur d'année scolaire, recherche globale, « Dernière mise
  à jour », cloche de notifications, menu du compte. Contexte toujours visible
  (UX-02).
- **Sidebar** : sections filtrées selon permissions et modules souscrits
  (UX § 5.2), section active en `brand.50` + texte `brand.700` + barre gauche
  3 px `brand.700`, `aria-current="page"`.
- **Fil d'Ariane** : sous le bandeau, rappelle classe/période contextuelle
  (`Secondaire › 1re Électronique A`).
- **Onglets** pour les sous-sections d'une même entité (fiche élève, fiche
  classe) — `role="tablist"`, navigation flèches.
- **Changement de tenant** : depuis le menu du compte, écran de sélection
  (§ F, UX-AUTH-02), confirmation explicite, purge du cache puis rechargement
  (UX § 5.4, US-19-03).

### B.12 États transverses

| État | Rendu web attendu |
|---|---|
| Chargement initial | **Squelettes de la structure** (pas de spinner plein écran) |
| Chargement d'action | Bouton en état chargement, libellé explicite |
| Vide | Message explicite + action principale (`EmptyState` : icône discrète, titre, description, bouton) |
| Erreur réseau | Bandeau + bouton « Réessayer » + données en cache si disponibles |
| Erreur serveur | Message générique + `request_id` copiable |
| Permission refusée | Page 403 expliquant le rôle requis |
| Ressource absente | Page 404 sans révéler l'existence inter-tenant |
| Lecture seule | Bandeau explicitant la raison + champs désactivés expliqués |
| Session expirée | Dialogue de reconnexion, saisie préservée si possible |
| Abonnement suspendu | Écran dédié avec contacts |
| Hors ligne (web) | Bandeau persistant + dernière mise à jour ; finance/paie explicitement indisponibles |

**Règle** : aucun écran n'est un cul-de-sac ; chaque état propose une action ou
un retour (`ux-design.md` § 11).

### B.13 Téléversement et visionneuse PDF

- Glisser-déposer + sélecteur, liste des fichiers avec **progression réelle**,
  type et taille acceptés affichés, états : en attente, en cours, analysé,
  rejeté (motif lisible).
- Le document n'est jamais affiché avant le résultat de l'analyse antivirus
  (états « Analyse en cours… »).
- Visionneuse PDF intégrée + bouton de téléchargement ; pour les bulletins,
  l'aperçu est le **PDF réel** (`ux-design.md` § 8.5), jamais une approximation
  HTML.

### B.14 Inventaire des composants réutilisables

| Composant | Dossier | Rôle | Story propriétaire |
|---|---|---|---|
| `Button`, `Input`, `Textarea`, `Select`, `Checkbox`, `RadioGroup`, `Switch` | `components/ui/` | Primitives shadcn/ui tokenisées | US-19-01/04 |
| `Dialog`, `AlertDialog`, `Sheet`, `DropdownMenu`, `Popover`, `Tooltip`, `Tabs` | `components/ui/` | Primitives Radix tokenisées | US-19-04 |
| `Table` (primitives) | `components/ui/` | Structure de tableau accessible | US-19-04 |
| `Sonner` / `Toaster` | `components/ui/` | Toasts | US-19-04 |
| `PageHeader` | `components/patterns/` | Titre, fil d'Ariane, actions de page | US-19-04 |
| `FormField` | `components/patterns/` | Label, aide, erreur, compteur | US-19-04.a |
| `FormErrorSummary` | `components/patterns/` | Résumé d'erreurs focusable en tête de formulaire | US-19-04.d |
| `DateField`, `MoneyField`, `GradeField`, `CurrencySelect` | `components/patterns/` | Saisies spécialisées | US-19-04.a |
| `StatusBadge` | `components/patterns/` | Statut icône + libellé + couleur | US-19-04.a |
| `DataTable` | `components/patterns/` | Tri, filtres, pagination, sélection, densité, vue cartes | US-19-04.b |
| `ConfirmDialog` | `components/patterns/` | Confirmation simple ou avec saisie | US-19-04.c |
| `EmptyState`, `ErrorState`, `SkeletonTable`, `SkeletonCards` | `components/patterns/` | États transverses | US-19-04.c |
| `ContextBar`, `AppSidebar`, `AccountMenu`, `TenantSwitcher` | `components/shell/` | Coque web | US-19-02/03 |
| `GlobalSearch` | `components/shell/` | Recherche globale `⌘K` / `Ctrl+K` | US-19-02 |
| `NotificationBell`, `NotificationCenter` | `features/notifications/` | Cloche + centre de notifications | Epics suivants |
| `FileUploader`, `PdfViewer` | `components/patterns/` | Téléversement et visionneuse | Epics suivants |

---

## C. Architecture et organisation du frontend

### C.1 Stack technique (architecture § 12.1)

| Élément | Choix | Remarque |
|---|---|---|
| Framework | **Next.js 16** (App Router), React 19, TypeScript strict | Scaffold S1 (`web/`) |
| Styles | **Tailwind CSS v4** + **shadcn/ui** (Radix UI) | Tokens § B.1 |
| Formulaires | **React Hook Form** + **Zod** | Validation au blur et à la soumission |
| État serveur | **TanStack Query** | Cache client, clés par tenant et par contexte |
| Session | **BFF** : cookies `HttpOnly` posés par Next ; le navigateur ne voit jamais les tokens | Route Handlers BFF → API Rust `/api/v1` |
| Icônes | **Lucide** | 20/24 px |
| Dates | `date-fns` + `Intl` (`fr-FR`, `Africa/Kinshasa`) | Proposition |
| Tests | **Vitest** + **Testing Library** (composants), **Playwright** + **axe** (E2E, a11y) | Aligné CI § 16.3 |

Composants serveur par défaut pour la consultation ; composants client
(`"use client"`) uniquement pour les formulaires, tableaux interactifs et menus.

### C.2 Arborescence cible (proposition)

```text
web/
├── src/
│   ├── app/
│   │   ├── (public)/                    # pages publiques sans session
│   │   │   ├── inscription/
│   │   │   └── inscription/suivi/
│   │   ├── (auth)/                      # connexion, MFA, activation, mot de passe
│   │   │   ├── connexion/
│   │   │   ├── connexion/etablissement/
│   │   │   ├── connexion/mfa/
│   │   │   ├── mot-de-passe-oublie/
│   │   │   ├── reinitialiser-mot-de-passe/
│   │   │   ├── verifier-email/
│   │   │   ├── activation/
│   │   │   └── mfa/configuration/
│   │   ├── (app)/                       # coque applicative authentifiée
│   │   │   ├── layout.tsx               # ContextBar + AppSidebar + QueryProvider
│   │   │   ├── tableau-de-bord/
│   │   │   ├── eleves/
│   │   │   ├── scolarite/
│   │   │   ├── enseignement/
│   │   │   ├── presences/
│   │   │   ├── finances/
│   │   │   ├── personnel/
│   │   │   ├── rapports/
│   │   │   ├── documents/
│   │   │   ├── notifications/
│   │   │   ├── administration/
│   │   │   ├── parent/
│   │   │   └── compte/
│   │   ├── (platform)/                  # back-office SUPER_ADMIN
│   │   │   └── plateforme/
│   │   ├── api/bff/                     # Route Handlers BFF (proxy session → API)
│   │   │   └── [...chemin]/route.ts
│   │   ├── forbidden/                   # page 403 (UX-ERR-01)
│   │   ├── not-found.tsx                # page 404
│   │   ├── error.tsx                    # page 500 (request_id copiable)
│   │   ├── layout.tsx                   # <html lang="fr">, métadonnées
│   │   └── globals.css                  # tokens § B.1
│   ├── components/
│   │   ├── ui/                          # primitives shadcn/ui tokenisées
│   │   ├── patterns/                    # composants composés réutilisables (§ B.14)
│   │   └── shell/                       # coque applicative
│   ├── features/                        # logique par domaine
│   │   ├── auth/
│   │   ├── tenant/
│   │   ├── iam/
│   │   ├── students/                    # élèves, familles, inscriptions
│   │   ├── academics/                   # classes, matières, emploi du temps
│   │   ├── attendance/
│   │   ├── assessment/                  # évaluations, notes
│   │   ├── report-cards/
│   │   ├── finance/
│   │   ├── payroll/
│   │   ├── documents/
│   │   ├── notifications/
│   │   ├── reports/
│   │   ├── audit/
│   │   ├── parent/
│   │   └── platform/
│   ├── lib/
│   │   ├── api/                         # client HTTP, types d'erreur, mapping codes → français
│   │   ├── auth/                        # helpers serveur (session, tenant vérifié, permissions)
│   │   ├── format.ts                    # formats § B.4
│   │   ├── permissions.ts               # helpers d'affichage (jamais d'autorisation seule)
│   │   ├── query-keys.ts                # fabrique de clés TanStack Query
│   │   └── utils.ts
│   ├── config/
│   │   ├── navigation.ts                # sections par rôle ET par permission (§ E.1)
│   │   └── constants.ts
│   └── types/
└── tests/
    ├── e2e/                             # Playwright
    └── setup.ts
```

Chaque dossier de `features/<domaine>/` contient :

```text
features/<domaine>/
├── components/      # composants spécifiques au domaine (pas réutilisables ailleurs)
├── schemas/         # schémas Zod (*.schema.ts)
├── api/             # fonctions d'appel, hooks TanStack Query (use-*.ts)
├── lib/             # transformations pures, constantes d'affichage
└── types.ts
```

### C.3 Conventions de nommage

| Élément | Convention | Exemple |
|---|---|---|
| Fichiers & dossiers | `kebab-case` | `payment-form.tsx`, `use-invoices.ts` |
| Composants React | `PascalCase`, un composant exporté par fichier | `PaymentForm` |
| Hooks | `use-*` | `use-student-search.ts` |
| Schémas Zod | `*.schema.ts`, export `xxxSchema` + type inféré | `paymentSchema`, `PaymentInput` |
| Clés i18n / libellés | Chaînes françaises centralisées (constantes ou fichiers de messages), jamais de jargon | — |
| Routes | `kebab-case` en français | `/finances/paiements/nouveau` |
| Clés TanStack Query | `query-keys.ts` : `["invoices", tenantId, yearId, filtres]` | — |
| Composants serveur / client | serveur par défaut ; `"use client"` en tête des fichiers interactifs | — |

### C.4 Composants réutilisables et séparation logique/présentation

- **Présentation** : `components/ui` et `components/patterns` ne connaissent ni
  l'API ni le domaine ; ils reçoivent des props typées.
- **Domaine** : `features/<domaine>/components` composent les patterns avec les
  données et actions du domaine.
- **Logique pure** : validations Zod, calculs d'affichage (formatage, libellés,
  regroupements) dans `features/<domaine>/lib` et `lib/` — testables sans DOM.
- **Appels API** : uniquement dans `features/<domaine>/api` ou `lib/api` ; jamais
  de `fetch` dans un composant de présentation.
- **Aucune règle métier complète côté client** : les calculs financiers, les
  statuts, les permissions effectives et les totaux font foi côté serveur
  (UX-07) ; le client affiche, facilite la saisie et explique.
- Un composant qui dépasse ~200 lignes ou cumule plusieurs responsabilités est
  découpé.

### C.5 États serveur, formulaires et erreurs

**BFF et session** (proposition d'implémentation conforme à l'architecture) :

```text
Navigateur ──(cookie HttpOnly, CSRF token)──▶ Next BFF (/api/bff/*)
Next BFF  ──(Authorization: Bearer <access token serveur>)──▶ API Rust /api/v1
```

- Les Route Handlers BFF posent et lisent les cookies `HttpOnly`, `Secure`,
  `SameSite=Lax` ; le JavaScript client ne voit jamais l'access token ni le
  refresh token.
- Le `tenant_id` utilisé côté serveur provient **exclusivement** de la session
  vérifiée, jamais d'un champ ou d'un en-tête fourni par le client.
- Les mutations sont protégées contre le CSRF (jeton double submit ou
  `Origin`/`Referer` vérifiés) ; CSP stricte et en-têtes de sécurité posés dans
  `next.config.ts` (§ G.4).

**TanStack Query** :

- Clés hiérarchiques incluant `tenantId` et le contexte (année, classe, période) ;
  au changement de tenant ou d'année : `queryClient.clear()` puis rechargement
  (US-19-03).
- Mutations financières et de publication : **jamais optimistes** (UX-14) ; le
  bouton reste en chargement jusqu'à la réponse serveur. Optimisme autorisé
  uniquement pour les actions réversibles (ex. marquer une notification lue).
- Clé d'idempotence générée côté client pour les paiements, transmise à l'API
  (UX-10 : aucune double soumission).

**Formulaires (RHF + Zod)** :

- Validation **au blur et à la soumission**, erreurs associées au champ et
  **résumé en tête** du formulaire (US-19-04).
- Messages Zod rédigés en français selon `ux-design.md` § 12.2, jamais les
  messages techniques par défaut.
- Les données saisies ne sont jamais perdues en cas d'erreur serveur ; brouillon
  explicite (évaluations, bulletins, factures, cycles de paie) avec toast
  « Brouillon enregistré à … ».

**Erreurs API** (proposition d'enveloppe, à aligner sur le contrat OpenAPI des
modules backend) :

```ts
// src/lib/api/errors.ts — le serveur renvoie un code stable, le client traduit
export type ApiErrorBody = {
  error: {
    code: string;              // ex. "PERIOD_CLOSED", "VALIDATION_FAILED", "FORBIDDEN"
    message?: string;          // complément éventuel, jamais affiché brut
    fields?: Record<string, string>; // erreurs par champ (codes)
    request_id?: string;       // référence à communiquer au support
  };
};
export const errorMessages: Record<string, string> = {
  PERIOD_CLOSED: "Cette période est clôturée. Demandez une réouverture à la direction.",
  FORBIDDEN: "Votre rôle ne permet pas cette action. Contactez la direction.",
  PAYMENT_DUPLICATE: "Ce paiement a déjà été enregistré. Aucun second débit n'a créé.",
  UNEXPECTED: "L'action n'a pas pu aboutir. Réessayez. Si le problème persiste, communiquez la référence {request_id}.",
  // …
};
```

- Les messages affichés proviennent de la table de traduction liée aux **codes
  stables** (architecture § 12.4) — jamais le texte brut du serveur.
- Erreur 403 → page ou encart « Votre rôle ne permet pas de publier les
  bulletins. Contactez la direction. » ; 404 → page sans révéler l'existence
  inter-tenant ; 5xx → message générique + `request_id` copiable.

---

## D. Responsive Design

### D.1 Points de rupture et comportement global

| Plage | Classe Tailwind | Contexte | Coque |
|---|---|---|---|
| **360–767 px** | base / `sm:` | Smartphone (consultation web, secrétariat en mobilité) | Bandeau compact (menu ☰, titre page, contexte replié) ; sidebar en **drawer** ; contenu 1 colonne, marges 16 px |
| **768–1023 px** | `md:` | Tablette | Sidebar **rail d'icônes** (64 px) dépliable ; contenu jusqu'à 2 colonnes ; tableaux conservés si ≥ 3 colonnes utiles, sinon cartes |
| **1024–1279 px** | `lg:` | Ordinateur portable | Sidebar **déployée** (240 px) repliable ; grille 12 colonnes ; tableaux complets |
| **1280–1439 px** | `xl:` | Ordinateur de bureau | Sidebar déployée ; contenu centré max 1200 px de lecture |
| **≥ 1440 px** | `2xl:` | Grand écran | Contenu max 1440 px centré ; marges automatiques |

Règles : la mise en page est **mobile-first** (styles de base = mobile, surcharges
croissantes) ; le zoom navigateur à 200 % ne fait jamais disparaître de contenu
(US-19-05) ; aucun défilement horizontal de page.

### D.2 Adaptation des tableaux

| Plage | Stratégie |
|---|---|
| ≥ 1024 px | Tableau complet : toutes les colonnes, tri, filtres, sélection, densité |
| 768–1023 px | Tableau avec colonnes **prioritaires** (3–4 max) ; colonnes secondaires déplacées dans le panneau de détail ou le menu de ligne ; défilement horizontal interne **autorisé** uniquement pour les tableaux de saisie (ex. notes) avec première colonne figée |
| < 768 px | **Cartes** : titre = identité (élève, facture), ligne de champs essentiels (statut, montant, date), menu d'actions ; filtre et tri en `Sheet` plein écran ; pagination « Précédent / Suivant » |

Le composant `DataTable` rend la vue cartes par-dessous `md:` — l'écran ne
duplique pas la logique.

### D.3 Adaptation des formulaires

- Une colonne < 1024 px ; **deux colonnes maximum** au-delà, avec regroupement
  logique en sections (`fieldset` + légende).
- Actions principales en bas à droite sur ordinateur ; sur mobile, barre d'action
  **collante en bas** (hauteur 64 px, bouton pleine largeur 48 px).
- Champs : hauteur 40 px sur ordinateur, 44 px minimum sur tactile ; clavier
  numérique pour montants/notes (`inputMode="decimal"`), type adapté pour dates,
  e-mails, téléphone.
- Modales → `Sheet` plein écran (ou bottom sheet) sur mobile.
- Menus déroulants et combobox : hauteur d'option ≥ 44 px sur tactile.

### D.4 Adaptation des tableaux de bord et graphiques

- KPI : 4 colonnes ≥ 1280 px, 2 colonnes 768–1279 px, 1 colonne < 768 px
  (ou 2 colonnes compactes si les valeurs restent lisibles).
- Graphiques (Recharts) : conteneur fluide (`ResponsiveContainer`), hauteur
  minimale 240 px, légende sous le graphique < 768 px, **tableau de données
  équivalent** toujours accessible (repli `<details>` ou onglet « Voir les
  données »), valeurs affichées au survol **et** au focus clavier.
- Les cartes de graphiques ne passent pas sous un autre bloc de façon à
  masquer leur titre.

### D.5 Navigation responsive

- **≥ 1024 px** : sidebar fixe déployée (repliable manuellement, préférence
  mémorisée), bandeau de contexte complet.
- **768–1023 px** : rail d'icônes avec infobulles ; le détail de l'écran reste
  inchangé.
- **< 768 px** : en-tête compact (☰ ouvre la navigation en `Sheet`, titre de la
  page, menu du compte), contexte (tenant · année) en sous-ligne tronquée ;
  recherche globale accessible depuis le `Sheet`. Le sélecteur d'année et le
  sélecteur de tenant restent accessibles depuis le menu ☰.
- Barre de contexte : ne jamais masquer le tenant actif (UX-02).

### D.6 Impression (aperçus et reçus)

Feuille `@media print` : masquer coque, navigation et actions ; fond blanc,
texte noir ; format A4 pour les aperçus ; ne pas s'appuyer sur l'impression
navigateur pour le bulletin définitif, qui est un PDF serveur (`RDC-REF-V1`).

---

## E. Expérience utilisateur

### E.1 Navigation et hiérarchie

- **Sections par rôle** exactement conformes à `ux-design.md` § 5.2 ; la
  configuration `config/navigation.ts` associe chaque section à une
  **permission** (et non à un rôle codé en dur) — un rôle personnalisé voit les
  mêmes sections que son périmètre de permissions.
- **Une action principale par écran** (UX-01) : positionnée dans l'en-tête à
  droite ou en pied de formulaire ; actions secondaires discrètes.
- **Contexte toujours visible** (UX-02) : tenant, année scolaire, classe ou
  période rappelés dans le bandeau/fil d'Ariane.
- Fil d'Ariane cliquable ; retour arrière du navigateur toujours cohérent.
- **Divulgation progressive** (UX-13) : filtres avancés dans un popover,
  colonnes secondaires masquables, détails dans un panneau ou une fiche.

### E.2 Parcours cohérents et réduction des clics

- Recherche globale (`Ctrl+K` / `⌘K`) limitée au tenant et aux permissions,
  résultats groupés par type (élève, classe, facture, document).
- Actions fréquentes accessibles depuis la ligne (menu `⋮`) et par **actions
  groupées** après sélection multiple (ex. génération de factures, publication).
- Filtres mémorisés pendant la session ; dernier contexte (tenant, année)
  restauré à la reconnexion.
- Saisie rapide des notes : navigation clavier `Entrée` = ligne suivante,
  sauvegarde automatique du brouillon, compteur « Manquantes : 3 ».
- Formulaires longs découpés en sections, jamais d'assistant pour une action
  simple ; l'assistant de configuration (`UX-TNT-01`) est réservé à l'onboarding.

### E.3 Feedback immédiat et prudence

- Retour immédiat pour toute action (état chargement puis succès/échec explicite).
- **Optimisme interdit** pour finance, paie, publication de bulletins, suppression
  (UX-14) ; **jamais de double soumission** (UX-10).
- Après un paiement : récapitulatif + reçu immédiat (« Paiement enregistré.
  Reçu n° REC-2026-00871 disponible. ») ; en cas de réponse perdue, afficher le
  statut réel plutôt que de proposer de recommencer (`ux-design.md` § 15.1).
- États vides orientés action : « Aucun élève inscrit pour l'année 2026–2027. »
  + bouton « Inscrire un élève » (si permission).

### E.4 Accessibilité et lisibilité

WCAG 2.1 AA (NFR-008) intégré par défaut : voir § G.1 pour la checklist
opérationnelle. Points clés de conception :

- Contraste vérifié (§ A.2), jamais de couleur seule (UX-04).
- Focus visible homogène ; ordre de tabulation logique ; raccourcis non piégeants.
- Labels persistants, erreurs liées, résumé d'erreurs en tête.
- Tableaux avec en-têtes et `aria-sort`, graphiques avec équivalent tabulaire.
- Modales : focus piégé, `Échap`, restitution du focus.
- Respect de `prefers-reduced-motion`, zoom 200 %, largeur 360 px.

### E.5 Messages d'erreur compréhensibles

Structure : **que s'est-il passé → pourquoi → que faire**, avec chemin de sortie
(UX-09). Utiliser les modèles de `ux-design.md` § 12.2 (table de traduction par
code d'erreur, § C.5). Interdits : blâme (« Vous avez fait une erreur »), jargon
(« payload », « token », « timeout »), fuite d'information (existence d'un
compte ou d'une entité d'un autre tenant).

### E.6 Cohérence des interactions

- Mêmes libellés partout (tableau de correspondance ci-dessous) ;
  vouvoiement, phrases courtes, verbes d'action.
- Mêmes positions : en-tête de page + action principale ; filtres au-dessus du
  tableau ; annulation à gauche, action à droite ; actions destructives en
  dernier.
- Un seul pattern par situation (table § B.10, § B.12, § 10.3 de l'UX).

| Notion | Libellé retenu | À éviter |
|---|---|---|
| Établissement | nom de l'école / « établissement » dans l'administration | « tenant », « organisation » |
| Élève | « élève » | « étudiant », « apprenant » |
| Note | « note » | « grade » (réservé au niveau scolaire) |
| Niveau scolaire | « niveau » (1re primaire, 7e C.O.) | « grade » |
| Encaisser | « Enregistrer le paiement » | « Valider le versement » |
| Bulletin | « bulletin » | « relevé » |
| Année scolaire | « Année 2026–2027 » | « Exercice » |
| Déconnexion | « Se déconnecter » | « Logout » |

---

## F. Pages et interfaces

### F.1 Principes de découpage

Chaque écran de l'inventaire `ux-design.md` § 7 a une route web proposée
(kebab-case, en français). Les colonnes « Interactions backend » désignent
**le module backend et les opérations métier** (l'API REST versionnée
`/api/v1` est définie par le contrat OpenAPI de chaque module ; les chemins
exacts ne le sont pas encore — ils ne figurent donc pas ici). Toutes les pages
sous `(app)`, `(platform)` et le parcours parent exigent une session vérifiée
côté serveur ; le tenant provient de la session.

Conventions de structure :

- **Liste** : `PageHeader` (titre, description, action principale) → barre de
  filtres → `DataTable` → pagination.
- **Fiche** : `PageHeader` (identité + statut + actions) → onglets → sections
  en cartes.
- **Formulaire** : `PageHeader` → formulaire en sections (1–2 colonnes) →
  résumé d'erreurs → actions collantes.
- **Assistant** : étapes (`Stepper`) + progression persistante + reprise.
- Les comportements responsive suivent § D ; ils ne sont précisés ci-dessous
  que lorsqu'ils s'écartent de la règle générale.

Interaction backend : toujours via le **BFF Next** ; erreurs traduites par code
stable (§ C.5) ; revalidation (`invalidateQueries`) des listes/totaux après
mutation.

### F.2 Plateforme et authentification

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-PLT-01** `/inscription-ecole` | Demander l'inscription d'un établissement | Formulaire public en carte centrée (560 px) : établissement, contact, message, consentement | Envoyer la demande | Module `platform` : créer une demande d'inscription (anti-abus, idempotente) — aucun compte créé | 1 colonne, marges 16 px |
| **UX-PLT-02** `/inscription-ecole/suivi` | Confirmer et suivre la demande | Écran de confirmation (référence de demande, e-mail) + formulaire de suivi par e-mail/référence | Consulter le statut, renvoyer l'accusé | Module `platform` : statut de demande (public, sans fuite) | 1 colonne |
| **UX-PLT-03** `/plateforme/demandes` | Traiter les demandes entrantes | `DataTable` (date, établissement, contact, statut) + panneau de détail | Accepter, refuser avec motif, demander complément | Module `platform` : lister, décider, auditer | Cartes < 768 px |
| **UX-PLT-04** `/plateforme/etablissements/[id]` | Piloter le cycle de vie d'un établissement | Fiche : statut, dates, plan, modules, historique ; actions de cycle de vie | Activer, suspendre, archiver, réactiver (motif requis) | Module `platform`/`tenant` : transitions de statut, audit, notifications | Sections empilées |
| **UX-PLT-05** `/plateforme/plans` | Gérer plans, abonnements et modules | Liste de plans + fiche (modules inclus, limites, prix) ; affectation d'abonnement | Créer/modifier un plan (P0 selon besoin), affecter un abonnement | Module `platform` : plans, souscriptions | Colonnes prioritaires |
| **UX-PLT-06** `/plateforme/facturation` | Facturation SaaS bi-devise | `DataTable` factures SaaS (statut, montants USD/CDF, échéance) + fiche facture + paiement | Émettre, enregistrer un paiement, marquer impayé | Module `platform` : factures SaaS, paiements idempotents | Cartes ; montants complets |
| **UX-PLT-07** (P1) `/plateforme/statistiques` | Statistiques plateforme | KPI + graphiques (emploi réel vs prévu, usage) | Filtrer par période, exporter | Module `platform`/`reporting` : agrégats | 1 colonne |
| **UX-PLT-08** (P1) `/plateforme/support` | Accès support avec motif et durée | Dialogue motif + durée ; bandeau permanent « Mode support » | Ouvrir/fermer un accès support | Module `iam`/`audit` : session support limitée, audit | Plein écran mobile |
| **UX-AUTH-01** `/connexion` | Connexion e-mail/mot de passe | Carte centrée : e-mail, mot de passe (`Afficher`), lien « Mot de passe oublié ? », mention accès parent | Se connecter | Module `iam` : authentification Argon2id, politique anti-bruteforce, audit ; message générique sans énumération | 1 colonne pleine largeur mobile |
| **UX-AUTH-02** `/connexion/etablissement` | Choisir l'établissement (multi-appartenance) | Liste de cartes établissement (nom, ville, rôle, dernière ouverture) + « Se déconnecter » | Choisir un établissement | Module `iam` : ticket de sélection court → session scopée tenant ; re-vérification d'appartenance | Cartes pleine largeur |
| **UX-AUTH-03** `/mfa/configuration` | Configurer MFA TOTP | QR code + clé manuelle + champ code + codes de secours téléchargeables une seule fois | Activer, télécharger les codes | Module `iam` : enrôlement TOTP, secrets chiffrés, audit | 1 colonne |
| **UX-AUTH-04** `/connexion/mfa` | Vérifier le second facteur | Champ code (6 chiffres), option code de secours | Valider | Module `iam` : vérification MFA, limitation de tentatives | 1 colonne |
| **UX-AUTH-05** `/mot-de-passe-oublie` et `/reinitialiser-mot-de-passe` | Demander / réinitialiser le mot de passe | Formulaire e-mail (réponse générique) ; formulaire nouveau mot de passe (force, règles) | Envoyer le lien, définir un nouveau mot de passe | Module `iam` : jeton usage unique haché et expirant, audit | 1 colonne |
| **UX-AUTH-06** `/verifier-email` | Vérifier l'adresse e-mail | État succès/échec/expiré + bouton renvoi | Renvoyer l'e-mail | Module `iam` : jeton usage unique, audit | 1 colonne |
| **UX-AUTH-07** `/activation` | Activer une invitation | Détail tenant/rôle prévu, création du mot de passe (règles, force) | Activer le compte | Module `iam` : invitation valide/non expirée, création du mot de passe, appartenance | 1 colonne |
| **UX-AUTH-08** `/compte/sessions` | Lister et révoquer ses appareils | `DataTable` sessions (date, appareil, agent, dernière activité) | Révoquer une session, toutes les autres | Module `iam` : sessions de l'utilisateur connecté uniquement, révocation immédiate, audit | Cartes < 768 px |
| **UX-AUTH-09** Dialogue de step-up (transverse) | Réauthentifier avant action sensible | `Dialog` court : mot de passe ou code MFA + explication de l'action | Confirmer | Module `iam` : vérification, jeton/élévation courte, audit | Dialogue plein écran mobile |

### F.3 Configuration de l'établissement

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-TNT-01** `/administration/configuration` | Assistant de configuration de l'école | `Stepper` persistant : identité → année → structure → classes/cours → élèves/personnel → frais/emploi du temps → première période ; checklist de progression ; reprise possible | Étape suivante, reprendre, terminer | Module `tenant` : préréquis vérifiés côté serveur avant ouverture de période | Étapes empilées ; navigation précédent/suivant collante |
| **UX-TNT-02** `/administration/identite` | Identité de l'école et logo | Formulaire : nom, sigle, adresse, téléphone, logo (téléversement) | Enregistrer | Module `tenant` : mise à jour, upload logo | 1 colonne |
| **UX-TNT-03** `/administration/annees` | Années scolaires et périodes | Liste des années + fiche (dates, périodes, statut) ; ouverture/clôture | Créer, ouvrir, clôturer (confirmation) | Module `tenant` : années, périodes ; clôture verrouille les saisies | Colonnes prioritaires |
| **UX-TNT-04** `/administration/structure` | Niveaux, cycles, grades, sections | Arborescence/tableaux par cycle : niveaux, sections | Ajouter, renommer, archiver | Module `academic` : référentiel | 1 colonne en cartes |
| **UX-TNT-05** `/administration/classes` | Classes et cours de classe (obligatoires/optionnels) | Liste des classes ; fiche classe : cours obligatoires/optionnels, effectif | Créer une classe, associer des cours | Module `academic` : classes, cours de classe | Cartes |
| **UX-TNT-06** `/administration/matieres` | Matières et offres | `DataTable` matières (code, intitulé, domaine, offres par niveau) | Créer/modifier/désactiver | Module `academic` : matières, offres | Cartes |
| **UX-TNT-07** `/administration/notation` | Paramètres de notation, maxima, repêchage | Formulaire par niveau/matière : maxima, coefficients, seuils, repêchage | Enregistrer (validation forte) | Module `assessment` : schémas d'évaluation ; audit des changements | 1 colonne |
| **UX-TNT-08** `/administration/devises` | Devise de référence et paramètres de taux | Fiche : devise de référence (USD/CDF), arrondis, règles de taux | Enregistrer | Module `finance`/`tenant` : paramètres de taux | 1 colonne |
| **UX-TNT-09** `/administration/types-frais` | Types de frais, dépenses et contrats | Onglets : types de frais (montants, échéanciers), catégories de dépenses, modèles de contrats | Créer/modifier/archiver | Module `finance`/`payroll` : référentiels | Onglets → menu déroulant |
| **UX-TNT-10** `/administration/abonnement` | Abonnement et factures SaaS | Carte plan actif + `DataTable` factures SaaS + statut | Consulter, télécharger une facture | Module `platform` : abonnement du tenant, factures | Cartes |

### F.4 Utilisateurs, rôles et personnel

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-IAM-01** `/administration/utilisateurs` | Lister les utilisateurs du tenant | `DataTable` (nom, e-mail, rôles, statut, dernière connexion) + filtres rôle/statut | Inviter, ouvrir la fiche, filtrer | Module `iam` : membres du tenant courant | Cartes < 768 px |
| **UX-IAM-02** `/administration/utilisateurs/inviter` | Inviter ou créer un utilisateur | Formulaire : e-mail, rôle(s), portée (école/classe/niveau) ; aperçu de l'invitation | Envoyer l'invitation | Module `iam` : invitation (tenant, rôle prévu, expiration), audit ; ne révèle pas l'existence d'un compte | 1 colonne |
| **UX-IAM-03** `/administration/utilisateurs/[id]` | Fiche utilisateur, rôles et sessions | En-tête identité + statut ; onglets Rôles (portées), Sessions, Audit | Attribuer/retirer un rôle, suspendre l'appartenance, révoquer ses sessions | Module `iam` : rôles et portées, appartenance, sessions ; audit | Onglets |
| **UX-IAM-04** `/administration/roles` | Rôles système et personnalisés | Liste des rôles (nom, type système/personnalisé, nb d'utilisateurs, permissions clés) | Créer un rôle, dupliquer, ouvrir | Module `iam` : rôles | Cartes |
| **UX-IAM-05** `/administration/roles/[id]` | Éditeur de rôle (permissions + portée) | Matrice permissions groupées par domaine avec recherche + portée autorisée | Enregistrer, activer/désactiver | Module `iam` : permissions (P0 : lecture/édition des rôles personnalisés selon story) ; audit | 1 colonne avec accordéons |
| **UX-IAM-06** `/administration/utilisateurs/[id]?role=…` (dialog) | Attribuer un rôle avec portée | `Dialog` : rôle, portée (établissement, niveau, classe, matière) | Attribuer | Module `iam` : `UserRole` + `UserRoleScope`, audit | Plein écran mobile |
| **UX-IAM-07** `/administration/audit` | Consulter le journal d'audit | `DataTable` append-only (date, acteur, action, cible, `request_id`) + filtres + panneau de détail | Filtrer, ouvrir le détail, exporter si autorisé | Module `audit` : lecture seule, permission `audit.read`, jamais de données sensibles dans les filtres | Cartes en lecture seule |
| **UX-HR-01** `/personnel/employes` | Lister et consulter les employés | `DataTable` (nom, fonction, statut, contrat actif) → fiche employé (identité, affectations, contrats, documents) | Créer, modifier, archiver | Module `people`/`payroll` : employés, contrats | Cartes |
| **UX-HR-02** `/personnel/contrats` | Contrats et historique salarial | Fiche contrat : type, période, salaire de base, composantes, historique ; table par employé | Créer un contrat, clôturer | Module `payroll` : contrats (aucun chevauchement), historique | 1 colonne |
| **UX-HR-03** `/personnel/primes-retenues` | Primes, retenues et avances | `DataTable` par période/employé + dialogue de saisie (montant, motif, pièce) | Ajouter, justifier, annuler (avant paie) | Module `payroll` : éléments variables, pièces justificatives | Cartes |
| **UX-HR-04** `/personnel/paie/cycles` | Lister les cycles de paie et leur état | `DataTable` cycles (période, statut, total net, créé par/vérifié par) + accès au détail | Créer un cycle, ouvrir | Module `payroll` : cycles | Cartes |
| **UX-HR-05** `/personnel/paie/cycles/[id]` | Calculer et vérifier le cycle | En-tête statut + totaux ; `DataTable` lignes (brut, retenues, net, anomalies) ; panneau contrôles (contrats, chevauchements, avances, taux figé) | Calculer, recalculer, corriger les anomalies, soumettre à approbation, exporter | Module `payroll` : calcul idempotent, contrôle des contrats, figement du taux | Tableau défilant horizontalement ; lignes en cartes < 768 px |
| **UX-HR-06** `/personnel/paie/cycles/[id]/approbation` | Approuver et payer le cycle | Carte « Contrôles » (✓/!); carte « Approbation » expliquant la séparation des tâches avant le bouton ; bouton distinct de calcul | Approuver (step-up, utilisateur ≠ créateur), payer (confirmation du montant et du compte) | Module `payroll` : approbation avec step-up, paiement unique idempotent, audit | 1 colonne |
| **UX-HR-07** `/personnel/paie/bulletins` | Consulter les bulletins de paie | `DataTable`bulletins par cycle/employé (lecture seule) + `PdfViewer` | Télécharger, imprimer | Module `payroll` : bulletins PDF stockés, accès par permission | Visionneuse plein écran |
| **UX-HR-08** (P1) `/personnel/paie/historique` | Historique et exports de paie | Filtres période/statut + `DataTable` + suivi des exports | Exporter | Module `payroll`/`reporting` : exports asynchrones | Cartes |

### F.5 Élèves, familles et inscriptions

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-STD-01** `/eleves` | Lister et rechercher les élèves | `DataTable` (matricule, nom complet, classe, statut d'inscription, tuteurs) ; filtres classe/statut ; recherche debounce | Ouvrir la fiche, inscrire, filtrer, exporter | Module `people`/`enrollment` : élèves du tenant, pagination serveur | Cartes (nom, classe, statut) |
| **UX-STD-02** `/eleves/[id]` | Consulter la fiche élève | En-tête identité (photo optionnelle, matricule, classe, statut) ; onglets : Identité, Tuteurs, Scolarité, Documents, Présences, Notes (selon permissions) | Modifier, changer de classe, lier un tuteur, ouvrir un document | Modules `people`, `enrollment`, `document` : synthèse par permission | Onglets en `Select`/menu |
| **UX-STD-03** `/eleves/nouveau` et `/eleves/[id]/modifier` | Créer / modifier un élève | Formulaire en sections : identité (champs séparés nom, post-nom, prénom), naissance, contacts, adresse ; pré-remplissage des saisies non perdues | Enregistrer | Module `people` : création/modification, détection simple de doublons (P1 pour la vue dédiée) | 1 colonne |
| **UX-STD-04** `/eleves/[id]/inscription` | Inscrire ou réinscrire un élève | `Stepper` : classe/niveau, année, frais applicables (aperçu), confirmation ; affiche les frais générés | Valider l'inscription | Module `enrollment` (+ événement finance pour la facturation), idempotent | 1 colonne |
| **UX-STD-05** `/eleves/[id]/transfert` | Changer de classe / transférer | `Dialog` : classe actuelle → nouvelle classe, date d'effet, motif | Confirmer (historique de classe conservé) | Module `enrollment` : changement de classe, audit | Plein écran mobile |
| **UX-STD-06** `/eleves/[id]?onglet=tuteurs` | Lier parents/tuteurs | Liste des tuteurs liés (lien proposé/validé) + recherche personne existante ou création | Proposer le lien, valider, révoquer | Module `people`/`iam` : liaisons, validation par l'école (aucun accès parent avant validation) | 1 colonne |
| **UX-STD-07** (P1) `/eleves/doublons` | Détecter les doublons | Liste de paires suspectes (nom, naissance) + choix « fusionner / ignorer » | Fusionner, ignorer | Module `people` : détection, fusion | Cartes |
| **UX-STD-08** (P1) `/eleves/import` | Importer des élèves | Téléversement CSV + prévisualisation ligne à ligne + rapport d'erreurs | Téléverser, corriger, confirmer l'import | Module `people` : import avec prévisualisation et rapport d'erreurs | 1 colonne |
| **UX-STD-09** (P1) `/eleves/[id]?onglet=sante` | Données médicales sensibles | Carte cadenas « Données confidentielles » ; contenu masqué par défaut | Afficher (permission dédiée + audit) | Module `people` : lecture masquée par défaut | 1 colonne |
| **UX-STD-10** `/eleves/[id]?onglet=documents` | Documents de l'élève | `FileUploader` + liste des documents avec statut d'analyse ; `PdfViewer` | Téléverser, ouvrir, télécharger | Module `document` : upload, antivirus, URLs signées | Liste en cartes |

### F.6 Scolarité et emploi du temps

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-ACA-01** `/scolarite/classes` | Lister les classes | `DataTable`/cartes (niveau, classe, effectif, titulaire) | Ouvrir, filtrer par niveau | Module `academic` : classes, effectifs | Cartes |
| **UX-ACA-02** `/scolarite/classes/[id]` | Détail d'une classe et effectif | En-tête classe ; onglets : Élèves (liste), Cours, Évaluation, Emploi du temps ; effectif | Ouvrir une fiche élève, naviguer | Modules `academic`, `enrollment`, `attendance`, `assessment` | Onglets → menu |
| **UX-ACA-03** `/scolarite/classes/[id]/cours` | Cours de la classe (obligatoires/optionnels) | Liste des cours avec bascule obligatoire/optionnel et enseignant associé | Ajouter/retirer un cours | Module `academic` : cours de classe | 1 colonne |
| **UX-ACA-04** `/scolarite/affectations` | Affecter les enseignants | Matrice classe × cours avec enseignant ; filtre « sans affectation » ; détection de conflits | Affecter, remplacer | Module `academic` : affectations, conflits | 1 colonne ; matrice en liste |
| **UX-TTB-01** `/scolarite/emploi-du-temps` | Consulter l'emploi du temps (classe, enseignant, salle) | Sélecteurs de vue + grille hebdomadaire (jours × créneaux) ; alternative liste par jour | Changer de vue, naviguer semaine | Module `timetable` : emploi du temps par classe/enseignant/salle | Grille → liste par jour < 768 px |
| **UX-TTB-02** `/scolarite/emploi-du-temps/editeur` | Éditer l'emploi du temps avec détection des conflits | Grille éditable (séance, cours, enseignant, salle) + panneau de conflits ; glisser-déposer optionnel | Ajouter/déplacer une séance, résoudre un conflit, enregistrer | Module `timetable` : conflits enseignant/salle/classe, validation serveur | Édition en formulaire séquentiel sur mobile |
| **UX-TTB-03** (P1) `/scolarite/emploi-du-temps/publication` | Publier l'emploi du temps | Carte de publication : version, classes concernées, période | Publier, dépublier (selon règles) | Module `timetable` : publication, notification | 1 colonne |
| **UX-TTB-04** (P1) `/scolarite/emploi-du-temps/substitution` | Substitution ponctuelle | `Dialog` : séance, remplaçant, date | Confirmer | Module `timetable` : substitution, notification | Plein écran mobile |

### F.7 Présences

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-ATT-01** `/ma-journee` | Journée de l'enseignant | Liste chronologique des séances du jour (classe, horaire, salle, état de saisie) ; carte prochain cours | Ouvrir la prise de présences / de notes | Module `attendance`/`assessment` : séances du jour, périodes ouvertes | 1 colonne, boutons grande taille |
| **UX-ATT-02** `/presences/seance/[seanceId]` | Prise de présences | En-tête séance (classe, date, créneau, salle) ; bouton « Tout présent » ; liste des élèves avec 4 boutons Présent / Absent / Retard / Justifié ; motif optionnel ; compteur présents/absents ; enregistrer | Tout présent, marquer, enregistrer | Module `attendance` : enregistrement de la session (idempotent), corrections selon permission, période/statut ; sur mobile natif, hors ligne ; web = en ligne | Liste en cartes, boutons ≥ 44 px, enregistrer collant en bas |
| **UX-ATT-03** `/presences/sessions/[id]` | Détail et correction d'une session | En-tête session + statut verrouillé ; liste des élèves (statut + motif) ; historique des modifications | Corriger (motif + permission), verrouiller/valider selon règles | Module `attendance` : correction auditée, verrouillage | Cartes |
| **UX-ATT-04** (P1) `/presences/justificatifs` | Traiter les justificatifs d'absence | Liste des justificatifs (élève, date, pièce jointe, statut) + `PdfViewer`/visionneuse | Accepter, refuser (motif) | Module `attendance`/`document` : validation, notification | Cartes |
| **UX-ATT-05** (P1) `/rapports/presences` | Statistiques de présence | KPI + graphiques par niveau/classe/période + tableau | Filtrer, exporter | Module `reporting` : agrégats en lecture seule | 1 colonne |
| **UX-ATT-06** `/eleves/[id]?onglet=presences` (parent : `/parent/enfants/[id]/absences`) | Historique de présence d'un élève | Liste chronologique absences/retards/justifiés + filtres période | Filtrer, ouvrir un justificatif | Module `attendance` : historique de l'élève (portée vérifiée) | 1 colonne |

### F.8 Évaluations et notes

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-ASM-01** `/enseignement/evaluations` | Lister les évaluations | `DataTable` (date, classe, matière, type, période, statut, notes saisies/manquantes) ; filtres classe/matière/période | Créer, ouvrir la saisie, filtrer | Module `assessment` : évaluations de la portée | Cartes |
| **UX-ASM-02** `/enseignement/evaluations/nouvelle` et `…/[id]/modifier` | Créer / modifier une évaluation | Formulaire : classe, matière, période (ouverte), type, date, note max, coefficient, barème ; aperçu du poids | Enregistrer, enregistrer en brouillon | Module `assessment` : création (période ouverte), règles de schéma d'évaluation | 1 colonne |
| **UX-ASM-03** `/enseignement/evaluations/[id]/notes` | Saisir les notes par évaluation | En-tête (note max, coefficient, période ouverte jusqu'au…) ; barre recherche élève + compteur manquantes + enregistrer ; `DataTable` éditable (élève, note, statut, commentaire) ; navigation clavier `Entrée` = ligne suivante ; brouillon automatique ; indicateur de conflit | Saisir, enregistrer le brouillon, soumettre | Module `assessment` : saisie de notes, `version` pour concurrence, correction si publié (motif + audit) | Édition plein écran ; champs ≥ 44 px ; une colonne |
| **UX-ASM-04** `/enseignement/notes/classe/[classeId]/[matiereId]` | Saisir par classe et matière | Sélecteur période + tableau des évaluations de la matière × élèves (ou liste d'évaluations à compléter) | Ouvrir une évaluation, saisir | Module `assessment` : synthèse par classe/matière | Cartes par élève |
| **UX-ASM-05** `/enseignement/notes/[noteId]` (panneau) | Détail et historique d'une note | Panneau latéral : valeur, statut, commentaire, historique des modifications (acteur, date, motif) | Corriger (permission + motif) | Module `assessment` : historique, audit | `Sheet` plein écran mobile |
| **UX-ASM-06** `/enseignement/resultats` | Résultats par matière et période | Sélecteurs classe/matière/période ; tableau des résultats (moyennes, min/max, répartition) + graphique | Filtrer, exporter | Module `assessment`/`reporting` : agrégats en lecture seule | 1 colonne |
| **UX-ASM-07** `/enseignement/notes-manquantes` | Contrôler les notes manquantes | Tableau par classe/matière/période (manquantes, retards) avec liens vers la saisie | Ouvrir l'évaluation concernée, filtrer | Module `assessment` : détection des manquantes | Cartes |

### F.9 Bulletins

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-RCP-01** `/enseignement/bulletins` | Lister les bulletins par classe/période | Sélecteurs classe/période ; `DataTable` élèves (statut brouillon/publié, moyenne, rang, notes manquantes) | Générer, prévisualiser, publier | Module `reportcard` : état des bulletins | Cartes |
| **UX-RCP-02** `/enseignement/bulletins/generation` | Générer et prévisualiser | Panneau génération : classe, période, contrôles préalables (notes manquantes, coefficients, taux) ; file de génération (Job asynchrone) ; accès à l'aperçu | Lancer la génération, suivre l'état | Modules `assessment`/`reportcard` : contrôles, génération brouillons (PDF serveur) | 1 colonne |
| **UX-RCP-03** `/enseignement/bulletins/[bulletinId]` | Aperçu `RDC-REF-V1` (A4) | `PdfViewer` du **PDF réel** + panneau « Contrôles » (✓/! notes manquantes, coefficients, taux) + navigation précédent/suivant | Télécharger, imprimer, naviguer | Module `reportcard` : PDF stocké, accès signé | PDF paginé avec zoom ; contrôles repliés |
| **UX-RCP-04** `/enseignement/bulletins/publication` | Publier et notifier | Sélection par classe/période, compteur « prêts à publier », `ConfirmDialog` avec nombre, période et conséquences (verrouillage, notification) | Publier les bulletins prêts | Module `reportcard` : publication (snapshot, verrouillage), notification parents/élèves, audit | 1 colonne |
| **UX-RCP-05** `/enseignement/bulletins/[bulletinId]/avenant` | Produire un avenant / corriger | Formulaire motif + corrections demandées ; aperçu de l'avenant | Créer l'avenant | Module `reportcard` : avenant versionné, audit ; bulletin publié non modifiable autrement | 1 colonne |
| **UX-RCP-06** (P1) `/enseignement/bulletins/modele` | Paramètres du modèle et version | Paramètres du modèle, version `RDC-REF-V1`, aperçu | Enregistrer | Module `reportcard` : paramètres de modèle | 1 colonne |
| **UX-RCP-07** `/parent/enfants/[id]/bulletins` | Bulletin publié côté parent/élève | Liste des bulletins publiés (période, moyenne, rang) + `PdfViewer` | Consulter, télécharger | Module `reportcard` : bulletins publiés de l'enfant lié (portée vérifiée) | Visionneuse plein écran |

### F.10 Finances

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-FIN-01** `/finances` | Tableau de bord financier | 4 cartes KPI (encaissé, impayés, dépenses, solde caisse — avec période), graphique encaissements, liste priorités (taux à valider, échéances) ; sélecteur devise d'affichage | Changer de période/devise, ouvrir un rapport | Module `finance`/`reporting` : agrégats bi-devise, statuts calculés serveur | KPI 1–2 colonnes |
| **UX-FIN-02** `/finances/frais` | Gérer les frais et échéanciers | `DataTable` types de frais <-> niveaux/classes avec montants et échéanciers ; fiche frais | Créer/modifier, affecter | Module `finance` : barème de frais | Cartes |
| **UX-FIN-03** `/finances/factures` | Lister les factures | `DataTable` (n° , élève, classe, montant dû, payé, solde, statut, échéance) ; filtres statut/classe/période ; recherche | Ouvrir, filtrer, exporter | Module `finance` : factures paginées, statut serveur | Cartes |
| **UX-FIN-04** `/finances/factures/[id]` | Détail d'une facture | En-tête facture (statut, échéance, totaux) ; lignes ; historique des paiements et affectations ; bouton paiement | Enregistrer un paiement, télécharger un reçu, ouvrir l'élève | Module `finance` : facture, solde, paiements affectés | 1 colonne |
| **UX-FIN-05** `/finances/factures/generation` | Générer des factures en masse | Sélection classe/niveau + frais applicables, prévisualisation du nombre, file d'exécution | Générer (confirmation) | Module `finance` : génération idempotente, audit | 1 colonne |
| **UX-FIN-06** `/finances/paiements/nouveau` | Enregistrer un paiement | Sélecteur élève (combobox) ; factures à régler (cases + solde) ; montant + devise ; **taux appliqué en lecture seule avec date de validation** ; équivalent ; méthode ; référence ; payeur ; affectation et reste ; récapitulatif avant confirmation | Confirmer le paiement (bouton verrouillé pendant l'appel) | Module `finance` : validation du taux, contrôle solde/affectation, **enregistrement idempotent** (clé d'idempotence), reçu, audit, notification | 1 colonne ; récapitulatif collant |
| **UX-FIN-07** `/finances/recus/[id]` (et `/parent/enfants/[id]/frais/recus/[id]`) | Reçu et impression | Aperçu du reçu (n°, montant, devise, taux, méthode, date, payeur) + `PdfViewer` | Télécharger, imprimer | Module `finance` : reçu PDF, accès par permission | Visionneuse plein écran |
| **UX-FIN-08** `/finances/depenses` | Dépenses et justificatifs | `DataTable` dépenses (date, catégorie, montant, devise, justificatif) + formulaire de saisie avec `FileUploader` | Saisir, justifier, filtrer | Module `finance` : dépenses, pièces jointes | Cartes |
| **UX-FIN-09** `/finances/taux` | Gérer les taux USD/CDF | Liste des taux (valeur, date de validation, auteur, statut) + formulaire de saisie | Proposer/valider un taux | Module `finance` : taux versionnés ; un taux nouveau ne s'applique jamais aux opérations passées | 1 colonne |
| **UX-FIN-10** `/finances/impayes` | Suivre les impayés et relances | `DataTable` élèves/factures en retard, montants, ancienneté ; filtres classe/statut | Ouvrir la facture, déclencher une relance (si story correspondante le prévoit), exporter | Module `finance`/`notification` : statuts en retard calculés serveur | Cartes |
| **UX-FIN-11** (P1) `/finances/credits` | Crédits, remboursements, contre-écritures | Liste des opérations + dialogue motif obligatoire + écriture liée | Saisir un crédit/remboursement | Module `finance` : contre-écritures auditables | 1 colonne |
| **UX-FIN-12** (P1) `/finances/caisse` | Caisse et clôture de journée | Résumé de caisse par méthode (ouverture, mouvements, théorique vs compté, écart) | Saisir le comptage, clôturer | Module `finance` : clôture de caisse | 1 colonne |

### F.11 Notifications, documents et rapports

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-NTF-01** `/notifications` | Centre de notifications | Liste avec lu/non lu, filtres par type, lien direct vers l'entité ; cloche de la coque avec compteur | Marquer comme lu, ouvrir | Module `notification` : notifications du compte, pagination | Plein écran mobile |
| **UX-NTF-02** (P2, hors MVP) | Préférences de notification | — | — | — | — |
| **UX-NTF-03** (P1) `/administration/notifications/modeles` | Modèles de notification | Liste des modèles (français) + éditeur avec aperçu | Modifier, tester | Module `notification` : modèles | 1 colonne |
| **UX-DOC-01** `/documents` | Lister et rechercher les documents | `DataTable` (nom, type, entité liée, date, statut d'analyse) + recherche + filtres | Ouvrir, télécharger | Module `document` : documents accessibles à l'utilisateur | Cartes |
| **UX-DOC-02** `/documents/televersement` (dialog) | Téléverser et suivre l'analyse | `FileUploader` avec progression réelle et statut antivirus | Téléverser | Module `document` : upload S3, analyse, métadonnées | Plein écran mobile |
| **UX-DOC-03** `/documents/[id]` | Visualiseur sécurisé | `PdfViewer`/visionneuse d'image, métadonnées, avertissement si document sensible | Télécharger (URL signée courte) | Module `document` : accès signé, audit | Plein écran |
| **UX-RPT-01** `/rapports` | Bibliothèque de rapports | Cartes de rapports par domaine (effectifs, présences, résultats, financiers) avec description et période | Ouvrir un rapport | Module `reporting` : catalogue de rapports autorisés | 1 colonne |
| **UX-RPT-02** `/rapports/effectifs-presences-resultats` | Rapports direction | Onglets Effectifs / Présences / Résultats ; filtres niveau, classe, période ; KPI + graphiques + tableaux ; équivalent tabulaire des graphiques | Filtrer, exporter | Module `reporting` : vues lecture seule filtrées par tenant et portée | 1 colonne ; graphiques empilés |
| **UX-RPT-03** `/rapports/financiers` | Rapports financiers bi-devise | Sélecteur de devise d'affichage (USD/CDF/devise de référence, libellé clair) ; KPI, encaissements vs dépenses, impayés, par période/classe | Filtrer, exporter | Module `reporting`/`finance` : agrégats bi-devise, taux de référence affiché | 1 colonne |
| **UX-RPT-04** (P1) `/rapports/exports` | Suivi des exports | `DataTable` exports (rapport, format, demandeur, statut, expiration) + téléchargement (URL signée) | Télécharger, relancer | Module `reporting` : jobs asynchrones, URLs signées courtes | Cartes |

### F.12 Expérience parent / élève

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-PAR-01** `/parent` | Accueil parent et sélection d'enfant | Sélecteur d'enfant en tête (jamais un onglet par enfant) ; cartes : dernier bulletin (pourcentage, rang, consulter), absences du mois, prochain cours, situation financière (solde dû), dernières notifications | Changer d'enfant (rechargement complet), consulter | Modules `reportcard`, `attendance`, `timetable`, `finance` : données publiées/autorisées de l'enfant lié | 1 colonne ; sélecteur collant |
| **UX-PAR-02** `/parent/enfants/[id]/notes` | Notes et bulletins de l'enfant | Onglets Notes (par période/matière) et Bulletins (liste publiés → visionneuse) | Consulter, télécharger le PDF | Modules `assessment` (notes publiées uniquement) / `reportcard` | 1 colonne |
| **UX-PAR-03** `/parent/enfants/[id]/absences` | Absences et retards | Liste chronologique (date, créneau, statut icône+libellé, justifié ou non) + résumé mois | Filtrer par période | Module `attendance` : historique publié | 1 colonne |
| **UX-PAR-04** `/parent/enfants/[id]/emploi-du-temps` | Emploi du temps de l'enfant | Grille hebdomadaire → liste par jour | Naviguer | Module `timetable` : emploi du temps publié de la classe | Liste par jour < 768 px |
| **UX-PAR-05** `/parent/enfants/[id]/frais` | Situation financière et reçus | Cartes factures (montant dû, payé, solde, statut, échéance) ; liste des reçus ; **aucun paiement en ligne** | Consulter, télécharger un reçu | Module `finance` : factures et reçus de l'enfant (lecture seule) | 1 colonne |
| **UX-PAR-06** `/parent/enfants/[id]/documents` | Documents autorisés | Liste de documents publiés à la famille + visionneuse | Télécharger | Module `document` | 1 colonne |
| **UX-PAR-07** (P1) `/parent/profil` | Profil et consentements | Profil, consentements (version, date, retrait), préférences | Gérer | Module `iam`/`people` | 1 colonne |
| **UX-ELV-01…03** (P1) | Portail élève | Non prioritaire au MVP (UXQ-04) | — | — | — |

### F.13 Synchronisation et états transverses

| ID · Route web proposée | Objectif | Structure et composants | Actions principales | Données et interactions backend | Responsive |
|---|---|---|---|---|---|
| **UX-OFF-01…03** | Centre de synchronisation, conflit, bandeau hors ligne | **Mobile uniquement (Android/iOS)** — le web affiche un bandeau hors ligne et « Dernière mise à jour » (UX § 5.1) ; finance et paie indisponibles hors ligne | — | — | — |
| **UX-ERR-01** `/forbidden`, `not-found.tsx`, `error.tsx` | Pages 403 / 404 / 500 | 403 : rôle requis + contact direction ; 404 : neutre ; 500 : message générique + `request_id` copiable + réessayer | Retour à l'accueil, réessayer, copier la référence | Selon erreur | 1 colonne centrée |
| **UX-EMP-01** (intégré au `DataTable`/`EmptyState`) | États vides et premiers pas | `EmptyState` iconographique discret + message + action principale ; pour un nouvel établissement, renvoi vers l'assistant de configuration | Action principale du contexte | — | 1 colonne centrée |

### F.14 Routes et fichiers transverses (coque)

| Élément | Rôle |
|---|---|
| `(app)/layout.tsx` | Vérifie la session côté serveur, charge le tenant vérifié, permissions, année active ; rend `ContextBar`, `AppSidebar`, fil d'Ariane, `QueryProvider` |
| `(auth)/layout.tsx` | Carte centrée, logo, langue française, sans navigation applicative |
| `(platform)/layout.tsx` | Coque back-office SUPER_ADMIN séparée du métier tenant |
| `api/bff/[...chemin]/route.ts` | Proxy session → API : injecte le jeton, relaie `request_id`, pose/rafraîchit les cookies, vérifie CSRF |
| `lib/auth/require-permission.ts` | Garde serveur : redirige vers `/forbidden` (403) ou 404 selon la règle de non-fuite |
| `config/navigation.ts` | Sections, icônes, routes, permissions par section (§ E.1) |

---

## G. Qualité et bonnes pratiques

### G.1 Accessibilité (WCAG 2.1 AA — NFR-008, `ux-design.md` § 13.1)

Checklist opérationnelle par composant et par page :

- [ ] Structure sémantique : `<main>`, `<nav>`, `<header>`, titres hiérarchisés
      (`h1` unique), lien d'évitement « Aller au contenu ».
- [ ] Navigation clavier complète (Tab/Shift+Tab, Entrée, Échap, flèches) ;
      focus toujours visible (anneau 3 px, offset 2 px) ; pas de piège de focus.
- [ ] Formulaires : labels persistants liés, `aria-describedby` pour aide/erreur,
      `aria-invalid`, résumé d'erreurs focusable en tête, messages en français.
- [ ] Images : `alt` pertinent ou `alt=""` si décoratives ; icônes décoratives
      `aria-hidden="true"` ; actions à icône seule avec `aria-label`.
- [ ] Tableaux : `<caption>`, `th scope`, `aria-sort`, case « tout sélectionner ».
- [ ] Composants dynamiques : toast `aria-live`, modales Radix (focus piégé,
      restitution), accordéons `aria-expanded`, onglets `role="tablist"`.
- [ ] Informations jamais portées par la couleur seule (statuts icône + libellé).
- [ ] Graphiques : titre, description, tableau de données équivalent.
- [ ] Contrastes ≥ 4,5:1 (texte) et ≥ 3:1 (composants/focus) — vérifiés § A.2.
- [ ] Zoom 200 % et largeur 360 px sans perte de contenu ni défilement horizontal.
- [ ] `prefers-reduced-motion` respecté.
- [ ] Documents PDF : titre, langue (attribut `lang="fr"`), contenu essentiel
      aussi disponible en HTML.

### G.2 Performance (NFR-001…003, NFR-012)

- Composants serveur par défaut ; `"use client"` limité aux zones interactives.
- Budgets indicatifs (proposition, à mesurer en CI) : LCP < 2,5 s sur réseau
  lent, CLS < 0,1, INP < 200 ms ; JS initial de la coque < 200 Ko gzip.
- Listes paginées côté serveur (≤ 100 éléments par page) ; pas de chargement
  massif côté client.
- Squelettes au lieu de spinners plein écran ; `loading.tsx` par segment.
- Images `next/image`, formats modernes, dimensions explicites ; pas de police
  externe (pile système).
- Graphiques chargés à la demande (dynamic import) ; composants lourds
  (éditeurs, visionneuse PDF) hors du bundle initial.
- Cache TanStack Query avec `staleTime` adapté aux référentiels stables
  (classes, matières) ; invalidation ciblée après mutation.
- Aucune animation pendant la saisie de notes/présences.

### G.3 Réutilisation et maintenabilité

- Avant tout nouveau composant : vérifier § B.14 ; un composant réutilisable
  descend dans `components/patterns/` ; la duplication de 3 usages déclenche
  extraction.
- Zéro valeur de couleur/taille en dur : uniquement des classes tokenisées.
- Composants typés en TypeScript strict ; pas de `any` ; props minimales.
- Une page = un composant serveur fin qui compose des `features/<domaine>`.
- Tests de non-régression visuelle non imposés ; tests de comportement
  privilégiés (§ G.6).
- Chaque ajout d'écran ajoute sa route dans `config/navigation.ts` et sa route
  dans la matrice § F.

### G.4 Sécurité frontend (architecture § 13, A-11, EN-01-05)

- **Secrets** : aucun secret, clé ou token dans le dépôt, le code client, les
  variables `NEXT_PUBLIC_*` ou les logs. Les secrets d'exécution proviennent du
  gestionnaire d'environnement.
- **Session** : cookies `HttpOnly`, `Secure`, `SameSite=Lax` posés par le BFF ;
  aucun token en `localStorage`/`sessionStorage`/JS.
- **Tenant** : toujours issu de la session vérifiée ; un `tenant_id` client
  n'est jamais une autorité ; les vues parent vérifient la liaison validée.
- **CSRF** : jeton ou vérification d'origine sur toute mutation BFF ; les
  requêtes de lecture n'ont pas d'effet de bord.
- **En-têtes** (`next.config.ts`) : `Content-Security-Policy` stricte (pas de
  `unsafe-inline` en script ; `script-src 'self'` + nonces ; `frame-ancestors 'none'`),
  `Strict-Transport-Security`, `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: strict-origin-when-cross-origin`,
  `Permissions-Policy` minimale.
- **XSS** : pas de `dangerouslySetInnerHTML` sur du contenu utilisateur ; les
  liens externes en `rel="noopener noreferrer"`.
- **Permissions** : l'interface masque ce que l'utilisateur ne peut pas faire
  (navigation filtrée), mais **la sécurité repose sur le serveur** ; un accès
  direct à une URL interdite affiche 403.
- **Confidentialité** : aucune PII dans les URLs, les logs, les événements de
  mesure ou les titres de page ; données médicales masquées par défaut ;
  `Cache-Control: no-store` sur les réponses BFF contenant des données de
  session.
- **Step-up** : les actions sensibles affichent le dialogue § F (UX-AUTH-09) et
  transmettent l'élévation au BFF.
- **Fichiers** : téléversement avec contrôle de type/taille côté client et
  serveur ; affichage seulement après analyse antivirus.

### G.5 États chargement / erreur / succès

Chaque écran et composant asynchrone implémente les quatre états : chargement,
succès (données), vide, erreur — plus lecture seule et hors ligne le cas
échéant. Définition de terminé d'un écran (DoD UI) :

- [ ] Squelette ou état de chargement de la structure.
- [ ] État vide avec message et action.
- [ ] Erreur actionnable (message français, référence copiable).
- [ ] Succès : toast ou mise à jour visible (et reçu si paiement).
- [ ] Confirmation avant action destructive ou irréversible.
- [ ] Double soumission impossible.
- [ ] Responsive vérifié à 360, 768, 1024, 1280 et 1440 px.
- [ ] Clavier + lecteur d'écran vérifiés sur les parcours clés.
- [ ] Aucune couleur en dur ; tokens uniquement.

### G.6 Tests frontend

| Niveau | Outil | Contenu |
|---|---|---|
| Unitaire | **Vitest** | Helpers de formatage (§ B.4), schémas Zod (messages français), mapping erreurs → libellés, composants purs (`StatusBadge`, `MoneyField`) |
| Composants | **Vitest + Testing Library** | Chaque composant de `components/patterns/` : rendu des états (normal, erreur, désactivé, lecture seule, chargement), interactions clavier, rôles ARIA ; `Button` (chargement désactive), `FormField` (erreur liée), `DataTable` (tri, sélection, vue cartes), `ConfirmDialog` (focus piégé, Échap, restitution) |
| E2E | **Playwright** | Parcours critiques P0 (connexion, sélection tenant, saisie présences, saisie notes, encaissement, publication bulletins, assistant de configuration, navigation par rôle) ; vérification d'isolation visuelle (un tenant ne voit jamais les données d'un autre) ; tests mobile viewport 360 px |
| Accessibilité | **axe-core** (intégré Playwright/Vitest) | Audit automatisé sur chaque page clé en CI (US-19-05) ; zéro violation critique/sérieuse |
| Non requis au MVP | Tests de snapshot, régression visuelle | Non imposés ; privilégier les tests de comportement |

Règles : les tests n'utilisent jamais de données réelles d'élèves ; les
fixtures sont synthétiques ; chaque composant de `components/patterns/` et
chaque composant client de formulaire est couvert ; les tests E2E tournent
contre la stack locale (Docker Compose + API + web) ou staging.

### G.7 Compatibilité navigateurs (NFR-012)

- Deux dernières versions majeures de **Chrome, Firefox, Safari et Edge**.
- Le support de Safari impose de tester les combobox, dates et dialogues
  Radix sur WebKit (projet Playwright `webkit`).
- Pas d'API non supportée sans repli ; pas de préfixes propriétaires.
- Responsive à partir de 360 px ; aucun support d'Internet Explorer.

### G.8 Traçabilité

| Sujet du guide | Référence validée |
|---|---|
| Identité, palette, typographie, espacements | `ux-design.md` § 9.1–9.5 ; US-19-01 |
| Composants et états | `ux-design.md` § 9.6, § 10, § 11 ; US-19-04 |
| Coque et navigation par rôle | `ux-design.md` § 5.1–5.4 ; US-19-02/03 |
| Stack, BFF, RHF+Zod, TanStack Query | `architecture.md` § 12.1 ; ADR-008 |
| Inventaire des écrans | `ux-design.md` § 7 ; PRD FR-* |
| Microcopie et formats | `ux-design.md` § 12 |
| Accessibilité | `ux-design.md` § 13 ; NFR-008 ; US-19-05 |
| Responsive | `ux-design.md` § 9.5, § 14.3 ; NFR-012 |
| Sécurité frontend | `architecture.md` § 13, A-11 ; EN-01-05 |
| Tests et CI | `architecture.md` § 16.3 ; EN-01-02 |
