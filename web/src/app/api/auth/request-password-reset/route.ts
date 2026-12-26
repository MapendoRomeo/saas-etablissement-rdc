/**
 * BFF — relais same-origin de demande de réinitialisation de mot de passe
 * (US-02-07, UX-AUTH-05).
 *
 * Le navigateur appelle `POST /api/auth/request-password-reset` ; ce
 * gestionnaire de route relaie `{ email }` au backend `POST
 * /api/v1/auth/request-password-reset` (URL interne `API_URL`). Objectifs :
 * - éviter tout appel cross-origin et toute exposition de l'URL interne ;
 * - ne relayer que le champ `email` et une réponse JSON du backend ;
 * - ne jamais journaliser le corps (il contient l'adresse e-mail) ;
 * - poser `Cache-Control: no-store` sur toutes les réponses.
 */

import { appelerApi } from "@/lib/auth/appel-api";

const TAILLE_MAX_CORPS = 8_192;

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

  // Seul `email` franchit le BFF ; la validation métier (format,
  // normalisation, non-énumération) reste celle de l'API.
  const source = corps as Record<string, unknown>;
  const relais = JSON.stringify({
    email: typeof source.email === "string" ? source.email : "",
  });

  let reponseApi: Response;
  try {
    reponseApi = await appelerApi(
      request,
      "/api/v1/auth/request-password-reset",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: relais,
      },
    );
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
