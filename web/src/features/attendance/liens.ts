/** Adresses des présences, partagées par l'accueil et l'emploi du temps. */

import type { Feuille } from "@/features/attendance/types";

const PAGE = "/scolarite/presences";

export const lienFeuille = (id: string) => `${PAGE}/${id}`;

/** Un cours d'aujourd'hui, seul à l'écran avec son appel. */
export const lienAppelDuCours = (classe: string, creneau: string) =>
  `${PAGE}?${new URLSearchParams({ moment: "cours", class_id: classe, slot_id: creneau })}`;

/** La liste d'où vient une feuille : le même jour, au même moment. */
export function lienJournee({
  date,
  session_type,
  half_day,
}: Pick<Feuille, "date" | "session_type" | "half_day">): string {
  const moment = session_type === "course" ? "cours" : half_day;
  return `${PAGE}?${new URLSearchParams({ date, ...(moment ? { moment } : {}) })}`;
}
