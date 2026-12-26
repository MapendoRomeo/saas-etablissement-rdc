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
 *   ouverte. `replace: true` remplace un second facteur déjà actif ;
 * - sans cookie ni ticket, `401 SESSION_INVALID` générique sans appel API.
 *
 * Seule la clé manuelle, l'URI `otpauth://`, l'émetteur et le compte sont
 * renvoyés. Le corps n'est jamais journalisé.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_STEP_UP,
  lireCookie,
  reponseErreurBff,
  traiterReponseEnrolementMfa,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";

const TAILLE_MAX_CORPS = 8_192;
const MESSAGE_INDISPONIBLE =
  "Le service d'authentification multifacteur est momentanément indisponible.";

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
  if (ticket.trim() !== "") {
    return relayer(request, {}, { enrollment_ticket: ticket });
  }
  const stepUp = lireCookie(request, COOKIE_STEP_UP);
  return avecSession(request, MESSAGE_INDISPONIBLE, (accessToken) =>
    relayer(
      request,
      {
        Authorization: `Bearer ${accessToken}`,
        ...(stepUp ? { "X-Step-Up-Token": stepUp } : {}),
      },
      source.replace === true ? { replace: true } : {},
    ),
  );
}

async function relayer(
  request: Request,
  entetes: Record<string, string>,
  corps: Record<string, unknown>,
): Promise<Response> {
  let reponseApi: Response;
  try {
    reponseApi = await appelerApi(request, "/api/v1/auth/mfa/enroll", {
      method: "POST",
      headers: { "Content-Type": "application/json", ...entetes },
      body: JSON.stringify(corps),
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

  return traiterReponseEnrolementMfa(texte, reponseApi.status);
}
