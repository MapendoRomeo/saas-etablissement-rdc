/**
 * BFF — assainissement des réponses du cycle de vie des utilisateurs
 * (US-03-05, FR-IAM-001, FR-IAM-011, FR-IAM-015, UX-IAM-01/02/03).
 *
 * Le navigateur ne reçoit que les champs nécessaires aux écrans
 * `/administration/utilisateurs` : identité, appartenance, statut
 * (`invited`, `active`, `suspended`, `archived`), indicateur propriétaire,
 * horodatages, invitations en attente sans jeton, sessions d'un membre sans
 * jeton ni hachage, compteur de sessions révoquées et confirmation
 * d'invitation. Le jeton d'invitation brut renvoyé par l'API n'est JAMAIS
 * relayé au navigateur : le lien d'activation n'est remis que par e-mail.
 *
 * Une réponse `401` de l'API devient `401 SESSION_INVALID` avec purge des
 * cookies `HttpOnly`, sauf `STEP_UP_REQUIRED` (identité à confirmer), relayé tel
 * quel ; une panne amont devient `503` générique ; une réponse
 * inattendue ou illisible devient `502` générique ; les erreurs métier
 * (`403 FORBIDDEN`, `404 USER_NOT_FOUND`, `409 LAST_ACTIVE_ADMIN`,
 * `409 USER_STATE_INVALID`, `422 VALIDATION_ERROR`) sont relayées telles
 * quelles.
 *
 * US-03-06 (FR-IAM-003, FR-IAM-007, FR-IAM-009, UX-IAM-06) : les rôles d'un
 * membre (`GET/POST /api/users/{id}/roles`, `DELETE
 * /api/users/{id}/roles/{assignmentId}`) sont assainis de la même façon :
 * rôle, portée (`scopes`), permissions de tenant (jamais `saas.*`), auteur et
 * date d'attribution. La saisie d'attribution est limitée à `role_code` OU
 * `custom_role_id` (UUID), plus `scopes` facultatif ; les refus métier
 * (`403 PRIVILEGE_ESCALATION`, `409 ROLE_INACTIVE`,
 * `409 ROLE_ALREADY_ASSIGNED`, `409 USER_STATE_INVALID`, `404 ROLE_NOT_FOUND`,
 * `404 ASSIGNMENT_NOT_FOUND`, `422 ROLE_NOT_APPLICABLE`, `422 SCOPE_REQUIRED`,
 * `409 VERSION_CONFLICT`, `422 VALIDATION_ERROR`) sont relayés tels quels.
 */

import {
  ROLES_SAAS_RESERVES,
  entetesConfirmation,
  exigeConfirmation,
} from "@/lib/auth/bff-roles-personnalises";
import { appelerApi } from "@/lib/auth/appel-api";
import {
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

export const MESSAGE_UTILISATEURS_INDISPONIBLE =
  "La gestion des utilisateurs est momentanément indisponible.";
export const MESSAGE_INVITATION_INDISPONIBLE =
  "Le service des invitations est momentanément indisponible.";
export const MESSAGE_UTILISATEUR_INTROUVABLE =
  "Cet utilisateur est introuvable dans cet établissement.";
export const MESSAGE_ROLES_MEMBRE_INDISPONIBLE =
  "La gestion des rôles du membre est momentanément indisponible.";
export const MESSAGE_INVITATION_INTROUVABLE =
  "Cette invitation a déjà été acceptée, annulée ou remplacée.";
export const MESSAGE_ATTRIBUTION_ROLE_INTROUVABLE =
  "L'attribution de rôle demandée est introuvable.";

const STATUTS_UTILISATEUR = new Set([
  "invited",
  "active",
  "suspended",
  "archived",
]);

const FORMAT_UUID =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Un identifiant d'utilisateur est un UUID ; tout autre chemin est refusé. */
export function estIdentifiantUtilisateurValide(valeur: string): boolean {
  return FORMAT_UUID.test(valeur);
}

/** Réponse `404 USER_NOT_FOUND` générique (identifiant invalide ou inconnu). */
export function reponseUtilisateurIntrouvable(): Response {
  return reponseErreurBff(404, "USER_NOT_FOUND", MESSAGE_UTILISATEUR_INTROUVABLE);
}

/** Réponse `404 INVITATION_NOT_FOUND` générique. */
export function reponseInvitationIntrouvable(): Response {
  return reponseErreurBff(
    404,
    "INVITATION_NOT_FOUND",
    MESSAGE_INVITATION_INTROUVABLE,
  );
}

/**
 * Réponse `404 ASSIGNMENT_NOT_FOUND` générique (identifiant d'attribution
 * invalide ou inconnu).
 */
export function reponseAttributionRoleIntrouvable(): Response {
  return reponseErreurBff(
    404,
    "ASSIGNMENT_NOT_FOUND",
    MESSAGE_ATTRIBUTION_ROLE_INTROUVABLE,
  );
}

/** Rôle porté par un membre, tel que la liste le montre. */
export type RoleMembreBff = {
  kind: "system" | "custom";
  code: string;
  name: string;
  active: boolean;
  /** Le rôle ne vaut que pour une partie de l'école. */
  restricted: boolean;
};

/** Rôle promis par une invitation, et où il vaudra. */
export type RolePromisBff = {
  role_code: string;
  role_name?: string;
  scopes: PorteeRole[];
};

export type StatutUtilisateurBff =
  | "invited"
  | "active"
  | "suspended"
  | "archived";

export type UtilisateurBff = {
  id: string;
  membership_id: string;
  email: string;
  /** Nom de la personne rattachée au compte. */
  display_name: string | null;
  status: StatutUtilisateurBff;
  is_owner: boolean;
  last_login_at: string | null;
  joined_at: string | null;
  invited_by: string | null;
  /** Invitations en attente envoyées par ce membre ; absent s'il n'y en a pas. */
  pending_invitations_sent?: number;
  /** Rôles attribués, dans la liste des membres. */
  roles?: RoleMembreBff[];
  /** Fiche d'employé de la personne, sur la fiche du membre. */
  employee?: { id: string; status: string };
  created_at: string;
  updated_at: string;
};

export type InvitationEnAttenteBff = {
  id: string;
  email: string;
  person_name?: string;
  role_code: string;
  role_name?: string;
  roles?: RolePromisBff[];
  expired?: boolean;
  /** Absent : elle ne s'annule ni ne se renvoie d'ici. */
  manageable?: true;
  expires_at: string;
  created_at: string;
};

export type SessionMembreBff = {
  id: string;
  current: boolean;
  device: string;
  agent: string | null;
  ip_address: string | null;
  created_at: string;
  last_activity_at: string;
  expires_at: string;
};

export type InvitationCreeeBff = {
  id: string;
  email: string;
  person_name?: string;
  role_code: string;
  roles?: RolePromisBff[];
  expires_at: string;
  status: "pending";
};

export type RoleAttributionBff = {
  id: string;
  kind: "system" | "custom";
  role_code: string;
  role_name: string;
  custom_role_id: string | null;
  secondary_only: boolean;
  active: boolean;
  scope: "tenant" | "restricted";
  scopes: PorteeRole[];
  permissions: string[];
  assigned_by: string;
  /** Nom ou adresse de qui l'a attribué ; absent si cette personne n'est plus là. */
  assigned_by_name?: string;
  assigned_at: string;
  version?: number;
};

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function estOptionTexte(valeur: unknown): valeur is string | null {
  return valeur === null || estTexteNonVide(valeur);
}

function estStatutUtilisateur(valeur: unknown): valeur is StatutUtilisateurBff {
  return typeof valeur === "string" && STATUTS_UTILISATEUR.has(valeur);
}

function assainirRolesMembre(valeur: unknown): RoleMembreBff[] | null {
  if (!Array.isArray(valeur)) return null;
  const roles: RoleMembreBff[] = [];
  for (const element of valeur) {
    const role = (element ?? {}) as Record<string, unknown>;
    if (
      (role.kind !== "system" && role.kind !== "custom") ||
      !estTexteNonVide(role.code) ||
      ROLES_SAAS_RESERVES.has(role.code) ||
      !estTexteNonVide(role.name)
    ) {
      return null;
    }
    roles.push({
      kind: role.kind,
      code: role.code,
      name: role.name,
      active: role.active !== false,
      restricted: role.restricted === true,
    });
  }
  return roles;
}

function assainirRolesPromis(valeur: unknown): RolePromisBff[] | null {
  if (!Array.isArray(valeur)) return null;
  const roles: RolePromisBff[] = [];
  for (const element of valeur) {
    const role = (element ?? {}) as Record<string, unknown>;
    const scopes = normaliserPortees(role.scopes ?? []);
    if (!estTexteNonVide(role.role_code) || !scopes) return null;
    roles.push({
      role_code: role.role_code,
      ...(estTexteNonVide(role.role_name) ? { role_name: role.role_name } : {}),
      scopes,
    });
  }
  return roles;
}

function assainirEmploye(valeur: unknown): { id: string; status: string } | null {
  const employe = (valeur ?? {}) as Record<string, unknown>;
  return estTexteNonVide(employe.id) && estTexteNonVide(employe.status)
    ? { id: employe.id, status: employe.status }
    : null;
}

export function assainirUtilisateur(valeur: unknown): UtilisateurBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    !estTexteNonVide(objet.membership_id) ||
    !estTexteNonVide(objet.email) ||
    !estStatutUtilisateur(objet.status) ||
    typeof objet.is_owner !== "boolean" ||
    !estOptionTexte(objet.last_login_at) ||
    !estOptionTexte(objet.joined_at) ||
    !estOptionTexte(objet.invited_by) ||
    !estTexteNonVide(objet.created_at) ||
    !estTexteNonVide(objet.updated_at)
  ) {
    return null;
  }
  const roles = assainirRolesMembre(objet.roles);
  const employe = assainirEmploye(objet.employee);
  return {
    id: objet.id,
    membership_id: objet.membership_id,
    email: objet.email,
    display_name: estTexteNonVide(objet.display_name)
      ? objet.display_name
      : null,
    status: objet.status,
    is_owner: objet.is_owner,
    last_login_at: objet.last_login_at,
    joined_at: objet.joined_at,
    invited_by: objet.invited_by,
    ...(estEntierPositifOuNul(objet.pending_invitations_sent) &&
    objet.pending_invitations_sent > 0
      ? { pending_invitations_sent: objet.pending_invitations_sent }
      : {}),
    ...(roles ? { roles } : {}),
    ...(employe ? { employee: employe } : {}),
    created_at: objet.created_at,
    updated_at: objet.updated_at,
  };
}

function assainirInvitationEnAttente(
  valeur: unknown,
): InvitationEnAttenteBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    !estTexteNonVide(objet.email) ||
    !estTexteNonVide(objet.role_code) ||
    !estTexteNonVide(objet.expires_at) ||
    !estTexteNonVide(objet.created_at)
  ) {
    return null;
  }
  const roles = assainirRolesPromis(objet.roles);
  return {
    id: objet.id,
    email: objet.email,
    ...(estTexteNonVide(objet.person_name)
      ? { person_name: objet.person_name }
      : {}),
    role_code: objet.role_code,
    ...(estTexteNonVide(objet.role_name) ? { role_name: objet.role_name } : {}),
    ...(roles ? { roles } : {}),
    ...(typeof objet.expired === "boolean" ? { expired: objet.expired } : {}),
    ...(objet.manageable === true ? { manageable: true } : {}),
    expires_at: objet.expires_at,
    created_at: objet.created_at,
  };
}

function assainirSessionMembre(valeur: unknown): SessionMembreBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    typeof objet.current !== "boolean" ||
    !estTexteNonVide(objet.device) ||
    !(objet.agent === null || typeof objet.agent === "string") ||
    !(objet.ip_address === null || typeof objet.ip_address === "string") ||
    !estTexteNonVide(objet.created_at) ||
    !estTexteNonVide(objet.last_activity_at) ||
    !estTexteNonVide(objet.expires_at)
  ) {
    return null;
  }
  return {
    id: objet.id,
    current: objet.current,
    device: objet.device,
    agent: objet.agent,
    ip_address: objet.ip_address,
    created_at: objet.created_at,
    last_activity_at: objet.last_activity_at,
    expires_at: objet.expires_at,
  };
}

function assainirInvitationCreee(valeur: unknown): InvitationCreeeBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    !estTexteNonVide(objet.email) ||
    !estTexteNonVide(objet.role_code) ||
    !estTexteNonVide(objet.expires_at) ||
    objet.status !== "pending"
  ) {
    return null;
  }
  const roles = assainirRolesPromis(objet.roles);
  return {
    id: objet.id,
    email: objet.email,
    ...(estTexteNonVide(objet.person_name)
      ? { person_name: objet.person_name }
      : {}),
    role_code: objet.role_code,
    ...(roles ? { roles } : {}),
    expires_at: objet.expires_at,
    status: "pending",
  };
}

function assainirPermissionsAttribution(valeur: unknown): string[] | null {
  if (!Array.isArray(valeur)) return null;
  const permissions: string[] = [];
  for (const element of valeur) {
    if (!estTexteNonVide(element)) return null;
    if (element.startsWith("saas.")) return null;
    permissions.push(element);
  }
  return permissions;
}

/**
 * Assainit une attribution de rôle ; `null` si la forme, la portée ou les
 * permissions diffèrent (rôle SaaS réservé ou permission `saas.*` rejetés
 * par défense en profondeur).
 */
export function assainirRoleAttribution(
  valeur: unknown,
): RoleAttributionBff | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const objet = valeur as Record<string, unknown>;
  if (
    !estTexteNonVide(objet.id) ||
    (objet.kind !== "system" && objet.kind !== "custom") ||
    !estTexteNonVide(objet.role_code) ||
    ROLES_SAAS_RESERVES.has(objet.role_code) ||
    !estTexteNonVide(objet.role_name) ||
    !estOptionTexte(objet.custom_role_id) ||
    typeof objet.secondary_only !== "boolean" ||
    typeof objet.active !== "boolean" ||
    !estTexteNonVide(objet.assigned_by) ||
    !estTexteNonVide(objet.assigned_at)
  ) {
    return null;
  }
  if (objet.scope !== "tenant" && objet.scope !== "restricted") return null;
  if (objet.kind === "system" && objet.custom_role_id !== null) return null;
  if (objet.kind === "custom" && !estTexteNonVide(objet.custom_role_id)) {
    return null;
  }
  const scopes = normaliserPortees(objet.scopes);
  if (!scopes) return null;
  if ((objet.scope === "tenant") !== (scopes.length === 0)) return null;
  const permissions = assainirPermissionsAttribution(objet.permissions);
  if (!permissions) return null;
  return {
    id: objet.id,
    kind: objet.kind,
    role_code: objet.role_code,
    role_name: objet.role_name,
    custom_role_id: objet.custom_role_id,
    secondary_only: objet.secondary_only,
    active: objet.active,
    scope: objet.scope,
    scopes,
    permissions,
    assigned_by: objet.assigned_by,
    ...(estTexteNonVide(objet.assigned_by_name)
      ? { assigned_by_name: objet.assigned_by_name }
      : {}),
    assigned_at: objet.assigned_at,
    ...(estEntierPositifOuNul(objet.version) ? { version: objet.version } : {}),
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

function estEntierPositifOuNul(valeur: unknown): valeur is number {
  return typeof valeur === "number" && Number.isInteger(valeur) && valeur >= 0;
}

export function traiterErreurAmont(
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
 * Relais serveur vers l'API : lit le cookie `HttpOnly` `saas_access`, appelle
 * `cheminApi` avec `Authorization: Bearer`, puis confie la réponse au
 * traiteur fourni. Sans cookie, `401 SESSION_INVALID` sans appel API ; API
 * injoignable ou illisible → `503`/`502` génériques.
 */
export async function relayerVersApiUtilisateurs(
  request: Request,
  cheminApi: string,
  init: { method: string; body?: string },
  traiter: (texteApi: string, statusApi: number) => Response,
  messageIndisponible: string = MESSAGE_UTILISATEURS_INDISPONIBLE,
): Promise<Response> {
  return avecSession(request, messageIndisponible, async (accessToken) => {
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
      return reponseErreurBff(503, "SERVICE_UNAVAILABLE", messageIndisponible);
    }
    let texte: string;
    try {
      texte = await reponseApi.text();
    } catch {
      return reponseErreurBff(502, "INTERNAL_ERROR", messageIndisponible);
    }
    return exigeConfirmation(texte, reponseApi.status)
      ? relayerErreurApi(reponseApi.status, texte)
      : traiter(texte, reponseApi.status);
  });
}

/** Seuls paramètres d'une liste que le relais transmet à l'API. */
const PARAMETRES_LISTE = ["q", "status", "role", "sort", "page", "page_size"];
const TAILLE_PARAMETRE_MAX = 200;

/** Chemin API d'une liste, avec les paramètres connus de l'adresse reçue. */
export function cheminListe(cheminApi: string, request: Request): string {
  const recus = new URL(request.url).searchParams;
  const transmis = new URLSearchParams();
  for (const cle of PARAMETRES_LISTE) {
    const valeur = recus.get(cle)?.trim();
    if (valeur && valeur.length <= TAILLE_PARAMETRE_MAX) {
      transmis.set(cle, valeur);
    }
  }
  const recherche = transmis.toString();
  return recherche ? `${cheminApi}?${recherche}` : cheminApi;
}

/**
 * Relaie une page `{ items, page, page_size, total }` dont chaque élément est
 * assaini ; un seul élément illisible rend la page inexploitable.
 */
export function traiterReponsePage<T>(
  texteApi: string,
  statusApi: number,
  assainir: (valeur: unknown) => T | null,
  messageIndisponible: string,
): Response {
  if (statusApi !== 200) {
    return traiterErreurAmont(texteApi, statusApi, messageIndisponible);
  }
  const donnees = lireObjetJson(texteApi);
  if (
    !donnees ||
    !Array.isArray(donnees.items) ||
    !estEntierPositifOuNul(donnees.page) ||
    !estEntierPositifOuNul(donnees.page_size) ||
    !estEntierPositifOuNul(donnees.total)
  ) {
    return reponseIndisponible();
  }
  const items: T[] = [];
  for (const element of donnees.items) {
    const assaini = assainir(element);
    if (!assaini) return reponseIndisponible();
    items.push(assaini);
  }
  const { page, page_size, total } = donnees;
  return reponseJson(200, { items, page, page_size, total });
}

/** Traite `GET /api/v1/users` : une page de membres assainis. */
export function traiterReponseListeUtilisateurs(
  texteApi: string,
  statusApi: number,
): Response {
  return traiterReponsePage(
    texteApi,
    statusApi,
    assainirUtilisateur,
    MESSAGE_UTILISATEURS_INDISPONIBLE,
  );
}

/** Traite `GET /api/v1/invitations` : une page d'invitations, sans jeton. */
export function traiterReponseListeInvitations(
  texteApi: string,
  statusApi: number,
): Response {
  return traiterReponsePage(
    texteApi,
    statusApi,
    assainirInvitationEnAttente,
    MESSAGE_INVITATION_INDISPONIBLE,
  );
}

/** Traite `GET /api/v1/users/{id}` : ne relaie que `{ user }` assaini. */
export function traiterReponseUtilisateur(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_UTILISATEURS_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees) return reponseIndisponible();
  const user = assainirUtilisateur(donnees.user);
  if (!user) return reponseIndisponible();
  return reponseJson(200, { user });
}

/**
 * Traite `POST /api/v1/users/{id}/deactivate` et `/archive` : ne relaie que
 * `{ user, sessions_revoked }` assainis.
 */
export function traiterReponseTransitionUtilisateur(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_UTILISATEURS_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees || !estEntierPositifOuNul(donnees.sessions_revoked)) {
    return reponseIndisponible();
  }
  const user = assainirUtilisateur(donnees.user);
  if (!user) return reponseIndisponible();
  return reponseJson(200, {
    user,
    sessions_revoked: donnees.sessions_revoked,
  });
}

/**
 * Traite `POST /api/v1/users/{id}/reactivate` : `{ user, roles_removed }`, les noms
 * des rôles qui n'ont pas été rendus.
 */
export function traiterReponseReactivation(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_UTILISATEURS_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  const user = assainirUtilisateur(donnees?.user);
  const retires = donnees?.roles_removed;
  if (!user || !Array.isArray(retires) || !retires.every(estTexteNonVide)) {
    return reponseIndisponible();
  }
  return reponseJson(200, { user, roles_removed: retires });
}

/** Traite une réponse `204` : aucune donnée, seulement le succès. */
export function traiterReponseVide(
  texteApi: string,
  statusApi: number,
): Response {
  return statusApi === 204
    ? new Response(null, {
        status: 204,
        headers: { "Cache-Control": "no-store" },
      })
    : traiterErreurAmont(
        texteApi,
        statusApi,
        MESSAGE_UTILISATEURS_INDISPONIBLE,
      );
}

/** Traite `GET /api/v1/users/{id}/sessions` : ne relaie que `{ sessions }`. */
export function traiterReponseSessionsMembre(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_UTILISATEURS_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees || !Array.isArray(donnees.sessions)) {
    return reponseIndisponible();
  }
  const sessions: SessionMembreBff[] = [];
  for (const element of donnees.sessions) {
    const session = assainirSessionMembre(element);
    if (!session) return reponseIndisponible();
    sessions.push(session);
  }
  return reponseJson(200, { sessions });
}

/**
 * Traite `POST /api/v1/users/{id}/sessions/revoke` : ne relaie que le
 * compteur `{ sessions_revoked }`.
 */
export function traiterReponseRevocationSessionsMembre(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_UTILISATEURS_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees || !estEntierPositifOuNul(donnees.sessions_revoked)) {
    return reponseIndisponible();
  }
  return reponseJson(200, { sessions_revoked: donnees.sessions_revoked });
}

/**
 * Traite `POST /api/v1/users/{id}/password-reset` : seulement si le message est
 * parti, jamais le lien.
 */
export function traiterReponseEnvoiLien(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi !== 201) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_UTILISATEURS_INDISPONIBLE,
    );
  }
  const envoye = lireObjetJson(texteApi)?.email_sent;
  return typeof envoye === "boolean"
    ? reponseJson(201, { email_sent: envoye })
    : reponseIndisponible();
}

/**
 * Traite `GET /api/v1/users/{id}/roles` : ne relaie que
 * `{ user_id, membership_id, is_owner, roles }` assainis.
 */
export function traiterReponseRolesMembre(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_ROLES_MEMBRE_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (
    !donnees ||
    !estTexteNonVide(donnees.user_id) ||
    !estTexteNonVide(donnees.membership_id) ||
    typeof donnees.is_owner !== "boolean" ||
    !Array.isArray(donnees.roles)
  ) {
    return reponseIndisponible();
  }
  const roles: RoleAttributionBff[] = [];
  for (const element of donnees.roles) {
    const role = assainirRoleAttribution(element);
    if (!role) return reponseIndisponible();
    roles.push(role);
  }
  return reponseJson(200, {
    user_id: donnees.user_id,
    membership_id: donnees.membership_id,
    is_owner: donnees.is_owner,
    roles,
  });
}

/**
 * Traite `POST /api/v1/users/{id}/roles` (`201`) et `PUT …/roles/{assignmentId}`
 * (`200`) : ne relaie que `{ assignment }` assaini (rôle, portée retenue,
 * permissions, auteur, date).
 */
export function traiterReponseAttributionRole(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 201 && statusApi !== 200) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_ROLES_MEMBRE_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees) return reponseIndisponible();
  const assignment = assainirRoleAttribution(donnees.assignment);
  if (!assignment) return reponseIndisponible();
  return reponseJson(statusApi, { assignment });
}

/**
 * Traite `DELETE /api/v1/users/{id}/roles/{assignmentId}` (`204`) : aucune
 * donnée n'est relayée, seul le statut de succès est renvoyé.
 */
export function traiterReponseRetraitRole(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi === 204) {
    return new Response(null, {
      status: 204,
      headers: { "Cache-Control": "no-store" },
    });
  }
  return traiterErreurAmont(
    texteApi,
    statusApi,
    MESSAGE_ROLES_MEMBRE_INDISPONIBLE,
  );
}

/**
 * Traite `POST /api/v1/invitations` (`201`) : ne relaie que l'invitation
 * assainie et `invitation_email_sent`. Le jeton brut `invitation_token` est
 * volontairement écarté — le lien d'activation n'est remis que par e-mail.
 */
export function traiterReponseInvitationCreee(
  texteApi: string,
  statusApi: number,
): Response {
  if (statusApi === 401) return reponseSessionInvalideAvecPurge();
  if (statusApi !== 201) {
    return traiterErreurAmont(
      texteApi,
      statusApi,
      MESSAGE_INVITATION_INDISPONIBLE,
    );
  }
  const donnees = lireObjetJson(texteApi);
  if (!donnees || typeof donnees.invitation_email_sent !== "boolean") {
    return reponseIndisponible();
  }
  const invitation = assainirInvitationCreee(donnees.invitation);
  if (!invitation) return reponseIndisponible();
  return reponseJson(201, {
    invitation,
    invitation_email_sent: donnees.invitation_email_sent,
  });
}

function requeteInvalide(): { reponse: Response } {
  return {
    reponse: reponseErreurBff(
      400,
      "VALIDATION_ERROR",
      "La requête est invalide.",
    ),
  };
}

/** Objet JSON d'une saisie courte, ou la réponse qui la refuse. */
function lireSaisie(
  texteBrut: string,
): { source: Record<string, unknown> } | { reponse: Response } {
  const source = texteBrut.length > 16_384 ? null : lireObjetJson(texteBrut);
  return source ? { source } : requeteInvalide();
}

/**
 * Nouvelle portée d'un rôle attribué : `scopes` et la `version` lue. Toute autre clé
 * est ignorée ; l'API reste seule juge de ce que l'acteur peut donner.
 */
export function extraireSaisiePortee(
  texteBrut: string,
): { corps: Record<string, unknown> } | { reponse: Response } {
  const lue = lireSaisie(texteBrut);
  if ("reponse" in lue) return lue;
  const scopes = normaliserPortees(lue.source.scopes);
  if (!scopes || !estEntierPositifOuNul(lue.source.version)) {
    return requeteInvalide();
  }
  return { corps: { scopes, version: lue.source.version } };
}

/** Ce qu'on rend à un compte rouvert : des attributions, et la propriété si on la choisit. */
export function extraireSaisieReactivation(
  texteBrut: string,
): { corps: Record<string, unknown> } | { reponse: Response } {
  const lue = lireSaisie(texteBrut);
  if ("reponse" in lue) return lue;
  const { assignment_ids: gardees, owner } = lue.source;
  if (
    !Array.isArray(gardees) ||
    !gardees.every((id) => typeof id === "string" && estIdentifiantUuid(id))
  ) {
    return requeteInvalide();
  }
  return { corps: { assignment_ids: gardees, owner: owner === true } };
}

/** Renvoi d'une invitation : l'adresse corrigée et la durée, toutes deux facultatives. */
export function extraireSaisieRenvoi(
  texteBrut: string,
): { corps: Record<string, unknown> } | { reponse: Response } {
  const lue = lireSaisie(texteBrut);
  if ("reponse" in lue) return lue;
  const { email, expires_in_hours: heures } = lue.source;
  if (
    (email !== undefined && typeof email !== "string") ||
    (heures !== undefined && typeof heures !== "number")
  ) {
    return requeteInvalide();
  }
  return {
    corps: {
      ...(email === undefined ? {} : { email: email.trim() }),
      ...(heures === undefined ? {} : { expires_in_hours: heures }),
    },
  };
}

/**
 * Extrait et normalise la saisie d'invitation transmise par l'écran : seuls
 * `email`, `person_name`, `expires_in_hours` et les rôles promis (`roles`, ou
 * `role_code` pour un seul) sont relayés à l'API. Toute autre clé est ignorée ; la
 * validation métier (format de l'e-mail, rôle autorisé, portée, bornes de durée)
 * reste celle de l'API.
 */
export function extraireSaisieInvitation(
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
  if (typeof source.email !== "string") return requeteInvalide();
  const saisie: Record<string, unknown> = { email: source.email.trim() };
  if (source.roles === undefined) {
    if (typeof source.role_code !== "string") return requeteInvalide();
    saisie.role_code = source.role_code.trim();
  } else {
    const roles = assainirRolesPromis(source.roles);
    if (!roles) return requeteInvalide();
    saisie.roles = roles.map(({ role_code, scopes }) => ({ role_code, scopes }));
  }
  if (typeof source.person_name === "string" && source.person_name.trim()) {
    saisie.person_name = source.person_name.trim();
  }
  if (source.expires_in_hours !== undefined && source.expires_in_hours !== null) {
    if (typeof source.expires_in_hours !== "number") {
      return {
        reponse: reponseErreurBff(
          400,
          "VALIDATION_ERROR",
          "La requête est invalide.",
        ),
      };
    }
    saisie.expires_in_hours = source.expires_in_hours;
  }
  return { corps: saisie };
}

/**
 * Extrait et normalise la saisie d'attribution de rôle transmise par l'écran
 * (US-03-06, UX-IAM-06) : exactement un rôle — `role_code` (rôle système ou
 * personnalisé par code) OU `custom_role_id` (UUID de rôle personnalisé) — et
 * une portée facultative `scopes` (tableau de `{ type, id }`, `id` nul ou UUID,
 * vide = Établissement). Toute autre clé est ignorée ; la validation métier
 * (rôle connu, actif, applicable au secondaire, anti-escalade) reste celle de
 * l'API.
 */
export function extraireSaisieAttribution(
  texteBrut: string,
): { corps: Record<string, unknown> } | { reponse: Response } {
  if (texteBrut.length > 16_384) {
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
  let roleCode: string | null = null;
  if (source.role_code !== undefined && source.role_code !== null) {
    if (typeof source.role_code !== "string") return invalide();
    const code = source.role_code.trim();
    if (code !== "") roleCode = code;
  }
  let customRoleId: string | null = null;
  if (source.custom_role_id !== undefined && source.custom_role_id !== null) {
    if (typeof source.custom_role_id !== "string") return invalide();
    const brut = source.custom_role_id.trim();
    if (brut !== "") {
      if (!estIdentifiantUuid(brut)) return invalide();
      customRoleId = brut;
    }
  }
  if ((roleCode === null) === (customRoleId === null)) {
    return {
      reponse: reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "Indiquez soit un code de rôle système (role_code), soit un identifiant de rôle personnalisé (custom_role_id), pas les deux.",
      ),
    };
  }
  const saisie: Record<string, unknown> = {};
  if (roleCode !== null) saisie.role_code = roleCode;
  if (customRoleId !== null) saisie.custom_role_id = customRoleId;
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
