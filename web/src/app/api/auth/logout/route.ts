/**
 * BFF — déconnexion (US-02-04, UX-AUTH-02).
 *
 * `POST /api/auth/logout` tente de révoquer la session courante côté API
 * (`POST /api/v1/auth/logout` avec le jeton `Bearer` du cookie `saas_access`)
 * puis purge systématiquement les cookies `HttpOnly` de session
 * (`Max-Age=0`, mêmes chemins) et répond `200 { deconnecte: true }` sans cache.
 * Après quinze minutes, seul `saas_refresh` reste : la session est prolongée le
 * temps de la fermer, sinon elle resterait ouverte trente jours côté serveur.
 * L'échec d'appel à l'API n'empêche jamais la purge des cookies côté
 * navigateur ; la révocation serveur reste idempotente.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_ACCES,
  cookiesDeconnexion,
  lireCookie,
  reponseJson,
} from "@/lib/auth/bff-session";
import {
  lireJetonRafraichissement,
  rafraichirSession,
} from "@/lib/auth/rafraichissement";

const DELAI_MS = 5_000;

export async function POST(request: Request): Promise<Response> {
  let accessToken = lireCookie(request, COOKIE_ACCES);
  const jeton = lireJetonRafraichissement(request);
  if (!accessToken && jeton) {
    const prolongation = await rafraichirSession(request, jeton);
    if (prolongation.ok) accessToken = prolongation.jetons.access_token;
  }
  if (accessToken) {
    try {
      await appelerApi(request, "/api/v1/auth/logout", {
        method: "POST",
        headers: { Authorization: `Bearer ${accessToken}` },
        signal: AbortSignal.timeout(DELAI_MS),
      });
    } catch {
      // Révocation serveur best-effort : les cookies sont purgés quoi qu'il
      // arrive et la déconnexion reste idempotente côté API.
    }
  }

  return reponseJson(200, { deconnecte: true }, cookiesDeconnexion());
}
