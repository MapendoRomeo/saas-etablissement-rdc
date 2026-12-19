/**
 * BFF — relais same-origin de réinitialisation de mot de passe (US-02-07,
 * UX-AUTH-05).
 *
 * Le navigateur appelle `POST /api/auth/reset-password` ; ce gestionnaire de
 * route relaie `{ token, password }` au backend `POST
 * /api/v1/auth/reset-password` (URL interne `API_URL`). Objectifs :
 * - éviter tout appel cross-origin et toute exposition de l'URL interne ;
 * - ne relayer que les champs `token` et `password` et une réponse JSON du
 *   backend ;
 * - ne jamais journaliser le corps (il contient le jeton à usage unique et le
 *   nouveau mot de passe) ;
 * - poser `Cache-Control: no-store` sur toutes les réponses.
 */

const TAILLE_MAX_CORPS = 8_192;
const DELAI_IMPLICITE_MS = 10_000;

const ENTETES_REPONSE = {
  "Content-Type": "application/json; charset=utf-8",
  "Cache-Control": "no-store",
} as const;

function erreur(
  status: number,
  code: string,
  message: string,
  details: string[] = [],
): Response {
  return new Response(
    JSON.stringify({
      code,
      message,
      details,
      request_id: null,
      trace_id: null,
    }),
    { status, headers: ENTETES_REPONSE },
  );
}

function baseApi(): string {
  const configuree = process.env.API_URL?.trim();
  const base =
    configuree && configuree.length > 0
      ? configuree
      : "http://127.0.0.1:8081";
  return base.replace(/\/+$/, "");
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

  // Seuls `token` et `password` franchissent le BFF ; la validation métier
  // (jeton à usage unique, expiration, politique de mot de passe) reste celle
  // de l'API.
  const source = corps as Record<string, unknown>;
  const relais = JSON.stringify({
    token: typeof source.token === "string" ? source.token : "",
    password: typeof source.password === "string" ? source.password : "",
  });

  let reponseApi: Response;
  try {
    const signal =
      typeof AbortSignal.timeout === "function"
        ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
        : undefined;
    reponseApi = await fetch(`${baseApi()}/api/v1/auth/reset-password`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
      },
      body: relais,
      cache: "no-store",
      signal,
    });
  } catch {
    return erreur(
      503,
      "SERVICE_UNAVAILABLE",
      "Le service de réinitialisation est momentanément indisponible.",
    );
  }

  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return erreur(
      502,
      "INTERNAL_ERROR",
      "Le service de réinitialisation est momentanément indisponible.",
    );
  }

  // Seule une réponse JSON bien formée du backend est relayée (jamais une
  // page d'erreur HTML d'un intermédiaire).
  try {
    JSON.parse(texte);
  } catch {
    return erreur(
      502,
      "INTERNAL_ERROR",
      "Le service de réinitialisation est momentanément indisponible.",
    );
  }

  return new Response(texte, {
    status: reponseApi.status,
    headers: ENTETES_REPONSE,
  });
}
