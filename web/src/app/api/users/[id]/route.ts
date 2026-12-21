/**
 * BFF — relais same-origin de la fiche d'un utilisateur de l'établissement
 * (US-03-05, FR-IAM-001, UX-IAM-03).
 *
 * `GET /api/users/{id}` relaie `GET /api/v1/users/{id}` (permission
 * `user.read`). Un identifiant qui n'est pas un UUID est refusé en
 * `404 USER_NOT_FOUND` générique sans appel à l'API ; un membre d'un autre
 * établissement reste introuvable.
 */

import {
  estIdentifiantUtilisateurValide,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseUtilisateur,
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
    `/api/v1/users/${encodeURIComponent(id)}`,
    { method: "GET" },
    traiterReponseUtilisateur,
  );
}
