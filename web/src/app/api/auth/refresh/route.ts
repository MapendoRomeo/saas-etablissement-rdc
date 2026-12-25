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
  reponseSessionInvalideAvecPurge,
  traiterReponseAuthentification,
} from "@/lib/auth/bff-session";
import {
  lireJetonRafraichissement,
  rafraichirSession,
  reponseEchecRafraichissement,
} from "@/lib/auth/rafraichissement";

export async function POST(request: Request): Promise<Response> {
  const jeton = lireJetonRafraichissement(request);
  if (!jeton) return reponseSessionInvalideAvecPurge();

  const resultat = await rafraichirSession(request, jeton);
  if (!resultat.ok) {
    return reponseEchecRafraichissement(
      resultat.motif,
      "Le service de rafraîchissement est momentanément indisponible.",
    );
  }

  const reponse = traiterReponseAuthentification(resultat.corps, 200);
  // L'ancien jeton est déjà consommé côté API : si la réponse est inutilisable,
  // forcer la reconnexion plutôt que de risquer une réutilisation (révocation).
  return reponse.status === 200 ? reponse : reponseSessionInvalideAvecPurge();
}
