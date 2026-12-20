/**
 * BFF — relais same-origin d'un rôle personnalisé (US-03-02, US-03-03,
 * FR-IAM-005, FR-IAM-008, UX-IAM-05).
 *
 * - `GET /api/roles/custom/{id}` : détail assaini du rôle (portée comprise) ;
 * - `PUT /api/roles/custom/{id}` : modification (nom, description,
 *   permissions et portée `scopes` ; le code est immuable côté API) ;
 * - `DELETE /api/roles/custom/{id}` : suppression ; le paramètre
 *   `?confirmer=<code>` est relayé à l'API (obligatoire pour un rôle utilisé,
 *   sinon `409 ROLE_IN_USE` relayé). `204` en succès.
 *
 * Un identifiant qui n'est pas un UUID est refusé en `404 ROLE_NOT_FOUND`
 * générique sans appel à l'API.
 */

import {
  estIdentifiantRoleValide,
  extraireSaisieRole,
  MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE,
  relayerVersApi,
  reponseRoleIntrouvable,
  traiterErreurAmontRole,
  traiterReponseRolePersonnalise,
} from "@/lib/auth/bff-roles-personnalises";
import { reponseErreurBff } from "@/lib/auth/bff-session";

type ContexteRoute = { params: Promise<{ id: string }> };

export async function GET(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantRoleValide(id)) return reponseRoleIntrouvable();
  return relayerVersApi(
    request,
    `/api/v1/roles/custom/${encodeURIComponent(id)}`,
    { method: "GET" },
    (texteApi, statusApi) =>
      traiterReponseRolePersonnalise(texteApi, statusApi, 200),
  );
}

export async function PUT(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantRoleValide(id)) return reponseRoleIntrouvable();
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
    `/api/v1/roles/custom/${encodeURIComponent(id)}`,
    { method: "PUT", body: JSON.stringify(saisie.corps) },
    (texteApi, statusApi) =>
      traiterReponseRolePersonnalise(texteApi, statusApi, 200),
  );
}

export async function DELETE(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantRoleValide(id)) return reponseRoleIntrouvable();
  const confirmer = new URL(request.url).searchParams.get("confirmer")?.trim();
  const suffixe =
    confirmer && confirmer !== ""
      ? `?confirmer=${encodeURIComponent(confirmer)}`
      : "";
  return relayerVersApi(
    request,
    `/api/v1/roles/custom/${encodeURIComponent(id)}${suffixe}`,
    { method: "DELETE" },
    (texteApi, statusApi) =>
      traiterErreurAmontRole(
        texteApi,
        statusApi,
        MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE,
      ),
  );
}
