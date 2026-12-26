"use client";

import { useSearchParams } from "next/navigation";
import type { TriTableau } from "@/components/patterns/tableau";
import { remplacerParametres } from "@/lib/navigation/url";

/**
 * Filtres d'une liste courte, gardés dans l'URL : ils survivent au retour
 * arrière et se partagent. Pour une liste paginée, voir `useListe`.
 */
export function useFiltresUrl() {
  const recherche = useSearchParams();
  const sort = recherche.get("sort");
  const tri: TriTableau | null = sort
    ? {
        cle: sort.replace(/^-/, ""),
        sens: sort.startsWith("-") ? "desc" : "asc",
      }
    : null;
  return {
    lire: (cle: string) => recherche.get(cle) ?? "",
    modifier: remplacerParametres,
    /** Tri envoyé à l'API, et de quoi le changer depuis un en-tête de colonne. */
    sort: sort ?? undefined,
    tri,
    surTri: (cle: string) =>
      remplacerParametres({
        sort: tri?.cle === cle && tri.sens === "asc" ? `-${cle}` : cle,
      }),
  };
}

/** Compare sans accents ni casse, comme la recherche de l'API. */
export function correspond(texte: string, recherche: string): boolean {
  const simplifier = (valeur: string) =>
    valeur.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
  return simplifier(texte).includes(simplifier(recherche));
}
