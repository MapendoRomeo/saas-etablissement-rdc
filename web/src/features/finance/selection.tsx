"use client";

/** Choix de plusieurs lignes d'une liste paginée, pour agir sur toutes. */

import * as React from "react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";

/**
 * Le choix survit au changement de page, pas à celui des filtres : une ligne
 * qu'on ne voit plus ne doit pas être traitée par surprise. `cle` change avec eux.
 */
export function useSelection(cle: string) {
  const [etat, setEtat] = React.useState({
    cle,
    choisis: new Set<string>() as ReadonlySet<string>,
  });
  if (etat.cle !== cle) setEtat({ cle, choisis: new Set() });
  const definir = (choisis: ReadonlySet<string>) => setEtat({ cle, choisis });
  return {
    choisis: etat.choisis,
    vider: () => definir(new Set()),
    basculer: (ids: readonly string[], choisi: boolean) => {
      const suivants = new Set(etat.choisis);
      for (const id of ids) {
        if (choisi) suivants.add(id);
        else suivants.delete(id);
      }
      definir(suivants);
    },
  };
}

export type Selection = ReturnType<typeof useSelection>;

export function CaseLigne({
  selection,
  id,
  libelle,
}: {
  selection: Selection;
  id: string;
  /** « Choisir Aline Kabila ». */
  libelle: string;
}) {
  return (
    <Checkbox
      aria-label={libelle}
      checked={selection.choisis.has(id)}
      onCheckedChange={(coche) => selection.basculer([id], coche === true)}
    />
  );
}

/** « Choisir toute la page », ou l'inverse quand elle l'est déjà. */
export function ChoisirLaPage({
  selection,
  ids,
  libelle = "Choisir toute la page",
}: {
  selection: Selection;
  ids: readonly string[];
  libelle?: string;
}) {
  if (ids.length === 0) return null;
  const tous = ids.every((id) => selection.choisis.has(id));
  return (
    <Button variant="ghost" onClick={() => selection.basculer(ids, !tous)}>
      {tous ? "Ne plus choisir la page" : libelle}
    </Button>
  );
}
