/**
 * BFF — relais same-origin des transitions de cycle de vie d'un établissement
 * (US-05-02, FR-SAAS-004, FR-SAAS-005, UX-PLT-04).
 *
 * `POST /api/platform/tenants/{tenantId}/{action}` relaie
 * `POST /api/v1/platform/tenants/{id}/{action}` (`activate`, `suspend`,
 * `reactivate`, `archive`). L'identifiant (UUID), l'action (liste blanche) et
 * le motif obligatoire (5 à 500 caractères) sont validés avant tout appel
 * amont ; la réponse `200` est assainie.
 */

import { reponseErreurBff } from "@/lib/auth/bff-session";
import {
  estIdentifiantTenantValide,
  estTransitionTenantValide,
  extraireSaisieTransition,
  MESSAGE_CYCLE_VIE_INDISPONIBLE,
  MESSAGE_TENANT_INTROUVABLE,
  traiterReponseTransitionTenant,
} from "@/lib/auth/bff-plateforme";
import { relayerVersApiUtilisateurs } from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = { params: Promise<{ tenantId: string; action: string }> };

export async function POST(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { tenantId, action } = await contexte.params;
  if (!estIdentifiantTenantValide(tenantId)) {
    return reponseErreurBff(404, "TENANT_NOT_FOUND", MESSAGE_TENANT_INTROUVABLE);
  }
  if (!estTransitionTenantValide(action)) {
    return reponseErreurBff(404, "TENANT_NOT_FOUND", MESSAGE_TENANT_INTROUVABLE);
  }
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
  const saisie = extraireSaisieTransition(texte);
  if ("reponse" in saisie) return saisie.reponse;

  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/platform/tenants/${encodeURIComponent(tenantId)}/${action}`,
    { method: "POST", body: JSON.stringify(saisie.corps) },
    traiterReponseTransitionTenant,
    MESSAGE_CYCLE_VIE_INDISPONIBLE,
  );
}
