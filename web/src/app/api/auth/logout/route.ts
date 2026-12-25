/**
 * BFF — déconnexion (US-02-04, UX-AUTH-02).
 *
 * `POST /api/auth/logout` tente de révoquer la session courante côté API
 * (`POST /api/v1/auth/logout` avec le jeton `Bearer` du cookie `saas_access`)
 * puis purge systématiquement les cookies `HttpOnly` de session
 * (`Max-Age=0`, mêmes chemins) et répond `200 { deconnecte: true }` sans cache.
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

const DELAI_MS = 5_000;

export async function POST(request: Request): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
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
