/**
 * BFF — relais same-origin du lien de réinitialisation envoyé à un membre
 * (US-03-05, FR-IAM-011).
 *
 * `POST /api/users/{id}/password-reset` relaie `POST
 * /api/v1/users/{id}/password-reset` (permission `user.disable`, identité
 * confirmée). Le lien part à l'adresse du membre : le navigateur de
 * l'administrateur n'apprend que si le message est parti. Un identifiant non UUID
 * est refusé en `404` sans appel.
 */

import {
  estIdentifiantUtilisateurValide,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseEnvoiLien,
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
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/password-reset`,
    { method: "POST" },
    traiterReponseEnvoiLien,
  );
}
