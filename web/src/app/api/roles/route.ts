/**
 * BFF — relais same-origin des rôles système de tenant (US-03-01, FR-IAM-004,
 * FR-IAM-012, PRD § 9).
 *
 * `GET /api/roles` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/roles`. L'API ne retourne que les
 * rôles système de tenant (jamais les rôles SaaS) ; le BFF assainit la réponse
 * (aucun champ inattendu). Sans cookie, `401 SESSION_INVALID` générique sans
 * appel API ; un `401` de l'API purge les cookies de session.
 */

import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  lireCookie,
  reponseErreurBff,
} from "@/lib/auth/bff-session";
import {
  MESSAGE_ROLES_INDISPONIBLE,
  traiterReponseRolesSysteme,
} from "@/lib/auth/bff-roles";

const DELAI_IMPLICITE_MS = 10_000;

function signalDelai(): AbortSignal | undefined {
  return typeof AbortSignal.timeout === "function"
    ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
    : undefined;
}

export async function GET(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  if (!accessToken) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }

  let reponseApi: Response;
  try {
    reponseApi = await fetch(`${baseApi()}/api/v1/roles`, {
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
      MESSAGE_ROLES_INDISPONIBLE,
    );
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return reponseErreurBff(502, "INTERNAL_ERROR", MESSAGE_ROLES_INDISPONIBLE);
  }

  return traiterReponseRolesSysteme(texte, reponseApi.status);
}
