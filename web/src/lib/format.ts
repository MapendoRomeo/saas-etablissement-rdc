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

/**
 * Nombre à la française. L'espace fine des milliers, absente de notre police et
 * trop étroite pour être vue, devient une espace insécable ordinaire.
 */
export function formatNombre(
  valeur: number,
  options: Intl.NumberFormatOptions = {},
): string {
  return new Intl.NumberFormat("fr-FR", options)
    .format(valeur)
    .replaceAll("\u202f", "\u00a0");
}

export const formatAmount = (value: string | number, currency: Currency) =>
  `${formatNombre(Number(value), {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })} ${currency}`;

/** Décimales de l'unité mineure : centimes en dollars, francs entiers. */
export const EXPOSANTS: Record<Currency, number> = { USD: 2, CDF: 0 };

/**
 * Montant de l'API (`amount_minor` + `currency`) : `125050` USD devient
 * « 1 250,50 USD ». Un négatif porte un vrai signe moins.
 */
export function formatMontant(mineur: number, devise: Currency): string {
  const exposant = EXPOSANTS[devise];
  const texte = formatNombre(Math.abs(mineur) / 10 ** exposant, {
    minimumFractionDigits: exposant,
    maximumFractionDigits: exposant,
  });
  return `${mineur < 0 ? "\u2212" : ""}${texte}\u00a0${devise}`;
}

/**
 * Saisie localisée → unité mineure entière, sans calcul flottant :
 * « 1 250,50 » en USD donne `125050`. `null` si la saisie n'est pas un montant
 * de cette devise (centimes en francs, plus de deux décimales…).
 */
export function enUniteMineure(saisie: string, devise: Currency): number | null {
  const texte = saisie.replace(/\s/g, "").replace(",", ".");
  const lu = /^(\d+)(?:\.(\d+))?$/.exec(texte);
  if (!lu) return null;
  const decimales = lu[2] ?? "";
  const exposant = EXPOSANTS[devise];
  if (decimales.replace(/0+$/, "").length > exposant) return null;
  const mineur = Number(
    `${lu[1]}${decimales.slice(0, exposant).padEnd(exposant, "0")}`,
  );
  return Number.isSafeInteger(mineur) ? mineur : null;
}

/** Unité mineure → texte de champ de saisie : `125050` USD → « 1250,50 ». */
export function enSaisie(mineur: number, devise: Currency): string {
  const exposant = EXPOSANTS[devise];
  return (mineur / 10 ** exposant).toFixed(exposant).replace(".", ",");
}

/** Décimal de l'API (note, coefficient, taux) : « 16.50 » → « 16,5 ». */
export function formatDecimal(valeur: string | number, decimales = 2): string {
  return formatNombre(Number(valeur), {
    maximumFractionDigits: decimales,
  });
}

/** « 25/12/2026 à 05:47 », en espaces insécables : l'heure suit sa date. */
export const formatDateHeure = (d: Date | string) =>
  `${formatDate(d)}\u00a0à\u00a0${formatTime(d)}`;

/** Date du jour à Kinshasa, au format des champs et de l'API. */
export function aujourdhui(): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone: TZ }).format(new Date());
}

export const formatPercent = (value: number) =>
  `${formatNombre(value, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  })} %`;

export const formatGrade = (value: number, max = 20) =>
  `${formatNombre(value, {
    maximumFractionDigits: 2,
  })} / ${max}`;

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
