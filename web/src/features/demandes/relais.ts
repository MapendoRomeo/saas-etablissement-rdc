/**
 * Relais des demandes d'inscription vers l'API, sans session (FR-SAAS-001) : le
 * navigateur ne connaît pas l'adresse de l'API, et seul du JSON lui revient. Le corps
 * porte des coordonnées : il n'est ni journalisé ni gardé ici.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import { CLE_IDEMPOTENCE } from "@/lib/auth/bff-relais";
import { reponseErreurBff } from "@/lib/auth/bff-session";

const CHEMIN = "/api/v1/school-applications";
const TAILLE_MAX = 16_384;
const JETON = /^[0-9a-f]{64}$/;
const MESSAGE_INDISPONIBLE =
  "Le service est momentanément indisponible. Réessayez dans un instant.";

const CHAMPS = [
  "school_name",
  "levels",
  "province",
  "city",
  "address",
  "student_estimate",
  "contact_name",
  "contact_role",
  "contact_email",
  "contact_phone",
  "message",
  "consent",
  "website",
] as const;

async function relayer(
  request: Request,
  chemin: string,
  init?: Parameters<typeof appelerApi>[2],
): Promise<Response> {
  let amont: Response;
  let texte: string;
  try {
    amont = await appelerApi(request, chemin, init);
    texte = await amont.text();
  } catch {
    return reponseErreurBff(503, "SERVICE_UNAVAILABLE", MESSAGE_INDISPONIBLE);
  }
  try {
    JSON.parse(texte);
  } catch {
    // La page d'erreur d'un intermédiaire n'atteint pas le navigateur.
    return reponseErreurBff(502, "INTERNAL_ERROR", MESSAGE_INDISPONIBLE);
  }
  const entetes = new Headers({
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
  });
  const attente = amont.headers.get("retry-after");
  if (attente) entetes.set("Retry-After", attente);
  return new Response(texte, { status: amont.status, headers: entetes });
}

/** Envoie à l'API les seuls champs nommés, pour qu'elle les contrôle. */
async function relayerSaisie(
  request: Request,
  chemin: string,
  champs: readonly string[],
  entetes: Record<string, string> = {},
): Promise<Response> {
  const illisible = () =>
    reponseErreurBff(400, "VALIDATION_ERROR", "La requête est illisible.");
  let corps: unknown;
  try {
    const brut = await request.text();
    if (brut.length > TAILLE_MAX) {
      return reponseErreurBff(
        413,
        "PAYLOAD_TOO_LARGE",
        "La requête est trop volumineuse.",
      );
    }
    corps = JSON.parse(brut);
  } catch {
    return illisible();
  }
  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return illisible();
  }
  const saisie = corps as Record<string, unknown>;
  return relayer(request, chemin, {
    method: "POST",
    headers: { "Content-Type": "application/json", ...entetes },
    body: JSON.stringify(
      Object.fromEntries(champs.map((champ) => [champ, saisie[champ]])),
    ),
  });
}

export async function relayerDepot(request: Request): Promise<Response> {
  const cle = request.headers.get("idempotency-key");
  return relayerSaisie(
    request,
    CHEMIN,
    CHAMPS,
    cle && CLE_IDEMPOTENCE.test(cle) ? { "Idempotency-Key": cle } : {},
  );
}

export async function relayerRenvoi(request: Request): Promise<Response> {
  return relayerSaisie(request, `${CHEMIN}/resend`, ["reference", "email"]);
}

const lienPerdu = () =>
  reponseErreurBff(
    404,
    "APPLICATION_NOT_FOUND",
    "Ce lien de suivi n'est plus valable.",
  );

export async function relayerReponse(
  request: Request,
  jeton: string,
): Promise<Response> {
  if (!JETON.test(jeton)) return lienPerdu();
  return relayerSaisie(request, `${CHEMIN}/${jeton}/reply`, ["message"]);
}

export async function relayerSuivi(
  request: Request,
  jeton: string,
): Promise<Response> {
  if (!JETON.test(jeton)) return lienPerdu();
  return relayer(request, `${CHEMIN}/${jeton}`);
}
