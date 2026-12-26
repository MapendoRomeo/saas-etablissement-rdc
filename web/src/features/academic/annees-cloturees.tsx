"use client";

import { useFormContext, useWatch } from "react-hook-form";
import { Alerte } from "@/components/patterns/alerte";

/**
 * Avant d'enregistrer un nouveau nom (BR-ACD-09) : les années clôturées qui s'en servent
 * le montreront aussi. Les bulletins publiés, eux, gardent celui de leur jour.
 */
export function AnneesCloturees({
  annees,
  champs,
}: {
  annees: readonly string[] | undefined;
  /** Champs dont la valeur se lit dans une année passée. */
  champs: readonly string[];
}) {
  const { control, formState } = useFormContext();
  const actuelles = useWatch({ control, name: champs as string[] });
  const initiales = formState.defaultValues ?? {};
  const change = champs.some(
    (champ, rang) =>
      String(actuelles[rang] ?? "").trim() !== String(initiales[champ] ?? ""),
  );
  if (!annees?.length || !change) return null;
  return (
    <Alerte
      ton="attention"
      titre={
        annees.length > 1
          ? `${annees.length} années clôturées montreront aussi ce changement : ${new Intl.ListFormat("fr").format(annees)}.`
          : `L'année ${annees[0]}, clôturée, montrera aussi ce changement.`
      }
    >
      Les bulletins déjà publiés gardent l&apos;ancien nom, et le journal
      d&apos;audit aussi.
    </Alerte>
  );
}
