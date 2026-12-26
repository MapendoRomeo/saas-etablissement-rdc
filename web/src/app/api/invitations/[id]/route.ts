/**
 * BFF — relais same-origin de l'annulation d'une invitation (US-03-05, UX-IAM-02).
 *
 * `DELETE /api/invitations/{id}` relaie la même route de l'API (permission
 * `user.create`). Le lien déjà parti ne vaut plus rien.
 */

import {
  estIdentifiantUtilisateurValide,
  relayerVersApiUtilisateurs,
  reponseInvitationIntrouvable,
  traiterReponseVide,
} from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = { params: Promise<{ id: string }> };

export async function DELETE(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) return reponseInvitationIntrouvable();
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/invitations/${encodeURIComponent(id)}`,
    { method: "DELETE" },
    traiterReponseVide,
  );
}
