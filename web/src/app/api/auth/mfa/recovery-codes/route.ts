/**
 * BFF — relais same-origin du renouvellement des codes de secours (US-02-08).
 *
 * `POST /api/auth/mfa/recovery-codes`, sans corps, relaie la session et la
 * preuve d'une identité confirmée par un code (`saas_stepup`). Sans elle,
 * `401 STEP_UP_REQUIRED` est relayé tel quel et la session reste ouverte. Les
 * dix codes ne passent qu'une fois et ne sont jamais journalisés.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_STEP_UP,
  lireCookie,
  reponseErreurBff,
  traiterReponseCodesSecours,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";

const MESSAGE_INDISPONIBLE =
  "Le service d'authentification multifacteur est momentanément indisponible.";

export async function POST(request: Request): Promise<Response> {
  return avecSession(request, MESSAGE_INDISPONIBLE, async (accessToken) => {
    const stepUp = lireCookie(request, COOKIE_STEP_UP);
    try {
      const reponse = await appelerApi(
        request,
        "/api/v1/auth/mfa/recovery-codes",
        {
          method: "POST",
          headers: {
            Authorization: `Bearer ${accessToken}`,
            ...(stepUp ? { "X-Step-Up-Token": stepUp } : {}),
          },
        },
      );
      return traiterReponseCodesSecours(await reponse.text(), reponse.status);
    } catch {
      return reponseErreurBff(503, "SERVICE_UNAVAILABLE", MESSAGE_INDISPONIBLE);
    }
  });
}
