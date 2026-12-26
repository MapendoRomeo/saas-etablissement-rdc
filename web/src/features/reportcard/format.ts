import type { Bulletin, Instantane, StatutBulletin } from "./types";

export const TIRET = "—";

type Decimal = `${number}`;

/* Même arrondi que le PDF : dix décimales comparées, puis une seule affichée,
 * au plus proche. Les chaînes sont passées telles quelles à `Intl`, qui les lit
 * exactement ; converties en nombre, « 73.85 » donnerait 73,8 ici et 73,9 sur
 * le papier. */
const EXACT = new Intl.NumberFormat("en-US", {
  maximumFractionDigits: 10,
  useGrouping: false,
});
const UNE_DECIMALE = new Intl.NumberFormat("fr-FR", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
  useGrouping: false,
});
const COURT = new Intl.NumberFormat("fr-FR", {
  maximumFractionDigits: 10,
  useGrouping: false,
});

/** Un nombre du bulletin : une décimale, toujours écrite (« 8,0 »). */
export function uneDecimale(valeur: string | null | undefined): string {
  if (valeur === null || valeur === undefined) return TIRET;
  return UNE_DECIMALE.format(EXACT.format(valeur as Decimal) as Decimal);
}

/** Maximum ou coefficient : sans décimale inutile (« 40 », « 1,5 »). */
export function court(valeur: string): string {
  return COURT.format(valeur as Decimal);
}

export function pourcentage(valeur: string | null | undefined): string {
  return valeur === null || valeur === undefined
    ? TIRET
    : `${uneDecimale(valeur)} %`;
}

/** « 1re », « 1er », « 7e ». */
export function ordinal(rang: number, genre?: "M" | "F" | null): string {
  if (rang === 1) return genre === "F" ? "1re" : "1er";
  return `${rang}e`;
}

export function place(rang: number | null, effectif: number): string {
  return rang === null ? TIRET : `${ordinal(rang)} / ${effectif}`;
}

export const LIBELLES_STATUT: Record<StatutBulletin, string> = {
  draft: "Brouillon",
  generated: "À relire",
  reviewed: "Relu",
  published: "Publié",
  amended: "Remplacé",
};

export function incomplet(
  bulletin: Pick<Bulletin, "missing_marks" | "ungraded_subjects">,
): boolean {
  return bulletin.missing_marks > 0 || bulletin.ungraded_subjects > 0;
}

export function pluriel(
  nombre: number,
  singulier: string,
  multiple: string,
): string {
  return `${nombre} ${nombre > 1 ? multiple : singulier}`;
}

/** « 1 note manquante, 2 cours sans note ». */
export function manques(
  bulletin: Pick<Bulletin, "missing_marks" | "ungraded_subjects">,
): string {
  const parties = [];
  if (bulletin.missing_marks > 0) {
    parties.push(
      pluriel(bulletin.missing_marks, "note manquante", "notes manquantes"),
    );
  }
  if (bulletin.ungraded_subjects > 0) {
    parties.push(
      pluriel(bulletin.ungraded_subjects, "cours sans note", "cours sans note"),
    );
  }
  return parties.join(", ");
}

export function bulletins(nombre: number): string {
  return pluriel(nombre, "bulletin", "bulletins");
}

export function intitule(bulletin: {
  period: { name: string } | null;
}): string {
  return bulletin.period?.name ?? "Synthèse annuelle";
}

/**
 * Titre et texte des absences, comme au PDF. Un cours manqué n'est pas une journée
 * d'absence : une école qui n'appelle que ses cours lit « Cours manqués ».
 */
export function absences({
  absent,
  justified,
  late,
  calls,
  absent_lessons = 0,
  justified_lessons = 0,
}: Instantane["attendance"]): { titre: string; texte: string } {
  if (calls === 0) return { titre: "Absences", texte: "Non suivies" };
  const cours = absent_lessons + justified_lessons;
  const queDesCours = cours > 0 && cours === absent + justified;
  const compter = (qualite: string, nombre: number, part: number) => {
    const accord = `${queDesCours ? "" : "e"}${nombre > 1 ? "s" : ""}`;
    return `${nombre} ${qualite}${accord}${part > 0 && !queDesCours ? ` dont ${part} cours` : ""}`;
  };
  return {
    titre: queDesCours ? "Cours manqués" : "Absences",
    texte: [
      compter("justifié", justified, justified_lessons),
      compter("non justifié", absent, absent_lessons),
      pluriel(late, "retard", "retards"),
    ].join(", "),
  };
}

export const REGLES_ANNUELLES = {
  annual_weighted_percentage: {
    libelle: "Pourcentage pondéré annuel",
    aide: "Tous les points de l'année sur tous les maxima, coefficients compris. Règle de référence.",
  },
  average_semester_percentages: {
    libelle: "Moyenne des parties de l'année",
    aide: "Moyenne simple des pourcentages de chaque semestre ou trimestre.",
  },
} as const;
