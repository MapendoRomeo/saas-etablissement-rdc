import { formatDecimal, parseLocalizedNumber } from "@/lib/format";
import type { NatureCategorie } from "@/features/assessment/types";

export const LIBELLES_NATURE: Record<NatureCategorie, string> = {
  continuous: "Travaux journaliers",
  exam: "Examen",
  remedial: "Repêchage",
};

/** « 1 élève », « 28 élèves ». */
export function compter(nombre: number, singulier: string, pluriel?: string) {
  return `${nombre} ${nombre > 1 ? (pluriel ?? `${singulier}s`) : singulier}`;
}

/** Décimal de l'API → texte d'un champ de saisie : « 12.50 » → « 12,5 ». */
export function enChamp(valeur: string | null | undefined): string {
  if (valeur === null || valeur === undefined || valeur === "") return "";
  return String(Number(valeur)).replace(".", ",");
}

/** Texte d'un champ → décimal de l'API : « 12,5 » → « 12.5 ». */
export function enDecimal(texte: string): string {
  return texte.replace(/\s/g, "").replace(",", ".");
}

/** Pourcentage déjà arrondi par l'API : « 73.9 » → « 73,9 % ». */
export function pourcentage(valeur: string | null): string {
  if (valeur === null) return "—";
  return `${new Intl.NumberFormat("fr-FR", {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(Number(valeur))} %`;
}

export type Saisie =
  | { type: "vide" }
  | { type: "absent" }
  | { type: "note"; valeur: string }
  | { type: "invalide"; message: string };

/**
 * Lit une cellule de note : « A » pour absent, une valeur de 0 au maximum avec
 * deux décimales au plus, ou rien.
 */
export function lireSaisie(texte: string, maximum: number): Saisie {
  const nettoye = texte.trim();
  if (nettoye === "") return { type: "vide" };
  if (/^a(bs(ent)?)?$/i.test(nettoye)) return { type: "absent" };
  const valeur = parseLocalizedNumber(nettoye);
  if (valeur === null) {
    return {
      type: "invalide",
      message: `Saisissez une note de 0 à ${formatDecimal(maximum)}, ou A pour absent.`,
    };
  }
  if (valeur < 0 || valeur > maximum) {
    return {
      type: "invalide",
      message: `La note doit être comprise entre 0 et ${formatDecimal(maximum)}.`,
    };
  }
  const decimales = enDecimal(nettoye).split(".")[1] ?? "";
  if (decimales.replace(/0+$/, "").length > 2) {
    return { type: "invalide", message: "Deux décimales au plus." };
  }
  return { type: "note", valeur: enDecimal(nettoye) };
}

/** Deux décimaux égaux, quelle que soit leur écriture (« 12.50 », « 12.5 »). */
export function memeDecimal(a: string | null, b: string | null): boolean {
  if (a === null || b === null) return a === b;
  return Number(a) === Number(b);
}
