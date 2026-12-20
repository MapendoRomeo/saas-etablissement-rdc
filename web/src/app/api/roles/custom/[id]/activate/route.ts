/**
 * BFF — relais same-origin de l'activation d'un rôle personnalisé (US-03-02,
 * FR-IAM-005). `POST /api/roles/custom/{id}/activate` relaie
 * `POST /api/v1/roles/custom/{id}/activate` ; opération idempotente.
 */

import {
  estIdentifiantRoleValide,
  relayerVersApi,
  reponseRoleIntrouvable,
  traiterReponseRolePersonnalise,
} from "@/lib/auth/bff-roles-personnalises";

type ContexteRoute = { params: Promise<{ id: string }> };

export async function POST(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantRoleValide(id)) return reponseRoleIntrouvable();
  return relayerVersApi(
    request,
    `/api/v1/roles/custom/${encodeURIComponent(id)}/activate`,
    { method: "POST" },
    (texteApi, statusApi) =>
      traiterReponseRolePersonnalise(texteApi, statusApi, 200),
  );
}
