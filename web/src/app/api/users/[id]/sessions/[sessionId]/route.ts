/**
 * BFF — relais same-origin de la fermeture d'une seule session d'un membre
 * (US-03-05, FR-IAM-011, UX-IAM-03).
 *
 * `DELETE /api/users/{id}/sessions/{sessionId}` relaie la même route de l'API
 * (permission `user.session.revoke`). Un identifiant non UUID est refusé en `404`
 * sans appel.
 */

import {
  estIdentifiantUtilisateurValide,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseVide,
} from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = { params: Promise<{ id: string; sessionId: string }> };

export async function DELETE(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id, sessionId } = await contexte.params;
  if (
    !estIdentifiantUtilisateurValide(id) ||
    !estIdentifiantUtilisateurValide(sessionId)
  ) {
    return reponseUtilisateurIntrouvable();
  }
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/sessions/${encodeURIComponent(sessionId)}`,
    { method: "DELETE" },
    traiterReponseVide,
  );
}
