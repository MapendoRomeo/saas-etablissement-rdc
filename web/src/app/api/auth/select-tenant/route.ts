/**
 * BFF — relais same-origin de sélection et de bascule d'établissement
 * (US-02-04, UX-AUTH-02, architecture § 7.2).
 *
 * Le navigateur appelle `POST /api/auth/select-tenant` avec `{ tenant_id }` et,
 * en phase de sélection initiale, `{ selection_ticket }` :
 * - avec un ticket, le BFF relaie `{ selection_ticket, tenant_id }` à
 *   `POST /api/v1/auth/select-tenant` : il désigne le compte qui vient de donner
 *   son mot de passe, même si une autre session est restée ouverte ;
 * - sinon, il relaie `{ tenant_id }` à `POST /api/v1/auth/switch-tenant` avec le
 *   jeton `Bearer` de la session (bascule confirmée explicitement côté écran),
 *   prolongée si son accès a expiré ;
 * - sans cookie ni ticket, `401 SESSION_INVALID` générique sans appel API ;
 * - en cas de succès, les nouveaux jetons sont posés en cookies `HttpOnly`
 *   et retirés du corps renvoyé ; les erreurs métier (`403
 *   TENANT_NOT_AUTHORIZED`, `401 SELECTION_TICKET_INVALID`…) sont relayées
 *   telles quelles.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  reponseErreurBff,
  traiterReponseAuthentification,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";

const TAILLE_MAX_CORPS = 8_192;
const MESSAGE_INDISPONIBLE =
  "Le service de sélection est momentanément indisponible.";

function erreur(
  status: number,
  code: string,
  message: string,
  details: string[] = [],
): Response {
  return reponseErreurBff(status, code, message, details);
}

async function relayer(
  request: Request,
  chemin: string,
  corps: Record<string, string>,
  accessToken?: string,
): Promise<Response> {
  let reponseApi: Response;
  try {
    reponseApi = await appelerApi(request, chemin, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        ...(accessToken ? { Authorization: `Bearer ${accessToken}` } : {}),
      },
      body: JSON.stringify(corps),
    });
  } catch {
    return erreur(503, "SERVICE_UNAVAILABLE", MESSAGE_INDISPONIBLE);
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return erreur(502, "INTERNAL_ERROR", MESSAGE_INDISPONIBLE);
  }

  return traiterReponseAuthentification(texte, reponseApi.status);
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

  if (ticket.trim() !== "") {
    return relayer(request, "/api/v1/auth/select-tenant", {
      selection_ticket: ticket,
      tenant_id: tenantId,
    });
  }
  // Le jeton d'accès n'est jamais renvoyé au navigateur ni journalisé.
  return avecSession(request, MESSAGE_INDISPONIBLE, (accessToken) =>
    relayer(
      request,
      "/api/v1/auth/switch-tenant",
      { tenant_id: tenantId },
      accessToken,
    ),
  );
}
