"use client";

import * as React from "react";
import * as TabsPrimitive from "@radix-ui/react-tabs";
import { useSearchParams } from "next/navigation";
import { PastilleGlissante } from "@/components/patterns/pastille-glissante";
import { remplacerParametres } from "@/lib/navigation/url";
import { PARAMETRE_ANNEE } from "@/lib/session/annee";
import { cn } from "@/lib/utils";

export type Onglet = {
  cle: string;
  libelle: string;
  /** Effectif affiché après le libellé. */
  nombre?: number;
  contenu: React.ReactNode;
};

export type OngletsProps = {
  /** Six au plus ; au-delà, revoir le découpage de l'écran. */
  onglets: readonly Onglet[];
  /** Décrit le groupe aux lecteurs d'écran. */
  libelle: string;
  /** Paramètre d'URL qui retient l'onglet ouvert. */
  parametre?: string;
  className?: string;
};

/**
 * Onglets en capsules d'une fiche. L'onglet ouvert est dans l'URL : un lien y
 * mène et le retour arrière le retrouve. Seul l'onglet ouvert est monté.
 */
export function Onglets({
  onglets,
  libelle,
  parametre = "onglet",
  className,
}: OngletsProps) {
  const recherche = useSearchParams();
  const demande = recherche.get(parametre);
  const ouvert =
    onglets.find((onglet) => onglet.cle === demande)?.cle ?? onglets[0]?.cle;

  function ouvrir(cle: string) {
    // Filtres et page appartiennent à l'onglet quitté : seule l'année reste.
    remplacerParametres(
      { [parametre]: cle === onglets[0]?.cle ? null : cle },
      { conserver: [PARAMETRE_ANNEE] },
    );
  }

  return (
    <TabsPrimitive.Root
      value={ouvert}
      onValueChange={ouvrir}
      className={cn("flex flex-col gap-6", className)}
    >
      <TabsPrimitive.List
        aria-label={libelle}
        className="relative -mx-1 flex max-w-full gap-1 self-start overflow-x-auto rounded-full bg-structure p-1 [scrollbar-width:none]"
      >
        <PastilleGlissante
          selecteur='[data-state="active"]'
          cle={ouvert}
          className="bg-encre"
        />
        {onglets.map((onglet) => (
          <TabsPrimitive.Trigger
            key={onglet.cle}
            value={onglet.cle}
            className="group/onglet relative inline-flex min-h-11 shrink-0 items-center gap-1.5 rounded-full px-4 text-small font-semibold text-texte-2 transition-colors duration-200 hover:text-texte-1 focus-visible:-outline-offset-3 data-[state=active]:text-sur-encre data-[state=active]:focus-visible:outline-sur-encre md:min-h-9 pointer-coarse:min-h-11"
          >
            {onglet.libelle}
            {onglet.nombre !== undefined ? (
              <span className="text-caption font-medium tabular opacity-75">
                {onglet.nombre}
              </span>
            ) : null}
          </TabsPrimitive.Trigger>
        ))}
      </TabsPrimitive.List>
      {onglets.map((onglet) => (
        <TabsPrimitive.Content
          key={onglet.cle}
          value={onglet.cle}
          className="animate-page rounded-md"
        >
          {onglet.contenu}
        </TabsPrimitive.Content>
      ))}
    </TabsPrimitive.Root>
  );
}
