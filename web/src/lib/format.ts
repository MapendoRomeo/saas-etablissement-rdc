/**
 * Formats officiels (ux-design.md § 12.3, guide frontend § B.4).
 * Fuseau d'affichage : Africa/Kinshasa. Langue : français.
 */

export type Currency = "USD" | "CDF";

const TZ = "Africa/Kinshasa";

export const formatDate = (d: Date | string) =>
  new Intl.DateTimeFormat("fr-FR", {
    timeZone: TZ,
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
  }).format(new Date(d));

export const formatLongDate = (d: Date | string) =>
  new Intl.DateTimeFormat("fr-FR", {
    timeZone: TZ,
    day: "numeric",
    month: "long",
    year: "numeric",
  }).format(new Date(d));

export const formatTime = (d: Date | string) =>
  new Intl.DateTimeFormat("fr-FR", {
    timeZone: TZ,
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(d));

export const formatAmount = (value: string | number, currency: Currency) =>
  `${new Intl.NumberFormat("fr-FR", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(Number(value))} ${currency}`;

export const formatPercent = (value: number) =>
  `${new Intl.NumberFormat("fr-FR", {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(value)} %`;

export const formatGrade = (value: number, max = 20) =>
  `${new Intl.NumberFormat("fr-FR", {
    maximumFractionDigits: 2,
  }).format(value)} / ${max}`;

/**
 * Lit une saisie numérique localisée : accepte `,` et `.` comme séparateur
 * décimal et ignore les espaces (ex. « 1 200,00 » → 1200).
 * Retourne `null` si la saisie n'est pas un nombre valide.
 */
export function parseLocalizedNumber(raw: string): number | null {
  const normalized = raw.trim().replace(/\s/g, "").replace(",", ".");
  if (!/^-?\d+(\.\d+)?$/.test(normalized)) return null;
  const value = Number(normalized);
  return Number.isFinite(value) ? value : null;
}

/** Message d'erreur d'une note hors barème, sinon `null` (UX § 12.2). */
export function getGradeError(value: string, max = 20): string | null {
  if (value.trim() === "") return null;
  const grade = parseLocalizedNumber(value);
  if (grade === null || grade < 0 || grade > max) {
    return `La note doit être comprise entre 0 et ${max}.`;
  }
  return null;
}

/** Message d'erreur si la date de fin n'est pas postérieure à la date de début. */
export function getDateRangeError(
  start: string | null | undefined,
  end: string | null | undefined,
): string | null {
  if (!start || !end) return null;
  const startTime = Date.parse(start);
  const endTime = Date.parse(end);
  if (Number.isNaN(startTime) || Number.isNaN(endTime)) return null;
  return endTime > startTime
    ? null
    : "La date de fin doit être postérieure à la date de début.";
}
