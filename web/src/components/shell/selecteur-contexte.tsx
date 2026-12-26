"use client";

import * as React from "react";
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
import { NomEcole } from "@/components/shell/nom-ecole";
import type { Ecole } from "@/features/tenant/types";
import { urlApi } from "@/lib/api/client";
import { useLecture } from "@/lib/api/requetes";
import { naviguerVers } from "@/lib/navigation";
import { estPlateformeSeule } from "@/lib/navigation/plan";
import { useAnnee } from "@/lib/session/annee";
import { useSession } from "@/lib/session/session";
import type { StatutAnnee } from "@/lib/session/types";

const STATUTS: Record<StatutAnnee, string> = {
  planned: "En préparation",
  active: "En cours",
  closed: "Clôturée",
  archived: "Archivée",
};

/**
 * Logo de l'école, s'il existe. Après le nom et masqué jusqu'à son arrivée : il
 * ne déplace aucun texte. Décoratif, le nom est écrit à côté.
 */
function LogoEcole() {
  // Sans appel : quand l'écran de l'identité a lu l'école, un logo remplacé ou
  // retiré se voit aussitôt ici.
  const { data: ecole } = useLecture<Ecole>("/school", { actif: false });
  if (ecole && !ecole.logo) return null;
  return <ImageLogo key={ecole?.logo?.id} version={ecole?.logo?.id} />;
}

function ImageLogo({ version }: { version?: string }) {
  const [etat, setEtat] = React.useState<"attente" | "pret" | "absent">(
    "attente",
  );
  if (etat === "absent") return null;
  return (
    // eslint-disable-next-line @next/next/no-img-element -- lue avec la session
    <img
      src={urlApi("/school/images/logo", { v: version })}
      alt=""
      width={36}
      height={36}
      hidden={etat === "attente"}
      onLoad={() => setEtat("pret")}
      onError={() => setEtat("absent")}
      className="size-9 shrink-0 rounded-sm bg-papier object-contain"
    />
  );
}

/** Établissement et année de travail, toujours visibles en tête de barre. */
export function SelecteurContexte() {
  const session = useSession();
  const { tenant } = session;
  const { annee, annees, choisir } = useAnnee();
  // Un compte de la plateforme n'a pas d'année à ouvrir : rien ne lui manque.
  const sansAnnee = estPlateformeSeule(session)
    ? "Plateforme"
    : "Aucune année scolaire";
  const libelleAnnee = annee ? `Année ${annee.name}` : sansAnnee;

  return (
    <div className="px-3 pt-3">
      <DropdownMenu>
        <DropdownMenuTrigger
          aria-label={`Contexte de travail : ${tenant.name}, ${libelleAnnee}. Changer`}
          // L'étiquette du cahier : l'école et l'année, sur fond blanc.
          className="flex w-full items-center gap-2 rounded-lg bg-selection-nav px-3.5 py-2.5 text-left shadow-posee transition-transform duration-150 ease-out active:scale-[0.985]"
        >
          <span className="flex min-w-0 flex-1 flex-col">
            <NomEcole
              nom={tenant.name}
              className="text-small font-semibold"
            />
            {/* Une espace, invisible ici : sans elle, les deux lignes se lisent en
                un seul mot et ne correspondent plus au nom du bouton. */}
            {" "}
            <span className="truncate text-caption text-texte-2">
              {libelleAnnee}
            </span>
          </span>
          <LogoEcole />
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
