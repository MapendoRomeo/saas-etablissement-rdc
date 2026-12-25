"use client";

/** Menu d'export : le PDF reprend tout le rapport, un CSV un seul tableau. */

import * as React from "react";
import { ChevronDown, FileText, Sheet as Tableur } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { formatEntier } from "@/features/reporting/affichage";
import type { Rapport } from "@/features/reporting/types";
import {
  telecharger,
  type EchecApi,
  type ParametresApi,
} from "@/lib/api/client";

export function MenuExport({
  rapport,
  parametres,
  surEchec,
}: {
  rapport: Rapport;
  parametres: ParametresApi;
  surEchec: (echec: EchecApi | null) => void;
}) {
  const [enCours, setEnCours] = React.useState(false);
  if (!rapport.export.allowed) return null;
  const tableaux = rapport.tables.filter((tableau) => tableau.rows.length > 0);
  if (tableaux.length === 0) return null;

  async function exporter(format: "csv" | "pdf", table?: string) {
    setEnCours(true);
    surEchec(null);
    const resultat = await telecharger(
      `/reports/${rapport.report}/export`,
      `rapport-${rapport.report}.${format}`,
      { parametres: { ...parametres, format, table } },
    );
    setEnCours(false);
    if (!resultat.ok) surEchec(resultat);
  }

  const { csv, pdf } = rapport.export.max_rows;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button loading={enCours} loadingText="Préparation…">
          Exporter
          <ChevronDown aria-hidden="true" className="size-4" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem onSelect={() => void exporter("pdf")}>
          <FileText aria-hidden="true" strokeWidth={1.75} />
          Rapport complet (PDF)
        </DropdownMenuItem>
        <DropdownMenuLabel>Pour un tableur (CSV)</DropdownMenuLabel>
        {[...tableaux, ...rapport.lists].map(({ code, title }) => (
          <DropdownMenuItem
            key={code}
            onSelect={() => void exporter("csv", code)}
          >
            <Tableur aria-hidden="true" strokeWidth={1.75} />
            {title}
          </DropdownMenuItem>
        ))}
        <p className="max-w-72 px-3 pt-2 pb-1.5 text-caption text-texte-2">
          Un export reprend les filtres affichés et est inscrit au journal
          d&apos;audit. Limites : {formatEntier(csv)} lignes en CSV,{" "}
          {formatEntier(pdf)} en PDF.
        </p>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
