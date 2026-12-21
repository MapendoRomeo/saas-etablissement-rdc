/**
 * BFF — relais same-origin de l'archivage logique d'un utilisateur
 * (US-03-05, FR-IAM-011, FR-IAM-015, UX-IAM-03).
 *
 * `POST /api/users/{id}/archive` relaie `POST /api/v1/users/{id}/archive`
 * (permission `user.disable` : aucune permission `user.archive` dédiée dans
 * le catalogue US-03-01). L'archivage est logique : la ligne d'appartenance,
 * le compte et l'historique (audit, sessions, invitations) sont conservés ;
 * les refus métier (`409 LAST_ACTIVE_ADMIN`, `409 USER_STATE_INVALID`,
 * `403 FORBIDDEN`, `404 USER_NOT_FOUND`) sont relayés tels quels.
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
    `/api/v1/users/${encodeURIComponent(id)}/archive`,
    { method: "POST" },
    traiterReponseTransitionUtilisateur,
  );
}
