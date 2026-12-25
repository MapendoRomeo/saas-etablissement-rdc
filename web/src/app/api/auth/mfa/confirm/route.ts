/**
 * BFF — relais same-origin de confirmation d'enrôlement MFA (US-02-08,
 * UX-AUTH-03/04, FR-AUTH-006).
 *
 * Le navigateur appelle `POST /api/auth/mfa/confirm` avec `{ code }` (et
 * `{ enrollment_ticket }` pour un enrôlement issu de la connexion) :
 * - ticket d'enrôlement non vide → relais `{ enrollment_ticket, code }`, même si
 *   une autre session est restée ouverte ;
 * - sinon cookie `saas_access` → relais `Bearer` + `{ code }` (compte connecté)
 *   et de la preuve d'une identité confirmée (`saas_stepup`) ; sans elle,
 *   `401 STEP_UP_REQUIRED` est relayé tel quel et la session reste ouverte ;
 * - sans cookie ni ticket, `401 SESSION_INVALID` sans appel API.
 *
 * La réponse porte les codes de secours (affichés une seule fois) ; dans le
 * parcours de connexion, la session scopée (cookies `HttpOnly`) ou le ticket
 * de sélection est émis en même temps, sans jamais exposer de jeton. Le corps
 * (code TOTP) n'est jamais journalisé ; `Retry-After` est relayé.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_ACCES,
  COOKIE_STEP_UP,
  MESSAGE_SESSION_INVALIDE,
  lireCookie,
  reponseErreurBff,
  traiterReponseConfirmationMfa,
} from "@/lib/auth/bff-session";

const TAILLE_MAX_CORPS = 8_192;

export async function POST(request: Request): Promise<Response> {
  let brut: string;
  try {
    brut = await request.text();
  } catch {
    return reponseErreurBff(400, "VALIDATION_ERROR", "La requête est illisible.");
  }

  if (brut.length > TAILLE_MAX_CORPS) {
    return reponseErreurBff(
      413,
      "VALIDATION_ERROR",
      "La requête est trop volumineuse.",
    );
  }

  let corps: unknown;
  try {
    corps = JSON.parse(brut);
  } catch {
    return reponseErreurBff(
      400,
      "VALIDATION_ERROR",
      "La requête n'est pas un document JSON valide.",
    );
  }

  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return reponseErreurBff(
      400,
      "VALIDATION_ERROR",
      "La requête n'est pas un document JSON valide.",
    );
  }

  const source = corps as Record<string, unknown>;
  const code = typeof source.code === "string" ? source.code : "";
  const ticket =
    typeof source.enrollment_ticket === "string"
      ? source.enrollment_ticket
      : "";
  const accessToken = lireCookie(request, COOKIE_ACCES);
  const stepUp = lireCookie(request, COOKIE_STEP_UP);

  let reponseApi: Response;
  try {
    if (ticket.trim() !== "") {
      reponseApi = await appelerApi(request, "/api/v1/auth/mfa/confirm", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ enrollment_ticket: ticket, code }),
      });
    } else if (accessToken) {
      reponseApi = await appelerApi(request, "/api/v1/auth/mfa/confirm", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${accessToken}`,
          ...(stepUp ? { "X-Step-Up-Token": stepUp } : {}),
        },
        body: JSON.stringify({ code }),
      });
    } else {
      return reponseErreurBff(
        401,
        "SESSION_INVALID",
        MESSAGE_SESSION_INVALIDE,
      );
    }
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

  return traiterReponseConfirmationMfa(
    texte,
    reponseApi.status,
    reponseApi.headers.get("Retry-After"),
  );
}
