/**
 * BFF — relais same-origin de vérification du second facteur (US-02-08,
 * UX-AUTH-04, FR-AUTH-006).
 *
 * Le navigateur appelle `POST /api/auth/mfa/verify` avec `{ mfa_ticket }` et
 * soit `{ code }` (code TOTP à 6 chiffres), soit `{ recovery_code }` (code de
 * secours). Seuls ces champs franchissent le BFF ; la réponse est traitée comme
 * une authentification : en cas de succès, les jetons de session sont posés en
 * cookies `HttpOnly` et retirés du corps, ou un ticket de sélection court est
 * relayé si le compte a plusieurs établissements. Le code n'est jamais
 * journalisé ; `Retry-After` est relayé en cas de limitation progressive.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  reponseErreurBff,
  traiterReponseAuthentification,
} from "@/lib/auth/bff-session";

const TAILLE_MAX_CORPS = 8_192;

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
  const relais: Record<string, string> = {
    mfa_ticket: typeof source.mfa_ticket === "string" ? source.mfa_ticket : "",
  };
  if (typeof source.code === "string") {
    relais.code = source.code;
  }
  if (typeof source.recovery_code === "string") {
    relais.recovery_code = source.recovery_code;
  }

  let reponseApi: Response;
  try {
    reponseApi = await appelerApi(request, "/api/v1/auth/mfa/verify", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(relais),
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

  return traiterReponseAuthentification(
    texte,
    reponseApi.status,
    reponseApi.headers.get("Retry-After"),
  );
}
