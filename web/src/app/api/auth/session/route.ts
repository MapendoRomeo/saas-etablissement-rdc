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
  COOKIE_REFRESH,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  cookiesSession,
  lireCookie,
  reponseErreurBff,
  reponseSessionInvalideAvecPurge,
  traiterReponseSessionCourante,
} from "@/lib/auth/bff-session";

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
        "Le service de session est momentanément indisponible.",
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
        "Le service de session est momentanément indisponible.",
      ),
    };
  }
  return { reponseApi, texte };
}

type JetonsRafraichis = {
  access_token: string;
  refresh_token: string;
  expires_in: number;
  refresh_expires_in: number;
};

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function estNombrePositif(valeur: unknown): valeur is number {
  return typeof valeur === "number" && Number.isFinite(valeur) && valeur > 0;
}

type ResultatRafraichissement =
  | { ok: true; jetons: JetonsRafraichis }
  | { ok: false; reponse: Response };

async function rafraichir(jetonRafraichissement: string): Promise<ResultatRafraichissement> {
  let reponseApi: Response;
  try {
    reponseApi = await fetch(`${baseApi()}/api/v1/auth/refresh`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: JSON.stringify({ refresh_token: jetonRafraichissement }),
      cache: "no-store",
      signal: signalDelai(),
    });
  } catch {
    return {
      ok: false,
      reponse: reponseErreurBff(
        503,
        "SERVICE_UNAVAILABLE",
        "Le service de session est momentanément indisponible.",
      ),
    };
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return {
      ok: false,
      reponse: reponseErreurBff(
        502,
        "INTERNAL_ERROR",
        "Le service de session est momentanément indisponible.",
      ),
    };
  }

  if (reponseApi.status === 401) {
    return { ok: false, reponse: reponseSessionInvalideAvecPurge() };
  }
  if (reponseApi.status !== 200) {
    const indisponible = reponseApi.status >= 500;
    return {
      ok: false,
      reponse: reponseErreurBff(
        indisponible ? 503 : 502,
        indisponible ? "SERVICE_UNAVAILABLE" : "INTERNAL_ERROR",
        "Le service de session est momentanément indisponible.",
      ),
    };
  }

  let corps: unknown;
  try {
    corps = JSON.parse(texte);
  } catch {
    return { ok: false, reponse: reponseSessionInvalideAvecPurge() };
  }
  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return { ok: false, reponse: reponseSessionInvalideAvecPurge() };
  }
  const donnees = corps as Record<string, unknown>;
  if (
    !estTexteNonVide(donnees.access_token) ||
    !estTexteNonVide(donnees.refresh_token) ||
    !estNombrePositif(donnees.expires_in) ||
    !estNombrePositif(donnees.refresh_expires_in)
  ) {
    // L'ancien jeton est déjà consommé côté API : forcer la reconnexion plutôt
    // que de risquer une réutilisation de l'ancien cookie (révocation).
    return { ok: false, reponse: reponseSessionInvalideAvecPurge() };
  }

  return {
    ok: true,
    jetons: {
      access_token: donnees.access_token,
      refresh_token: donnees.refresh_token,
      expires_in: donnees.expires_in,
      refresh_expires_in: donnees.refresh_expires_in,
    },
  };
}

export async function GET(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  const refreshToken = lireCookie(request, COOKIE_REFRESH);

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

  const rafraichi = await rafraichir(refreshToken);
  if (!rafraichi.ok) return rafraichi.reponse;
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
