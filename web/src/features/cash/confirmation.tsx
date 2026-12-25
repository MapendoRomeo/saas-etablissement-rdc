"use client";

import * as React from "react";
import { StepUpDialog } from "@/features/auth/step-up-dialog";
import { ErreurApi } from "@/lib/api/requetes";

type Attente = { reprendre: () => void; abandonner: () => void };

/**
 * Actions protégées par une confirmation d'identité : annulation, remboursement,
 * paie. L'API la réclame à chacun, avec ou sans second facteur ; l'action reprend
 * toute seule une fois l'identité confirmée, et n'est jamais renvoyée sinon.
 *
 * @example
 * const { executer, dialogue } = useConfirmationIdentite("payment.reverse");
 * await executer(() => annuler.mutateAsync(saisie));
 */
export function useConfirmationIdentite(action: string, description?: string) {
  const [attente, setAttente] = React.useState<Attente | null>(null);

  const executer = React.useCallback(async function executer<T>(
    appel: () => Promise<T>,
  ): Promise<T> {
    try {
      return await appel();
    } catch (erreur) {
      if (!(erreur instanceof ErreurApi) || erreur.code !== "STEP_UP_REQUIRED") {
        throw erreur;
      }
      const { statut, code } = erreur;
      await new Promise<void>((resoudre, rejeter) =>
        setAttente({
          reprendre: resoudre,
          abandonner: () =>
            rejeter(
              new ErreurApi({
                statut,
                code,
                message:
                  "Votre identité n'a pas été confirmée : rien n'a été enregistré.",
                details: [],
              }),
            ),
        }),
      );
      return appel();
    }
  }, []);

  const dialogue = (
    <StepUpDialog
      open={attente !== null}
      action={action}
      description={description}
      onOpenChange={(ouvert) => {
        if (ouvert) return;
        setAttente(null);
        // Le dialogue se ferme aussi juste avant de signaler la réussite : la
        // promesse ne retient que la première issue.
        setTimeout(() => attente?.abandonner(), 0);
      }}
      onVerified={() => attente?.reprendre()}
    />
  );

  return { executer, dialogue };
}
