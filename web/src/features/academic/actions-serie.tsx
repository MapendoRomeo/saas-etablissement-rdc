"use client";

import { useFormContext } from "react-hook-form";
import { ActionsFormulaire } from "@/components/formulaire";
import { Button } from "@/components/ui/button";

/**
 * Boutons d'une création répétée (classes parallèles, matières) : « … et
 * continuer » garde la feuille ouverte. `surChoix` dit, avant l'envoi, si la
 * saisie continue.
 */
export function ActionsSerie({
  libelle,
  libelleSuite,
  surChoix,
  surAnnulation,
}: {
  libelle: string;
  libelleSuite: string;
  surChoix: (continuer: boolean) => void;
  surAnnulation: () => void;
}) {
  const { formState } = useFormContext();
  return (
    // La touche Entrée passe aussi par le bouton principal.
    <div onClickCapture={() => surChoix(false)}>
      <ActionsFormulaire libelle={libelle} surAnnulation={surAnnulation}>
        <Button
          variant="ghost"
          disabled={formState.isSubmitting}
          onClick={(evenement) => {
            surChoix(true);
            evenement.currentTarget.form?.requestSubmit();
          }}
        >
          {libelleSuite}
        </Button>
      </ActionsFormulaire>
    </div>
  );
}
