/**
 * BFF — relais same-origin des sessions actives d'un membre de
 * l'établissement (US-03-05, FR-IAM-013, UX-IAM-03).
 *
 * `GET /api/users/{id}/sessions` relaie `GET /api/v1/users/{id}/sessions`
 * (permission `user.read`). Seules les sessions actives du membre dans
 * l'établissement courant sont exposées, sans jeton ni hachage ; un
 * identifiant non UUID est refusé en `404 USER_NOT_FOUND` sans appel API.
 */

import {
  estIdentifiantUtilisateurValide,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseSessionsMembre,
} from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = { params: Promise<{ id: string }> };

export async function GET(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) {
    return reponseUtilisateurIntrouvable();
  }
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/sessions`,
    { method: "GET" },
    traiterReponseSessionsMembre,
  );
}
