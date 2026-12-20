/**
 * BFF — relais same-origin des rôles personnalisés d'établissement (US-03-02,
 * FR-IAM-005, UX-IAM-04/05).
 *
 * - `GET /api/roles/custom` relaie `GET /api/v1/roles/custom` (liste assainie
 *   des rôles du tenant courant) ;
 * - `POST /api/roles/custom` relaie `POST /api/v1/roles/custom` avec
 *   `Authorization: Bearer` et une saisie normalisée (seuls `code`, `name`,
 *   `description` et `permissions` sont transmis). `201` en succès ;
 *   `409 ROLE_CODE_TAKEN` et `422 VALIDATION_ERROR` sont relayés tels quels.
 */

import {
  extraireSaisieRole,
  relayerVersApi,
  traiterReponseListeRolesPersonnalises,
  traiterReponseRolePersonnalise,
} from "@/lib/auth/bff-roles-personnalises";
import { reponseErreurBff } from "@/lib/auth/bff-session";

export async function GET(request: Request): Promise<Response> {
  return relayerVersApi(
    request,
    "/api/v1/roles/custom",
    { method: "GET" },
    traiterReponseListeRolesPersonnalises,
  );
}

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
  const saisie = extraireSaisieRole(texte);
  if ("reponse" in saisie) return saisie.reponse;

  return relayerVersApi(
    request,
    "/api/v1/roles/custom",
    { method: "POST", body: JSON.stringify(saisie.corps) },
    (texteApi, statusApi) =>
      traiterReponseRolePersonnalise(texteApi, statusApi, 201),
  );
}
