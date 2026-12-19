/**
 * BFF — relais same-origin de sélection et de bascule d'établissement
 * (US-02-04, UX-AUTH-02, architecture § 7.2).
 *
 * Le navigateur appelle `POST /api/auth/select-tenant` avec `{ tenant_id }` et,
 * en phase de sélection initiale, `{ selection_ticket }` :
 * - si un cookie de session `saas_access` est présent, le BFF relaie
 *   `{ tenant_id }` à `POST /api/v1/auth/switch-tenant` avec le jeton `Bearer`
 *   (bascule confirmée explicitement côté écran) ;
 * - sinon, il relaie `{ selection_ticket, tenant_id }` à
 *   `POST /api/v1/auth/select-tenant` ;
 * - sans cookie ni ticket, `401 SESSION_INVALID` générique sans appel API ;
 * - en cas de succès, les nouveaux jetons sont posés en cookies `HttpOnly`
 *   et retirés du corps renvoyé ; les erreurs métier (`403
 *   TENANT_NOT_AUTHORIZED`, `401 SELECTION_TICKET_INVALID`…) sont relayées
 *   telles quelles.
 */

import {
  COOKIE_ACCES,
  baseApi,
  entetesAppareil,
  lireCookie,
  reponseErreurBff,
  traiterReponseAuthentification,
} from "@/lib/auth/bff-session";

const TAILLE_MAX_CORPS = 8_192;
const DELAI_IMPLICITE_MS = 10_000;

function erreur(
  status: number,
  code: string,
  message: string,
  details: string[] = [],
): Response {
  return reponseErreurBff(status, code, message, details);
}

export async function POST(request: Request): Promise<Response> {
  let brut: string;
  try {
    brut = await request.text();
  } catch {
    return erreur(400, "VALIDATION_ERROR", "La requête est illisible.");
  }

  if (brut.length > TAILLE_MAX_CORPS) {
    return erreur(
      413,
      "VALIDATION_ERROR",
      "La requête est trop volumineuse.",
    );
  }

  let corps: unknown;
  try {
    corps = JSON.parse(brut);
  } catch {
    return erreur(
      400,
      "VALIDATION_ERROR",
      "La requête n'est pas un document JSON valide.",
    );
  }

  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return erreur(
      400,
      "VALIDATION_ERROR",
      "La requête n'est pas un document JSON valide.",
    );
  }

  const source = corps as Record<string, unknown>;
  const tenantId =
    typeof source.tenant_id === "string" ? source.tenant_id : "";
  const ticket =
    typeof source.selection_ticket === "string"
      ? source.selection_ticket
      : "";
  const accessToken = lireCookie(request, COOKIE_ACCES);

  let reponseApi: Response;
  try {
    const signal =
      typeof AbortSignal.timeout === "function"
        ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
        : undefined;

    if (accessToken) {
      // Session déjà ouverte : bascule d'établissement. Le jeton d'accès
      // n'est jamais renvoyé au navigateur ni journalisé.
      reponseApi = await fetch(`${baseApi()}/api/v1/auth/switch-tenant`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Accept: "application/json",
          Authorization: `Bearer ${accessToken}`,
          ...entetesAppareil(request),
        },
        body: JSON.stringify({ tenant_id: tenantId }),
        cache: "no-store",
        signal,
      });
    } else if (ticket.trim() !== "") {
      reponseApi = await fetch(`${baseApi()}/api/v1/auth/select-tenant`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Accept: "application/json",
          ...entetesAppareil(request),
        },
        body: JSON.stringify({
          selection_ticket: ticket,
          tenant_id: tenantId,
        }),
        cache: "no-store",
        signal,
      });
    } else {
      return erreur(
        401,
        "SESSION_INVALID",
        "Votre session n'est pas valide. Connectez-vous à nouveau.",
      );
    }
  } catch {
    return erreur(
      503,
      "SERVICE_UNAVAILABLE",
      "Le service de sélection est momentanément indisponible.",
    );
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return erreur(
      502,
      "INTERNAL_ERROR",
      "Le service de sélection est momentanément indisponible.",
    );
  }

  return traiterReponseAuthentification(texte, reponseApi.status);
}
