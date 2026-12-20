/**
 * Portées contextuelles des rôles personnalisés (US-03-03, FR-IAM-008,
 * FR-IAM-014) : types de cibles, libellés français et validation de forme.
 *
 * Module pur partagé par le client (`@/lib/api/roles`) et le BFF
 * (`@/lib/auth/bff-roles-personnalises`). Une liste vide signifie
 * « Établissement » ; sinon chaque cible précise un type parmi les six
 * autorisés et un identifiant facultatif (sans identifiant, tout le type est
 * couvert).
 */

export const TYPES_PORTEE = [
  "school",
  "campus",
  "education_level",
  "grade",
  "section",
  "class",
] as const;

export type TypePortee = (typeof TYPES_PORTEE)[number];

/** Cible de portée transmise par l'API (`id` `null` = tout le type). */
export type PorteeRole = {
  type: TypePortee;
  id: string | null;
};

export const LIBELLES_TYPE_PORTEE: Record<TypePortee, string> = {
  school: "École",
  campus: "Campus",
  education_level: "Niveau",
  grade: "Grade",
  section: "Section",
  class: "Classe",
};

const FORMAT_UUID =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function estTypePortee(valeur: unknown): valeur is TypePortee {
  return (
    typeof valeur === "string" &&
    (TYPES_PORTEE as readonly string[]).includes(valeur)
  );
}

export function estIdentifiantUuid(valeur: string): boolean {
  return FORMAT_UUID.test(valeur);
}

/** Trie les portées selon l'ordre canonique des types puis de l'identifiant. */
export function trierPortees(portees: PorteeRole[]): PorteeRole[] {
  return [...portees].sort((a, b) => {
    const parType =
      TYPES_PORTEE.indexOf(a.type) - TYPES_PORTEE.indexOf(b.type);
    if (parType !== 0) return parType;
    return (a.id ?? "").localeCompare(b.id ?? "");
  });
}

/**
 * Valide et normalise une liste de portées provenant d'une réponse API :
 * tableau de `{ type, id }` (`id` nul ou UUID), types autorisés, sans
 * doublon. Retourne `null` si la forme diffère.
 */
export function normaliserPortees(valeur: unknown): PorteeRole[] | null {
  if (!Array.isArray(valeur)) return null;
  const portees: PorteeRole[] = [];
  const vues = new Set<string>();
  for (const element of valeur) {
    if (typeof element !== "object" || element === null) return null;
    const brut = element as Record<string, unknown>;
    if (!estTypePortee(brut.type)) return null;
    let id: string | null;
    if (brut.id === null || brut.id === undefined) {
      id = null;
    } else if (typeof brut.id === "string" && estIdentifiantUuid(brut.id)) {
      id = brut.id;
    } else {
      return null;
    }
    const cle = `${brut.type}:${id ?? ""}`;
    if (vues.has(cle)) return null;
    vues.add(cle);
    portees.push({ type: brut.type, id });
  }
  return trierPortees(portees);
}

/** Libellé français d'une cible : « Grade » ou « Campus (uuid) ». */
export function libellePortee(portee: PorteeRole): string {
  const libelle = LIBELLES_TYPE_PORTEE[portee.type];
  return portee.id ? `${libelle} (${portee.id})` : libelle;
}

/** Résumé humain de la portée d'un rôle : « Établissement » ou cibles. */
export function decrirePortee(scopes: PorteeRole[]): string {
  if (scopes.length === 0) return "Établissement";
  return trierPortees(scopes).map(libellePortee).join(", ");
}
