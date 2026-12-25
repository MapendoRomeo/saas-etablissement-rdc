/**
 * BFF — relais same-origin de la session courante (US-02-04, US-02-05,
 * UX-AUTH-02, FR-AUTH-002).
 *
 * `GET /api/auth/session` lit le cookie `HttpOnly` `saas_access` et relaie
 * `Authorization: Bearer` à `GET /api/v1/auth/session`, qui re-vérifie la
 * session, le compte, le tenant et l'appartenance côté serveur. Sans cookie
 * d'accès mais avec un cookie `saas_refresh`, ou lorsque l'API refuse le jeton
 * d'accès (`401`, typiquement après 15 minutes), le BFF tente un
 * rafraîchissement transparent via `POST /api/v1/auth/refresh` : le jeton de
 * rafraîchissement tourne, les nouveaux cookies sont posés (y compris sur les
 * réponses d'erreur ultérieures afin de ne jamais réutiliser l'ancien jeton
 * consommé) puis la session est relue avec le nouvel accès. Un refus du
 * rafraîchissement renvoie `401 SESSION_INVALID` générique et purge les
 * cookies. Sans aucun cookie, `401 SESSION_INVALID` sans appeler l'API.
 */

import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  cookiesSession,
  lireCookie,
  reponseErreurBff,
  reponseSessionInvalideAvecPurge,
  traiterReponseSessionCourante,
} from "@/lib/auth/bff-session";
import {
  lireJetonRafraichissement,
  rafraichirSession,
  reponseEchecRafraichissement,
} from "@/lib/auth/rafraichissement";

const MESSAGE_INDISPONIBLE =
  "Le service de session est momentanément indisponible.";

const DELAI_IMPLICITE_MS = 10_000;

function signalDelai(): AbortSignal | undefined {
  return typeof AbortSignal.timeout === "function"
    ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
    : undefined;
}

type ResultatAppel = { reponseApi: Response; texte: string } | { reponse: Response };

async function appelerSession(accessToken: string): Promise<ResultatAppel> {
  let reponseApi: Response;
  try {
    reponseApi = await fetch(`${baseApi()}/api/v1/auth/session`, {
      method: "GET",
      headers: {
        Accept: "application/json",
        Authorization: `Bearer ${accessToken}`,
      },
      cache: "no-store",
      signal: signalDelai(),
    });
  } catch {
    return {
      reponse: reponseErreurBff(
        503,
        "SERVICE_UNAVAILABLE",
        MESSAGE_INDISPONIBLE,
      ),
    };
  }
  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return {
      reponse: reponseErreurBff(
        502,
        "INTERNAL_ERROR",
        MESSAGE_INDISPONIBLE,
      ),
    };
  }
  return { reponseApi, texte };
}

export async function GET(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  const refreshToken = lireJetonRafraichissement(request);

  if (!accessToken && !refreshToken) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }

  if (accessToken) {
    const resultat = await appelerSession(accessToken);
    if ("reponse" in resultat) return resultat.reponse;
    if (resultat.reponseApi.status !== 401 || !refreshToken) {
      return traiterReponseSessionCourante(
        resultat.texte,
        resultat.reponseApi.status,
      );
    }
  }

  if (!refreshToken) {
    // Accès absent (cookie expiré) sans jeton de rafraîchissement : la
    // session est inutilisable.
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }

  const rafraichi = await rafraichirSession(refreshToken);
  if (!rafraichi.ok) {
    return reponseEchecRafraichissement(rafraichi.motif, MESSAGE_INDISPONIBLE);
  }
  const cookies = cookiesSession(rafraichi.jetons);

  const resultat = await appelerSession(rafraichi.jetons.access_token);
  if ("reponse" in resultat) {
    for (const cookie of cookies) {
      resultat.reponse.headers.append("Set-Cookie", cookie);
    }
    return resultat.reponse;
  }

  if (resultat.reponseApi.status === 401) {
    return reponseSessionInvalideAvecPurge();
  }

  return traiterReponseSessionCourante(
    resultat.texte,
    resultat.reponseApi.status,
    cookies,
  );
}
