/**
 * BFF — relais same-origin du retrait d'une attribution de rôle (US-03-06,
 * FR-IAM-003, FR-IAM-007, FR-IAM-009, UX-IAM-06).
 *
 * `DELETE /api/users/{id}/roles/{assignmentId}` relaie `DELETE
 * /api/v1/users/{id}/roles/{assignmentId}` (permission `role.assign`). Le
 * retrait est effectif immédiatement, sans attendre l'expiration du jeton du
 * membre ; l'opération est auditée. Un identifiant d'utilisateur non UUID est
 * refusé en `404 USER_NOT_FOUND`, un identifiant d'attribution non UUID en
 * `404 ASSIGNMENT_NOT_FOUND`, sans appel API.
 *
 * `PUT` sur la même adresse change où vaut le rôle, sans le retirer (`scopes` et la
 * `version` lue ; `409 VERSION_CONFLICT` si quelqu'un l'a changé entre-temps).
 */

import {
  estIdentifiantUtilisateurValide,
  extraireSaisiePortee,
  relayerVersApiUtilisateurs,
  reponseAttributionRoleIntrouvable,
  reponseUtilisateurIntrouvable,
  traiterReponseAttributionRole,
  traiterReponseRetraitRole,
} from "@/lib/auth/bff-utilisateurs";

type ContexteRoute = {
  params: Promise<{ id: string; assignmentId: string }>;
};

export async function DELETE(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id, assignmentId } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) {
    return reponseUtilisateurIntrouvable();
  }
  if (!estIdentifiantUtilisateurValide(assignmentId)) {
    return reponseAttributionRoleIntrouvable();
  }
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/roles/${encodeURIComponent(assignmentId)}`,
    { method: "DELETE" },
    traiterReponseRetraitRole,
  );
}

export async function PUT(
  request: Request,
  contexte: ContexteRoute,
): Promise<Response> {
  const { id, assignmentId } = await contexte.params;
  if (!estIdentifiantUtilisateurValide(id)) {
    return reponseUtilisateurIntrouvable();
  }
  if (!estIdentifiantUtilisateurValide(assignmentId)) {
    return reponseAttributionRoleIntrouvable();
  }
  const saisie = extraireSaisiePortee(await request.text());
  if ("reponse" in saisie) return saisie.reponse;
  return relayerVersApiUtilisateurs(
    request,
    `/api/v1/users/${encodeURIComponent(id)}/roles/${encodeURIComponent(assignmentId)}`,
    { method: "PUT", body: JSON.stringify(saisie.corps) },
    traiterReponseAttributionRole,
  );
}
