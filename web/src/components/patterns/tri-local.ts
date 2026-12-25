"use client";

import * as React from "react";
import type { TriTableau } from "@/components/patterns/tableau";

type Valeur = string | number | null | undefined;

/**
 * Tri d'une liste déjà entière dans la page. `valeurs` donne, par clé de colonne,
 * ce qui se compare ; à déclarer hors du composant. Une valeur absente reste en
 * fin de liste dans les deux sens. Une liste paginée par l'API se trie par
 * l'API : voir `useListe`.
 */
export function useTriLocal<T>(
  lignes: readonly T[],
  valeurs: Readonly<Record<string, (ligne: T) => Valeur>>,
) {
  const [tri, setTri] = React.useState<TriTableau | null>(null);
  const triees = React.useMemo(() => {
    const valeur = tri ? valeurs[tri.cle] : undefined;
    if (!tri || !valeur) return lignes;
    const signe = tri.sens === "asc" ? 1 : -1;
    return [...lignes].sort((a, b) => {
      const [x, y] = [valeur(a), valeur(b)];
      if (x == null || y == null) return Number(x == null) - Number(y == null);
      return typeof x === "number" && typeof y === "number"
        ? signe * (x - y)
        : signe * String(x).localeCompare(String(y), "fr");
    });
  }, [lignes, tri, valeurs]);
  const surTri = React.useCallback((cle: string) => {
    setTri((actuel) => ({
      cle,
      sens: actuel?.cle === cle && actuel.sens === "asc" ? "desc" : "asc",
    }));
  }, []);
  return { lignes: triees, tri, surTri };
}
