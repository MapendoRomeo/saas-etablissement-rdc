/** Libellés et formats de l'espace famille : mots simples, formats UX § 12.3. */

import { formatDecimal, formatPercent } from "@/lib/format";
import type { TypeBulletin } from "@/features/famille/types";

/** « 2 absences », « 1 absence ». */
export function compter(nombre: number, singulier: string, pluriel = `${singulier}s`) {
  return `${nombre} ${nombre > 1 ? pluriel : singulier}`;
}

/** Bulletins, absences et factures changent peu : évite de tout relire. */
export const FRAICHEUR = 5 * 60_000;

const JOURS = [
  "Lundi",
  "Mardi",
  "Mercredi",
  "Jeudi",
  "Vendredi",
  "Samedi",
  "Dimanche",
];

export const nomDuJour = (jour: number) => JOURS[jour - 1] ?? "";

/** « 3e sur 28 » ; le rang seul n'a pas de sens. */
export function formatRang(rang: number | null, effectif: number): string | null {
  if (rang === null) return null;
  return `${rang === 1 ? "1er" : `${rang}e`} sur ${effectif}`;
}

export const formatPourcentage = (valeur: string) => formatPercent(Number(valeur));

/** « 14,5 / 20 » : l'espace insécable garde la note sur une ligne. */
export const formatNote = (note: string, maximum: string) =>
  `${formatDecimal(note)}\u00a0/\u00a0${formatDecimal(maximum)}`;

export function titreBulletin(bulletin: {
  type: TypeBulletin;
  period: { name: string } | null;
}): string {
  return bulletin.period?.name ?? "Bulletin annuel";
}

/** Une date d'API (`AAAA-MM-JJ`) désigne un jour, sans heure ni fuseau. */
const date = (options: Intl.DateTimeFormatOptions) => {
  const format = new Intl.DateTimeFormat("fr-FR", {
    timeZone: "UTC",
    ...options,
  });
  return (jour: string) => {
    const texte = format.format(new Date(`${jour}T00:00:00Z`));
    return texte.charAt(0).toUpperCase() + texte.slice(1);
  };
};

/** « Lundi 5 octobre 2026 » */
export const formatJour = date({
  weekday: "long",
  day: "numeric",
  month: "long",
  year: "numeric",
});

/** « 5 octobre 2026 » */
export const formatDateSimple = date({
  day: "numeric",
  month: "long",
  year: "numeric",
});

/** Nom de fichier sûr : « bulletin-periode-1 ». */
export function nomFichier(...morceaux: string[]): string {
  return morceaux
    .join(" ")
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}
