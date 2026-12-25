"use client";

import { useSearchParams } from "next/navigation";
import { remplacerParametres } from "@/lib/navigation/url";

/**
 * Filtres d'une liste courte, gardés dans l'URL : ils survivent au retour
 * arrière et se partagent. Pour une liste paginée, voir `useListe`.
 */
export function useFiltresUrl() {
  const recherche = useSearchParams();
  return {
    lire: (cle: string) => recherche.get(cle) ?? "",
    modifier: remplacerParametres,
  };
}

/** Compare sans accents ni casse, comme la recherche de l'API. */
export function correspond(texte: string, recherche: string): boolean {
  const simplifier = (valeur: string) =>
    valeur.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
  return simplifier(texte).includes(simplifier(recherche));
}
