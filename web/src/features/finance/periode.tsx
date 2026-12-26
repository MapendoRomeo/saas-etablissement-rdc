"use client";

/** Bornes d'une liste, « Du … au … », tenues dans l'adresse (`from`, `to`). */

import * as React from "react";
import { useSearchParams } from "next/navigation";
import { DateField } from "@/components/patterns/date-field";

export function ChampsPeriode({
  prefixe,
  du: libelleDu = "Du",
  modifier,
}: {
  /** Distingue les champs de deux listes d'un même écran. */
  prefixe: string;
  du?: string;
  modifier: (changements: Record<string, string | null>) => void;
}) {
  const recherche = useSearchParams();
  const du = recherche.get("from") ?? "";
  const au = recherche.get("to") ?? "";
  return (
    <div className="flex flex-wrap items-center gap-2 text-small">
      <label htmlFor={`${prefixe}-du`}>{libelleDu}</label>
      <DateField
        id={`${prefixe}-du`}
        value={du}
        max={au || undefined}
        className="w-40"
        onChange={(e) => modifier({ from: e.target.value || null })}
      />
      <label htmlFor={`${prefixe}-au`}>au</label>
      <DateField
        id={`${prefixe}-au`}
        value={au}
        min={du || undefined}
        className="w-40"
        onChange={(e) => modifier({ to: e.target.value || null })}
      />
    </div>
  );
}
