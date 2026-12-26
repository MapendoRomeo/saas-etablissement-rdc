/**
 * BFF — relais same-origin du lien de remplacement d'un second facteur (US-02-08),
 * envoyé par le support à l'adresse du compte.
 *
 * `POST /api/auth/mfa/replacement` relaie `{ token, password }`, rien d'autre, et
 * rend le ticket court qui permet d'activer un nouveau second facteur : ni session,
 * ni cookie. Le corps n'est jamais journalisé ; `Retry-After` est relayé.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  reponseErreurBff,
  traiterReponseAuthentification,
} from "@/lib/auth/bff-session";

const TAILLE_MAX_CORPS = 8_192;
const MESSAGE_INDISPONIBLE =
  "Le service d'authentification multifacteur est momentanément indisponible.";

export async function POST(request: Request): Promise<Response> {
  let corps: { token?: unknown; password?: unknown } | null = null;
  try {
    const brut = await request.text();
    if (brut.length <= TAILLE_MAX_CORPS) corps = JSON.parse(brut);
  } catch {
    // Corps illisible : même refus qu'un corps incomplet.
  }
  if (typeof corps?.token !== "string" || typeof corps.password !== "string") {
    return reponseErreurBff(400, "VALIDATION_ERROR", "La requête est invalide.");
  }
  try {
    const reponse = await appelerApi(request, "/api/v1/auth/mfa/replacement", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token: corps.token, password: corps.password }),
    });
    return traiterReponseAuthentification(
      await reponse.text(),
      reponse.status,
      reponse.headers.get("Retry-After"),
    );
  } catch {
    return reponseErreurBff(503, "SERVICE_UNAVAILABLE", MESSAGE_INDISPONIBLE);
  }
}
