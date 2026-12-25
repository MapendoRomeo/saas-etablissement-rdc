/**
 * BFF — relais same-origin de réauthentification pour action sensible
 * (step-up, US-02-08, UX-AUTH-09).
 *
 * Le navigateur appelle `POST /api/auth/step-up` avec exactement un moyen
 * (`password`, `code` TOTP à 6 chiffres ou `recovery_code`) et, en option,
 * `action`. Le BFF relaie sa valeur en `Authorization: Bearer` (cookie
 * `saas_access`) à `POST /api/v1/auth/step-up`, exige un cookie de session et
 * pose le jeton de step-up (5 minutes) dans un cookie `HttpOnly` `saas_stepup`
 * limité au préfixe `/api` : le navigateur n'en voit jamais la valeur. Les
 * futurs relais d'actions sensibles convertiront ce cookie en en-tête
 * `x-step-up-token`. Le corps (mot de passe ou code) n'est jamais journalisé.
 */

import {
  baseApi,
  reponseErreurBff,
  traiterReponseStepUp,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";

const TAILLE_MAX_CORPS = 8_192;
const DELAI_IMPLICITE_MS = 10_000;
const MESSAGE_INDISPONIBLE =
  "Le service de réauthentification est momentanément indisponible.";

export async function POST(request: Request): Promise<Response> {
  return avecSession(request, MESSAGE_INDISPONIBLE, async (accessToken) => {
    let brut: string;
    try {
      brut = await request.text();
    } catch {
      return reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "La requête est illisible.",
      );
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
    const relais: Record<string, string> = {};
    for (const cle of ["password", "code", "recovery_code", "action"]) {
      if (typeof source[cle] === "string") {
        relais[cle] = source[cle];
      }
    }

    let reponseApi: Response;
    try {
      const signal =
        typeof AbortSignal.timeout === "function"
          ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
          : undefined;
      reponseApi = await fetch(`${baseApi()}/api/v1/auth/step-up`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Accept: "application/json",
          Authorization: `Bearer ${accessToken}`,
        },
        body: JSON.stringify(relais),
        cache: "no-store",
        signal,
      });
    } catch {
      return reponseErreurBff(
        503,
        "SERVICE_UNAVAILABLE",
        "Le service de vérification est momentanément indisponible.",
      );
    }

    let texte: string;
    try {
      texte = await reponseApi.text();
    } catch {
      return reponseErreurBff(
        502,
        "INTERNAL_ERROR",
        "Le service de vérification est momentanément indisponible.",
      );
    }

    return traiterReponseStepUp(
      texte,
      reponseApi.status,
      reponseApi.headers.get("Retry-After"),
    );
  });
}
