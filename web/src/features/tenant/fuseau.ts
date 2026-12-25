/**
 * Conversion entre une date locale à l'école et un instant UTC. La RDC a deux
 * fuseaux (Kinshasa et Lubumbashi) et le navigateur peut en avoir un autre.
 */

function composantes(instant: Date, fuseau: string) {
  const parties = new Intl.DateTimeFormat("en-CA", {
    timeZone: fuseau,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).formatToParts(instant);
  const lire = (type: Intl.DateTimeFormatPartTypes) =>
    parties.find((partie) => partie.type === type)?.value ?? "00";
  return {
    date: `${lire("year")}-${lire("month")}-${lire("day")}`,
    heure: `${lire("hour")}:${lire("minute")}:${lire("second")}`,
  };
}

/** Instant UTC (ISO) d'une date et d'une heure locales. */
export function versInstant(
  date: string,
  heure: string,
  fuseau: string,
): string {
  const naif = Date.parse(`${date}T${heure}Z`);
  const local = composantes(new Date(naif), fuseau);
  const decalage = Date.parse(`${local.date}T${local.heure}Z`) - naif;
  return new Date(naif - decalage).toISOString();
}

/** Date locale (`AAAA-MM-JJ`) d'un instant ; vide si l'instant est absent. */
export function versDateLocale(instant: string | null, fuseau: string): string {
  return instant ? composantes(new Date(instant), fuseau).date : "";
}
