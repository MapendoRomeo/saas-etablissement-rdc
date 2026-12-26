/**
 * Règles des classes (`GET /academics/class-settings`) et nom qui en découle, pour le
 * montrer avant d'enregistrer. Le serveur compose et décide :
 * `backend/crates/module-academic/src/modeles.rs`.
 */

export type MorceauAnnee = "grade" | "grade_full" | "grade_short" | "grade_code";
export type MorceauSection = "section" | "section_code";
export type Morceau = MorceauAnnee | MorceauSection | "parallel";
export type Separateur = "space" | "dash" | "none";
export type RegleCapacite = "warn" | "block";

export type ReglesClasses = {
  name_parts: Morceau[];
  name_separator: Separateur;
  capacity_policy: RegleCapacite;
  /** `0` tant que l'école n'a rien réglé. */
  version: number;
};

type Nommable = { name: string; code: string };

const SEPARATEURS: Record<Separateur, string> = {
  space: " ",
  dash: "-",
  none: "",
};

/** « 1re humanités » → « 1re » ; « Terminale » reste entière. */
export function rangAnnee(nom: string): string {
  const [premier = nom] = nom.trim().split(/\s+/);
  return /^[0-9]/.test(premier) ? premier : nom;
}

export function composerNom(
  modele: Pick<ReglesClasses, "name_parts" | "name_separator">,
  classe: { annee: Nommable; section: Nommable | null; parallele: string },
): string {
  const { annee, section, parallele } = classe;
  // « 1re humanités » : le rang suffit quand la section dit le reste.
  const sectionDite =
    section !== null &&
    modele.name_parts.some((m) => m === "section" || m === "section_code");
  const textes: Record<Morceau, string | undefined> = {
    grade: sectionDite ? rangAnnee(annee.name) : annee.name,
    grade_full: annee.name,
    grade_short: rangAnnee(annee.name),
    grade_code: annee.code,
    section: section?.name,
    section_code: section?.code,
    parallel: parallele,
  };
  return modele.name_parts
    .map((morceau) => textes[morceau])
    .filter(Boolean)
    .join(SEPARATEURS[modele.name_separator]);
}
