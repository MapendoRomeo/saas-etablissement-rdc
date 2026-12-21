/**
 * BFF — relais same-origin des rôles attribués à un membre de l'établissement
 * (US-03-06, FR-IAM-003, FR-IAM-007, FR-IAM-009, UX-IAM-06).
 *
 * `GET /api/users/{id}/roles` relaie `GET /api/v1/users/{id}/roles`
 * (permission `user.read`) : rôles système et personnalisés attribués au
 * membre, portée effective, permissions de tenant, auteur et date.
 * `POST /api/users/{id}/roles` relaie `POST /api/v1/users/{id}/roles`
 * (permission `role.assign`) avec une saisie normalisée : exactement un rôle
 * (`role_code` ou `custom_role_id`) et une portée facultative `scopes`.
 * L'attribution prend effet immédiatement. Un identifiant non UUID est refusé
 * en `404 USER_NOT_FOUND` sans appel API.
 */

import { reponseErreurBff } from "@/lib/auth/bff-session";
import {
  estIdentifiantUtilisateurValide,
  extraireSaisieAttribution,
  relayerVersApiUtilisateurs,
  reponseUtilisateurIntrouvable,
  traiterReponseAttributionRole,
  traiterReponseRolesMembre,
} from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = { params: Promise<{ id: string }> };

export async function GET(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) {
    return reponseUtilisateurIntrouvable();
  }
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/roles`,
    { method: "GET" },
    traiterReponseRolesMembre,
  );
}

export async function POST(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) {
    return reponseUtilisateurIntrouvable();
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
  const saisie = extraireSaisieAttribution(texte);
  if ("reponse" in saisie) return saisie.reponse;

  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/roles`,
    { method: "POST", body: JSON.stringify(saisie.corps) },
    traiterReponseAttributionRole,
  );
}
