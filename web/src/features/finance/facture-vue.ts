"use client";

import * as React from "react";
import { useQueryClient } from "@tanstack/react-query";
import { ErreurApi, cleLecture, useInvalider } from "@/lib/api/requetes";
import type { FactureDetaillee } from "@/features/finance/types";

/** Refus qui disent que la facture n'est plus celle que l'écran montrait. */
const PERIMEE = [
  "VERSION_CONFLICT",
  "INVOICE_NOT_ISSUED",
  "INVOICE_ALREADY_PAID",
];

/**
 * La facture vue à l'ouverture d'un formulaire, relue seulement sur un conflit.
 * La fiche se relit seule au retour du réseau : suivre sa nouvelle version ferait
 * passer pour une seconde écriture le renvoi de celle dont la réponse s'est
 * perdue.
 */
export function useFactureVue(ouverte: FactureDetaillee, aVerifier: string) {
  const client = useQueryClient();
  const invalider = useInvalider();
  const [facture, setFacture] = React.useState(ouverte);

  async function ecrire(envoi: () => Promise<unknown>) {
    try {
      await envoi();
    } catch (erreur) {
      if (!(erreur instanceof ErreurApi) || !PERIMEE.includes(erreur.code)) {
        throw erreur;
      }
      const chemin = `/finance/invoices/${facture.id}`;
      await invalider(chemin);
      // Annulée ou soldée par un collègue : le refus dit tout, la fiche se met à jour.
      if (erreur.code !== "VERSION_CONFLICT") throw erreur;
      setFacture(
        (vue) => client.getQueryData<FactureDetaillee>(cleLecture(chemin)) ?? vue,
      );
      throw new ErreurApi({
        statut: erreur.statut,
        code: erreur.code,
        message: `La facture a changé pendant votre saisie. ${aVerifier}`,
        details: [],
      });
    }
  }

  return { facture, ecrire };
}
