"use client";

import { CHEMIN_DEMANDES, type Demande } from "@/features/demandes/donnees";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatNombre } from "@/lib/format";

const RELECTURE_MS = 5 * 60_000;

/**
 * Demandes d'inscription à traiter, à côté de leur entrée du menu (UX-PLT-03). Rien
 * s'il n'y en a pas, ou si le nombre n'a pas pu être lu : l'écran, lui, le dira.
 */
export function CompteurDemandes() {
  const { data } = useLecture<PageApi<Demande>>(CHEMIN_DEMANDES, {
    parametres: { status: "received", page_size: 1 },
    fraicheur: RELECTURE_MS,
    intervalle: RELECTURE_MS,
  });
  if (!data?.total) return null;
  const nombre = formatNombre(data.total);
  return (
    <>
      <span
        aria-hidden="true"
        className="ml-auto shrink-0 rounded-full bg-info-fond px-2 text-caption font-semibold text-info tabular"
      >
        {nombre}
      </span>
      <span className="sr-only">{`(${nombre} à traiter)`}</span>
    </>
  );
}
