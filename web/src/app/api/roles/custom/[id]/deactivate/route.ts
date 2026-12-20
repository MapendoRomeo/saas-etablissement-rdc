/**
 * BFF — relais same-origin de la désactivation d'un rôle personnalisé
 * (US-03-02, FR-IAM-005). `POST /api/roles/custom/{id}/deactivate` relaie
 * `POST /api/v1/roles/custom/{id}/deactivate` ; un rôle utilisé peut toujours
 * être désactivé, la suppression restant soumise à contrôle.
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
    `/api/v1/roles/custom/${encodeURIComponent(id)}/deactivate`,
    { method: "POST" },
    (texteApi, statusApi) =>
      traiterReponseRolePersonnalise(texteApi, statusApi, 200),
  );
}
