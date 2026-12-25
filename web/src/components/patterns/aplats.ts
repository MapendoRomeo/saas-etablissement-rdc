/**
 * Aplats de couleur (direction artistique § 3). Un aplat dit de quoi l'on
 * parle : une matière, une rubrique, une personne. Jamais un état : les états
 * ont leurs propres couleurs, toujours avec un mot.
 */
export const APLATS = {
  menthe: "bg-menthe text-encre-menthe",
  ciel: "bg-ciel text-encre-ciel",
  lilas: "bg-lilas text-encre-lilas",
  rose: "bg-rose text-encre-rose",
  beurre: "bg-beurre text-encre-beurre",
  peche: "bg-peche text-encre-peche",
  sauge: "bg-sauge text-encre-sauge",
  brume: "bg-brume text-encre-brume",
} as const;

export type Aplat = keyof typeof APLATS;

const SUITE: readonly Aplat[] = [
  "menthe",
  "ciel",
  "lilas",
  "rose",
  "beurre",
  "peche",
  "sauge",
];

/** Couleur stable d'une clé : la même personne garde la sienne partout. */
export function aplatDe(cle: string): Aplat {
  let somme = 0;
  for (const caractere of cle) {
    somme = (somme * 31 + caractere.codePointAt(0)!) % 1_000_003;
  }
  return SUITE[somme % SUITE.length]!;
}

/* Comme les protège-cahiers : une famille de matières, une couleur. L'ordre
 * compte, la première expression reconnue l'emporte. */
const MATIERES: readonly (readonly [RegExp, Aplat])[] = [
  [/math|algebre|geometrie|calcul|arithm|statist|mesure|grandeur/, "ciel"],
  [/franc|lecture|ecriture|orthograph|grammaire|redaction|latin/, "rose"],
  [/angl|swahili|lingala|kikongo|tshiluba|langue|vocabul/, "peche"],
  [/phys|chim|electr|mecan|techno|dessin tech|machine|atelier/, "lilas"],
  [/bio|zoolog|botan|anatom|science|sante|agri|environ|micro/, "menthe"],
  [/hist|geo|civ|philo|socio|econom|compta|commerce|droit/, "beurre"],
  [/sport|gymn|physique|music|art|chant|dessin|travail manuel|jeu/, "sauge"],
];

/** Couleur d'une matière, la même à l'emploi du temps, aux notes, au bulletin. */
export function aplatMatiere(nom: string): Aplat {
  const simple = nom
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
  // « Éducation physique » est un sport, pas de la physique.
  if (/education physique/.test(simple)) return "sauge";
  return MATIERES.find(([motif]) => motif.test(simple))?.[1] ?? aplatDe(simple);
}
