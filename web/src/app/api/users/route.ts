/**
 * BFF — relais same-origin de la liste des utilisateurs de l'établissement
 * (US-03-05, FR-IAM-001, UX-IAM-01).
 *
 * `GET /api/users` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/users` (permission `user.read`). La
 * réponse est assainie : membres (`users`) et invitations en attente
 * (`invitations`, sans jeton). Sans cookie, `401 SESSION_INVALID` générique
 * sans appel API ; un `401` de l'API purge les cookies de session.
 */

import {
  relayerVersApiUtilisateurs,
  traiterReponseListeUtilisateurs,
} from "@/lib/auth/bff-utilisateurs";

export async function GET(request: Request): Promise<Response> {
  return relayerVersApiUtilisateurs(
    request,
    "/api/v1/users",
    { method: "GET" },
    traiterReponseListeUtilisateurs,
  );
}
