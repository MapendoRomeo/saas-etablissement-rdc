import { Check, Lock, LockOpen, type LucideIcon } from "lucide-react";
import { STATUTS_PERIODE } from "@/features/tenant/libelles";
import type { Annee, Periode, StatutPeriode } from "@/features/tenant/types";
import { aujourdhui } from "@/lib/format";
import { cn } from "@/lib/utils";

const JOUR = 86_400_000;
const enJours = (date: string) => Date.parse(date) / JOUR;

const MOIS = new Intl.DateTimeFormat("fr-FR", {
  timeZone: "UTC",
  month: "short",
});

const ICONES: Partial<Record<StatutPeriode, LucideIcon>> = {
  open: LockOpen,
  closed: Check,
  locked: Lock,
};

/** Premiers jours des mois couverts, hors un mois à peine entamé à la fin. */
function moisCouverts(debut: string, fin: string): string[] {
  const mois: string[] = [];
  const curseur = new Date(`${debut.slice(0, 7)}-01T00:00:00Z`);
  while (curseur.getTime() / JOUR < enJours(fin) - 10) {
    mois.push(curseur.toISOString().slice(0, 10));
    curseur.setUTCMonth(curseur.getUTCMonth() + 1);
  }
  return mois;
}

/** Pleine quand elle est passée, à l'encre quand elle est ouverte. */
const FONDS: Record<StatutPeriode, string> = {
  planned: "bg-structure text-texte-1",
  open: "bg-encre text-sur-encre",
  closed: "bg-sarcelle text-encre-sarcelle",
  locked: "bg-sarcelle text-encre-sarcelle",
};

/**
 * Année à l'échelle : mois, semestres puis périodes. Le passé est plein, la
 * période ouverte est à l'encre, l'à-venir est hachuré. Elle illustre le tableau
 * des périodes, qui porte la même information pour les lecteurs d'écran et le
 * téléphone.
 */
export function Frise({ annee }: { annee: Annee }) {
  const origine = enJours(annee.start_date);
  const duree = enJours(annee.end_date) - origine + 1;
  const part = (jours: number) => `${(jours / duree) * 100}%`;
  const place = (periode: Periode) => ({
    left: part(enJours(periode.start_date) - origine),
    width: part(enJours(periode.end_date) - enJours(periode.start_date) + 1),
  });
  const racines = annee.periods.filter((p) => p.parent_period_id === null);
  const filles = annee.periods.filter((p) => p.parent_period_id !== null);
  // Les blocs montrent le découpage le plus fin ; au-dessus, les semestres.
  const blocs = filles.length > 0 ? filles : racines;
  const groupes = filles.length > 0 ? racines : [];
  const jour = enJours(aujourdhui()) - origine;
  const enCours = jour >= 0 && jour < duree;
  if (racines.length === 0) return null;

  return (
    <div
      aria-hidden="true"
      data-slot="frise"
      className="relative hidden flex-col gap-2 pt-9 md:flex"
    >
      <div className="relative h-5 text-caption text-texte-3">
        {moisCouverts(annee.start_date, annee.end_date).map((mois) => (
          <span
            key={mois}
            className="absolute"
            style={{ left: part(Math.max(0, enJours(mois) - origine)) }}
          >
            {MOIS.format(new Date(mois))}
          </span>
        ))}
      </div>
      {groupes.length > 0 ? (
        <div className="relative h-8">
          {groupes.map((periode) => (
            <div
              key={periode.id}
              className="absolute inset-y-0 px-0.5 first:pl-0 last:pr-0"
              style={place(periode)}
            >
              <div className="flex h-full items-center gap-2 overflow-hidden rounded-full bg-structure px-3.5 text-caption whitespace-nowrap text-texte-2">
                <span className="truncate font-semibold text-texte-1">
                  {periode.name}
                </span>
                {STATUTS_PERIODE[periode.status]}
              </div>
            </div>
          ))}
        </div>
      ) : null}
      <div className="relative h-28">
        {blocs.map((periode) => {
          const Icone = ICONES[periode.status];
          return (
            <div
              key={periode.id}
              className="absolute inset-y-0 px-0.5 first:pl-0 last:pr-0"
              style={place(periode)}
            >
              <div
                className={cn(
                  "relative isolate flex h-full flex-col justify-between overflow-hidden rounded-xl p-4",
                  FONDS[periode.status],
                )}
              >
                {periode.status === "planned" ? (
                  <span className="hachure absolute inset-0 -z-1 text-texte-3 opacity-20" />
                ) : null}
                <span className="truncate text-headline font-semibold">
                  {periode.name}
                </span>
                <span className="flex items-center gap-1.5 truncate text-caption">
                  {Icone ? <Icone className="size-3.5 shrink-0" /> : null}
                  {STATUTS_PERIODE[periode.status]}
                </span>
              </div>
            </div>
          );
        })}
      </div>
      {enCours ? (
        <div
          className="absolute top-7 bottom-0 w-0.5 rounded-full bg-action ring-2 ring-fond"
          style={{ left: part(jour) }}
        >
          <span className="absolute bottom-full left-1/2 -translate-x-1/2 rounded-full bg-action px-2.5 py-1 text-caption font-semibold whitespace-nowrap text-fond">
            Aujourd&apos;hui
          </span>
        </div>
      ) : null}
    </div>
  );
}
