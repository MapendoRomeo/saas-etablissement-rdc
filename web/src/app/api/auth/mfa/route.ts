/**
 * BFF — relais same-origin de l'état MFA du compte connecté (US-02-08,
 * UX-AUTH-03).
 *
 * `GET /api/auth/mfa` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/auth/mfa`, après avoir prolongé la
 * session si son accès a expiré. Sans cookie, `401 SESSION_INVALID` générique
 * sans appeler l'API. Seul l'état assaini est renvoyé (`mfa_enabled`,
 * `mfa_required`, `recovery_codes_remaining`).
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  reponseErreurBff,
  traiterReponseEtatMfa,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";

const MESSAGE_INDISPONIBLE =
  "Le service d'authentification multifacteur est momentanément indisponible.";

export async function GET(request: Request): Promise<Response> {
  return avecSession(request, MESSAGE_INDISPONIBLE, (accessToken) =>
    lireEtat(request, accessToken),
  );
}

async function lireEtat(
  request: Request,
  accessToken: string,
): Promise<Response> {
  let reponseApi: Response;
  try {
    reponseApi = await appelerApi(request, "/api/v1/auth/mfa", {
      headers: { Authorization: `Bearer ${accessToken}` },
    });
  } catch {
    return reponseErreurBff(503, "SERVICE_UNAVAILABLE", MESSAGE_INDISPONIBLE);
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return reponseErreurBff(502, "INTERNAL_ERROR", MESSAGE_INDISPONIBLE);
  }

  return traiterReponseEtatMfa(texte, reponseApi.status);
}
