"use client";

/** Anomalies puis points à vérifier d'un cycle, toujours nommément. */

import * as React from "react";
import Link from "next/link";
import { CircleAlert, TriangleAlert } from "lucide-react";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { texteMontant } from "@/features/paie/affichage";
import type { Constat, EmployeRef } from "@/features/paie/types";
import { cn } from "@/lib/utils";

const APERCU = 6;

/** Constats qui se règlent dans les rubriques de l'employé. */
const DANS_LES_RUBRIQUES = new Set([
  "NET_NEGATIVE",
  "COMPONENT_WITHOUT_VALUE",
  "COMPONENT_CIRCULAR",
  "MANDATORY_COMPONENT_MISSING",
]);

/** Constats qui se règlent dans la fiche et les contrats de l'employé. */
const DANS_LE_CONTRAT = new Set([
  "NO_CONTRACT",
  "CONTRACT_SUSPENDED",
  "CONTRACT_END_MISSING",
  "CONTRACTS_OVERLAP",
  "CONTRACT_CURRENCIES",
  "REVISION_CURRENCY",
  "ZERO_SALARY",
]);

/** Avertissements dont le texte conseille d'écarter l'employé. */
const A_ECARTER = new Set(["EMPLOYEE_SUSPENDED", "ZERO_SALARY"]);

/** Ce que l'écran du cycle sait faire pour l'employé d'un constat. */
export type ActionsDeConstat = {
  ecarter: (employe: EmployeRef) => void;
  /** Absent sans le droit de voir les salaires : la somme ne se relirait pas. */
  verserSomme?: (employe: EmployeRef) => void;
  retirerSomme: (employe: EmployeRef) => void;
  /** Demande les jours de travail du mois, qui manquent à une absence. */
  jours: () => void;
};

function lienDeCorrection(
  code: string,
  employe: EmployeRef,
): { href: string; libelle: string; objet: string } | null {
  if (DANS_LES_RUBRIQUES.has(code)) {
    return {
      href: `/personnel/paie/rubriques?onglet=contrats&q=${encodeURIComponent(employe.employee_number)}`,
      libelle: "Voir ses rubriques",
      objet: "Voir les rubriques",
    };
  }
  if (DANS_LE_CONTRAT.has(code)) {
    return {
      href: `/personnel/${employe.id}`,
      libelle: "Ouvrir sa fiche",
      objet: "Ouvrir la fiche",
    };
  }
  return null;
}

/** Chiffres utiles d'une anomalie, si l'utilisateur peut les lire. */
function precision({ code, amounts }: Constat): string | null {
  if (!amounts) return null;
  if (code === "NET_NEGATIVE" && amounts.missing_minor != null) {
    return `Brut ${texteMontant(amounts.gross_minor ?? null, amounts.currency)}, retenues ${texteMontant(amounts.deductions_minor ?? null, amounts.currency)} : il manque ${texteMontant(amounts.missing_minor, amounts.currency)}.`;
  }
  if (code === "OVERPAID" && amounts.overpaid_minor != null) {
    return `Montant : ${texteMontant(amounts.overpaid_minor, amounts.currency)}.`;
  }
  return null;
}

function LigneConstat({
  constat,
  actions,
}: {
  constat: Constat;
  actions?: ActionsDeConstat;
}) {
  const bloquante = constat.severity === "blocking";
  const Icone = bloquante ? CircleAlert : TriangleAlert;
  const detail = precision(constat);
  const { employee } = constat;
  const lien = employee ? lienDeCorrection(constat.code, employee) : null;
  return (
    <li className="flex flex-wrap items-start gap-x-3 gap-y-2 border-b border-separateur py-3.5 last:border-b-0">
      <span
        className={cn(
          "inline-flex size-9 shrink-0 items-center justify-center rounded-full",
          bloquante ? "bg-danger-fond text-danger" : "bg-alerte-fond text-alerte",
        )}
      >
        <Icone aria-hidden="true" strokeWidth={1.9} className="size-4.5" />
      </span>
      <div className="flex min-w-0 flex-1 basis-60 flex-col gap-0.5 text-small">
        {employee ? (
          <p className="font-semibold">
            {employee.display_name}
            <span className="font-normal text-texte-2">
              {" "}
              · {employee.employee_number}
            </span>
          </p>
        ) : null}
        <p
          className={cn(
            "max-w-texte",
            employee ? "text-texte-2" : "self-start py-2 text-texte-1",
          )}
        >
          {constat.message}
        </p>
        {detail ? <p className="text-texte-2 tabular">{detail}</p> : null}
      </div>
      {employee && actions ? (
        <div className="flex flex-wrap gap-2">
          {lien ? (
            <Button asChild variant="ghost" size="sm">
              <Link
                href={lien.href}
                aria-label={`${lien.objet} de ${employee.display_name}`}
              >
                {lien.libelle}
              </Link>
            </Button>
          ) : null}
          {constat.code === "WORKING_DAYS_REQUIRED" ? (
            <Button variant="secondary" size="sm" onClick={actions.jours}>
              Indiquer les jours de travail
            </Button>
          ) : null}
          {constat.code === "NO_CONTRACT" && actions.verserSomme ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => actions.verserSomme?.(employee)}
              aria-label={`Verser une somme exceptionnelle à ${employee.display_name}`}
            >
              Verser une somme
            </Button>
          ) : null}
          {constat.code === "EXCEPTIONAL_WITH_CONTRACT" ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => actions.retirerSomme(employee)}
              aria-label={`Retirer le versement exceptionnel de ${employee.display_name}`}
            >
              Retirer le versement
            </Button>
          ) : bloquante || A_ECARTER.has(constat.code) ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => actions.ecarter(employee)}
              aria-label={`Écarter ${employee.display_name} de ce cycle`}
            >
              Écarter du cycle
            </Button>
          ) : null}
        </div>
      ) : null}
    </li>
  );
}

export function SectionConstats({
  constats,
  actions,
}: {
  constats: readonly Constat[];
  /** Absentes : le cycle n'est plus modifiable par cet utilisateur. */
  actions?: ActionsDeConstat;
}) {
  const [tout, setTout] = React.useState(false);
  const bloquants = constats.filter(({ severity }) => severity === "blocking");
  const avertissements = constats.filter(
    ({ severity }) => severity === "warning",
  );
  const visibles = tout ? avertissements : avertissements.slice(0, APERCU);
  return (
    <>
      {bloquants.length > 0 ? (
        <SectionPage
          titre={`À corriger avant l'approbation (${bloquants.length})`}
          aide="Ces employés ne sont pas dans le calcul. Corrigez, puis recalculez le cycle."
        >
          <ul className="flex flex-col">
            {bloquants.map((constat, rang) => (
              <LigneConstat
                key={rang}
                constat={constat}
                actions={actions}
              />
            ))}
          </ul>
        </SectionPage>
      ) : null}
      {avertissements.length > 0 ? (
        <SectionPage titre={`Points à vérifier (${avertissements.length})`}>
          <ul className="flex flex-col">
            {visibles.map((constat, rang) => (
              <LigneConstat
                key={rang}
                constat={constat}
                actions={actions}
              />
            ))}
          </ul>
          {avertissements.length > APERCU ? (
            <Button
              variant="ghost"
              className="self-start"
              aria-expanded={tout}
              onClick={() => setTout(!tout)}
            >
              {tout
                ? "Réduire la liste"
                : `Afficher les ${avertissements.length} points`}
            </Button>
          ) : null}
        </SectionPage>
      ) : null}
    </>
  );
}
