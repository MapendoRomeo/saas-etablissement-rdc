/**
 * Relais de la vérification publique d'un bulletin (UX-RCP-03), sans session : le
 * navigateur ne connaît pas l'adresse de l'API, et rien de la réponse n'est gardé ici.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import { reponseErreurBff } from "@/lib/auth/bff-session";

/** Trente-deux chiffres hexadécimaux, comme dans le code QR ; les tirets sont admis. */
const CODE = /^[0-9a-f-]{32,36}$/i;
const MESSAGE_INDISPONIBLE =
  "Le service est momentanément indisponible. Réessayez dans un instant.";

export async function relayerVerification(
  request: Request,
  code: string,
): Promise<Response> {
  if (!CODE.test(code)) {
    return reponseErreurBff(
      404,
      "REPORT_CARD_UNKNOWN",
      "Aucun bulletin publié ne porte ce code.",
    );
  }
  let amont: Response;
  let texte: string;
  try {
    amont = await appelerApi(
      request,
      `/api/v1/report-card-verifications/${code}`,
    );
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
    "X-Robots-Tag": "noindex, nofollow",
  });
  const attente = amont.headers.get("retry-after");
  if (attente) entetes.set("Retry-After", attente);
  return new Response(texte, { status: amont.status, headers: entetes });
}
