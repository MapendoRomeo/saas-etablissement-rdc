/**
 * Appels client du cycle de vie des utilisateurs via le BFF Next.js
 * (US-03-05, FR-IAM-001, FR-IAM-011, FR-IAM-013, FR-IAM-015, UX-IAM-01/02/03).
 *
 * Aucun composant de présentation n'appelle `fetch` directement : les relais
 * same-origin `/api/users*` et `/api/invitations` transmettent aux endpoints
 * `/api/v1/users*` et `/api/v1/invitations`. Les jetons de session restent
 * dans les cookies `HttpOnly` gérés par le BFF et le jeton d'invitation brut
 * n'est jamais renvoyé au navigateur (le lien d'activation part par e-mail).
 * Les erreurs sont traduites à partir de leur code stable ; le message brut
 * du serveur n'est jamais affiché. Aucune fonction ne lève d'exception.
 */

import { normaliserPortees, type PorteeRole } from "@/lib/roles/portee";

/** Route BFF same-origin de la liste des utilisateurs de l'établissement. */
export const ROUTE_BFF_UTILISATEURS = "/api/users";

/** Route BFF same-origin de création d'une invitation. */
export const ROUTE_BFF_INVITATIONS = "/api/invitations";

/** Rôle porté par un membre, tel que la liste le montre. */
export type RoleMembre = {
  kind: "system" | "custom";
  code: string;
  name: string;
  active: boolean;
  /** Le rôle ne vaut que pour une partie de l'école. */
  restricted: boolean;
};

/** Rôle promis par une invitation ; `scopes` vide = toute l'école. */
export type RolePromis = {
  role_code: string;
  role_name?: string;
  scopes: PorteeRole[];
};

/** Statut d'un membre dans l'établissement courant. */
export type StatutUtilisateur = "invited" | "active" | "suspended" | "archived";

/** Utilisateur (compte global + appartenance à l'établissement courant). */
export type Utilisateur = {
  id: string;
  membership_id: string;
  email: string;
  /** Nom de la personne rattachée au compte, s'il y en a une. */
  display_name?: string | null;
  status: StatutUtilisateur;
  is_owner: boolean;
  last_login_at: string | null;
  joined_at: string | null;
  invited_by: string | null;
  /** Invitations en attente envoyées par ce membre ; absent s'il n'y en a pas. */
  pending_invitations_sent?: number;
  /** Rôles attribués, dans la liste des membres. */
  roles?: RoleMembre[];
  /** Fiche d'employé de la personne, sur la fiche du membre. */
  employee?: { id: string; status: string };
  created_at: string;
  updated_at: string;
};

/** Invitation sans réponse, expirée comprise (jamais de jeton exposé). */
export type InvitationEnAttente = {
  id: string;
  email: string;
  person_name?: string;
  role_code: string;
  role_name?: string;
  roles?: RolePromis[];
  expired?: boolean;
  /** Absent : elle ne s'annule ni ne se renvoie d'ici. */
  manageable?: true;
  expires_at: string;
  created_at: string;
};

/** Session active d'un membre dans l'établissement courant. */
export type SessionMembre = {
  id: string;
  current: boolean;
  device: string;
  agent: string | null;
  ip_address: string | null;
  created_at: string;
  last_activity_at: string;
  expires_at: string;
};

/** Confirmation d'invitation créée (le jeton n'est jamais renvoyé). */
export type InvitationCreee = {
  id: string;
  email: string;
  person_name?: string;
  role_code: string;
  expires_at: string;
  status: "pending";
};

/** Saisie d'invitation transmise au BFF : un rôle au moins, chacun avec sa portée. */
export type SaisieInvitation = {
  email: string;
  person_name?: string;
  roles: Pick<RolePromis, "role_code" | "scopes">[];
  expires_in_hours?: number;
};

/**
 * Rôle attribué à un membre de l'établissement courant (US-03-06). `scopes`
 * vide signifie portée « Établissement » ; sinon `scopes` liste les cibles
 * effectives (intersection de la portée du rôle et de l'attribution).
 * `assigned_by` est l'auteur de l'attribution.
 */
export type RoleAttribution = {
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
  /** Nom ou adresse de qui l'a attribué. */
  assigned_by_name?: string;
  assigned_at: string;
  /** À renvoyer pour changer la portée : deux personnes ne s'écrasent pas. */
  version?: number;
};

/** Rôles attribués à un membre (le propriétaire détient en plus tous les droits). */
export type RolesMembre = {
  user_id: string;
  membership_id: string;
  is_owner: boolean;
  roles: RoleAttribution[];
};

/**
 * Saisie d'attribution d'un rôle : exactement un rôle — code système
 * (`role_code`) ou rôle personnalisé (`custom_role_id`) — et une portée
 * facultative (`scopes` vide ou absent = Établissement).
 */
export type SaisieAttributionRole =
  | { role_code: string; scopes?: PorteeRole[] }
  | { custom_role_id: string; scopes?: PorteeRole[] };

type EchecAppel = {
  ok: false;
  code: string;
  details: string[];
  requestId?: string;
};

/** Résultat normalisé de la fiche d'un utilisateur. */
export type ResultatUtilisateur =
  | { ok: true; utilisateur: Utilisateur }
  | EchecAppel;

/** Résultat normalisé d'une désactivation ou d'un archivage. */
export type ResultatTransitionUtilisateur =
  | { ok: true; utilisateur: Utilisateur; sessionsRevoked: number }
  | EchecAppel;

/** Résultat normalisé d'une réactivation : les noms des rôles qui n'ont pas été rendus. */
export type ResultatReactivation =
  | { ok: true; utilisateur: Utilisateur; rolesRetires: string[] }
  | EchecAppel;

/** Résultat d'un geste qui ne rend rien. */
export type ResultatGeste = { ok: true } | EchecAppel;

/** Résultat normalisé des sessions actives d'un membre. */
export type ResultatSessionsMembre =
  | { ok: true; sessions: SessionMembre[] }
  | EchecAppel;

/** Résultat normalisé de la révocation des sessions d'un membre. */
export type ResultatRevocationSessionsMembre =
  | { ok: true; sessionsRevoked: number }
  | EchecAppel;

/** Résultat normalisé de l'envoi d'un lien de réinitialisation à un membre. */
export type ResultatEnvoiLien = { ok: true; emailSent: boolean } | EchecAppel;

/** Résultat normalisé de la création d'une invitation. */
export type ResultatCreationInvitation =
  | { ok: true; invitation: InvitationCreee; emailSent: boolean }
  | EchecAppel;

/** Résultat normalisé des rôles attribués à un membre. */
export type ResultatRolesMembre =
  | { ok: true; rolesMembre: RolesMembre }
  | EchecAppel;

/** Résultat normalisé de l'attribution d'un rôle à un membre. */
export type ResultatAttributionRole =
  | { ok: true; attribution: RoleAttribution }
  | EchecAppel;

/** Résultat normalisé du retrait d'un rôle à un membre. */
export type ResultatRetraitRole = ResultatGeste;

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

function estOptionTexte(valeur: unknown): valeur is string | null {
  return (
    valeur === null ||
    (typeof valeur === "string" && valeur.trim() !== "")
  );
}

function estEntierPositifOuNul(valeur: unknown): valeur is number {
  return typeof valeur === "number" && Number.isInteger(valeur) && valeur >= 0;
}

function normaliserRolesMembre(valeur: unknown): RoleMembre[] | null {
  if (!Array.isArray(valeur)) return null;
  const roles: RoleMembre[] = [];
  for (const element of valeur) {
    const role = (element ?? {}) as Record<string, unknown>;
    const code = texteOuIndefini(role.code);
    const name = texteOuIndefini(role.name);
    if (!code || !name) return null;
    roles.push({
      kind: role.kind === "custom" ? "custom" : "system",
      code,
      name,
      active: role.active !== false,
      restricted: role.restricted === true,
    });
  }
  return roles;
}

function normaliserUtilisateur(valeur: unknown): Utilisateur | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const utilisateur = valeur as Record<string, unknown>;
  if (
    typeof utilisateur.id !== "string" ||
    utilisateur.id.trim() === "" ||
    typeof utilisateur.membership_id !== "string" ||
    utilisateur.membership_id.trim() === "" ||
    typeof utilisateur.email !== "string" ||
    utilisateur.email.trim() === "" ||
    (utilisateur.status !== "invited" &&
      utilisateur.status !== "active" &&
      utilisateur.status !== "suspended" &&
      utilisateur.status !== "archived") ||
    typeof utilisateur.is_owner !== "boolean" ||
    !estOptionTexte(utilisateur.last_login_at) ||
    !estOptionTexte(utilisateur.joined_at) ||
    !estOptionTexte(utilisateur.invited_by) ||
    typeof utilisateur.created_at !== "string" ||
    typeof utilisateur.updated_at !== "string"
  ) {
    return null;
  }
  const roles = normaliserRolesMembre(utilisateur.roles);
  const employe = (utilisateur.employee ?? {}) as Record<string, unknown>;
  return {
    id: utilisateur.id,
    membership_id: utilisateur.membership_id,
    email: utilisateur.email,
    display_name: texteOuIndefini(utilisateur.display_name) ?? null,
    status: utilisateur.status,
    is_owner: utilisateur.is_owner,
    last_login_at: utilisateur.last_login_at,
    joined_at: utilisateur.joined_at,
    invited_by: utilisateur.invited_by,
    ...(estEntierPositifOuNul(utilisateur.pending_invitations_sent) &&
    utilisateur.pending_invitations_sent > 0
      ? { pending_invitations_sent: utilisateur.pending_invitations_sent }
      : {}),
    ...(roles ? { roles } : {}),
    ...(typeof employe.id === "string" && typeof employe.status === "string"
      ? { employee: { id: employe.id, status: employe.status } }
      : {}),
    created_at: utilisateur.created_at,
    updated_at: utilisateur.updated_at,
  };
}

function normaliserSessionMembre(valeur: unknown): SessionMembre | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const session = valeur as Record<string, unknown>;
  if (
    typeof session.id !== "string" ||
    session.id.trim() === "" ||
    typeof session.current !== "boolean" ||
    typeof session.device !== "string" ||
    session.device.trim() === "" ||
    !(session.agent === null || typeof session.agent === "string") ||
    !(session.ip_address === null || typeof session.ip_address === "string") ||
    typeof session.created_at !== "string" ||
    typeof session.last_activity_at !== "string" ||
    typeof session.expires_at !== "string"
  ) {
    return null;
  }
  return {
    id: session.id,
    current: session.current,
    device: session.device,
    agent: session.agent,
    ip_address: session.ip_address,
    created_at: session.created_at,
    last_activity_at: session.last_activity_at,
    expires_at: session.expires_at,
  };
}

function normaliserInvitationCreee(valeur: unknown): InvitationCreee | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const invitation = valeur as Record<string, unknown>;
  if (
    typeof invitation.id !== "string" ||
    invitation.id.trim() === "" ||
    typeof invitation.email !== "string" ||
    invitation.email.trim() === "" ||
    typeof invitation.role_code !== "string" ||
    invitation.role_code.trim() === "" ||
    typeof invitation.expires_at !== "string" ||
    invitation.status !== "pending"
  ) {
    return null;
  }
  const nom = texteOuIndefini(invitation.person_name);
  return {
    id: invitation.id,
    email: invitation.email,
    ...(nom ? { person_name: nom } : {}),
    role_code: invitation.role_code,
    expires_at: invitation.expires_at,
    status: "pending",
  };
}

function normaliserRoleAttribution(valeur: unknown): RoleAttribution | null {
  if (typeof valeur !== "object" || valeur === null) return null;
  const role = valeur as Record<string, unknown>;
  if (
    typeof role.id !== "string" ||
    role.id.trim() === "" ||
    (role.kind !== "system" && role.kind !== "custom") ||
    typeof role.role_code !== "string" ||
    role.role_code.trim() === "" ||
    typeof role.role_name !== "string" ||
    role.role_name.trim() === "" ||
    !estOptionTexte(role.custom_role_id) ||
    typeof role.secondary_only !== "boolean" ||
    typeof role.active !== "boolean" ||
    (role.scope !== "tenant" && role.scope !== "restricted") ||
    !Array.isArray(role.permissions) ||
    !role.permissions.every(
      (permission) => typeof permission === "string" && permission.trim() !== "",
    ) ||
    typeof role.assigned_by !== "string" ||
    role.assigned_by.trim() === "" ||
    typeof role.assigned_at !== "string" ||
    role.assigned_at.trim() === ""
  ) {
    return null;
  }
  const scopes = normaliserPortees(role.scopes);
  if (!scopes) return null;
  if ((role.scope === "tenant") !== (scopes.length === 0)) return null;
  if (role.kind === "system" && role.custom_role_id !== null) return null;
  if (role.kind === "custom" && role.custom_role_id === null) return null;
  const auteur = texteOuIndefini(role.assigned_by_name);
  return {
    id: role.id,
    kind: role.kind,
    role_code: role.role_code,
    role_name: role.role_name,
    custom_role_id: role.custom_role_id,
    secondary_only: role.secondary_only,
    active: role.active,
    scope: role.scope,
    scopes,
    permissions: role.permissions as string[],
    assigned_by: role.assigned_by,
    ...(auteur ? { assigned_by_name: auteur } : {}),
    assigned_at: role.assigned_at,
    ...(estEntierPositifOuNul(role.version) ? { version: role.version } : {}),
  };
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

async function requeteJson(
  url: string,
  method: string,
  corps?: unknown,
): Promise<
  | { ok: true; reponse: Response; corps: unknown }
  | { ok: false; echec: EchecAppel }
> {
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
  const corpsLu = await lireCorpsJson(reponse);
  if (reponse.ok) {
    return { ok: true, reponse, corps: corpsLu };
  }
  return { ok: false, echec: resultatEchec(reponse, corpsLu) };
}

/** Charge la fiche d'un membre de l'établissement courant (`user.read`). */
export async function lireUtilisateur(
  id: string,
): Promise<ResultatUtilisateur> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}`,
    "GET",
  );
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const utilisateur = normaliserUtilisateur(
    (resultat.corps as Record<string, unknown>).user,
  );
  if (!utilisateur) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return { ok: true, utilisateur };
}

async function transitionUtilisateur(
  id: string,
  action: "deactivate" | "archive",
): Promise<ResultatTransitionUtilisateur> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/${action}`,
    "POST",
  );
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = resultat.corps as Record<string, unknown>;
  const utilisateur = normaliserUtilisateur(enveloppe.user);
  if (!utilisateur || !estEntierPositifOuNul(enveloppe.sessions_revoked)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return {
    ok: true,
    utilisateur,
    sessionsRevoked: enveloppe.sessions_revoked,
  };
}

/**
 * Désactive l'appartenance d'un membre et révoque immédiatement ses sessions
 * (`user.disable`). Refusé (`LAST_ACTIVE_ADMIN`) pour le dernier
 * administrateur actif.
 */
export async function desactiverUtilisateur(
  id: string,
): Promise<ResultatTransitionUtilisateur> {
  return transitionUtilisateur(id, "deactivate");
}

/**
 * Archive logiquement un membre (`user.disable`) : la ligne d'appartenance,
 * le compte et l'historique sont conservés.
 */
export async function archiverUtilisateur(
  id: string,
): Promise<ResultatTransitionUtilisateur> {
  return transitionUtilisateur(id, "archive");
}

/**
 * Rouvre l'accès d'un compte désactivé ou archivé (`user.disable`) avec les seules
 * attributions gardées ; la propriété de l'école ne revient que si on la choisit.
 */
export async function reactiverUtilisateur(
  id: string,
  saisie: { assignment_ids: string[]; owner: boolean },
): Promise<ResultatReactivation> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/reactivate`,
    "POST",
    saisie,
  );
  if (!resultat.ok) return resultat.echec;
  const enveloppe = (resultat.corps ?? {}) as Record<string, unknown>;
  const utilisateur = normaliserUtilisateur(enveloppe.user);
  if (!utilisateur) return { ok: false, code: "INTERNAL_ERROR", details: [] };
  return {
    ok: true,
    utilisateur,
    rolesRetires: detailsTexte(enveloppe.roles_removed),
  };
}

/** Ferme une seule session d'un membre (`user.session.revoke`). */
export async function fermerSessionUtilisateur(
  id: string,
  sessionId: string,
): Promise<ResultatGeste> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/sessions/${encodeURIComponent(sessionId)}`,
    "DELETE",
  );
  return resultat.ok ? { ok: true } : resultat.echec;
}

/** Charge les sessions actives d'un membre (`user.read`). */
export async function listerSessionsUtilisateur(
  id: string,
): Promise<ResultatSessionsMembre> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/sessions`,
    "GET",
  );
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const brut = (resultat.corps as Record<string, unknown>).sessions;
  if (!Array.isArray(brut)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const sessions: SessionMembre[] = [];
  for (const element of brut) {
    const session = normaliserSessionMembre(element);
    if (!session) {
      return { ok: false, code: "INTERNAL_ERROR", details: [] };
    }
    sessions.push(session);
  }
  return { ok: true, sessions };
}

/** Révoque immédiatement toutes les sessions actives d'un membre. */
export async function revoquerSessionsUtilisateur(
  id: string,
): Promise<ResultatRevocationSessionsMembre> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/sessions/revoke`,
    "POST",
  );
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const compte = (resultat.corps as Record<string, unknown>).sessions_revoked;
  if (!estEntierPositifOuNul(compte)) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return { ok: true, sessionsRevoked: compte };
}

/**
 * Envoie à un membre actif le lien qui lui fait choisir un nouveau mot de passe
 * (`user.disable`, identité confirmée). Ni le lien ni le mot de passe ne reviennent.
 */
export async function envoyerLienReinitialisation(
  id: string,
): Promise<ResultatEnvoiLien> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/password-reset`,
    "POST",
  );
  if (!resultat.ok) return resultat.echec;
  const envoye = (resultat.corps as { email_sent?: unknown } | null)?.email_sent;
  return typeof envoye === "boolean"
    ? { ok: true, emailSent: envoye }
    : { ok: false, code: "INTERNAL_ERROR", details: [] };
}

/** Crée une invitation pour l'établissement courant (`user.create`). */
export async function creerInvitation(
  saisie: SaisieInvitation,
): Promise<ResultatCreationInvitation> {
  return envoyerInvitation(ROUTE_BFF_INVITATIONS, saisie);
}

/**
 * Renvoie une invitation, à la même adresse ou à l'adresse corrigée : le lien d'avant ne
 * vaut plus rien.
 */
export async function renvoyerInvitation(
  id: string,
  saisie: { email?: string },
): Promise<ResultatCreationInvitation> {
  return envoyerInvitation(
    `${ROUTE_BFF_INVITATIONS}/${encodeURIComponent(id)}/resend`,
    saisie,
  );
}

/** Annule une invitation sans réponse : son lien n'ouvre plus rien. */
export async function annulerInvitation(id: string): Promise<ResultatGeste> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_INVITATIONS}/${encodeURIComponent(id)}`,
    "DELETE",
  );
  return resultat.ok ? { ok: true } : resultat.echec;
}

async function envoyerInvitation(
  url: string,
  corps: unknown,
): Promise<ResultatCreationInvitation> {
  const resultat = await requeteJson(url, "POST", corps);
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = resultat.corps as Record<string, unknown>;
  const invitation = normaliserInvitationCreee(enveloppe.invitation);
  if (!invitation || typeof enveloppe.invitation_email_sent !== "boolean") {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return {
    ok: true,
    invitation,
    emailSent: enveloppe.invitation_email_sent,
  };
}

/**
 * Charge les rôles attribués à un membre de l'établissement courant
 * (`user.read`) : rôle, portée effective, permissions, auteur et date
 * d'attribution.
 */
export async function listerRolesUtilisateur(
  id: string,
): Promise<ResultatRolesMembre> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/roles`,
    "GET",
  );
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const enveloppe = resultat.corps as Record<string, unknown>;
  if (
    typeof enveloppe.user_id !== "string" ||
    enveloppe.user_id.trim() === "" ||
    typeof enveloppe.membership_id !== "string" ||
    enveloppe.membership_id.trim() === "" ||
    typeof enveloppe.is_owner !== "boolean" ||
    !Array.isArray(enveloppe.roles)
  ) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const roles: RoleAttribution[] = [];
  for (const element of enveloppe.roles) {
    const role = normaliserRoleAttribution(element);
    if (!role) {
      return { ok: false, code: "INTERNAL_ERROR", details: [] };
    }
    roles.push(role);
  }
  return {
    ok: true,
    rolesMembre: {
      user_id: enveloppe.user_id,
      membership_id: enveloppe.membership_id,
      is_owner: enveloppe.is_owner,
      roles,
    },
  };
}

/**
 * Attribue un rôle système (`role_code`) ou personnalisé (`custom_role_id`)
 * dans une portée facultative (`role.assign`). L'attribution prend effet
 * immédiatement pour les requêtes suivantes du membre.
 */
export async function attribuerRoleUtilisateur(
  id: string,
  saisie: SaisieAttributionRole,
): Promise<ResultatAttributionRole> {
  const corps: Record<string, unknown> =
    "role_code" in saisie
      ? { role_code: saisie.role_code }
      : { custom_role_id: saisie.custom_role_id };
  if (saisie.scopes !== undefined) {
    corps.scopes = saisie.scopes;
  }
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/roles`,
    "POST",
    corps,
  );
  if (!resultat.ok) return resultat.echec;
  if (typeof resultat.corps !== "object" || resultat.corps === null) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  const attribution = normaliserRoleAttribution(
    (resultat.corps as Record<string, unknown>).assignment,
  );
  if (!attribution) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return { ok: true, attribution };
}

/**
 * Change où vaut un rôle déjà attribué, sans le retirer (`role.assign`). `version` est
 * celle de l'attribution lue ; `VERSION_CONFLICT` si quelqu'un l'a changée entre-temps.
 */
export async function changerPorteeRole(
  id: string,
  assignmentId: string,
  saisie: { scopes: PorteeRole[]; version: number },
): Promise<ResultatAttributionRole> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/roles/${encodeURIComponent(assignmentId)}`,
    "PUT",
    saisie,
  );
  if (!resultat.ok) return resultat.echec;
  const attribution = normaliserRoleAttribution(
    ((resultat.corps ?? {}) as Record<string, unknown>).assignment,
  );
  return attribution
    ? { ok: true, attribution }
    : { ok: false, code: "INTERNAL_ERROR", details: [] };
}

/**
 * Retire immédiatement une attribution de rôle à un membre (`role.assign`).
 * Le retrait est effectif sans attendre l'expiration du jeton du membre.
 */
export async function retirerRoleUtilisateur(
  id: string,
  assignmentId: string,
): Promise<ResultatRetraitRole> {
  const resultat = await requeteJson(
    `${ROUTE_BFF_UTILISATEURS}/${encodeURIComponent(id)}/roles/${encodeURIComponent(assignmentId)}`,
    "DELETE",
  );
  if (!resultat.ok) return resultat.echec;
  if (resultat.reponse.status !== 204) {
    return { ok: false, code: "INTERNAL_ERROR", details: [] };
  }
  return { ok: true };
}
