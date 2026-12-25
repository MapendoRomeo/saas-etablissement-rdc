/**
 * Conditions d'un abonnement : l'offre, le temps qu'il reste, la place qu'il
 * reste. Le même résumé pour l'école et pour la plateforme.
 */

import { Avancement } from "@/components/patterns/avancement";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import {
  formatPrix,
  pluriel,
  type Abonnement,
} from "@/features/abonnements/types";
import { formatDate } from "@/lib/format";

/** Ce qui arrive au bout de la période : la question que pose une échéance. */
function suiteDe(abonnement: Abonnement): string {
  if (abonnement.ended_at) return `terminé le ${formatDate(abonnement.ended_at)}`;
  if (abonnement.cancellation_requested_at || !abonnement.auto_renew) {
    return "s'arrête ensuite";
  }
  return abonnement.status === "trial"
    ? "s'arrête si l'essai n'est pas converti"
    : "se renouvelle ensuite";
}

/** Jours écoulés d'une période, bornes comprises. */
function joursDe(debut: string, fin: string): number {
  return Math.round((Date.parse(fin) - Date.parse(debut)) / 86_400_000) + 1;
}

/** L'offre, le temps qu'il reste et la place qu'il reste. */
export function Conditions({ abonnement }: { abonnement: Abonnement }) {
  const {
    current_period_start: debut,
    current_period_end: fin,
    student_count: eleves,
    max_students: plafond,
  } = abonnement;
  const duree = joursDe(debut, fin);
  const restants = Math.max(0, Math.min(duree, abonnement.days_left));
  const depasse = eleves !== null && plafond !== null && eleves > plafond;
  return (
    <div className="grid gap-3 lg:grid-cols-3">
      <section
        aria-label="Offre en cours"
        className="flex flex-col justify-between gap-8 rounded-xl bg-lilas p-5 text-encre-lilas md:p-8 lg:col-span-2"
      >
        <div className="flex flex-col gap-1">
          <h2 className="text-small font-semibold">Offre</h2>
          <p className="text-heading font-semibold break-words">
            {abonnement.plan.name}
          </p>
          <p className="text-small">{formatPrix(abonnement)}</p>
        </div>
        <div className="flex flex-col gap-2.5">
          <p className="text-headline font-semibold">
            {pluriel(restants, "jour restant", "jours restants")}
          </p>
          <Avancement
            fait={duree - restants}
            total={duree}
            libelle={`${duree - restants} jours écoulés sur ${duree}`}
          />
          <p className="flex flex-wrap justify-between gap-x-4 text-small">
            <span>
              {abonnement.status === "trial"
                ? "Période d'essai"
                : "Période en cours"}
              , depuis le {formatDate(debut)}
            </span>
            <span>
              <span className="font-semibold">
                jusqu&apos;au {formatDate(fin)}
              </span>
              , {suiteDe(abonnement)}
            </span>
          </p>
        </div>
      </section>
      <section
        aria-label="Élèves inscrits"
        className="flex flex-col justify-between gap-8 rounded-xl bg-ciel p-5 text-encre-ciel md:p-8"
      >
        <div className="flex flex-col">
          <h2 className="text-small font-semibold">Élèves inscrits</h2>
          {abonnement.student_count_at ? (
            <p className="text-caption">
              comptés le {formatDate(abonnement.student_count_at)}
            </p>
          ) : null}
        </div>
        <div className="flex flex-col gap-2.5">
          <GrandChiffre>{eleves ?? "—"}</GrandChiffre>
          {plafond === null ? (
            <p className="text-small">Sans plafond dans cette offre</p>
          ) : (
            <>
              <Avancement
                fait={eleves ?? 0}
                total={plafond}
                libelle={`${eleves ?? 0} élèves sur ${plafond}`}
              />
              <p className="text-small">
                {depasse
                  ? `Plafond de ${plafond} dépassé`
                  : `sur ${plafond} prévus par l'offre`}
              </p>
            </>
          )}
        </div>
      </section>
    </div>
  );
}
