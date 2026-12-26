/**
 * BFF — relais same-origin de la réactivation d'un compte (US-03-05, FR-IAM-001,
 * UX-IAM-03).
 *
 * `POST /api/users/{id}/reactivate` relaie `POST /api/v1/users/{id}/reactivate`
 * (permission `user.disable`) avec les attributions gardées. Rendre un rôle sensible
 * demande une identité confirmée ; les refus métier (`409 USER_STATE_INVALID`,
 * `409 EMPLOYEE_SUSPENDED`, `403 PRIVILEGE_ESCALATION`…) sont relayés tels quels.
 */

import {
  estIdentifiantUtilisateurValide,
  extraireSaisieReactivation,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseReactivation,
} from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = { params: Promise<{ id: string }> };

export async function POST(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) {
    return reponseUtilisateurIntrouvable();
  }
  const saisie = extraireSaisieReactivation(await request.text());
  if ("reponse" in saisie) return saisie.reponse;
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/reactivate`,
    { method: "POST", body: JSON.stringify(saisie.corps) },
    traiterReponseReactivation,
  );
}
