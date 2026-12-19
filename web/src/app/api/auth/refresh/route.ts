/**
 * BFF — rafraîchissement rotatif de session (US-02-05, FR-AUTH-002,
 * FR-AUTH-009).
 *
 * `POST /api/auth/refresh` lit le cookie `HttpOnly` `saas_refresh` et le
 * relaie à `POST /api/v1/auth/refresh`. L'API consomme l'ancien jeton et en
 * émet un nouveau (rotation) ; le BFF remplace alors les cookies
 * `saas_access` / `saas_refresh` et retire les jetons du corps JSON. Un refus
 * de l'API (`401 SESSION_INVALID` : jeton déjà consommé, famille révoquée,
 * session révoquée ou compte désactivé) renvoie un `401` générique et purge
 * les cookies. Aucun jeton n'est journalisé.
 */

import {
  COOKIE_REFRESH,
  baseApi,
  lireCookie,
  reponseErreurBff,
  reponseSessionInvalideAvecPurge,
  traiterReponseAuthentification,
} from "@/lib/auth/bff-session";

const DELAI_IMPLICITE_MS = 10_000;

export async function POST(request: Request): Promise<Response> {
  const refreshToken = lireCookie(request, COOKIE_REFRESH);
  if (!refreshToken) {
    return reponseSessionInvalideAvecPurge();
  }

  let reponseApi: Response;
  try {
    const signal =
      typeof AbortSignal.timeout === "function"
        ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
        : undefined;
    reponseApi = await fetch(`${baseApi()}/api/v1/auth/refresh`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ refresh_token: refreshToken }),
      cache: "no-store",
      signal,
    });
  } catch {
    return reponseErreurBff(
      503,
      "SERVICE_UNAVAILABLE",
      "Le service de rafraîchissement est momentanément indisponible.",
    );
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return reponseErreurBff(
      502,
      "INTERNAL_ERROR",
      "Le service de rafraîchissement est momentanément indisponible.",
    );
  }

  if (reponseApi.status === 401) {
    return reponseSessionInvalideAvecPurge();
  }

  if (reponseApi.status === 200) {
    const reponse = traiterReponseAuthentification(texte, 200);
    if (reponse.status === 200) return reponse;
    // L'ancien jeton est déjà consommé côté API : forcer la reconnexion
    // plutôt que de risquer une réutilisation de l'ancien cookie (révocation).
    return reponseSessionInvalideAvecPurge();
  }

  return traiterReponseAuthentification(texte, reponseApi.status);
}
