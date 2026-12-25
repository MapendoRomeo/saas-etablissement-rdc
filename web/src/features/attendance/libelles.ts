/** Libellés français des présences et de leur résumé. */

import {
  CircleCheck,
  CircleX,
  Clock,
  type LucideIcon,
} from "lucide-react";
import type { StatusTone } from "@/components/patterns/status-badge";
import { formatDate, formatDecimal } from "@/lib/format";
import type {
  EtatFeuille,
  Justificatif,
  ResumeFeuille,
  StatutPresence,
} from "@/features/attendance/types";

export const STATUTS: Record<
  StatutPresence,
  { libelle: string; ton?: StatusTone; icone?: LucideIcon }
> = {
  // L'état normal reste en texte neutre : seule l'exception est signalée.
  present: { libelle: "Présent" },
  absent: { libelle: "Absent", ton: "danger", icone: CircleX },
  late: { libelle: "Retard", ton: "warning", icone: Clock },
  absent_justified: {
    libelle: "Absence justifiée",
    ton: "info",
    icone: CircleCheck,
  },
};

export const ETATS_FEUILLE: Record<EtatFeuille, string> = {
  open: "En cours",
  submitted: "Validé",
  locked: "Verrouillé",
};

export const ETATS_JUSTIFICATIF: Record<
  Justificatif["status"],
  { libelle: string; ton?: StatusTone; icone?: LucideIcon }
> = {
  pending: { libelle: "À traiter", ton: "warning", icone: Clock },
  accepted: { libelle: "Accepté" },
  rejected: { libelle: "Refusé", ton: "danger", icone: CircleX },
};

/** « Présent », « Retard de 12 min ». */
export function decrireStatut(
  statut: StatutPresence,
  minutes?: number | null,
): string {
  return statut === "late" && minutes
    ? `Retard de ${minutes} min`
    : STATUTS[statut].libelle;
}

export function pluriel(nombre: number, singulier: string, plusieurs: string) {
  return `${nombre} ${nombre > 1 ? plusieurs : singulier}`;
}

/** D'un seul tenant : le nombre ne se sépare pas de son mot en fin de ligne. */
export const dUnTenant = (texte: string): string =>
  texte.replaceAll(" ", "\u00a0");

/** « 24 présents · 2 absents, dont 1 justifié · 1 retard ». */
export function resumer(
  { present, absent, justified, late }: Pick<
    ResumeFeuille,
    "present" | "absent" | "justified" | "late"
  >,
  manquants = 0,
): string {
  const absents = pluriel(absent, "absent", "absents");
  return [
    pluriel(present, "présent", "présents"),
    justified > 0
      ? `${absents}, dont ${pluriel(justified, "justifié", "justifiés")}`
      : absents,
    late > 0 ? pluriel(late, "retard", "retards") : null,
    manquants > 0 ? `${manquants} sans statut` : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

type Moment = Pick<
  ResumeFeuille,
  "session_type" | "half_day" | "slot_label" | "subject_name"
>;

/** « Journée », « Matin », « 1re heure, Mathématiques ». */
export function nommerSeance(seance: Moment): string {
  switch (seance.session_type) {
    case "daily":
      return "Journée";
    case "half_day":
      return seance.half_day === "morning" ? "Matin" : "Après-midi";
    default:
      return (
        [seance.slot_label, seance.subject_name].filter(Boolean).join(", ") ||
        "Cours"
      );
  }
}

/** « lundi 5 octobre 2026 », pour une date sans heure. */
export function jourLong(date: string): string {
  return new Intl.DateTimeFormat("fr-FR", {
    timeZone: "UTC",
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  }).format(new Date(`${date}T00:00:00Z`));
}

/** « 05/10/2026 », ou « du 05/10/2026 au 07/10/2026 ». */
export function plage(debut: string, fin: string): string {
  return debut === fin
    ? formatDate(debut)
    : `du ${formatDate(debut)} au ${formatDate(fin)}`;
}

export function taux(valeur: string | null): string {
  return valeur === null ? "—" : `${formatDecimal(valeur, 1)} %`;
}

/** Ajoute des jours à une date « AAAA-MM-JJ ». */
export function decaler(date: string, jours: number): string {
  const resultat = new Date(`${date}T00:00:00Z`);
  resultat.setUTCDate(resultat.getUTCDate() + jours);
  return resultat.toISOString().slice(0, 10);
}
