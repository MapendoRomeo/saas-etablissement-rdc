/**
 * Appels client du catalogue des rôles système et permissions via le BFF
 * Next.js (US-03-01, FR-IAM-004, FR-IAM-012, PRD § 9).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : le relais
 * same-origin `/api/roles` transmet à `GET /api/v1/roles`. Les jetons de
 * session restent dans les cookies `HttpOnly` gérés par le BFF. Les erreurs
 * sont traduites à partir de leur code stable ; le message brut du serveur
 * n'est jamais affiché.
 */

/** Route BFF same-origin du catalogue des rôles système de tenant. */
export const ROUTE_BFF_ROLES = "/api/roles";

/** Rôle système de tenant fourni prêt à l'emploi (lecture seule). */
export type RoleSysteme = {
  code: string;
  name: string;
  description: string;
  secondary_only: boolean;
  permissions: string[];
  /** Le rôle agit sur l'argent : il impose le second facteur. */
  mfa_required?: true;
  /** Pourquoi cette école ne peut pas donner ce rôle ; absent si elle le peut. */
  not_applicable?: string;
  /** Il faut choisir où il vaut (classes affectées). */
  scope_required?: true;
  /** Codes des niveaux d'enseignement auxquels il se limite d'ordinaire. */
  suggested_levels?: string[];
};

type EchecAppel = {
  ok: false;
  code: string;
  details: string[];
  requestId?: string;
};

/** Résultat normalisé de la liste des rôles système (jamais d'exception). */
export type ResultatListeRoles = { ok: true; donnees: RoleSysteme[] } | EchecAppel;

function texteOuIndefini(valeur: unknown): string | undefined {
  return typeof valeur === "string" && valeur.trim() !== ""
    ? valeur
    : undefined;
}

function detailsTexte(valeur: unknown): string[] {
  return Array.isArray(valeur)
    ? valeur.filter((element): element is string => typeof element === "string")
    : [];
}

function normaliserRole(valeur: unknown): RoleSysteme | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const role = valeur as Record<string, unknown>;
  if (
    typeof role.code !== "string" ||
    role.code.trim() === "" ||
    typeof role.name !== "string" ||
    role.name.trim() === "" ||
    typeof role.description !== "string" ||
    role.description.trim() === "" ||
    typeof role.secondary_only !== "boolean" ||
    !Array.isArray(role.permissions) ||
    !role.permissions.every(
      (permission) => typeof permission === "string" && permission.trim() !== "",
    )
  ) {
    return null;
  }
  return {
    code: role.code,
    name: role.name,
    description: role.description,
    secondary_only: role.secondary_only,
    permissions: role.permissions,
    ...(role.mfa_required === true ? { mfa_required: true } : {}),
    ...(texteOuIndefini(role.not_applicable)
      ? { not_applicable: role.not_applicable as string }
      : {}),
    ...(role.scope_required === true ? { scope_required: true } : {}),
    ...(detailsTexte(role.suggested_levels).length > 0
      ? { suggested_levels: detailsTexte(role.suggested_levels) }
      : {}),
  };
}

function normaliserListeRoles(corps: unknown): RoleSysteme[] | null {
  if (typeof corps !== "object" || corps === null) return null;
  const donnees = corps as Record<string, unknown>;
  if (!Array.isArray(donnees.roles)) return null;
  const resultat: RoleSysteme[] = [];
  for (const element of donnees.roles) {
    const role = normaliserRole(element);
    if (!role) return null;
    resultat.push(role);
  }
  return resultat;
}

function resultatEchec(reponse: Response, corps: unknown): EchecAppel {
  const erreur =
    typeof corps === "object" && corps !== null
      ? (corps as Record<string, unknown>)
      : {};
  const code =
    texteOuIndefini(erreur.code) ??
    (reponse.status >= 500 ? "INTERNAL_ERROR" : "UNKNOWN_ERROR");

  return {
    ok: false,
    code,
    details: detailsTexte(erreur.details),
    requestId: texteOuIndefini(erreur.request_id),
  };
}

async function lireCorpsJson(reponse: Response): Promise<unknown> {
  try {
    return await reponse.json();
  } catch {
    return null;
  }
}

/** Charge les rôles système de tenant et leurs permissions. */
export async function listerRolesSysteme(): Promise<ResultatListeRoles> {
  let reponse: Response;
  try {
    reponse = await fetch(ROUTE_BFF_ROLES, {
      method: "GET",
      headers: { Accept: "application/json" },
      cache: "no-store",
      credentials: "same-origin",
    });
  } catch {
    return { ok: false, code: "NETWORK_ERROR", details: [] };
  }

  const corps = await lireCorpsJson(reponse);

  if (reponse.ok) {
    const roles = normaliserListeRoles(corps);
    if (roles) {
      return { ok: true, donnees: roles };
    }
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }

  return resultatEchec(reponse, corps);
}

/* -------------------------------------------------------------------------- */
/* Rôles personnalisés et catalogue des permissions (US-03-02, US-03-03,      */
/* FR-IAM-005, FR-IAM-008, FR-IAM-014)                                        */
/* -------------------------------------------------------------------------- */

import {
  normaliserPortees,
  type PorteeRole,
  type TypePortee,
} from "@/lib/roles/portee";

/** Route BFF same-origin du catalogue des permissions de tenant. */
export const ROUTE_BFF_PERMISSIONS = "/api/permissions";
/** Route BFF same-origin des rôles personnalisés de l'établissement. */
export const ROUTE_BFF_ROLES_PERSONNALISES = "/api/roles/custom";

/** Permission de tenant proposée dans la matrice de composition d'un rôle. */
export type PermissionTenant = {
  code: string;
  domain: string;
  description: string;
  /** Cette permission suffit à imposer le second facteur à un rôle. */
  mfa_required?: true;
};

/**
 * Rôle personnalisé de l'établissement. `scope` vaut `"tenant"` (portée
 * « Établissement », `scopes` vide) ou `"restricted"` (`scopes` liste les
 * cibles école, campus, niveau, grade, section ou classe).
 */
export type RolePersonnalise = {
  id: string;
  code: string;
  name: string;
  description: string;
  active: boolean;
  scope: "tenant" | "restricted";
  scopes: PorteeRole[];
  permissions: string[];
  /** Le rôle agit sur l'argent : il impose le second facteur. */
  mfa_required?: true;
  used: boolean;
  used_count: number;
  created_at: string;
  updated_at: string;
  /** À renvoyer pour modifier le rôle : deux personnes ne s'écrasent pas. */
  version?: number;
};

/** Saisie transmise à la création (avec `code`) ou à la modification. */
export type SaisieRolePersonnalise = {
  code?: string;
  name: string;
  description: string;
  permissions: string[];
  scopes: PorteeRole[];
  /** Version du rôle lue, en modification. */
  version?: number;
};

/** Filtre serveur de la liste des rôles par cible de portée. */
export type FiltrePortee = {
  type: TypePortee;
  id?: string;
};

export type ResultatPermissions =
  | { ok: true; donnees: PermissionTenant[]; attribuables: string[] }
  | EchecAppel;
export type ResultatListeRolesPersonnalises =
  | { ok: true; donnees: RolePersonnalise[] }
  | EchecAppel;
export type ResultatRolePersonnalise =
  | { ok: true; donnees: RolePersonnalise }
  | EchecAppel;
export type ResultatSuppressionRole = { ok: true } | EchecAppel;

function normaliserPermission(valeur: unknown): PermissionTenant | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const permission = valeur as Record<string, unknown>;
  if (
    typeof permission.code !== "string" ||
    permission.code.trim() === "" ||
    typeof permission.domain !== "string" ||
    permission.domain.trim() === "" ||
    typeof permission.description !== "string" ||
    permission.description.trim() === ""
  ) {
    return null;
  }
  return {
    code: permission.code,
    domain: permission.domain,
    description: permission.description,
    ...(permission.mfa_required === true ? { mfa_required: true } : {}),
  };
}

function normaliserRolePersonnalise(valeur: unknown): RolePersonnalise | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const role = valeur as Record<string, unknown>;
  if (
    typeof role.id !== "string" ||
    role.id.trim() === "" ||
    typeof role.code !== "string" ||
    role.code.trim() === "" ||
    typeof role.name !== "string" ||
    role.name.trim() === "" ||
    typeof role.description !== "string" ||
    typeof role.active !== "boolean" ||
    typeof role.used !== "boolean" ||
    typeof role.used_count !== "number" ||
    !Number.isFinite(role.used_count) ||
    role.used_count < 0 ||
    (role.scope !== "tenant" && role.scope !== "restricted") ||
    !Array.isArray(role.permissions) ||
    !role.permissions.every(
      (permission) => typeof permission === "string" && permission.trim() !== "",
    )
  ) {
    return null;
  }
  const scopes = normaliserPortees(role.scopes);
  if (!scopes) return null;
  if ((role.scope === "tenant") !== (scopes.length === 0)) return null;
  return {
    id: role.id,
    code: role.code,
    name: role.name,
    description: role.description,
    active: role.active,
    scope: role.scope,
    scopes,
    permissions: role.permissions,
    ...(role.mfa_required === true ? { mfa_required: true } : {}),
    used: role.used,
    used_count: role.used_count,
    created_at: typeof role.created_at === "string" ? role.created_at : "",
    updated_at: typeof role.updated_at === "string" ? role.updated_at : "",
    ...(Number.isInteger(role.version)
      ? { version: role.version as number }
      : {}),
  };
}

type ReponseRequete =
  | { ok: true; statut: number; corps: unknown }
  | { ok: false; echec: EchecAppel };

async function requeteJson(
  url: string,
  method: string,
  corps?: unknown,
): Promise<ReponseRequete> {
  let reponse: Response;
  try {
    const init: RequestInit = {
      method,
      headers:
        corps === undefined
          ? { Accept: "application/json" }
          : { Accept: "application/json", "Content-Type": "application/json" },
      cache: "no-store",
      credentials: "same-origin",
    };
    if (corps !== undefined) {
      init.body = JSON.stringify(corps);
    }
    reponse = await fetch(url, init);
  } catch {
    return { ok: false, echec: { ok: false, code: "NETWORK_ERROR", details: [] } };
  }
  if (reponse.status === 204) {
    return { ok: true, statut: 204, corps: null };
  }
  const corpsLu = await lireCorpsJson(reponse);
  if (reponse.ok) {
    return { ok: true, statut: reponse.status, corps: corpsLu };
  }
  return { ok: false, echec: resultatEchec(reponse, corpsLu) };
}

function lireEnveloppeRole(
  corps: unknown,
): { role: unknown } | null {
  if (typeof corps !== "object" || corps === null) return null;
  const donnees = corps as Record<string, unknown>;
  if (!("role" in donnees)) return null;
  return { role: donnees.role };
}

/**
 * Charge le catalogue des permissions de tenant (hors `saas.*`) et les codes
 * que l'acteur détient et peut attribuer à un rôle (`attribuables`, US-03-04).
 */
export async function listerPermissionsTenant(): Promise<ResultatPermissions> {
  const resultat = await requeteJson(ROUTE_BFF_PERMISSIONS, "GET");
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = resultat.corps as Record<string, unknown>;
  if (!Array.isArray(enveloppe.permissions) || !Array.isArray(enveloppe.attributable)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const permissions: PermissionTenant[] = [];
  const codesCatalogue = new Set<string>();
  for (const element of enveloppe.permissions) {
    const permission = normaliserPermission(element);
    if (!permission) {
      return { ok: false, code: "INTERNAL_ERROR", details: [] };
    }
    permissions.push(permission);
    codesCatalogue.add(permission.code);
  }
  const attribuables: string[] = [];
  const vus = new Set<string>();
  for (const element of enveloppe.attributable) {
    if (
      typeof element !== "string" ||
      element.trim() === "" ||
      !codesCatalogue.has(element) ||
      vus.has(element)
    ) {
      return { ok: false, code: "INTERNAL_ERROR", details: [] };
    }
    vus.add(element);
    attribuables.push(element);
  }
  return { ok: true, donnees: permissions, attribuables };
}

/**
 * Charge les rôles personnalisés de l'établissement courant. Le filtre
 * facultatif `{ type, id? }` est appliqué côté serveur : seuls les rôles dont
 * la portée couvre la cible sont retournés (US-03-03).
 */
export async function listerRolesPersonnalises(
  filtre?: FiltrePortee,
): Promise<ResultatListeRolesPersonnalises> {
  let url = ROUTE_BFF_ROLES_PERSONNALISES;
  if (filtre) {
    const parametres = new URLSearchParams({ scope_type: filtre.type });
    if (filtre.id) {
      parametres.set("scope_id", filtre.id);
    }
    url = `${url}?${parametres.toString()}`;
  }
  const resultat = await requeteJson(url, "GET");
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const brut = (resultat.corps as Record<string, unknown>).roles;
  if (!Array.isArray(brut)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const roles: RolePersonnalise[] = [];
  for (const element of brut) {
    const role = normaliserRolePersonnalise(element);
    if (!role) {
      return { ok: false, code: "INTERNAL_ERROR", details: [] };
    }
    roles.push(role);
  }
  return { ok: true, donnees: roles };
}

function lireRoleUnique(corps: unknown): ResultatRolePersonnalise {
  const enveloppe = lireEnveloppeRole(corps);
  if (!enveloppe) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const role = normaliserRolePersonnalise(enveloppe.role);
  if (!role) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return { ok: true, donnees: role };
}

/** Charge un rôle personnalisé par son identifiant. */
export async function lireRolePersonnalise(
  id: string,
): Promise<ResultatRolePersonnalise> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_ROLES_PERSONNALISES}/${encodeURIComponent(id)}`,
    "GET",
  );
  if (!resultat.ok) return resultat.echec;
  return lireRoleUnique(resultat.corps);
}

/** Crée un rôle personnalisé (permissions de tenant uniquement). */
export async function creerRolePersonnalise(
  saisie: SaisieRolePersonnalise,
): Promise<ResultatRolePersonnalise> {
  const corps: Record<string, unknown> = {
    name: saisie.name,
    description: saisie.description,
    permissions: saisie.permissions,
    scopes: saisie.scopes,
  };
  if (saisie.code !== undefined) {
    corps.code = saisie.code;
  }
  const resultat = await requeteJson(
    ROUTE_BFF_ROLES_PERSONNALISES,
    "POST",
    corps,
  );
  if (!resultat.ok) return resultat.echec;
  return lireRoleUnique(resultat.corps);
}

/** Modifie un rôle personnalisé (le code n'est pas modifiable). */
export async function modifierRolePersonnalise(
  id: string,
  saisie: SaisieRolePersonnalise,
): Promise<ResultatRolePersonnalise> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_ROLES_PERSONNALISES}/${encodeURIComponent(id)}`,
    "PUT",
    {
      name: saisie.name,
      description: saisie.description,
      permissions: saisie.permissions,
      scopes: saisie.scopes,
      version: saisie.version,
    },
  );
  if (!resultat.ok) return resultat.echec;
  return lireRoleUnique(resultat.corps);
}

/** Active ou désactive un rôle personnalisé (idempotent). */
export async function basculerActivationRolePersonnalise(
  id: string,
  actif: boolean,
): Promise<ResultatRolePersonnalise> {
  const action = actif ? "activate" : "deactivate";
  const resultat = await requeteJson(
    `${ROUTE_BFF_ROLES_PERSONNALISES}/${encodeURIComponent(id)}/${action}`,
    "POST",
  );
  if (!resultat.ok) return resultat.echec;
  return lireRoleUnique(resultat.corps);
}

/**
 * Supprime un rôle personnalisé. Pour un rôle utilisé, le code du rôle est
 * transmis en confirmation explicite (`?confirmer=<code>`) ; sans
 * confirmation l'API répond `409 ROLE_IN_USE`.
 */
export async function supprimerRolePersonnalise(
  id: string,
  confirmer?: string,
): Promise<ResultatSuppressionRole> {
  const suffixe =
    confirmer && confirmer.trim() !== ""
      ? `?confirmer=${encodeURIComponent(confirmer.trim())}`
      : "";
  const resultat = await requeteJson(
    `${ROUTE_BFF_ROLES_PERSONNALISES}/${encodeURIComponent(id)}${suffixe}`,
    "DELETE",
  );
  if (!resultat.ok) return resultat.echec;
  if (resultat.statut !== 204) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return { ok: true };
}
