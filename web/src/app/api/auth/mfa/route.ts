/**
 * BFF — relais same-origin de l'état MFA du compte connecté (US-02-08,
 * UX-AUTH-03).
 *
 * `GET /api/auth/mfa` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/auth/mfa`. Sans cookie, `401
 * SESSION_INVALID` générique sans appeler l'API. Seul l'état assaini est
 * renvoyé (`mfa_enabled`, `mfa_required`, `recovery_codes_remaining`).
 */

import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  lireCookie,
  reponseErreurBff,
  traiterReponseEtatMfa,
} from "@/lib/auth/bff-session";

const DELAI_IMPLICITE_MS = 10_000;

export async function GET(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  if (!accessToken) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }

  let reponseApi: Response;
  try {
    const signal =
      typeof AbortSignal.timeout === "function"
        ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
        : undefined;
    reponseApi = await fetch(`${baseApi()}/api/v1/auth/mfa`, {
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
      "Le service d'authentification multifacteur est momentanément indisponible.",
    );
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return reponseErreurBff(
      502,
      "INTERNAL_ERROR",
      "Le service d'authentification multifacteur est momentanément indisponible.",
    );
  }

  return traiterReponseEtatMfa(texte, reponseApi.status);
}
