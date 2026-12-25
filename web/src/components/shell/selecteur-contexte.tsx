"use client";

import { ArrowLeftRight, ChevronsUpDown } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { naviguerVers } from "@/lib/navigation";
import { useAnnee } from "@/lib/session/annee";
import { useSession } from "@/lib/session/session";
import type { StatutAnnee } from "@/lib/session/types";

const STATUTS: Record<StatutAnnee, string> = {
  planned: "En préparation",
  active: "En cours",
  closed: "Clôturée",
  archived: "Archivée",
};

/** Établissement et année de travail, toujours visibles en tête de barre. */
export function SelecteurContexte() {
  const { tenant } = useSession();
  const { annee, annees, choisir } = useAnnee();
  const libelleAnnee = annee ? `Année ${annee.name}` : "Aucune année scolaire";

  return (
    <div className="px-3 pt-3">
      <DropdownMenu>
        <DropdownMenuTrigger
          aria-label={`Contexte de travail : ${tenant.name}, ${libelleAnnee}. Changer`}
          // L'étiquette du cahier : l'école et l'année, sur fond blanc.
          className="flex w-full items-center gap-2 rounded-lg bg-selection-nav px-3.5 py-2.5 text-left shadow-posee transition-transform duration-150 ease-out active:scale-[0.985]"
        >
          <span className="flex min-w-0 flex-1 flex-col">
            <span className="truncate text-[15px] leading-5 font-semibold tracking-[-0.01em]">
              {tenant.name}
            </span>
            {/* Une espace, invisible ici : sans elle, les deux lignes se lisent en
                un seul mot et ne correspondent plus au nom du bouton. */}
            {" "}
            <span className="truncate text-caption text-texte-2">
              {libelleAnnee}
            </span>
          </span>
          <ChevronsUpDown
            aria-hidden="true"
            className="size-4 shrink-0 text-texte-3"
          />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="w-64">
          {annees.length > 0 ? (
            <>
              <DropdownMenuLabel>Année scolaire</DropdownMenuLabel>
              <DropdownMenuRadioGroup
                value={annee?.id ?? ""}
                onValueChange={choisir}
              >
                {annees.map((element) => (
                  <DropdownMenuRadioItem key={element.id} value={element.id}>
                    <span className="flex min-w-0 flex-col">
                      <span className="truncate">{element.name}</span>
                      <span className="text-caption text-texte-2">
                        {STATUTS[element.status]}
                      </span>
                    </span>
                  </DropdownMenuRadioItem>
                ))}
              </DropdownMenuRadioGroup>
              <DropdownMenuSeparator />
            </>
          ) : null}
          <DropdownMenuItem
            onSelect={() => naviguerVers("/connexion/etablissement")}
          >
            <ArrowLeftRight aria-hidden="true" strokeWidth={1.75} />
            Changer d&apos;établissement
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
