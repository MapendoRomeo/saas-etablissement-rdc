/**
 * BFF — relais same-origin de démarrage d'enrôlement MFA (US-02-08,
 * UX-AUTH-03/04, FR-AUTH-006).
 *
 * Le navigateur appelle `POST /api/auth/mfa/enroll` :
 * - avec le ticket d'enrôlement court `enrollment_ticket` (rôle sensible à la
 *   connexion), le BFF relaie ce ticket : il désigne le compte qui vient de
 *   donner son mot de passe, même si une autre session est restée ouverte ;
 * - sinon, avec un cookie de session `saas_access`, il relaie sa valeur en
 *   `Authorization: Bearer` à `POST /api/v1/auth/mfa/enroll` (compte connecté
 *   depuis son espace) et la preuve d'une identité confirmée (`saas_stepup`).
 *   Sans elle, `401 STEP_UP_REQUIRED` est relayé tel quel et la session reste
 *   ouverte ;
 * - sans cookie ni ticket, `401 SESSION_INVALID` générique sans appel API.
 *
 * Seule la clé manuelle, l'URI `otpauth://`, l'émetteur et le compte sont
 * renvoyés. Le corps n'est jamais journalisé.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_ACCES,
  COOKIE_STEP_UP,
  MESSAGE_SESSION_INVALIDE,
  lireCookie,
  reponseErreurBff,
  traiterReponseEnrolementMfa,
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
  const ticket =
    typeof source.enrollment_ticket === "string"
      ? source.enrollment_ticket
      : "";
  const accessToken = lireCookie(request, COOKIE_ACCES);
  const stepUp = lireCookie(request, COOKIE_STEP_UP);

  let reponseApi: Response;
  try {
    if (ticket.trim() !== "") {
      reponseApi = await appelerApi(request, "/api/v1/auth/mfa/enroll", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ enrollment_ticket: ticket }),
      });
    } else if (accessToken) {
      reponseApi = await appelerApi(request, "/api/v1/auth/mfa/enroll", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${accessToken}`,
          ...(stepUp ? { "X-Step-Up-Token": stepUp } : {}),
        },
        body: JSON.stringify({}),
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

  return traiterReponseEnrolementMfa(texte, reponseApi.status);
}
