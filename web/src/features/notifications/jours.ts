import { formatLongDate } from "@/lib/format";
import type { NotificationRecue } from "./types";

const JOUR = 86_400_000;

/** « Aujourd'hui », « Hier », puis « 18 décembre 2026 » (fuseau de Kinshasa). */
export function libelleJour(instant: string, maintenant = new Date()): string {
  const jour = formatLongDate(instant);
  if (jour === formatLongDate(maintenant)) return "Aujourd'hui";
  if (jour === formatLongDate(new Date(maintenant.getTime() - JOUR))) {
    return "Hier";
  }
  return jour;
}

/** Messages regroupés par jour, dans l'ordre reçu (direction § 8.17). */
export function parJour(notifications: readonly NotificationRecue[]) {
  const jours: { titre: string; notifications: NotificationRecue[] }[] = [];
  for (const notification of notifications) {
    const titre = libelleJour(notification.created_at);
    const dernier = jours[jours.length - 1];
    if (dernier?.titre === titre) dernier.notifications.push(notification);
    else jours.push({ titre, notifications: [notification] });
  }
  return jours;
}
