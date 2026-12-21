/**
 * BFF — relais same-origin de la désactivation d'un utilisateur
 * (US-03-05, FR-IAM-011, FR-IAM-015, UX-IAM-03).
 *
 * `POST /api/users/{id}/deactivate` relaie `POST /api/v1/users/{id}/deactivate`
 * (permission `user.disable`). La désactivation prend effet immédiatement et
 * révoque les sessions du membre ; les refus métier (`409 LAST_ACTIVE_ADMIN`,
 * `409 USER_STATE_INVALID`, `403 FORBIDDEN`, `404 USER_NOT_FOUND`) sont
 * relayés tels quels. Un identifiant non UUID est refusé en `404` sans appel.
 */

import {
  estIdentifiantUtilisateurValide,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseTransitionUtilisateur,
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
    `/api/v1/users/${encodeURIComponent(id)}/deactivate`,
    { method: "POST" },
    traiterReponseTransitionUtilisateur,
  );
}
