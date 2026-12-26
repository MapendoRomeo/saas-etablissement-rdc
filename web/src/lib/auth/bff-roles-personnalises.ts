/**
 * BFF — assainissement des réponses des rôles personnalisés d'établissement et
 * du catalogue des permissions (US-03-02, US-03-03, US-03-04, FR-IAM-005,
 * FR-IAM-006, FR-IAM-008, FR-IAM-014, BR-IAM-02, BR-IAM-03, EC-23,
 * UX-IAM-04/05).
 *
 * Le navigateur ne reçoit que les champs nécessaires aux écrans `/roles/
 * personnalises` : identifiant, code, nom, description, état actif, portée
 * (`tenant` ou `restricted` avec ses cibles `scopes`), codes de permissions de
 * tenant, utilisation et horodatages. Le catalogue des permissions porte aussi
 * `attributable` (US-03-04) : les codes détenus par l'acteur, obligatoirement
 * présents dans le catalogue. Toute permission `saas.*`, tout code de rôle
 * SaaS, tout code attribuable hors catalogue ou toute portée incohérente dans
 * une réponse amont est rejeté (`502`) par défense en profondeur. Une réponse
 * `401` de l'API devient `401 SESSION_INVALID` avec purge des cookies
 * `HttpOnly`, sauf `STEP_UP_REQUIRED` (identité à confirmer), relayé tel quel ;
 * une panne amont devient `503` générique ; les erreurs métier
 * (`404 ROLE_NOT_FOUND`, `409 ROLE_IN_USE`, `422 VALIDATION_ERROR`,
 * `403 PRIVILEGE_ESCALATION`) sont relayées telles quelles.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_STEP_UP,
  lireCookie,
  reponseErreurBff,
  reponseIndisponible,
  reponseJson,
  reponseSessionInvalideAvecPurge,
  relayerErreurApi,
} from "@/lib/auth/bff-session";
import { avecSession } from "@/lib/auth/rafraichissement";
import {
  estIdentifiantUuid,
  estTypePortee,
  normaliserPortees,
  type PorteeRole,
} from "@/lib/roles/portee";

/**
 * Preuve d'une identité confirmée à l'instant, pour les rôles sensibles
 * (architecture § 7.4). Elle vit dans un cookie `HttpOnly` : seul le serveur
 * peut la présenter à l'API.
 */
export function entetesConfirmation(request: Request): Record<string, string> {
  const jeton = lireCookie(request, COOKIE_STEP_UP);
  return jeton ? { "X-Step-Up-Token": jeton } : {};
}

/** L'API attend une confirmation d'identité : la session, elle, reste bonne. */
export function exigeConfirmation(texteApi: string, statusApi: number): boolean {
  return (
    statusApi === 401 && lireObjetJson(texteApi)?.code === "STEP_UP_REQUIRED"
  );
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
  return avecSession(request, MESSAGE_ROLES_PERSONNALISES_INDISPONIBLE, async (accessToken) => {
    const headers: Record<string, string> = {
      Accept: "application/json",
      Authorization: `Bearer ${accessToken}`,
      ...entetesConfirmation(request),
    };
    if (init.body !== undefined) {
      headers["Content-Type"] = "application/json";
    }
    let reponseApi: Response;
    try {
      reponseApi = await appelerApi(request, cheminApi, {
        method: init.method,
        headers,
        body: init.body,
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
    return exigeConfirmation(texte, reponseApi.status)
      ? relayerErreurApi(reponseApi.status, texte)
      : traiter(texte, reponseApi.status);
  });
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
  mfa_required?: true;
};

export type RolePersonnaliseBff = {
  id: string;
  code: string;
  name: string;
  description: string;
  active: boolean;
  scope: "tenant" | "restricted";
  scopes: PorteeRole[];
  permissions: string[];
  mfa_required?: true;
  used: boolean;
  used_count: number;
  created_at: string;
  updated_at: string;
  /** À renvoyer pour modifier le rôle : deux personnes ne s'écrasent pas. */
  version?: number;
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
  if (objet.scope !== "tenant" && objet.scope !== "restricted") return null;
  if (ROLES_SAAS_RESERVES.has(objet.code)) return null;
  const scopes = normaliserPortees(objet.scopes);
  if (!scopes) return null;
  if ((objet.scope === "tenant") !== (scopes.length === 0)) return null;
  const permissions = assainirPermissions(objet.permissions);
  if (!permissions) return null;
  return {
    id: objet.id,
    code: objet.code,
    name: objet.name,
    description: objet.description,
    active: objet.active,
    scope: objet.scope,
    scopes,
    permissions,
    ...(objet.mfa_required === true ? { mfa_required: true } : {}),
    used: objet.used,
    used_count: objet.used_count,
    created_at: objet.created_at,
    updated_at: objet.updated_at,
    ...(Number.isInteger(objet.version)
      ? { version: objet.version as number }
      : {}),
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
    ...(objet.mfa_required === true ? { mfa_required: true } : {}),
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

/**
 * Traite `GET /api/v1/permissions` : catalogue des permissions de tenant et
 * codes attribuables par l'acteur (`attributable`, US-03-04). Chaque code
 * attribuable doit exister dans le catalogue, sans doublon ni préfixe `saas.`.
 */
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
  if (
    !donnees ||
    !Array.isArray(donnees.permissions) ||
    !Array.isArray(donnees.attributable)
  ) {
    return reponseIndisponible();
  }
  const permissions: PermissionTenantBff[] = [];
  const codesCatalogue = new Set<string>();
  for (const element of donnees.permissions) {
    const permission = assainirPermissionTenant(element);
    if (!permission) return reponseIndisponible();
    permissions.push(permission);
    codesCatalogue.add(permission.code);
  }
  const attributable: string[] = [];
  const vus = new Set<string>();
  for (const element of donnees.attributable) {
    if (!estTexteNonVide(element)) return reponseIndisponible();
    if (element.startsWith("saas.")) return reponseIndisponible();
    if (!codesCatalogue.has(element) || vus.has(element)) {
      return reponseIndisponible();
    }
    vus.add(element);
    attributable.push(element);
  }
  return reponseJson(200, { permissions, attributable });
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
 * `code` (facultatif en modification), `version` (en modification), `name`,
 * `description`, `permissions` et `scopes` (cibles de portée, vide =
 * Établissement) sont relayés à l'API.
 * Toute autre clé est ignorée. `scopes` est toujours relayé (liste vide par
 * défaut) pour que la modification remplace intégralement la portée.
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
    scopes: [],
  };
  if (source.code !== undefined) {
    if (typeof source.code !== "string") return invalide();
    saisie.code = source.code;
  }
  if (source.version !== undefined) {
    if (!Number.isInteger(source.version)) return invalide();
    saisie.version = source.version;
  }
  if (source.scopes !== undefined) {
    if (!Array.isArray(source.scopes)) return invalide();
    const scopes: PorteeRole[] = [];
    for (const element of source.scopes) {
      if (
        typeof element !== "object" ||
        element === null ||
        Array.isArray(element)
      ) {
        return invalide();
      }
      const portee = element as Record<string, unknown>;
      for (const cle of Object.keys(portee)) {
        if (cle !== "type" && cle !== "id") return invalide();
      }
      if (!estTypePortee(portee.type)) return invalide();
      if (portee.id === undefined || portee.id === null) {
        scopes.push({ type: portee.type, id: null });
        continue;
      }
      if (typeof portee.id !== "string") return invalide();
      const idNettoye = portee.id.trim();
      if (idNettoye === "") {
        scopes.push({ type: portee.type, id: null });
        continue;
      }
      if (!estIdentifiantUuid(idNettoye)) return invalide();
      scopes.push({ type: portee.type, id: idNettoye });
    }
    saisie.scopes = scopes;
  }
  return { corps: saisie };
}

/**
 * Extrait le filtre de portée (`?scope_type=&scope_id=`) d'une requête BFF
 * `GET /api/roles/custom` : seuls les types autorisés et un identifiant UUID
 * sont relayés à l'API, qui filtre les rôles côté serveur (US-03-03).
 */
export function extraireFiltrePortee(
  url: string,
): { query: string } | { reponse: Response } {
  const parametres = new URL(url).searchParams;
  const type = parametres.get("scope_type")?.trim() ?? "";
  const id = parametres.get("scope_id")?.trim() ?? "";
  if (type === "" && id === "") return { query: "" };
  if (type === "") {
    return {
      reponse: reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "Le type de portée est obligatoire pour filtrer par identifiant.",
      ),
    };
  }
  if (!estTypePortee(type)) {
    return {
      reponse: reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "Le type de portée est invalide.",
      ),
    };
  }
  if (id !== "" && !estIdentifiantUuid(id)) {
    return {
      reponse: reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "L'identifiant de portée n'est pas un identifiant valide.",
      ),
    };
  }
  const relaye = new URLSearchParams({ scope_type: type });
  if (id !== "") relaye.set("scope_id", id);
  return { query: `?${relaye.toString()}` };
}
