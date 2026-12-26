import {
  CalendarClock,
  CalendarX2,
  CircleSlash,
  FilePenLine,
  Palmtree,
  type LucideIcon,
} from "lucide-react";
import { Statut, type StatusTone } from "@/components/patterns/status-badge";
import { aujourdhui, formatDate, formatDecimal } from "@/lib/format";
import type {
  EtatContrat,
  StatutEmploye,
  TypeEnseignant,
} from "@/features/personnel/types";

type Presentation = { libelle: string; ton?: StatusTone; icone?: LucideIcon };

export const STATUTS_EMPLOYE: Record<StatutEmploye, Presentation> = {
  active: { libelle: "Actif" },
  on_leave: { libelle: "En congé", ton: "info", icone: Palmtree },
  suspended: { libelle: "Suspendu", ton: "warning", icone: CircleSlash },
  terminated: { libelle: "Parti" },
  archived: { libelle: "Archivé" },
};

export const ETATS_CONTRAT: Record<EtatContrat, Presentation> = {
  draft: { libelle: "Brouillon", ton: "info", icone: FilePenLine },
  upcoming: { libelle: "À venir", ton: "info", icone: CalendarClock },
  in_force: { libelle: "En vigueur" },
  expired: { libelle: "Échu", ton: "warning", icone: CalendarX2 },
  suspended: { libelle: "Suspendu", ton: "warning", icone: CircleSlash },
  ended: { libelle: "Terminé" },
};

export const TYPES_ENSEIGNANT: Record<TypeEnseignant, string> = {
  fundamental: "Maternelle et primaire",
  secondary: "Secondaire",
  both: "Tous les niveaux",
};

export const SEGMENTS_TYPE_ENSEIGNANT = [
  { valeur: "fundamental", libelle: "Primaire", court: "Prim." },
  { valeur: "secondary", libelle: "Secondaire", court: "Second." },
  { valeur: "both", libelle: "Les deux" },
];

export function StatutEmployeAffiche({ statut }: { statut: StatutEmploye }) {
  const { libelle, ton, icone } = STATUTS_EMPLOYE[statut];
  return (
    <Statut ton={ton} icone={icone}>
      {libelle}
    </Statut>
  );
}

export function EtatContratAffiche({ etat }: { etat: EtatContrat }) {
  const { libelle, ton, icone } = ETATS_CONTRAT[etat];
  return (
    <Statut ton={ton} icone={icone}>
      {libelle}
    </Statut>
  );
}

/** « 17.5 » → « 17,5 h ». */
export const heures = (valeur: string | null) =>
  valeur === null ? "—" : `${formatDecimal(valeur, 1)} h`;

/** Période d'un contrat ou d'une affectation, passée, en cours ou à venir. */
export const periode = (debut: string, fin: string | null) =>
  fin
    ? `Du ${formatDate(debut)} au ${formatDate(fin)}`
    : `${debut > aujourdhui() ? "À partir du" : "Depuis le"} ${formatDate(debut)}`;

export const pluriel = (nombre: number, un: string, plusieurs = `${un}s`) =>
  `${nombre} ${nombre > 1 ? plusieurs : un}`;

/** Jours d'ici à une date `AAAA-MM-JJ` ; négatif si elle est passée. */
export const joursAvant = (date: string) =>
  Math.round((Date.parse(date) - Date.parse(aujourdhui())) / 86_400_000);
