/**
 * BFF — relais same-origin de l'état MFA du compte connecté (US-02-08,
 * UX-AUTH-03).
 *
 * `GET /api/auth/mfa` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/auth/mfa`. Sans cookie, `401
 * SESSION_INVALID` générique sans appeler l'API. Seul l'état assaini est
 * renvoyé (`mfa_enabled`, `mfa_required`, `recovery_codes_remaining`).
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  lireCookie,
  reponseErreurBff,
  traiterReponseEtatMfa,
} from "@/lib/auth/bff-session";

export async function GET(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  if (!accessToken) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }

  let reponseApi: Response;
  try {
    reponseApi = await appelerApi(request, "/api/v1/auth/mfa", {
      headers: { Authorization: `Bearer ${accessToken}` },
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
