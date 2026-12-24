/**
 * BFF — relais same-origin du provisionnement d'un établissement et de son
 * administrateur initial (US-05-01, FR-SAAS-001..003, UX-PLAT-01).
 *
 * `POST /api/platform/tenants` relaie `POST /api/v1/platform/tenants`
 * (permission globale `saas.tenant.approve`) avec le cookie de session
 * `HttpOnly` converti en `Authorization: Bearer` et une saisie limitée à une
 * liste blanche. La réponse `201` est assainie : le jeton brut
 * `invitation_token` n'est jamais renvoyé au navigateur.
 */

import { reponseErreurBff } from "@/lib/auth/bff-session";
import {
  extraireSaisieProvisionnement,
  MESSAGE_PROVISIONNEMENT_INDISPONIBLE,
  traiterReponseProvisionnement,
} from "@/lib/auth/bff-plateforme";
import { relayerVersApiUtilisateurs } from "@/lib/auth/bff-utilisateurs";

export async function POST(request: Request): Promise<Response> {
  let texte: string;
  try {
    texte = await request.text();
  } catch {
    return reponseErreurBff(
      400,
      "VALIDATION_ERROR",
      "La requête est illisible.",
    );
  }
  const saisie = extraireSaisieProvisionnement(texte);
  if ("reponse" in saisie) return saisie.reponse;

  return relayerVersApiUtilisateurs(
    request,
    "/api/v1/platform/tenants",
    { method: "POST", body: JSON.stringify(saisie.corps) },
    traiterReponseProvisionnement,
    MESSAGE_PROVISIONNEMENT_INDISPONIBLE,
  );
}
