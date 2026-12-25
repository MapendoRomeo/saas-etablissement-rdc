/**
 * BFF — relais same-origin de la liste des sessions et appareils de
 * l'utilisateur connecté (US-02-06, FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
 *
 * `GET /api/auth/sessions` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/auth/sessions`. L'API ne retourne que
 * les sessions de l'utilisateur authentifié ; le BFF assainit la réponse
 * (aucun jeton ni champ inattendu). Sans cookie, `401 SESSION_INVALID`
 * générique sans appel API ; un `401` de l'API purge les cookies de session.
 */

import {
  baseApi,
  reponseErreurBff,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";
import {
  MESSAGE_SESSIONS_INDISPONIBLE,
  traiterReponseListeSessions,
} from "@/lib/auth/bff-sessions";

const DELAI_IMPLICITE_MS = 10_000;

function signalDelai(): AbortSignal | undefined {
  return typeof AbortSignal.timeout === "function"
    ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
    : undefined;
}

export async function GET(request: Request): Promise<Response> {
  return avecSession(request, MESSAGE_SESSIONS_INDISPONIBLE, async (accessToken) => {
    let reponseApi: Response;
    try {
      reponseApi = await fetch(`${baseApi()}/api/v1/auth/sessions`, {
        method: "GET",
        headers: {
          Accept: "application/json",
          Authorization: `Bearer ${accessToken}`,
        },
        cache: "no-store",
        signal: signalDelai(),
      });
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

    return traiterReponseListeSessions(texte, reponseApi.status);
  });
}
