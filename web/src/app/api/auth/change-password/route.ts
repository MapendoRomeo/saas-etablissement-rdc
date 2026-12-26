/**
 * BFF — relais same-origin du changement de mot de passe depuis une session
 * (FR-AUTH-005).
 *
 * `POST /api/auth/change-password` relaie `{ current_password, new_password }`,
 * rien d'autre, avec la session et la preuve d'une identité confirmée par un code
 * (`saas_stepup`). Un compte à second facteur sans elle reçoit
 * `401 STEP_UP_REQUIRED`, relayé tel quel : la session reste ouverte. Le corps
 * n'est jamais journalisé ; `Retry-After` est relayé.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_STEP_UP,
  lireCookie,
  reponseErreurBff,
  traiterReponseChangementMotDePasse,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";

const TAILLE_MAX_CORPS = 8_192;
const MESSAGE_INDISPONIBLE =
  "Le changement de mot de passe est momentanément indisponible.";

export async function POST(request: Request): Promise<Response> {
  let corps: { current_password?: unknown; new_password?: unknown } | null = null;
  try {
    const brut = await request.text();
    if (brut.length <= TAILLE_MAX_CORPS) corps = JSON.parse(brut);
  } catch {
    // Corps illisible : même refus qu'un corps incomplet.
  }
  if (
    typeof corps?.current_password !== "string" ||
    typeof corps.new_password !== "string"
  ) {
    return reponseErreurBff(400, "VALIDATION_ERROR", "La requête est invalide.");
  }
  const saisie = JSON.stringify({
    current_password: corps.current_password,
    new_password: corps.new_password,
  });
  const stepUp = lireCookie(request, COOKIE_STEP_UP);
  return avecSession(request, MESSAGE_INDISPONIBLE, async (accessToken) => {
    try {
      const reponse = await appelerApi(request, "/api/v1/auth/change-password", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${accessToken}`,
          ...(stepUp ? { "X-Step-Up-Token": stepUp } : {}),
        },
        body: saisie,
      });
      return traiterReponseChangementMotDePasse(
        await reponse.text(),
        reponse.status,
        reponse.headers.get("Retry-After"),
      );
    } catch {
      return reponseErreurBff(503, "SERVICE_UNAVAILABLE", MESSAGE_INDISPONIBLE);
    }
  });
}
