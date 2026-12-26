import type { ReactNode } from "react";
import { APLATS, type Aplat } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { StatusBadge } from "@/components/patterns/status-badge";
import {
  ETATS_CONTRAT,
  heures,
  joursAvant,
  periode,
  pluriel,
} from "@/features/personnel/libelles";
import type { Contrat, Employe } from "@/features/personnel/types";
import { formatLongDate } from "@/lib/format";
import { cn } from "@/lib/utils";

function Repere({
  titre,
  aplat,
  etat,
  className,
  children,
}: {
  titre: string;
  aplat: Aplat;
  etat?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return (
    <div
      className={cn(
        "flex min-w-0 flex-col gap-4 rounded-xl p-5",
        APLATS[aplat],
        className,
      )}
    >
      <div className="flex min-h-6 flex-wrap items-center justify-between gap-2">
        <p className="text-small font-semibold">{titre}</p>
        {etat}
      </div>
      <div className="mt-auto flex flex-col gap-2">{children}</div>
    </div>
  );
}

/** Contrat en cours : ce qui est écoulé est plein, ce qui reste est hachuré. */
function RepereContrat({ contrat }: { contrat: Contrat }) {
  const { ton, icone, libelle } = ETATS_CONTRAT[contrat.state];
  const reste = contrat.end_date ? joursAvant(contrat.end_date) : null;
  const ecoule = -joursAvant(contrat.start_date);
  const enCours = reste !== null && reste >= 0 && ecoule >= 0;
  return (
    <Repere
      titre="Contrat"
      aplat="rose"
      className="md:col-span-2 xl:col-span-1"
      etat={
        ton && icone ? (
          <StatusBadge tone={ton} icon={icone}>
            {libelle}
          </StatusBadge>
        ) : null
      }
    >
      <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-1">
        <p className="text-title font-semibold">{contrat.contract_type.name}</p>
        {enCours ? (
          <GrandChiffre>{`${pluriel(reste, "jour")} avant la fin`}</GrandChiffre>
        ) : null}
      </div>
      {enCours ? (
        <Avancement
          fait={ecoule}
          total={ecoule + reste}
          libelle={`${pluriel(ecoule, "jour écoulé", "jours écoulés")} sur ${ecoule + reste}`}
        />
      ) : null}
      <p className="text-caption">
        {periode(contrat.start_date, contrat.end_date)}
        {contrat.weekly_hours
          ? ` · ${heures(contrat.weekly_hours)} par semaine`
          : ""}
      </p>
    </Repere>
  );
}

/** Années pleines dans l'école, ou mois la première année. */
function anciennete(depuis: string, fin: string | null): string {
  const jours = fin
    ? (Date.parse(fin) - Date.parse(depuis)) / 86_400_000
    : -joursAvant(depuis);
  const annees = Math.floor(jours / 365.25);
  if (annees >= 1) return pluriel(annees, "an");
  return `${Math.max(0, Math.floor(jours / 30.44))} mois`;
}

/** L'essentiel d'un employé : son contrat et son temps dans l'école. */
export function ReperesEmploye({
  employe,
  avecContrat,
}: {
  employe: Employe;
  avecContrat: boolean;
}) {
  const { current_contract: contrat, hire_date, end_date } = employe;
  return (
    <div
      className={cn(
        "grid gap-3 md:grid-cols-3",
        // Même colonne de droite que la fiche, en dessous.
        avecContrat && "xl:grid-cols-[minmax(0,1fr)_320px]",
      )}
    >
      {avecContrat ? (
        contrat ? (
          <RepereContrat contrat={contrat} />
        ) : (
          <div className="relative isolate flex flex-col justify-end gap-1 overflow-hidden rounded-xl bg-structure p-5 md:col-span-2 xl:col-span-1">
            <span
              aria-hidden="true"
              className="hachure absolute inset-0 -z-1 text-texte-3 opacity-15"
            />
            <p className="text-title font-semibold">Sans contrat en vigueur</p>
          </div>
        )
      ) : null}
      <Repere titre="Dans l'école" aplat="brume">
        <GrandChiffre>{anciennete(hire_date, end_date)}</GrandChiffre>
        <p className="text-caption">
          {end_date
            ? `Jusqu'au ${formatLongDate(end_date)}`
            : `Depuis le ${formatLongDate(hire_date)}`}
        </p>
      </Repere>
    </div>
  );
}
