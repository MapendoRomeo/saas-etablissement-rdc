"use client";

import * as React from "react";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { ErreurApi } from "@/lib/api/requetes";

type Echec = { ok: false; code: string; details: string[]; requestId?: string };

/**
 * Confirmation d'identité des rôles sensibles (architecture § 7.4). Les appels
 * des comptes et des rôles rendent `{ ok: false, code }` au lieu de lever : c'est
 * ici, et nulle part ailleurs, qu'ils rejoignent la confirmation commune.
 *
 * L'appel reprend tout seul une fois l'identité confirmée ; abandonné, il rend
 * `STEP_UP_REQUIRED` et rien n'a été enregistré.
 */
export function useConfirmationRole(
  action: string,
  description = "Ce rôle ouvre l'argent, les comptes ou les droits de l'établissement. Confirmez que c'est bien vous.",
) {
  const { executer, dialogue } = useConfirmationIdentite(action, description);

  const confirmer = React.useCallback(
    async <T extends { ok: boolean }>(
      appel: () => Promise<T | Echec>,
    ): Promise<T | Echec> => {
      try {
        return await executer(async () => {
          const resultat = await appel();
          if ("code" in resultat && resultat.code === "STEP_UP_REQUIRED") {
            throw new ErreurApi({ ...resultat, statut: 401, message: "" });
          }
          return resultat;
        });
      } catch (erreur) {
        if (!(erreur instanceof ErreurApi)) throw erreur;
        const { code, details, requestId } = erreur;
        return { ok: false, code, details, requestId };
      }
    },
    [executer],
  );

  return { confirmer, dialogue };
}
