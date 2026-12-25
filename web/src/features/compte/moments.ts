import { formatDate, formatTime } from "@/lib/format";

const JOUR_MS = 86_400_000;

/** « Aujourd'hui », « Hier », « Demain », ou `null` pour un autre jour. */
export function jourProche(iso: string): string | null {
  const jour = formatDate(iso);
  const maintenant = Date.now();
  if (jour === formatDate(new Date(maintenant))) return "Aujourd'hui";
  if (jour === formatDate(new Date(maintenant - JOUR_MS))) return "Hier";
  if (jour === formatDate(new Date(maintenant + JOUR_MS))) return "Demain";
  return null;
}

/** « Aujourd'hui à 09:12 », « Hier à 18:40 », « 18/12/2026 à 09:00 ». */
export function momentLisible(iso: string): string {
  return `${jourProche(iso) ?? formatDate(iso)} à ${formatTime(iso)}`;
}

/** Le même, au milieu d'une phrase : « hier à 18:40 », « le 18/12/2026 à… ». */
export function momentEnPhrase(iso: string): string {
  const jour = jourProche(iso)?.toLowerCase() ?? `le ${formatDate(iso)}`;
  return `${jour} à ${formatTime(iso)}`;
}
