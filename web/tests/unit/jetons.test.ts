// @vitest-environment node
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { cn } from "@/lib/utils";

/**
 * L'apparence s'écrit à un seul endroit, `src/app/globals.css` (US-19-01). Les
 * sources sont relues ici : une valeur visuelle écrite ailleurs fait échouer la
 * CI, avec son fichier et sa ligne.
 */

const SRC = path.resolve(process.cwd(), "src");
const FEUILLE = "app/globals.css";

const lire = (fichier: string) =>
  readFileSync(path.join(SRC, fichier), "utf8").replaceAll("\r\n", "\n");

/** Chaque source, ligne par ligne. */
const SOURCES = readdirSync(SRC, { recursive: true, encoding: "utf8" })
  .map((nom) => nom.replaceAll("\\", "/"))
  .filter((nom) => /\.(tsx?|css|svg)$/.test(nom) && nom !== FEUILLE)
  .map((nom) => ({ nom, lignes: lire(nom).split("\n") }));

const COULEUR =
  /(?<!&)#(?:[\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/gi;

/** Noms de couleurs les plus courants de CSS ; aucun n'est un mot français. */
const NOMMEE =
  /(?<![a-z-])(?:white|black|silver|gr[ae]y|red|pink|yellow|green|blue|purple)(?![a-z-])/gi;

/** Utilitaires Tailwind qui posent une couleur. */
const PEINTURE =
  "(?:bg|text|border(?:-[xytrbles])?|divide|outline|ring|ring-offset|inset-ring|shadow|inset-shadow|drop-shadow|text-shadow|fill|stroke|from|via|to|accent|caret|decoration|placeholder)";

/** Chaque règle, avec ce qu'elle doit reconnaître : un motif cassé se verrait. */
const INTERDITS: { quoi: string; motif: RegExp; exemples: string[] }[] = [
  {
    quoi: "une couleur chiffrée",
    motif: COULEUR,
    exemples: ["#fff", "bg-[#0f5c6e]", "rgb(0 0 0)", "hsl(0 0% 0%)", "oklch(0.5 0.1 20)"],
  },
  {
    quoi: "une couleur nommée",
    motif:
      /\b(?:color|background|fill|stroke|[a-z]+Color)["']?\s*[:=]\s*\{?["'`](?!#|var\(--|none\b|inherit\b|currentcolor\b|transparent\b|url\()[^"'`]*/gi,
    exemples: ['fill="white"', 'style={{ color: "red" }}', "borderColor: 'gray'"],
  },
  {
    quoi: "une couleur nommée entre crochets, dans une condition ou un dégradé",
    motif: new RegExp(`${NOMMEE.source}|\\b${PEINTURE}-\\[[a-z]+\\]`, "gi"),
    exemples: ["bg-[white]", "text-[tomato]", 'color: choisi ? "white" : teinte', "linear-gradient(red, blue)"],
  },
  {
    quoi: "une couleur de la palette Tailwind",
    motif: new RegExp(
      `\\b${PEINTURE}-(?:white|black|[a-z]+-(?:50|[1-9]00|950))\\b`,
      "g",
    ),
    exemples: ["bg-white", "hover:bg-white/50", "text-black", "bg-red-500", "border-t-gray-200"],
  },
  {
    quoi: "une taille de texte, un interligne ou une approche",
    motif:
      /\b(?:text|leading|tracking|font)-\[[^\]]*\d[^\]]*\]|\btext-(?:xs|sm|base|lg|[2-9]?xl)\b|\btext-[\w-]+\/\[|\b(?:fontSize|lineHeight|letterSpacing)["']?\s*[:=]/g,
    exemples: ["text-[11px]", "md:text-[clamp(1rem,2vw,3rem)]", "leading-[1.1]", "text-sm", "text-small/[18px]", "fontSize: 12", "fontSize={12}"],
  },
  {
    quoi: "un espacement hors de l'échelle",
    motif: /\b(?:[pm][xytrbles]?|gap(?:-[xy])?|space-[xy])-\[[^\]]*\d[^\]]*\]/g,
    exemples: ["p-[13px]", "-mt-[3px]", "gap-x-[7px]"],
  },
  {
    quoi: "un rayon",
    motif:
      /\brounded(?![\w-])|\brounded(?:-[a-z]{1,2})?-(?:\[[^\]]*\]|(?:xs|[2-4]xl)\b)|\bborder\w*Radius["']?\s*:|-radius["']:\s*["'`]\d[^"'`]*/g,
    exemples: ["rounded-[7px]", "rounded-t-[5px]", "rounded-2xl", "rounded", "borderTopLeftRadius: 4", '"--border-radius": "26px"'],
  },
  {
    quoi: "une ombre",
    motif:
      /(?<![\w-])shadow(?![\w-])|\b(?:shadow|drop-shadow|text-shadow)-(?:\[[^\]]*\]|(?:2xs|xs|sm|md|lg|xl|2xl|inner)\b)|\b(?:boxShadow|textShadow)["']?:/g,
    exemples: ["shadow-[0_1px_2px_red]", "hover:shadow-lg", "shadow", "boxShadow: ombre"],
  },
  {
    quoi: "une propriété visuelle entre crochets",
    motif:
      /\[(?:color|background|fill|stroke|font-size|line-height|letter-spacing|border-radius|box-shadow|padding|margin|gap)[a-z-]*:/g,
    exemples: ["[color:red]", "[background-image:none]", "[font-size:11px]"],
  },
];

/** Ce que les composants écrivent chaque jour, et qui doit passer. */
const PERMIS = [
  "bg-rose text-encre-rose hover:bg-survol/55 fill-rose border-bordure-champ",
  "text-body-lg text-etiquette leading-none tracking-tight font-semibold",
  "text-[length:inherit] rounded-full rounded-t-lg rounded-case shadow-posee",
  "-mt-1.5 px-3.5 gap-0.75 duration-200 grid-cols-[minmax(0,1fr)_17rem]",
  'href="#contenu" fill="none" stroke="currentColor" &#160; [scrollbar-width:none]',
];

/** Les seules valeurs écrites hors de la feuille de style, et pourquoi. */
const EXCEPTIONS: Record<string, { valeurs: readonly string[]; raison: string }> = {
  "app/layout.tsx": {
    valeurs: ["#cfe6ea", "#12323a"],
    raison:
      "couleur de l'onglet : le navigateur la lit dans une balise, sans la feuille de style ; comparée plus bas à la couverture",
  },
  "app/icon.svg": {
    valeurs: ["#0f5c6e", "#f4f1e6", "#ffd873", "#eeb93f", "#ffffff"],
    raison: "icône de l'onglet : un dessin affiché hors de la page",
  },
  "features/auth/dessins.tsx": {
    valeurs: ["fontSize="],
    raison:
      "chiffres tracés dans un dessin : leur taille est dans l'unité du dessin, qui grandit avec l'écran",
  },
  "features/eleves/recadrage.ts": {
    valeurs: ["white"],
    raison: "fond d'une photo transparente avant son envoi en JPEG : une image, pas l'écran",
  },
  "features/finance/montants.tsx": {
    valeurs: ["fontSize:"],
    raison:
      "taille calculée d'après la longueur du montant : aucun jeton ne peut la connaître",
  },
};

/** Fonds à l'encre où rien ne prend le focus. */
const ENCRE_SANS_COMMANDE = [
  "components/shell/menu-compte.tsx", // les initiales ; le contour entoure leur bouton
  "features/attendance/cours-du-jour.tsx", // l'heure en cours
  "features/reporting/graphique-rapport.tsx", // une colonne
  "features/tenant/frise.tsx", // un dessin
  "features/timetable/grille-semaine.tsx", // l'heure en cours
];

/** Lieux d'un motif interdit : « fichier:ligne valeur ». */
function releve(motif: RegExp): string[] {
  return SOURCES.flatMap(({ nom, lignes }) =>
    lignes.flatMap((ligne, rang) =>
      [...ligne.matchAll(motif)]
        .filter(([valeur]) => !EXCEPTIONS[nom]?.valeurs.includes(valeur))
        .map(([valeur]) => `${nom}:${rang + 1} ${valeur}`),
    ),
  );
}

/* ------------------------------------------------------------------ */
/* Jetons lus dans la feuille de style                                 */
/* ------------------------------------------------------------------ */

const CSS = lire(FEUILLE).replace(/\/\*[\s\S]*?\*\//g, "");

type Jetons = Record<string, string>;

/** Jetons posés par la première règle de ce sélecteur. */
function regle(selecteur: string): Jetons {
  const debut = CSS.indexOf(`${selecteur} {`);
  const corps = CSS.slice(CSS.indexOf("{", debut) + 1, CSS.indexOf("}", debut));
  return Object.fromEntries(
    corps
      .split(";")
      .map((declaration) => /--([\w-]+):\s*([\s\S]+)/.exec(declaration))
      .filter((trouve) => trouve !== null)
      .map(([, nom, valeur]) => [nom!, valeur!.replace(/\s+/g, " ").trim()]),
  );
}

const CLAIR = regle(":root");
const SOMBRE_CHOISI = regle(':root[data-theme="sombre"]');
const THEMES: [string, Jetons][] = [
  ["en clair", CLAIR],
  ["en sombre", { ...CLAIR, ...SOMBRE_CHOISI }],
];

/** Valeur d'un jeton, en suivant ses renvois à d'autres jetons. */
function valeurDe(jetons: Jetons, nom: string): string {
  const valeur = jetons[nom];
  if (valeur === undefined) throw new Error(`Jeton inconnu : ${nom}`);
  const renvoi = /^var\(--([\w-]+)\)$/.exec(valeur);
  return renvoi ? valeurDe(jetons, renvoi[1]!) : valeur;
}

/** Contraste WCAG 2 entre deux jetons opaques. */
function contraste(jetons: Jetons, a: string, b: string): number {
  const [clair, fonce] = [a, b]
    .map((nom) => {
      const [r, v, b] = valeurDe(jetons, nom)
        .match(/[\da-f]{2}/gi)!
        .map((paire) => parseInt(paire, 16) / 255)
        .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r! + 0.7152 * v! + 0.0722 * b!;
    })
    .sort((x, y) => y - x);
  return (clair! + 0.05) / (fonce! + 0.05);
}

/** Couples sous le minimum : « texte-3 sur selection : 4,2 ». */
function tropFaibles(
  jetons: Jetons,
  minimum: number,
  couples: Record<string, readonly string[]>,
): string[] {
  return Object.entries(couples).flatMap(([dessus, fonds]) =>
    fonds
      .map((fond) => ({ fond, mesure: contraste(jetons, dessus, fond) }))
      .filter(({ mesure }) => mesure < minimum)
      .map(({ fond, mesure }) => `${dessus} sur ${fond} : ${mesure.toFixed(2)}`),
  );
}

const APLATS = ["menthe", "ciel", "lilas", "rose", "beurre", "peche", "sauge", "brume"];
const COUVERTURES = ["sarcelle", ...APLATS.filter((nom) => nom !== "sauge")];
const FEUILLES = ["fond", "eleve", "structure", "survol", "selection"];
const ETATS = ["succes", "alerte", "danger", "info"];

describe("valeurs visuelles", () => {
  it.each(INTERDITS)(
    "refuse, hors de la feuille de style : $quoi",
    ({ motif, exemples }) => {
      for (const exemple of exemples) {
        expect(exemple.search(motif), exemple).toBeGreaterThanOrEqual(0);
      }
      expect(releve(motif)).toEqual([]);
    },
  );

  it("laisse passer les jetons et la mise en page", () => {
    for (const classes of PERMIS) {
      for (const { quoi, motif } of INTERDITS) {
        expect(classes.match(motif), `${quoi} : ${classes}`).toBeNull();
      }
    }
  });

  it("n'admet que des exceptions nommées, justifiées et encore utiles", () => {
    for (const [fichier, { valeurs, raison }] of Object.entries(EXCEPTIONS)) {
      expect(raison, fichier).not.toBe("");
      for (const valeur of valeurs) {
        expect(lire(fichier), fichier).toContain(valeur);
      }
    }
  });

  it("la feuille de style ne donne une couleur qu'à un jeton", () => {
    const ailleurs = CSS.split(/[;{}]/)
      .map((declaration) => declaration.trim())
      .filter((d) => [COULEUR, NOMMEE].some((motif) => d.search(motif) >= 0))
      .filter((d) => !/^--[\w-]+:/.test(d));
    expect(ailleurs).toEqual([]);
  });

  it("ferme les échelles livrées par Tailwind", () => {
    for (const echelle of ["color", "text", "radius", "shadow"]) {
      expect(CSS).toContain(`--${echelle}-*: initial;`);
    }
  });

  it("l'onglet du navigateur prend la couleur de la couverture", () => {
    const source = lire("app/layout.tsx");
    const couleurs = [...source.matchAll(/scheme: (\w+)\)", color: "([^"]+)"/g)];
    expect(couleurs.map(([, theme, couleur]) => [theme, couleur])).toEqual([
      ["light", CLAIR.sarcelle],
      ["dark", SOMBRE_CHOISI.sarcelle],
    ]);
  });

  it("une taille de texte reste quand une couleur la suit", () => {
    const tailles = [...CSS.matchAll(/--text-([a-z]+(?:-[a-z]+)*):/g)].map(
      ([, nom]) => `text-${nom}`,
    );
    expect(tailles).toContain("text-etiquette");
    for (const taille of tailles) {
      expect(cn(taille, "text-danger")).toBe(`${taille} text-danger`);
      expect(cn("text-body", taille)).toBe(taille);
    }
  });

  it("une commande posée sur l'encre a un contour de focus clair", () => {
    // Celui des autres, `action`, n'y donne que 2,1 pour 1.
    const sansContour = SOURCES.filter(({ lignes }) => {
      const source = lignes.join("\n");
      return (
        /\bbg-encre(?![\w-])/.test(source) && !source.includes("outline-sur-encre")
      );
    });
    expect(sansContour.map(({ nom }) => nom).sort()).toEqual(ENCRE_SANS_COMMANDE);
  });
});

describe("clair et sombre", () => {
  it("le sombre choisi et celui de l'appareil sont les mêmes", () => {
    expect(SOMBRE_CHOISI).toEqual(regle(':root:not([data-theme="clair"])'));
  });

  it("chaque couleur a sa valeur sombre, sauf les blancs qui le restent", () => {
    const sansSombre = Object.keys(CLAIR).filter(
      (nom) =>
        CLAIR[nom]!.search(COULEUR) >= 0 && SOMBRE_CHOISI[nom] === undefined,
    );
    expect(sansSombre).toEqual(["sur-bouton", "papier", "pouce"]);
  });

  it("chaque couleur offerte aux composants existe", () => {
    const offertes = [...CSS.matchAll(/--color-[\w-]+: var\(--([\w-]+)\)/g)];
    expect(offertes.length).toBeGreaterThan(40);
    for (const [, nom] of offertes) {
      expect(valeurDe(CLAIR, nom!), nom).toMatch(/^(#|rgb)/);
    }
  });
});

describe.each(THEMES)("contrastes %s", (_, jetons) => {
  it("les textes se lisent sur chacun de leurs fonds (4,5 pour 1)", () => {
    expect(
      tropFaibles(jetons, 4.5, {
        "texte-1": [...FEUILLES, ...COUVERTURES],
        "texte-2": [...FEUILLES, ...COUVERTURES],
        "texte-3": FEUILLES,
        action: FEUILLES,
        "sur-bouton": ["bouton", "bouton-survol", "bouton-danger"],
        "sur-encre": ["encre"],
        "sur-selection": ["selection"],
        "encre-sarcelle": ["sarcelle"],
      }),
    ).toEqual([]);
    for (const nom of APLATS) {
      expect(tropFaibles(jetons, 4.5, { [`encre-${nom}`]: [nom] })).toEqual([]);
    }
    for (const nom of ETATS) {
      expect(tropFaibles(jetons, 4.5, { [nom]: [`${nom}-fond`, "fond"] })).toEqual([]);
    }
  });

  it("les commandes se distinguent de leur fond (3 pour 1)", () => {
    expect(
      tropFaibles(jetons, 3, {
        "bordure-champ": ["fond", "eleve"],
        bouton: ["fond", "eleve"],
        pouce: ["bouton", "bordure-champ"],
        // Contour de focus : autour d'un bouton de la feuille ou de la couverture.
        action: [...FEUILLES, ...COUVERTURES],
      }),
    ).toEqual([]);
  });

  it("l'option active se voit sur chacun de ses fonds (3 pour 1)", () => {
    const [, trait] = /@utility trait-actif[\s\S]*?solid var\(--([\w-]+)\)/.exec(CSS)!;
    expect(
      tropFaibles(jetons, 3, {
        // Le fond pâle de l'option, ou celui de l'option déjà choisie.
        [trait!]: ["survol", "selection"],
        // Une entrée qui détruit : son trait et son fond sont rouges.
        danger: ["danger-fond"],
      }),
    ).toEqual([]);
  });
});
