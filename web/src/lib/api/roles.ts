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
