"use client";

import { useSearchParams } from "next/navigation";
import { remplacerParametres } from "@/lib/navigation/url";

/**
 * Filtres portés par l'URL : ils survivent au retour arrière et se partagent.
 * Une valeur nulle ou vide retire le paramètre.
 */
export function useParametresUrl() {
  const recherche = useSearchParams();
  return {
    lire: (cle: string) => recherche.get(cle) ?? "",
    modifier: remplacerParametres,
  };
}
