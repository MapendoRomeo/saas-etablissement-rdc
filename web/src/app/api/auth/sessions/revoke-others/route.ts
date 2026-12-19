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

import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  lireCookie,
  reponseErreurBff,
} from "@/lib/auth/bff-session";
import {
  MESSAGE_SESSIONS_INDISPONIBLE,
  traiterReponseRevocationAutres,
} from "@/lib/auth/bff-sessions";

const DELAI_IMPLICITE_MS = 10_000;

function signalDelai(): AbortSignal | undefined {
  return typeof AbortSignal.timeout === "function"
    ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
    : undefined;
}

export async function POST(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  if (!accessToken) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }

  let reponseApi: Response;
  try {
    reponseApi = await fetch(
      `${baseApi()}/api/v1/auth/sessions/revoke-others`,
      {
        method: "POST",
        headers: {
          Accept: "application/json",
          Authorization: `Bearer ${accessToken}`,
        },
        cache: "no-store",
        signal: signalDelai(),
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
}
