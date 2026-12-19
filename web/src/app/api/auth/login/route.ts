/**
 * BFF — relais same-origin de connexion e-mail + mot de passe (US-02-02,
 * UX-AUTH-01).
 *
 * Le navigateur appelle `POST /api/auth/login` ; ce gestionnaire de route
 * relaie `{ email, password }` au backend `POST /api/v1/auth/login` (URL
 * interne `API_URL`). Objectifs :
 * - éviter tout appel cross-origin et toute exposition de l'URL interne ;
 * - ne relayer que les deux champs attendus et une réponse JSON du backend ;
 * - transmettre l'en-tête `Retry-After` en cas de limitation progressive ;
 * - ne jamais journaliser le corps (il contient le mot de passe) ;
 * - poser `Cache-Control: no-store` sur toutes les réponses.
 */

const TAILLE_MAX_CORPS = 8_192;
const DELAI_IMPLICITE_MS = 10_000;

function entetesReponse(retryAfter?: string | null): Headers {
  const entetes = new Headers({
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
  });
  if (retryAfter) {
    entetes.set("Retry-After", retryAfter);
  }
  return entetes;
}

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
    { status, headers: entetesReponse() },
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

  // Seule une réponse JSON bien formée du backend est relayée (jamais une
  // page d'erreur HTML d'un intermédiaire).
  try {
    JSON.parse(texte);
  } catch {
    return erreur(
      502,
      "INTERNAL_ERROR",
      "Le service de connexion est momentanément indisponible.",
    );
  }

  return new Response(texte, {
    status: reponseApi.status,
    headers: entetesReponse(reponseApi.headers.get("Retry-After")),
  });
}
