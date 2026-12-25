"use client";

import { z } from "zod";
import {
  ActionsFormulaire,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

const schemaMotif = z.object({
  reason: z
    .string()
    .trim()
    .min(5, "Indiquez le motif, en 5 caractères au moins.")
    .max(500, "500 caractères au maximum."),
});

export type DemandeMotif = {
  titre: string;
  consequence: string;
  action: string;
  /** Rejette avec une `ErreurApi` en cas de refus : le dialogue l'affiche. */
  confirmer: (motif: string) => Promise<unknown>;
};

/** Retour en arrière exceptionnel : le motif est conservé dans le journal. */
export function DialogueMotif({
  ouvert,
  demande,
  surFermeture,
}: {
  ouvert: boolean;
  demande: DemandeMotif | null;
  surFermeture: () => void;
}) {
  return (
    <Dialog
      open={ouvert}
      onOpenChange={(suivant) => {
        if (!suivant) surFermeture();
      }}
    >
      {demande ? (
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>{demande.titre}</DialogTitle>
            <DialogDescription>{demande.consequence}</DialogDescription>
          </DialogHeader>
          <FormulaireMotif demande={demande} surFermeture={surFermeture} />
        </DialogContent>
      ) : null}
    </Dialog>
  );
}

function FormulaireMotif({
  demande,
  surFermeture,
}: {
  demande: DemandeMotif;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaMotif,
    valeurs: { reason: "" },
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async ({ reason }) => {
        await demande.confirmer(reason);
        surFermeture();
      }}
    >
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        aide="Il figure dans le journal d'audit, avec votre nom."
        lignes={3}
        maxLength={500}
      />
      <ActionsFormulaire libelle={demande.action} surAnnulation={surFermeture} />
    </Formulaire>
  );
}
