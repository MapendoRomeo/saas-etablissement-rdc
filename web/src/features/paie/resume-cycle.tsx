/**
 * Tête d'un cycle : le net par devise en très grand, ce qui l'explique, puis le
 * parcours et ce qui bloque l'étape suivante. Seul endroit coloré de l'écran.
 */

import type { ReactNode } from "react";
import { Lock } from "lucide-react";
import { APLATS } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { texteMontant } from "@/features/paie/affichage";
import { ParcoursCycle } from "@/features/paie/parcours";
import type { Cycle, TotalDevise } from "@/features/paie/types";
import { formatDate, formatDecimal } from "@/lib/format";
import { cn } from "@/lib/utils";

const employes = (nombre: number) =>
  `${nombre} employé${nombre > 1 ? "s" : ""}`;

/** Aucun net lisible : le rôle ne voit pas les salaires. */
const sansNet = ({ totals }: Pick<Cycle, "totals">) =>
  totals.every(({ net_minor }) => net_minor === null);

/**
 * Ce que dit le grand chiffre : le net, parti ou non, ou le nombre d'employés
 * quand le net est masqué.
 */
export function libelleNet(
  cycle: Pick<Cycle, "status" | "totals" | "reverses_run_id">,
): string {
  const verse = cycle.status === "paid" || cycle.status === "closed";
  if (cycle.reverses_run_id) return "Net annulé";
  // Versé en partie ou annulé : ce net n'est ni tout à verser, ni tout versé.
  if (cycle.status === "partially_paid" || cycle.status === "cancelled") {
    return sansNet(cycle) ? "Employés du cycle" : "Net du cycle";
  }
  if (sansNet(cycle)) return verse ? "Employés payés" : "Employés à payer";
  return verse ? "Net versé" : "Net à verser";
}

/** Le versé est plein, ce qui reste dû est hachuré. */
function RestesDus({ cycle }: { cycle: Cycle }) {
  const restent = cycle.unpaid.reduce(
    (nombre, { employee_count }) => nombre + employee_count,
    0,
  );
  if (restent === 0) return null;
  const sommes = cycle.unpaid
    .filter(({ net_minor }) => net_minor !== null)
    .map(({ net_minor, currency }) => texteMontant(net_minor, currency));
  const verses = cycle.employee_count - restent;
  const phrase = `${verses} salaire${verses > 1 ? "s" : ""} versé${verses > 1 ? "s" : ""} sur ${cycle.employee_count}`;
  return (
    <div className="flex flex-col gap-2 text-small">
      <Avancement fait={verses} total={cycle.employee_count} libelle={phrase} />
      <p>
        {phrase}.{" "}
        <strong className="font-semibold">
          {sommes.length > 0
            ? `Reste dû : ${sommes.join(" et ")}.`
            : `${employes(restent)} à verser de nouveau.`}
        </strong>
      </p>
    </div>
  );
}

/** La devise de l'école d'abord, l'autre ensuite. */
export function totauxOrdonnes(
  cycle: Pick<Cycle, "totals" | "base_currency">,
): TotalDevise[] {
  return [...cycle.totals].sort(
    (a, b) =>
      Number(b.currency === cycle.base_currency) -
      Number(a.currency === cycle.base_currency),
  );
}

/** « Brut 4 941,15 USD, retenues −120,00 USD » : comment on arrive au net. */
function explication(total: TotalDevise): string {
  // Un cycle inverse rend ses retenues : le signe suit le montant.
  const moins = (libelle: string, montant: number | null) =>
    montant ? `, ${libelle} ${texteMontant(-montant, total.currency)}` : "";
  return [
    `Brut ${texteMontant(total.gross_minor, total.currency)}`,
    moins("retenues", total.deductions_minor),
    moins("avances", total.advances_minor),
    moins("déjà réglé", total.already_settled_minor),
  ].join("");
}

export function MontantsCycle({ cycle }: { cycle: Cycle }) {
  if (cycle.status === "draft") {
    return (
      <div className="flex flex-col gap-3">
        <span
          aria-hidden="true"
          className="hachure h-11 w-64 max-w-full rounded-full opacity-45"
        />
        <p className="max-w-texte text-small">
          Le calcul reprend les contrats en vigueur, les révisions de salaire,
          les rubriques, les absences et heures du mois et les avances
          approuvées. Il se refait autant de fois que nécessaire jusqu&apos;à
          l&apos;approbation.
        </p>
      </div>
    );
  }
  const totaux = totauxOrdonnes(cycle);
  if (sansNet(cycle)) {
    return (
      <div className="flex flex-col">
        <GrandChiffre>{employes(cycle.employee_count)}</GrandChiffre>
        <p className="text-small">Net : masqué pour votre rôle</p>
      </div>
    );
  }
  return (
    <ul className="flex flex-wrap gap-x-12 gap-y-5">
      {totaux.map((total) => (
        <li key={total.currency} className="flex min-w-0 flex-col gap-0.5">
          <GrandChiffre>
            {texteMontant(total.net_minor, total.currency)}
          </GrandChiffre>
          <span className="text-small font-medium">
            {employes(total.employee_count)}
          </span>
          <span className="max-w-60 text-caption tabular">
            {explication(total)}
          </span>
        </li>
      ))}
    </ul>
  );
}

function Reperes({ cycle }: { cycle: Cycle }) {
  const taux = cycle.exchange_rate;
  const reperes = [
    cycle.totals.length > 1 && cycle.total_net_base_minor !== null && {
      libelle: "Équivalent total",
      valeur: texteMontant(cycle.total_net_base_minor, cycle.base_currency),
    },
    taux && {
      libelle: `Taux figé du ${formatDate(taux.effective_at)}`,
      valeur: `1 ${taux.from_currency} = ${formatDecimal(taux.rate, 4)} ${taux.to_currency}`,
    },
    cycle.working_days !== null && {
      libelle: "Jours de travail",
      valeur: formatDecimal(cycle.working_days),
    },
    {
      libelle: cycle.reverses_run_id ? "Employés concernés" : "Employés payés",
      valeur: cycle.employee_count,
    },
    {
      libelle: "Écartés avec un motif",
      valeur: cycle.excluded_count > 0 ? cycle.excluded_count : "aucun",
    },
  ].filter((repere) => typeof repere === "object" && repere !== null);
  return (
    <dl className="grid w-full shrink-0 gap-x-12 text-small md:max-xl:grid-cols-2 xl:w-80">
      {reperes.map(({ libelle, valeur }) => (
        <div
          key={libelle}
          className="flex justify-between gap-6 border-t border-current/15 py-2 xl:first:border-t-0 xl:first:pt-0"
        >
          <dt>{libelle}</dt>
          <dd className="font-semibold whitespace-nowrap tabular">{valeur}</dd>
        </div>
      ))}
    </dl>
  );
}

export function ResumeCycle({
  cycle,
  obstacle,
}: {
  cycle: Cycle;
  /** Pourquoi l'étape suivante est fermée à cet utilisateur. */
  obstacle?: { id: string; titre: string; raison: ReactNode } | null;
}) {
  const annule = cycle.status === "cancelled";
  return (
    <section
      aria-label="Résumé du cycle"
      className={cn(
        "flex flex-col gap-8 rounded-xl p-5 md:p-8",
        APLATS[annule || cycle.reverses_run_id ? "brume" : "rose"],
      )}
    >
      <div className="flex flex-col gap-x-12 gap-y-6 xl:flex-row xl:items-start xl:justify-between">
        <div className="flex min-w-0 flex-col gap-2">
          <h2 className="text-headline font-semibold">{libelleNet(cycle)}</h2>
          <MontantsCycle cycle={cycle} />
        </div>
        {cycle.status === "draft" ? null : <Reperes cycle={cycle} />}
      </div>
      <RestesDus cycle={cycle} />
      {annule ? null : <ParcoursCycle cycle={cycle} />}
      {obstacle ? (
        <div
          role="status"
          className="flex items-start gap-3 border-t border-current/15 pt-5 text-small"
        >
          <span className="inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-fond text-texte-1">
            <Lock aria-hidden="true" strokeWidth={1.9} className="size-4.5" />
          </span>
          <div className="flex min-w-0 flex-col">
            <p id={obstacle.id} className="font-semibold">
              {obstacle.titre}
            </p>
            <p>{obstacle.raison}</p>
          </div>
        </div>
      ) : null}
    </section>
  );
}
