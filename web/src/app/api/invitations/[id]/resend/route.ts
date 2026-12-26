/**
 * BFF — relais same-origin du renvoi d'une invitation, à la même adresse ou à
 * l'adresse corrigée (US-03-05, UX-IAM-02).
 *
 * `POST /api/invitations/{id}/resend` relaie la même route de l'API (permission
 * `user.create`, identité confirmée pour un rôle sensible). Comme à la création, le
 * jeton du nouveau lien n'est jamais renvoyé au navigateur.
 */

import {
  estIdentifiantUtilisateurValide,
  extraireSaisieRenvoi,
  relayerVersApiUtilisateurs,
  reponseInvitationIntrouvable,
  traiterReponseInvitationCreee,
} from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = { params: Promise<{ id: string }> };

export async function POST(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) return reponseInvitationIntrouvable();
  const saisie = extraireSaisieRenvoi(await request.text());
  if ("reponse" in saisie) return saisie.reponse;
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/invitations/${encodeURIComponent(id)}/resend`,
    { method: "POST", body: JSON.stringify(saisie.corps) },
    traiterReponseInvitationCreee,
  );
}
