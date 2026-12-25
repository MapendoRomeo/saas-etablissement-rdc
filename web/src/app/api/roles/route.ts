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

import { appelerApi } from "@/lib/auth/appel-api";
import { reponseErreurBff } from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";
import {
  MESSAGE_ROLES_INDISPONIBLE,
  traiterReponseRolesSysteme,
} from "@/lib/auth/bff-roles";

export async function GET(request: Request): Promise<Response> {
  return avecSession(request, MESSAGE_ROLES_INDISPONIBLE, async (accessToken) => {
    let reponseApi: Response;
    try {
      reponseApi = await appelerApi(request, "/api/v1/roles", {
        headers: { Authorization: `Bearer ${accessToken}` },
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
  });
}
