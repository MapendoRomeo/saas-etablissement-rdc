/**
 * BFF — relais same-origin de la révocation des sessions d'un membre de
 * l'établissement (US-03-05, FR-IAM-013, UX-IAM-03).
 *
 * `POST /api/users/{id}/sessions/revoke` relaie
 * `POST /api/v1/users/{id}/sessions/revoke` (permission `user.session.revoke`).
 * Toutes les sessions actives du membre dans l'établissement courant sont
 * révoquées immédiatement ; la réponse ne contient que le compteur
 * `{ sessions_revoked }`. Un identifiant non UUID est refusé en `404` sans
 * appel API.
 */

import {
  estIdentifiantUtilisateurValide,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseRevocationSessionsMembre,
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
    `/api/v1/users/${encodeURIComponent(id)}/sessions/revoke`,
    { method: "POST" },
    traiterReponseRevocationSessionsMembre,
  );
}
