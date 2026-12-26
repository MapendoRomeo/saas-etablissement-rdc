/**
 * BFF — relais same-origin de révocation de toutes les autres sessions
 * (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
 *
 * `POST /api/auth/sessions/revoke-others` lit le cookie `HttpOnly`
 * `saas_access` et relaie `POST /api/v1/auth/sessions/revoke-others` avec
 * `Authorization: Bearer`. La session courante n'est jamais révoquée ; les
 * autres sessions actives de l'utilisateur authentifié le sont immédiatement.
 * La réponse ne contient que le compteur assaini `{ revoked_count }`.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import { reponseErreurBff } from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";
import {
  MESSAGE_SESSIONS_INDISPONIBLE,
  traiterReponseRevocationAutres,
} from "@/lib/auth/bff-sessions";

export async function POST(request: Request): Promise<Response> {
  return avecSession(request, MESSAGE_SESSIONS_INDISPONIBLE, async (accessToken) => {
    let reponseApi: Response;
    try {
      reponseApi = await appelerApi(
        request,
        "/api/v1/auth/sessions/revoke-others",
        {
          method: "POST",
          headers: { Authorization: `Bearer ${accessToken}` },
        },
      );
    } catch {
      return reponseErreurBff(
        503,
        "SERVICE_UNAVAILABLE",
        MESSAGE_SESSIONS_INDISPONIBLE,
      );
    }

    let texte: string;
    try {
      texte = await reponseApi.text();
    } catch {
      return reponseErreurBff(
        502,
        "INTERNAL_ERROR",
        MESSAGE_SESSIONS_INDISPONIBLE,
      );
    }

    return traiterReponseRevocationAutres(texte, reponseApi.status);
  });
}
