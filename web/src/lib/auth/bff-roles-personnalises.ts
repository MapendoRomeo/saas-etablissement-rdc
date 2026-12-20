/**
 * BFF — assainissement des réponses des rôles personnalisés d'établissement et
 * du catalogue des permissions (US-03-02, FR-IAM-005, BR-IAM-02, BR-IAM-03,
 * EC-23, UX-IAM-04/05).
 *
 * Le navigateur ne reçoit que les champs nécessaires aux écrans `/roles/
 * personnalises` : identifiant, code, nom, description, état actif, portée
 * (`tenant`, « Établissement »), codes de permissions de tenant, utilisation
 * et horodatages. Toute permission `saas.*` ou tout code de rôle SaaS dans une
 * réponse amont est rejeté (`502`) par défense en profondeur. Une réponse
 * `401` de l'API devient `401 SESSION_INVALID` avec purge des cookies
 * `HttpOnly` ; une panne amont devient `503` générique ; les erreurs métier
 * (`404 ROLE_NOT_FOUND`, `409 ROLE_IN_USE`, `422 VALIDATION_ERROR`) sont
 * relayées telles quelles.
 */

import {
  COOKIE_ACCES,
  MESSAGE_SESSION_INVALIDE,
  baseApi,
  lireCookie,
  reponseErreurBff,
  reponseIndisponible,
  reponseJson,
  reponseSessionInvalideAvecPurge,
  relayerErreurApi,
} from "@/lib/auth/bff-session";

const DELAI_IMPLICITE_MS = 10_000;

function signalDelai(): AbortSignal | undefined {
  return typeof AbortSignal.timeout === "function"
    ? AbortSignal.timeout(DELAI_IMPLICITE_MS)
    : undefined;
}

/**
 * Relais serveur générique vers l'API : lit le cookie `HttpOnly` `saas_access`,
 * appelle `cheminApi` avec `Authorization: Bearer`, puis confie la réponse au
 * traiteur fourni. Sans cookie, `401 SESSION_INVALID` sans appel API ; API
 * injoignable ou illisible → `503`/`502` génériques.
 */
export async function relayerVersApi(
  request: Request,
  cheminApi: string,
  init: { method: string; body?: string },
  traiter: (texteApi: string, statusApi: number) => Response,
): Promise<Response> {
  const accessToken = lireCookie(request, COOKIE_ACCES);
  if (!accessToken) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }
  const headers: Record<string, string> = {
    Accept: "application/json",
    Authorization: `Bearer ${accessToken}`,
  };
  if (init.body !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  let reponseApi: Response;
  try {
    reponseApi = await fetch(`${baseApi()}${cheminApi}`, {
      method: init.method,
      headers,
      body: init.body,
      cache: "no-store",
      signal: signalDelai(),
    });
  } catch {
    return reponseErreurBff(
      503,
      "SERVICE_UNAVAILABLE",
      MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE,
    );
  }
  if (reponseApi.status === 204) {
    return new Response(null, {
      status: 204,
      headers: { "Cache-Control": "no-store" },
    });
  }
  let texte: string;
  try {
    texte = await reponseApi.text();
  } catch {
    return reponseErreurBff(
      502,
      "INTERNAL_ERROR",
      MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE,
    );
  }
  return traiter(texte, reponseApi.status);
}

export const MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE =
  "Les rôles personnalisés sont momentanément indisponibles.";
export const MESSAGE_PERMISSIONS_INDISPONIBLE =
  "Le catalogue des permissions est momentanément indisponible.";
export const MESSAGE_ROLE_INTROUVABLE =
  "Le rôle personnalisé demandé est introuvable.";

export const ROLES_SAAS_RESERVES = new Set(["SUPER_ADMIN", "SUPER_COMPTABLE"]);

export type PermissionTenantBff = {
  code: string;
  domain: string;
  description: string;
};

export type RolePersonnaliseBff = {
  id: string;
  code: string;
  name: string;
  description: string;
  active: boolean;
  scope: "tenant";
  permissions: string[];
  used: boolean;
  used_count: number;
  created_at: string;
  updated_at: string;
};

const FORMAT_UUID =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Un identifiant de rôle est un UUID ; tout autre chemin est refusé. */
export function estIdentifiantRoleValide(valeur: string): boolean {
  return FORMAT_UUID.test(valeur);
}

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

/** Assainit un rôle personnalisé ; `null` si la forme ou la portée diffère. */
export function assainirRolePersonnalise(
  valeur: unknown,
): RolePersonnaliseBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    !estTexteNonVide(objet.code) ||
    !estTexteNonVide(objet.name) ||
    !estTexteNonVide(objet.description) ||
    typeof objet.active !== "boolean" ||
    typeof objet.used !== "boolean" ||
    typeof objet.used_count !== "number" ||
    !Number.isInteger(objet.used_count) ||
    objet.used_count < 0 ||
    !estTexteNonVide(objet.created_at) ||
    !estTexteNonVide(objet.updated_at)
  ) {
    return null;
  }
  if (objet.scope !== "tenant") return null;
  if (ROLES_SAAS_RESERVES.has(objet.code)) return null;
  const permissions = assainirPermissions(objet.permissions);
  if (!permissions) return null;
  return {
    id: objet.id,
    code: objet.code,
    name: objet.name,
    description: objet.description,
    active: objet.active,
    scope: "tenant",
    permissions,
    used: objet.used,
    used_count: objet.used_count,
    created_at: objet.created_at,
    updated_at: objet.updated_at,
  };
}

function assainirPermissionTenant(valeur: unknown): PermissionTenantBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.code) ||
    !estTexteNonVide(objet.domain) ||
    !estTexteNonVide(objet.description)
  ) {
    return null;
  }
  if (objet.code.startsWith("saas.")) return null;
  return {
    code: objet.code,
    domain: objet.domain,
    description: objet.description,
  };
}

export function lireObjetJson(texteApi: string): Record<string, unknown> | null {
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

/** Réponse `404 ROLE_NOT_FOUND` générique (identifiant invalide ou inconnu). */
export function reponseRoleIntrouvable(): Response {
  return reponseErreurBff(404, "ROLE_NOT_FOUND", MESSAGE_ROLE_INTROUVABLE);
}

/** Traduit une réponse d'erreur de l'API en réponse BFF générique ou relayée. */
export function traiterErreurAmontRole(
  texteApi: string,
  statusApi: number,
  messageIndisponible: string,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi >= 500) {
    return reponseErreurBff(503, "SERVICE_UNAVAILABLE", messageIndisponible);
  }
  if (lireObjetJson(texteApi) === null) {
    return reponseIndisponible();
  }
  return relayerErreurApi(statusApi, texteApi);
}

/** Traite `GET /api/v1/permissions` : catalogue des permissions de tenant. */
export function traiterReponsePermissions(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmontRole(
      texteApi,
      statusApi,
      MESSAGE_PERMISSIONS_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees || !Array.isArray(donnees.permissions)) {
    return reponseIndisponible();
  }
  const permissions: PermissionTenantBff[] = [];
  for (const element of donnees.permissions) {
    const permission = assainirPermissionTenant(element);
    if (!permission) return reponseIndisponible();
    permissions.push(permission);
  }
  return reponseJson(200, { permissions });
}

/** Traite `GET /api/v1/roles/custom` : rôles personnalisés du tenant. */
export function traiterReponseListeRolesPersonnalises(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmontRole(
      texteApi,
      statusApi,
      MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees || !Array.isArray(donnees.roles)) {
    return reponseIndisponible();
  }
  const roles: RolePersonnaliseBff[] = [];
  for (const element of donnees.roles) {
    const role = assainirRolePersonnalise(element);
    if (!role) return reponseIndisponible();
    roles.push(role);
  }
  return reponseJson(200, { roles });
}

/**
 * Traite une réponse portant un rôle unique (`GET`, `POST`, `PUT`,
 * `/activate`, `/deactivate`) : `statusAttendu` vaut `201` à la création et
 * `200` sinon. Seuls les champs assainis du rôle sont relayés.
 */
export function traiterReponseRolePersonnalise(
  texteApi: string,
  statusApi: number,
  statusAttendu: 200 | 201,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== statusAttendu) {
    return traiterErreurAmontRole(
      texteApi,
      statusApi,
      MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees) return reponseIndisponible();
  const role = assainirRolePersonnalise(donnees.role);
  if (!role) return reponseIndisponible();
  return reponseJson(statusAttendu, { role });
}

/**
 * Extrait et normalise la saisie d'un rôle transmise par l'écran : seuls
 * `code` (facultatif en modification), `name`, `description` et `permissions`
 * sont relayés à l'API. Toute autre clé est ignorée.
 */
export function extraireSaisieRole(
  texteBrut: string,
): { corps: Record<string, unknown> } | { reponse: Response } {
  if (texteBrut.length > 32_768) {
    return {
      reponse: reponseErreurBff(
        413,
        "VALIDATION_ERROR",
        "La requête est trop volumineuse.",
      ),
    };
  }
  let corps: unknown;
  try {
    corps = JSON.parse(texteBrut);
  } catch {
    return {
      reponse: reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "La requête n'est pas un document JSON valide.",
      ),
    };
  }
  if (typeof corps !== "object" || corps === null || Array.isArray(corps)) {
    return {
      reponse: reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "La requête n'est pas un document JSON valide.",
      ),
    };
  }
  const source = corps as Record<string, unknown>;
  const invalide = (): { reponse: Response } => ({
    reponse: reponseErreurBff(
      400,
      "VALIDATION_ERROR",
      "La requête est invalide.",
    ),
  });
  if (
    typeof source.name !== "string" ||
    typeof source.description !== "string" ||
    !Array.isArray(source.permissions) ||
    !source.permissions.every((element) => typeof element === "string")
  ) {
    return invalide();
  }
  const saisie: Record<string, unknown> = {
    name: source.name,
    description: source.description,
    permissions: source.permissions,
  };
  if (source.code !== undefined) {
    if (typeof source.code !== "string") return invalide();
    saisie.code = source.code;
  }
  return { corps: saisie };
}
