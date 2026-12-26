"use client";

/**
 * Ce qui attend une décision ou un geste aujourd'hui. Les appels passent devant,
 * en registre : une case par classe, pleine quand l'appel est validé, hachurée
 * tant qu'il reste à faire. Chaque ligne mène à l'écran où agir.
 */

import * as React from "react";
import Link from "next/link";
import {
  ArrowLeftRight,
  ArrowUpRight,
  BadgePercent,
  Banknote,
  CalendarCheck,
  CalendarClock,
  FileCheck2,
  HandCoins,
  ListChecks,
  PencilLine,
  ReceiptText,
  ScrollText,
  Undo2,
  UserRoundX,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import { Registre } from "@/components/patterns/avancement";
import { LigneListe } from "@/components/patterns/liste-groupee";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { pluriel } from "@/features/reporting/affichage";
import { lienSur } from "@/features/reporting/liens";
import type { ActionATraiter } from "@/features/reporting/types";
import { cn } from "@/lib/utils";

/** Au-delà, la liste ne hiérarchise plus rien. */
const ACTIONS_VISIBLES = 5;

const ICONES: Record<string, LucideIcon> = {
  attendance_missing: CalendarCheck,
  cash_session_open: Wallet,
  justifications_to_review: FileCheck2,
  marks_missing: PencilLine,
  report_cards_to_publish: ScrollText,
  report_cards_to_review: ScrollText,
  payroll_to_approve: Banknote,
  payroll_to_pay: Banknote,
  advances_to_approve: HandCoins,
  exchange_rates_to_validate: ArrowLeftRight,
  expenses_to_approve: ReceiptText,
  expenses_to_pay: ReceiptText,
  refunds_to_approve: Undo2,
  refunds_to_pay: Undo2,
  discounts_to_approve: BadgePercent,
  courses_without_teacher: UserRoundX,
  classes_without_homeroom: UserRoundX,
  invoices_overdue: CalendarClock,
};

/** Des cases aussi grandes que leur nombre le permet : peu, elles se partagent la largeur. */
function tailleCases(total: number): string {
  if (total <= 12) {
    return "gap-1.5 md:gap-2 *:h-12 *:w-auto *:min-w-4 *:flex-1 *:rounded-md";
  }
  if (total <= 24) return "gap-1.5 *:size-7 *:rounded-sm";
  return "gap-1 *:size-4.5";
}

function TuileAppels({
  action,
  valides,
  rangs,
}: {
  action: ActionATraiter;
  valides: number;
  /** Lignes voisines : la tuile les longe. */
  rangs: number;
}) {
  const lien = lienSur(action.href);
  const total = valides + action.count;
  return (
    <li
      style={{ gridRow: `1 / span ${rangs + 1}` }}
      className={cn(
        "group/appels relative mb-3 flex min-h-60 flex-col justify-between gap-6 rounded-xl bg-bouton p-5 text-sur-bouton md:p-6 lg:mb-0",
        "has-focus-visible:outline-3 has-focus-visible:outline-offset-3 has-focus-visible:outline-action",
        lien &&
          "transition-transform duration-200 ease-out hover:-translate-y-0.5 active:translate-y-0",
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <span className="inline-flex h-7 items-center gap-1.5 rounded-full bg-fond px-3 text-caption font-semibold text-texte-1">
          <CalendarClock aria-hidden="true" strokeWidth={2} className="size-4" />
          Aujourd&apos;hui
        </span>
        {lien ? (
          <span
            aria-hidden="true"
            className="-mt-1 -mr-1 inline-flex size-10 shrink-0 items-center justify-center rounded-full bg-fond text-texte-1 transition-transform duration-200 ease-out group-hover/appels:rotate-45"
          >
            <ArrowUpRight strokeWidth={1.9} className="size-5" />
          </span>
        ) : null}
      </div>
      <Registre
        fait={valides}
        total={total}
        libelle={`${pluriel(valides, "appel validé", "appels validés")} sur ${total}`}
        className={tailleCases(total)}
      />
      <div className="flex flex-col gap-1">
        <p className="text-title font-semibold text-balance">
          {lien ? (
            <Link
              href={lien}
              className="outline-none after:absolute after:inset-0 after:rounded-xl"
            >
              {action.title}
            </Link>
          ) : (
            action.title
          )}
        </p>
        {action.detail ? <p className="text-small">{action.detail}</p> : null}
      </div>
    </li>
  );
}

export function ATraiter({
  actions,
  appelsValides,
}: {
  actions: readonly ActionATraiter[];
  /**
   * Appels déjà validés aujourd'hui : les cases pleines du registre. `null` :
   * les appels restent une ligne, l'écran les montre déjà autrement.
   */
  appelsValides: number | null;
}) {
  const id = React.useId();
  const [tout, setTout] = React.useState(false);
  const visibles = tout ? actions : actions.slice(0, ACTIONS_VISIBLES);
  const reste = actions.length - ACTIONS_VISIBLES;
  const appels =
    appelsValides === null
      ? undefined
      : visibles.find(({ code }) => code === "attendance_missing");
  const lignes = visibles.filter((action) => action !== appels);
  // Seule, la tuile prend toute la largeur.
  const cote = appels !== undefined && lignes.length > 0;
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3">
      <div className="flex min-h-9 flex-wrap items-center justify-between gap-x-4">
        <h2 id={id} className="text-title font-semibold">
          À traiter
        </h2>
        {reste > 0 ? (
          <Button
            variant="ghost"
            size="sm"
            className="-mr-3.5"
            aria-expanded={tout}
            onClick={() => setTout(!tout)}
          >
            {tout
              ? "Réduire la liste"
              : `Afficher ${reste > 1 ? `les ${reste} autres` : "l'autre"}`}
          </Button>
        ) : null}
      </div>
      {actions.length === 0 ? (
        <p className="text-small text-texte-2">
          Rien n&apos;attend votre intervention.
        </p>
      ) : (
        <ul
          // La hauteur en trop de la tuile va sous la dernière ligne.
          style={
            cote
              ? { gridTemplateRows: `repeat(${lignes.length}, auto) 1fr` }
              : undefined
          }
          className={cn(
            "grid grid-cols-1 gap-x-10",
            cote && "lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]",
          )}
        >
          {appels ? (
            <TuileAppels
              action={appels}
              valides={appelsValides ?? 0}
              rangs={lignes.length}
            />
          ) : null}
          {lignes.map((action) => (
            <LigneListe
              key={action.code}
              icone={ICONES[action.code] ?? ListChecks}
              titre={action.title}
              detail={action.detail}
              href={lienSur(action.href)}
              valeur={
                action.priority === "high" ? (
                  <span className="flex">
                    <Statut ton="warning" icone={CalendarClock}>
                      Aujourd&apos;hui
                    </Statut>
                  </span>
                ) : undefined
              }
            />
          ))}
        </ul>
      )}
    </section>
  );
}
