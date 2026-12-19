/**
 * BFF — relais same-origin de la session courante (US-02-04, UX-AUTH-02).
 *
 * `GET /api/auth/session` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/auth/session`, qui re-vérifie la
 * session, le compte, le tenant et l'appartenance côté serveur. Sans cookie,
 * le BFF répond `401 SESSION_INVALID` générique sans appeler l'API.
 */

import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  lireCookie,
  reponseErreurBff,
  traiterReponseSessionCourante,
} from "@/lib/auth/bff-session";

const DELAI_IMPLICITE_MS = 10_000;

export async function GET(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  if (!accessToken) {
    return reponseErreurBff(
      401,
      "SESSION_INVALID",
      MESSAGE_SESSION_INVALIDE,
    );
  }

  let reponseApi: Response;
  try {
    const signal =
      typeof AbortSignal.timeout === "function"
        ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
        : undefined;
    reponseApi = await fetch(`${baseApi()}/api/v1/auth/session`, {
      method: "GET",
      headers: {
        Accept: "application/json",
        Authorization: `Bearer ${accessToken}`,
      },
      cache: "no-store",
      signal,
    });
  } catch {
    return reponseErreurBff(
      503,
      "SERVICE_UNAVAILABLE",
      "Le service de session est momentanément indisponible.",
    );
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return reponseErreurBff(
      502,
      "INTERNAL_ERROR",
      "Le service de session est momentanément indisponible.",
    );
  }

  return traiterReponseSessionCourante(texte, reponseApi.status);
}
