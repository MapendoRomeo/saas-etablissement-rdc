/**
 * BFF — relais same-origin de connexion e-mail + mot de passe (US-02-02,
 * US-02-04, UX-AUTH-01, UX-AUTH-02).
 *
 * Le navigateur appelle `POST /api/auth/login` ; ce gestionnaire de route
 * relaie `{ email, password }` au backend `POST /api/v1/auth/login` (URL
 * interne `API_URL`). Objectifs :
 * - éviter tout appel cross-origin et toute exposition de l'URL interne ;
 * - ne relayer que les deux champs attendus et une réponse JSON du backend ;
 * - poser les jetons de session en cookies `HttpOnly` et les retirer du corps
 *   renvoyé au navigateur ; relayer le ticket de sélection court lorsque
 *   plusieurs établissements sont accessibles ;
 * - transmettre l'en-tête `Retry-After` en cas de limitation progressive ;
 * - ne jamais journaliser le corps (il contient le mot de passe) ;
 * - poser `Cache-Control: no-store` sur toutes les réponses.
 */

import {
  baseApi,
  entetesAppareil,
  reponseErreurBff,
  traiterReponseAuthentification,
} from "@/lib/auth/bff-session";

const TAILLE_MAX_CORPS = 8_192;
const DELAI_IMPLICITE_MS = 10_000;

function erreur(
  status: number,
  code: string,
  message: string,
  details: string[] = [],
): Response {
  return reponseErreurBff(status, code, message, details);
}

export async function POST(request: Request): Promise<Response> {
  let brut: string;
  try {
    brut = await request.text();
  } catch {
    return erreur(400, "VALIDATION_ERROR", "La requête est illisible.");
  }

  if (brut.length > TAILLE_MAX_CORPS) {
    return erreur(
      413,
      "VALIDATION_ERROR",
      "La requête est trop volumineuse.",
    );
  }

  let corps: unknown;
  try {
    corps = JSON.parse(brut);
  } catch {
    return erreur(
      400,
      "VALIDATION_ERROR",
      "La requête n'est pas un document JSON valide.",
    );
  }

  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return erreur(
      400,
      "VALIDATION_ERROR",
      "La requête n'est pas un document JSON valide.",
    );
  }

  // Seuls `email` et `password` franchissent le BFF ; la validation métier
  // (format, normalisation, limitation de tentatives) reste celle de l'API.
  const source = corps as Record<string, unknown>;
  const relais = JSON.stringify({
    email: typeof source.email === "string" ? source.email : "",
    password: typeof source.password === "string" ? source.password : "",
  });

  let reponseApi: Response;
  try {
    const signal =
      typeof AbortSignal.timeout === "function"
        ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
        : undefined;
    reponseApi = await fetch(`${baseApi()}/api/v1/auth/login`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        ...entetesAppareil(request),
      },
      body: relais,
      cache: "no-store",
      signal,
    });
  } catch {
    return erreur(
      503,
      "SERVICE_UNAVAILABLE",
      "Le service de connexion est momentanément indisponible.",
    );
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return erreur(
      502,
      "INTERNAL_ERROR",
      "Le service de connexion est momentanément indisponible.",
    );
  }

  return traiterReponseAuthentification(
    texte,
    reponseApi.status,
    reponseApi.headers.get("Retry-After"),
  );
}
