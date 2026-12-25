"use client";

/** Dialogue d'une décision motivée : refus, annulation, contre-écriture. */

import * as React from "react";
import { useFormContext } from "react-hook-form";
import { z } from "zod";
import {
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

const schema = z.object({
  motif: z
    .string()
    .trim()
    .min(5, "Expliquez en quelques mots (5 caractères au moins).")
    .max(500, "500 caractères au maximum."),
});

type SaisieMotifProps = {
  surFermeture: () => void;
  libelle?: string;
  aide?: string;
  /** Libellé du bouton : l'effet, jamais « OK ». */
  action: string;
  actionEnCours?: string;
  /**
   * Libellé du retour sans rien faire. À préciser quand l'action est elle-même
   * une annulation : « Garder le paiement » plutôt que deux « Annuler ».
   */
  retour?: string;
  /** Refus, annulation ou contre-écriture : bouton rouge. */
  destructif?: boolean;
  /** Une `ErreurApi` levée s'affiche dans le dialogue, resté ouvert. */
  surEnvoi: (motif: string) => Promise<unknown>;
  children?: React.ReactNode;
};

export type DialogueMotifProps = SaisieMotifProps & {
  ouvert: boolean;
  titre: string;
  description: React.ReactNode;
};

export function DialogueMotif({
  ouvert,
  titre,
  description,
  ...saisie
}: DialogueMotifProps) {
  return (
    <Dialog
      open={ouvert}
      onOpenChange={(suivant) => {
        if (!suivant) saisie.surFermeture();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>{titre}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <SaisieMotif {...saisie} />
      </DialogContent>
    </Dialog>
  );
}

function SaisieMotif({
  surFermeture,
  libelle = "Motif",
  aide,
  action,
  actionEnCours,
  retour = "Annuler",
  destructif = false,
  surEnvoi,
  children,
}: SaisieMotifProps) {
  const formulaire = useFormulaire({ schema, valeurs: { motif: "" } });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async ({ motif }) => {
        await surEnvoi(motif);
        surFermeture();
      }}
      correspondances={{ reason: "motif", note: "motif" }}
    >
      {children}
      <ChampZoneTexte
        nom="motif"
        libelle={libelle}
        aide={aide}
        lignes={3}
        maxLength={500}
      />
      <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
        <Retour libelle={retour} surRetour={surFermeture} />
        <Envoi
          libelle={action}
          libelleEnCours={actionEnCours}
          destructif={destructif}
        />
      </div>
    </Formulaire>
  );
}

function Retour({
  libelle,
  surRetour,
}: {
  libelle: string;
  surRetour: () => void;
}) {
  const { formState } = useFormContext();
  return (
    <Button
      variant="secondary"
      disabled={formState.isSubmitting}
      onClick={surRetour}
    >
      {libelle}
    </Button>
  );
}

function Envoi({
  libelle,
  libelleEnCours,
  destructif,
}: {
  libelle: string;
  libelleEnCours?: string;
  destructif: boolean;
}) {
  const { formState } = useFormContext();
  return (
    <Button
      type="submit"
      variant={destructif ? "destructive" : "primary"}
      loading={formState.isSubmitting}
      loadingText={libelleEnCours}
    >
      {libelle}
    </Button>
  );
}
