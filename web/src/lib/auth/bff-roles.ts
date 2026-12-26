/**
 * BFF — assainissement de la réponse du catalogue de rôles système et de
 * permissions (US-03-01, FR-IAM-004, FR-IAM-012, PRD § 9).
 *
 * Le navigateur ne reçoit que les champs nécessaires à l'écran `/roles` :
 * code, nom, description, restriction « secondaire uniquement » et codes de
 * permissions de tenant. Les rôles globaux SaaS (`SUPER_ADMIN`,
 * `SUPER_COMPTABLE`) et toute permission `saas.*` sont rejetés par défense en
 * profondeur : ils ne sont jamais exposés à un tenant. Une réponse `401` de
 * l'API est traduite en `401 SESSION_INVALID` générique avec purge des cookies
 * `HttpOnly` ; une panne amont en `503`/`502` générique.
 */

import {
  reponseErreurBff,
  reponseIndisponible,
  reponseJson,
  reponseSessionInvalideAvecPurge,
  relayerErreurApi,
} from "@/lib/auth/bff-session";

export const MESSAGE_ROLES_INDISPONIBLE =
  "Le catalogue des rôles est momentanément indisponible.";

const ROLES_SAAS_RESERVES = new Set(["SUPER_ADMIN", "SUPER_COMPTABLE"]);

export type RoleSystemeBff = {
  code: string;
  name: string;
  description: string;
  secondary_only: boolean;
  permissions: string[];
  mfa_required?: true;
  /** Pourquoi cette école ne peut pas donner ce rôle ; absent si elle le peut. */
  not_applicable?: string;
  /** Il faut choisir où il vaut (classes affectées). */
  scope_required?: true;
  /** Niveaux d'enseignement auxquels il se limite d'ordinaire. */
  suggested_levels?: string[];
};

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function assainirPermissions(valeur: unknown): string[] | null {
  if (!Array.isArray(valeur)) return null;
  const permissions: string[] = [];
  for (const element of valeur) {
    if (!estTexteNonVide(element)) return null;
    if (element.startsWith("saas.")) return null;
    permissions.push(element);
  }
  return permissions;
}

function assainirRole(valeur: unknown): RoleSystemeBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.code) ||
    !estTexteNonVide(objet.name) ||
    !estTexteNonVide(objet.description) ||
    typeof objet.secondary_only !== "boolean"
  ) {
    return null;
  }
  if (ROLES_SAAS_RESERVES.has(objet.code)) return null;
  const permissions = assainirPermissions(objet.permissions);
  if (!permissions) return null;
  return {
    code: objet.code,
    name: objet.name,
    description: objet.description,
    secondary_only: objet.secondary_only,
    permissions,
    ...(objet.mfa_required === true ? { mfa_required: true } : {}),
    ...(estTexteNonVide(objet.not_applicable)
      ? { not_applicable: objet.not_applicable }
      : {}),
    ...(objet.scope_required === true ? { scope_required: true } : {}),
    ...(Array.isArray(objet.suggested_levels) &&
    objet.suggested_levels.length > 0 &&
    objet.suggested_levels.every(estTexteNonVide)
      ? { suggested_levels: objet.suggested_levels }
      : {}),
  };
}

function lireObjetJson(texteApi: string): Record<string, unknown> | null {
  let corps: unknown;
  try {
    corps = JSON.parse(texteApi);
  } catch {
    return null;
  }
  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return null;
  }
  return corps as Record<string, unknown>;
}

function reponseErreurAmont(statusApi: number, texteApi: string): Response {
  if (statusApi >= 500) {
    return reponseErreurBff(
      503,
      "SERVICE_UNAVAILABLE",
      MESSAGE_ROLES_INDISPONIBLE,
    );
  }
  if (lireObjetJson(texteApi) === null) {
    return reponseIndisponible();
  }
  return relayerErreurApi(statusApi, texteApi);
}

/**
 * Traite la réponse de `GET /api/v1/roles` : ne relaie que la liste assainie
 * des rôles système de tenant (`{ roles: [...] }`). Un rôle SaaS ou une
 * permission `saas.*` dans la réponse amont est traité comme une réponse
 * inattendue (`502`).
 */
export function traiterReponseRolesSysteme(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) return reponseErreurAmont(statusApi, texteApi);

  const donnees = lireObjetJson(texteApi);
  if (!donnees || !Array.isArray(donnees.roles)) {
    return reponseIndisponible();
  }
  const roles: RoleSystemeBff[] = [];
  for (const element of donnees.roles) {
    const role = assainirRole(element);
    if (!role) return reponseIndisponible();
    roles.push(role);
  }
  return reponseJson(200, { roles });
}
