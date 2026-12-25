/**
 * BFF — relais same-origin de révocation d'une session (US-02-06,
 * FR-AUTH-003, FR-IAM-013, UX-AUTH-08).
 *
 * `POST /api/auth/sessions/revoke` reçoit `{ session_id }`, lit le cookie
 * `HttpOnly` `saas_access` et relaie `DELETE /api/v1/auth/sessions/{id}` avec
 * `Authorization: Bearer`. L'API ne révoque que les sessions de l'utilisateur
 * authentifié ; la révocation prend effet immédiatement. `204` en succès ;
 * `401` de l'API → `401 SESSION_INVALID` générique avec purge des cookies ;
 * erreurs métier (`404 SESSION_NOT_FOUND`…) relayées telles quelles.
 */

import {
  baseApi,
  reponseErreurBff,
  reponseIndisponible,
  reponseSessionInvalideAvecPurge,
  relayerErreurApi,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";
import { MESSAGE_SESSIONS_INDISPONIBLE } from "@/lib/auth/bff-sessions";

const TAILLE_MAX_CORPS = 8_192;
const DELAI_IMPLICITE_MS = 10_000;

function signalDelai(): AbortSignal | undefined {
  return typeof AbortSignal.timeout === "function"
    ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
    : undefined;
}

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
  const sessionId =
    typeof source.session_id === "string" ? source.session_id.trim() : "";
  if (sessionId === "") {
    return reponseErreurBff(
      422,
      "VALIDATION_ERROR",
      "L'identifiant de session est obligatoire.",
      ["session_id : L'identifiant de session est obligatoire."],
    );
  }

  return avecSession(request, MESSAGE_SESSIONS_INDISPONIBLE, async (accessToken) => {
    let reponseApi: Response;
    try {
      reponseApi = await fetch(
        `${baseApi()}/api/v1/auth/sessions/${encodeURIComponent(sessionId)}`,
        {
          method: "DELETE",
          headers: {
            Accept: "application/json",
            Authorization: `Bearer ${accessToken}`,
          },
          cache: "no-store",
          signal: signalDelai(),
        },
      );
    } catch {
      return reponseErreurBff(
        503,
        "SERVICE_UNAVAILABLE",
        MESSAGE_SESSIONS_INDISPONIBLE,
      );
    }

    if (reponseApi.status === 204) {
      return new Response(null, {
        status: 204,
        headers: { "Cache-Control": "no-store" },
      });
    }

    let texte: string;
    try {
      texte = await reponseApi.text();
    } catch {
      return reponseErreurBff(
        502,
        "INTERNAL_ERROR",
        MESSAGE_SESSIONS_INDISPONIBLE,
      );
    }

    if (reponseApi.status === 401) return reponseSessionInvalideAvecPurge();
    if (reponseApi.status >= 500) {
      return reponseErreurBff(
        503,
        "SERVICE_UNAVAILABLE",
        MESSAGE_SESSIONS_INDISPONIBLE,
      );
    }
    try {
      const erreur: unknown = JSON.parse(texte);
      if (typeof erreur !== "object" || erreur === null || Array.isArray(erreur)) {
        return reponseIndisponible();
      }
    } catch {
      return reponseIndisponible();
    }
    return relayerErreurApi(reponseApi.status, texte);
  });
}
