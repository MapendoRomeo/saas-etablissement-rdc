/**
 * BFF — relais same-origin de confirmation d'enrôlement MFA (US-02-08,
 * UX-AUTH-03/04, FR-AUTH-006).
 *
 * Le navigateur appelle `POST /api/auth/mfa/confirm` avec `{ code }` (et
 * `{ enrollment_ticket }` pour un enrôlement issu de la connexion) :
 * - cookie `saas_access` présent → relais `Bearer` + `{ code }` (compte
 *   connecté) ;
 * - sinon ticket d'enrôlement non vide → relais `{ enrollment_ticket, code }` ;
 * - sans cookie ni ticket, `401 SESSION_INVALID` sans appel API.
 *
 * La réponse porte les codes de secours (affichés une seule fois) ; dans le
 * parcours de connexion, la session scopée (cookies `HttpOnly`) ou le ticket
 * de sélection est émis en même temps, sans jamais exposer de jeton. Le corps
 * (code TOTP) n'est jamais journalisé ; `Retry-After` est relayé.
 */

import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  lireCookie,
  reponseErreurBff,
  traiterReponseConfirmationMfa,
} from "@/lib/auth/bff-session";

const TAILLE_MAX_CORPS = 8_192;
const DELAI_IMPLICITE_MS = 10_000;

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

  let reponseApi: Response;
  try {
    const signal =
      typeof AbortSignal.timeout === "function"
        ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
        : undefined;
    if (accessToken) {
      reponseApi = await fetch(`${baseApi()}/api/v1/auth/mfa/confirm`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Accept: "application/json",
          Authorization: `Bearer ${accessToken}`,
        },
        body: JSON.stringify({ code }),
        cache: "no-store",
        signal,
      });
    } else if (ticket.trim() !== "") {
      reponseApi = await fetch(`${baseApi()}/api/v1/auth/mfa/confirm`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Accept: "application/json",
        },
        body: JSON.stringify({ enrollment_ticket: ticket, code }),
        cache: "no-store",
        signal,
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
